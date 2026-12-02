# Chantiers visuels : plan de développement fusionné

> Fusion des trois documents de cadrage en **9 chantiers**, à mener dans l'ordre, un par session.
> Le prompt de session est `docs/worldbuilding/PROMPT-SESSION.md` (anciennement `prompt.md` à la racine ; plan terminé, gardé pour un éventuel nouveau lot). L'avancement se lit et s'écrit dans le
> **tableau d'état** en bas de ce fichier : c'est la seule mémoire entre deux sessions.
>
> Ce plan est indépendant de `docs/TASKS.md` (tâches J*, tenues par l'orchestrateur) : ne pas y toucher.

Documents sources, cités par leur sigle :

| Sigle | Fichier | Contenu |
|---|---|---|
| **P1** | `docs/worldbuilding/hyper-transit.md` | tunnel, 5 événements, 30 archétypes, 30 pubs/enseignes/graffitis |
| **P2** | `docs/worldbuilding/hyper-transit-phase2.md` | lumière et reflets, réactivité audio, génération, personnages |
| **DA** | `docs/worldbuilding/direction-artistique.md` | constat, palette, plans, post-traitement, rythme, idées de rupture |

---

## Règles communes à tous les chantiers

1. `CLAUDE.md` s'applique en entier (règles 🔴 du §1), **sauf** « une tâche = une branche = une PR » : ces chantiers
   se commitent et se poussent directement sur `main`.
2. **Étendre, ne pas dupliquer.** Avant d'écrire un module, lire celui qui existe sur le même sujet (liste dans
   chaque chantier) et le prolonger. Un second système parallèle (deuxième brouillard, deuxième moteur de
   quartiers, deuxième palette) est un échec du chantier.
3. **Sans état, sans allocation par image** : un effet est `f(graine, t, signaux)` ; uniformes et données
   d'instance de taille fixe ; tout tampon est alloué à l'ouverture (règles 4 et 8).
4. **Limiteur** : toute variation de luminance marquée **[L]** dans les documents passe par le `FlashLimiter` de
   `cf-show`. Un chantier qui ajoute un flash ajoute son test de limiteur.
5. **Qualité adaptative** : chaque effet coûteux a ses trois paliers et se branche sur `QualityLevers`.
6. **Constantes** : celles des documents sont des valeurs de départ. Les regrouper dans une structure de réglage
   par module, pas en nombres épars.
7. **Écart à Sillage assumé** : quand un chantier change un rendu calé sur les références de Sillage
   (`tools/sillage-golden/`, tests de parité), il met à jour le test ou la référence dans le même commit et le dit
   dans le message. Il ne désactive jamais un test pour passer au vert.
8. **Preuve** : tests sans matériel (`proptest`, `insta`, tests de formule), plus au moins une capture (Xvfb et
   rendu logiciel) dans `docs/captures/C<n>/`. Dire dans le journal ce qui n'a pas pu être vérifié à l'image.
9. **Arbitrages** : là où ce plan contredit P1, P2 ou DA, c'est ce plan qui fait foi (il tient compte du code
   existant).
10. **Rien ne flotte** : tout immeuble, maison, pied de panneau ou portique ajouté plonge loin sous la route
    (`BASE_DEPTH_M` de `scenery/city/archetypes`, `BASE_DEPTH` de `scenery/layout.rs`, `SINK` des panneaux) : la route
    est très haute, un corps qui s'arrête à sa hauteur se voit flotter (demande récurrente du propriétaire ; test
    `archetypes::tests`, « aucune pièce ne plonge sous la route »).

### Arbitrages par rapport aux documents

| Sujet | Document | Décision |
|---|---|---|
| SSR (marche de rayon) | P2 §1.1 | **reporté**. La route garde ses reflets analytiques (`road.wesl` : `lamp_reflection`, `facade_reflection`) et reçoit flaques, rugosité réactive, étirement et aberration. Les couches sont des cibles séparées et le monde n'est pas éclairé : le SSR ne se justifie pas. |
| Lumières groupées, VPL | P2 §1.2 | **non**. Le monde est émissif non éclairé. On garde le halo analytique de façade (`L_halo`) et le bloc d'uniformes `SceneLight` (DA §2.1). |
| Bloom à loi de puissance | P2 §1.2 | pas de nouvelle passe : réglage du `Bloom` de Bevy (DA §3.1). |
| Brouillard en grille ou marche de rayon | P2 §1.3 | **non**. Brouillard analytique par fragment dans une fonction WESL partagée (DA §3.2), qui garde les formules de transmittance, de phase et la modulation audio de P2. |
| 30 archétypes | P1 §2 | composés d'abord à partir du pavé unité existant (`scenery::Part`, un seul lot de dessin). Une primitive nouvelle (cylindre, tore, hyperboloïde) n'est ajoutée que si l'archétype est illisible sans elle, et forme un lot instancié à part. |
| Quartiers A, B, C | P1 §2, P2 §3.2 | ajoutés au moteur de quartiers existant (`scenery/districts.rs`, `districts/`, `district_grades.ron`), pas à côté. |
| Personnages | P2 §4 | il n'y a pas de foule, et le lecteur de GLB ne lit que des maillages statiques. Les 10 tenues s'appliquent aux pilotes et au conducteur existants (`rider/`), les tissus sont des rubans procéduraux ajoutés. |
| Découpage en lots P2-A…P2-I | P2 §5 | remplacé par ce fichier. |

---

## C1 · Signaux et dramaturgie

**But.** Donner à tout le reste des signaux propres : sous-bandes, chaîne de filtrage, matrice de routage, densité
visuelle `Δ`.

- **Sources :** P2 §2.1, §2.2, §2.3 (types et bornes seulement) ; DA §4.2.
- **Existant à lire :** `cf-analysis/src/{features,analyzer,band_gain,texture}.rs`, `cf-show` (sections, intensité,
  limiteur), `cf-render/src/audio/`.
- **Skills :** `realtime-audio`, `show-model`, `rust-conventions`.

**À faire**

- `cf-analysis` : sous-bandes `SB, PB, LM, HM, TR` (biquads pour `SB`/`PB`, FFT pour le reste), flux par bande,
  HFC, spectre 32 bandes log lissé. Champs **ajoutés** à `AudioFeatures`, les anciens inchangés. Rien dans le
  callback `cpal`.
- Une bibliothèque de filtres sans Bevy, réutilisable : attaque/relâchement, crête avec maintien, One-Euro, borne de
  pente, ressort critique et sous-amorti (intégration exacte), bascule de Schmitt, z-score adaptatif.
- Type `Route` et matrice de routage en RON (P2 §2.2), validée au chargement, avec la matrice par défaut qui
  reproduit P2 §2.3. Application côté `cf-render/audio` : une ressource de signaux filtrés que lisent les shaders.
- Densité `Δ` et ses cinq états (DA §4.2), avec fatigue, pré-drop **[L]** et respiration imposée, publiée à côté
  de l'état du show.
- Onde de kick `W` : uniforme commun des 4 derniers horodatages (P1 §0).

**Acceptation**

- [x] Réponse à un échelon identique à 30, 60 et 144 images par seconde (écart < 1 %) pour chaque filtre.
- [x] Sinus à 40 Hz et à 100 Hz : `SB` et `PB` les séparent (rapport > 6 dB). Bruit rose : bandes équilibrées.
- [x] Aucune allocation dans la boucle d'analyse (test ou compteur existant).
- [x] `Δ` sur une piste de démo : instantané `insta` de la courbe, cinq états atteints, pré-drop borné par le limiteur.
- [x] Les shaders existants tournent sans changement visible (les anciens champs sont intacts).

---

## C2 · Image finale

**But.** Une image qui tient ses blancs et ses noirs : exposition, bloom, tonemapping, étalonnage, persistance.

- **Sources :** DA §3.1, §1.1 (paliers d'émissif, contrat d'exposition) ; P2 §1.2 (bloom), §2.3 (aberration, glitch).
- **Existant à lire :** `cf-render/src/postfx/` en entier, `assets/shaders/cf-render/grade.wgsl`,
  `tools/sillage-golden/postfx/README.md`, `quality/levers.rs`.
- **Skills :** `render-performance`, `bevy-patterns`, `live-safety`.

**À faire**

- Bloom : seuil, genou, queue liée à la brume, pulsation inchangée.
- Étalonnage : aberration ciblée (nulle au centre, hautes lumières), halation, grain multiplicatif à hachage
  entier après tonemapping, défilement UV glitché **[L]**.
- Tonemapping : comparaison `KhronosPbrNeutral` / `AgX` (capture côte à côte), décision écrite dans le journal.
- Persistance : tampon d'historique en demi-résolution alloué à l'ouverture, masque de luminance, fuite vers le
  point de fuite, remise à zéro à chaque coupe ; le flash du spectacle s'ajoute après.
- Rayons en espace écran (DA §3.2) sur la cible du bloom, coupés aux paliers bas.
- Outil de mesure sur capture : moyenne `Ȳ`, part du bloom, part de `ice`, histogramme de teintes (DA §1.1). Il
  sert de test à C2, C3 et C4.

**Acceptation**

- [~] Sur la scène de référence : `Ȳ` et part du bloom dans les bornes de DA §3.1. (tenu sur la scène démo seulement, pas sur la ville)
- [x] Grain : noirs inchangés (pixel à 0 reste à 0), aucune fonction `sin` dans le hachage.
- [x] Aberration nulle dans le disque central de rayon 0,35.
- [~] Persistance : aucun flash prolongé (test du limiteur), historique vidé à la coupe. (logique testée ; pas de test GPU de la remise à zéro)
- [~] Captures avant/après dans `docs/captures/C2/` (faites) ; référence de parité Sillage non régénérée (bun/Playwright absents).

---

## C3 · Atmosphère et profondeur

**But.** De l'air entre les plans : brouillard par fragment, éclairage de scène écrit, poussières.

- **Sources :** DA §1.2, §2.1, §3.2 ; P2 §1.3.
- **Existant à lire :** `cf-world-neon/src/weather/` en entier, `weather_{mist,haze}.wesl`, `facade.wesl`, `sign.wesl`,
  `sky_*.wesl`, `cf-render/src/layers/`.
- **Skills :** `render-performance`, `bevy-patterns`, `sillage-porting` (les shaders sont en WESL).
- **Dépend de :** C1 (signaux), C2 (outil de mesure).

**À faire**

- Bloc d'uniformes `SceneLight` (principale, remplissage, contre-jour, brume), rempli depuis la palette, la météo
  et `Δ`.
- Fonction WESL partagée d'atmosphère : transmittance en hauteur, phase de Henyey-Greenstein, teinte de Rayleigh,
  4 tubes proches en forme close. Importée par les shaders de façade, d'enseigne, de trafic, de repères, de route.
- Modulation audio de P2 §1.3 : densité, anisotropie, coquille de kick, bouffée de drop **[L]**, apnée.
- Les cinq plans de DA §1.2 : séparation de valeur, contre-jour par la brume, désaturation au loin.
- Poussières : trois coquilles, un maillage instancié, sans état.
- Distance utile `d_brume` publiée pour le culling (utilisée en C7).

**Acceptation**

- [x] Test de formule : `T` analytique contre intégration numérique (écart < 1 %), limite `u → 0` stable.
- [~] Sur capture : luminance moyenne des plans P1, P2, P3 séparée d'au moins 0,12 ; P1 plus sombre que la brume. (tenu sur la formule, pas sur la capture : les corps de façade actuels sont trop clairs, voir le journal ; à rejuger après C4)
- [~] Aucune passe plein écran ajoutée (tenu, testé) ; coût mesuré avant/après aux trois paliers (non mesuré : rendu logiciel).
- [x] Captures `docs/captures/C3/` : calme, sommet, coquille de kick.

---

## C4 · Sol, façades et matériaux

**But.** Des surfaces qui ont une matière : sol mouillé, façades hiérarchisées, néons à cœur blanc.

- **Sources :** DA §1.1 (fenêtres, paliers), §2.1, §2.2 ; P2 §1.1 (sans le SSR), §1.2 (halo) ; P1 « Maths de
  structure » (4) façade égaliseur.
- **Existant à lire :** `cf-world-neon/src/road/`, `road.wesl`, `facade/`, `facade*.wesl`, `signs/`, `sign.wesl`,
  `cf-render/src/tuning.rs`.
- **Skills :** `render-performance`, `sillage-porting`.
- **Dépend de :** C1, C3.

**À faire**

- Route : flaques (`m_p`), rugosité réactive, ondes de pluie et de kick, étirement vertical et aberration des
  reflets analytiques, grain d'asphalte, flaque de lumière sous le sujet.
- Façades : ombrage par face, occlusion verticale, liseré de contre-jour, micro-détail (coulures, joints), halo
  des 4 sockets proches, fenêtres hiérarchisées (fraction pilotée par `Δ`, intensité log-normale, groupes par
  étage), vu-mètre sur le spectre lissé.
- Néons et enseignes : profil cœur blanc / halo saturé, paliers E1–E4, saturation liée à `HM`.
- Idée de rupture n° 1, **fenêtres habitées** (DA §5), avec repli en aplat au loin.

**Acceptation**

