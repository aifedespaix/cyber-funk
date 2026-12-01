"""Lecture de l'enregistrement des entrées du show (`inputs.cfrec`, format de `cf_show::replay`), pour `dbg.py replay`.

Bibliothèque standard seulement. Ne rejoue rien (c'est le rôle de `cyber-funk --replay`) : liste et résume.
Format : voir crates/cf-show/src/replay/{file,record}.rs (version 1).
"""

from __future__ import annotations

import struct
from collections import Counter
from pathlib import Path

MAGIC = b"CFREPLAY"
SUPPORTED = 1
FIELDS = 18
ACTIONS = [
    "Go", "Back", "GotoCue", "Hold", "NextDj", "PrevDj", "ArmDj", "ForceDrop", "SkipShot", "ShowDj", "Title",
    "Trigger", "RandomEvent", "Ascension", "Macro", "Master", "LayerFade", "Blackout", "SafeLook", "FlashKill",
    "Breathing", "TapTempo", "Resync", "NudgePhase", "Playback", "OperatorOverlay",
]
ORDERS = ["SkipShot", "ShowDj", "Ascension", "RandomEvent"]


class Corrupt(Exception):
    pass


class Reader:
    def __init__(self, data: bytes):
        self.data, self.at = data, 0

    def take(self, n: int) -> bytes:
        if self.at + n > len(self.data):
            raise Corrupt("tronqué")
        out = self.data[self.at:self.at + n]
        self.at += n
        return out

    def u(self, fmt: str):
        size = struct.calcsize("<" + fmt)
        return struct.unpack("<" + fmt, self.take(size))[0]

    def s(self) -> str:
        return self.take(self.u("B")).decode("utf-8", "replace")

    def done(self) -> bool:
        return self.at >= len(self.data)


def _level(r: Reader) -> str:
    kind = r.u("B")
    value = r.u("f")
    return f"{'Set' if kind == 0 else 'Shift'}({value:.3f})"


def read_action(r: Reader) -> str:
    tag = r.u("B")
    if tag >= len(ACTIONS):
        raise Corrupt(f"action {tag}")
    name = ACTIONS[tag]
    if tag in (2, 6):
        return f"{name}({r.u('H')})"
    if tag in (3, 17, 19, 20, 24, 25):
        return f"{name}({['On', 'Off', 'Toggle'][r.u('B') % 3]})"
    if tag in (10, 11):
        return f"{name}({r.s()})"
    if tag == 14:
        return f"Macro({r.u('B')}, {_level(r)})"
    if tag == 15:
        return f"Master({_level(r)})"
    if tag == 16:
        return f"LayerFade({r.u('B')}, {_level(r)})"
    if tag == 23:
        return f"NudgePhase({r.u('f'):.2f})"
    return name


def read_frame(r: Reader) -> dict:
    dt, now, local_ms, flags, section, count, beat = r.u("f"), r.u("d"), r.u("I"), r.u("B"), r.u("B"), r.u("I"), r.u("d")
    bpm = r.u("f") if flags & 8 else None
    intensity = r.u("H") / 65535
    actions = [read_action(r) for _ in range(r.u("H"))]
    ops = []
    for _ in range(r.u("B")):
        kind = r.u("B")
        if kind == 0:
            ops.append(f"take:{ORDERS[r.u('B') % 4]}")
        elif kind == 1:
            ops.append(f"trigger:{r.s()}")
        else:
            ops.append(f"time_scale:{r.u('f'):.2f}x{r.u('f'):.1f}s")
    marks = []
    for _ in range(r.u("B")):
        marks.append(r.s())
        r.u("d")
    gate = r.u("B")
    r.take(8 + FIELDS)
    return {"dt": dt, "now": now, "local_ms": local_ms, "live": bool(flags & 1), "kick": bool(flags & 2),
            "lost": bool(flags & 16), "bpm": bpm, "intensity": intensity, "actions": actions, "ops": ops,
            "marks": marks, "gate": gate}


