# Test d'endurance (J9-01)

## Lancer

```bash
cargo run --release -p cyber-funk -- --soak 6 --soak-csv soak.csv   # 6 h, une ligne toutes les 10 s
cargo run --release -p cyber-funk -- --soak-report soak.csv         # verdict (code de sortie 0 = réussi)
```

`--soak` joue la démo en boucle, injecte toutes les 2 s en moyenne une action d'opérateur réaliste (GO, retour, drop
forcé, passation, plan suivant, maintien), n'écrit ni ne lit aucun réglage, et ferme l'application à l'heure dite. Le
CSV est vidé à chaque ligne : une coupure ne coûte pas les heures déjà mesurées.

## Colonnes du CSV

| Colonne | Sens |
| --- | --- |
| `t_s` | temps depuis le départ (s) |
| `mem_mb` | mémoire du processus (Mo) |
| `entities` | entités Bevy |
| `frames`, `slow_frames` | images de la fenêtre, dont plus de 50 ms (`cf_debuglog::HITCH_FRAME_MS` ; le journal, lui, ne note que les images > 100 ms, `SLOW_FRAME_MS`) |
| `slow_steady` | images de plus de 50 ms **hors passation de DJ** |
| `worst_ms` | pire image de la fenêtre |
| `slot`, `cue`, `slot_seq` | position dans le show, numéro de passation |
| `in_handover` | une passation est en cours à l'échantillon |
| `audio_dropped` | échantillons audio perdus (cumul) |
| `audio_latency_max_ms` | pire latence callback → publication de l'analyse |

La mémoire GPU n'est pas lisible de façon portable : la relever à part avec l'outil du constructeur (`nvidia-smi dmon`,
`intel_gpu_top`, Instruments…) pendant le test.

## Verdict (`--soak-report`)

- **Mémoire plate après 15 min** : on compare la médiane du dernier quart des mesures à celle du premier quart (après les
  15 min de chauffe). Plate = au plus +5 % de la base et +16 Mo (bruit de l'allocateur et des tampons de capture). La
  pente (Mo/h) est donnée pour information. Une mesure de moins de 8 lignes après la chauffe ne juge pas la mémoire.
- **Aucune image de plus de 50 ms hors passation** : somme de `slow_steady` égale à 0.

## Ce qui est automatisé sans matériel

- `cargo test -p cf-show --test soak_logic` : 6 h de show simulées à pas fixe (sans rendu) avec des actions aléatoires.
- `cargo test -p cyber-funk soak` : l'analyseur de verdict sur des CSV de 6 h synthétiques (fuite détectée, image lente
  hors passation détectée, chauffe ignorée, CSV d'une ancienne version refusé clairement).

## Ce qui exige la machine cible

Les **6 h réelles** (critère d'acceptation de J9-01) et la courbe mémoire GPU : à lancer sur la machine de soirée, puis
joindre `soak.csv` et la sortie de `--soak-report` au rapport (`docs/perf/`, voir J9-05).
