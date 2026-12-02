# État des tâches J ouvertes et des corrections (session autonome du 2026-11-27)

> **Historique daté** (audit du 2026-11-27, revue du 2026-11-28). L'état courant des tâches J ouvertes est dans
> [`ETAT.md`](ETAT.md), seule source d'état.

Légende : **fait** = critère d'acceptation couvert par un test automatisé ; **partiel** = le code est là, une partie du
critère exige la machine cible ou un humain ; **reste** = non fait. `docs/TASKS.md` n'est pas modifié (c'est
l'orchestrateur qui passe les statuts).

## Corrections de la liste « Corrections à faire »

| Correction | État | Preuve |
| --- | --- | --- |
| `NeonWorld::collides` ignorait `without_city()` | **fait** | `collides`, `roof_at` et `facade` renvoient « rien » sans ville ; test `world::collides_tests::sans_ville_rien_n_est_percute` (balayage d'un couloir d'immeubles : la ville en touche, le monde sans ville aucun). Seul changement dans `cf-world-neon/src/world.rs`. |
| `SignShow::dj_on_ads` à alimenter | **fait** | Ressource `ShowAdsPolicy` (cf-render, posée par `ShowPlugin` depuis `EventSettings::dj_on_ads`) recopiée dans `SignShow` par le raccord du binaire (`wiring.rs`, `feed_sign_show`, écriture conditionnelle). Test `le_reglage_dj_on_ads_de_l_evenement_arrive_aux_enseignes`. Décision : une ressource à part plutôt qu'un champ de `ShowSheet`, pour ne pas casser les littéraux `ShowSheet { .. }` des tests de `cf-world-neon` (autre chantier en cours). |
| Ordre « lancer la cascade X » | **fait** (puce Debug) | Chaque cascade est au catalogue des événements (`stunts/catalog.rs`, famille « Cascades », colonne voitures, id `stunt:<slug>`) : l'onglet Debug affiche une puce, un pad MIDI peut viser `Action::Trigger("stunt:loop")`. Le système des cascades (`gate_stunts`) prend les déclencheurs `stunt:*` auprès du chef du spectacle et appelle `StuntDirector::request(kind)` (la même file que l'Ascension forcée). Test du catalogue ; la logique de lancement forcé est celle, déjà testée, de l'Ascension. Limite : comme toutes les puces, elle suppose que le show tourne (le chef ne reçoit les ordres qu'armé) ; le bouton d'Ascension du pad de pilotage garde son chemin sans show. À vérifier à l'œil sur le projecteur. |
| Test intermittent `l_horloge_midi_prend_la_main_et_se_publie` | **fait** (durci) | Échéances absolues (le retard d'un tour ne s'accumule plus), et jusqu'à 400 impulsions (8 s) : le test s'arrête dès que le tempo publié est dans la plage. Cause probable : sous charge, `sleep(20 ms) + update` dérivait et l'estimation sortait de 90..170 BPM. Non reproduit ici (machine peu chargée) : à surveiller en CI. |
| Budget de flashs partagé (J5-05) | **reste** | Demande une API `cf-render` commune aux trois émetteurs ; hors périmètre de cette session. |
| Licence de la CyberCar | **reste** | Décision du propriétaire. |

## J8-03 · Éditeur de looks avec aperçu : **fait** (image à valider à l'œil)

- Nouvel onglet **Looks** (`Ctrl+4`, `cf-operator/src/looks/`) : liste de `assets/looks`, formulaire complet (couches,
  palette Inchangée/DJ/livrée/personnalisée avec sélecteurs de couleur, teinte, portes de vol/cascades/caméra/trafic,
  listes blanches en cases à cocher, effets, macros et leurs paramètres), enregistrer / annuler, changement de look avec
  confirmation si modifié.
- **Application en direct** : un changement valide devient un message `ShowReload` (cf-render) → `ShowDirector::reload_looks`
  (cf-show) : le cue en cours reste, ses portes/couches/teinte sont publiées tout de suite (saut franc), les potards de
  même nom gardent leur position. Aucun ordre ni événement de cue n'est rejoué. Un reset de l'opérateur repart de la
  version éditée. Seulement en **Préparation** (verrouillé en Live, rechargement à chaud suspendu).
- **Valeur hors plage** : refusée par `validate_look` (mêmes plages que les macros), message avec chemin du champ et plage,
  champ et section en rouge, liste en tête, le show garde la dernière version valide, « Enregistrer » grisé.
- **Rechargement à chaud** : relevé de `assets/looks` toutes les 0,5 s ; fichier modifié ailleurs relu, validé, appliqué ;
  fichier invalide signalé sans rien écraser ; conflit avec un brouillon modifié → « adopter / garder ».
- Enregistrement : écriture atomique (fichier voisin puis renommage), commentaires d'en-tête du fichier conservés.
- Tests : `cf-show/tests/director_reload.rs` (4), `cf-render` `un_look_recharge_a_chaud...`, `looks::editor::tests` (5),
  `looks::form::tests`, `looks::vocab::tests`.
