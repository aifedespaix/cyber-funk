---
name: live-safety
description: Use for anything that affects reliability or audience safety during a live cyber-funk show - photosensitive flash limiter (WCAG 2.3.1), panic/blackout/safe look, source loss fallbacks, autosave and crash resume, asset/shader preloading, soak tests.
---

# Sécurité en live

Un plantage ou un flash dangereux devant 500 personnes n'a pas de « on corrige au prochain commit ».

## Limiteur photosensible 🔴

Portage de `engine/show-fx-limiter.ts`. Garanties, testées par propriétés (`proptest`) :

- au plus **3 flashs par seconde glissante** ;
- aucune variation de luminance plus rapide que `MIN_FADE = 0,08 s` (montée comme descente) ;
- pic de flash plein écran ≤ `MAX_FLASH_PEAK = 0,4`, vague de changement ≤ `MAX_SWEEP_PEAK = 0,14` ;
- écart minimal 0,25 s entre deux départs ;
- **jamais de rouge saturé plein écran** (`defuseRed`) ;
- rien du tout quand les flashs sont coupés (`FlashKill`) ou en mode respiration.

Tout effet de luminance plein écran (flash, strobe, vague, blackout qui se rallume) passe par lui, **en dernier**,
quelle que soit la demande (look, macro, opérateur).

**Un seul budget pour tout l'écran.** Chaque effet garde son `FlashLimiter` (enveloppe, plafond, pentes), mais le relie
au budget unique (`FlashLimiter::link(gate, FlashSource::…)`, guichet `cf_render::FlashBudget::gate()`, idempotent, à
appeler dans le système de l'effet à chaque image). Un départ exige le jeton de l'écran : au plus un par image, 3 par
seconde glissante, écart ≥ 0,25 s, rien en FlashKill/respiration. Priorités par réservation : drop > look/macro/coupe
caméra > monde ; refusé, l'effet joue **sans flash** (pas de file d'attente). Le budget est servi en `CfSet::Present`
(`FlashServe`), avant le post-process ; logique pure dans `cf_show::limiter::budget` (proptest
`tests/flash_budget_props.rs`). Les coupes caméra dont la luminance estimée (part de ciel × palette,
`cf_cinema::director::luma`) varie de plus de `CUT_FLASH_DELTA` y comptent aussi ; refusées, elles deviennent un fondu.
Journal : `flash.denied`, une ligne par seconde (compte, motif, source la plus refusée, départs). **Un nouvel effet qui
flashe sans `link` échappe au budget : c'est un bug.**

## Replis

- `Blackout` : fondu vers le noir en ≥ `MIN_FADE`, sortie par fondu aussi.
- `SafeLook` : look calme toujours préchargé ; utilisé automatiquement si un look échoue au chargement.
- Perte du MIDI Clock > 2 s → tempo audio ; perte de l'audio → le monde ralentit en douceur (`live = false`).
- Perte d'un contrôleur MIDI : reconnexion automatique par nom, le clavier reste toujours actif.
- Panique d'un système (bug) : attrapée au niveau du système quand c'est possible, journalisée, le show continue
  avec le système désactivé plutôt que de quitter.

## Sauvegarde et reprise

- État courant (créneau, cue, temps écoulé, macros, graine RNG, DJ armé) écrit toutes les 5 s d'un show armé dans
  `<données>/cyber-funk/reprise.ron`, **écriture atomique** (fichier temporaire + `rename`). Branché dans
  `cf-render/src/show/autosave.rs` : capture pure sur le fil d'image, I/O **uniquement** sur le fil `cf-autosave`
  (canal borné, `try_send` : un disque lent saute une sauvegarde, jamais une image). Effacée à l'arrêt du show
  (`Stopping`) et à la fermeture propre (`AppExit::Success`) ; gardée sur une sortie en erreur.
- Au démarrage (`cyber-funk/src/resume.rs`), si une sauvegarde du même événement a moins de 15 min (fenêtre de
  Sillage) : relance du superviseur → reprise **d'office** (`RunOrder::Resume` : pas d'ouverture, quartier levé) ;
  lancement manuel → reprise **proposée** en un clic. Journal : `show.resume` (`resumed`, slot, cue, `age_s`, ou
  `reason`). Pas de sauvegarde en `--soak`, `--rehearse`, `--self-check`.

## Préchargement

À l'ouverture d'un show : charger tous les assets référencés par toutes les listes de cues, compiler tous les
pipelines (scène de préchauffe hors écran), générer les textures procédurales (enseignes, glyphes). Afficher la
progression. **Rien ne se charge pendant le show.** Un asset manquant est signalé à l'ouverture, pas au moment du cue.

## Tests d'endurance

- Simulation accélérée de 6 h (logique seule) : mémoire stable, pas de dérive d'horloge, compteurs bornés.
- Test réel de 6 h avec rendu : courbe mémoire CPU/GPU plate après le premier quart d'heure, aucune image > 50 ms
  hors changement de DJ.
