# La voiture : inventaire et plan

Établi le 2026-12-24 à partir du code, des `.glb` et des captures de `docs/captures/` (rendu logiciel, parfois
anciennes). L'application n'a pas été lancée et l'habitacle n'a pas été regardé de près : à confirmer sur le PC.

## 1. Les données

| | Dirty car (par défaut) | CyberCar |
| --- | --- | --- |
| Triangles (haut / bas) | 55 550 / 47 142 | 88 345 / 45 611 |
| Matériaux / images | 35 / 8 | 19 / 4 |
| Licence | CC BY 4.0 (3D Error 404) | **inconnue** |
| Conducteur | manul | aucun |
| Source Blender | `assets/car-src/DirtyCar_Game.blend` (PC seulement) | `CyberCar_work.blend` (PC seulement) |

Personnage : `characters/driver-car.glb`, 21 566 triangles, pose figée, bras articulés en deux pièces, doigts figés.
`characters/manul.glb` a un squelette (75 os) et 4 animations que le lecteur GLB du jeu ne lit pas.

## 2. Constat principal : rien à refléter

La voiture est en matériaux PBR avec ses projecteurs et lumières ponctuelles, mais **aucune carte d'environnement ni
lumière ambiante** n'existe dans le code, et les ombres sont désactivées. Une peinture, un chrome ou une vitre n'ont
donc presque rien à refléter. **À traiter avant de modéliser** : environnement (idéalement aux couleurs du quartier qui
défile), ombre de contact. Effet probablement le plus fort pour le moindre effort ; à mesurer.

## 3. Ce qui existe, ce qu'on propose

| Élément | Aujourd'hui | Proposition |
| --- | --- | --- |
| Peinture | teinte suivant le thème, masque, usure | vernis, paillettes, pluie qui perle |
| Graffitis | aucun | une **livrée par DJ** (décalques), gardée à la passation ; discrète au calme |
| Vitres | verre, gouttes et coulures | vrais reflets, teinte dégradée, affichage tête haute sur le pare-brise |
| Essuie-glaces | pièces présentes, **non animés** | les animer avec la pluie |
| Volant, levier | animés, mains du conducteur dessus | gestes plus amples, pommeau lumineux |
| Pédales | pièces présentes, **non animées** | les animer avec les pieds |
| Écrans (compteur, radio) | animés | ajouter rétroviseur et écran central : titre, DJ, spectre |
| Aileron | pas de pièce mobile | pièce à créer : se lève avec la vitesse, aérofrein, se déploie au drop |
| Roues | tournent, braquent, se replient en vol | jantes détaillées, étriers, pneus marqués |
| Vol | roues à plat, lueurs de répulsion | **réacteurs arrière rétractables**, tuyères qui s'ouvrent, flamme, air chaud, volets |
| Lumières | phares, feux, clignotants, traînée, fumée | traces de pneus, étincelles à l'atterrissage |
| Néons | bas de caisse, arches, tableau de bord, seuils et pavillon, avant, arrière, roues, volant, levier, logos, bandeau | moins mais mieux hiérarchisés, avec des motifs qui **voyagent** sur le temps |
| Kit | ventilateur de toit, hologramme du capot, pièces qui battent au kick | garder, et donner un rôle à chacun |
| Habitacle | lumière qui respire, caméra au volant | **le gros chantier** : sièges, coutures, câbles, boutons, breloque qui balance, objets, stickers |
| Portes | aucune | ouverture pour les séquences d'ouverture et de clôture |

## 4. Le personnage

Aujourd'hui il est figé à part les bras. Pour une caméra proche, il lui faut un **vrai squelette** : tête qui suit la
musique et la route, regard vers la caméra, épaules, doigts sur le volant, hochement sur le kick, main levée au drop.
Cela demande de faire lire les squelettes au jeu (Bevy sait les animer, notre lecteur ne les lit pas encore).

## 5. Garder ou refaire ?

**Recommandation : garder la dirty car comme base, ne pas repartir de zéro.** Elle a les pivots, les matériaux nommés
par rôle (que le code lit) et une licence claire. Refaire par pièces : habitacle, jantes, aileron, réacteurs.
À réexaminer après inspection dans Blender : si la carrosserie ne tient pas un gros plan, on change de base.
La CyberCar ne mérite pas d'investissement tant que sa licence est inconnue.

Budget de détail : une seule voiture héros est à l'écran, elle peut avoir nettement plus de triangles qu'aujourd'hui.
Le chiffre se fixe après mesure sur le PC, avec une version allégée quand la caméra est loin.

## 6. L'ordre

1. Environnement, reflets, ombre de contact.
2. Rendus Blender et captures du jeu : 8 vues extérieures, 4 intérieures, au sol et en vol. Liste des défauts.
3. Planche des néons et des trois états : calme, montée, drop (le 60/30/10 de la direction artistique).
4. Habitacle et personnage.
5. Aileron, réacteurs, transformation sol / vol.
6. Livrées et petits détails.

Chaque étape : visible dans l'atelier de test, mesurée, flashs passés par le limiteur.

## 7. À trancher par le propriétaire

- La dirty car comme base ?
- Une silhouette de référence (images) pour le cyberpunk voulu ?
- Le manul reste-t-il le conducteur ?