- **Ce qui exige l'écran** : « l'image change en moins d'une seconde » est prouvé au niveau de l'état publié (`CurrentShow`
  à jour dès la première image) ; que le projecteur de la machine cible le montre bien en Préparation (rideau d'attente)
  n'a pas pu être vérifié ici (pas d'écran). Décision : limites de la fiche respectées (Préparation seulement).

## J3-04 · Ableton Link : **partiel**

- `cf-control` : `LinkSource` (trait), `LinkClock` (estimation de tempo/phase, quantum 4, source seulement avec ≥ 1 pair),
  `FakeLink` (session simulée), `AblLinkSource` (feature `link`, `rusty_link` 0.4.9). Branché au pont des contrôles
  (`ControlBridge::set_link`, offre `TempoSource::Link` à l'arbitre, priorité de l'horloge MIDI), `ControlsStatus`
  (`link_peers`, `link_bpm`), binaire `--link` (feature `link`).
- Tests sans réseau : `LinkClock` (4), `cf-render` `ableton_link_donne_le_tempo_et_s_efface_sans_pair`, `cf-control/tests/link_real.rs`
  (la vraie session démarre ; le test à deux sessions est `#[ignore]` : il demande le multicast).
- **La bibliothèque compile ici** (CMake + C++ + libclang présents) ; feature **désactivée par défaut**. `cargo clippy
  --all-features` et `nextest --all-features` de la CI la compilent donc (cmake et libclang sont sur `ubuntu-latest`).
- **Décision de licence à prendre par le propriétaire** : `rusty_link`/Link sont **GPL-2.0-or-later** ; `deny.toml` reçoit
  une exception limitée à cette crate, et `docs/ableton-link.md` explique qu'un binaire distribué avec `--features link`
  devient GPL. Les paquets par défaut ne l'embarquent pas.
- **Reste (réseau / logiciel tiers)** : le protocole manuel de `docs/ableton-link.md` avec une vraie application Link
  (tempo suivi, phase à < 50 ms), et le test à deux sessions (`cargo test -p cf-control --features link -- --ignored`).

## J3-05 · Entrée OSC : **fait**, branché

- Déjà là : serveur UDP, adresses `/cf/...`, test de boucle locale, `docs/osc.md`.
- Ajouté : adresses inconnues transmises à la table des profils (`OscItem::Raw` → `InputSource::Osc`, bindings libres) ;
  adresse connue + argument absurde jetée et comptée ; branchement au pont (`ControlBridge::set_osc`, système `read_osc`,
  feature `osc` de `cf-render`) ; option `--osc ADRESSE:PORT` du binaire (feature `osc`).
- Tests : 2 tests de boucle locale dans `osc.rs`, `cf-control/tests/osc_binding.rs` (UDP → profil → action).

## J9-01 · Endurance : **partiel**

- Déjà là : `--soak <heures>` (actions aléatoires, CSV), `cf-show/tests/soak_logic.rs` (6 h simulées sans rendu).
- Ajouté : colonnes `slow_steady` (images > 50 ms hors passation), `in_handover`, `audio_dropped`, `audio_latency_max_ms` ;
  **verdict programmé** `--soak-report <csv>` (mémoire plate après 15 min : médiane du dernier quart vs premier quart,
  marge 5 % + 16 Mo ; aucune image > 50 ms hors passation) ; tests sur des CSV de 6 h synthétiques ; `docs/endurance.md`.
- **Reste (machine cible, 6 h réelles)** : le critère « 6 h réelles : mémoire plate, aucune image > 50 ms » et la courbe
  mémoire GPU (non portable, à relever avec l'outil du constructeur).

## J9-02 · Pannes et replis : **fait** pour ce qui est testable sans matériel

- Déjà là : `docs/PANNES.md` (7 pannes, chaque ligne avec son test), `cf-show/src/fault.rs`, feature `fault-injection`.
- Cette session n'ajoute pas de panne : le banc manuel de `PANNES.md` (débrancher l'interface audio, couper la clock,
  débrancher le contrôleur) **exige la machine de soirée**. Limite connue inchangée : seul le chef du spectacle est gardé
  contre les paniques.

## J9-04 · Guide de l'opérateur : **partiel**

- `docs/guide-operateur.md` mis à jour : onglet Looks, cascades lançables, Link et OSC (options), quatre onglets.
- **Reste** : relecture par le propriétaire et essai par une personne qui ne connaît pas l'application (critère humain).

## Non touché

J9-03 (paquets), J9-05 (campagne de performance sur le matériel cible), J1-07 : hors périmètre de cette session.

## Environnement

- La chaîne Rust de la session était trop ancienne (1.97, le workspace exige 1.99) : `rustup update stable` (1.100.1).
- Les compilations partagent `CARGO_TARGET_DIR` avec l'autre agent : première compilation très longue (Bevy 0.20 +
  la bibliothèque C++ de Link).

## Revue du 2026-11-28

Relecture critique de `3db1417..82231eb` (J8-03, J3-04, J3-05, J9-01, corrections `collides` / `dj_on_ads` /
cascades), contre les règles 🔴 de `CLAUDE.md`.

