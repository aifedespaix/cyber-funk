# Revue critique C8 (personnages et tenues) et C9 (mise en scène)

Périmètre : `crates/cf-world-neon/src/rider/` (tenues, cape Verlet), shaders `rider_*.wesl`, `crates/cf-cinema/src/camera/`,
`crates/cf-show/src/stage.rs`, balayage temporel (`cf-render/src/postfx/slit*.rs`), pli du monde (`cf-render/src/culling/fold*.rs`,
`atmo_fold`), colosse (`hyper/colossus*.rs`). Commits relus : `3c0a2c1` (C8), `3e805eb`, `a05af15`, `8836bd9`, `7d3f905`,
`d43df52` (C9).

Hors périmètre, pas touché : `scenery/`, `districts/`, `hyper/` (sauf `colossus.rs` et `colossus_sys.rs`, nommés dans la
consigne), `world.rs`, pool, collisions.

## Constats corrigés

### 1. Le temps musical des ruptures sautait au seuil de confiance (pli, balayage, colosse, phrase)

**Constat.** Le pli (`fold_driver.rs`), le balayage (`postfx/systems.rs`), le colosse (`colossus_sys.rs`) et la phrase du
budget (`routing/plugin.rs`) lisaient `grid_beat` si `grid_trust ≥ 0,5`, sinon `kick_beat` (ou `kick_count`), sans
hystérésis. Les deux compteurs ne mesurent pas la même chose : la grille compte les mesures depuis le début, silences
compris ; les kicks ne comptent que les kicks. L'écart vaut couramment des dizaines ou des centaines de temps. À chaque
passage du seuil :

- balayage : un épisode daté sur la grille restait « en cours » tant que les kicks ne l'avaient pas rattrapée (capture
  GPU à chaque image pendant des minutes, et aucun nouvel épisode) ; dans l'autre sens, il s'arrêtait net ;
- pli : la montée (`easeInOutCubic` sur 32 temps) sautait, donc le monde se dépliait ou se repliait d'un coup ;
- colosse : un épisode coincé en présence ou en dissolution, et un squelette qui changeait de pose d'une image ;
- budget : la phrase changeait, si bien que « une idée par phrase » ne tenait plus quand la confiance hésitait.

**Correction.** Nouvelle `cf_render::audio::BeatClock` (`audio/routing/beat_clock.rs`). Elle n'avance que de l'écart de la
source suivie entre deux images, mesuré dans la langue de cette source, borné à 2 temps par image, et ignore les valeurs
non finies : elle est continue, croissante et lisse. Elle est utilisée par le pli, le balayage (champ de `SlitScan`) et le
colosse. `ColossusDriver` tient aussi sa propre horloge bornée, et le squelette marche sur `driver.clock()`. La phrase
passe sur `dance_beat()`, l'horloge de danse existante, qui est déjà continue et calée sur les mesures.

**Tests.** `beat_clock::tests::*`, `postfx::systems::tests::le_balayage_finit_a_l_heure_quand_la_confiance_hesite`,
`routing::plugin::tests::la_phrase_ne_saute_pas_quand_la_confiance_hesite`,
`colossus::tests::un_temps_lu_qui_saute_ne_coince_pas_le_colosse`.

### 2. Retour du pli : le ressort divergeait jusqu'au NaN avec des images longues

**Constat.** Le ressort semi-implicite du retour (`ω = 2π·1 Hz`, `ζ = 0,4`) n'est stable que si `dt < 2/ω ≈ 0,32 s`.
Avec des images de 0,5 s (gel, capture de répétition à une image par seconde), la vitesse est multipliée par environ 1,5
à chaque image, alors que la valeur est bornée. Elle finit à l'infini, puis en NaN, et `WorldFold` devient NaN : tous les
sommets du monde aussi. Par ailleurs, un `dt` infime pendant la montée donnait une vitesse énorme.

**Correction.** `dt` est borné à 0,05 s (le commentaire disait déjà « stable aux pas de 50 ms »), et toute valeur non
finie compte pour 0. La vitesse de la montée n'est recalculée que pour `dt > 0,1 ms`.

**Test.** `fold_driver::tests::des_images_longues_ne_font_pas_diverger_le_retour`.

### 3. Os du colosse deux fois trop longs

