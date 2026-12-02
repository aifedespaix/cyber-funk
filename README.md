# cyber-funk

Visuels 3D temps réel pour soirées DJ. Une ville néon filmée par un réalisateur automatique qui coupe sur les temps,
prépare les drops et monte en intensité au fil de la nuit, pendant que les DJs se succèdent aux platines.

Application native en Rust, construite sur [Bevy](https://bevyengine.org). C'est le portage, repensé pour le live, de
**Sillage**, l'expérience web de [aifedespaix.com/sillage](https://aifedespaix.com/sillage).

> **État** : voir [`docs/ETAT.md`](docs/ETAT.md), seule source d'état du dépôt (ce README n'en recopie aucun).

---

## Ce que ça fait

- **Réagit à la musique en direct** : micro ou entrée ligne, détection des kicks, du tempo et des sections (calme,
  groove, sommet), drops anticipés.
- **Se cale sur le logiciel de mix** : MIDI Clock (Traktor, Rekordbox, Serato…), OSC, Ableton Link en option.
- **Se pilote au clavier, au contrôleur MIDI ou depuis la table du DJ** : GO / BACK, macros sur potards, pads
  d'effets, MIDI learn.
- **Plusieurs DJs par soirée** : un créneau par DJ (nom, logo, couleurs, liste de cues, profil de contrôleur),
  ouverture, passation et clôture mises en scène depuis le bouton Démarrer / Arrêter de l'opérateur.
- **Deux fenêtres** : la sortie projecteur, sans aucune interface, et la fenêtre opérateur (préparation, live,
  statistiques, débogage, looks, voyant de santé).
- **Tient la nuit** : superviseur qui relance l'application après un plantage ou un gel, sauvegarde continue et
  reprise au cue en cours, journal de session et rejeu déterministe pour comprendre un incident.
- **Pensé pour le public** : limiteur photosensible (WCAG 2.3.1) en deux étages, un budget unique de flashs pour tout
  l'écran puis un verrou final qui mesure l'image affichée ; look de secours, blackout.
- **Optimisé GPU** : culling, monde streamé par tronçons recyclés, qualité adaptative.

Le détail de chaque garantie et du test qui la tient est dans [`docs/PANNES.md`](docs/PANNES.md).

## Documentation

| Document | Contenu |
| --- | --- |
| [`docs/ETAT.md`](docs/ETAT.md) | Où en est le projet, décisions à prendre, vérifications sur le matériel cible |
| [`docs/guide-operateur.md`](docs/guide-operateur.md) | Préparer et jouer une soirée |
| [`docs/PANNES.md`](docs/PANNES.md) | Pannes, replis, tests qui les couvrent, banc manuel avant un grand soir |
| [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) | Choix techniques, pipeline audio/MIDI, rendu, modèle Événement → Créneau → Cue → Look |
| [`docs/endurance.md`](docs/endurance.md), [`docs/osc.md`](docs/osc.md), [`docs/ableton-link.md`](docs/ableton-link.md), [`docs/sonde.md`](docs/sonde.md), [`docs/distribution.md`](docs/distribution.md) | Endurance, OSC, Link, sonde de test, paquets et mises à jour |
| [`docs/TASKS.md`](docs/TASKS.md), [`docs/tasks/`](docs/tasks/) | Découpage en tâches J (orchestrateur) et fiches |
| [`docs/worldbuilding/`](docs/worldbuilding/) | Direction artistique et chantiers visuels |
| [`CLAUDE.md`](CLAUDE.md), [`.claude/skills/`](.claude/skills/) | Règles du dépôt et savoir-faire (Rust, Bevy, audio, MIDI, show, rendu, sécurité en live, journaux) |

## Prérequis

