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
au budget unique (`FlashLimiter::link(gate, FlashSource::…)`, guichet `cf_runtime::FlashBudget::gate()`, idempotent, à
appeler dans le système de l'effet à chaque image). Un départ exige le jeton de l'écran : au plus un par image, 3 par
seconde glissante, écart ≥ 0,25 s, rien en FlashKill/respiration. Priorités par réservation : drop > look/macro/coupe
caméra > monde ; refusé, l'effet joue **sans flash** (pas de file d'attente). Le budget est servi en `CfSet::Present`
(`FlashServe`), avant le post-process ; logique pure dans `cf_show::limiter::budget` (proptest
`tests/flash_budget_props.rs`). Les coupes caméra dont la luminance estimée (part de ciel × palette,
`cf_cinema::director::luma`) varie de plus de `CUT_FLASH_DELTA` y comptent aussi ; refusées, elles deviennent un fondu.
Journal : `flash.denied`, une ligne par seconde (compte, motif, source la plus refusée, départs). **Un nouvel effet qui
flashe sans `link` échappe au budget : c'est un bug.**

**Verrou final mesuré.** Le budget compte des départs *déclarés* ; le verrou regarde l'image *reçue*. Dernières passes du
post-process du compositeur (après grain, donc tonemapping : luminance affichée, linéaire 0..1) : `cf_flash_measure_in`
(compute : grille 16 × 9 de l'image d'entrée), `cf_flash_ceiling` (l'image **en cours**, assombrie ou éclaircie
juste assez pour borner la variation de la moyenne de chaque case, `cf_show::limiter::tone` ; seul le rouge saturé se mêle
à la couleur moyenne précédente de la case. **Jamais d'image passée rejouée** : elle laissait des copies derrière les
lumières, refusées par le propriétaire) puis
`cf_flash_measure` (grille 16 × 9 de la sortie, luminance relative et rouge saturé, lue sans blocage avec 2 à 4 images de retard, anneau de 4
tampons, zéro allocation). Logique pure : `cf_show::limiter::meter` (détecteur WCAG 2.3.1 : transitions ≥ 10 % avec le
plus sombre < 0,8 ; rouge `(R−G−B)×320` ≥ 20 ; surface ≥ 3 cases d'un champ 6 × 3, ≈ 2,1 % de l'écran) et
`cf_show::limiter::ceiling` (plafond : engagé à 5 transitions/s, 3 en FlashKill/respiration ; gel à l'engagement jusqu'à la
mesure de la dernière image libre, pente 0,5 /s, tenue 1 s, relâchement en fondu 1,5 s ; seuil `min(5, 8 − k)` selon le retard `k` de la mesure ; retard > 0,2 s ou 7 images → engagé ; pendant le
plafonnement le budget refuse tout départ : `FlashBudget::set_ceiling_hold`). **La preuve compte le retard** : ce qu'on
corrige est l'image `N + k`, voir la doc de `ceiling.rs` ; elle est vérifiée par proptest
(`tests/flash_ceiling_props.rs`, retard 1–6 images). Journal : `flash.measured` (par seconde avec ≥ 1 flash mesuré :
flashs, transitions, pic, part d'écran, action, `zone` dominante et `cells` : carte 16 × 9 des cases qui ont flashé),
`flash.ducked` (début/fin) et `flash.summary` (bilan cumulé chaque minute et à la fermeture : part du temps plafonné,
flashs/s hors drop et en drop ; `warn` au-delà de 5 % ou de 1 flash/s). Voyant « Image mesurée » dans la barre
d'onglets de l'opérateur. Toucher aux seuils = relancer le proptest **et** une répétition (`--rehearse` ; sous Xvfb en cloud).

**Le verrou est un filet, pas un lissage.** Cible : plafond engagé < 5 % du temps, ≤ 1 flash/s mesuré hors drop. Si
le bilan dit autre chose, c'est le **contenu** qu'on corrige, jamais les seuils du verrou.

## Règles de contenu : ce qui a le droit de pulser 🔴

WCAG compte l'amplitude, pas la vitesse : une zone d'au moins 3 cases d'un champ 6 × 3 (≈ 2,1 % de l'écran) dont la
luminance moyenne varie de 10 % (relative, linéaire, après tonemapping) fait une transition, quelle que soit la pente.
Un kick à 128 BPM qui fait monter **et** redescendre une telle zone, c'est 2,1 flashs/s. Il en va de même pour tout ce
qui passe vite devant la caméra : une tour aux fenêtres vives qui traverse trois cases voisines fait une montée et une
descente (cause dominante des flashs mesurés à l'étape 6 : état et mesures dans `docs/ETAT.md`, analyse dans
`docs/PANNES.md`, limites connues).

