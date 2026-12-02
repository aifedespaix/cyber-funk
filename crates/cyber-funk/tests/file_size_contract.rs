//! Cliquet de la règle 11 de `CLAUDE.md` : un fichier de production ne dépasse pas 400 lignes (étape 9 « prêt pour le
//! live »).
//!
//! Le test balaie `crates/*/src` et compte les lignes de chaque fichier `.rs` jusqu'au premier module de tests
//! **en ligne** (`#[cfg(test)]` en tête de ligne suivi de `mod x {`). Rien d'autre ne coupe : ni une déclaration
//! `#[cfg(test)] mod tests;` (placée en tête de fichier, elle cacherait tout le code qui suit), ni une fonction d'aide
//! ou une méthode réservée aux tests (elles comptent). Sont hors du compte les fichiers de tests (`tests*.rs`,
//! `*_tests.rs`, `*_test.rs`, dossiers `tests/`), les exemples et les bancs (hors de `src/`).
//!
//! Il échoue :
//!
//! - pour un fichier hors de `file_size_allowlist.txt` qui dépasse [`MAX_LINES`] : à découper en modules ;
//! - pour une entrée de la liste qui ne dépasse plus : la liste ne fait que rétrécir ;
//! - pour une entrée sans raison.
//!
//! La liste ne sert qu'aux données (tables générées, catalogues) : du code se découpe.

#![allow(clippy::expect_used, clippy::panic)]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

/// Plafond de la règle 11.
const MAX_LINES: usize = 400;

/// Vrai si la ligne `i` ouvre un module de tests en ligne : `#[cfg(test)]` en tête de ligne (pas un attribut de
/// méthode), suivi d'un `mod x {` sur la même ligne ou sur la première ligne d'élément qui suit.
fn opens_inline_tests(lines: &[&str], i: usize) -> bool {
    let Some(rest) = lines[i].strip_prefix("#[cfg(test)]") else {
        return false;
    };
    let rest = rest.trim();
    let item = if rest.is_empty() {
        lines[i + 1..]
            .iter()
            .map(|l| l.trim())
            .find(|l| !l.is_empty() && !l.starts_with("#[") && !l.starts_with("//"))
            .unwrap_or("")
    } else {
        rest
    };
    let item = item
        .strip_prefix("pub(crate) ")
        .or_else(|| item.strip_prefix("pub "))
        .unwrap_or(item);
    item.starts_with("mod ") && item.contains('{')
}

/// Nombre de lignes de production : tout ce qui précède le premier module de tests en ligne.
fn production_lines(source: &str) -> usize {
    let lines: Vec<&str> = source.lines().collect();
    (0..lines.len())
        .find(|&i| opens_inline_tests(&lines, i))
        .unwrap_or(lines.len())
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n == "tests") {
                continue;
            }
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

fn excluded(name: &str) -> bool {
    name.starts_with("tests") || name.ends_with("_tests.rs") || name.ends_with("_test.rs")
}

#[test]
fn aucun_fichier_de_production_ne_depasse_400_lignes() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let crates = manifest.parent().expect("dossier crates/");
    let root = crates.parent().expect("racine du dépôt");
    let mut files = Vec::new();
    for entry in fs::read_dir(crates).expect("crates/ lisible").flatten() {
        rust_files(&entry.path().join("src"), &mut files);
    }
    assert!(
        files.len() > 300,
        "les sources sont introuvables : {}",
        crates.display()
    );

    let mut found = BTreeMap::new();
    for path in &files {
        let name = path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        if excluded(&name) {
            continue;
        }
        let rel = path
            .strip_prefix(root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace(std::path::MAIN_SEPARATOR, "/");
        let lines = production_lines(&fs::read_to_string(path).expect("source lisible"));
        if lines > MAX_LINES {
            found.insert(rel, lines);
        }
    }

    let list = fs::read_to_string(manifest.join("tests/file_size_allowlist.txt")).expect("liste lisible");
    let mut allowed = BTreeSet::new();
    for line in list
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        let (path, reason) = line.split_once('#').unwrap_or((line, ""));
        assert!(
            !reason.trim().is_empty(),
            "entrée sans raison dans file_size_allowlist.txt : {line}"
        );
        allowed.insert(path.trim().to_owned());
    }

    let new: Vec<_> = found.iter().filter(|(p, _)| !allowed.contains(*p)).collect();
    assert!(
        new.is_empty(),
        "fichiers de production de plus de {MAX_LINES} lignes (règle 11 de CLAUDE.md), à découper en modules : {new:?}"
    );
    let stale: Vec<_> = allowed.iter().filter(|p| !found.contains_key(*p)).collect();
    assert!(
        stale.is_empty(),
        "entrées de file_size_allowlist.txt qui ne dépassent plus {MAX_LINES} lignes, à retirer : {stale:?}"
    );
}

#[test]
fn le_compte_s_arrete_au_module_de_tests_en_ligne_seulement() {
    let inline = "fn a() {}\nfn b() {}\n#[cfg(test)]\nmod tests {\n    fn t() {}\n}\n";
    assert_eq!(production_lines(inline), 2);
    let same_line = "fn a() {}\n#[cfg(test)] mod tests {\n}\n";
    assert_eq!(production_lines(same_line), 1);
    // Une déclaration ne coupe pas : le code qui la suit compte.
    let declared = "#[cfg(test)]\nmod tests;\nfn a() {}\nfn b() {}\n";
    assert_eq!(production_lines(declared), 4);
    let declared_same_line = "#[cfg(test)] mod show_tests;\nfn a() {}\n";
    assert_eq!(production_lines(declared_same_line), 2);
    let import = "#[cfg(test)]\nuse std::fmt;\nfn a() {}\n";
    assert_eq!(production_lines(import), 3);
    // Une fonction d'aide ou une méthode réservée aux tests compte.
    let helper = "fn a() {}\n#[cfg(test)]\nfn at() {}\nimpl A {\n    #[cfg(test)]\n    fn t() {}\n}\n";
    assert_eq!(production_lines(helper), 7);
    assert!(excluded("tests_world.rs"));
    assert!(excluded("show_tests.rs"));
    assert!(!excluded("contest.rs"));
}
