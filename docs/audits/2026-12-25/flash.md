# Audit flash - 2026-12-25 - commit 0c270d2

## Résumé

- **Échappement au budget** : tous les `FlashLimiter` de production lus sont reliés au budget commun, et le verrou final
  rattrape le reste de l'image 3D. Restent hors du budget la lumière pilotée par les basses (A-flash-03) et, hors du
  verrou, la surcouche 2D (limite connue), dont un carton peut disparaître d'un coup (A-flash-06).
- **Le plus grave est voisin de l'axe** : BLACKOUT, le Master et les opacités de couches sont calculés mais jamais
  appliqués à l'image. La commande d'urgence de l'opérateur ne noircit pas le projecteur (A-flash-01).
- **Verrou engagé en permanence** : la source première est le contenu (façades proches, puis gouttes : connu). S'y
  ajoute une hystérésis qui garde le verrou sur un contenu régulier de 1,5 flash/s, conforme, après une seule rafale
  (A-flash-02). La part exacte de chaque cause n'est pas mesurable avec le journal actuel (A-flash-04).

Total : 1 critique, 3 majeurs, 4 mineurs.

## Constats

### A-flash-01  [critique]  [confiance haute]
**BLACKOUT, Master et opacités de couches n'atteignent jamais l'image.**

Où : `crates/cf-render/src/layers/opacity.rs:19-21` et `:56` ; `crates/cf-render/src/layers/rig.rs:120` ;
`crates/cf-show/src/director/steps.rs:13-15` ; `crates/cf-operator/src/shell/mod.rs:154-156`

Preuve :
- `steps.rs:13-15` calcule bien `state.blackout` et `state.master` en fondu.
- Recherche de `.blackout`, `.master`, `.layers`, `LayerMix`, `set_mix` et `blackout_on` hors de `cf-show` et
  `cf-control` : les seuls lecteurs de production sont l'interface opérateur (`cf-operator/src/ui.rs:276`, le voyant du
  bouton ; `looks/form/mod.rs:107`, l'éditeur de looks). Aucun système de rendu.
- `LayerOpacity` n'est écrite que par des exemples (`sky_demo`, `culling_city`, `layers_demo`). En production elle
  garde sa valeur par défaut, 1 partout. Son commentaire dit : « Branchement sur le `ShowState` : un système de
  `CfSet::Present` recopie `LayerMix` […] dès que `cf-show` publie cette ressource […] En attendant, la ressource se
  règle à la main ».
- Les tests existants (`cf-runtime/src/show/tests.rs:229`, `cf-show/tests/director_controls.rs`) vérifient l'état, pas
  l'image. Aucune mention du problème dans `docs/ETAT.md` ni `docs/PANNES.md`.

Scénario : pendant un show, quelque chose de dangereux ou d'inapproprié est à l'écran. L'opérateur appuie sur Échap ou
sur le pad BLACKOUT. Le bouton s'allume, le projecteur continue d'afficher le monde. `docs/guide-operateur.md:479`
donne ce geste pour « Il faut tout couper tout de suite ». Même effet pour le Master et le `LayerFade`. Le look
`ville-qui-monte.ron` demande `foreground: 0.3` et obtient 1.

Correction proposée :
- Un système de `CfSet::Present`, avant `apply_opacity`, écrit `LayerOpacity` = `state.layers × master × (1 − blackout)`.
- Point d'attention : le verrou est en aval des trois couches 3D. Engagé, il limite la pente à 0,5/s (0 pendant un
  gel), donc un noir posé en amont mettrait 2 s ou plus. Le noir d'urgence gagne à être multiplié **après** le verrou,
  avec son propre fondu d'au moins `MIN_FADE`, à la descente comme à la remontée.
- Vérifier : test d'`App` qui envoie `Action::Blackout(On)`, avance de 0,5 s et contrôle l'opacité ; test rendu
  (lavapipe) qui contrôle une image noire, y compris verrou engagé. Contrôle immédiat sans code : lancer l'application
  et appuyer sur Échap. Non exécuté ici (pas de compilation).