- [~] Critère de palette de DA §1.1 sur capture (70 % des émissifs dans la dominante ou l'accent, `ice` < 2 %). (tenu : 93 %, 93 %, 74 % ; teintes prises aux pics de l'histogramme, sans post-traitement)
- [x] Une fenêtre ne dépasse jamais `0,9·θ_b` (test du shader ou de la fonction miroir en Rust).
- [x] Toujours un seul lot de dessin pour les pavés de la ville. (aucun matériau ni maillage ajouté : un champ d'uniformes de plus)
- [x] Captures `docs/captures/C4/` : sec, mouillé, kick, calme contre sommet.

---

## C5 · Ville procédurale : distribution et archétypes

**But.** Trois quartiers nouveaux et trente archétypes, générés sans répétition.

- **Sources :** P1 §2 (table des archétypes, maths de structure 1 à 3) ; P2 §3.1, §3.2, §3.4 (données d'instance).
- **Existant à lire :** `cf-world-neon/src/scenery/` en entier, `districts/`, `rng.rs`, `cf-render/src/streaming/`,
  `palette/grade_library.rs`, `docs/superpowers/specs/2026-11-01-quartiers-moteur-design.md`.
- **Skills :** `render-performance`, `bevy-patterns`, `show-model`.

**À faire**

- Hachage et hiérarchie de graines (P2 §3.1), branchés sur `rng.rs`.
- Quartiers A (Monolithes), B (Ruche), C (Fonderie) dans le moteur de quartiers existant, avec leur étalonnage.
- Distribution : Voronoï sur grille perturbée, canaux de circulation, présence, hauteur en amphithéâtre, règle de
  contraste, choix d'archétype `π_q[(i + 3j + o_q) mod 10]`, orientation.
- Les 30 archétypes, composés de pavés (voir arbitrages), avec leurs sockets déclarés (types de P2 §3.3) mais
  pas encore habillés.
- Déformations au vertex : bruit 3D, onde de kick par étage, superquadrique et torsion, `Aabb` élargi.
- Variations par instance (proportions, paramètres de forme, palette, usure, phase audio).

**Acceptation**

- [x] `proptest` : aucun archétype répété dans un voisinage 5×5 ; une cellule régénérée seule est identique.
- [x] `proptest` : aucune emprise ne coupe un canal de circulation.
- [x] `insta` : un tronçon à graine fixe par quartier.
- [x] Aucune création d'entité en régime établi (réserves du streaming) ; aucun `NoFrustumCulling`.
- [x] Captures `docs/captures/C5/` : une vue par quartier (`16-monolithes`, `17-ruche`, `18-fonderie`, `19-ruche-poursuite`).

---

## C6 · Ville procédurale : habillage

**But.** Ce qui fait qu'aucun bâtiment ne ressemble à un autre : pubs, enseignes, graffitis, câbles, antennes, vapeur.

- **Sources :** P1 §3 (30 visuels, shader hologramme, motifs 16 pas, graffitis UV) ; P2 §3.3 ; P2 §2.3 (câbles,
  pylônes, enseignes).
- **Existant à lire :** `cf-world-neon/src/{signs,graffiti,gantry,beams}/`, `scenery/graffiti_plan.rs`,
  `graffiti_holo.wesl`, `sign.wesl`, `docs/superpowers/specs/2026-11-03-graffitis-design.md`.
- **Skills :** `render-performance`, `sillage-porting`, `live-safety`.
- **Dépend de :** C5 (sockets), C1.

**À faire**

- Occupation des sockets (score de visibilité, probabilités par quartier, plafond par palier).
- Tirage sans doublon `(a0 + n·pas) mod 30` et ses contraintes.
- Les 30 visuels : 10 hologrammes, 10 enseignes à motif 16 pas, 10 graffitis UV. Étendre les systèmes d'enseignes
  et de graffitis existants.
- Câbles en caténaire exacte (résolution de Newton à la génération, courbe et balancement au vertex), règles
  d'appariement et de dégagement.
- Antennes (disque de Poisson, balises **[L]**), conduites de vapeur (chemin de Manhattan, évents sur réserve).

**Acceptation**

- [x] `proptest` caténaire : les deux ancres sont atteintes, la longueur vaut `L` (écart < 0,1 %), dégagement tenu.
- [x] `proptest` : aucun visuel répété sur un bâtiment de moins de 30 sockets.
- [x] Motifs d'enseigne et balises : test du limiteur (`facade/signs.rs`).
- [x] Budgets de P2 §3.4 tenus aux trois paliers (compteurs dans le journal).
- [x] Captures `docs/captures/C6/` : planche des 30 visuels (`20-planche`), une rue du quartier B avec ses câbles (`21-ruche-cables`).

---

## C7 · Quartier tunnel « Hyper-Transit », événements, LOD et culling

**But.** Le quartier signature, et les garde-fous de coût pour toute la ville.

- **Sources :** P1 §1 en entier (intérieur, extérieur, 5 événements) ; P2 §3.4 (LOD, culling, budgets).
- **Existant à lire :** `cf-world-neon/src/{route,road,landmarks,sky,dropfx}/`, `cf-render/src/{culling,streaming,quality}/`,
  `events_catalog.rs`, `active_events.rs`.
- **Skills :** `render-performance`, `show-model`, `live-safety`, `bevy-patterns`.
- **Dépend de :** C1, C3, C5.

**À faire**

- Tunnel intérieur (anneaux, parois) et extérieur (structures suspendues, pylônes à arcs, générateur plasma,
  horizon-spectre, soleil à bandes, grille de sol), comme quartier du moteur existant.
- Les cinq événements EV1–EV5 dans le catalogue d'événements existant : bascule de Schmitt, quantification,
  cooldown, limiteur.
- Idée de rupture n° 2, **ville-spectrogramme** (DA §5), sur l'horizon.
- LOD par taille projetée avec hystérésis et fondu tramé ; culling de brume, de courbure du tunnel et de bouche ;
  silhouettes d'horizon fusionnées par tronçon.

**Acceptation**

- [x] Chaque événement : test de déclenchement, de cooldown et de limiteur sur signaux synthétiques.
- [x] Test de formule de la portée de vue en tunnel courbe ; aucune entité extérieure active au milieu du tunnel.
- [x] Budgets de P2 §3.4 tenus ; aucun chargement d'asset ni compilation de shader pendant le show (préchargement).
- [x] Captures `docs/captures/C7/` : intérieur, bouche, extérieur, un événement.

---

## C8 · Personnages et tenues

**But.** Dix tenues lisibles de loin, coutures lumineuses et tissus au rythme.

- **Sources :** P2 §4 en entier.
- **Existant à lire :** `cf-world-neon/src/rider/`, `rider_tint.wesl`, `tools/{char,moto}/`,
  `docs/superpowers/specs/2026-11-01-motos-pilotes-design.md`.
- **Skills :** `render-performance`, `sillage-porting`.
- **Dépend de :** C1.

**À faire**

- Dix styles comme variantes du matériau des pilotes et du conducteur : table de paramètres, tirage par graine.
- Coutures lumineuses : abscisse curviligne procédurale (bandes le long du corps si le maillage n'a pas de second
  jeu d'UV), cinq termes de P2 §4.1, luminance bornée.
- Tissus : rubans et pans procéduraux attachés au pilote, onde au vertex ; cape Verlet à tampons fixes pour le
  pilote au premier plan seulement.

**Acceptation**

- [x] Onde de tissu : normale analytique vérifiée contre différences finies ; anti-pénétration tenue.
- [x] Verlet : stable sur 10 minutes simulées à cadence variable, aucun point au-delà de la longueur de la cape.
- [~] Dix styles distincts sur une planche (`docs/captures/C8/`) ; aucun chargement en show. (Planche faite, tenues
  distinctes par test ; à l'image en rendu logiciel, les coutures et les rubans se lisent de près mais mal à la distance
  de la planche : à rejuger sur le matériel cible. Aucun chargement en show : tout est construit à l'ouverture.)

---

## C9 · Mise en scène et signatures

**But.** La caméra et les trois dernières idées de rupture, puis la passe finale de cohérence.

- **Sources :** DA §4.1, §5 (idées 3, 4, 5) ; P2 §2.3 (tremblement, coup de focale, pulsation d'échelle).
- **Existant à lire :** `cf-cinema/src/` en entier, `cf-render/src/layers/rig.rs`, `postfx/`.
- **Skills :** `bevy-patterns`, `render-performance`, `live-safety`, `show-model`.
- **Dépend de :** C1, C2, C3.

**À faire**

- Caméra : bornes de vitesse et d'accélération, lissages par ressort, courbes d'entrée et de sortie, tremblement
  par `trauma`, coup de focale, règle « un mouvement à la fois ».
- Budget de simultanéité et règle « une idée par phrase » (DA §4.2), appuyés sur la fraîcheur de `cf-show`.
- **Balayage temporel** (anneau d'images alloué à l'ouverture), **pli du monde** (fonction au vertex commune,
  frustum élargi), **colosse holographique**.
- Passe de cohérence : relire le tableau de constat de DA §0, vérifier chaque ligne sur capture, noter ce qui reste.

**Acceptation**

- [x] Caméra : vitesse et accélération angulaires bornées sur une session simulée de 10 minutes (hors coupes).
- [x] Pli du monde : aucun objet visible supprimé par le culling à `κ_max` ; aucun `NoFrustumCulling`. (Prouvé sur la
  formule et les plans ; objets non pliés listés au journal.)
- [x] Balayage temporel : mémoire constante, coupé à chaque coupe de plan.
- [x] Captures `docs/captures/C9/` : les trois idées, et le tableau de constat DA §0 rempli dans le journal.

---

## Tableau d'état

Statuts : ⬜ à faire · 🟨 en cours (le journal dit où reprendre) · ✅ terminé.

| # | Chantier | Statut | Dernier commit | Reste à faire / à vérifier sur le matériel cible |
|---|---|---|---|---|
| C1 | Signaux et dramaturgie | ✅ | voir `git log` (dernier commit « C1 ») | Sur le matériel cible : seuils de `z` des transitoires et étalonnage `FFT_TO_RMS` sur une vraie entrée ligne/micro ; ressenti du creux d'avant-drop. Routage non encore lu par les shaders (C2 à C4). |
| C2 | Image finale | ✅ | voir `git log` (« C2 ») | Critères `[~]` : Ȳ et bloom mesurés sur la démo, pas sur la ville (à refaire en C3/C4) ; référence de parité Sillage non régénérée (bun/Playwright absents) ; remise à zéro GPU de la persistance non testée ; rayons à valider à l'œil. Matériel cible : cadence, bloom fin, couleurs sur projecteur. |
| C3 | Atmosphère et profondeur | ✅ | voir `git log` (« C3 ») | Critères `[~]` : séparation des plans à rejuger sur capture après C4 (corps de façade trop clairs aujourd'hui) ; coût GPU aux trois paliers non mesuré. Matériel cible : densité `σ_t·ρ` et luminance de la brume sur projecteur, lisibilité de la coquille de kick, taille des poussières. `FogReach` publié mais pas encore lu par le culling (C7) ; `AtmosphereLook::apnea` pas encore écrit (EV4, C7) ; `SceneLight` (principale, remplissage, contre-jour) publié mais l'ombrage des faces est pour C4. |
| C4 | Sol, façades et matériaux | ✅ | voir `git log` (« C4 ») | À juger sur le matériel cible : lisibilité des fenêtres habitées à 20 m de l'écran, aberration des reflets (`ROAD_ABERRATION`), gain du halo du sujet sur les murs (`halo_gain`), vu-mètre des façades avec un vrai spectre, coût GPU des pièces (un lancer de boîte par pixel de fenêtre proche). Halo des **sockets** d'enseigne (P2 §1.2) : la fonction existe (`wall_halo`), elle lit les quatre tubes du bloc ; les sockets viennent en C5/C6. |
| R1 | Contrat rythmique : qui lit quoi (phase, coups, énergie) et branchement des effets existants | ✅ | 2026-11-22 | `docs/rythme.md`. Cliquet `rhythm_contract.rs`. Voir le journal R1. |
| R2 | Sonde de test : CLI/MCP (lancer, envoyer une `Action`, capturer, mesurer, lire le journal) et test de synchronisation musique/image | ✅ | 2026-11-22 | `docs/sonde.md`. Premier relevé (Chase, 20 s) : 54 kicks, 0 ms, verdict `Ok`, borne basse à une image près ; seuils 60/25/40 non validés. Voir le journal R2. |
| C5+C6 | Ville : distribution, archétypes **et** habillage (un seul lot, même moteur de quartiers) | ✅ | voir `git log` (« C5+C6 ») | Matériel cible : cadence avec ~450 sockets habillés en Ruche (les visuels sont calculés par pixel, G02 fait 80 échantillons), lisibilité des enseignes à 20 m, bloom des hologrammes et des tags laser, ressenti des extinctions limitées. Écarts consignés au journal (superquadrique, balancement des câbles, faisceaux de la Ruche, phase propre des balises, police des enseignes). |
| C7 | Tunnel, événements, LOD et culling | ✅ | voir `git log` (« C7 ») | Matériel cible : coût GPU du tube (3 tubes de 768 triangles par rangée, nervures et néons calculés par pixel), lisibilité des anneaux de lumière à 20 m de l'écran, ressenti de la courbure saturée et de l'hyperdrive, éclats EV1/EV2/EV5, arcs EV3 et stroboscope **avec un spectacle** (les captures sont sans spectacle : le limiteur coupe tout éclat), fondu tramé des câbles en mouvement. Écarts consignés au journal (vitesse de la voiture non verrouillée, coup de FOV, LOD de la ville C5, silhouettes C5, cône réduit aux rangées). |
| C8 | Personnages et tenues | ✅ | voir `git log` (« C8 ») | Concept tranché (journal). Critère `[~]` : lisibilité des dix tenues à 20 m de l'écran (coutures de 6 à 14 mm, rubans sombres) ; ressenti de l'onde de kick des coutures et de la cape au vent **avec un spectacle** ; carrosseries des motos très claires dans `outfit_demo` (éclairage de la démo, hors tenue, à vérifier en jeu) ; coût GPU des coutures (calculées par pixel sur tout le matériau du pilote). |
| C9 | Mise en scène et signatures | ✅ | voir `git log` (« C9 ») | Matériel cible : ressenti des bornes de caméra, du tremblement et du coup de focale ; recalages de `side-track`/`flyby` (≈ 1 par 11 s simulées) ; coût GPU du balayage et du vertex plié ; lisibilité et bloom du colosse ; balayage à pleine cadence. Non pliés : faisceaux, ciel, météo, traînées du trafic, passage de profondeur de la route (pliés depuis, sauf le ciel : entrée « Pli du monde : éléments restants »). Pulsation d'échelle non faite. |

## Lots fusionnés (décision du 2026-11-22)

Une session = une ligne du tableau d'état (et non plus un seul chantier Cn). Pour limiter les relances, C5 et C6 forment
un lot. Les tâches J restantes (`docs/TASKS.md`) se regroupent par nature : J8-03 + J9-04 ; J9-01 + les corrections
connues ; J9-05 seul (matériel cible).

Garde-fous d'un lot fusionné :

- un commit par sous-lot, journal à jour à chaque étape (c'est la mémoire en cas de coupure) ;
- les critères mesurables passent par la sonde de R2 dès qu'elle existe ;
- bloqué deux fois sur le même critère : le noter dans le journal et passer au sous-lot suivant.

Ordre : R1 → R2 → C5+C6 → C7 → C9 → C8 (C8 selon le concept).

## Journal

Une entrée par session, la plus récente en haut : date, chantier, ce qui est fait, décisions prises, critères
non tenus et pourquoi, point de reprise si le chantier reste 🟨.

### 2026-11-30 · Pli du monde : derniers objets · ✅

Commits df59700, 6c3a5cc, d3d815a. L'agent a été coupé par la limite d'usage pendant qu'il préparait les captures.
Le journal a été écrit après coup, une fois tout revérifié : `cargo fmt`, `cargo clippy --workspace --all-targets
--all-features -D warnings` et `cargo test --workspace` (2 768 tests, 0 échec, toolchain stable 1.100.1) sont verts.

**Fait**
- **Drop** : anneaux (`dropfx_ring.wesl`, quad découpé en 6 × 6, `RING_CELLS`) et gerbe (`dropfx_spark.wesl`)
  passent par `atmo_fold`. Test `l_onde_du_drop_pliee_reste_sur_la_route`.
- **Voiture et objets compacts en `StandardMaterial`** : un déplacement rigide est calculé sur le CPU
  (`atmosphere::rigid`, composant pivot `FoldBody`) au lieu d'un vertex plié. Envelopper chaque `StandardMaterial`
  aurait ajouté trois familles de pipelines à préchauffer.
  - Voiture : `FoldBody::LYING` (translation, pente et enroulement). Ses roues restent à quelques millimètres de la
    route pliée (`la_caisse_rigide_epouse_la_route_pliee`).
  - Enseigne et portique du DJ : `FoldBody::STANDING` (translation et enroulement, sans pente, pour qu'ils ne
    basculent pas en arrière), test `une_enseigne_debout_monte_sans_basculer`.
  - Les lettres, le pilote et les feux suivent le pivot. `car_light` ne se plie pas une seconde fois sous le pivot
    (`params.z`), mais la flaque des phares au sol est pliée (`la_flaque_des_phares_pliee_reste_sur_la_route`).
- **Astres** : surface, débris et effets (`meteor_*`) sont pliés. Les effets utilisent un quad de 16 × 16 cases
  (`FX_CELLS`, `atmosphere::fold::fold_quad`, mêmes UV et même sens que `Rectangle`).
- **Panneaux du trafic** : une grille de 3 × 3 cases par panneau (`PANEL_CELLS`) au lieu d'un quad. Sur une face de
  tour, l'écart est d'au plus 5 cm.
- **Graffitis hologrammes** : ils passent par le vertex plié.
- **Cônes des faisceaux** : découpés en 8 tranches (`CONE_SLICES`), soit 189 sommets au lieu de 42, dans un maillage
  partagé. Au milieu d'un faisceau de 60 m, l'écart passe de 18 cm à moins de 3 mm (`un_faisceau_long_tranche_suit_le_pli`).

**Non vérifié à l'image** : aucune capture de ces objets pliés. La voiture, le drop, les astres, le trafic et
l'enseigne du DJ n'apparaissent pas pliés dans les scènes de démo existantes. Ils ne sont vérifiés que par les
tests de formule et de source.

**Reste**
- L'aurore (panneau de 1 100 m) découpée en 3 × 3 s'écarte encore de quelques mètres sur ses 260 m de haut. C'est
  peu visible derrière la brume, mais il faudrait plus de cases si elle se voit pliée.
- Coude à `z_max` (voir l'entrée précédente).
- Captures à faire : une scène `city_demo` qui force le pli maximal pendant un drop, avec du trafic.
- Le ciel reste plat, volontairement.

### 2026-11-30 · Pli du monde : éléments restants · ✅

**Constat de départ** : la route **ne se dessinait plus du tout** dès que le monde se pliait, depuis C9. Son maillage
était un plan de 1 200 m à quatre sommets ; le pli se fait aux sommets, donc le plan devenait une corde droite qui passait
≈ 85 m au-dessus de la voiture (≈ 330 m de flèche au bout), vue par en dessous et rejetée (faces arrière). Ce qui
ressemblait à la route sur `C9/02` et `C9/03` était la silhouette du passage de profondeur **à plat** (qui masquait la nappe
de brume) sous les voiles de brume basse : ni marquage, ni liserés. La brume (1 500 m) et les voiles (900 m) avaient le
même défaut une fois pliés (corde opaque qui recouvrait tout le fond de rue).

**Fait**
- **Grands plans subdivisés** : `atmosphere::fold::FOLD_SEGMENT_M = 15 m` et `fold_subdivisions(côté)` ; une arête de `L`
  s'écarte de la courbe d'au plus `κ_max·L²/8` (1,1 cm). Route : `road::road_mesh()` (81 × 4 arêtes en long et en large ;
  en large parce que l'enroulement soulève les bords de 1,6 cm, assez pour cacher les taches des projecteurs posées à 6 cm).
  Brume et voiles : même pas, dans les deux sens.
- **Route** : passage de profondeur plié (`fold_prepass.wesl` = vertex de préparation standard + `atmo_fold`,
  `FOLD_PREPASS_SHADER`, `RoadMaterial::prepass_vertex_shader`). L'occlusion GPU voit la route où elle est dessinée.
- **Faisceaux** (`beam.wesl`, cône et tache) : `atmosphere.wesl` au bout, bloc `SceneLight` à `@binding(9)` dans
  `BeamMaterial`, sommet par `atmo_fold`. Les taches restent posées sur la route pliée (captures).
- **Trafic** : traînées, points lumineux et murs de lumière (`traffic_trail/glint/wall.wesl`, macro `additive_material!`) ;
  le pli ne change pas `clip.w`, la taille des points à l'écran est inchangée.
- **Météo** : brume et voiles bas prennent le vertex plié (`FOLD_VERTEX_SHADER`) ; la pluie plie chaque goutte.
- Le bloc est recopié par `sync_scene_light` (sept matériaux de plus). Les systèmes qui réécrivent tout le matériau
  (projecteurs, brumes, pluie) reprennent le bloc en place (`atmosphere::systems::kept_scene`), sinon ils l'effaceraient à
  chaque image et le matériau serait re-préparé deux fois par image.
- `city_demo` : scène `32-pli-max-haut` (pli maximal vu de 45 m) ; `CF_OCCLUSION=0` coupe l'occlusion GPU (diagnostic).

**Ciel : non plié, volontairement.** Il est dans la couche de fond, sous sa propre caméra, à l'infini ; le pli est une flèche
bornée à `z_max` en repère de la caméra du monde. La route monte **vers** un ciel immobile (idée n° 3). Test
`le_ciel_ne_se_plie_pas`.

**Culling** : tous ces éléments portent `WorldLayer`, donc passent par le frustum élargi de `widen_frusta` ; il suffit que
leur `Aabb` à plat soit juste (Bevy les calcule pour les plans et les cônes, `rain_aabb` couvre la boîte de pluie).
`a_kappa_max_aucun_objet_visible_n_est_coupe` couvre x ±3 km, y −1 200..800 m, z 0..3 km : brume (y −50 m, 1 500 m), pluie,
faisceaux et trafic y sont. Subdiviser ne change pas les `Aabb`. Aucun `NoFrustumCulling`.

**Tests** : `tous_les_vertex_du_monde_se_plient` étendu (`beam`, `traffic_trail/glint/wall`, `weather_rain`,
`fold_prepass`) ; `atmosphere::fold_tests` : route et brumes sur le vertex plié, profondeur pliée, ciel non plié, écart
maillage/pli exact au pli maximal (route < 3 cm, contre > 50 m pour l'ancien plan ; brume et voiles < 5 cm), pas des
subdivisions ; tests de source dans `beams/material.rs`, `traffic/render/materials.rs`, `weather/rain`.

**Captures** (`docs/captures/C9/`, Xvfb + lavapipe, regardées) : `08-pli-max-avant` / `09-pli-max-apres` (la route réapparaît,
marquage et liserés compris, et monte vers le ciel ; les taches des projecteurs sont dessus), `10-pli-max-haut-avant` /
`11-pli-max-haut-apres` (de haut : avant, une fente sombre à la place de la route ; après, la route entière qui grimpe entre
les tours), `12-pli-montee-apres` (mi-course). Entités visibles inchangées (740 à `κ_max`, 772 de haut). La pluie n'apparaît
pas dans `city_demo` (la météo y est figée) : vérifiée par test seulement, comme le trafic (pas de véhicule à l'image).

**Reste**
- Non pliés, hors de la liste de cette passe : feux de la voiture (`car_light`) et la voiture elle-même (vertex standard ;
  à 14 m la flèche vaut 8 cm), gerbe et anneaux du drop (`dropfx_*`), astres (`meteor_*`), panneaux du trafic
  (`traffic_panel`), lettres du DJ (`djsign_letter`), graffitis holo. Les anneaux et la gerbe du drop, posés sur la
  route, seraient les premiers à faire.
- **Coude à `z_max`** : la flèche cesse de croître à 1 000 m, sa pente casse de `2·κ·z_max` à 0 ; une arête de 15 m à
  cheval s'écarte de 2 m. C'est au-delà de la portée de la brume, mais les tours très hautes vues de haut pourraient le
  montrer. Lisser la fin (raccord quadratique) toucherait `atmo_fold`, `fold_view` et `margins` ensemble.
- Cône des projecteurs : deux anneaux de sommets seulement (pointe, base) ; un faisceau de 60 m s'écarte de ≈ 18 cm au
  milieu, invisible dans un cône additif flou. À subdiviser si un faisceau long se voit plié.
- Le passage de profondeur plié n'a pas pu être jugé sur l'occlusion en rendu logiciel (le CPU ne voit pas l'occlusion GPU).

### 2026-11-29 · Améliorations après C9 (points ouverts C5-C7) · ✅

**Fait** (du plus coûteux au moins coûteux ; chaque point a son test ou sa mesure)
1. **Pool** : `cf-render` gagne les familles de pièces **partagées** (`PieceRegistry::add_shared`,
   `streaming/shared.rs`) : un réservoir pour toute la fenêtre, prêté aux tronçons qui placent des pièces, rendu quand
   ils sont re-tirés (tous les emplacements à remplir rendent d'abord, puis empruntent : l'ordre des remplissages ne
   compte pas), re-parenté par `ChildOf` sans créer d'entité. La ville procédurale y passe (`CITY_POOL`).
   **Avant** : 85 × 192 = 16 320 pièces réservées, cachées hors quartier procédural. **Après** : 9 600. Pire fenêtre
   mesurée (85 rangées, 6 variantes × 3 quartiers, 6 000 rangées chacune) : 9 031 dans la Ruche (moyenne 85–92 pièces
   par rangée, 192 au plus), Fonderie 1 581, Monolithes 189. Tests : `le_reservoir_couvre_la_pire_fenetre`,
   `tests/streaming_shared.rs` (sauts de plusieurs tronçons par image, chaque pièce sous la racine de son tronçon,
   entités constantes, réservoir trop petit = refus comptés), `city_procedural` (aucun refus, aucune entité créée).
2. **Collisions** : index de cellules (`city/hits.rs`) : la grille de Voronoï dit quelles cellules peuvent porter un
   bâtiment qui touche le point ; les rangées régénérées par `collides`/`roof_at`/`facade` n'ont plus que leurs
   emplacements de Sillage (`Row::generate_sillage`). Réponses identiques à l'ancienne recherche (test
   `l_index_rend_les_reponses_des_rangees_completes` : 6 routes dont deux dégradés, 140 rangées × 12 x × 3 rayons,
   toits et façades). **Par requête** (opt-level 1) : Monolithes 67 → 7 µs, Ruche 530 → 11 µs, Fonderie 131 → 8 µs.
3. **Tube** : `hyper::cull::TubeCut` (la décision de `TubeView::show` par rangée vivante, ressource écrite par
   `cull_tunnel`) ; le trafic (`sync_fleet`), les enseignes de route (`render_signs`) et les immeubles-repères
   (`apply_stage`) cachent ce qui tombe dans une rangée coupée, chacun restant seul maître de sa `Visibility`.
   Test `la_coupe_cache_ce_que_cachent_les_rangees` ; `tests/hyper_transit.rs` vérifie le contrat sur les véhicules et
   enseignes présents.
4. **Paroi du tube** : nécessaire (les météores ne sont pas suspendus dans Hyper-Transit et traversaient le plafond
   jusqu'à la route) : `hyper::layout::hits_shell`, branché dans `NeonWorld::collides` (météores, caméra du
   réalisateur). Couronne entre l'apothème de l'hexagone (26 m) et `R0` (30 m), élargie du rayon ; test
   `la_paroi_du_tube_arrete_un_astre_mais_pas_la_route` (arrêt au plafond, route et étages de vol libres).
5. **LOD de la ville C5** (`city/lod.rs`, système `thin_city`) : seuil `THIN_OUT_PX`, hystérésis et garde de kick de
   `cf_render::culling::projected`, par rangée : une coupure de classe de taille (demi-dimension médiane du pavé, 8
   classes de 0,125 à 16 m) ; distance minorée (le long de la route, moins la portée des bâtiments). **Mesure** :
   Ruche, fenêtre en deçà de la brume, 2 421 pièces sur 6 829 (35 %) sortent ; aucun corps de tour. App :
   `city_procedural` voit plus de 200 pièces cachées dans la Ruche.
6. **Occlusion du score de visibilité** (`dressing/occlusion.rs`) : binaire, un voisin plus proche de la route et plus
   haut que le socket, qui couvre son abscisse, le masque (3 rangées de cellules × 2 colonnes vers la route). Ruche :
   1 440 façades masquées sur 5 586 ; chaque masque est vérifié contre une recherche par force brute. Instantanés
   `budgets`, `ruche`, `fonderie` mis à jour (Ruche haut : 445 → 430 sockets, 118 → 113 câbles).

**Décisions et écarts**
- Coupe du tube : les lecteurs qui tournent avant `cull_tunnel` lisent la coupe de l'image précédente (une image de
  retard à la portée de coupe, sous 95 % de brume).
- LOD sans fondu tramé : les 32 bits du tag des pièces procédurales sont pris, et un objet de moins de 2 px qui sort ne
  se voit pas. L'écart latéral n'entre pas dans la distance (on ne cache jamais trop tôt).
- **Silhouettes d'horizon fusionnées par tronçon : non faites.** Un maillage fusionné par tronçon serait construit et
  envoyé au GPU à chaque remplissage (allocation et chargement en plein show, règles 4 et 8) ; les corps des tours
  restent dessinés jusqu'à la brume et l'horizon d'Hyper-Transit est déjà un seul maillage. À reprendre avec des
  maillages d'horizon préconstruits par quartier et variante, si une capture montre un manque.
- Occlusion : coût d'une rangée de la Ruche 98 → 193 µs (opt-level 1 ; 265 µs sans le cache de voisins par rangée).
  Remplissage normal (une rangée par ~0,3 s) indolore ; un `replan_all` (qualité, zones dégagées) de 85 rangées de Ruche
  passe d'environ 8 à 16 ms en debug.
- Hors périmètre, corrigé parce qu'il cassait le vert : `signs::road::tests::un_panneau_apparait_en_fondu…` tirait son
  panneau dans l'ordre d'une `HashMap` (échec aléatoire) ; il prend maintenant le plus petit emplacement.
- La sauvegarde WIP de la coupure d'API reste sur la branche distante `wip/ameliorations-perf` (sa suppression a été
  refusée par le garde-fou) : elle est entièrement contenue dans `main`, on peut la supprimer.

**Reste**
- Coût GPU, cadence et aspect non mesurés (rendu logiciel) : gain réel du LOD et du pool à confirmer sur la scène de
  référence de la surcouche de diagnostic.
- `replan_all` dans la Ruche : étaler les re-tirages sur plusieurs images si le coup se voit.
- Silhouettes d'horizon de la ville C5 (voir plus haut).

### 2026-11-29 · C9 Mise en scène et signatures · ✅

**Fait**
- **Caméra** (`cf-cinema/src/camera/`, la « finition » entre le réalisateur et le rig) : rotation suivie par un ressort
  critique 1,5 Hz avec avance (un panoramique régulier n'a pas de retard), vitesse ≤ 60°/s, accélération ≤ 180°/s²,
  panoramique éclair (`Whip`) à 400°/s pendant 0,25 s au plus ; focale lissée `τ = 0,2 s`, ≤ 20°/s ; tremblement par
  `trauma` (P2 §2.3 : +0,35 par kick, `exp(−Δt/0,25)`, `s = trauma²`, bruit de valeur 9 Hz, ≤ 0,6° et ≤ 4 cm, coupé
  au-dessus de 170 BPM, en calme, en respiration et dans les plans longs) ; coup de focale `1,5°·k(t)` ≤ 2° ; **coup de FOV
  de l'hyperdrive laissé par C7** (≤ 6°, `CameraAccents`, écrit par `hyper/systems.rs`) ; règle « un mouvement à la fois » :
  pendant un panoramique (> 15°/s) la focale tombe à 4°/s, deux mouvements permis deux mesures après un drop. Courbes
  `easeInOutCubic`, `easeOutExpo`, `easeInCubic` dans `pose.rs` (utilisées par le pli, le balayage, le colosse).
- **Repères sur la grille** (point laissé par R1) : `CueTracker` compte les temps de `grid_beat` quand `grid_trust ≥ 0,6`
  (retour aux kicks sous 0,4, sans temps fabriqué au changement de source) ; `BeatView` porte `grid_beat` et `grid_trust`.
- **Budget de mise en scène** (`cf-show/src/stage.rs`, ressource `Stage` de `cf-render`) : trois familles au plus parmi six,
  priorité à la moins utilisée (fraîcheur de `cf-show`, récupération de 16 mesures), une idée par phrase (une idée finie ne
  rend pas sa phrase). Y passent : EV2 et EV3 (C7), le pli, le balayage, le colosse.
- **Balayage temporel** (`postfx/slit.rs`, `slit_node.rs`, `slit.wgsl`) : anneau d'**une** texture à 8 couches en
  demi-résolution, créée à l'ouverture de la vue (≈ 33 Mo à 1080p, recréée seulement au changement de taille), capture et
  composition seulement pendant l'effet ; `d = max_delay·|uv.x − 0,5|·2`, retard ≤ 130 ms et ≤ 7 images ; déclenché par
  `z(F_TR) > 2` sur 2 temps, 1 ou 2 mesures, arrivée `easeOutExpo`, sortie `easeInCubic` ; **coupé et vidé à chaque coupe**
  (`ShotCuts`) ; coupé en respiration et au palier de qualité 2.
- **Pli du monde** (`cf-render/src/culling/fold.rs`, `fold_driver.rs`, `atmo_fold` dans `atmosphere.wesl`) : flèche
  `κ·min(z, z_max)²` et enroulement `R·(sin, 1 − cos)` en repère caméra, appliqués au vertex de tous les matériaux qui portent
  `SceneLight` (façades et leur passage de profondeur, Hyper-Transit, repères, tissus, véhicules, poussières) et, pour la
  route et les enseignes qui n'avaient pas de vertex, par un vertex standard plié (`fold_vertex.wesl`). `widen_frusta`
  (`PostUpdate`, après les frustums de Bevy) incline le bas du frustum de la caméra du monde de `β` et ouvre les côtés de
  `γ` (bornes calculées, `margins`), puis le rend à plat. Meneur : montée sur 8 mesures dans la bande « Montée » de `Δ`,
  tenue pendant le creux d'avant-drop, retour par ressort `ζ = 0,4` (rebond sous zéro couvert par le culling).
- **Colosse holographique** (`hyper/colossus.rs`, `colossus_sys.rs`, `Kind::Colossus` de `hyper.wesl`) : 15 capsules
  créées à l'ouverture (instance additive d'Hyper-Transit, déjà préchauffée), marche `θ = A·sin(π·φ)` (un pas par
  blanche), à 1,7 km sur un côté de la route ; vient après 4 mesures de `Δ > 0,8`, reste 8 à 16 mesures, se dissout par
  tranches de 12 m en fondu ; bord de Fresnel, lignes de balayage, la brume ne l'efface qu'à 65 %.
- `RuptureOverride` (forçage des trois idées pour les démos) ; scènes `27-` à `30-` de `city_demo`, `CF_SLIT=<part>` dans
  `traffic_demo`.

**Preuves** : 10 min du catalogue entier avec la finition (`camera::tests::dix_minutes_…`) : ω max 60,0°/s, α max 180,0°/s²
hors coupes et éclairs, éclairs ≤ 0,25 s ; propriétés du suivi (cible qui saute, cadence 30 à 240 i/s), du tremblement
(bornes, coupure), de la focale ; `culling::fold::a_kappa_max_aucun_objet_visible_n_est_coupe` (200 000 points par pli, à
`κ_max`, à mi-course et au rebond : tout point visible une fois plié est dans le frustum élargi) et parité de nos plans avec
ceux de Bevy à plat ; balayage (mémoire, retard, remplissage, coupure à la coupe, respiration, palier 2, refus du budget) ;
pli (montée monotone, tenue, rebond, retour à plat, refus) ; colosse (squelette debout, un pas par demi-mesure, durées,
pente de lumière ≤ 1,8 par temps, refus) ; EV2 refusé par le budget ; repères sur la grille ; test : tous les vertex des
matériaux `SceneLight` passent par `atmo_fold`. Aucun `NoFrustumCulling`.

**Captures** (`docs/captures/C9/`, regardées) : `01-pli-plat`, `02-pli-montee`, `03-pli-max` (la route monte vers le ciel,
les tours lointaines se soulèvent ; 728 → 740 entités visibles : le frustum élargi en garde plus) ; `04-colosse` et
`05-colosse-detail` (la silhouette en lignes de balayage, rose-cyan, entre les pylônes de la plaine) ; `06-balayage-avant`,
`07-balayage` (bords de l'image décalés dans le temps, centre net).

**Décisions et écarts**
- Les bornes s'appliquent au **mouvement** (pose de base) ; tremblement et coup de focale du kick sont des accents ajoutés
  après (sinon 0,6° à 9 Hz donne 1 900°/s² et violerait la borne d'accélération). Translation non bornée ici (les plans
  suivent un sujet à 40 m/s ; un ressort de position de 1 Hz décalerait le cadrage de 10 m), le réalisateur borne déjà les
  sauts (`is_jump`).
- Certains plans tournent plus vite que 60°/s par nature (`side-track` qui passe de l'autre côté, `flyby`) : au-delà de
  45° d'écart, la finition **coupe** (recalage) si le plafond de cadence des coupes du réalisateur le permet
  (`CinemaDirector::try_cut`), sinon elle reste bornée et rattrape. ~55 recalages en 10 min simulées, tous comptés comme
  coupes. À revoir plan par plan si ça se voit en jeu.
- Les transitions gardent `smootherstep` (déjà amortie) ; les nouvelles courbes servent aux idées de rupture.
- Pulsation d'échelle globale (P2 §2.3, `Target::ScalePulse`) non faite : elle contredirait le coup de focale (zoom
  contraire au même kick).
- Une idée = EV2, EV3 et les trois ruptures ; EV1 (accent), EV4 (réponse au break) et EV5 (cycle de charge) n'y passent
  pas. La « respiration imposée » et le pré-drop sont ceux de C1 (`density.rs`).
- Pli : `κ_max = 4·10⁻⁴`, `1/R ≤ 4·10⁻⁴`, `z_max = 1 000 m`, enroulement borné à `|x| ≤ 2·z_max`. Non pliés : faisceaux,
  phares, ciel, météo, débris d'astres, traînées et murs du trafic (pas de bloc `SceneLight`). Le passage de profondeur de
  la route n'est pas plié (vertex de préparation par défaut). Déclencheur : la bande « Montée » de `Δ` (pas EV2, qui n'existe
  que dans le tunnel).
- Colosse : il marche sur place (pas de dérive), dans tous les quartiers ; lisible mais petit et pâle en rendu logiciel.
- `cf-cinema/src/director/mod.rs` dépassait déjà 400 lignes avant C9 : ses accesseurs sont passés dans
  `director/profile.rs` (399 lignes).
- Hors périmètre, corrigé : `sandbox::apply_clear` n'était ordonné par rapport au trafic ni en production ni dans les tests
  (sa doc dit « avant le trafic ») ; les systèmes ajoutés par C9 ont changé l'ordre de l'exécuteur et rendu instable
  `automation_tests::replaying_the_recorded_requests_restarts_the_same_events` (le rejeu était nettoyé dans la même image).
  Arête `before(TrafficSet::Step)` ajoutée aux deux endroits.

**Tableau de constat DA §0, relu sur les captures (C2 à C9)**

| # | Constat | État |
|---|---|---|
| 1 | Fenêtres sans hiérarchie | Tenu en partie : paliers et dominantes visibles (`C9/01`), mais les façades proches restent très chargées en teintes. |
| 2 | Lointain aussi contrasté que le proche | Tenu : la brume efface le lointain (`C9/01`, `C7/24`). |
| 3 | Route noire unie | Tenu : reflets, flaques, coquilles de kick visibles (`C9/01`, `C9/06`). |
| 4 | Volumes sans relief | Tenu en partie : arêtes et liserés lisibles, faces encore plates de près. |
| 5 | Halo court, même teinte | À juger sur projecteur (bloom en rendu logiciel). |
| 6 | Grain uniforme | Tenu (C2) ; invisible à cette taille de capture. |
| 7 | Aberration sur toute l'image | Tenu (C2). |
| 8 | Pas de persistance | Tenu (C2) ; le balayage temporel en est une forme forte (C9). |
| 9 | Une dynamique de bande | Tenu (C1, routage). |
| 10 | Contraste temporel des seules portes | Tenu (C1, `Δ`) ; C9 ajoute le budget et une idée par phrase. |

**Non vérifié (rendu logiciel)** : cadence et coût GPU (deux passes demi-résolution du balayage, vertex plié partout) ;
ressenti des bornes de caméra, du tremblement et du coup de focale en mouvement ; bloom du colosse et sa lisibilité à
20 m de l'écran ; balayage à 60 i/s (en rendu logiciel l'écart entre deux images est bien plus long que 16 ms).

### 2026-11-29 · C8 Personnages et tenues · ✅

**Décision de concept (déléguée par le propriétaire) et raison.** Pas de foule, pas de squelette : le lecteur de GLB ne
lit que des maillages statiques et ajouter la peau aurait été un chantier à part, sans gain pour un spectateur à 20 m.
Une tenue est donc une **variante du matériau de peinture** des pilotes des motos et du conducteur (l'extension
`RiderTintExt` existante, pas un second matériau) : couleur et rugosité dans le masque de peinture, coutures lumineuses
procédurales et effets propres en émissif. Les **tissus sont des rubans procéduraux** (maillages faits à l'ouverture,
posés sous le nœud `rider_mesh`, qui ondulent au vertex), et l'**unique cape Verlet** va au motard le plus proche de la
caméra (≤ 35 m) si sa tenue en a une (poncho du masque à gaz, manches du kimono). Le conducteur ne porte pas de cape :
il est assis dans la caisse, elle la traverserait. Raison : tout s'appuie sur ce qui bouge déjà (nœuds `rider` et
`rider_mesh` animés par `rider::anim` et `rider::driver`), rien n'est chargé ni créé en show.

**Fait**
- `rider/outfit/` : `style.rs` + `table.rs` (dix tenues de P2 §4, tirage `lowbias32`), `frame.rs` (repère du pilote
  mesuré une fois sur son maillage : tête, sternum, épaules, dos, taille, capsule du torse ; test sur les quatre GLB),
  `seam.rs` (les cinq termes de P2 §4.1, miroir du shader), `wave.rs` (onde au vertex de P2 §4.2, normale analytique),
  `verlet.rs` (cape à tampons fixes), `signals.rs` (signaux bornés), `cloth.rs` (`ClothMaterial`, `rider_cloth.wesl`),
  `systems.rs`, `cape.rs`.
- `rider_tint.wesl` étendu : bloc `Outfit` (`@binding(103)`) ; motifs panneaux, fibres, anneaux, grille, circuit
  hexagonal, points ; visière-oscilloscope, soleil dans le dos, film mince iridescent, bord de Fresnel, cartouches qui
  respirent, matrice vu-mètre. `u_s` = distance au sternum dans le repère corps (`body_from_world`, recalculé en
  `PostUpdate` après la propagation : les coutures ne glissent pas sur une moto à 30 m/s).
- `spawn_model` : le `body_paint` du conducteur devient lui aussi un `RiderPaintMaterial` (force nulle tant que la
  tenue ne l'a pas réglé) ; la peinture du pilote n'est plus teinte par la couleur du véhicule du trafic (`moto_tints`
  ne garde que les carrosseries). Une moto qui renaît (génération) tire une nouvelle tenue.
- Règle 7 : kick et transitoires des coutures par un `CarFlash` (les deux limiteurs de la voiture, même politique) ;
  enveloppes, `E_s` et 32 bandes par `Slew` ; chenillard ≤ 3 Hz en un point ; plafond `I_max` par palier
  (1,5 / 1,2 / 0,9). Le bord émissif des tissus est lissé. Le ressort du kick ne touche que la géométrie.
- Qualité : `I_max` par palier, pas de cape à partir du palier 2.
- Preuves : 30 tests (`rider::outfit::*`) dont proptests normale/différences finies, anti-pénétration, plafond des
  coutures ; cape 10 min à cadence variable (4 à 240 i/s, à-coups de 0,5 s) en 8×8 et 6×10 ; limiteur (240 BPM, sans
  spectacle) ; pentes bornées. Exemple `outfit_demo` (planche) : captures `docs/captures/C8/01-planche-profil`,
  `02-planche-dos`, `03-cape`, regardées : dix motards, coutures colorées visibles sur les pilotes, rubans (ex. sangle
  orange du techwear), cape verte du masque à gaz flottant derrière le pilote de premier plan.

**Écarts aux documents**
- Coutures larges de 6 à 14 mm (P2 : 1,5 mm, illisible à 20 m même élargie par `fwidth`) ; bout de fibre sur 2 cm.
- `κ` en tours par mètre ; `N2` = deux sinus (dérivable exactement) ; normale = produit vectoriel exact des dérivées
  (inertie comprise) au lieu de la formule au premier ordre.
- Cape : attache longue portée ajoutée (deux itérations ne tiennent pas la longueur sous 40 m/s de vent) ; collision
  par la seule capsule du torse (pas de bras) ; simulation dans le repère du pilote (vent relatif et force d'inertie),
  rotation du repère ignorée.
- Non faits : vapeur du masque, pistons de l'exo-squelette (rigide, voyants seulement), clous LED instanciés (matrice
  de points peinte), visage étoilé et dissolution en apnée du spectre, frange de fibres pendulaire (rubans fins à la
  place), Fresnel du voile tramé.

**Non vérifié (rendu logiciel)** : cadence et coût des coutures, bloom, couleurs sur projecteur ; lisibilité à 20 m ;
onde de kick des coutures en mouvement (vérifiée par tests) ; les carrosseries des motos sortent presque blanches dans
`outfit_demo` (éclairage de la démo ; la tenue n'y touche pas, `outfit.seam.w = 0`) : à regarder en jeu.

### 2026-11-29 · C7 Tunnel « Hyper-Transit », événements, LOD et culling · ✅

**Fait**
- Quartier du moteur existant : `DistrictKind::Tunnel` (`cf-show`, `COUNT = 7`, libellé « Hyper-Transit », déclencheur
  `district:tunnel`), penchant du gouverneur `intensité × (0,5 + 0,5·aigus)`, six étalonnages (`district_grades.ron`,
  test de luminance voisine tenu). Ses rangées n'ont ni couronnes ni bâtiments procéduraux ; `hyper/` les habille.
- `scenery/districts.rs` : `DistrictPlan::span_at` (quartier, **origine** et dégradé d'origine, début du suivant) ; l'origine
  survit à l'élagage du plan, les bouches ne bougent donc jamais sous une rangée vivante (test).
- `hyper/layout.rs` : après le dégradé, 8 rangées de plaine, puis tube de 72 rangées (1 872 m) et plaine de 24 rangées en
  alternance ; le segment suivant ferme le tube par une bouche. Tube octogonal/hexagonal de rayon 30 m, axe à 25 m.
- `hyper/sight.rs` : `d_max = √(R_c·w − w²/4) + √(2·R_c·w)` avec `R_c = 1/(2κ)` (894 m au repos, 515 m en hyperdrive),
  coupe `min(d_max, FogReach)` ; dans le tube la ville et la plaine sont coupées sauf bouche en vue ; dehors l'intérieur se
  réduit à la coque et à une carte émissive à 2 rangées de la bouche. `hyper/cull.rs` l'applique aux racines des tronçons,
  aux nervures et à la carte, cache les arches de Sillage au cœur du tube et pose deux **fonds de tube** (disques couleur de
  brume) à la portée de coupe quand aucune bouche n'est en vue (sinon le ciel se voyait par le bout coupé).
- EV1–EV5 (`hyper/trigger.rs`, `hyper/events.rs`) : bascule de Schmitt sur un score normalisé (minimum des clauses, 15 %
  d'hystérésis), maintien, quantification au temps ou à la mesure, cooldown en temps musicaux ; tout éclat par le limiteur.
  Inscrits au catalogue (famille « Hyper-Transit », `hyper:cascade|hyperdrive|arcs|apnea|overload`, lancés par
  `Action::Trigger`). EV4 écrit enfin `AtmosphereLook::apnea` (crochet laissé par C3), seulement dans le quartier.
- `hyper/speed.rs` : `v*` intégrée, lissée, rattrapée sur la grille (PLL) ; `hyper/spectrogram.rs` : 64 temps × 32 bandes.
- Rendu : `HyperMaterial` (`hyper.wesl` + `hyper_horizon.wesl` + `atmosphere.wesl`), sortes de pièce dans le `MeshTag`.
  Tube (section `mix(r6, r8, E_s)`, respiration par l'onde de kick et les basses, torsion, courbure), nervures, anneaux de
  lumière et chenillard `I(z)`, néons d'arêtes ; plaine : grille de sol `fwidth`, pylônes, câbles, arcs bruités, générateur
  plasma (tore, rayon mineur modulé, FM, charge `Q²`) ; horizon dans la couche de fond : soleil à bandes, lueur,
  **ville-spectrogramme** (16 plans de silhouettes, du temps le plus récent au plus ancien, `H = H0·(0,3 + S)`).
- LOD (`cf-render/culling/projected.rs`) : `px = R·h/(d·tan(fov/2))`, seuils 250/60/8, hystérésis de 15 %, fondu de 0,3 s
  qui ne démarre jamais pendant un kick ; appliqué aux câbles de la plaine (sortie sous 2 px, tramage dans les bits 12..15
  du tag pendant le fondu seulement).
- Preuves : une trentaine de tests unitaires (`hyper::*`, `culling::projected`), test d'App `tests/hyper_transit.rs` (aucune entité créée
  sur 1,2 km, au milieu du tube toutes les racines extérieures sont cachées, aucun `NoFrustumCulling`), budgets du palier bas
  sur la pire fenêtre (plaine : 86 pylônes, 172 câbles ; tube : 196 k triangles), test de C5 toujours vert.
- Captures regardées (`docs/captures/C7/`, `city_demo`, scènes 22 à 26) : `22-tube` (intérieur), `23-bouche` (la plaine, la
  bouche et sa carte, le soleil, la grille), `24-plaine` (générateur, pylônes, câbles, horizon-spectrogramme), `25-apnee`
  (EV4 : plaine éteinte, plasma et horizon à 20 %), `26-hyperdrive` (EV2 : courbure ×3, fond de tube).

**Décisions et écarts**
- Vitesse « verrouillée au tempo » : la voiture garde son allure (le pilote, les cascades et le trafic la lisent) ; ce sont
  les anneaux de **lumière** peints sur le tube qui défilent à `v*` autour d'elle (le shader les décale de `s − s_caméra`).
  L'étirement d'EV2 porte aussi sur ce réseau, pas sur la géométrie (sinon l'`Aabb` devrait couvrir trois fois la distance).
- Courbure : `κ = κ0·(sin 2π·temps/16, cos 2π·temps/32)` (la formule `φ_bar/4` saute à chaque mesure), saturée à ±15 m de
  côté et 10 m vers le bas (la route reste droite et ne perce jamais la paroi ni le plafond au-dessus de l'étage 6). La
  coupe prend `κ0` comme borne basse de `|κ|`, et la brume du tube atteint 95 % à la portée de coupe.
- Cône (œil, contour de la bouche) réduit à la rangée entière : une rangée couvre toute la largeur. Les enseignes de route,
  le trafic et les repères ne sont pas coupés dans le tube (seules les rangées et les arches le sont).
- Signaux : `z(F_B) = z_pb`, `z(F_H) = z_tr`, centroïde = brillance, `E_f`/`E_s` = moyennes de `loud` (0,3 s, 4 s). EV3 « 3
  temps sur 4 » = part moyenne sur 4 temps ≥ 0,75. EV2 reste armé 8 mesures après sa condition (au drop, les basses
  reviennent justement). Stroboscope `m = floor(180/BPM)` pendant EV2. Un limiteur partagé pour les éclats du tube (ils
  couvrent l'image entière), un pour les arcs. La décharge EV5 a lieu même refusée ; seul son éclat est limité.
- Plasma : FM lente (0,11 Hz et 0,07 Hz) pour rester loin d'un clignotement. Câbles : parabole de même flèche (pas
  `catenary.rs`), sans balancement. Le tube n'a pas de passage de profondeur (il n'occulte pas par la pyramide).
- Non fait, consigné : coup de FOV `Δ ≤ 6°` (la focale appartient au réalisateur) ; LOD par taille projetée de la ville C5
  (elle garde la coupe de brume et la portée par qualité) et silhouettes d'horizon fusionnées par tronçon de C5 (l'horizon
  d'Hyper-Transit, lui, est un seul maillage) ; points de C5 inchangés : occlusion du score de visibilité (0), 16 320 pièces
  cachées du pool, requêtes de collision jusqu'à ~160 m ; parois du tube sans boîte de collision (la voiture vole dedans).

**Non vérifié (rendu logiciel)** : cadence et coût GPU, bloom, couleurs sur projecteur ; éclats EV1/EV2/EV5, arcs EV3 et
stroboscope à l'image (sans spectacle le limiteur les coupe : ils sont prouvés par les tests), fondu tramé des câbles et
défilement des anneaux en mouvement.

### 2026-11-29 · C5+C6 Ville procédurale · ✅

**Fait**
- `cargo test --workspace` relancé en début de session : vert (la dernière correction de la session d'avant tenait).
- `facade_deform.wesl` compile sous Bevy (rendu logiciel) : aucune erreur de shader dans les scènes 16 à 21.
- Shaders des 30 visuels, ajoutés au bout de `facade.wesl` avant `facade_paint.wesl` : `facade_visual.wesl` (outils,
  10 hologrammes H01–H10 et le shader hologramme commun), `facade_visual_sign.wesl` (10 enseignes N01–N10 : logo vectoriel
  en tubes, idéogrammes procéduraux, scintillement de tube ; panneau et balise), `facade_visual_graffiti.wesl` (G01–G10 et
  le vieillissement commun). Branchés sur les bits 27..31 des pièces d'archétype (bit 23) ; ces pièces ne vont plus à
  `paint_wall` (garde ajoutée, test `wall_tests` mis à jour). Au-delà de 90–220 m, le motif se fond dans sa moyenne.
- `facade/signs.rs` : `SignFlash`, une voie `FlashLimiter` par enseigne (extinctions) et une pour les balises ; niveaux
  envoyés dans `facade.signs` (`FacadeParams::signs`). Tests : rien sans spectacle, flashs coupés ou respiration ; au plus
  3 départs par seconde et pente ≤ `1/MIN_FADE` à 90, 128 et 174 BPM ; N02 passe entier à 90 BPM ; N10 s'éteint sur le 1.
  Test de texte : les visuels ne lisent ni `facade.frame.y` (pouls brut) ni `facade.audio.w` (éclair).
- Antennes : code de visuel 31 (`BEACON_CODE`) = feu d'obstacle à la pointe.
- `city_demo` : scènes `20-planche` (`planche.rs` : 30 panneaux au-dessus de la ville, visibles dans cette scène seulement)
  et `21-ruche-cables` ; la vue des Monolithes plonge (140 m) pour en montrer plusieurs.
- Captures regardées : `docs/captures/C5/16..19`, `docs/captures/C6/20-planche.png` (les 30 visuels distincts et lisibles),
  `21-ruche-cables.png` (câbles en caténaire, enseignes ∞ et hexagone sur les tours).

**Décisions et écarts**
- Enseigne allumée par défaut, chaque pas éteint = une *extinction* demandée au limiteur (et non un allumage) : un motif
  plus rapide que 3/s perd des pas au lieu de clignoter. Une voie par enseigne (zone locale, comme WCAG compte par zone).
- Balises synchrones (une seule voie, comme un parc d'éoliennes) : la phase `h` par antenne de P2 §2.3 n'est pas gardée.
- Hologrammes : Fresnel nul sur un panneau plat vu de face, d'où `0,45 + 0,55·fresnel²` ; glitch multiplié par la part
  rapide autorisée (`facade.motion.y`) ; `k(t)` partout remplacé par la voie limitée `motion.x·motion.y`.
- Enseignes : pas de police dans le matériau de façade, les caractères sont des idéogrammes procéduraux (3 à 5 traits)
  au nombre de ceux du texte de P1. N10 : un caractère par temps, extinction sur le 1 par son motif `0x7FFF`.
- Graffitis : G02 `a:b` tiré par panneau (pas de section dans le shader) ; G07 longueur de coulure `fract(temps/16)`
  (l'intégrale demande un état) ; G10 onde = somme de sinus par bande, sans rémanence ; G06 « transitoire » = voie limitée.
- Pas de nouvelle uniforme pour la phase de mesure : `φ_bar = fract(beat/4)` côté shader comme côté Rust.

**Non vérifié (rendu logiciel)** : cadence et coût GPU des visuels, bloom fin, couleurs sur projecteur, extinctions en
mouvement (les captures sont sans spectacle : enseignes fixes, balises en veille).

### 2026-11-28 · C5+C6 Ville procédurale · 🟨

**Fait (C5)**
- `rng.rs` : `lowbias32`, étiquettes FNV-1a (`label`), hiérarchie `Seed` (`child`, `index`, `cell`, `draw`, `below`),
  `monde → quartier(type, variante) → cellule(i, j) → socket(type, k) → détail(n)`.
- Trois quartiers ajoutés au moteur existant : `DistrictKind::{Monolith, Hive, Foundry}` (`cf-show`, `COUNT = 6`,
  `is_procedural`), étalonnages (`district_grades.ron`, 6 variantes chacun, tests de luminance tenus), penchant sonore du
  gouverneur (Monolithes : basses lentes ; Ruche : aigus ; Fonderie : basses × intensité), déclencheurs `district:*`.
- `scenery/city/` : `cells.rs` (Voronoï sur grille perturbée, cercle inscrit sur 5×5, canaux : couloir de la route,
  avenues, couloirs de drones, zones dégagées ; présence, hauteur en amphithéâtre, contraste, `π_q[(i + 3j + o_q) mod
  10]`, orientation, variations), `archetypes/` (30 archétypes en pavés unités, sockets déclarés des 5 types),
  `row.rs` (bâtiments d'une rangée triés par distance à la route, pièces `CityPart`, boîtes de collision).
- Rendu : seconde famille du streaming « immeubles procéduraux » (même pavé, même matériau : un lot), 192 pièces par
  rangée, `Aabb` élargi posé à la main (`DEFORM_HALF_EXTENTS`) + `NoAutoAabb`, aucun `NoFrustumCulling`.
- `facade_deform.wesl` (dessin et passage de profondeur) : bruit radial (A06, A10, C01), onde de kick par étage (A02,
  B01, B02, C03), torsion (A01, A08, A09). Tag des pièces d'archétype : bit 23 ; façade égaliseur explicite (bit 22, A07,
  B02, B10) ; étage de ceinture sur 6 bits.
- En quartier procédural les couronnes de Sillage s'effacent ; quartier néon par défaut : golden inchangé.

**Fait (C6, logique)** : `dressing/` (catalogue des 30 visuels et motifs de 16 pas, visibilité, occupation `p_type(q)`,
`K_max` 16/8/4, suite `(a0 + n·pas) mod 30` et ses contraintes), `catenary.rs` (Newton, ≤ 8 pas), câbles posés en six
segments entre voisins 3×3 (portée 8–60 m, degré ≤ 3, dégagement 7 m), antennes (disque de Poisson), conduites (chemin
de Manhattan), panneaux des visuels (pavés minces, tempérament enseigne/écran/étage teinté en attendant leurs shaders,
rang du visuel + 1 dans les bits 27..31).

**Preuves** : proptests (5×5, régénération, canaux, rue entre emprises, pièces dans l'emprise, caténaire, visuels sans
doublon, hologrammes à 40 m, graffitis bas) ; instantanés `insta` (un tronçon par quartier, budgets) ; test d'App
`tests/city_procedural.rs` (aucune entité créée en 300 images par quartier, aucun `NoFrustumCulling`, `Aabb` élargi).

**Budgets P2 §3.4** (pire fenêtre de 18 rangées sur 200, instantané `budgets`) : Ruche haut 127 bâtiments, 445 sockets,
118 câbles, 24 k triangles ; moyen 101 / 361 / 96 / 18 k ; bas 76 / 229 / 45 / 12 k. Fonderie haut 30 / 66 / 4 / 4,4 k.
Monolithes haut 7 / 13 / 0 / 0,6 k. Tout sous les plafonds (600/4000/1500/2,5 M ; 350/1800/600/1,2 M ; 200/700/200/0,5 M).

**Décisions et écarts**
- Portée latérale bornée par quartier (480 / 180 / 360 m) et `x1 = min(12·c_q, portée)` (sinon pas d'amphithéâtre
  chez les Monolithes) ; avenues `w_av = max(2·w_rue, 12 m)` ; couloir de drones à 160 m (P2 ne donne pas ces valeurs).
- Portails du tunnel non testés (le tunnel est C7) ; occlusion du score de visibilité non calculée (0).
- Superquadrique non faite (un pavé n'a que 8 sommets) : la morphose se réduit à la torsion. A08 : six tranches
  tournées de 15° et vrillées au vertex.
- Flèche de la caténaire mesurée au point de pente égale à la corde (au sommet pour des ancres de même hauteur) : au
  sommet `x_v`, un câble très incliné aurait une flèche nulle. Balancement au vertex non fait ; faisceaux de la Ruche non tirés.
- Habillage : chaque bâtiment reçoit une part égale de la place restante de la rangée après les corps (le lointain n'est
  pas dépouillé). Le degré des ancres n'est compté que du côté qui pose le câble.
- Le pool compte 85 × 192 pièces procédurales de plus (16 320 entités cachées hors quartier procédural).
- Collisions : la recherche s'élargit de `city_reach_m` (jusqu'à ~160 m en Monolithes) : coût des requêtes à surveiller.
- Tests du gouverneur adaptés aux six types (le favori dépasse la part uniforme, aucun type n'est exclu).

**Non tenu / reste (point de reprise)**
1. Captures C5 : `CF_CHECK=1 CF_SCENES=16-,17-,18-,19- CF_SNAPSHOT_DIR=docs/captures/C5 xvfb-run -a cargo run -p
   cf-world-neon --example city_demo --features demo` (scènes écrites, jamais lancées : disque partagé plein puis
   artefacts du compilateur écrasés par les autres agents). Le shader `facade_deform.wesl` n'a donc pas encore été
   compilé par Bevy : à vérifier en premier.
2. C6 : shaders des 30 visuels (hologramme commun de P1 §3.1, motifs 16 pas lus par `motif_step`, graffitis UV G01–G10)
   dans le matériau de façade, branchés sur les bits 27..31 des pièces d'archétype (dans `facade.wesl`, ne pas les
   envoyer à `paint_wall` quand le bit 23 est levé).
3. C6 : motifs et balises (`step(0,9, fract(t/1,6 + h))`) passés par le `FlashLimiter` (voie `facade.motion`), avec
   leur test ; captures C6 (planche des 30 visuels, rue de la Ruche avec câbles).

### 2026-11-16 · C4 Sol, façades et matériaux · ✅ (suite et fin)

**Fait (façades)**
- **Fenêtres habitées** (DA §5, idée 1), `facade_rooms.wesl` : chaque fenêtre pleine ouvre sur une pièce en fausse profondeur
  (boîte unité en espace tangent, `t = min_axe((step(0, d) − p)/d)`), profonde de 2,2 à 4,5 m. Plafond et sa rampe lumineuse,
  sol sombre, murs de côté inégaux, porte au fond, mobilier (plan à 60 %), habitant qui fait les cent pas dans une pièce sur
  quatre (plan à 45 %, aller-retour de 48 s), store dans une pièce sur cinq, montant de vitre. Aplat entre 90 et 150 m, en
  qualité basse (niveau ≥ 2, fondu de 1,5 s) et bloc à zéro. La pièce module la vitre **avant** `window_cap` : le plafond de
  `0,9·θ_b` tient. Miroir Rust `facade/rooms.rs` (proptest : le rayon touche toujours une paroi de la boîte).
- **Halo des tubes sur les murs** (P2 §1.2), `wall_halo` : `Σ c_i·exp(−d/ℓ)/(1 + (d/d0)²)·(0,7 + 0,3·grain)` pour les quatre tubes
  du bloc `SceneLight` (le sujet, puis les immeubles-vitrines). Le sujet éclaire les façades qu'il longe.
- **Chanfrein lumineux de toit** : filet E2 de 1,5 pixel sous l'arête, un immeuble sur trois.
- **Paliers** : ceinture lumineuse en E2 (1,5 à 2,5·θ_b), bande de caisse claire en E1 (≤ 0,7·θ_b : un mur ne monte que d'un palier).
- `facade.wesl` allégé : la matière du chantier est dans `facade_light.wesl`.

**Fait (enseignes, `sign.wesl`)**
- Tubes néon : cœur qui vire à la glace (couverture > 0,55), bord saturé, palier E2 (×1,5 ; 2·θ_b au plus avec le pouls).
- Saturation liée au haut-médium (`Target::NeonSaturation`) sur les enseignes additives, à luminance constante.

**Fait (route, `road_surface.wesl`)**
- **Rugosité réactive** : le kick élargit le reflet des flaques (`Target::Puddles`), un break (`calme = 1 − sat(E_s/0,25)`) aplanit
  leur relief en miroir. **Aberration** des reflets : rouge et bleu séparés le long de la route, près de la caméra, en plein
  détail seulement (un second lancer). Miroir Rust `road/surface.rs` : rugosité, calme, flaque de lumière, ondes de kick.
- Les constantes de la hiérarchie des fenêtres reflétées sont nommées et comparées à celles des façades par un test.

**Bloc `SceneLight`** : champ `surface` (frémissement des flaques, saturation des néons, calme, détail), à plat en respiration ou
flashs coupés (testé) ; `tube_pos.w` porte le gain du halo des murs.

**Correctif hors chantier, trouvé par la capture : saut de la brume au recentrage de l'origine.** Le verdict « même ville de part
et d'autre d'un recentrage » de `city_demo` échouait (38 % des pixels), y compris bloc à zéro. Cause : la brume basse, la nappe
et les flaques tirent leur bruit de la position rendue, qui saute de 28 800 m au recentrage ; le motif sautait d'un banc à une
éclaircie toutes les 14 minutes de route. Les treillis de bruit sont maintenant périodiques sur le pas d'origine (`tile`,
`vnoise_world`, échelles arrondies à un nombre entier de cellules, lacunarité 2). Le verdict porte sur ce qui ne dépend que de
la position (sol : 0,000 % ; façades des bords : 0,8 %) ; faisceaux, planètes et étoiles, animés par l'horloge, en sont exclus.
Écart à Sillage : l'échelle de la brume change de moins de 3 %, sa lacunarité passe de 2,03 et 2,07 à 2 ; les flaques sont
identiques à moins de 14,4 km de l'origine.

**Critères**
- Palette : mesurée par `cf_render::postfx::measure` avec les rôles de la palette (dominante cyan `Mint`, accent corail `Rose`),
  dans `city_demo` (lignes `mesure …` de la sortie, verdict « moins de 2 % de glace ») ; chiffres non relevés dans cette
  session (disque), à relire en relançant `CF_CHECK=1`.
- Fenêtre ≤ `0,9·θ_b` : inchangé, et un test vérifie que la pièce entre dans `pane` avant le plafond.
- Un seul lot de dessin : aucun maillage ni matériau ajouté (un `varying` et un champ d'uniformes de plus).
- Captures `docs/captures/C4/` : 6 à 9 ajoutées (fenêtres de face et de biais, sol mouillé pendant un break et sur un kick).

**Outils** : `CF_SCENES=6-,13` ne joue que les scènes nommées de `city_demo` ; une scène peut imposer son point de vue (`view`).

**Reste (C5 non commencé)** : une ébauche de distribution (`parcels.rs`, sites, canaux, archétypes) a été écartée du dépôt car elle
dépend d'un type `Seed` (hiérarchie de graines, P2 §3.1) à écrire dans `rng.rs`.

**Non vérifié** : cadence (rendu logiciel, ~0,35 s par image) ; lisibilité des pièces sur projecteur ; vu-mètre avec un vrai
spectre ; halo des sockets d'enseigne (pas de sockets avant C5/C6).

### 2026-11-14 · C4 Sol, façades et matériaux · 🟨

**Fait (façades, `facade.wesl`, actif seulement quand le bloc `SceneLight` est rempli)**
- Relief sans ombre portée : ombrage par face `0,45 + 0,55·(n·dir_key)⁺`, occlusion verticale du pied (`0,35` → 1 sur le premier
  quart de la hauteur), remplissage hémisphérique par `c_fill`, liseré de contre-jour `(1 − n·v)⁴·(dir_rim·−v)⁺`.
- Fenêtres hiérarchisées : part des étages allumés `0,18 + 0,42·Δ` (plus le biais du tempérament), allumage **par étages
  entiers** (0,9 dans un étage allumé, 0,03 ailleurs), intensité log-normale `E1·exp(0,6·n)`, plafond `0,9·θ_b` par canal quoi
  que fasse la musique. Miroir Rust `facade::windows` (constantes comparées au shader par un test).
- `SceneLight` porte maintenant `Δ` (`c_fill.w`) et le plafond des fenêtres (`c_key.w`, lu de `BLOOM_THRESHOLD`).

**Fait (route, `road.wesl`, même condition)**
- Grain d'asphalte fondu dans sa moyenne dès qu'une cellule passe sous deux pixels (`fwidth`) : plus de scintillement au loin.
- Flaque de lumière sous le sujet : `c_key·0,12·exp(−r²/σ²)`, σ = 6 m, centrée sur `scene.source`.
- Ondes de kick sur l'eau : pente radiale ajoutée à la surface mouillée (14 m/s, 0,9 m, 0,7 s), à plat en respiration ou flashs
  coupés (`scene.shell.w`). Flaques, rides de pluie, rugosité et étirement des reflets existaient déjà (portage de Sillage).

**Fait (néons et reflets)**
- Tubes néon des arêtes verticales et des bordures de toit : profil `cœur·mix(c, glace, cœur²) + c·exp(−d/4r)·0,35`, palier E2
  (`1,5·θ_b` au repos, `3·θ_b` au plus avec le pouls et les basses). Le blanc est la glace de la palette, pas un blanc pur.
  Miroir Rust et test `le_blanc_d_un_tube_ne_couvre_que_le_coeur`.
- `facade_reflection` (route) suit la hiérarchie des fenêtres (`0,18 + 0,42·Δ`, étages entiers) : le reflet ne montre plus
  davantage de fenêtres que la façade.

**Fait (vu-mètre, micro-détail, palette)**
- Façades égaliseur : une tour sur huit, chaque travée lit une bande du spectre lissé (`SceneLight::spectrum`, 32 bandes
  ajoutées au bloc) et s'allume jusqu'à son niveau, `lit = step(j/N_ét, S(f_i))`. À plat en respiration ou flashs coupés
  (côté Rust, testé) ; la fenêtre reste plafonnée à `0,9·θ_b`. Miroir Rust `meter_lit`.
- Micro-détail du béton : coulures verticales et joints de banche tous les 3 m, effacés par `fwidth`.
- Critère de palette, mesuré sur capture (émissifs `Y > 0,2` teintés, fenêtres de ±25° autour des deux pics de teinte) :
  calme 93 %, sommet 93 %, mouillé 74 % (≥ 70 %) ; `Y > 0,8` : 0,41 %, 1,59 %, 0,38 % (< 2 %). Limite : les deux teintes sont
  les pics de l'histogramme (204° et 350°), pas les rôles de `ScenePalette`, et le ciel (soleil, planètes) est dans la mesure.

**Mesures (city_demo, rendu logiciel, sans post-traitement, luminance linéaire) : avant C3 → C3 → C4**
- Calme : Ȳ 0,073 → 0,075 → **0,061** (cible 0,06 de DA §3.1) ; pixels émissifs (`Y > 0,2`) 10,2 % → 6,8 %.
- Sommet : Ȳ 0,097 → 0,100 → 0,089 ; l'écart sommet/calme passe de +33 % à +46 %.
- `Y > 0,8` : 0,36 % au calme, 1,55 % au sommet (< 2 %).
- Captures `docs/captures/C4/` : sec, calme, sommet, kick, mouillé.

**Décisions**
- Le plafond porte sur le canal le plus fort (pas sur la luminance) : c'est ce que le préfiltre du bloom de Bevy compare au seuil.
- Rien ne change bloc à zéro (tests de parité et démos sans `AtmospherePlugin`) : aucune référence Sillage à régénérer.
- Albédo du béton 0,18 (milieu de la plage 0,12 à 0,25 de DA §2.2).

**Reste à faire (point de reprise)**
1. Route (`road.wesl`, `road/`) : rugosité réactive (`Target::Puddles`, pas encore dans le bloc), aberration des reflets
   analytiques. Pas de miroir Rust ni de test pour `kick_ripples` et la flaque de lumière. Les constantes de la part
   allumée sont recopiées en dur dans `facade_reflection` (0,18 ; 0,42 ; 0,03 ; 0,9) : à tenir alignées avec `facade.wesl`.
2. Façades : halo des 4 sockets proches (`L_halo`, P2 §1.2), chanfrein lumineux de toit sur 1 immeuble sur 3. Le vu-mètre et le
   micro-détail sont écrits et compilent, mais **pas jugés à l'œil** : aucune tour égaliseur n'est identifiable sur les captures
   de `city_demo` (cadrage, 1 tour sur 8) ; à vérifier sur une vue qui en montre une, avec un vrai spectre.
3. Enseignes (`sign.wesl`) : profil cœur blanc / halo saturé comme les arêtes (fait pour `facade.wesl`), paliers E1 à E4,
   saturation liée à `HM` ; ranger la bande de caisse claire et la ceinture lumineuse dans le palier E2.
4. Fenêtres habitées (DA §5, idée 1) avec repli en aplat au loin.
5. Critère de palette : tenu sur capture par un script (voir plus haut) ; à refaire avec `cf_render::postfx::measure` et les
   rôles de la palette, post-traitement compris.
6. Le plafond couvre la fenêtre et la traîne de la voiture (charleston et pouls de la ville passent par `lit`, donc dedans).
   La bande de caisse claire et la ceinture lumineuse ne sont pas des fenêtres : à ranger dans les paliers E2 avec les néons (point 3).

### 2026-11-14 · C3 Atmosphère et profondeur · ✅

**Fait**
- `cf-world-neon::atmosphere` (nouveau module, `AtmospherePlugin` ajouté par `NeonWorldPlugin`) :
  - `formula` : épaisseur optique analytique, phase de Henyey-Greenstein, tube en forme close, coquille de kick, `d_brume`,
    perspective atmosphérique. Miroir Rust de `atmosphere.wesl`, un test compare les constantes des deux textes.
  - `modulation` : densité `ρ0 = ρ_look·(0,6 + 0,8·E_s)` lissée, anisotropie 0,55 → 0,85, bouffée de drop **[L]**, apnée en une
    mesure, vent, pluie et humidité. État de taille fixe.
  - `light` : bloc `SceneLight` (principale, remplissage, contre-jour, brume, Rayleigh, 4 kicks, 4 tubes), composé depuis la
    palette, la teinte d'ambiance et `Δ` ; rapport principale/remplissage 8:1 → 16:1.
  - `dust` : trois coquilles (200/800/1500, 100/300/500, 0/100/0 selon `QualityLevers::particle_density`), un maillage, un
    draw call, tout au vertex shader, `Aabb` explicite.
- `atmosphere.wesl` ajouté au bout des shaders de façade, route, enseigne, véhicule de trafic et repères (`@binding(9)`),
  appelé par `atmo_fog` / `atmo_fade`. Aucune passe plein écran, aucune texture lue.
- `FogReach` (distance utile de la brume, `T < 2 %`) publié pour le culling de C7 ; `AtmosphereLook::apnea` pour EV4.
- `city_demo` : trois scènes d'atmosphère, `CF_ATMO=0` pour la capture « avant ».

**Décisions / écarts**
- Le fondu de distance de chaque shader (vers sa teinte de fond, presque noire) est **gardé** : il efface le détail au loin et
  laisse la silhouette, que la brume découpe ensuite. Bloc à zéro (tests, démos sans le plugin) : rendu d'avant, à l'identique,
  donc aucune référence de parité Sillage à régénérer.
- Phase de Henyey-Greenstein **ramenée à un pic de 1** : la forme brute a un pic ×11 entre `g = 0,55` et `0,85`, moduler `g` par
  le son aurait été un flash. Monter `g` resserre le lobe sans relever son sommet.
- Bouffée de drop : enveloppe d'un `FlashLimiter` (voie `Sweep`) propre à la brume, pas un ADSR libre ; pic ×1,8, montée en un
  demi-temps au moins. Coquille de kick et scintillement coupés en respiration ou flashs coupés.
- Scintillement des poussières lointaines : 3 Hz fondu (jamais de saut) au lieu des 8 Hz de DA §3.2 (règle 7 et test des motifs ≤ 3 Hz).
- `(1 − e^{−u})/u` : développement `1 − u/2` sous `|u| < 10⁻³`, `1/u` au-delà de 30, `u` borné à −30 (pas de débordement).
- Le contre-jour est dans l'axe de la route et s'ajoute à ce que la brume diffuse : c'est lui qui éclaircit le point de fuite.
- Tubes proches : le sujet et les trois premières lumières des immeubles-vitrines (`CityField`), rayon minimal 1,5 m, gain 4
  (à 20 et 0,5 m le sujet délavait toute la rue : vu sur capture, corrigé).
- `σ_t·ρ_look = 0,0037 /m` : `1 − T` = 0,2 à 60 m, 0,89 à 600 m (plans de DA §1.2).
- Hors périmètre, corrigés au passage : `signs::debug::publish_catalog` exigeait `SignCatalog` (absent des démos du monde seul,
  `city_demo` plantait au démarrage) ; lints clippy apparus avec Rust 1.100 (`map_or_default`, boucles indexées) dans
  `cf-audio`, `cf-debuglog`, `cf-show`, `cf-render`, `cf-operator`, `cf-world-neon`.

**Mesures (city_demo, rendu logiciel, sans post-traitement), luminance linéaire avant → après**
- Départ : image 0,073 → 0,076 ; bande médiane 0,121 → 0,131 ; autour du point de fuite 0,189 → 0,197.
- Calme 0,075, sommet 0,100, pluie 0,112.
- L'effet est réel mais discret, et la séparation des plans de 0,12 **n'est pas atteinte à l'image** : les corps de façade
  proches sont à 0,16 de luminance (gris bleuté), au-dessus de la brume (0,05 à 0,07). Tant que C4 n'a pas assombri les corps et
  hiérarchisé les fenêtres, la brume ne peut pas inverser l'ordre des valeurs. La séparation est tenue sur la formule (test
  `les_plans_sont_separes_en_valeur`, corps éteints à 20, 150 et 900 m, silhouette d'horizon sous la brume).

**Non fait / non tenu**
- Coût avant/après aux trois paliers : non mesuré (le rendu logiciel ne donne pas un temps GPU utilisable).
- Les panneaux de trafic (`traffic_panel.wesl`), les faisceaux et les hologrammes de graffiti n'appellent pas
  l'atmosphère : seuls façade, route, enseigne, véhicule et repères sont branchés (liste de la fiche).
- `KickWave` : sans `RoutingPlugin` (démos), les âges restent à 60 s ; la coquille n'a été vue que sur la scène forcée.
- Le vent de la brume ne déplace que les poussières (la formule analytique n'a pas de bruit 3D : arbitrage du plan).

**Tests rouges, tous antérieurs à C3** (mêmes que le journal de C2) : `cf-operator` `shot_names`, `cf-world-neon`
`signs::golden` (3) et `tests/sky` (2), `cf-audio` `player` (pas de carte son). `tests/signs` est vert. Clippy `-D warnings`
du workspace vert sous Rust 1.100.

**Environnement** : captures avec `apt-get install libxkbcommon-x11-0 mesa-vulkan-drivers` et
`VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json`. **Disque** : `cargo test -p cf-world-neon` écrit ~14 Go de binaires
de test dans `target/debug/build/cf-world-neon/` ; les dossiers périmés s'y accumulent (256 variantes, 20 Go) et saturent la
session. Les supprimer entre deux passes (`find target/debug/build/cf-world-neon -maxdepth 1 -mmin +15 -exec rm -rf {} +`).

**Preuves** : 27 tests (`atmosphere::`), dont `proptest` de la transmittance contre intégration numérique, tube contre
intégration numérique, bornes de la phase et de la coquille, limiteur de la bouffée, indépendance à la cadence ; captures
`docs/captures/C3/` (avant, après, calme, sommet, coquille de kick, pluie).

**Prochaine session** : C4 · Sol, façades et matériaux (commencer par assombrir les corps de façade, voir les mesures).

### 2026-11-10 · C2 Image finale · ✅ (suite)

**Fait**
- Comparaison de tonemapping, la seule pièce manquante : `CF_TONEMAP=agx` dans `postfx_demo`, mêmes étapes, même scène,
  capture `docs/captures/C2/9-tonemap-khronos-contre-agx.png` (Khronos à gauche, AgX à droite).
- Mesures (rendu logiciel, étape « kick ») : Ȳ 0,141 (Khronos) contre 0,249 (AgX) ; saturation moyenne 0,173 contre 0,105 ;
  p99 de luminance 0,89 contre 0,79.

**Décision : `KhronosPbrNeutral` reste.** AgX relève les noirs (Ȳ ×1,8), désature d'environ 40 % et donne une image
voilée, à l'inverse du but de C2 (« tenir ses blancs et ses noirs ») et de la charte néon saturée. Khronos garde les noirs
profonds et les teintes de la palette. Pas de changement de code de rendu.

**Environnement** : la session n'avait ni `libxkbcommon-x11` ni pilote Vulkan logiciel (lavapipe) ; installés avec
`apt-get install libxkbcommon-x11-0 mesa-vulkan-drivers` pour les captures. À ajouter au hook de session si on veut
que les captures marchent sans manipulation.

**Tests rouges confirmés antérieurs à C2** : `cf-world-neon` `signs::golden` (3), `tests/signs` (2) et `tests/sky` (2) échouent à
l'identique sur `361407d` (fin de C1), rejoués ici. Ce sont des écarts de données Sillage (catalogue, slogans) et de décompte
d'entités du ciel (20 au lieu de 18), pas du post-traitement. `cf-operator` `shot_names` (plan `drone-pov` sans nom français) n'a
pas été rejoué avant C2 mais C2 ne touche pas `cf-operator`. À traiter dans un chantier dédié, pas ici. Total : 2413 réussis, 8 en échec,
clippy `-D warnings` vert.

**Passé ✅** : les critères non tenus sont consignés ci-dessus (`[~]`), aucun n'est caché. Restent à traiter ailleurs : Ȳ sur la vraie ville (C3/C4 en dépendent), référence de parité Sillage à régénérer,
test GPU de la remise à zéro de l'historique à la coupe, rayons à valider à l'œil.

### 2026-11-10 · C2 Image finale · 🟨

**Fait**
- Bloom : seuil 1,0, genou 0,5, queue `0,5 + 0,3·brume` (`PostFxSettings::mist`), pulsation inchangée.
- Étalonnage (`grade.wgsl`) : aberration ciblée (nulle pour r < 0,35, bornée à 0,01, enveloppe `TR` 2/90 ms), halation, rayons
  en espace écran (palier 0 seul), défilement UV glitché **[L]** (`ShowFx::glitch`, armé seulement si le limiteur accepte le flash).
- Grain : nouvelle passe `cf_grain` après le tonemapping, `lowbias32` (aucun `sin`), multiplicatif, 24 i/s, 0,06 → 0,03. `node.rs`
  est devenu générique (`FullscreenPass`) pour servir l'étalonnage et le grain.
- Persistance : `persist.wgsl` + `persist_node.rs`, deux textures demi-résolution créées à l'ouverture (recréées au redimensionnement),
  avant le bloom ; vidée à chaque coupe via `ShotCuts` (incrémenté par `cf-cinema`) et quand le palier de qualité la coupe.
- Outil de mesure `postfx::measure` (Ȳ, part émissive dans la palette, ice, histogramme de teintes, part du bloom), branché dans `postfx_demo`.
- Captures : `docs/captures/C2/` (8 étapes).

**Mesures (scène démo, rendu logiciel)** : Ȳ = 0,039, bloom = 20 % de Ȳ (≤ 25 %), ice 0,76 % (< 2 %), émissifs dans la palette 20 %
(la démo a une charte RVB et une ligne ambrée : critère 70 % pour C4, pas jugé ici).

**Décisions / écarts**
- Écart assumé à Sillage (règle 7) : seuil, genou, grain. La référence three.js (`tools/sillage-golden/postfx`) garde le grain additif ;
  les écarts de parité attendus ont grossi, non re-mesurés.
- Halation : 8 prises sur anneau dans le shader d'étalonnage, pas la 2ᵉ étage de la pyramide du bloom (inaccessible dans Bevy).
- Fraîcheur `E_f` de la persistance : approchée par `heat` (pas de fraîcheur dans `ShowFxInput`).
- Paliers : rayons au palier 0, halation et persistance jusqu'au 1.
- La toolchain de la session était en 1.97 ; mise à jour en 1.99 (exigence du dépôt).

**Non fait / non tenu**
- Comparaison `KhronosPbrNeutral` / `AgX` : non faite, KhronosPbrNeutral reste.
- Critère « Ȳ sur la scène de référence » : tenu sur la démo seulement ; Ȳ cible 0,06 non testé sur la ville.
- Tests de parité Sillage : pas de test automatique cassé, mais pas de nouvelle référence régénérée (bun/Playwright absents).
- Pas de test d'historique vidé à la coupe côté GPU (seulement la logique `Persistence`, testée).

**Tests rouges hors périmètre** (aucun fichier touché par C2) : `cf-operator` shot_names, `cf-world-neon` signs::golden (3), tests `signs` (2) et `sky` (2), et `cf-audio` `player` (`reordering_the_list…`, probablement sans carte son). Non confirmés sur un `main` propre. `cf-render` et `cf-cinema` sont verts, clippy du workspace aussi.

**Reprise** : AgX en capture côte à côte, régénérer la référence Sillage, vérifier la persistance avec un vrai défilement, puis passer ✅.

### 2026-11-10 · C1 Signaux et dramaturgie · ✅

**Fait**
- `cf-analysis::filters` : attaque/relâchement, crête avec maintien, One-Euro, borne de pente, ressorts critique et
  sous-amorti (intégration exacte), Schmitt, zone morte, z-score adaptatif, niveau dB + AGC + courbe.
- `cf-analysis::subbands` : `SB`/`PB` en biquads (cascade de deux, double précision, RMS sur 1024 échantillons),
  `LM`/`HM`/`TR` lus dans le spectre en octets déjà calculé pour le détecteur de kicks (aucune FFT de plus), flux
  z de `PB` et `TR`, HFC z, transitoire, spectre 32 bandes One-Euro. Champs **ajoutés** à `AudioFeatures`.
- `cf-render::audio::routing` : types `Route`, matrice RON validée (`default_routing.ron`, 22 routes qui reprennent
  P2 §2.2 et §2.3), chaîne de filtrage par route, `RoutingEngine`, `FilteredSignals`, `KickWave` (âges des 4
  derniers kicks), `RoutingPlugin` ajouté par `CfAudioPlugin`.
- `cf-show::density` : `Δ` et ses cinq états, fatigue, respiration imposée, pré-drop **[L]** ; publiée dans
  `ShowState::density` et `Res<VisualDensity>`.

**Décisions**
- One-Euro : lissages en `1 − exp(−2π·f·Δt)` au lieu de `1/(1+1/(2π·f·Δt))` (dépendant de la cadence) ; mesuré à
  moins de 1 % d'écart entre 30, 60 et 144 i/s.
- Les niveaux de sous-bande sont des RMS linéaires non normalisés ; AGC, courbe et seuil sont par route. Sur une
  capture, `SB`/`PB` voient le signal avant le gain automatique du micro, `LM`/`HM`/`TR` après : l'AGC par route
  absorbe l'écart.
- Onde de kick en **âges** (s) et non en horodatages : un `f32` perd la milliseconde après une heure d'horloge.
- Plusieurs routes sur une cible : maximum. Routes sous limiteur : un seul `FlashLimiter` (cadence, écart, plafond),
  chaque route a sa propre pente bornée à `1/MIN_FADE` ; flashs coupés ou respiration : sortie à 0.
- Pré-drop : la frappe n'est pas prévisible en direct. Le chef offre un creux seulement quand une montée a armé un
  drop, que l'intensité dépasse 0,7 et que la fin de phrase est à portée (jusqu'à 4 temps si le contraste du
  climax est insuffisant) ; un seul creux par frappe, par un `FlashLimiter` voie `Sweep` dédié à `Δ`.
- Fatigue de `Δ` comptée sur la densité voulue (avant plafond), sinon le plafond remettait le compte à zéro.
- Table de `Δ` : calme 0,35 / groove 0,65 / sommet 1,0 (DA donne des plages par état, pas la table).

**Écarts / non tenu**
- Pas de test d'allocation propre à `RoutingEngine::update` (aucun `Vec` dans la boucle par construction). La boucle
  d'analyse est couverte par `tests/no_alloc.rs` existant, qui passe avec les sous-bandes.
- `KickWave` et `FilteredSignals` ne sont pas encore des uniformes GPU : aucun shader ne les lit avant C2 à C4.
- `real_drop` n'est toujours pas détecté par l'analyse ; le pré-drop repose sur la montée détectée.
- Pas de capture : C1 ne change aucun rendu.
- Tests rouges **hors périmètre**, déjà présents sur `main` d'après leur objet et qu'aucun fichier de ce chantier ne
  touche : `cf-operator` `shot_names` (plan `drone-pov` sans nom français), `cf-world-neon` `signs::golden` (3 tests
  de catalogue de Sillage), `cf-world-neon` tests `signs` et `sky`. Non confirmé sur un `main` propre (recompilation
  trop longue) : à vérifier d'abord par la session suivante.

**Preuves** : 12 tests de filtres, 6 de sous-bandes (sinus 40/100 Hz > 6 dB, bruit rose, transitoires), 8 de
densité (+ instantané `insta`), 11 de routage ; clippy `-D warnings` du workspace vert.

**Prochaine session** : C2 · Image finale.

### R1 · Contrat rythmique (2026-11-22)

Trois couches : Mouvement (phase, pondéré par `grid_trust`), Accents (kick, pouls, transitoire, attaque, charleston :
toujours calés sur le son), Énergie (inchangée). Détail et mode d'emploi : `docs/rythme.md`.

- `grid_trust` : une seule confiance dans la grille (`routing/trust.rs`), lissée (montée 2,0 s, descente 0,8 s).
- `FilteredSignals` publie `grid_beat`, `kick_count`, `kick_now`, `kick_beat`, `*_accent` ; `RhythmInputs` regroupe énergie
  et signaux pour les systèmes Bevy.
- Migrés : cinéma, trafic, cascades, pilote, voiture, faisceaux, enseignes DJ, façades, ciel, météo, route, post-process,
  atmosphère, chute, intro, conducteur (le hochement se détend sans confiance, le coup de kick reste).
- Cliquet : `crates/cf-render/tests/rhythm_contract.rs` ; la liste `rhythm_allowlist.txt` ne contient plus que le
  producteur de la grille et des faux positifs justifiés.

**Écarts / non tenu**
- Les coupes `Beat/Bar/Phrase` de `cf-cinema` (`CueTracker`) comptent encore les kicks ; à recaler sur la grille avec C9 (R2 a livré la sonde pour juger le recalage, voir le journal R2).
- Constantes (`grid_trust`, `KICK_PULSE_TAU_S` = 0,11 s) non réglées sur le matériel cible ; rien n'a pu être jugé à
  l'image ni à l'oreille ici.
- Test rouge antérieur à R1 : `cf-world-neon` `facade::rooms::tests::le_rayon_touche_une_paroi_de_la_boite` (cas proptest figé).
- Tests de migration : surtout via les primitives partagées (`KickWave::pulse`, `register_kick`, `dance_beat`, `from_signals`)
  et le cliquet ; un test de confiance dédié seulement pour le conducteur.

**Prochaine session** : R2 · Sonde de test (fait, voir ci-dessous).

### R2 · Sonde de test (2026-11-22)

Un serveur MCP `cf-probe` (`crates/cf-probe`) et une sonde dans l'application (feature `probe`, drapeau `--probe`,
`crates/cyber-funk/src/probe/`), reliés par un canal TCP local en JSON par ligne (`crates/cf-probe-proto`). Mode d'emploi,
exemples et lecture du rapport : `docs/sonde.md`.

**Fait**
- Outils : `launch`, `stop`, `attach`, `send_action`, `state`, `capture`, `step`, `log` (via `dbg.py`), `measure_sync`.
  Toute erreur est un résultat d'outil, jamais un plantage ; l'application lancée ne survit pas au serveur.
- `measure_sync` : trace par image (temps simulé et mural, `kick_now`, phase, confiance, luminance de la commande d'image),
  analyse pure `analyze` (retard moyen, gigue, pente, délai de confiance), verdict `Ok/TooLate/TooJittery/Drifting/NoData/Unreliable`,
  seuils 60 ms / 25 ms / 40 ms par minute. Temps réel par défaut ; `fixed_step` en option.
- Premier relevé réel (piste `Chase`, 20 s, temps réel, 1135 images, `sim_to_wall_ratio` 1,0002) : 54 kicks, retard
  moyen 0 ms, gigue 0 ms, dérive 0, verdict `Ok`. Portée : la commande de luminance (bloom + flash + sweep) réagit dans
  l'image même du kick, résolution d'une image (environ 1/60 s) ; borne basse interne, rien sur la latence
  audio → haut-parleur ni GPU → écran, ni sur la justesse de la grille (`trust_rise_s` nul). Une piste, une machine.
  Le relevé a démasqué un bug d'`analyze` (`NoData` sur cette trace : la montée était cherchée après l'image du kick),
  corrigé au commit 23fc9f3. Détail et capture : `docs/sonde.md`, `docs/captures/R2/chase-20s.png`.

**Écarts / non tenu**
- Relevé pris par un script TCP jetable (non versionné), pas par le serveur MCP branché dans Claude Code ; non vérifié :
  carte son de la cible, projecteur, GPU de la cible. Les seuils 60/25/40 restent provisoires.
- Variables d'environnement de `launch` non vérifiées : `fixed_step` (`CF_PROBE_STEP_S=0.05`), `software_render`
  (`WGPU_FORCE_FALLBACK_ADAPTER=1`).
- `capture` est asynchrone : le fichier apparaît quelques images après la réponse ; le nom reçoit `.png` (passer un nom
  sans extension).
- `measure_sync` n'est valide qu'en temps réel (`sim_to_wall_ratio` proche de 1, contrôle à 10 %) ; en `fixed_step` le
  verdict est `Unreliable`. Le retard mesuré est une borne basse (ni émissif du monde, ni GPU, ni affichage).
- Pas de grille de référence pour les pistes de démo : aucune vérité terrain pour `grid_trust`, pas de `*.grid.ron`.
- Un `Ping` juste après `probe.json` peut répondre `Error("délai")` tant que l'application charge.
- Test rouge antérieur, inchangé : `cf-world-neon` `facade::rooms::tests::le_rayon_touche_une_paroi_de_la_boite`.

**Prochaine session** : C5+C6 · Ville (distribution, archétypes et habillage).
