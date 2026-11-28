//! L'état de l'éditeur de looks (J8-03), sans interface : choisir un look, en tenir un brouillon, le valider, le
//! rendre au show, l'enregistrer, et suivre les fichiers du disque (rechargement à chaud).
//!
//! ```text
//! assets/looks/*.ron ──ouverture / relevé du disque──▶ fichiers connus (chemin, date de modification)
//! sélection ──▶ brouillon ──validate_look──▶ problèmes (le brouillon n'est rendu au show que s'il n'en a aucun)
//! brouillon valide ──▶ « boîte de départ » ──▶ système `apply` ──▶ ShowReload (jamais en Live)
//! fichier modifié sur le disque ──▶ relu, validé ──▶ brouillon (s'il n'est pas modifié) et boîte de départ
//! ```
//!
//! Aucune erreur de fichier ne remonte en panique : un fichier illisible ou invalide laisse la version précédente en
//! place et dit pourquoi dans [`LookEditor::status`].

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use bevy::prelude::*;
use cf_show::load::{look_to_ron, parse_look};
use cf_show::model::{Look, LookId};
use cf_show::validate::{Issue, validate_look};

use crate::prepare::Status;

/// Période du relevé des fichiers, en secondes : assez court pour que l'édition externe se voie « tout de suite »,
/// assez long pour que quelques `stat` par seconde ne coûtent rien.
pub(crate) const POLL_PERIOD_S: f64 = 0.5;

/// Un fichier de la bibliothèque.
#[derive(Debug, Clone)]
struct LookFile {
    path: PathBuf,
    /// Dernière date de modification vue ; `None` si le système ne la donne pas.
    stamp: Option<SystemTime>,
}

/// L'éditeur de looks.
#[derive(Resource, Debug)]
pub(crate) struct LookEditor {
    dir: PathBuf,
    files: BTreeMap<LookId, LookFile>,
    selected: Option<LookId>,
    /// Le look en cours d'édition (copie).
    draft: Option<Look>,
    /// Sa version enregistrée sur le disque : « modifié » = différent d'elle.
    saved: Option<Look>,
    issues: Vec<Issue>,
    /// Le dernier résultat d'une action, affiché sous la liste.
    pub(crate) status: Status,
    /// Looks valides à rendre au show, un par identifiant, dans l'ordre d'arrivée.
    outbox: Vec<Look>,
    /// Version du disque arrivée pendant que le brouillon était modifié : à adopter ou à ignorer.
    conflict: Option<Look>,
    /// Look demandé pendant que le brouillon était modifié : l'opérateur doit choisir (enregistrer, abandonner).
    pub(crate) pending: Option<LookId>,
    next_poll_s: f64,
}

impl LookEditor {
    /// Ouvre la bibliothèque du dossier `dir` (`assets/looks`). Un dossier illisible donne un éditeur vide avec la
    /// raison dans [`Self::status`] ; jamais d'échec.
    pub(crate) fn open(dir: &Path) -> Self {
        let mut editor = Self {
            dir: dir.to_path_buf(),
            files: BTreeMap::new(),
            selected: None,
            draft: None,
            saved: None,
            issues: Vec::new(),
            status: Status::Quiet,
            outbox: Vec::new(),
            conflict: None,
            pending: None,
            next_poll_s: 0.0,
        };
        editor.scan_dir(false);
        editor
    }

    /// Les identifiants des looks du dossier, par ordre alphabétique.
    pub(crate) fn ids(&self) -> impl Iterator<Item = &LookId> {
        self.files.keys()
    }

    pub(crate) fn selected(&self) -> Option<&LookId> {
        self.selected.as_ref()
    }

    pub(crate) fn draft(&self) -> Option<&Look> {
        self.draft.as_ref()
    }

    /// Les problèmes du brouillon (chemin du champ et message), vide s'il est valide.
    pub(crate) fn issues(&self) -> &[Issue] {
        &self.issues
    }

    /// Le brouillon diffère de la version enregistrée.
    pub(crate) fn is_dirty(&self) -> bool {
        self.draft != self.saved
    }

    /// La version du disque qui attend une décision (le brouillon était modifié quand le fichier a changé).
    pub(crate) fn conflict(&self) -> Option<&Look> {
        self.conflict.as_ref()
    }

