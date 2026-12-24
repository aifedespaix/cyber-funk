---
name: workflow-conventions
description: Orchestrator only (not for task agents) - choosing the model and effort for a cyber-funk task, launching agents in parallel, escalating, reviewing and updating task statuses. Use when starting or supervising tasks from docs/TASKS.md.
---

# Workflow de l'orchestrateur - cyber-funk

La source de vérité est `docs/TASKS.md` (modèle et effort de chaque tâche, règles d'économie, vagues). Ce skill n'en garde
que la mécanique.

## Lancer

1. Prendre une tâche dont toutes les dépendances sont ✅. Au plus **3 agents qui écrivent du code**, dont 2 qui
   compilent Bevy (disque et verrou du `target` partagé). Les agents d'analyse qui ne compilent pas : voir skill
   `audit-campaign`.
2. Agent avec le modèle et l'effort du tableau, worktree isolé, prompt de trois lignes (voir `docs/TASKS.md`).
3. Dépôts attachés : `cyber-funk` et, pour le portage, `aifedespaix.com` (lecture seule).

## Modèle : la règle

La colonne modèle de `docs/TASKS.md` date des tâches J d'origine ; pour un nouveau travail :

- **Opus** (`opus`) : la tâche *définit* un contrat (trait, format de fichier, protocole entre threads, machine à états)
  ou demande de juger une architecture.
- **Sonnet** (`sonnet`) : elle *remplit* un contrat, avec des tests ou des critères mesurables. C'est le défaut.
- **Haiku** (`haiku`) : port ou relevé mécanique à patron connu, d'abord en essai.
- **Effort** : le défaut des modèles 5.6 est `medium`, le fixer explicitement. `medium` pour un port gardé par des
  tests, `high` pour rendu / WGSL / perf / concurrence et pour toute revue. Au-delà, seulement avec une raison écrite.
- **Escalade** : un agent qui s'arrête sur un blocage (règle des deux échecs, `CLAUDE.md` §4) est relancé à l'effort ou
  au modèle du dessus.

## Superviser

- Interruptions (limite de session) : le travail reste dans le worktree ; reprendre avec `SendMessage` vers l'agent.
  Avant de reprendre, vérifier le disque (`df -h`) et la place du dossier `target`.
- Revue : CI + critères de la fiche d'abord. Revue Opus (`code-review`, `high`) seulement pour J1-03, J2-05, J2-06,
  J3-03, J4-02.
- Disque plein : procédure de `CLAUDE.md` §5, à lancer quand plus aucun agent ne compile.
- Après chaque fusion : passer la ligne de `docs/TASKS.md` à ✅ (les agents n'y touchent pas).
- Conflits `Cargo.lock` : merger `main` dans la branche et laisser cargo le regénérer.

## Docs à jour avant de lancer

Context7 (`upstash/context7`) donne les API à jour de Bevy, wgpu, cpal et midir ; sans lui, lire les sources dans
`~/.cargo/registry/src/*/bevy*-<version>/` plutôt que de se fier à sa mémoire.
