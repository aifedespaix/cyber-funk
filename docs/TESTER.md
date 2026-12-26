# Tester à l'œil

Windows : double-clic sur `tester.bat` à la racine. Ailleurs : `python3 tools/tester/tester.py`.

Un numéro lance un test ; en fermant la fenêtre, tu peux taper ta remarque. Les remarques s'ajoutent à
`docs/retours/RETOURS.md` avec la date et le commit : commite-les si un agent doit les lire ailleurs que sur ton PC, puis
donne-lui `docs/prompts/retours.md`.

**Pour la voiture et son pilote, commence par le garage** (premier de « Véhicules ») : la voiture du show, seule dans un
studio gris. L'aide à l'écran liste les touches et l'état ; F1 la cache. À savoir :

- `E` change de décor (studio, route, ville). La lampe du studio (`B`) n'existe pas dans le show : juge les lumières
  lampe éteinte, ou en ville.
- Les vues 7, 8 et 9 sont dans l'habitacle. `T` fait tourner la caméra autour de la voiture.
- Le conducteur n'existe que dans la dirty car, pas dans la CyberCar (`X`).
- Le clignotant suit le volant : le code n'a pas de commande séparée.

Clavier français : le garage lit la lettre imprimée. Les autres démos lisent la place de la touche sur un clavier
américain ; le menu donne la touche française entre parenthèses.

Ce que chaque test a montré en rendu logiciel, et les défauts déjà vus : `docs/TESTER-ETAT.md`.

Limites : les démos jouent un kick simulé à 128 BPM, pas ta musique, et montrent un élément isolé. Seul « le show
complet » réunit le son, les quartiers et la régie.
