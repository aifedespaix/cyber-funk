# État du projet

> **Seule source d'état du dépôt** (hors `docs/TASKS.md`, tenu par l'orchestrateur). Un statut ne se recopie pas
> ailleurs : le README, les skills et les autres documents renvoient ici. Les documents datés (`ETAT-TACHES-J.md`,
> `REVUE-*.md`, journal de `worldbuilding/CHANTIERS.md`) sont l'**historique** et les preuves : ils ne font pas foi pour
> l'état courant.

Où vit chaque état :

| Quoi | Source qui fait foi |
| --- | --- |
| Tâches J (statut officiel, modèle, vagues) | `docs/TASKS.md` (orchestrateur ; en retard sur le tableau ci-dessous tant qu'il n'est pas resynchronisé) |
| Chantiers visuels C1-C9, R1-R2 | tableau d'état de `docs/worldbuilding/CHANTIERS.md` (plan terminé) |
| Chantiers « prêt pour le live », tâches J ouvertes, décisions, vérifications humaines | **ce fichier** |
| Couverture des pannes par les tests, banc manuel, limites connues | `docs/PANNES.md` (pas un statut : ce qui est testé et comment) |

## Prêt pour le live (feuille de route issue de l'audit)

| # | Chantier | État | Où |
| --- | --- | --- | --- |
| 1 | Superviseur de processus (gel → code 75, relance) | ✅ 88f2e92 | `crates/cyber-funk/src/supervisor.rs` |
| 2 | Sauvegarde continue + reprise directe | ✅ ffa18d4 | `cf-render/src/show/autosave.rs`, `cyber-funk/src/resume.rs` |
| 3 | Limiteur photosensible global (budget unique) | ✅ f85f79f | `cf_show::limiter::budget`, `cf_render::FlashBudget` |
| 4 | Verrou final mesuré | ✅ 566daed | `cf_show::limiter::{meter, ceiling}`, passes `cf_flash_*` |
| 5 | Rejeu déterministe + voyant de santé | ✅ f79916d | `cf_show::replay`, `cf_render::health` |
| 6 | Contenu sous le verrou (accent borné, sortie audio cadencée, bilan) | ✅ partiel 46e92b3, c811abc | `glow.rs`, `cf_audio::PacedOutput`, `flash.summary` |
| 6b | Contenu en champ proche (façades proches, caméra, flou, gouttes) | ⬜ **décision du propriétaire** | banc : point 10 de `PANNES.md` |
| 7 | Hygiène (répétition qui se ferme, seuils d'images lentes, une source d'état, racine, README, disque) | ✅ | ce commit |
| 8 | Découpage de `cf-render` (runtime / rendu) et contrat monde ↔ signaux | ⬜ | — |

Mesure de référence de l'étape 6 (répétition `demo.ron`, 1280 × 720) : plafond engagé 93 % du temps, 1,81 flash/s hors
drop. Cible : < 5 % et ≤ 1 flash/s. Cause dominante : défilement des façades proches, puis gouttes sur l'objectif.

## Tâches J ouvertes (état réel)

| Tâche | État | Reste |
| --- | --- | --- |
| J3-04 Ableton Link | partiel | test réel sur réseau local ; licence (ci-dessous) |
| J3-05 Entrée OSC | fait | — |
| J5-05 (correction) budget de flashs partagé | fait (étape 3) | — |
| J8-03 Éditeur de looks | fait | validation à l'œil sur le projecteur |
| J9-01 Endurance | partiel | 6 h réelles sur la machine cible (`docs/endurance.md`) |
| J9-02 Pannes et replis | fait sans matériel | banc manuel de `PANNES.md` sur la machine de soirée |
| J9-03 / J9-06 Distribution | partiel | installation testée sur chaque OS, clés de signature (humain) |
| J9-04 Guide de l'opérateur | partiel | relecture humaine |
| J9-05 Campagne de performance | reste | **machine cible requise** |

## Décisions du propriétaire

- **Licence Link** : `rusty_link` est GPL-2.0-or-later. Exception limitée dans `deny.toml`, feature `link` désactivée
  par défaut. À trancher avant toute distribution avec Link.
- **Licence de la CyberCar** : inconnue, à régler avant toute distribution (`assets/` est embarqué).
- **Étape 6b** : direction artistique du champ proche (voir ci-dessus).

## À vérifier par un humain sur le matériel cible

- Banc manuel de `docs/PANNES.md` (audio, clock, contrôleur, processus tué, reprise, flashs, rejeu, contenu).
- Dernière colonne du tableau d'état de `docs/worldbuilding/CHANTIERS.md` (cadence, bloom, couleurs projecteur, vraie
  entrée audio, MIDI réel, Link sur réseau local).

## Ménage manuel

Branches de sauvegarde dont tout le contenu utile est dans `main` (suppression automatique refusée par le garde-fou) :
`wip/C5-C6-ville`, `wip/taches-J`, `wip/revue-J`, `wip/C7-tunnel`, `wip/C9-mise-en-scene`, `wip/revue-C8-C9`,
`wip/suites-revue-C8-C9`, `wip/ameliorations-perf`.
