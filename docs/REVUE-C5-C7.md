# Revue critique C5+C6, C7 et « Points ouverts C5-C7 »

Relecture du 2026-11-29, sur `origin/main` à `2c59905`. Périmètre : ville procédurale (C5+C6), Hyper-Transit (C7 :
tunnel, EV1 à EV5, LOD, culling), et la vague d'amélioration (pool partagé, `city/hits.rs`, `TubeCut`, paroi du tube,
`thin_city`, occlusion). Les shaders du pli du monde (`atmo_fold` : faisceaux, ciel, météo, traînées) n'ont pas été
touchés (travail parallèle).

## Constats corrigés

### 1. Les arches restaient cachées après la sortie du tube (bug confirmé)

`cull_tunnel` cachait les six pavés des arches au cœur du tube, mais rien ne les rendait : `update_arches` n'écrit leur
`Visibility` que quand `RoutePlan` ou `NeonWorld` changent, c'est-à-dire quand une arche entre ou sort de la fenêtre
(une cellule de 1 900 m). Une arche présente dans la fenêtre à la sortie du tube restait invisible jusqu'à sa sortie de
la fenêtre, tout en restant percutable (« ce qu'on voit est ce qu'on percute » rompu) ; deux écrivains pour une même
`Visibility`, contre la règle que la coupe du tube s'était donnée.

**Correction** : `update_arches` est le seul écrivain ; il lit `TubeCut` (une image de retard, comme les enseignes, le
trafic et les immeubles-repères) et repasse quand la coupe change. Le bloc des arches est retiré de `cull_tunnel`.
**Test** : `tests/hyper_transit.rs::les_arches_reviennent_a_la_sortie_du_tube` (trois tubes et leurs plaines : arche
cachée dans une rangée coupée, dessinée partout ailleurs). Sans la correction, il échoue : l'arche en z ≈ −1 203 m reste
cachée hors de la coupe.

Écart noté, non corrigé (hors périmètre de la revue, décision de direction artistique) : une arche dont le pont tombe
dans une rangée de tube reste dessinée tant que la rangée l'est, donc **dans** le tube (C7 ne la cachait que dans la
courte zone où aucune bouche n'est en vue). Si cela se voit en capture, ne pas poser d'arche dans les rangées
`Zone::Tube` (`route::bridges`), plutôt que de la cacher.

### 2. `replan_all` d'un coup : accroc de ~16 ms en debug dans la Ruche (point ouvert)