def read(path: Path) -> dict:
    """Relit un fichier : en-tête, segments, images (résumées), trous."""
    data = path.read_bytes()
    r = Reader(data)
    if r.take(8) != MAGIC:
        raise Corrupt("pas un enregistrement cyber-funk")
    version = r.u("H")
    if version > SUPPORTED:
        raise Corrupt(f"format {version} plus récent que celui que cet outil comprend ({SUPPORTED})")
    header = r.take(r.u("I")).decode("utf-8", "replace")
    out = {"header": header, "bytes": len(data), "frames": [], "segments": [], "gaps": [], "complete": False}
    expected = 0
    while not r.done():
        try:
            if r.take(2) != b"BK":
                out["gaps"].append(("corrompu", len(out["frames"])))
                break
            seq, length, _sum = r.u("I"), r.u("I"), r.u("I")
            payload = Reader(r.take(length))
        except Corrupt:
            out["gaps"].append(("tronqué", len(out["frames"])))
            break
        if seq != expected:
            out["gaps"].append((f"{seq - expected} bloc(s) sauté(s)", len(out["frames"])))
        expected = seq + 1
        try:
            while not payload.done():
                tag = payload.u("B")
                if tag == 1:
                    out["frames"].append(read_frame(payload))
                elif tag == 2:
                    kind = payload.u("B")
                    if kind == 0:
                        label = f"ouverture créneau {payload.u('H')}"
                    elif kind == 1:
                        payload.take(payload.u("I"))
                        label = "reprise après plantage"
                    else:
                        label = "looks rechargés" if kind == 2 else "après un trou"
                    out["segments"].append((label, len(out["frames"])))
                elif tag == 3:
                    payload.u("Q")
                    out["complete"] = True
                else:
                    raise Corrupt(f"enregistrement {tag}")
        except Corrupt as e:
            out["gaps"].append((f"bloc illisible ({e})", len(out["frames"])))
    return out


def summary(rec: dict) -> list[str]:
    frames = rec["frames"]
    lines = [f"en-tête : {rec['header'][:300]}"]
    if frames:
        dur = frames[-1]["now"] - frames[0]["now"]
        mb_h = rec["bytes"] / 1e6 / max(dur / 3600, 1e-9)
        lines.append(f"{len(frames)} images, sim {frames[0]['now']:.1f} → {frames[-1]['now']:.1f} s ({dur / 60:.1f} min), "
                     f"{rec['bytes'] / 1e6:.2f} Mo (≈ {mb_h:.1f} Mo/h), {'fermé proprement' if rec['complete'] else 'NON FERMÉ'}")
    else:
        lines.append(f"aucune image, {rec['bytes']} octets, {'fermé' if rec['complete'] else 'non fermé'}")
    for label, at in rec["segments"]:
        lines.append(f"segment à l'image {at} : {label}")
    for label, at in rec["gaps"]:
        lines.append(f"TROU à l'image {at} : {label} (rejouable jusque-là seulement)")
    acts = Counter(a.split("(")[0] for f in frames for a in f["actions"])
    ops = Counter(o.split(":")[0] for f in frames for o in f["ops"])
    lost = sum(f["lost"] for f in frames)
    lines.append("actions : " + (", ".join(f"{k}×{v}" for k, v in acts.most_common()) or "aucune"))
    lines.append("gestes du monde : " + (", ".join(f"{k}×{v}" for k, v in ops.most_common()) or "aucun")
                 + f" ; marques de fraîcheur : {sum(len(f['marks']) for f in frames)}")
    if lost:
        lines.append(f"ATTENTION : {lost} image(s) ont perdu des gestes du monde (bande pleine)")
    silent = sum(not f["live"] for f in frames)
    lines.append(f"audio sans signal sur {silent} image(s) ; guichet du creux accordé {sum(f['gate'] == 2 for f in frames)} fois")
    return lines


def actions(rec: dict) -> list[str]:
    out = []
    for i, f in enumerate(rec["frames"]):
        for a in f["actions"]:
            out.append(f"image {i:7} sim {f['now']:9.3f} s  {a}")
    return out