**Constat.** Le maillage partagé est `Capsule3d::new(1, 2)` (`hyper/setup.rs`) : un rayon de 1 et un cylindre de 2, soit
de −2 à 2 en y. `colossus_sys` posait une échelle y de `half`, si bien que chaque os s'étendait sur `±2·half` au lieu de
`±(half + radius)`. Les membres se chevauchaient, les tibias passaient sous le sol et la silhouette ne correspondait plus
au squelette validé par le test de pose.

**Correction.** `Bone::scale()` (dans `colossus.rs`) : `(radius, (half + radius)/2, radius)` sur le maillage unité.
`setup.rs` n'est pas modifié (il est dans `hyper/`).

**Test.** `colossus::tests::un_os_pose_a_la_longueur_de_son_segment`, qui mesure le vrai maillage Bevy.

### 4. Colosse : saut de lumière quand la dissolution interrompt l'arrivée

**Constat.** En `Dissolving`, la lumière valait 1. Une respiration qui commençait pendant l'arrivée (lumière à 0,2, par
exemple) faisait passer la lumière à 1 d'une image à l'autre : une variation de luminance brusque, hors limiteur
(règle 7).

**Correction.** `Phase::Dissolving` garde la lumière atteinte au départ de la dissolution (`arrival()`).

**Test.** `colossus::tests::une_arrivee_interrompue_ne_saute_pas_a_pleine_lumiere`.

### 5. Cape Verlet : pas remise à zéro quand la moto change de tenue

**Constat.** La cape n'était reposée que si l'entité du porteur changeait. Or le parc recycle ses motos : même entité,
nouvelle génération, nouvelle tenue. Une moto qui passait du masque à gaz (grille 8 × 8) au kimono (6 × 10) gardait la
grille, la longueur et le maillage de l'ancienne tenue.

**Correction.** `CapeState.owner_style` : la cape est reposée quand le porteur **ou** sa tenue change.

**Test.** `cape::tests::une_moto_qui_change_de_tenue_change_de_cape` (monde Bevy minimal, vrai `update_cape`).

### 6. Mouvement du pilote pas remis à zéro à la renaissance

**Constat.** À une nouvelle génération de moto, `Motion` gardait la vitesse et la dernière position de la vie précédente.
Une renaissance à moins de 20 m était lue comme un mouvement réel : un vent de plusieurs centaines de m/s sur la cape
pendant une image, d'où un claquement visible au premier plan.

**Correction.** `rig.motion = Motion::default()` au changement de génération (`outfit/systems.rs`). Pas de test dédié :
c'est une affectation, et la cape reste de toute façon bornée par l'attache longue portée, déjà couverte par
`verlet::tests`.

### 7. Caméra : un NaN en entrée devenait permanent

**Constat.**

- `Trauma::step` : un `impulse` NaN (kick ou secousse de la voiture) passait à travers `clamp`, donc `trauma` restait NaN
  pour toujours, et avec lui le décalage du tremblement et la pose finale.
- `CameraFinish::apply_with` : une coupe ou le démarrage recalait le suivi sur une pose voulue non finie, et la caméra
  restait NaN jusqu'à la coupe suivante. Un `accent_fov_deg` NaN donnait le même résultat sur la focale.

**Correction.** Les entrées non finies sont remplacées par 0 dans `Trauma::step`. Une pose voulue non finie n'est pas
suivie : la dernière pose est gardée. L'accent de focale non fini compte pour 0.

**Test.** `camera::tests::un_nan_en_entree_ne_rend_pas_la_camera_nan`.

## Vérifié sans écart

- **Cape Verlet** : pas fixe de 1/120 s, au plus 4 pas par image, `dt` NaN ou négatif ignoré, point non fini rejeté,
  attache longue portée, tampons de taille fixe. Le test de 10 minutes à cadence variable (4 à 240 i/s, à-coups de 0,5 s,
  vent de 40 m/s) passe. Pas de divergence trouvée.
- **Signaux des tenues** : le kick et les transitoires passent par `CarFlash` (limiteur, 3 départs par seconde au plus,
  rien sans show) ; les enveloppes et le spectre suivent une pente bornée par `MIN_FADE`. `chase_phase` se replie sur
  120 BPM si le BPM vaut 0 ou n'est pas fini ; `kick_spring` est borné.
