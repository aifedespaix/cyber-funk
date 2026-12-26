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
| 2 | Sauvegarde continue + reprise directe | ✅ ffa18d4 | `cf-runtime/src/show/autosave.rs`, `cyber-funk/src/resume.rs` |
| 3 | Limiteur photosensible global (budget unique) | ✅ f85f79f | `cf_show::limiter::budget`, `cf_runtime::FlashBudget` |
| 4 | Verrou final mesuré | ✅ 566daed | `cf_show::limiter::{meter, ceiling}`, passes `cf_flash_*` |
| 5 | Rejeu déterministe + voyant de santé | ✅ f79916d | `cf_show::replay`, `cf_runtime::health` |
| 6 | Contenu sous le verrou (accent borné, sortie audio cadencée, bilan) | ✅ partiel 46e92b3, c811abc | `glow.rs`, `cf_audio::PacedOutput`, `flash.summary` |
| 6b | Contenu en champ proche (façades proches, caméra, flou, gouttes) | ⬜ **décision du propriétaire** | banc : point 10 de `PANNES.md` |
| 7 | Hygiène (répétition qui se ferme, seuils d'images lentes, une source d'état, racine, README, disque) | ✅ a25be75, 572c18a | `cyber-funk/src/rehearse/script.rs`, `cf_debuglog::frame` |
| 8 | Découpage de `cf-render` (runtime / rendu) et contrat monde ↔ signaux | ✅ 4e4b577, 1d8c527 | `crates/cf-runtime`, `cf_runtime::feedback`, `cf_runtime::audio::world`, `cf-world-neon/tests/world_signals_contract.rs` |
| 9 | Fin du découpage (état du monde dans le runtime, contrat étendu à `cf-cinema`) et dette de taille soldée | ✅ ce commit | `cf-runtime/src/{active_events,timeline,district,…}.rs`, `cyber-funk/tests/file_size_contract.rs` |

Mesure de référence de l'étape 6 (répétition `demo.ron`, 1280 × 720) : plafond engagé 93 % du temps, 1,81 flash/s hors
drop. Cible : < 5 % et ≤ 1 flash/s. Cause dominante : défilement des façades proches, puis gouttes sur l'objectif.
Répétitions de l'étape 8 (départ direct, 25 s, 3 drops OSC envoyés à l'horloge murale, donc pas aux mêmes instants
d'une répétition à l'autre) : avant le découpage 73,5 % plafonné, 1,62 flash/s hors drop ; après 83 %, 1,66 flash/s.
L'écart vient des drops (entrées différentes). Sur la **même** entrée (`--replay-render` de la session d'avant, les deux
binaires lancés ensemble) : ancien 95,7 % plafonné, 2,12 flash/s hors drop ; nouveau 96,0 %, 1,94 flash/s ; chef du
spectacle identique dans les deux (`replay.result` : 502/502 images). Le reste de l'écart est le bruit du verrou d'une
exécution à l'autre (la lecture des mesures GPU arrive avec 2 à 4 images de retard selon la charge de la machine), pas
un changement de contenu : le monde lit les mêmes valeurs qu'avant. L'étape 6b reste la seule voie vers la cible.

### Étape 8 : ce qui a été fait

- **`cf-runtime`** (nouveau crate, Bevy sans rendu, tourne sous `MinimalPlugins`) : `CfSet`/`CorePlugin`, horloge de
  simulation, pont audio et `FilteredSignals`, contrôles, chef du spectacle (`show` : séquence, sauvegarde, enregistrement,
  rejeu rendu), `run`, journal (`DebugLog`), santé, budget de flashs, `AppState`/`show_may_run`, `CurrentShowFx`.
  `cf-render` garde couches, post-process et verrou final, culling, streaming, qualité, palettes, préchauffe, titres,
  diagnostics, et les ressources partagées du monde (événements, quartiers, réglages, réglages opérateur).
- **Frontière** : le runtime ne dépend jamais du rendu. Retour du rendu : `cf_runtime::feedback::{FrameFeedback,
  LockFeedback}` (écrits par les diagnostics et le verrou final, lus en `Option` par la santé et le battement de cœur).