- **Une lumière qui bat sur le kick lit `FilteredSignals::kick_glow()`**, l'accent lumineux borné
  (`cf-runtime/src/audio/routing/glow.rs`) : sommet `GLOW_PEAK` = 0,2 (≈ 0,15 atteint à 128 BPM), montée en
  `GLOW_RISE_S` = 0,08 s au moins, descente exponentielle `GLOW_RELEASE_S` = 0,16 s. Les shaders gardent leurs gains
  `1 + a·pouls` ; c'est le pouls qui est doux. Route, ciel (dôme, anneau, aurores, planètes, étoiles), façades
  (antennes, vague des fenêtres), brume, pouls des enseignes, bloom : tous sur l'accent.
- **L'impulsion brute `kick_pulse()`** (0 → 1 en une image) est réservée au **mouvement** (secousse, champ de caméra,
  danse du pilote), aux **seuils** (pas de changement de LOD pendant un kick) et aux **déclencheurs** d'effets reliés au
  budget de flashs. Liste fermée, raison par ligne : `cf-render/tests/glow_allowlist.txt` (cliquet `glow_contract.rs` :
  un fichier qui lit l'impulsion brute sans y figurer fait échouer les tests).
- **Le monde (et le réalisateur) ne lit jamais `AudioFeatures`** : l'énergie (bandes, volume, intensité, section, tempo, timbre, temps
  audio) passe par `WorldAudio` / `WorldEnergy`, le rythme et les accents par `FilteredSignals` (contrat documenté dans
  `cf-runtime/src/audio/world.rs`). Cliquet : `cf-world-neon/tests/world_signals_contract.rs` (couvre
  `cf-world-neon` et `cf-cinema` ; liste `world_signals_allowlist.txt`, vide, ne fait que rétrécir). Un champ d'analyse de plus pour le monde s'ajoute à
  `WorldEnergy`, documenté.
- **Un flash franc** (enseigne, faisceau, repère, trafic, flash du show) passe par un effet relié au budget
  (`FlashLimiter::link`) : compté, espacé, refusé au besoin.
- **Budget d'amplitude d'un nouveau contenu** : à sommet d'accent (0,2), la variation de la luminance moyenne de toute
  zone de 2,1 % de l'écran reste sous 10 % (viser 5 %). Le test `cf-runtime/tests/glow_grid.rs` le tient pour un contenu
  qui varierait de 25 % sous l'impulsion brute sur tout l'écran.