    /// Choisit un look : son brouillon repart de la version du disque. Les modifications non enregistrées du look
    /// précédent sont perdues : l'appelant les a confirmées (voir [`Self::is_dirty`]). Le show, qui suivait ce
    /// brouillon, revient à la version enregistrée : sinon il garderait des réglages qu'aucun fichier ni aucun
    /// formulaire ne montre plus.
    pub(crate) fn select(&mut self, id: &LookId) {
        let Some(file) = self.files.get(id) else {
            self.status = Status::Error(format!("look « {id} » introuvable dans {}", self.dir.display()));
            return;
        };
        match read_look(&file.path) {
            Ok(look) => {
                if self.is_dirty()
                    && let Some(saved) = self.saved.take()
                {
                    self.queue(saved);
                }
                self.selected = Some(id.clone());
                self.issues.clear();
                self.conflict = None;
                self.draft = Some(look.clone());
                self.saved = Some(look);
                self.status = Status::Quiet;
            }
            Err(message) => self.status = Status::Error(message),
        }
    }

    /// Remplace le brouillon par `look` (formulaire). Il est validé à chaque changement ; valide, il part vers le
    /// show (l'image suit en moins d'une seconde), sinon il reste ici avec ses problèmes et le show garde la
    /// dernière version valide.
    pub(crate) fn set_draft(&mut self, look: Look) {
        if self.draft.as_ref() == Some(&look) {
            return;
        }
        self.issues = validate_look(&look);
        if self.issues.is_empty() {
            self.queue(look.clone());
        }
        self.draft = Some(look);
    }

    /// Revient à la version enregistrée du look (annule toutes les modifications).
    pub(crate) fn revert(&mut self) {
        let Some(saved) = self.saved.clone() else { return };
        self.issues.clear();
        self.conflict = None;
        self.queue(saved.clone());
        self.draft = Some(saved);
        self.status = Status::Info("Modifications annulées".to_owned());
    }

    /// Enregistre le brouillon dans son fichier. Refusé s'il a des problèmes. L'en-tête de commentaires du fichier
    /// (d'où vient le look, quel test le relit) est conservé ; le reste est réécrit par le sérialiseur.
    pub(crate) fn save(&mut self) {
        let (Some(id), Some(draft)) = (self.selected.clone(), self.draft.clone()) else {
            return;
        };
        if !self.issues.is_empty() {
            self.status = Status::Error(format!(
                "Enregistrement refusé : {} problème(s) à corriger d'abord",
                self.issues.len()
            ));
            return;
        }
        let Some(file) = self.files.get_mut(&id) else {
            return;
        };
        match write_look(&file.path, &draft) {
            Ok(()) => {
                file.stamp = stamp_of(&file.path);
                self.saved = Some(draft);
                self.conflict = None;
                self.status = Status::Info(format!("« {id} » enregistré : {}", file.path.display()));
            }
            Err(message) => self.status = Status::Error(message),
        }
    }

    /// Garde le brouillon et ignore la version du disque arrivée entre-temps.
    pub(crate) fn keep_mine(&mut self) {
        if let Some(disk) = self.conflict.take() {
            self.saved = Some(disk);
        }
        // La version du disque devient la référence de « modifié » : enregistrer l'écrasera en connaissance de cause.
        self.status = Status::Info("Version du disque ignorée : le prochain enregistrement l'écrase".to_owned());
    }

    /// Adopte la version du disque arrivée entre-temps (le brouillon est perdu).
    pub(crate) fn take_disk(&mut self) {
        if let Some(look) = self.conflict.take() {
            self.issues.clear();
            self.queue(look.clone());
            self.draft = Some(look.clone());
            self.saved = Some(look);
            self.status = Status::Info("Version du disque adoptée".to_owned());
        }
    }

    /// Les looks valides à rendre au show depuis la dernière fois (vidés).
    pub(crate) fn take_outbox(&mut self) -> Vec<Look> {
        std::mem::take(&mut self.outbox)
    }