- **Contrat monde ↔ signaux** : `WorldAudio` (paramètre de système) / `WorldEnergy` (14 champs d'énergie) ; plus aucun
  `AudioFeatures` dans le code de production de `cf-world-neon` (55 lectures dans 25 fichiers migrées ; cliquet
  `world_signals_contract.rs`, liste vide). Effet de bord : 5 faux positifs retirés de `rhythm_allowlist.txt`.
- **Rejeu** : la session enregistrée avant le découpage rejoue « trace identique » avec l'ancien et le nouveau binaire,
  et celle d'après aussi (code 0 dans les quatre cas).
- Au passage : l'`AssetPlugin` suit `--assets-dir` (police des titres trouvée quand on lance le binaire directement) ;
  la répétition attend sa dernière capture avant de fermer (plus de « closed channel » au journal).
- Dette de taille laissée par l'étape : soldée à l'étape 9.

### Étape 9 : ce qui a été fait

- **État partagé du monde dans `cf-runtime`** : les 16 modules restés dans `cf-render` sans lien avec la scène ni le GPU
  y passent tels quels (registre et journal des événements, catalogue, timeline, quartiers et affinités, conduite
  manuelle, automatismes, météo, choix de la voiture, réglages de façade et de graffitis, catalogue des panneaux, bac à
  sable, écrans, autocontrôle des ordonnancements) ; 76 fichiers consommateurs repointés sur `cf_runtime::…`. Seule
  attache au rendu : la timeline s'ordonnait après `WorldSet::Chunks` ; elle se range désormais dans
  `cf_runtime::TimelineSet`, que `WorldCorePlugin` place après les tronçons. `cf-render` ne garde que ce qui dessine.
- **Contrat monde ↔ signaux étendu à `cf-cinema`** : le réalisateur ne lisait déjà plus `AudioFeatures` en production
  (son audio arrive par `CinemaWorld`, rempli par le monde depuis `WorldEnergy`, et par `FilteredSignals`) ; restait la
  dépendance à `cf-analysis` pour `Section`, désormais prise de `cf_runtime::audio`. `cf-analysis` n'est plus qu'une
  dépendance de développement de `cf-cinema`. Le cliquet `world_signals_contract.rs` couvre les deux crates (liste
  vide) et vérifie que `cf-cinema` ne dépend pas de `cf-analysis`.
- **Dette de taille soldée** : 12 fichiers de production au-dessus de 400 lignes découpés (modules enfants qui gardent
  l'accès aux champs privés, ou frères) : `car/systems.rs` → `settings`, `systems`, `lights` ; `drone_tour` → `plan`,
  `aim` ; `traffic/director.rs` → `access`, `pick` ; `traffic/systems.rs` → `publish` ; `signs/systems.rs` → `draw` ;
  `signs/ads.rs` → `catalogue` (données) ; `signs/road.rs` → `query` ; `pilot/drive.rs` → `moves` ;
  `flight/machine.rs` → `motion` ; `cf-show` `density.rs` → `tuning`, `limiter/budget.rs` → `report` ;
  `cf-debuglog` `recorder.rs` → `line`, `threads`. Aucun changement de logique.
- **Cliquet de taille** `crates/cyber-funk/tests/file_size_contract.rs` (liste `file_size_allowlist.txt`, vide, données
  seulement) : compte jusqu'au premier `#[cfg(test)] mod x {` en tête de ligne. Une déclaration `#[cfg(test)] mod x;`
  ne coupe plus le compte, ni dans ce cliquet ni dans `glow_contract.rs` et `world_signals_contract.rs` (elle aurait
  caché le code qui la suit ; aucune victime trouvée). L'entrée de `glow_allowlist.txt` pour le flash du trafic suit
  la lecture vers `traffic/publish.rs`.
- **Rejeu** : session enregistrée par l'ancien binaire (répétition, 25 s, 1 drop : les deux autres sont arrivés après la
  fin) → `--replay` identique avec les deux binaires, `--replay-render` identique (505/505 images) deux fois avec
  chacun. Session enregistrée par le nouveau binaire (3 drops) → `--replay` identique avec les deux, `--replay-render`
  de l'ancien binaire identique (505/505).
- **Bruit du verrou** (même entrée, `--replay-render`, bilan `flash.summary`) : ancien binaire 85,1 % plafonné et
  1,72 flash/s hors drop, puis 91,2 % et 1,64 ; nouveau 95,7 % et 1,81, puis 89,6 % et 1,68. L'écart entre deux
  exécutions du même binaire (6 points, 0,08 flash/s) couvre celui entre binaires : pas de changement de contenu, comme
  attendu d'un découpage sans logique nouvelle. Répétition du nouveau binaire (3 drops) : 82,7 % plafonné,
  1,71 flash/s hors drop ; fermeture propre (code 0), `dbg.py crash` « fermeture propre », 51 captures non noires.

## Réalisme (retour du propriétaire du 2026-12-26)

- **Voiture, façades** : faites (7725c1f, fb17d68).
- **Route mouillée** : faite. Voile des phares retiré (les cônes de lumière s'effacent près de l'œil, flaque et cônes
  affaiblis) ; flaques à rive franche et film rugueux ; l'eau reflète les vraies tours du premier rang
  (`road/street.rs`, `road_water.wesl`), le soleil, les panneaux et la silhouette de la voiture. La chaussée garde un
  fond d'humidité entre les averses (`DAMP_FLOOR` = 0,35 dans `road/systems.rs` ; 0 : elle sèche entièrement).
- **Pluie** : faite. Les gouttes n'étaient jamais dessinées (Bevy recalculait leur volume en un point : `NoAutoAabb`).
  Trois rideaux de traits, éclaboussures, impacts irréguliers sur la chaussée, gouttes d'objectif discrètes. Reste : les
  embruns derrière la voiture se voient à peine ; `atmosphere/dust.rs` pose son volume de la même façon, à vérifier.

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