- **Mesurer** (répétition `--rehearse`, sous Xvfb en cloud ; l'audio avance au pas de l'image : sortie cadencée) : `luma.csv` du dossier de
  `--rehearse` + `python tools/flashcal/analyze.py <dossier>/luma.csv` (variation par kick et par case, médiane et 90e
  centile) ; `flash.summary` au journal. Élimination sans recompiler : `CF_MUTE=kick,targets,bloom`,
  `CF_GLOW_PEAK=<sommet>`, `CF_GLOW_RAW=1` (le pouls brut d'avant, pour la mesure « avant » avec le même binaire).
  Comparer sur la même entrée : `--replay <session> --replay-render` (pas de temps et audio de l'enregistrement).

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
  `cf-runtime/src/show/autosave.rs` : capture pure sur le fil d'image, I/O **uniquement** sur le fil `cf-autosave` (`save_writer.rs`)
  (canal borné, `try_send` : un disque lent saute une sauvegarde, jamais une image). Effacée à l'arrêt du show
  (`Stopping`) et à la fermeture propre (`AppExit::Success`) ; gardée sur une sortie en erreur.
- Au démarrage (`cyber-funk/src/resume.rs`), si une sauvegarde du même événement a moins de 15 min (fenêtre de
  Sillage) : relance du superviseur → reprise **d'office** (`RunOrder::Resume` : pas d'ouverture, quartier levé) ;
  lancement manuel → reprise **proposée** en un clic. Journal : `show.resume` (`resumed`, slot, cue, `age_s`, ou
  `reason`). Pas de sauvegarde en `--soak`, `--rehearse`, `--self-check`.

## Rejeu déterministe et voyant de santé

- **Enregistrement des entrées** (`cf_show::replay`, branché dans `cf-runtime/src/show/{frame,record}.rs`) : à chaque image
  où le chef tourne, `run_show` écrit dt, horloge, heure locale (ms), audio **compacté** (`ShowAudio` : les 7 champs que
  lit le chef, intensité sur 16 bits — le chef reçoit cette valeur quantifiée, même sans enregistreur), actions, gestes
  du monde depuis l'image précédente (`ShowDirector::tape` : ordres et déclencheurs pris, ralentis, marques de
  fraîcheur), réponse du guichet de flashs au creux, puis l'**empreinte** de l'état et des faits (`Fingerprint` :
  `Debug` haché, 64 bits + 18 groupes). Un chef neuf (ouverture, reset, reprise, rechargement des looks) écrit un début
  de segment (`ShowRuntime::segment`). Fil `cf-replay`, blocs de 8 Kio, parc de tampons fixe : zéro allocation par
  image, un canal plein saute un bloc. Fichier `<session>/inputs.cfrec`, ~15 Mo/h à 60 i/s. Journal `replay.recorded`.
- **Règle** : un nouveau geste du monde sur le chef passe par une méthode de `ShowDirector` qui l'inscrit sur la bande
  (`director/tape.rs`), jamais par un accès direct à son état ; un nouveau champ de `ShowState` doit être rangé dans un
  groupe de `replay/fingerprint.rs` (la déstructuration exhaustive l'impose) ; un nouveau champ d'`AudioFeatures` lu
  par le chef s'ajoute à `ShowAudio` (sinon le rejeu diverge, et le dit). Toute nouvelle `Action` reçoit une étiquette
  dans `replay/codec.rs` (jamais réutilisée) et `FORMAT_VERSION` monte si le format change.
- **Rejeu** : `cyber-funk --replay <session>` (logique seule, sans GPU : 10 min de show en ~1 s) ou `--replay-render`
  (l'application complète pilotée par l'enregistrement, chef **scellé** : le monde voit les mêmes ordres, ses gestes ne
  changent rien). Premier écart : image, instant, groupe de champs et valeur du rejeu. Hors comparaison : rendu, GPU,
  audio réel, monde, heure murale.
- **Voyant de santé** (`cf_runtime::health` : logique pure `logic.rs` + `inputs.rs`, golden testé ; images/s et verrou lus par
  `cf_runtime::feedback`, que le rendu écrit) : images/s et p99, audio, MIDI,
  watchdog, sauvegarde continue, verrou final, enregistrement → vert/orange/rouge, rouge immédiat, sinon 2 s de tenue ;
  journal `health` à chaque changement. Une nouvelle source de panne s'y ajoute (entrée + règle + golden).

## Préchargement

À l'ouverture d'un show : charger tous les assets référencés par toutes les listes de cues, compiler tous les
pipelines (scène de préchauffe hors écran), générer les textures procédurales (enseignes, glyphes). Afficher la
progression. **Rien ne se charge pendant le show.** Un asset manquant est signalé à l'ouverture, pas au moment du cue.

## Tests d'endurance

- Simulation accélérée de 6 h (logique seule) : mémoire stable, pas de dérive d'horloge, compteurs bornés.
- Test réel de 6 h avec rendu : courbe mémoire CPU/GPU plate après le premier quart d'heure, aucune image > 50 ms
  hors changement de DJ.
- **Deux seuils d'image lente, nommés dans `cf_debuglog::frame`** : `HITCH_FRAME_MS` = 50 ms (saccade visible :
  critère d'endurance, orange du voyant de santé, compté) et `SLOW_FRAME_MS` = 100 ms (incident : `perf.slow_frame` au
  journal, rouge du voyant). Le journal ne montre donc pas toutes les images qui font échouer l'endurance : le verdict
  se lit dans le CSV de `--soak` (`--soak-report`), pas dans `events.jsonl`.