**Correction** : `World::REPLANS_PER_PASS` (sans borne par défaut, contrat de `cf-render` inchangé) ; `NeonWorld` le
fixe à 8. Les re-tirages (`replan`, `replan_all`) vont dans une file `pending` ; `promote_replans` (`streaming/apply.rs`)
en promeut au plus 8 par passe, du tronçon du point suivi vers les bords (le premier plan change d'abord). Un tronçon
qui entre est toujours rempli tout de suite et solde son re-tirage sans entamer le budget ; un tronçon qui sort avant
son tour n'est pas re-tiré. Les familles partagées ne rendent que les emplacements remplis à la passe (les autres gardent
leurs pièces, valides). Coût : ~1,5 ms en debug par image, la fenêtre entière en ~11 images (0,2 s).
`ChunkStream::replans_pending` expose la file.
**Tests** : `cf-render/tests/world_contract.rs::replan_all_s_etale_le_premier_plan_d_abord` (4 par passe, voisins de la
voiture d'abord, tronçon entrant en plus du budget, chaque tronçon re-tiré une fois) ; `tests/city.rs` attend la file vide.

Conséquence assumée : pendant ces ~11 images, la logique (collisions, toits, façades : fonctions pures de la
configuration) a déjà la nouvelle configuration alors que des rangées lointaines montrent encore l'ancienne. Le premier
plan est re-tiré dès la première image, donc l'écart ne concerne que des rangées à plus de ~100 m.

### 3. `debug_assert!` dans `city/hits.rs` (règle 2)

Plus de 4 quartiers procéduraux autour d'un point (requête de façade à grande marge `z`, relèves de DJ rapprochées)
faisait paniquer un build debug en plein show. `MAX_IDS` passe à 8, l'assertion est retirée (le surplus est ignoré).

### 4. Propriété d'emprise rouge par tirage (hors périmètre, corrigé parce qu'il cassait le vert)

`archetypes::tests::les_pieces_tiennent_dans_l_emprise` a tiré B04 (Tour Parasite) avec une emprise large et basse
(R = 29 m, H = 9,8 m) : le dernier greffon montait à 16,9 m pour une borne de 1,5·H + 2. Taille des greffons bornée à
`0,6·H + 2` ; jamais atteinte dans la Ruche (R ≤ 15 m, H ≥ 8 m), donc instantanés inchangés. Le cas est gardé dans
`proptest-regressions`.

## Garde-fous ajoutés (invariants non testés dont dépend le code)

- **Index des collisions et troncature des rangées** : `hits::visit_hitboxes` rend tout bâtiment gardé par la rangée de
  son site sans refaire la rangée ; si une rangée tronquait ses bâtiments (`MAX_CITY_BUILDINGS`, `MAX_CANDIDATES`) ou
  leurs corps (`MAX_CITY_PARTS`), un bâtiment non dessiné serait percuté. Mesuré : au plus 16 bâtiments et 128 pièces de
  corps par rangée (Ruche), jamais de troncature. Test `city::tests::une_rangee_ne_tronque_jamais_ses_batiments` (chaque
  quartier seul, toutes variantes, et les dégradés Ruche→Monolithes, Ruche→Fonderie, Monolithes→Fonderie).
- **Pièces non placées montrées par `cull_tunnel`** : `ChunkStream::pieces` d'une famille ordinaire rend aussi les
  pièces non placées, et `cull_tunnel` passe nervures, câbles et carte à `Inherited` ; ce n'est juste que parce que le
  plan remplit ces familles à leur capacité (2 nervures, 24 segments de câble, 1 carte). Test
  `hyper::plan::tests::le_culling_du_tunnel_ne_montre_que_des_pieces_placees`.

## Vérifié, écarté

| Point | Verdict |
| --- | --- |
| Allocation par image (`thin_city`, `cull_tunnel`, `update_hyper`, `stream_chunks`, `hits`, occlusion) | Aucune : états par emplacement alloués au premier passage, tampons de taille fixe, itérateurs. |
| Entité ou asset créé en show | Aucun : tube, horizon, fonds, colosse, pool partagé créés à l'ouverture ; le prêt d'une pièce partagée ne fait que changer `ChildOf`. Test d'intégration existant (nombre d'entités constant). |
| `unwrap`/`expect` hors tests | Aucun dans le périmètre (hors `debug_assert` corrigé). |
| Éclats hors limiteur | EV1, EV2, stroboscope, EV5 partagent le limiteur du tube, EV3 le sien ; forcés au MIDI, ils y passent aussi. EV4 est une rampe bornée. La lueur du générateur retombe d'un coup à la décharge (charge 1 → 0) : un seul échelon toutes les 8 mesures au plus, sur un petit objet, au moment de l'anneau de choc (limité) ; ce n'est pas un flash au sens de WCAG 2.3.1 (paires de variations, 3 par seconde). Laissé. |
| `Aabb` des pièces déformées | Tube : courbure saturée par `tanh` (15 m de côté, 10 m vers le bas), respiration ≤ 1,12 + 0,04·B ; `tube_aabb` couvre 1,15 (marge mince si B > 0,75, sans effet visible : la paroi déborde de quelques centimètres). Pas de `NoFrustumCulling` (test existant). |
| NaN : dt = 0, BPM = 0 | `events.rs` : BPM ≤ 1 → mesure de 2 s, pente du centroïde seulement si dt > 0, `ema` borné ; `speed.rs` gelé hors dt > 0 et BPM > 1 ; spectrogramme `dt.max(0)`. Rien à corriger. |
| États après changement de DJ | Le temps musical (`dance`) est monotone (`RoutingEngine`, jamais recréé) : `hyper_since`, `armed_until`, `storm_until` ne peuvent pas rester bloqués. |
| Changement de qualité | Re-tirage : `thin_city` et le LOD des câbles reposent leur état sur tout tronçon re-rempli (`filled`). |
| Recentrage de l'origine flottante | `hits`, `hits_shell`, `TubeCut`, `CameraPose` et les ancres de tronçon sont absolus (`f64`) ; les fonds de tube sont reposés relativement à l'origine à chaque image. |
| Prêts du pool partagé | Rendus avant tout remplissage de la passe, empruntés une fois ; pile LIFO (un emplacement retrouve ses pièces). Revu avec l'étalement : seuls les emplacements remplis rendent. |
| Hystérésis du LOD | Classes en puissance de 2, marge de 15 % dans les deux sens, gel pendant un kick : pas de bascule sur un aller-retour de 5 % (test existant). |
| Fichiers de plus de 400 lignes | `hyper/colossus.rs` : 404 lignes dont 135 de tests, sous la limite hors tests. |
| Paroi du tube et courbure | La collision ignore la courbure du shader : c'est une déformation de vue (« curved world »), le monde logique est droit. |

## Non vérifié

Rendu réel (GPU, cadence, accroc mesuré en release après l'étalement) : pas d'écran dans la session cloud.
