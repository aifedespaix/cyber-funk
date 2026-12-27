# Pannes et replis : couverture des tests (J9-02)

Chaque panne du skill `live-safety` a un test automatisé. Les injecteurs (feature `fault-injection` de `cf-show`) ne sont
jamais compilés dans le binaire livré : `cargo test -p cf-show --features fault-injection`.

| Panne | Repli attendu | Vérifié par |
| --- | --- | --- |
| Perte de l'audio (périphérique débranché, flux figé) | le monde ralentit (`live = false`), reconnexion par nom, retour à `live = true` | `cf-audio` `capture::supervisor` (`reconnects_by_name_after_unplug`, `stalled_stream_is_reopened`), `cf-analysis/tests/reconnect.rs` |
| Perte du MIDI Clock (2 s) | tempo audio, sans saut de phase | `cf-analysis/tests/tempo_arbiter.rs` (`clock_takes_over_audio_then_loss_falls_back_without_phase_jump`) |
| Contrôleur MIDI débranché | reconnexion automatique par nom, clavier toujours actif | `cf-control/tests/midi_hotplug.rs` |
| Look corrompu (vide, tronqué, octets illisibles) | le fichier est écarté, les cues concernés jouent le look calme, l'événement s'ouvre | `cf-show/tests/fault_look.rs` |
| Look calme lui-même corrompu | refus net à l'ouverture, avant le show (aucun repli possible) | `cf-show/tests/fault_look.rs` |
| Sauvegarde corrompue | rapportée, jamais de panique | `cf-show/tests/persist.rs` |
| Plantage du processus (panique hors du chef, pilote graphique, processus tué) | le superviseur relance l'application en ~1 s ; au plus 5 relances par 10 min, puis abandon. La relance **reprend le set** au créneau et au cue de la dernière sauvegarde (≤ 5 s de retard), sans la séquence d'ouverture ; journal `show.resume` (créneau, cue, âge) ou sa raison de refus | `cyber-funk` `supervisor::tests`, `resume::tests` (reprise d'office ou proposée, refus) ; `cf-runtime` `show::autosave::tests` (une sauvegarde / 5 s sur le fil `cf-autosave`, effacement à l'arrêt, capture → écriture → relecture → même créneau/cue) ; `cf-world-neon` `run::tests` (la reprise saute l'ouverture) ; `cf-show/tests/persist.rs` |
| Sauvegarde d'un autre événement, de plus de 15 min, ou dont le cue n'existe plus | ignorée : le show part du début, la raison est au journal (`show.resume`, `resumed: false`) | `cf-show/tests/persist.rs` (`check_says_why_a_readable_save_is_refused`), `cf-runtime` `show::autosave::tests` |
| Gel de la boucle principale (aucune image pendant `--stall-restart-s`, 20 s par défaut) | le watchdog journalise `watchdog.restart`, abandonne le processus (code 75) ; le superviseur relance | `cf-debuglog` `le_watchdog_signale_un_gel_puis_la_reprise` ; abandon à vérifier sur machine (voir banc) |
| Plusieurs effets qui flashent ensemble (post-process, voiture, trafic, enseignes, façade, faisceaux, gerbe du drop, brume, orage, astres, hyperespace, monuments, tenue du pilote, enseigne du DJ, routage audio, creux de densité) ou coupe caméra sombre ↔ clair | **un seul budget pour tout l'écran** (`cf_runtime::FlashBudget`, servi en `CfSet::Present` avant le post-process) : au plus 3 départs par seconde glissante, écart ≥ 0,25 s, rien quand FLASHS est coupé ou en respiration ; priorité drop > look/macro/coupe > monde ; un effet refusé joue sa version sans flash, une coupe sombre ↔ clair refusée devient un fondu ; journal `flash.denied` agrégé par seconde | `cf-show` `limiter::budget::tests`, `cf-show/tests/flash_budget_props.rs` (proptest : N demandeurs, ordre et cadence aléatoires, jamais > 3/s ni écart < 0,25 s ; FlashKill → aucun départ) ; `cf-runtime` `flash_budget::tests` (trois effets dans une `App`, un seul passe) ; `cf-cinema` `director::luma` (coupe sombre → clair comptée, adoucie sans budget) |
| Variation dangereuse que le budget n'a pas vue : effet non relié au budget (`link` oublié), émission qui bat sans limiteur, changement de palette, bloom qui s'emballe, coupe mal estimée, rouge saturé qui clignote | **verrou final mesuré** : la carte graphique réduit chaque image finale (après tonemapping et grain) à une grille 16 × 9 (luminance relative, rouge saturé) lue avec 2 à 4 images de retard ; détecteur WCAG 2.3.1 (`cf_show::limiter::meter` : transitions ≥ 10 % dont le plus sombre < 0,8, rouge `(R−G−B)×320` ≥ 20, surface ≥ 3 cases d'un champ de 6 × 3 ≈ 2,1 % de l'écran). À 5 transitions sur une seconde (2,5 flashs ; 3 en FLASHS coupé / respiration), le plafond (`cf_show::limiter::ceiling`) **lisse la sortie** (luminance moyenne de chaque case bornée à 0,5/s : l'image en cours est assombrie ou éclaircie juste ce qu'il faut, sans jamais rejouer une image passée ; le rouge saturé se mêle à la couleur moyenne précédente de sa case ; gel jusqu'à la mesure de la dernière image libre, tenue 1 s, relâchement en fondu de 1,5 s, jamais de coupure) et le budget refuse tout départ. Le seuil se resserre avec le retard réel `k` de la mesure (engagé dès `n + k ≥ 8`) ; mesure en retard de plus de 0,2 s ou 7 images → plafond engagé par prudence. Journal `flash.measured` (une ligne par seconde avec ≥ 1 flash mesuré) et `flash.ducked` (début/fin) ; voyant « Image mesurée » dans la barre d'onglets | `cf-show` `limiter::meter::tests`, `limiter::ceiling::tests` ; `cf-show/tests/flash_ceiling_props.rs` (golden WCAG ; proptest : stroboscope jamais manqué, sortie jamais > 3 flashs/s quels que soient l'entrée, la cadence et le retard 1–6 images) ; `cf-render/tests/flash_ceiling.rs` (`App` sans GPU, carte simulée : stroboscope 15 Hz plafonné, budget retenu, image calme intacte) ; rendu réel sous Xvfb + lavapipe (voir le banc) |
| Contenu qui bat sur le kick, ou image qui « travaille » le verrou en continu (plafond engagé la plupart du temps) | **règle de contenu** : toute lumière qui bat sur le kick lit l'accent borné `FilteredSignals::kick_glow()` (sommet 0,2, montée ≥ 0,08 s, descente τ 0,16 s) ; l'impulsion brute est réservée au mouvement, aux seuils et aux déclencheurs reliés au budget (liste fermée `cf-render/tests/glow_allowlist.txt`) ; bloom sur l'accent borné. Bilan `flash.summary` au journal (chaque minute et à la fermeture : part du temps plafonné, flashs/s hors drop et en drop, `warn` au-delà de 5 % / 1 flash/s), `flash.measured` avec `zone` et carte `cells` des cases en cause | `cf-runtime/tests/glow_grid.rs` (kick 90–180 BPM, 24–144 i/s, pire contenu sur tout l'écran : aucune transition mesurée ; le pouls brut en faisait ≥ 2 flashs/s) ; `glow.rs` (proptest : pente et amplitude bornées ; instantané) ; `glow_contract.rs` (cliquet) ; `cf-world-neon/tests/world_signals_contract.rs` (cliquet : le monde ne lit jamais `AudioFeatures`, seulement `WorldAudio` / `FilteredSignals`) ; `cf-show` `limiter::{cells, tally}::tests` ; répétition sous Xvfb (banc point 10) |
| Un show part de travers (paradoxe, cue qui ne s'enchaîne pas, plafond engagé en boucle) et le journal ne dit pas pourquoi | **rejeu déterministe** : les entrées du chef du spectacle (dt, horloge, heure locale au ms, audio compacté — `live`, `kick`, `count`, `beat`, `bpm`, `section`, intensité sur 16 bits —, actions clavier/MIDI/OSC/interface et potards, gestes du monde entre deux images, réponse du guichet de flashs) sont écrites dans `<session>/inputs.cfrec` par le fil `cf-replay` (canal borné, `try_send` : un disque lent saute un bloc, jamais une image ; ~15 Mo/h à 60 i/s), avec une empreinte de l'état par image. `cyber-funk --replay <session>` rejoue sans fenêtre et donne le premier écart (image, instant, champ) ; `--replay-render` rejoue dans l'application. Journal `replay.recorded` (début/fin, taille, blocs sautés) | `cf-show/tests/replay.rs` (set simulé enregistré → rejeu identique ; reset et reprise ; écart injecté trouvé à son image ; version future refusée ; bloc sauté, fin tronquée), `replay_props.rs` (proptest : actions aléatoires → toujours identique), `replay_no_alloc.rs` (aucune allocation par image, canal plein → bloc sauté) |
| Plusieurs signaux faibles en même temps (images lentes, sous-alimentations, contrôleur débranché, sauvegarde en retard, verrou engagé) | **voyant de santé** dans la barre d'onglets : vert / orange / rouge, causes en infobulle ; rouge affiché tout de suite, tout autre changement après 2 s de tenue ; journal `health` à chaque changement | `cf-runtime` `health::logic::tests` (golden des états, hystérésis) |
| Panique d'un système | attrapée, journalisée ; après 3 images de suite le système est désactivé et le dernier état reste affiché | `cf-show` `guard::tests`, branchée sur `run_show` (`cf-runtime/src/show`) |

## Banc manuel (ce que les tests ne couvrent pas)

À faire sur la machine cible, avant chaque grand soir :

1. Débrancher puis rebrancher l'interface audio pendant un set : le monde ralentit, puis reprend sans redémarrer.
2. Couper l'envoi de MIDI Clock du logiciel de mix : au bout de 2 s la source de tempo repasse sur l'audio.
3. Débrancher le contrôleur MIDI : le clavier répond toujours ; rebranché, il est reconnu sans toucher à l'app.
4. Tuer le processus de l'application (pas le superviseur) pendant un show : elle revient en ~1 s, le journal de la
   nouvelle session commence par `supervisor.restart`. Sous Windows, vérifier aussi qu'une mise à jour installée
   depuis l'onglet dédié n'est pas gênée par le superviseur (il s'arrête dès que l'application sort en code 0).
5. Pendant un show, attendre 10 s puis tuer le processus de l'application : la relance repart directement au cue en
   cours (quartier debout, voiture présente, pas d'ouverture) ; `python3 tools/debuglog/dbg.py` montre `show.resume`
   avec `resumed: true`. Arrêter le show puis relancer à la main : aucune proposition de reprise.
6. Forcer un drop (`D`) pendant un passage chargé (trafic, enseignes, orage) : `python3 tools/debuglog/dbg.py` montre des
   lignes `flash.denied` (une par seconde au plus) et aucune seconde n'a `starts` > 3.
7. Verrou final : pendant un drop chargé, `python3 tools/debuglog/dbg.py timeline --ev flash.measured` ne montre aucune
   seconde à plus de 3 `flashes` ; le voyant « Image mesurée » de la barre d'onglets est vert et passe au rouge
   (« plafonnée ») si l'on force des drops en rafale, puis revient seul. Diagnostic détaillé : passes
   `cf_flash_measure_in`, `cf_flash_ceiling` et `cf_flash_measure` (ms GPU).
8. Rejeu : jouer 2 min avec quelques actions (GO, drop forcé, potards), fermer, puis
   `python3 tools/debuglog/dbg.py replay` (durée, taille, actions) et `cyber-funk --replay logs/session-…` : « Trace
   identique ». Le voyant de santé est vert pendant le show ; débrancher le contrôleur MIDI le passe à l'orange (cause
   « contrôleur déconnecté »), puis il revient au vert.
9. Renommer un fichier de look de `assets/looks/` puis relancer : le journal (`error`) liste le look écarté et chaque cue passé sur le look calme.
10. Contenu sous le verrou (sous Xvfb : `cyber-funk --windowed --no-midi --null-audio-output --no-operator --no-supervisor
    --show assets/shows/demo.ron --osc 127.0.0.1:9000 --rehearse <dossier>`, drops forcés par `/cf/drop`) : en répétition
    la musique avance au pas de l'image (sortie audio cadencée), comme en salle. Sans fenêtre opérateur le show part
    d'emblée (`CF_REHEARSE_RUN_S` secondes, 12 par défaut) ; la répétition se ferme seule (code 0, 3 si une étape reste
    bloquée), enregistrement fermé et bilan `flash.summary` final écrit. `python3 tools/debuglog/dbg.py timeline
    --ev flash.summary` donne la part du temps plafonné et les flashs/s hors drop ; `python3 tools/flashcal/analyze.py
    <dossier>/luma.csv` dit où l'image bat (transitions par case, part synchronisée sur le kick). Élimination :
    `CF_MUTE=kick,targets,bloom,facades,beams,signs,drops,facade_audio`, `CF_GLOW_RAW=1` (le pouls d'avant). Comparer sur
    la même entrée : `--replay logs/session-… --replay-render` (pas de temps et musique de l'enregistrement).

## Limites connues

- **Stroboscope rouge alternant avec une autre couleur** (bleu, blanc) : le verrou final peut laisser passer une
  transition rouge de trop (8 en une seconde au lieu de 7) : en se mêlant à l'autre couleur, le rouge passe d'un coup
  sous le seuil de saturation. Rouge et noir sont tenus. Test ignoré `un_stroboscope_rouge_et_couleur_est_plafonne`
  (`cf-show/tests/flash_ceiling_props.rs`). À corriger.
- **Rejeu** : seul le chef du spectacle est comparé. Le monde, la caméra, le rendu, le GPU et l'audio réel ne sont pas
  déterministes (le monde n'entre dans la comparaison que par ses gestes sur le chef, enregistrés). Un segment ouvert
  après un rechargement des looks par l'éditeur, ou après un bloc sauté / corrompu, n'est pas rejouable (signalé,
  jamais compté comme écart). Le show et les looks doivent être ceux de l'enregistrement (empreintes dans l'en-tête :
  show modifié → refus, looks modifiés → avertissement).

- **Contenu sous le verrou (étape 6)** : en répétition (`demo.ron`, 1280 × 720, 120 s, 3 drops), le verrou reste engagé
  la plupart du temps. Le kick n'en est qu'une petite part (moyenne synchronisée : ~1 % de luminance par case) ; par
  élimination, la cause dominante est le **défilement des façades proches** (fenêtres vives, néons) devant la caméra,
  puis la réfraction des **gouttes sur l'objectif** : chaque tour qui passe fait monter puis redescendre la luminance de
  plusieurs cases de plus de 10 %. Corriger cela touche la direction artistique (contraste en champ proche, distance de
  caméra, flou de mouvement) : à trancher avant d'y toucher (mesures dans le message du commit de l'étape 6).
- Le verrou final mesuré ne couvre pas la surcouche 2D (titres, nom du DJ) : posée après le post-process par
  l'`OverlayCompositor`, elle n'entre et ne sort qu'en fondus d'au moins `MIN_FADE`.
- Sous le verrou, le seuil de saturation du rouge (`R/(R+G+B) ≥ 0,8`) peut faire basculer un pixel d'un coup ; la pente
  bornée sur `R − G − B` le limite en pratique, sans preuve stricte.

- La garde ne rattrape que les paniques (`panic = "unwind"`, le profil par défaut). Un `abort` du système ou du pilote
  graphique n'est pas rattrapable : c'est le superviseur qui relance le processus.
- **Superviseur** (`crates/cyber-funk/src/supervisor.rs`) : actif par défaut en release, `--no-supervisor` pour s'en
  passer, `--supervisor` pour l'essayer en développement. Jamais pour `--self-check`, `--soak`, `--soak-report`,
  `--rehearse`, `--probe`.
- **Reprise** (`crates/cf-runtime/src/show/autosave.rs`, décision au lancement dans `crates/cyber-funk/src/resume.rs`) :
  l'état (créneau, cue, temps du cue, macros, graine, DJ armé) est photographié toutes les 5 s d'un show armé et écrit
  atomiquement par un fil dédié dans `<données>/cyber-funk/reprise.ron` ; il est effacé à l'arrêt du show et à la
  fermeture propre. Ne sont **pas** repris : la position dans la piste de démo (la lecture reprend), la fraîcheur
  (anti-répétition), la position du flux aléatoire (la graine seule), une passation en cours (on reprend sur le DJ
  qui jouait au moment de la sauvegarde). Pas de sauvegarde en `--soak`, `--rehearse`, `--self-check`.
- Seul le chef du spectacle est gardé pour l'instant. Les autres systèmes Bevy restent à envelopper au cas par cas avec
  `cf_show::guard::Guard`.