- **Rust stable** récent ([rustup](https://rustup.rs) ; version fixée par `rust-toolchain.toml`).
- **Linux** : `sudo apt install libasound2-dev libudev-dev libxkbcommon-dev libwayland-dev pkg-config`
- **macOS** : Xcode Command Line Tools.
- **Windows** : Visual Studio Build Tools (C++). Pour relier un logiciel de mix sur la même machine :
  [loopMIDI](https://www.tobias-erichsen.de/software/loopmidi.html).
- Outils conseillés : `cargo install cargo-nextest cargo-deny cargo-outdated`.

## Lancer

```bash
cargo run -p cyber-funk                                   # projecteur + opérateur (superviseur actif en release)
cargo run -p cyber-funk -- --windowed                     # projecteur en fenêtre (développement)
cargo run -p cyber-funk -- --show assets/shows/demo.ron   # ouvrir une soirée
cargo run -p cyber-funk --features osc -- --osc 127.0.0.1:9000   # entrée OSC (docs/osc.md)
cargo run -p cyber-funk --features dev                    # rechargement à chaud, liaison dynamique de Bevy
cargo run -p cyber-funk -- --help                         # toutes les options
```

Options utiles hors soirée (détail : `--help`) :

| Option | Rôle |
| --- | --- |
| `--no-operator` | sans fenêtre opérateur : pas de séquence d'ouverture, le show joue d'emblée |
| `--no-supervisor` / `--supervisor` | sans superviseur (défaut en développement) / avec (défaut en release) |
| `--replay logs/session-…` | rejoue l'enregistrement d'une session sans fenêtre : code 0 trace identique, 1 écart, 2 rien à rejouer |
| `--replay … --replay-render` | le même rejeu dans l'application complète, au pas de temps enregistré |
| `--rehearse <dossier>` | répétition filmée : la vraie séquence au pas fixe, captures et `luma.csv`, fermeture seule (code 0) |
| `--soak <heures>`, `--soak-report <csv>` | endurance et son verdict (`docs/endurance.md`) |
| `--self-check` | autocontrôle sans fenêtre (lancé par la release) |

Variables d'environnement de mesure (développement) : `CF_MUTE`, `CF_GLOW_PEAK`, `CF_GLOW_RAW` (élimination des
sources de flashs, skill `live-safety`), `CF_REHEARSE_RUN_S`, `CF_REHEARSE_EVERY_S`, `CF_REHEARSE_STEP_S` (répétition).

Journaux de session : `logs/` (développement), lus avec `python3 tools/debuglog/dbg.py` (skill `debug-logs`).

## Développer

```bash
cargo fmt --all
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo nextest run --workspace        # ou cargo test --workspace --all-features
cargo deny check
```

Les règles (dont le nettoyage du dossier `target`) sont dans [`CLAUDE.md`](CLAUDE.md).

## Organisation

```
crates/
  cf-audio        capture, lecture des démos, sortie cadencée          ┐
  cf-analysis     kicks, tempo, sections                                │ logique pure,
  cf-control      clavier, MIDI, clock, Link, OSC                       │ sans Bevy
  cf-show         modèle du show, chef du spectacle, limiteur, rejeu    │
  cf-debuglog     journal de session, battement de cœur, watchdog       ┘
  cf-runtime      Bevy sans rendu : ordre de l'image, chef du spectacle, audio et signaux, journal, santé
  cf-render       couches, post-process, verrou final, culling, streaming, qualité, palettes
  cf-cinema       réalisateur caméra
  cf-world-neon   la ville de Sillage, séquences d'ouverture et de passation
  cf-operator     fenêtre opérateur (egui)
  cf-probe*       sonde de test (MCP)
  cyber-funk      binaire : superviseur, reprise, modes de mesure
assets/           modèles, shaders, musiques de démo (libres), looks, shows
tools/            journaux (debuglog), calibration du verrou (flashcal), références Sillage, outils des modèles
docs/             état, architecture, pannes, guides, tâches
```

## Musiques

Seules des pistes à licence libre sont versionnées (`assets/music/`, licences dans `assets/music/LICENCES.md`).
Pour tester avec vos propres morceaux, déposez-les dans `assets/music/local/`, ignoré par git.

## Licence

À définir.
