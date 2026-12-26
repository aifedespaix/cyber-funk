# État des tests visuels (25 décembre 2026)

Chaque entrée du lanceur a été lancée en session cloud, sans écran ni carte son, en rendu logiciel (Mesa llvmpipe).
Les démos ont tourné avec `CF_CHECK=1` : scènes scriptées, captures, verdicts automatiques. **Toutes démarrent.** Les
touches du clavier et de la souris n'ont pas été essayées : le mode vérifié ne les lit pas.

Un verdict « OK » dit qu'un élément est dessiné ou a bougé, pas qu'il est beau.

## Par entrée

| Entrée | Verdicts | Ce que montrent les captures, défauts vus |
| --- | --- | --- |
| Show complet (`demo.ron`) | démarre ; répétition filmée menée au bout | Attente, ouverture au nom du DJ, ville, vol, clôture. L'image attend « DÉMARRER ». Des pipelines se compilent après la fin du chargement (journal), alors que la règle 8 l'interdit. |
| Montée automatique | démarre | Seul l'écran d'attente a été vu : le show n'a pas été lancé. |
| **Garage** | OK, 25 scènes (volant et bras, levier, conducteur affiché ou masqué, CyberCar, frein, clignotant, flashs coupés, palette, décors) | Voir plus bas. |
| Dirty car (`car_demo`) | **1 échec** : clignotant | C'est bien la dirty car, pas la CyberCar qu'annonce l'en-tête du fichier. Aucun clignotant : la démo ne pose pas l'état du show qui autorise les flashs. Il marche dans le garage. |
| Pilote automatique | OK | Vol à 15 m et une figure. |
| Trafic et police | OK | Murs de lumière et 12 véhicules ; ils sont loin, donc peu lisibles sur la capture. |
| Tenues des motards | pas de verdict | Dix motards. Plusieurs motos sont en aplat blanc, sans matière ; elles l'étaient déjà dans `docs/captures/C8/`. La **cape verte de la capture C8 ne se voit plus** au même cadrage. |
| Ville | OK | Rien d'anormal vu. |
| Route | **2 échecs** | La pré-intro est identique au départ (pas de front lumineux). L'image du seuil de recentrage diffère sur 15,6 % des pixels selon le chemin suivi. |
| Ciel | **1 échec** | Sur l'image, la géante grossit bien pendant le voyage ; le verdict compte trop peu de pixels en plus (86 988 → 103 294). |
| Météo | OK | À la qualité la plus basse, les gouttes deviennent des **traits noirs** sur le ciel. |
| Immeubles-vitrines | OK | Verdict peu fiable : les captures « sans l'immeuble » le montrent aussi. |
| Enseignes | OK | Le portique est **vide** (fond rouge, seul le bandeau défile) ; pareil dans la répétition du show. |
| Projecteurs et drop | OK | Faisceaux, onde et gerbe visibles. |
| Météores | OK | Éclair, onde, débris ; éclair au plafond de 0,4. |

Avec `CF_CHECK=1`, les démos autres que le garage sortent avec le code 0 même quand un verdict échoue : lire le journal,
pas le code de sortie. `outfit_demo` ne crée pas le dossier de `CF_SNAPSHOT_DIR`.

## La voiture et son pilote, vus dans le garage

Captures dans `docs/captures/garage/`.

1. **Des copies fantômes des lumières** partent des phares, des feux et du pare-brise en s'écartant du centre
   (`04-avant-sans-lampe.jpg`). Origine : les « rayons » de `assets/shaders/cf-render/grade.wgsl`, dix prises trop
   espacées pour une source nette. Au cran de qualité 1, qui coupe les rayons, elles disparaissent
   (constaté par l'agent du garage, capture non conservée). Présentes aussi en ville : feux stop en escalier dans `car_demo`.
2. **Les mains ne tiennent pas le volant** : ouvertes, posées devant et au-dessus de la jante (`07-passager.jpg`). Les bras
   suivent le volant, et la main droite va bien au levier (`10-main-au-levier.jpg`).
3. En vue conducteur, le tableau de bord est barré de bandes rouges (`05-au-volant.jpg`) : reflets ou stores, à juger.
4. Sans la lampe du studio, l'habitacle et la carrosserie sont presque noirs hors néons.

## Pas possible aujourd'hui

Le garage ne montre que ce que le code sait faire. N'existent pas : clignotants séparés du volant, feux de détresse,
essuie-glaces, pédales, aileron mobile, portes et vitres qui s'ouvrent, tête et doigts du pilote animés, pilote dans la
CyberCar, reflets de l'environnement et ombres portées sur la voiture. Voir `docs/car/PLAN-VOITURE.md`.

## À juger sur un vrai PC

- **Cadence et fluidité** : le rendu logiciel fait quelques images par seconde.
- **Ressenti des mouvements** : volant, passage de vitesse, décollage, figures, raccords de caméra.
- **Rythme** : le kick des démos est simulé à 128 BPM ; seul le show complet écoute la musique. Aucun son testé ici.
- **Flashs** : le limiteur répond (0 quand ils sont coupés), mais le verrou final mesure l'image avec du retard en rendu
  logiciel et peut la retenir. L'éclat réel se juge sur la carte graphique.
- **Touches et souris**, surtout sur un clavier français.