Vérification : confirmé - pour BLACKOUT, `LayerFade` et les opacités de look : `state.blackout`, `blackout_on` et `state.layers` n'ont aucun lecteur de rendu ; `ShowFxInput` (`cf-runtime/src/show/fx_input.rs:33-45`) ne les transporte pas ; `set_mix` / `from_mix` ne sont appelés que dans `opacity.rs` ; `LayerOpacity` n'a pas d'écrivain en production ; le rideau (`warmup/curtain.rs`) ne sert qu'au chargement ; ni exposition, ni couleur d'effacement, ni `cf_runtime::feedback`, ni fenêtre opérateur ne prennent le relais. Lecture du code, sans rendu. **Inexact pour le Master** : `scale_intensity` (`cf-show/src/director/looks.rs:210-224`) l'applique aux portes, lues par les envols (`pilot/flight/auto.rs:149`), le trafic et les météores ; son commentaire fixe le choix « à 0, un monde calme qui roule encore (allure, trafic et couches intacts) ». Le `× master` de la correction proposée contredit ce choix : à retirer, ou à faire trancher par le propriétaire.

### A-flash-02  [majeur]  [confiance haute sur le mécanisme, moyenne sur sa part dans les 73-96 %]
**Le verrou reste engagé sur un contenu conforme qui ne l'aurait jamais engagé, et refuse alors tous les flashs.**

Où : `crates/cf-show/src/limiter/ceiling.rs:265` (engagement à 5 transitions/s), `:284` (relâchement seulement à 2 ou
moins), `:312` (`hold_starts: self.level > 0.0`)

Preuve : portage Python de `Zigzag`, `FlashCeiling` et `FlashTally`, réduit à une case plein écran, 60 i/s, retard de
3 images. Contenu triangulaire régulier d'amplitude 0,15 pendant 60 s, avec ou sans une rafale d'une seconde au début :

| Contenu | Plafonné sans rafale | Plafonné avec rafale | Image modifiée (> 0,01), avec rafale |
| --- | --- | --- | --- |
| 1,2 flash/s | 0 % | 7 % | 1 % |
| 1,5 flash/s | 0 % | **96 %** | 2 % |
| 1,8 flash/s | 97 % | 97 % | 1 % |

Limite de cette preuve : sur un contenu **aléatoire** de 3 transitions/s, relâcher à 4 au lieu de 2 ne fait passer le
temps plafonné que de 62 à 55 %. L'hystérésis aggrave donc le problème sans l'expliquer seule. Les 1,6 à 2,1 flashs/s
mesurés hors drop (`docs/ETAT.md`) tombent dans la bande où elle joue.

Scénario : une rafale (coupe, tour très proche) engage le verrou ; le défilement ordinaire à 3 transitions/s le garde
engagé. Tant que `level > 0`, le budget refuse tout départ : flashs de drop, orage, enseignes, même quand le verrou ne
change presque rien à l'image. Le public perd les temps forts. Le voyant de santé reste orange (`health/logic.rs:235`),
ce qui habitue l'opérateur à l'ignorer.

Correction proposée :
- D'abord le contenu (voir « Pourquoi le verrou reste engagé »). La skill `live-safety` l'impose : « c'est le
  **contenu** qu'on corrige, jamais les seuils du verrou ».
- Toucher à `CALM_TRANSITIONS` contredirait cette règle : c'est une **décision du propriétaire**, à ne prendre qu'avec
  la preuve et `flash_ceiling_props.rs` rejoués. Dans mon portage, 400 séquences aléatoires donnent au pire 7
  transitions/s en sortie pour un relâchement à 2, 3 ou 4. C'est un indice, pas une preuve.
- Test à écrire : le cas « 1,5 flash/s + rafale » du tableau, avec le comportement voulu.