- **Allocations par image** : aucune dans `update_outfits`, `update_cape`, `update_colossus`, `drive_fold`,
  `widen_frusta`, `step_slit` ou la finition de la caméra. Les `Vec`, `collect` et `format!` restants sont à l'ouverture
  (maillages, pipelines) ou à la création de l'anneau.
- **Ressources GPU** : les 15 capsules du colosse sont créées à l'ouverture, cachées. L'anneau du balayage est créé par
  `prepare_ring` dès la première image rendue (les `SlitUniforms` sont posés sur le compositeur à son équipement), puis
  seulement si la taille de la vue change. Les pipelines sont mis en file à `RenderStartup`.
- **Culling** : pas de `NoFrustumCulling`. Le pli élargit le frustum (`widen_frusta`). L'`Aabb` de la cape vaut
  longueur + demi-largeur autour du milieu des épaules, une borne exacte vu l'attache longue portée. Les `Aabb` des
  rubans incluent `reach(a0)`.
- **cf-show** : pas de dépendance à Bevy ; `StageBudget` n'alloue pas après sa construction (familles connues d'avance).
- **Fichiers de plus de 400 lignes** : `rider/driver.rs` (418) et `rider/outfit/systems.rs` (417) ne dépassent qu'avec
  leurs tests. Le code seul fait respectivement 345 et 373 lignes.
- **Bornes de la caméra** : `dt ≤ 0` est ignoré par les limiteurs ; `bpm` vaut 0,5 s par temps s'il est nul.

## Écartés (avec la raison)

- **Le budget de mise en scène n'est jamais remis à zéro au changement de DJ** (`StageBudget::reset` n'est jamais
  appelé). Les échéances sont en secondes absolues et la fraîcheur des familles sur 16 mesures n'a pas à repartir de zéro
  à une passation. Pas un bug en soi ; branché depuis (voir « Suite » en bas).
- **Changement de voiture par l'opérateur** (`car/switch.rs`, hors C8) : `dress_riders` crée alors un `ClothMaterial` et
  des entités de rubans pour le nouveau conducteur. C'est une création d'asset en show (règle 8), mais déclenchée à la
  main, rare, jamais par image, et sans fuite (les rubans partent avec les pièces de la voiture). Un vrai préchargement
  demanderait un parc de conducteurs : c'est à noter pour le chantier voiture.
- **Montée de lumière du colosse** (`easeOutExpo` sur 4 temps, de 0 à 50 % en 0,4 temps) : une montée seule sur une
  petite part de l'image, au fond, n'est pas un flash au sens de WCAG 2.3.1 (il faut une paire de variations opposées).
  La dissolution est en fondu par tranches.
- **Élargissement latéral du frustum par le pli** : les marges (`margins`) suivent les bornes analytiques, et un test
  tire des points dans toute la ville. Pas de contre-exemple trouvé.
- **Ombres du pli** : le frustum des cascades d'ombre n'est pas élargi. Hors périmètre de cette revue (rendu des
  lumières), et rien d'observé.
- **`Commands` sur l'entité de la cape après la disparition du corps du porteur** : les motos ne sont jamais
  despawnées (parc préalloué) et le conducteur ne porte pas de cape. Le cas ne peut donc pas se produire.

## Captures refaites

`docs/captures/C9/04-colosse.png` et `05-colosse-detail.png` ont été recapturées après le commit `d5a057f` (échelle des os
corrigée), avec `city_demo` sous Xvfb et lavapipe : `CF_CHECK=1 CF_SCENES=30-,31- CF_SNAPSHOT_DIR=... xvfb-run -a cargo run -p
cf-world-neon --example city_demo --features demo`. La scène `31-colosse-detail` est nouvelle (le colosse vu de 340 m).
Regardées : à 1,7 km (`04`), la silhouette est plus fine et plus haute qu'avant, sans chevauchement de membres ; de
près (`05`), la figure est debout, les pieds posés sur la plaine, aux proportions du squelette validé. La lisibilité reste
modeste en rendu logiciel (rose pâle, lignes de balayage). Le pli du monde n'a pas été recapturé (non touché).

## Suite : budget remis à zéro à la passation de DJ

Écarté plus haut comme « pas un bug », le budget repart maintenant de zéro à chaque changement de créneau
(`slot_seq`), dans `update_stage` de `cf-render` (`StageBudget::reset`). Test :
`audio::routing::plugin::tests::le_budget_repart_de_zero_a_la_passation_de_dj`.
