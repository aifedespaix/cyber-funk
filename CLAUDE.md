# CLAUDE.md - cyber-funk

Application native de VJing 3D temps réel (Rust + Bevy), portée de **Sillage**
(`aifedespaix/aifedespaix.com` → `apps/main/src/components/sillage/`), qui réagit en direct aux sets de plusieurs DJs
via le micro, le MIDI et les logiciels de mix. Un seul mode d'affichage : le **mode Cinéma**. L'application tourne
devant un public : un plantage, un gel ou un flash dangereux ne se rattrape pas au commit suivant.

---

## 0. Selon la demande

- **Implémenter une tâche** (`J*`) : lire d'abord sa fiche dans `docs/tasks/J*.md`, les skills qu'elle cite et les
  fichiers Sillage qu'elle cite. De `docs/ARCHITECTURE.md`, seulement les sections citées (le document entier coûte
  ~10 000 jetons).
- **Analyser / auditer** : skill `audit-campaign`. On constate avec des preuves, on ne modifie pas le code.
- **État courant du projet** : `docs/ETAT.md`, seule source d'état. Les documents datés (`ETAT-TACHES-J.md`,
  `REVUE-*.md`) sont de l'historique et ne font pas foi.
- `docs/TASKS.md` est tenu par l'orchestrateur : les autres agents ne le modifient pas (ça créait un conflit dans
  presque chaque PR).

---

## 1. Règles du projet (sans exception) 🔴

Leurs numéros sont cités dans le code : ne pas les renuméroter.

1. **Pas de `unsafe`** sans commentaire `// SAFETY:` qui justifie chaque invariant, et jamais dans la logique métier.
2. **Pas de `unwrap()` / `expect()` / `panic!`** hors tests et hors `main` au démarrage. Les erreurs remontent
   (`thiserror` dans les bibliothèques, `anyhow` dans le binaire).
3. **Thread audio temps réel : zéro allocation, zéro verrou, zéro log, zéro I/O** dans les callbacks `cpal`.
   Voir skill `realtime-audio`.
4. **Pas d'allocation par image en régime établi** dans les systèmes Bevy chauds (réutiliser les buffers, pools
   d'entités). Voir skill `render-performance`.
5. **Les crates `cf-audio`, `cf-analysis`, `cf-control`, `cf-show`, `cf-debuglog` ne dépendent pas de Bevy.** Elles
   restent testables seules et insensibles aux montées de Bevy.
6. **Pas de `NoFrustumCulling`** sans commentaire qui explique pourquoi et quel `Aabb` aurait été impossible.
7. **Tout flash, stroboscope ou forte variation de luminance passe par le limiteur photosensible** (`cf-show`,
   WCAG 2.3.1), y compris « juste pour tester » : le public peut compter des personnes épileptiques.
8. **Aucun chargement d'asset ni compilation de shader pendant un show** : tout est préchargé à l'ouverture.
9. **Musiques** : seules des pistes à licence libre (CC0, CC-BY…) sont versionnées dans `assets/music/`, avec leur
   licence dans `assets/music/LICENCES.md`. Les autres vont dans `assets/music/local/` (ignoré par git).
10. **Avant de pousser du code** : les contrôles du §4 sont verts, sans avertissement ouvert.
11. **Fichiers de production de plus de 400 lignes** : à découper en modules (hors données générées et tests). Cliquet
    `crates/cyber-funk/tests/file_size_contract.rs`.
12. **Pas de secret** (clé, token) dans le code ou les fichiers de show.

---

## 2. Frontières entre crates

Sens des dépendances (jamais l'inverse) :

```
cf-audio ─▶ cf-analysis ─┐
cf-control ──────────────┴─▶ cf-show ─▶ cf-runtime ─▶ cf-render ─▶ cf-cinema ─▶ cf-world-neon ─▶ cyber-funk
cf-debuglog ───────────────────────────────▲                  └─────────────────▶ cf-operator ──────▶
cf-probe-proto, cf-probe : sonde MCP de test (docs/sonde.md), jamais dans un build de show
```

- `Action` est défini dans `cf-control` ; `cf-show` le consomme.
- `cf-runtime` (Bevy sans rendu) ne voit jamais le rendu : ce que le rendu lui renvoie passe par
  `cf_runtime::feedback`. L'état partagé du monde qui ne touche ni la scène ni le GPU vit dans `cf-runtime` ;
  `cf-render` ne garde que ce qui dessine.
- Le monde et le réalisateur lisent l'audio par `WorldAudio` / `WorldEnergy` (énergie) et `FilteredSignals` (rythme,
  accents), jamais `AudioFeatures` (cliquet `cf-world-neon/tests/world_signals_contract.rs`).

---

## 3. Versions

Politique : **dernière version stable** de Rust et de chaque dépendance, majeure incluse. Les versions en place sont
dans le `Cargo.toml` racine. Avant une montée majeure : lire le guide de migration, puis build, clippy, tests ; si la
montée casse quelque chose de non trivial, demander avant de l'appliquer. **Bevy et toutes les crates `bevy_*` montent
ensemble, dans une PR dédiée** (skill `bevy-patterns`). Ta connaissance de l'API Bevy a souvent des versions de retard :
vérifie dans `~/.cargo/registry/src/` ou sur docs.rs.

