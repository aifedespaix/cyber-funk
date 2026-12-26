#!/usr/bin/env python3
"""Lanceur des tests visuels : un menu, une touche par test, puis on note sa remarque.

Usage : python tools/tester/tester.py [--dry-run]
Les remarques s'ajoutent à docs/retours/RETOURS.md (à donner à l'agent avec docs/prompts/retours.md).
"""
import datetime
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
NOTES = ROOT / "docs" / "retours" / "RETOURS.md"


def demo(name):
    return ["cargo", "run", "-p", "cf-world-neon", "--example", name, "--features", "demo"]


def app(show):
    return ["cargo", "run", "-p", "cyber-funk", "--", "--show", f"assets/shows/{show}.ron", "--windowed"]


# (groupe, titre, touches à connaître, commande)
# Les démos lisent la position des touches d'un clavier américain : « W (Z) » veut dire W, soit Z sur un clavier français.
# Le garage, lui, lit la lettre imprimée sur la touche.
TESTS = [
    ("Application", "Le show complet (démo)", "clique DÉMARRER ; onglet Debug : quartiers et événements", app("demo")),
    ("Application", "Montée automatique", "clique DÉMARRER, puis le show avance seul (niveaux longs)", app("montee-auto")),
    ("Véhicules", "Le garage (voiture et pilote)", "tout est listé à l'écran, F1 cache l'aide", demo("garage")),
    (
        "Véhicules",
        "La dirty car en ville",
        "A (Q)/D volant, S frein, C vue, H vol, R pluie ; pas de clignotant ici",
        demo("car_demo"),
    ),
    ("Véhicules", "Le pilote automatique", "la voiture danse et s'envole seule", demo("pilot_demo")),
    ("Véhicules", "Le trafic et la police", "à regarder", demo("traffic_demo")),
    ("Véhicules", "Les tenues des motards", "à regarder", demo("outfit_demo")),
    ("Environnements", "La ville", "W (Z) façades mouillées, R pluie, B révélation, Q (A) qualité", demo("city_demo")),
    ("Environnements", "La route", "W (Z) mouillé, R pluie, I pré-intro", demo("road_demo")),
    ("Environnements", "Le ciel", "flèches, G géante, D voyage, K kick, S filante, R fondu, W (Z) ville", demo("sky_demo")),
    ("Environnements", "La météo", "R pluie, Q (A) qualité, flèches", demo("weather_demo")),
    ("Décor", "Les immeubles-vitrines", "ils passent les uns après les autres", demo("landmarks_demo")),
    ("Décor", "Les enseignes", "à regarder", demo("signs_demo")),
    ("Effets", "Projecteurs et drop", "D drop, F coupe les flashs, flèches", demo("beams_demo")),
    ("Effets", "Les météores", "M (la touche ,) un astre, P pluie d'astres, F flashs, flèches", demo("meteor_demo")),
]


def commit():
    out = subprocess.run(["git", "rev-parse", "--short", "HEAD"], cwd=ROOT, capture_output=True, text=True)
    return out.stdout.strip() or "?"


def note(title, text):
    NOTES.parent.mkdir(parents=True, exist_ok=True)
    stamp = datetime.datetime.now().strftime("%Y-%m-%d %H:%M")
    with NOTES.open("a", encoding="utf-8") as f:
        f.write(f"- [ ] {stamp} · {title} · commit {commit()} : {text}\n")


def menu():
    group = None
    for i, (g, title, keys, _) in enumerate(TESTS, 1):
        if g != group:
            group = g
            print(f"\n{g}")
        print(f"  {i:2}  {title:30} {keys}")
    print("\n  q   quitter")


def main():
    dry = "--dry-run" in sys.argv
    while True:
        menu()
        try:
            choice = input("\nQuel test ? ").strip().lower()
        except (EOFError, KeyboardInterrupt):
            return
        if choice == "q":
            return
        if not choice.isdigit() or not 1 <= int(choice) <= len(TESTS):
            print("Tape un numéro de la liste.")
            continue
        _, title, keys, command = TESTS[int(choice) - 1]
        print(f"\n{title} : {keys}\n{' '.join(command)}\n(la première compilation est longue ; ferme la fenêtre pour revenir)")
        try:
            if not dry:
                code = subprocess.run(command, cwd=ROOT).returncode
                if code:
                    print(f"Le test s'est arrêté avec le code {code} : copie le message ci-dessus dans ta remarque.")
            remark = input("Ta remarque (Entrée pour passer) : ").strip()
        except (EOFError, KeyboardInterrupt):
            continue
        if remark:
            note(title, remark)
            print(f"Notée dans {NOTES.relative_to(ROOT)}")


if __name__ == "__main__":
    main()