### Constats corrigés

- **Éditeur de looks pouvant toucher le show qui joue (règle 8).** `looks::follow` lisait `OperatorMode`, recopié
  pendant la passe egui donc *après* `Update` : à la première image du show il disait encore « Préparation » et un
  look pouvait partir. Il lit maintenant `ShowRunState` et la phase du monde (`may_follow`). Garde en profondeur dans
  `cf-render` : `reload_show` refuse un `ShowReload` dès qu'un monde pilote la séquence et n'est pas à l'attente
  (`show_retouchable`). Tests : `l_editeur_ne_parle_au_show_qu_en_preparation_et_monde_a_l_attente`,
  `un_look_recharge_pendant_que_le_show_joue_est_refuse`.
- **Boutons actifs en Live.** « Enregistrer et ouvrir », « Abandonner et ouvrir », « Adopter / Garder » restaient
  cliquables en Live (écriture disque, brouillon jeté sans confirmation), et un clic dans la liste avec un brouillon
  modifié l'abandonnait en Live. Masqués / ignorés en Live.
- **Brouillon abandonné resté dans le show.** Ouvrir un autre look sans enregistrer laissait au show la dernière
  version du brouillon, que plus aucun fichier ni formulaire ne montrait. `select` rend la version enregistrée au
  show. Test : `abandonner_un_brouillon_rend_au_show_la_version_enregistree`.
- **« Garder ma version »** ne faisait pas ce que son commentaire disait (la version du disque devient la référence) :
  corrigé. Test : `garder_ma_version_prend_le_disque_pour_reference`.
- **OSC non borné.** `/cf/nudge 1e30` passait (seul le caractère fini était vérifié) ; un NaN sur un interrupteur
  allumait `blackout` / `flashkill` ; un cran relatif OSC (`Mode::Relative`) n'avait pas de borne et multipliait le pas
  de `NudgePhase`. Maintenant : `|nudge| ≤ MAX_NUDGE_BEATS` (4), interrupteur non fini jeté, cran relatif borné à ±64.
  Tests : `les_valeurs_non_finies_ou_demesurees_sont_jetees`, `un_cran_osc_relatif_demesure_est_borne`.
- **Verdict d'endurance toujours en échec.** Les images du chargement (compilation des pipelines, rideau noir)
  comptaient dans `slow_steady` : un vrai test de 6 h échouait dès la première minute. Elles sont exemptées comme les
  passations (`Recorder::tally`). Un CSV sans aucune ligne de mesure donnait « RÉUSSI » : il est refusé. Tests :
  `une_image_longue_au_chargement_ou_en_passation_ne_compte_pas_contre_le_show`, cas ajouté au test des CSV abîmés.
- **OSC ouvert sans lecteur** : si le pont des contrôles manque, le serveur est fermé et l'erreur journalisée (au lieu
  d'annoncer « entrée OSC ouverte »).
- **Fichiers > 400 lignes (règle 11).** `looks/form.rs` (480 lignes hors tests) découpé en `form/mod.rs` +
  `form/gates.rs` ; `stunts/director.rs` (653, déjà au-dessus avant ces commits) découpé en `director/mod.rs` +
  `director/launch.rs` (suivi des portes, tentative, choix, lancement, fin). Aucun changement de logique.

### Écartés (avec la raison)

- **Thread Link qui bloque** : pas de thread à nous ; `capture_app_session_state` est appelé une fois par image sur
  le fil principal, ce que la documentation de Link permet (l'état « audio » est le seul à ne jamais bloquer). Le
  `Mutex` d'`AblLinkSource` n'est accédé que par `get_mut` (jamais verrouillé).
- **Thread audio** : aucun des commits ne touche aux callbacks `cpal` ni MIDI.
- **unwrap/expect/panic hors tests** : aucun dans le code ajouté (seuls les tests en ont). Les indexations de
  `reload_looks` sont protégées par la vérification de forme qui les précède.
- **Bevy dans cf-control / cf-show** : aucune dépendance ajoutée.
- **Flashs** : les looks rechargés passent par les mêmes portes et le même `FlashLimiter` ; les cascades manuelles
  n'écrivent aucune luminance.
- **Allocations** : l'onglet Looks clone le brouillon et la liste à chaque image d'interface (egui alloue de toute
  façon ; pas un système chaud du rendu). `poll_disk` fait quelques `stat` toutes les 0,5 s, en Préparation seulement.
  `gate_stunts` prend `ResMut<ShowRuntime>` à chaque image (détection de changement à vide) : personne ne lit
  `is_changed` sur cette ressource, sans effet.
- **`worst_outside_handover_ms`** du verdict inclut encore le chargement (la colonne `worst_ms` est par fenêtre) :
  information seulement, n'entre pas dans le verdict.

### Environnement

- Disque saturé deux fois par le `CARGO_TARGET_DIR` partagé (binaires de tests de `cf-world-neon` de plusieurs
  worktrees) : supprimé uniquement les artefacts **remplacés** (au-delà des 4 plus récents par cible et non touchés
  depuis 20 min), jamais un artefact en cours d'écriture.
