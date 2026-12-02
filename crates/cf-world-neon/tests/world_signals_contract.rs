//! Cliquet du contrat monde ↔ signaux (`cf_runtime::audio::world`, étape 8 « prêt pour le live »).
//!
//! Le monde ne lit jamais `AudioFeatures` : l'énergie passe par `WorldAudio` (paramètre de système) et `WorldEnergy`
//! (l'extrait autorisé : bandes, volume, intensité, section, tempo, timbre, temps audio), le rythme et les accents par
//! `FilteredSignals` (filtrés, latence compensée, règle de contenu photosensible : `kick_glow` pour la lumière,
//! `kick_pulse` réservé au mouvement, aux seuils et aux déclencheurs, voir `cf-render/tests/glow_contract.rs`).
//!
//! Le test balaie les sources de production de `cf-world-neon` et de `cf-cinema` (commentaires retirés, coupées avant
//! le premier module de tests en ligne, hors fichiers de tests) et échoue :
//!
//! - pour un fichier hors de `world_signals_allowlist.txt` qui nomme `AudioFeatures` : nouvel accès direct ;
//! - pour une entrée de la liste qui ne le nomme plus : la liste ne fait que rétrécir ;
//! - pour une entrée sans raison.
//!
//! Un nouveau besoin du monde (un champ d'analyse de plus) s'ajoute à `WorldEnergy`, documenté, pas en contournant le
//! contrat.

#![allow(clippy::expect_used, clippy::panic)]

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Le nom interdit : la ressource du pont audio comme le type de `cf-analysis` (alias compris, `use … as` le nomme).
const FORBIDDEN: &str = "AudioFeatures";

/// Le code d'un fichier : commentaires retirés, coupé avant le premier module de tests **en ligne** (`#[cfg(test)]` en
/// tête de ligne suivi de `mod x {`). Une déclaration `#[cfg(test)] mod x;` ne coupe pas : placée en tête, elle
/// cacherait le code qui suit.
fn production_code(source: &str) -> String {
    let lines: Vec<&str> = source.lines().collect();
    let mut out = String::new();
    for (i, line) in lines.iter().enumerate() {
        if let Some(rest) = line.strip_prefix("#[cfg(test)]") {
            let item = Some(rest.trim())
                .filter(|r| !r.is_empty())
                .or_else(|| {
                    lines[i + 1..]
                        .iter()
                        .map(|l| l.trim())
                        .find(|l| !l.is_empty() && !l.starts_with("#[") && !l.starts_with("//"))
                })
                .unwrap_or("");
            let item = item.strip_prefix("pub(crate) ").unwrap_or(item);
            if item.starts_with("mod ") && item.contains('{') {
                break;
            }
        }
        out.push_str(line.split("//").next().unwrap_or(""));
        out.push('\n');
    }
    out
}

/// Vrai si le code nomme le type comme identifiant entier (pas `MyAudioFeaturesX`).
fn names_features(source: &str) -> bool {
    let code = production_code(source);
    let ident = |c: char| c.is_ascii_alphanumeric() || c == '_';
    code.match_indices(FORBIDDEN).any(|(at, _)| {
        let before = code[..at].chars().next_back();
        let after = code[at + FORBIDDEN.len()..].chars().next();
        !before.is_some_and(ident) && !after.is_some_and(ident)
    })
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

fn excluded(rel: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    rel.contains("/tests/") || name.starts_with("tests") || name.ends_with("_tests.rs") || name.ends_with("_test.rs")
}

/// Les crates couverts par le contrat : le monde et le réalisateur (qui lit l'audio par `CinemaWorld`, que le monde
/// remplit depuis `WorldEnergy`, et par `FilteredSignals`).
const COVERED: [&str; 2] = ["cf-world-neon", "cf-cinema"];

#[test]
fn le_monde_ne_lit_jamais_audio_features_en_direct() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let crates = manifest.parent().expect("dossier crates/");
    let mut files = Vec::new();
    for name in COVERED {
        let before = files.len();
        let src = crates.join(name).join("src");
        rust_files(&src, &mut files);
        assert!(
            files.len() - before > 20,
            "les sources de {name} sont introuvables : {}",
            src.display()
        );
    }
    let found: BTreeSet<String> = files
        .iter()
        .filter_map(|path| {
            let rel = path
                .strip_prefix(crates)
                .unwrap_or(path)
                .to_string_lossy()
                .replace(std::path::MAIN_SEPARATOR, "/");
            if excluded(&rel) {
                return None;
            }
            let source = fs::read_to_string(path).expect("source lisible");
            names_features(&source).then_some(rel)
        })
        .collect();

    let list = fs::read_to_string(manifest.join("tests/world_signals_allowlist.txt")).expect("liste lisible");
    let mut allowed = BTreeSet::new();
    for line in list
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        let (path, reason) = line.split_once('#').unwrap_or((line, ""));
        assert!(
            !reason.trim().is_empty(),
            "entrée sans raison dans world_signals_allowlist.txt : {line}"
        );
        allowed.insert(path.trim().to_owned());
    }

    let new: Vec<_> = found.difference(&allowed).collect();
    assert!(
        new.is_empty(),
        "accès direct à AudioFeatures dans le monde : {new:?}. Lire l'énergie par `WorldAudio` / `WorldEnergy`, le \
         rythme et les accents par `FilteredSignals` (contrat de `cf_runtime::audio::world`)."
    );
    let stale: Vec<_> = allowed.difference(&found).collect();
    assert!(
        stale.is_empty(),
        "entrées de world_signals_allowlist.txt qui ne lisent plus AudioFeatures, à retirer : {stale:?}"
    );
}

/// Le réalisateur ne dépend pas de l'analyse audio : sans la dépendance, il ne peut pas nommer `AudioFeatures` par un
/// chemin détourné (seuls ses tests la gardent, en dépendance de développement).
#[test]
fn le_realisateur_ne_depend_pas_de_l_analyse() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let toml = fs::read_to_string(manifest.join("../cf-cinema/Cargo.toml")).expect("Cargo.toml de cf-cinema lisible");
    let deps = toml
        .split("[dependencies]")
        .nth(1)
        .and_then(|rest| rest.split("\n[").next())
        .expect("section [dependencies]");
    assert!(
        !deps.lines().any(|l| l.trim_start().starts_with("cf-analysis")),
        "cf-cinema dépend de cf-analysis : l'audio du réalisateur passe par `CinemaWorld` et `FilteredSignals`"
    );
}

#[test]
fn le_detecteur_repere_un_acces_et_ignore_commentaires_et_tests() {
    assert!(names_features("fn f(a: Option<Res<AudioFeatures>>) {}"));
    assert!(names_features("use cf_analysis::AudioFeatures as Features;"));
    assert!(!names_features("// lit `AudioFeatures`\nfn f() {}"));
    assert!(!names_features(
        "fn f() {}\n#[cfg(test)]\nmod tests { use cf_analysis::AudioFeatures; }"
    ));
    assert!(!names_features("struct MyAudioFeaturesCache;"));
    // Une déclaration de module de tests en tête ne cache pas le code qui suit.
    assert!(names_features(
        "#[cfg(test)]\nmod tests;\nfn f(a: Res<AudioFeatures>) {}"
    ));
}
