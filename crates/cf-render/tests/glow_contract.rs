//! Cliquet de la règle de contenu photosensible (skill `live-safety`, étape 6 « calibrer le contenu sous le verrou »).
//!
//! L'impulsion brute du kick (`FilteredSignals::kick_pulse`, `kick_wave.pulse(..)`) saute de 0 à 1 en une image : un
//! mouvement peut la suivre, une **lumière** non (c'est un flash à chaque kick, 2 par seconde à 128 BPM, que le verrou
//! final finissait par lisser en continu). La lumière lit l'accent borné `kick_glow()` ; un flash franc passe par un
//! effet relié au budget de flashs.
//!
//! Le test balaie `cf-world-neon`, `cf-cinema`, `cf-render` et `cf-runtime` (hors `audio/` du runtime,, tests et exemples) et échoue :
//!
//! - pour un fichier hors de `glow_allowlist.txt` qui lit l'impulsion brute : nouvelle lumière sur le pouls brut, ou
//!   nouveau déclencheur à justifier dans la liste ;
//! - pour une entrée de la liste qui ne la lit plus : la liste ne fait que rétrécir ;
//! - pour une entrée sans raison.

#![allow(clippy::expect_used, clippy::panic)]

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Les façons de lire l'impulsion brute.
const RAW: [&str; 3] = [".kick_pulse()", "::kick_pulse", "kick_wave.pulse("];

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

fn reads_raw_pulse(source: &str) -> bool {
    let code = production_code(source);
    RAW.iter().any(|pat| code.contains(pat))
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

fn relative(path: &Path, crates: &Path) -> String {
    path.strip_prefix(crates)
        .unwrap_or(path)
        .to_string_lossy()
        .replace(std::path::MAIN_SEPARATOR, "/")
}

fn excluded(rel: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    rel.contains("/examples/")
        || rel.contains("/tests/")
        || rel.starts_with("cf-runtime/src/audio/")
        || name.starts_with("tests")
        || name.ends_with("_tests.rs")
        || name.ends_with("_test.rs")
}

#[test]
fn la_lumiere_ne_lit_jamais_l_impulsion_brute_du_kick() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let crates = manifest.join("..");
    let mut files = Vec::new();
    for member in ["cf-world-neon", "cf-cinema", "cf-render", "cf-runtime"] {
        rust_files(&crates.join(member).join("src"), &mut files);
    }
    let found: BTreeSet<String> = files
        .iter()
        .map(|p| relative(p, &crates))
        .filter(|rel| !excluded(rel))
        .filter(|rel| reads_raw_pulse(&fs::read_to_string(crates.join(rel)).expect("source lisible")))
        .collect();
    let list = fs::read_to_string(manifest.join("tests/glow_allowlist.txt")).expect("glow_allowlist.txt");
    let mut allowed = BTreeSet::new();
    for line in list
        .lines()
        .filter(|l| !l.trim_start().starts_with('#') && !l.trim().is_empty())
    {
        let (path, reason) = line.split_once('#').unwrap_or((line, ""));
        assert!(
            !reason.trim().is_empty(),
            "glow_allowlist.txt : entrée sans raison : {line}"
        );
        allowed.insert(path.trim().to_owned());
    }
    let new: Vec<_> = found.difference(&allowed).map(String::as_str).collect();
    let stale: Vec<_> = allowed.difference(&found).map(String::as_str).collect();
    assert!(
        new.is_empty(),
        "lecture de l'impulsion brute du kick : une lumière lit `kick_glow()` ; un déclencheur relié au budget ou un \
         mouvement s'inscrit dans glow_allowlist.txt avec sa raison. Fichiers :\n{}",
        new.join("\n")
    );
    assert!(
        stale.is_empty(),
        "entrées de glow_allowlist.txt qui ne lisent plus l'impulsion brute : les retirer :\n{}",
        stale.join("\n")
    );
}

#[test]
fn le_detecteur_ne_s_arrete_qu_au_module_de_tests_en_ligne() {
    assert!(reads_raw_pulse(
        "#[cfg(test)]\nmod tests;\nfn f(s: &S) { s.kick_pulse(); }"
    ));
    assert!(!reads_raw_pulse(
        "fn f() {}\n#[cfg(test)]\nmod tests {\n    fn t(s: &S) { s.kick_pulse(); }\n}"
    ));
    assert!(!reads_raw_pulse("// s.kick_pulse()\nfn f() {}"));
}
