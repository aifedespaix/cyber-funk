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
| C5+C6 Ville procédurale (distribution, archétypes, habillage) | 🟨 poussé (dea4166) | 3 quartiers (Monolithes, Ruche, Fonderie), Voronoï, 30 archétypes, déformations, sockets, caténaires ; budgets tenus. **Reste** : shaders des 30 visuels, limiteur des motifs/balises, captures (`facade_deform.wesl` jamais compilé par Bevy). Reprise en cours. |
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

## Reste à faire (ordre prévu)

1. C7 Tunnel « Hyper-Transit », événements, LOD et culling.
2. C8 Personnages et tenues (lecteur GLB statique : pas d'animation de squelette).
3. C9 Mise en scène et signatures.
4. J9-04 guide opérateur : relecture humaine ; J9-05 campagne de perf : **machine cible requise**.
5. J9-03/J9-06 : installation testée sur chaque OS, clés de signature (humain).

## Décision à prendre par le propriétaire

- **Licence Link** : `rusty_link` est GPL-2.0-or-later. Exception limitée dans `deny.toml`, feature `link`
  désactivée par défaut. À trancher avant toute distribution avec Link.
- Licence de la CyberCar (inchangé).

## À vérifier par un humain sur le matériel cible

Voir la dernière colonne du tableau d'état de `CHANTIERS.md` (cadence, bloom, couleurs projecteur, vraie entrée
audio, MIDI réel, Link sur réseau local).
