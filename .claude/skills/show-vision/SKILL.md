---
name: show-vision
description: The owner's artistic intent for cyber-funk. Use for any work the audience or the operator can see - graphics, car, buildings, light effects, districts, events, transitions, camera, titles, operator UI - and when reviewing such work.
---

# La vision du propriétaire

Le visuel doit **sublimer la musique** et subjuguer n'importe qui dans la salle : sobre ou ivre, qu'il écoute, danse ou
regarde.

1. **De bonnes transitions**, toujours.
2. **Toujours les bonnes choses à l'écran** : rien qui cloche (apparition brutale, objet coupé ou traversé, vide).
3. **Une continuité, un suivi** : on comprend d'où l'on vient et où l'on va.
4. **Le sens du rythme** avant tout : c'est le plus important.
5. **Un effet « waouh » toujours disponible.**
6. **Plein de petits détails partout.**

Cap demandé (2026-12-24) : graphismes nettement plus qualitatifs (voiture, immeubles, lumières), « même limite plus
photoréalistes », optimisés et bien liés au son ; gestion des quartiers à revoir ; logiciel plus utilisable, où chaque
événement, quartier et transition peut être testé, débogué et commenté.

## Comment le vérifier (lecture de l'agent, à corriger par le propriétaire)

Une PR visible répond à ces questions, captures ou séquence d'images à l'appui :

- Que voit-on **pendant** le changement, pas seulement avant et après ?
- Sur quel temps, mesure ou section le changement tombe-t-il ?
- Que se passe-t-il s'il est demandé pendant un drop, un break, une autre transition, ou sans musique ?
- Coût par image avant / après (skill `render-performance`) ; une capture en rendu logiciel ne juge ni la cadence ni
  le rendu final.
- Comment le propriétaire le rejoue-t-il seul depuis la fenêtre opérateur ?

Les règles de sécurité (`live-safety`, `CLAUDE.md` §1) priment : le « waouh » passe par le limiteur de flashs.
Direction artistique détaillée en place : `docs/worldbuilding/direction-artistique.md`.
