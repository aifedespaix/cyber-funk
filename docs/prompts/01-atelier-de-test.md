# L'atelier de test

Je veux pouvoir provoquer **tous les cas de figure** de l'application, les rejouer à l'identique, et te donner mes
retours dessus. Aujourd'hui je ne peux pas juger chaque événement, quartier et transition un par un, et l'interface
opérateur est trop peu claire pour ça.

Charge les skills `show-vision`, `live-safety` et `debug-logs`. Pars de l'existant : onglet Debug (bac à sable,
quartiers, timeline, « Copier le rapport »), `docs/guide-operateur.md`, la sonde (`docs/sonde.md`), le rejeu.

Ce que je veux obtenir :

1. **Un catalogue complet** : chaque quartier, événement, transition, look, séquence (ouverture, passation, clôture) et
   moment musical (calme, montée, drop, break, silence) se déclenche seul ou en combinaison, en un ou deux clics.
2. **Reproductible** : même graine et même piste donnent la même scène ; un cas se rejoue depuis son identifiant.
3. **Un bouton « commenter »** : il enregistre capture, cas en cours, état du show et ma phrase dans un dossier de
   retours qu'un agent peut lire (voir `docs/prompts/retours.md`).
4. **Une couverture visible** : ce que j'ai vu, validé, refusé, pas encore testé.
5. **Une interface claire** : on comprend quoi cliquer sans lire le guide.

Commence par un plan et une maquette de l'écran, et attends mon accord avant de coder. Signale les cas qui existent dans
le code mais ne peuvent pas être déclenchés aujourd'hui.