Vérification : confirmé - portage indépendant (une case, 60 i/s, retard 3, amplitude 0,15) : 1,5 flash/s donne 0 % plafonné sans rafale, 98 % avec rafale, 2 % d'images modifiées ; à 1,2 flash/s, 5 %. Le refus vaut aussi pour les drops : `held` est testé avant `drop_now` (`budget.rs`, `issue`). Réserves : la ligne « 1,8 flash/s, 97 % sans rafale » n'est pas reproduite (0 % sur 40 phases ; un contenu régulier à 3,6 transitions/s n'en met jamais 5 dans une seconde) ; l'hystérésis n'est pas une découverte, le commit 566daed note déjà « le relâchement exige <= 1 flash/s » ; sa part dans les 73-96 % reste non mesurée.

### A-flash-03  [majeur]  [confiance haute sur le contournement, faible sur l'amplitude à l'écran]
**La lumière pilotée par les basses bat sur le kick sans budget, sans accent borné et sans cliquet.**

Où :
- `assets/shaders/cf-world-neon/facade.wesl:475-476` (alimenté par `facade/systems.rs:325`, `bass: f.bass`)
- `crates/cf-world-neon/src/landmarks/lava.rs:121`, `matrix.rs:248`
- `assets/shaders/cf-world-neon/landmark_show_console.wesl:57` (`1.5 + s.bass * 3.0`)
- `crates/cf-render/tests/glow_contract.rs:22` (le cliquet)

Preuve :
- `lava.rs:121` : `let power = 1.1 + frame.beat.pulse * 1.6 + frame.beat.bass * 1.2 + erupt * 2.0;`. Le `pulse` y est
  remplacé par celui du limiteur (`landmarks/stage.rs:233-240`), pas `bass`.
- `cf-analysis/src/beat.rs:209` : `s.bass = smooth(s.bass, bass_now, dt, 0.04, 0.25)`. L'attaque de 0,04 s est plus
  rapide que la montée minimale de l'accent (`GLOW_RISE_S` = 0,08 s).
- Calcul avec ces constantes, bande supposée passer de 0,2 à 0,8 : à 128 BPM, `bass` oscille entre 0,34 et 0,78 à
  chaque temps, soit 2,1 fois par seconde. L'accent borné, lui, plafonne à 0,35.
- Le cliquet ne cherche que `.kick_pulse()`, `::kick_pulse` et `kick_wave.pulse(` : il ne peut pas voir `bass`.

Scénario : sur un morceau à grosse caisse franche, FlashKill ou Respiration actif, la tour de lave ou la console
continue de battre à chaque temps : ces commandes n'agissent que par le limiteur. Seul le verrou final protège, et ce
battement contribue à le garder engagé.

Poids réel : sur les **façades**, il est faible. Couper tout leur son ne fait passer le plafonnement que de 92,9 à
86,7 % (commit 46e92b3), avec un bruit de 6 points d'une exécution à l'autre (`docs/ETAT.md:90`). Sur les monuments,
rien n'a été mesuré.

Correction proposée : exposer une bande lumineuse bornée sur le modèle de `kick_glow()` (montée ≥ 0,08 s, sommet
réduit) et la lire partout où `bass` module une émission ; garder `bass` brut pour le mouvement (`flow`, `rate`).
Étendre `glow_contract.rs` à ces lectures, shaders compris, avec liste fermée. Test : sur le modèle de
`cf-runtime/tests/glow_grid.rs`, amplitude par case sous 0,1 à 128 BPM.

Vérification : confirmé - sur le contournement : `bass` arrive sans budget ni borne d'amplitude dans `facade.wesl:475-476`, `landmark_show_console.wesl:57`, `lava.rs:121` et `matrix.rs:248`, et `glow_contract.rs:22` ne le cherche pas ; oscillation recalculée de 0,33 à 0,76 à 128 BPM. Garde omise par le constat : les lumières de monument (`lava.rs`, `matrix.rs`) ont une pente bornée par `StepCtx::light_at` (`landmarks/landmark.rs:300-308`), mais à 25/s contre 18/s au plus pour `bass × 1,2` : elle n'agit pas ici, et ne borne pas l'amplitude. **Gravité non établie** : le commit 46e92b3 mesure ~1 % de luminance par case synchronisée sur le kick, basses des façades comprises, pour un seuil de 10 % ; la contribution au verrou engagé n'est donc pas démontrée, et les monuments n'ont pas été mesurés.

### A-flash-04  [majeur]  [confiance haute]
**Le banc de répétition ne permet pas de dire pourquoi le verrou est engagé.**

Où : `crates/cyber-funk/src/rehearse/mod.rs:63-64`, `crates/cf-show/src/limiter/ceiling.rs:256`,
`crates/cf-show/src/limiter/tally.rs:75-77` et `:84-90`, `crates/cf-render/src/postfx/ceiling.rs` (`summary_data`)

Preuve :
- **Frontière d'aveuglement.** Le pas vaut `Duration::from_secs_f32(0.05)` = 50 000 001 ns. Quatre images de retard
  font 0,200000004 s, au-delà de `BLIND_LAG_S` = 0,2. Portage : retard 3, 0 % aveugle ; retard 4, 99 % aveugle et
  plafonné sur une image **immobile**. À 60 i/s, le même retard de 4 images ne rend jamais aveugle. Or `PANNES.md:18`
  donne 2 à 4 images de retard comme normales.
- **Bilan muet.** `flash.summary` n'a pas de part aveugle. `ducked` compte `level > 0`, pas les images modifiées ; dans
  le portage, l'écart va jusqu'à 96 % contre 2 %.
- **Flashs/s surestimés.** Chaque bilan d'une seconde additionne le **maximum** d'une fenêtre glissante, si bien qu'une
  rafale à cheval compte deux fois. Portage : 2 flashs toutes les 10 s donnent 0,3/s affiché pour 0,2/s réel ; en
  contenu aléatoire, 1,54 pour 1,25.

Scénario : on corrige les façades, on relance la répétition, le chiffre bouge peu parce qu'une part vient du retard de
mesure ou de l'hystérésis ; on conclut à tort que la correction est inutile. La cible « ≤ 1 flash/s » est jugée sur une
valeur gonflée.

Ce que cela ne dit pas : la part aveugle réelle des 73 à 96 % est **inconnue**. Le passage à 26,7 % quand tout est coupé
montre que le banc n'est pas aveugle en permanence.

Correction proposée : ajouter à `FlashTally` les secondes aveugles, les secondes mesurées à `n ≥ 5`, celles tenues par
hystérésis, et la part d'images réellement modifiées ; compter les transitions une seule fois. Passer le pas du banc
sous 0,05 s. Tests : un cas par compteur, plus « retard de 4 images au pas du banc, image immobile → non plafonné ».

Vérification : confirmé - sur les trois faits : 0,05 en `f32` donne 50 000 001 ns, et le portage indépendant rend 4 images de retard aveugles à 100 % au pas du banc, 0 % à 60 i/s ; `TallySummary` n'a ni part aveugle ni part d'images modifiées ; 2 flashs toutes les 10 s s'affichent 0,3/s pour 0,2/s. **Titre trop fort** : `luma.csv` contient déjà l'image courante (`K`) et l'image mesurée (`L`), donc le retard et la part aveugle se calculent après coup sans modifier le code (`rehearse/mod.rs`, `dump_luma`) ; `flash.ducked` porte le motif et `flash.measured` le retard. C'est le bilan et `analyze.py` qui ne l'exploitent pas. Le commit 566daed rapporte une répétition finale à 3 images de retard, sans aveuglement.

### A-flash-05  [mineur]  [confiance haute sur le code, faible sur la probabilité]
**Si aucune mesure n'arrive jamais, l'image sort sans verrou et la santé reste verte.**

Où : `crates/cf-show/src/limiter/ceiling.rs:256`, `crates/cf-render/src/postfx/ceiling_node.rs:242-254`,
`crates/cf-runtime/src/health/logic.rs:241-242`

Preuve : `let blind = last.is_some() && (…)` : sans première mesure, jamais aveugle. `run_ceiling` sort sans rien dire
si un pipeline manque. La santé répond `c.add(Light::Green, "verrou", "image pas encore mesurée")`, sans limite de
durée. Le test `sans_mesure_le_verrou_reste_libre` fixe ce choix pour les machines sans carte graphique.

Scénario : sur le PC du show, le shader de mesure ne compile pas avec un pilote donné, ou la relecture est refusée. Tout
le show se joue sans verrou. Indices : une erreur au journal et un voyant gris « Image non mesurée », pendant que la
santé est verte. Le budget des effets reste actif.

Correction proposée : passer la santé au rouge si aucune mesure n'est arrivée 5 s après `AppState::Ready` alors qu'un
rendu existe. Test dans `health::logic::tests`.

### A-flash-06  [mineur]  [confiance haute sur le code, moyenne sur la gêne visible]
**Un carton-titre remplacé disparaît d'un coup, hors du verrou.**

Où : `crates/cf-render/src/titles/plugin.rs:53-64` (`ActiveTitle::show`) et `:201-203` (`spawn_card`)

Preuve : `show` remplace la carte et remet `elapsed_s` à 0 ; `spawn_card` détruit toutes les entités de l'ancienne, puis
crée la nouvelle à alpha 0. `docs/PANNES.md` affirme pourtant que la surcouche « n'entre et ne sort qu'en fondus d'au
moins `MIN_FADE` ». Le verrou ne la mesure pas (limite connue).

Scénario : un carton de niveau tient au moins 3,2 s à pleine opacité ; un drop frappe pendant ce temps et envoie son
titre. Texte glace et voile sombre passent de 1 à 0 en une image. C'est une transition isolée, limitée à la zone du
texte : elle ne fait pas 3 flashs/s à elle seule, mais personne ne la compte.

Correction proposée : faire sortir l'ancien carton en fondu d'au moins `MIN_FADE` avant l'entrée du nouveau. Test : deux
titres à 1 s d'écart, l'opacité ne varie jamais de plus de `dt / MIN_FADE` par image.

### A-flash-07  [mineur]  [confiance moyenne]
**Redimensionner la fenêtre pendant un plafonnement fait passer l'image au noir.**

Où : `crates/cf-render/src/postfx/ceiling_history.rs:34-64`

Preuve : à chaque changement de taille, l'historique est recréé avec des textures neuves, donc noires. Le verrou engagé
part de cet historique avec une pente de 0 (gel) ou de 0,5/s.

Scénario : l'opérateur change la fenêtre du projecteur de taille ou d'écran pendant que le verrou est engagé, ce qui
est le cas la plupart du temps. L'image tombe au noir en une image, puis remonte en 1 à 2 s. Hors redimensionnement de
la fenêtre, je n'ai pas trouvé de déclencheur : l'échelle de rendu ne change que les textures des couches 3D
(`rig.rs:228-279`). Déduit du code, non reproduit.

Correction proposée : à la recréation, amorcer l'historique avec l'image courante, ou recopier l'ancien à la nouvelle
taille. Test rendu : verrou engagé, changement de taille, luminance moyenne sans saut de plus de 0,1.

### A-flash-08  [mineur]  [confiance faible]
**Un pixel non numérique (NaN) pourrait rester dans l'historique et rendre sa case invisible au détecteur.**

Où : `crates/cf-show/src/limiter/meter.rs:123`

Preuve : un échantillon non fini est ignoré, donc la case ne compte plus. Je n'ai pas établi qu'un shader du dépôt
produit un NaN, ni que le tonemapping le laisse passer.

Scénario : un NaN persistant dans une case pendant un plafonnement la retire de la mesure ; il faut 3 cases sur un
champ de 6 × 3 pour compter une transition.

Correction proposée : remplacer toute valeur non finie dans la passe `cf_flash_measure_in`. À vérifier d'abord par un
test rendu avec un matériau qui émet un NaN.

## Pourquoi le verrou reste engagé : sources et pistes

Sources, de la mieux établie à la moins établie. Les trois premières viennent des mesures déjà publiées (commit 46e92b3,
`demo.ron`, lavapipe) ; je ne les ai pas refaites.

| Source | Indice | Statut |
| --- | --- | --- |
| Défilement des façades proches | sans façades : 92,9 → 67,0 % | connu (`PANNES.md`), décision du propriétaire attendue |
| Gouttes sur l'objectif | sans gouttes : 92,9 → 80,4 % | connu, même décision |
| Son des façades | façades sourdes : 92,9 → 86,7 % | dans le bruit du banc (6 points) |
| Hystérésis 5 → 2 | portage : 0 → 96 % à 1,5 flash/s | nouveau, A-flash-02 |
| Retard de mesure du banc | portage : 99 % aveugle à 4 images de retard | nouveau, A-flash-04, part réelle inconnue |
| Reste inexpliqué | tout coupé : encore 26,7 % et 0,86 flash/s | à attribuer (coupes de caméra ? aveuglement ?) |

Pistes, dans l'ordre :
1. Compléter le bilan (A-flash-04), sans quoi l'effet des corrections suivantes ne se lit pas.
2. Mesurer sur une vraie carte graphique. Tous les chiffres publiés viennent du rendu logiciel, à 20 images simulées
   par seconde : ils ne disent pas ce que verra le public.
3. Soumettre au propriétaire les choix de contenu : contraste des fenêtres en champ proche, distance minimale de la
   caméra aux tours, flou de mouvement, force des gouttes.
4. Borner la lumière des basses (A-flash-03).
5. Seulement ensuite, si le contenu conforme reste plafonné, poser la question du seuil de relâchement.

Mesures manquantes et leurs commandes :
- Raison de chaque engagement (`measured` ou `blind`) sur une session : `python3 tools/debuglog/dbg.py timeline --ev
  flash.ducked`, et retards : même commande avec `flash.measured` (champ `lag_frames`). Aucune session n'est présente
  sur cette machine.
- Répétition à 60 images simulées par seconde : `CF_REHEARSE_STEP_S=0.0167 cargo run -p cyber-funk -- --rehearse
  captures/`, puis `python3 tools/flashcal/analyze.py <chemin de luma.csv>`. À comparer au pas de 0,05 s.
- Poids du kick et du son : la même répétition avec `CF_MUTE=facade_audio`, `drops`, `facades`. `CF_MUTE` n'a pas de mot
  pour les monuments : leur part n'est pas mesurable aujourd'hui.

`luma.csv` contient la **sortie** du verrou, donc une image déjà lissée : il sous-estime ce que produit le contenu.

## Couverture

Lu en entier : `cf-show/src/limiter/` (`cells.rs` en partie, `color.rs` et les fichiers de tests non lus), `cf-runtime/src/flash_budget.rs`, les passes du
verrou (`cf-render/src/postfx/ceiling*.rs`), `show_fx.rs`, `systems.rs`, `layers/`.

Lu en partie : `cf-render/src/titles/`, `palette/`, `warmup/` ; `cf-cinema/src/director/{luma,cuts}.rs` et
`choreo/cadence.rs` ; dans `cf-world-neon`, les appels aux limiteurs, les systèmes de façade et de faisceaux et les
monuments cités ; dans les shaders, les usages du temps, du pouls et des bandes audio.

Vérifié sans défaut trouvé : appel à `link` pour post-process, routage, densité, gerbe du drop, brume, faisceaux,
enseignes, façade, voiture, trafic, météores, orage, hyperespace, monuments, enseigne du DJ et tenue du pilote ;
façades, où le shader lit bien `kick_glow()` et non le pouls brut ; fondus de palette ; scintillements des shaders
(bornés, liés à un limiteur ou épars). `target/audit/` : tous les contrôles sont OK, 2916 tests passés, sur c6a5f7f avec
modifications non validées ; l'écart avec 0c270d2 ne touche pas au code des crates du périmètre.

Non couvert :
- Aucune exécution, aucun rendu, aucune compilation : A-flash-01, 05, 06 et 07 sont établis par lecture du code.
- Le portage Python est une simplification (une case plein écran, sans rouge ni mode strict) : il établit un mécanisme,
  pas une part du temps en show. Il n'est pas versionné.
- Liens au budget de `gantry` et `graffiti/holo` : non contrôlés un par un.
- Saut de luminance des coupes de caméra thème par thème : non calculé.
- `crates/cf-world-neon/examples` et `tools/tester` : exclus par la demande.
- Déjà connus, non recomptés : surcouche 2D hors du verrou, seuil du rouge saturé sans preuve stricte (`PANNES.md`).

## Suite donnée

- **A-flash-01 (BLACKOUT, fondu de couche, opacités des looks)** : corrigé le 2026-12-26 (`cf-render/src/layers/show.rs`,
  tests dans `cf-render/tests/layers_rig.rs`). Vérifié dans l'application en rendu logiciel par OSC : image normale,
  noir total (tous les pixels à 0), retour (`docs/captures/blackout-corrige.jpg`). La touche Échap de la fenêtre opérateur
  n'a pas été essayée. Le Master est laissé tel quel, comme le recommande la contre-expertise.
- A-flash-02 à 04 : ouverts.
