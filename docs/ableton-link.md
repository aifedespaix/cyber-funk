# Ableton Link (J3-04)

Link partage le tempo et la phase de la mesure entre les applications d'un même réseau local (Ableton Live, Traktor,
Serato, Resolume, applis iOS…). cyber-funk s'y branche comme source de tempo : sa priorité est celle de l'horloge MIDI
(devant l'analyse audio et le tap), et la bascule d'une source à l'autre se fait sans saut de phase (arbitre de
`cf-analysis`).

## Licence : à décider avant de distribuer

La bibliothèque Link est publiée sous **GPL-2.0-or-later** (ou sous licence commerciale d'Ableton). Pour cette raison
la feature est **désactivée par défaut** : les paquets livrés ne l'embarquent pas, et un binaire compilé avec
`--features link` devient, une fois distribué, soumis à la GPL. `deny.toml` n'autorise cette licence que pour la crate
`rusty_link`. Le projet n'a pas encore de licence : c'est au propriétaire de choisir (GPL, licence commerciale Ableton,
ou ne jamais distribuer Link).

## Compiler et lancer

Dépendances de compilation : CMake, un compilateur C++ et libclang (`bindgen`).

```bash
cargo build -p cyber-funk --features link
cargo run   -p cyber-funk --features link -- --link
```

Sans `--link`, Link n'est pas ouvert, même compilé. La compilation sans la feature n'a aucune de ces dépendances.

## Comportement

- Une session **sans pair n'est pas une source** : Link seul ne ferait que renvoyer son tempo par défaut (120 BPM). La
  source apparaît dès qu'une autre application rejoint la session, et se retire quand le dernier pair part (repli sur
  l'audio ou le tap, sans saut de phase).
- Le **quantum** est de 4 temps : la phase de Link est celle de la mesure, et l'estimation annonce le temps 1 connu.
- Le panneau des contrôles lit `ControlsStatus::link_peers` (nombre de pairs, `None` si Link n'est pas activé) et
  `link_bpm`. La source publiée dans `AudioFeatures::tempo_source` vaut `Link` tant que la session a des pairs.
- Link est interrogé une fois par image, sur le fil principal (état « application » de Link, pas le fil audio).

## Tests

- Sans réseau, sans la feature : `cargo test -p cf-control` (session simulée `FakeLink`, tempo, phase, perte des pairs)
  et `cargo test -p cf-render ableton_link` (le tempo de Link arrive dans `AudioFeatures`, prioritaire, et s'efface
  sans pair).
- Avec la bibliothèque : `cargo test -p cf-control --features link` (la session démarre, seule elle n'est pas une
  source).
- **Protocole manuel avec une vraie application Link** (à faire sur la machine de soirée, hors CI) :
  1. Lancer `cyber-funk --link` et Ableton Live (ou n'importe quelle appli Link) sur le même réseau, Link activé dans
     Live.
  2. Le panneau des contrôles doit indiquer 1 pair ; la source de tempo passe à Link.
  3. Changer le tempo dans Live : le tempo de cyber-funk suit en moins de 2 s.
  4. Lancer le transport dans Live : le temps 1 de cyber-funk tombe sur celui de Live (écart de phase < 50 ms).
  5. Fermer Live : au bout de quelques secondes la source retombe sur l'audio, sans saut visible.
- Deux sessions dans un même processus (nécessite le multicast) :
  `cargo test -p cf-control --features link -- --ignored`.
