#!/usr/bin/env python3
"""Calibration du contenu sous le verrou final : relie ce qui pulse à l'écran au kick qui l'a causé.

Entrée : le `luma.csv` d'une répétition filmée (`cyber-funk --rehearse <dossier>`), qui contient
- `L,image,t,l0..l143` : chaque grille 16 x 9 mesurée par le verrou final (luminance relative linéaire, 0..1) ;
- `K,image,t,impulsion,accent,kick,drop` : par image, l'impulsion brute du kick, l'accent lumineux, un kick vu, un drop.

Sortie (bornée, lisible) :
- cadence des kicks (doit valoir ~BPM/60 : sinon l'audio n'avance pas au pas de l'image) ;
- carte 16 x 9 de la variation médiane par kick (en % de luminance, la référence WCAG est 10 %) ;
- cases au-dessus du seuil et zone ; luminance moyenne par case.

Usage : python3 tools/flashcal/analyze.py <luma.csv> [--skip-s 5] [--drop-window-s 4]
"""

import argparse
import statistics
import sys

W, H = 16, 9
CELLS = W * H
FLASH_DELTA = 0.1


def load(path):
    grids, marks = {}, []
    with open(path, encoding="utf-8") as f:
        for line in f:
            parts = line.rstrip("\n").split(",")
            if parts[0] == "L" and len(parts) == 3 + CELLS:
                grids[int(parts[1])] = (float(parts[2]), [float(x) for x in parts[3:]])
            elif parts[0] == "K" and len(parts) == 7:
                marks.append((int(parts[1]), float(parts[2]), float(parts[3]), float(parts[4]),
                              parts[5] == "1", parts[6] == "1"))
    return grids, marks


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("csv")
    ap.add_argument("--skip-s", type=float, default=5.0, help="secondes ignorées au début (préchauffe)")
    ap.add_argument("--drop-window-s", type=float, default=4.0)
    args = ap.parse_args()
    grids, marks = load(args.csv)
    if not grids or not marks:
        print("rien à analyser")
        return 2
    t0 = marks[0][1] + args.skip_s
    drops = [t for (_, t, _, _, _, d) in marks if d]
    in_drop = lambda t: any(0 <= t - d < args.drop_window_s for d in drops)
    kicks = [(fr, t) for (fr, t, _, _, k, _) in marks if k and t >= t0 and not in_drop(t)]
    dur = marks[-1][1] - t0
    print(f"images mesurées {len(grids)}, durée analysée {dur:.1f} s, drops {len(drops)}")
    print(f"kicks hors drop : {len(kicks)} ({len(kicks) / max(dur, 1e-9):.2f}/s)")
    pk = max((p for (_, t, p, _, _, _) in marks if t >= t0), default=0.0)
    gl = max((g for (_, t, _, g, _, _) in marks if t >= t0), default=0.0)
    print(f"impulsion max {pk:.2f}, accent lumineux max {gl:.3f}")
    frames = sorted(grids)
    # Variation par kick et par case : max sur [k, k+6 images] − min sur [k−3, k] (la mesure a 2 à 4 images de retard,
    # comprise dans la fenêtre).
    swings = [[] for _ in range(CELLS)]
    for fr, _ in kicks:
        before = [grids[f][1] for f in range(fr - 3, fr + 1) if f in grids]
        after = [grids[f][1] for f in range(fr + 1, fr + 8) if f in grids]
        if not before or not after:
            continue
        for c in range(CELLS):
            swings[c].append(max(g[c] for g in after) - min(g[c] for g in before))
    med = [statistics.median(s) if s else 0.0 for s in swings]
    mean = [statistics.fmean(grids[f][1][c] for f in frames if grids[f][0] >= t0) for c in range(CELLS)]
    print("variation médiane par kick (en % de luminance ; WCAG : 10)")
    for y in range(H):
        print(" ".join(f"{max(0.0, med[y * W + x]) * 100:4.1f}" for x in range(W)))
    print("luminance moyenne (%)")
    for y in range(H):
        print(" ".join(f"{mean[y * W + x] * 100:4.1f}" for x in range(W)))
    p90 = [sorted(s)[int(0.9 * (len(s) - 1))] if s else 0.0 for s in swings]
    print(f"variation par kick au 90e centile : max {max(p90) * 100:.1f} %, "
          f"cases >= 10 % : {sum(1 for v in p90 if v >= FLASH_DELTA)}")
    # Moyenne synchronisée sur les kicks : la trace de chaque case alignée sur les kicks (−3..+8 images) et moyennée ;
    # ce qui ne suit pas le kick s'annule, l'amplitude restante est la part du kick.
    era = [[0.0] * 12 for _ in range(CELLS)]
    n_era = 0
    for fr, _ in kicks:
        window = [grids.get(f) for f in range(fr - 3, fr + 9)]
        if any(g is None for g in window):
            continue
        n_era += 1
        for c in range(CELLS):
            for i, g in enumerate(window):
                era[c][i] += g[1][c]
    amp = [(max(e) - min(e)) / max(n_era, 1) for e in era]
    print(f"part liée au kick (moyenne synchronisée sur {n_era} kicks, amplitude en %)")
    for y in range(H):
        print(" ".join(f"{amp[y * W + x] * 100:4.1f}" for x in range(W)))
    # Transitions WCAG par case (zigzag à 10 %, plus sombre < 0,8), par seconde : où l'image bat, quelle qu'en soit
    # la cause (kick, mouvement, défilement, événement).
    rate = []
    span = max(grids[frames[-1]][0] - t0, 1e-9)
    for c in range(CELLS):
        n, direction, pivot, extreme = 0, 0, None, None
        for f in frames:
            t, g = grids[f]
            if t < t0:
                continue
            y = g[c]
            if pivot is None:
                pivot = extreme = y
                lo, hi = y, y
                continue
            if direction == 0:
                lo, hi = min(lo, y), max(hi, y)
                if y - lo >= FLASH_DELTA and lo < 0.8:
                    direction, extreme, n = 1, y, n + 1
                elif hi - y >= FLASH_DELTA and y < 0.8:
                    direction, extreme, n = -1, y, n + 1
            elif direction == 1:
                if y >= extreme:
                    extreme = y
                elif extreme - y >= FLASH_DELTA and y < 0.8:
                    direction, extreme, n = -1, y, n + 1
            else:
                if y <= extreme:
                    extreme = y
                elif y - extreme >= FLASH_DELTA and extreme < 0.8:
                    direction, extreme, n = 1, y, n + 1
        rate.append(n / span)
    print("transitions WCAG par seconde et par case (toutes causes)")
    for y in range(H):
        print(" ".join(f"{rate[y * W + x]:4.1f}" for x in range(W)))
    over = [c for c in range(CELLS) if med[c] >= FLASH_DELTA]
    near = [c for c in range(CELLS) if med[c] >= FLASH_DELTA / 2]
    print(f"cases >= 10 % : {len(over)} ; >= 5 % : {len(near)} ; variation médiane max {max(med) * 100:.1f} %")
    rows = {}
    for c in near:
        rows.setdefault(("haut", "milieu", "bas")[(c // W) * 3 // H], []).append(c)
    print("cases >= 5 % par tiers :", {k: len(v) for k, v in rows.items()})
    return 0


if __name__ == "__main__":
    sys.exit(main())
