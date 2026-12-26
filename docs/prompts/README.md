# Prompts de la prochaine phase

Un prompt = **une session neuve** = un livrable. Ne pas tout mettre dans un seul : le contexte se remplit, la qualité
baisse, et tu ne peux plus juger chaque étape. Claude réfléchit au *comment* ; toi tu tranches le *quoi* et le *beau*.

## Ordre

| # | Prompt | Où | Modèle, effort | Dépend de | Ce que tu fais à la fin |
| --- | --- | --- | --- | --- | --- |
| 0 | `00-preparer-le-pc.md` | PC | Sonnet, medium | - | vérifier que l'app s'ouvre avec le son |
| 1 | `01-atelier-de-test.md` | PC | Opus, high | 0 | valider le plan, puis essayer l'atelier |
| 2 | `02-campagne-d-audit.md` | cloud | Opus, high | - | lire la synthèse, choisir quoi corriger |
| 3 | `03-prototype-visuel.md` | PC | Opus, high | 0 | **choisir la direction visuelle** |
| 4 | `04-tranche-complete.md` | PC | Opus, high | 1, 3 | juger à l'œil et à l'oreille |
| 5 | `05-transitions-de-quartier.md` | PC | Opus, high | 1 | tester chaque transition dans l'atelier |
| 6 | `06-voiture.md` | PC + Blender | Opus, high | 0, 3 | valider les néons et les choix de modèle |
| R | `retours.md` | PC | Sonnet, high | 1 | à réutiliser à chaque série de remarques |

`/model` choisit le modèle et `/effort` l'effort. Le 2 peut tourner dans le cloud pendant que tu fais le 1 sur ton PC.
Ne lance pas deux sessions qui modifient le code du même crate en même temps.

## Utiliser un prompt

Après `git pull`, dans une session neuve : `Suis le prompt docs/prompts/01-atelier-de-test.md.`
Tu peux ajouter tes précisions à la suite : elles priment sur le fichier.

## Règles qui valent pour tous

- Commits directement sur `main`, sans branche ni PR. Un push de code **publie une release publique** (si la CI
  passe) : on pousse de temps en temps.
- Quand une étape est finie et validée, mettre à jour `docs/ETAT.md`.
