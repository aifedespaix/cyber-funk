# Récapitulatif des chantiers (session autonome du 2026-11-27)

Mis à jour au fil de la session. Détail : `docs/worldbuilding/CHANTIERS.md` (chantiers visuels C/R) et
`docs/TASKS.md` (tâches J ; état réel audité dans `docs/ETAT-TACHES-J.md`).

## Déjà fait avant cette session

- Tâches J0 à J8 : presque toutes ✅ (voir `docs/TASKS.md`).
- Chantiers visuels : C1 Signaux et dramaturgie, C2 Image finale, C3 Atmosphère, C4 Sol/façades/matériaux ✅.
- R1 Contrat rythmique, R2 Sonde de test (MCP `cf-probe`, mesure de synchro musique/image) ✅.

## Lancé dans cette session

| Chantier | Statut | Notes |
|---|---|---|
| C5+C6 Ville procédurale (distribution, archétypes, habillage) | ✅ (457a428) | 3 quartiers, 30 archétypes, 30 visuels (hologrammes, enseignes, graffitis), caténaires, enseignes et balises par le limiteur, captures `docs/captures/C5`, `C6`. À juger sur matériel : coût GPU des visuels en Ruche, bloom, couleurs. |
| C7 Tunnel, événements, LOD et culling | ✅ (6996f6b) | Quartier `Tunnel` (tube 1,9 km / plaine), 5 événements EV1-EV5 sous limiteur (`hyper:*`), portée de vue coupée par la brume, LOD des câbles, captures `docs/captures/C7`. Ouverts : occlusion, pool de 16 320 pièces, collisions ~160 m, pas de coup de focale, LOD pas appliqué à la ville C5. |
| C8 Personnages et tenues | ✅ (3c0a2c1) | Concept tranché : pas de foule ni squelette ; 10 tenues = variantes du matériau des pilotes (coutures lumineuses procédurales), rubans de tissu au vertex, une cape Verlet. Sous limiteur. Captures `docs/captures/C8`. Non faits : vapeur du masque, pistons, clous LED, visage étoilé. À juger : lisibilité à 20 m ; motos presque blanches dans `outfit_demo` (éclairage de démo ?). |
| C9 Mise en scène et signatures | ✅ (d43df52) | Caméra bornée (60°/s, 180°/s²), tremblement, coup de focale + FOV d'hyperdrive, budget de mise en scène (`cf-show/src/stage.rs`), balayage temporel, pli du monde, colosse holographique. Captures `docs/captures/C9`. À juger : ~55 recalages de caméra / 10 min, lisibilité du colosse. |
| Vague d'amélioration | ✅ (42ed608) | Pool 16 320 → 9 600 pièces ; collisions ÷10 à ÷50 (Ruche 530 → 11 µs) ; trafic/enseignes/repères coupés dans le tube ; paroi du tube solide ; LOD de la ville (−35 % de pièces en Ruche) ; occlusion des façades (1 440 / 5 586). Non fait : silhouettes d'horizon (exigerait d'allouer en show). |
| Tâches J ouvertes + corrections de revue | ✅ poussé (82231eb) | J8-03 éditeur de looks ✅, J3-05 OSC ✅, J3-04 Link partiel (test réel à faire), J9-01 verdict `--soak-report` (6 h réelles à faire) ; corrections `collides`, `dj_on_ads`, cascades opérateur ✅. Détail : `docs/ETAT-TACHES-J.md` |

## Revue critique du lot J (a2ce9eb)

- L'éditeur de looks pouvait encore modifier un show qui tourne (mode lu avec une image de retard) : corrigé, double garde
  (`looks::follow` + `show_retouchable` dans cf-render). Boutons de l'éditeur inertes en Live.
- OSC non borné (`/cf/nudge 1e30`, NaN qui allumait blackout/flashkill) : borné.
- Verdict d'endurance qui échouait toujours (images lentes du chargement) : corrigé.
- Fichiers > 400 lignes découpés. Détail : section « Revue du 2026-11-28 » de `docs/ETAT-TACHES-J.md`.

## Incident

Les deux agents ont été coupés par la limite hebdomadaire d'API (2026-11-27). Leur travail non vérifié est
sauvegardé sur les branches `wip/C5-C6-ville` et `wip/taches-J` ; ils ont été relancés le 2026-11-28.

## Revue critique C8-C9 (d5a057f)

7 bugs corrigés : saut du temps musical au seuil `grid_trust` (nouvelle horloge continue `BeatClock`), pli qui
divergeait en NaN sur images longues, os du colosse deux fois trop longs, saut de lumière du colosse hors limiteur,
cape non reposée au recyclage de moto, vent aberrant à la renaissance, NaN de caméra. Détail : `docs/REVUE-C8-C9.md`.
Suites faites (9f1453a) : budget de mise en scène remis à zéro à la passation de DJ (testé), captures du colosse refaites
(scène 31 rapprochée).

## Revue critique C5-C7 (9bff94c)

Arches restées cachées (mais solides) après la sortie du tube : corrigé. `replan_all` étalé sur plusieurs images
(8 tronçons par passe, plus proche d'abord). `debug_assert!` qui pouvait faire paniquer un build debug en show : retiré.
Proptest de greffe B04 corrigé. Détail : `docs/REVUE-C5-C7.md`. Gain réel en temps d'image non mesuré (pas d'écran).

## Pli du monde, éléments restants (6fa01d4)

**Bug C9 corrigé** : depuis C9, la route disparaissait quand le monde se pliait (plan de 4 coins plié en corde à 85 m).
Route, brume et voiles subdivisés (≤ 15 m), passe de profondeur pliée, faisceaux, traînées du trafic, pluie pliés.
Ciel volontairement non plié (à l'infini). Captures `docs/captures/C9/08` à `12`.

Suite (df59700 à d3d815a) : anneaux et gerbe du drop, astres, panneaux du trafic (grille 3 × 3) et graffitis holo
sont pliés au vertex. La voiture, l'enseigne et le portique du DJ sont posés sur le monde plié par un déplacement
rigide (`atmosphere::rigid`). Les cônes des faisceaux sont découpés en 8 tranches. L'agent a été coupé par la limite
d'usage avant les captures : tout a été revérifié ensuite (fmt, clippy, 2 768 tests verts). Ces objets ne sont pas
encore vérifiés à l'image, seulement par les tests.

## Plan visuel C1-C9 : terminé

## Reste à faire

4. J9-04 guide opérateur : relecture humaine ; J9-05 campagne de perf : **machine cible requise**.
5. J9-03/J9-06 : installation testée sur chaque OS, clés de signature (humain).

## Décision à prendre par le propriétaire

- **Licence Link** : `rusty_link` est GPL-2.0-or-later. Exception limitée dans `deny.toml`, feature `link`
  désactivée par défaut. À trancher avant toute distribution avec Link.
- Licence de la CyberCar (inchangé).

## À vérifier par un humain sur le matériel cible

Voir la dernière colonne du tableau d'état de `CHANTIERS.md` (cadence, bloom, couleurs projecteur, vraie entrée
audio, MIDI réel, Link sur réseau local).

## Branches à supprimer à la main

`wip/C5-C6-ville`, `wip/taches-J`, `wip/revue-J`, `wip/C7-tunnel`, `wip/C9-mise-en-scene`, `wip/revue-C8-C9`,
`wip/suites-revue-C8-C9`, `wip/ameliorations-perf` : sauvegardes de reprise, tout leur contenu utile est dans `main`
(la suppression automatique a été refusée par le garde-fou).
