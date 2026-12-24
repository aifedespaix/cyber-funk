# Préparer le PC de développement

Je vais développer cyber-funk sur ce PC (Windows) pour profiter de la carte graphique, du son et d'un cache de
compilation qui reste d'une session à l'autre. Prépare-le et prouve que tout marche.

- Rust stable à jour (le `rust-version` du `Cargo.toml` fait foi), `cargo-nextest`, `cargo-deny`, Python 3.
- Compile, lance les contrôles de `CLAUDE.md` §4, puis l'application avec `assets/shows/demo.ron`.
- Installe la sonde de test (`docs/sonde.md`) pour pouvoir lancer l'app et capturer l'image toi-même aux prochaines
  sessions.
- Note la cadence (moyenne et p99), la carte graphique et la résolution : c'est la référence d'avant travaux.

Demande-moi avant d'installer un logiciel système. Termine par ce qui marche, ce qui ne marche pas, et ce que je dois
vérifier moi-même à l'œil et à l'oreille.