---

## 4. Commandes

```bash
cargo run -p cyber-funk                     # fenêtres projecteur + opérateur
cargo run -p cyber-funk -- --show assets/shows/demo.ron
cargo run -p cyber-funk --features dev      # rechargement à chaud, liaison dynamique de Bevy
cargo run -p cyber-funk -- --rehearse captures/   # répétition filmée, une capture par seconde
cargo bench -p cf-analysis
```

Contrôles avant de pousser, les mêmes que la CI :

```bash
cargo fmt --all
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo nextest run --workspace --all-features
cargo test --workspace --doc
cargo deny check
```

- Itère sur ton crate (`-p <crate>`, **avec `--all-features`**), puis les contrôles complets une seule fois.
- Coupe les sorties longues (`2>&1 | tail -40`).
- Un même critère (clippy, test, perf) échoue deux fois pour la même cause : arrête et rapporte ce qui bloque, avec la
  sortie, au lieu d'itérer.

---

## 5. Façon de travailler

- **Commits directement sur `main`**, à chaque étape qui marche. Ni branche ni PR : un seul développeur.
- **Push de temps en temps**, pas après chaque commit : un push de code sur `main` publie une release publique.
- Rester dans le périmètre ; un problème hors périmètre est signalé dans la réponse, pas corrigé au passage.
- **Commentaires et docs en français**, identifiants en anglais. Commenter le *pourquoi*, au même niveau de détail que
  Sillage.
- Les noms et contrats de Sillage (`ShowState`, `ShotSpec`, `Gates`, `Freshness`…) sont conservés.
- Pas d'écran ni de carte son en cloud : tests sans matériel (`Xvfb` + rendu logiciel pour le visuel), et dire ce qui
  n'a pas pu être vérifié.

### Sur le PC de développement (Windows)

- Compilation incrémentale activée par la variable utilisateur `CARGO_INCREMENTAL=1`, qui prime sur
  `.cargo/config.toml` (mesuré : 19 s au lieu de 127 s après une petite modification de `cf-world-neon`).
- `--all-features` compile Ableton Link : il faut CMake et LLVM (`LIBCLANG_PATH`). Sans LLVM, remplacer
  `--all-features` par `--features cyber-funk/probe,cf-control/osc` ; la CI vérifie Link.
- `rust-lld` essayé : pas de gain mesuré, on garde l'éditeur de liens par défaut.

### Disque et compilation en session cloud

- Le hook de session fixe `CARGO_TARGET_DIR`, partagé entre les worktrees : ne pas en créer d'autre (un seul Bevy
  compilé tient sur le disque). Conséquences : deux agents qui compilent s'attendent sur le verrou de cargo, et deux
  branches qui modifient le même crate peuvent s'écraser (faux « unresolved import » : `touch` le `lib.rs` du crate).
- Le cache incrémental est désactivé par `.cargo/config.toml` : ne pas le réactiver.
- Des features différentes recompilent les crates du dépôt sans effacer l'ancien (~45 Go observés), d'où le
  `--all-features` partout.
- Disque plein, et seulement si `pgrep -x cargo` ne rend rien :
  `rm -rf "$CARGO_TARGET_DIR"/debug/examples`, puis `for c in $(ls crates); do cargo clean -p "$c"; done` (Bevy et les
  dépendances restent, ~15 min à recompiler). Jamais `cargo clean` tout court, jamais le `target` d'un autre worktree.

---

## 6. Skills du projet

Charger le skill dès que la tâche touche son domaine :

| Skill | Quand |
| --- | --- |
| `show-vision` | Tout ce que le public ou l'opérateur voit : l'intention du propriétaire |
| `rust-conventions` | Tout code Rust : style, erreurs, tests, organisation des crates |
| `audit-campaign` | Analyse ou audit du projet, seul ou avec plusieurs agents |
| `workflow-conventions` | Orchestrateur seulement : modèles, parallélisme, statuts |
| `sillage-porting` | Traduire un module TypeScript/GLSL de Sillage en Rust/WGSL |
| `bevy-patterns` | Plugins, systèmes, ressources, messages, montée de version de Bevy |
| `render-performance` | Culling, streaming, instancing, budget GPU, shaders WGSL, post-process |
| `realtime-audio` | `cf-audio`, `cf-analysis`, threads audio, latence |
| `midi-control` | `cf-control` : Actions, MIDI, clock, Link, OSC, learn |
| `show-model` | `cf-show` : Événement/Créneau/Cue/Look, portes, drop, fichiers RON |
| `debug-logs` | Plantage, gel, incohérence, ou id d'un cue à améliorer : lire `logs/` via `tools/debuglog/dbg.py` |
| `live-safety` | Limiteur de flashs, replis, sauvegarde, préchargement, tests d'endurance |