    /// Relevé des fichiers : toute modification extérieure est relue, validée, et suivie par le show ; un fichier
    /// invalide est signalé et n'écrase rien. À appeler à chaque image : ne travaille qu'une fois par
    /// [`POLL_PERIOD_S`].
    pub(crate) fn poll_disk(&mut self, now_s: f64) {
        if now_s < self.next_poll_s {
            return;
        }
        self.next_poll_s = now_s + POLL_PERIOD_S;
        self.scan_dir(true);
        let ids: Vec<LookId> = self.files.keys().cloned().collect();
        for id in ids {
            let Some(file) = self.files.get_mut(&id) else {
                continue;
            };
            let stamp = stamp_of(&file.path);
            if stamp == file.stamp {
                continue;
            }
            file.stamp = stamp;
            let path = file.path.clone();
            match read_look(&path) {
                Ok(look) => self.disk_changed(&id, look),
                Err(message) => {
                    self.status = Status::Error(format!("{message} (la version précédente reste en place)"));
                }
            }
        }
    }

    /// Un fichier valide a changé sur le disque.
    fn disk_changed(&mut self, id: &LookId, look: Look) {
        if self.selected.as_ref() == Some(id) {
            if self.saved.as_ref() == Some(&look) {
                return; // notre propre enregistrement, ou un enregistrement sans changement
            }
            if self.is_dirty() {
                self.conflict = Some(look);
                self.status = Status::Error(format!(
                    "« {id} » a changé sur le disque pendant que vous le modifiiez : adopter ou garder votre version"
                ));
                // Le show garde la version du brouillon : on ne lui envoie rien tant que l'opérateur n'a pas choisi.
                return;
            }
            self.draft = Some(look.clone());
            self.saved = Some(look.clone());
            self.issues.clear();
        }
        self.status = Status::Info(format!("« {id} » rechargé depuis le disque"));
        self.queue(look);
    }

    /// Relève les noms de fichiers : ajoute les nouveaux (`announce` : ils sont suivis par le show s'il les connaît),
    /// retire ceux qui ont disparu.
    fn scan_dir(&mut self, announce: bool) {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            if !announce {
                self.status = Status::Error(format!("dossier des looks illisible : {}", self.dir.display()));
            }
            return;
        };
        let mut found = BTreeMap::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() || path.extension().is_none_or(|ext| ext != "ron") {
                continue;
            }
            let Some(Ok(id)) = path.file_stem().map(|s| LookId::new(s.to_string_lossy().into_owned())) else {
                continue;
            };
            found.insert(id, path);
        }
        self.files.retain(|id, _| found.contains_key(id));
        for (id, path) in found {
            if self.files.contains_key(&id) {
                continue;
            }
            // Un fichier nouveau est relu au prochain relevé (`stamp` vide) s'il vient d'apparaître en cours de route ;
            // à l'ouverture on retient sa date telle quelle : rien n'a changé.
            let stamp = if announce { None } else { stamp_of(&path) };
            self.files.insert(id, LookFile { path, stamp });
        }
    }

    fn queue(&mut self, look: Look) {
        self.outbox.retain(|queued| queued.id != look.id);
        self.outbox.push(look);
    }
}

/// Lit, migre et valide un fichier de look ; l'erreur est un message pour l'opérateur.
fn read_look(path: &Path) -> Result<Look, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{} illisible : {e}", path.display()))?;
    let origin = path.display().to_string();
    let look = parse_look(&text, &origin).map_err(|e| e.to_string())?;
    let issues = validate_look(&look);
    if let Some(first) = issues.first() {
        let more = issues.len() - 1;
        let tail = if more > 0 {
            format!(" (et {more} autre(s))")
        } else {
            String::new()
        };
        return Err(format!("{origin} : {first}{tail}"));
    }
    if path
        .file_stem()
        .is_none_or(|stem| stem.to_string_lossy() != look.id.as_str())
    {
        return Err(format!(
            "{origin} : l'identifiant « {} » n'est pas le nom du fichier",
            look.id
        ));
    }
    Ok(look)
}

