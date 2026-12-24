---
name: audit-campaign
description: Use when analysing or auditing cyber-funk as a whole or along several axes, especially with many parallel agents - preflight facts, the list of audit axes, how to launch auditor and verifier agents, and how to merge their reports into one prioritised list.
---

# Campagne d'audit

Objectif : une liste de défauts **vérifiés et classés**, pas un tas de rapports. Les corrections viennent après, comme des
tâches ordinaires.

## 1. Préparer (une fois, avant tout agent)

```bash
bash tools/audit/preflight.sh      # clippy, tests, deny, dépendances → target/audit/ (long au premier passage)
```

Si un contrôle est rouge, le signaler avant de lancer la campagne. Tous les agents lisent ces sorties : aucun ne
recompile. Lancer la campagne depuis un commit figé ; son hash figure dans chaque rapport.

## 2. Les axes

| Axe | Question | Périmètre | Modèle |
| --- | --- | --- | --- |
| `panics` | Qu'est-ce qui peut planter ou geler en live (indexation, division, débordement, canal plein ou fermé, fichier invalide) ? | tous les crates, hors tests | sonnet |
| `audio-rt` | Les callbacks `cpal` et le chemin temps réel respectent-ils la règle 3 ? | `cf-audio`, `cf-analysis` | opus |
| `flash` | Un effet de luminance peut-il échapper au budget ou au verrou (règle 7) ? | `cf-show/limiter`, `cf-render`, `cf-world-neon`, `cf-cinema`, shaders | opus |
| `frame-alloc` | Où alloue-t-on par image (règle 4), et quels chemins chauds n'ont aucun test `assert_no_alloc` ? | crates Bevy | sonnet |
| `threads` | Arrêt, reprise, superviseur, watchdog : courses, blocages, pertes de données ? | `cyber-funk`, `cf-runtime`, `cf-debuglog` | opus |
| `gpu` | Culling, streaming, pools, shaders : quel coût évitable, quelle fuite sur 6 h ? | `cf-render`, `cf-world-neon` | sonnet |
| `architecture` | Frontières du `CLAUDE.md` §2, couplages, duplications qui ont divergé ? | tout le workspace | opus |
| `tests` | Quels comportements importants aucun test ne ferait échouer ? | tous les crates | sonnet |
| `supply-chain` | Dépendances inutilisées, en double, en retard, exceptions de `deny.toml` encore justifiées ? | manifestes, `Cargo.lock` | sonnet |
| `docs-drift` | Docs, skills et guide opérateur disent-ils la vérité sur le code ? | `docs/`, `.claude/`, `README.md` | sonnet |
| `release` | Que peut-il partir de cassé à un utilisateur (CI, mise à jour signée, contenu des paquets, licences) ? | `.github/`, `packaging/`, `assets/` | sonnet |

Un axe trop gros pour un agent se découpe **par crate**, pas en donnant la même demande à plusieurs agents : ils
trouveraient les mêmes choses.

## 3. Lancer

- **Pilote d'abord** : un seul axe, lire son rapport, ajuster la demande ou `.claude/agents/auditor.md`, puis le reste.
- Agent `auditor`, avec le modèle du tableau, 4 à 6 à la fois. Demande :
  `Axe <nom> : <question>. Périmètre : <chemins>. Rapport : docs/audits/<AAAA-MM-JJ>/<nom>.md.`
- Puis un agent `verifier` (contexte neuf) par rapport qui a des constats critiques ou majeurs.

## 4. Fusionner

Un seul agent (ou la session principale) écrit `docs/audits/<date>/SYNTHESE.md` : constats **confirmés**, dédoublonnés,
classés par (gravité pour le live, puis effort de correction), chacun avec son identifiant d'origine. Les réfutés sont
comptés, pas recopiés. Les indécidables faute de matériel forment une liste pour le banc manuel (`docs/PANNES.md`).

## 5. Corriger

Une correction = un test qui échoue d'abord, puis le correctif, dans une PR. Grouper par crate. Un constat récurrent se
transforme en garde automatique (lint, cliquet, test de propriété) plutôt qu'en ligne de plus dans `CLAUDE.md`.

## Outils ponctuels utiles aux axes

Pas dans la CI : à lancer pour un audit, installés au besoin (`cargo install --locked`), sur les crates sans Bevy d'abord.

| Outil | Ce qu'il montre | Axe |
| --- | --- | --- |
| `cargo mutants -p cf-show` | code que les tests exécutent sans rien vérifier | `tests` |
| `cargo llvm-cov nextest -p cf-show` | code jamais exécuté | `tests` |
| `cargo machete` | dépendances déclarées et inutilisées | `supply-chain` |
| `cargo clippy -p <crate> -- -W clippy::indexing_slicing -W clippy::arithmetic_side_effects` | paniques possibles (bruyant : à trier, ne pas activer dans le workspace) | `panics` |