/// Écrit le look dans `path` en gardant les lignes de commentaire qui ouvrent l'ancien fichier. Écriture dans un
/// fichier voisin puis renommage : une coupure ne laisse jamais un fichier tronqué.
fn write_look(path: &Path, look: &Look) -> Result<(), String> {
    let body = look_to_ron(look).map_err(|e| e.to_string())?;
    let previous = std::fs::read_to_string(path).unwrap_or_default();
    let mut header = String::new();
    for line in previous.lines().take_while(|line| line.trim_start().starts_with("//")) {
        header.push_str(line);
        header.push('\n');
    }
    let tmp = path.with_extension("ron.tmp");
    std::fs::write(&tmp, format!("{header}{body}")).map_err(|e| format!("écriture de {} : {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("remplacement de {} : {e}", path.display()))
}

fn stamp_of(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOOK: &str = r#"Look(
    version: 1,
    id: "essai",
    name: "Essai",
    world: "neon",
    layers: (background: 1.0, world: 1.0, foreground: 1.0, overlay: 1.0),
    palette: Inherit,
    hue_shift_deg: 0.0,
    gates: (
        max_floor: 2,
        flight_rate: 1.0,
        flight_on_drop_only: false,
        tricks: false,
        stunt_tiers: [],
        stunt_kinds: [],
        stunt_gap_scale: 1.0,
        shot_tiers: ["common"],
        shot_block: [],
        cut_grid: (calm: 16, groove: 8, peak: 4),
        salvo: false,
        events: [],
        event_rate: 1.0,
        meteor_rate: 0.0,
        meteor_shower: false,
        cruise: 1.0,
        ground_traffic: 0.5,
        fx: (rgb_split: 0.0, flash: 0.0, city_pulse: 0.0),
        ascension: false,
    ),
)
"#;

    fn dir_with_look() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().expect("dossier temporaire");
        let path = dir.path().join("essai.ron");
        std::fs::write(&path, format!("// En-tête à garder.\n// Deuxième ligne.\n{LOOK}")).expect("écriture");
        (dir, path)
    }

    fn id() -> LookId {
        LookId::new("essai").expect("slug")
    }

    #[test]
    fn un_champ_modifie_part_vers_le_show_et_une_valeur_hors_plage_est_refusee_avec_son_chemin() {
        let (dir, _) = dir_with_look();
        let mut editor = LookEditor::open(dir.path());
        editor.select(&id());
        let mut look = editor.draft().expect("brouillon").clone();
        look.gates.cruise = 1.5;
        editor.set_draft(look.clone());
        assert_eq!(editor.issues().len(), 0);
        let out = editor.take_outbox();
        assert_eq!(out.len(), 1);
        assert!((out[0].gates.cruise - 1.5).abs() < 1e-6);

        look.gates.flight_rate = 99.0;
        editor.set_draft(look);
        let issue = editor.issues().first().expect("problème signalé");
        assert!(issue.path.contains("flight_rate"), "{issue}");
        assert!(issue.message.contains("99"), "le message cite la valeur : {issue}");
        assert!(
            editor.take_outbox().is_empty(),
            "un look invalide ne part pas vers le show"
        );
    }

    #[test]
    fn enregistrer_garde_l_entete_et_un_look_invalide_n_est_pas_ecrit() {
        let (dir, path) = dir_with_look();
        let mut editor = LookEditor::open(dir.path());
        editor.select(&id());
        let mut look = editor.draft().expect("brouillon").clone();
        look.gates.ground_traffic = 0.9;
        editor.set_draft(look.clone());
        assert!(editor.is_dirty());
        editor.save();
        assert!(!editor.is_dirty());
        let text = std::fs::read_to_string(&path).expect("relecture");
        assert!(text.starts_with("// En-tête à garder.\n// Deuxième ligne.\n"), "{text}");
        assert_eq!(read_look(&path).expect("relu").gates.ground_traffic, 0.9);

        look.hue_shift_deg = 500.0;
        editor.set_draft(look);
        editor.save();
        assert!(matches!(editor.status, Status::Error(_)));
        assert_eq!(read_look(&path).expect("relu").hue_shift_deg, 0.0, "rien d'écrit");
    }

    #[test]
    fn un_fichier_modifie_dehors_est_recharge_et_suivi_par_le_show() {
        let (dir, path) = dir_with_look();
        let mut editor = LookEditor::open(dir.path());
        editor.select(&id());
        editor.poll_disk(0.0);
        assert!(editor.take_outbox().is_empty(), "rien n'a changé");

        std::fs::write(&path, LOOK.replace("cruise: 1.0", "cruise: 1.8")).expect("édition externe");
        // La date de modification peut ne pas avancer sur un système de fichiers à seconde près : on la force.
        let later = SystemTime::now() + std::time::Duration::from_secs(5);
        std::fs::File::options()
            .write(true)
            .open(&path)
            .and_then(|f| f.set_modified(later))
            .expect("date");
        editor.poll_disk(1.0);
        let out = editor.take_outbox();
        assert_eq!(out.len(), 1, "le show est averti");
        assert!((editor.draft().expect("brouillon").gates.cruise - 1.8).abs() < 1e-6);
        assert!(!editor.is_dirty());
    }

    #[test]
    fn un_fichier_casse_dehors_ne_remplace_rien_et_dit_pourquoi() {
        let (dir, path) = dir_with_look();
        let mut editor = LookEditor::open(dir.path());
        editor.select(&id());
        std::fs::write(&path, "Look(").expect("fichier cassé");
        let later = SystemTime::now() + std::time::Duration::from_secs(5);
        std::fs::File::options()
            .write(true)
            .open(&path)
            .and_then(|f| f.set_modified(later))
            .expect("date");
        editor.poll_disk(1.0);
        assert!(matches!(editor.status, Status::Error(_)));
        assert_eq!(editor.take_outbox().len(), 0);
        assert!(
            (editor.draft().expect("brouillon").gates.cruise - 1.0).abs() < 1e-6,
            "brouillon intact"
        );
    }

    #[test]
    fn un_fichier_modifie_dehors_pendant_une_edition_demande_un_choix() {
        let (dir, path) = dir_with_look();
        let mut editor = LookEditor::open(dir.path());
        editor.select(&id());
        let mut mine = editor.draft().expect("brouillon").clone();
        mine.gates.ground_traffic = 0.1;
        editor.set_draft(mine);
        std::fs::write(&path, LOOK.replace("cruise: 1.0", "cruise: 1.3")).expect("édition externe");
        let later = SystemTime::now() + std::time::Duration::from_secs(5);
        std::fs::File::options()
            .write(true)
            .open(&path)
            .and_then(|f| f.set_modified(later))
            .expect("date");
        editor.poll_disk(1.0);
        assert!(editor.conflict().is_some());
        assert!(
            (editor.draft().expect("brouillon").gates.ground_traffic - 0.1).abs() < 1e-6,
            "brouillon gardé"
        );
        editor.take_disk();
        assert!((editor.draft().expect("brouillon").gates.cruise - 1.3).abs() < 1e-6);
        assert!(editor.conflict().is_none() && !editor.is_dirty());
    }

    #[test]
    fn garder_ma_version_prend_le_disque_pour_reference() {
        let (dir, path) = dir_with_look();
        let mut editor = LookEditor::open(dir.path());
        editor.select(&id());
        let mut mine = editor.draft().expect("brouillon").clone();
        mine.gates.ground_traffic = 0.1;
        editor.set_draft(mine);
        std::fs::write(&path, LOOK.replace("cruise: 1.0", "cruise: 1.3")).expect("édition externe");
        let later = SystemTime::now() + std::time::Duration::from_secs(5);
        std::fs::File::options()
            .write(true)
            .open(&path)
            .and_then(|f| f.set_modified(later))
            .expect("date");
        editor.poll_disk(1.0);
        editor.keep_mine();
        assert!(editor.conflict().is_none() && editor.is_dirty());
        // « Annuler les modifications » revient à ce qui est sur le disque, pas à la version d'avant l'édition externe.
        editor.revert();
        assert!((editor.draft().expect("brouillon").gates.cruise - 1.3).abs() < 1e-6);
    }

    #[test]
    fn abandonner_un_brouillon_rend_au_show_la_version_enregistree() {
        let (dir, _) = dir_with_look();
        std::fs::write(dir.path().join("autre.ron"), LOOK.replace("\"essai\"", "\"autre\"")).expect("second look");
        let mut editor = LookEditor::open(dir.path());
        editor.select(&id());
        let mut look = editor.draft().expect("brouillon").clone();
        look.gates.cruise = 1.7;
        editor.set_draft(look);
        assert_eq!(
            editor.take_outbox().len(),
            1,
            "le brouillon valide est parti vers le show"
        );
        // L'opérateur ouvre un autre look sans enregistrer : le show ne doit pas garder le brouillon abandonné.
        editor.select(&LookId::new("autre").expect("slug"));
        let out = editor.take_outbox();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].id, id());
        assert!(
            (out[0].gates.cruise - 1.0).abs() < 1e-6,
            "version enregistrée rendue au show"
        );
    }
}
