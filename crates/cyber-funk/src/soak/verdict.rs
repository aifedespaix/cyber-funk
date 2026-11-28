//! Le verdict d'un CSV d'endurance (J9-01) : les deux critères de la fiche, calculés par un programme et non à l'œil.
//!
//! - **Mémoire plate après 15 minutes** : on compare la médiane du dernier quart des mesures à celle du premier quart
//!   (une fois les 15 minutes de chauffe passées). La mémoire « plate » tolère un bruit de 5 % de la base plus 16 Mo
//!   (allocateur, tampons de capture) ; au-delà, c'est une fuite. La pente (Mo par heure) est donnée pour information.
//! - **Aucune image de plus de 50 ms hors passation** : somme de `slow_steady`, les images lentes comptées quand aucune
//!   passation de DJ n'est en cours.
//!
//! Le CSV vient de `--soak`, le verdict de `--soak-report <fichier>` (code de sortie 1 si un critère échoue).

use std::fmt;

/// Chauffe avant laquelle les mesures de mémoire ne comptent pas (chargements, compilation des pipelines).
pub const WARMUP_S: f64 = 15.0 * 60.0;
/// Marge de bruit de la mémoire, en fraction de la base.
const MEMORY_NOISE_RATIO: f64 = 0.05;
/// Marge de bruit absolue de la mémoire, en Mo.
const MEMORY_NOISE_MB: f64 = 16.0;

/// Ce que dit un CSV d'endurance.
#[derive(Debug, Clone, PartialEq)]
pub struct Verdict {
    /// Durée couverte par les mesures, en secondes.
    pub duration_s: f64,
    /// Nombre de lignes de mesure.
    pub samples: usize,
    /// Mémoire médiane du premier quart des mesures après la chauffe (Mo), `None` si la mesure est trop courte.
    pub memory_start_mb: Option<f64>,
    /// Mémoire médiane du dernier quart (Mo).
    pub memory_end_mb: Option<f64>,
    /// Pente de la mémoire après la chauffe (Mo par heure).
    pub memory_slope_mb_per_h: Option<f64>,
    /// La mémoire est plate après la chauffe. `None` : mesure trop courte pour juger.
    pub memory_flat: Option<bool>,
    /// Images de plus de 50 ms hors passation.
    pub slow_outside_handover: u64,
    /// Images de plus de 50 ms pendant une passation (information).
    pub slow_in_handover: u64,
    /// La plus longue image mesurée hors passation, en ms.
    pub worst_outside_handover_ms: f64,
    /// Échantillons audio perdus pendant la mesure (compteur final).
    pub audio_dropped: u64,
}

impl Verdict {
    /// Tous les critères jugeables sont tenus. Une mesure trop courte pour juger la mémoire ne la fait pas échouer :
    /// le rapport le dit, et seule une vraie mesure de 6 h clôt le critère.
    #[must_use]
    pub fn passed(&self) -> bool {
        self.memory_flat != Some(false) && self.slow_outside_handover == 0
    }
}

impl fmt::Display for Verdict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "Mesure : {:.1} h, {} lignes", self.duration_s / 3600.0, self.samples)?;
        match (
            self.memory_start_mb,
            self.memory_end_mb,
            self.memory_slope_mb_per_h,
            self.memory_flat,
        ) {
            (Some(start), Some(end), Some(slope), Some(flat)) => writeln!(
                f,
                "Mémoire après 15 min : {start:.0} Mo -> {end:.0} Mo ({slope:+.1} Mo/h) : {}",
                if flat { "plate" } else { "EN CROISSANCE" }
            )?,
            _ => writeln!(
                f,
                "Mémoire : mesure trop courte pour juger (il faut plus de 15 min de chauffe + 8 lignes)"
            )?,
        }
        writeln!(
            f,
            "Images > 50 ms hors passation : {} (pire {:.1} ms) ; pendant une passation : {}",
            self.slow_outside_handover, self.worst_outside_handover_ms, self.slow_in_handover
        )?;
        writeln!(f, "Échantillons audio perdus : {}", self.audio_dropped)?;
        write!(f, "Verdict : {}", if self.passed() { "RÉUSSI" } else { "ÉCHEC" })
    }
}

/// Analyse le texte d'un CSV d'endurance.
///
/// # Errors
///
/// Une colonne attendue manque ou une ligne est illisible (message en clair, avec le numéro de ligne).
pub fn analyze(csv: &str) -> Result<Verdict, String> {
    let mut lines = csv.lines();
    let header = lines.next().ok_or("CSV vide")?;
    let columns: Vec<&str> = header.split(',').collect();
    let col = |name: &str| {
        columns
            .iter()
            .position(|c| *c == name)
            .ok_or_else(|| format!("colonne « {name} » absente de l'en-tête (CSV d'une version plus ancienne ?)"))
    };
    let (t, mem, slow, steady, worst, handover, dropped) = (
        col("t_s")?,
        col("mem_mb")?,
        col("slow_frames")?,
        col("slow_steady")?,
        col("worst_ms")?,
        col("in_handover")?,
        col("audio_dropped")?,
    );
    let mut rows = Vec::new();
    for (index, line) in lines.enumerate().filter(|(_, l)| !l.trim().is_empty()) {
        let cells: Vec<&str> = line.split(',').collect();
        let get = |i: usize| -> Result<f64, String> {
            cells
                .get(i)
                .and_then(|c| c.trim().parse::<f64>().ok())
                .ok_or_else(|| format!("ligne {} illisible : « {line} »", index + 2))
        };
        rows.push(Row {
            t: get(t)?,
            mem: get(mem)?,
            slow: get(slow)? as u64,
            steady: get(steady)? as u64,
            worst: get(worst)?,
            handover: get(handover)? > 0.0,
            dropped: get(dropped)? as u64,
        });
    }
    // Un test coupé avant sa première ligne n'a rien mesuré : « réussi » serait un faux positif.
    if rows.is_empty() {
        return Err("aucune ligne de mesure : le test d'endurance n'a rien enregistré".to_owned());
    }
    Ok(summarize(&rows))
}

#[derive(Debug, Clone, Copy)]
struct Row {
    t: f64,
    mem: f64,
    slow: u64,
    steady: u64,
    worst: f64,
    handover: bool,
    dropped: u64,
}

fn summarize(rows: &[Row]) -> Verdict {
    let settled: Vec<&Row> = rows.iter().filter(|r| r.t >= WARMUP_S).collect();
    let (start, end, slope, flat) = if settled.len() >= 8 {
        let quarter = settled.len() / 4;
        let start = median(settled[..quarter].iter().map(|r| r.mem));
        let end = median(settled[settled.len() - quarter..].iter().map(|r| r.mem));
        let allowed = start * MEMORY_NOISE_RATIO + MEMORY_NOISE_MB;
        (
            Some(start),
            Some(end),
            slope_per_hour(&settled),
            Some(end - start <= allowed),
        )
    } else {
        (None, None, None, None)
    };
    Verdict {
        duration_s: rows.last().map_or(0.0, |r| r.t),
        samples: rows.len(),
        memory_start_mb: start,
        memory_end_mb: end,
        memory_slope_mb_per_h: slope,
        memory_flat: flat,
        slow_outside_handover: rows.iter().map(|r| r.steady).sum(),
        slow_in_handover: rows.iter().map(|r| r.slow.saturating_sub(r.steady)).sum(),
        worst_outside_handover_ms: rows.iter().filter(|r| !r.handover).map(|r| r.worst).fold(0.0, f64::max),
        audio_dropped: rows.last().map_or(0, |r| r.dropped),
    }
}

fn median(values: impl Iterator<Item = f64>) -> f64 {
    let mut sorted: Vec<f64> = values.collect();
    sorted.sort_by(f64::total_cmp);
    sorted.get(sorted.len() / 2).copied().unwrap_or(0.0)
}

/// Pente de la droite des moindres carrés, en Mo par heure.
fn slope_per_hour(rows: &[&Row]) -> Option<f64> {
    let n = rows.len() as f64;
    let (mean_t, mean_m) = (
        rows.iter().map(|r| r.t).sum::<f64>() / n,
        rows.iter().map(|r| r.mem).sum::<f64>() / n,
    );
    let variance: f64 = rows.iter().map(|r| (r.t - mean_t).powi(2)).sum();
    if variance <= f64::EPSILON {
        return None;
    }
    let covariance: f64 = rows.iter().map(|r| (r.t - mean_t) * (r.mem - mean_m)).sum();
    Some(covariance / variance * 3600.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = "t_s,mem_mb,entities,frames,slow_frames,slow_steady,worst_ms,slot,cue,slot_seq,in_handover,audio_dropped,audio_latency_max_ms";

    /// Six heures de lignes toutes les 10 s, mémoire donnée par `mem(t)`, image lente donnée par `slow(t)`.
    fn csv(mem: impl Fn(f64) -> f64, slow: impl Fn(f64) -> (u64, u64)) -> String {
        let mut text = format!("{HEADER}\n");
        let mut t = 10.0;
        while t <= 6.0 * 3600.0 {
            let (all, steady) = slow(t);
            let line = format!("{t},{:.1},900,600,{all},{steady},12.0,0,0,0,0,0,3.0\n", mem(t));
            text.push_str(&line);
            t += 10.0;
        }
        text
    }

    #[test]
    fn six_heures_a_memoire_plate_et_sans_image_lente_reussissent() {
        let verdict = analyze(&csv(|t| 800.0 + (t / 97.0).sin() * 4.0, |_| (0, 0))).expect("CSV lisible");
        assert_eq!(verdict.memory_flat, Some(true), "{verdict}");
        assert!(verdict.passed(), "{verdict}");
        assert!(verdict.duration_s >= 6.0 * 3600.0 - 10.0);
    }

    #[test]
    fn une_fuite_de_memoire_fait_echouer() {
        // 50 Mo par heure : sur 5 h 45 de mesure utile, de quoi dépasser largement la marge de bruit.
        let verdict = analyze(&csv(|t| 800.0 + t / 3600.0 * 50.0, |_| (0, 0))).expect("CSV lisible");
        assert_eq!(verdict.memory_flat, Some(false), "{verdict}");
        assert!(!verdict.passed());
        assert!(
            verdict.memory_slope_mb_per_h.is_some_and(|s| (s - 50.0).abs() < 1.0),
            "{verdict}"
        );
    }

    #[test]
    fn la_croissance_pendant_la_chauffe_ne_compte_pas() {
        let verdict =
            analyze(&csv(|t| if t < WARMUP_S { 300.0 + t } else { 1200.0 }, |_| (0, 0))).expect("CSV lisible");
        assert_eq!(verdict.memory_flat, Some(true), "{verdict}");
    }

    #[test]
    fn une_image_lente_hors_passation_fait_echouer_mais_pas_pendant_une_passation() {
        let during_handover = analyze(&csv(
            |_| 800.0,
            |t| if (t - 7200.0).abs() < 1.0 { (2, 0) } else { (0, 0) },
        ))
        .expect("CSV lisible");
        assert_eq!(
            (during_handover.slow_in_handover, during_handover.slow_outside_handover),
            (2, 0)
        );
        assert!(during_handover.passed());
        let steady = analyze(&csv(
            |_| 800.0,
            |t| if (t - 7200.0).abs() < 1.0 { (1, 1) } else { (0, 0) },
        ))
        .expect("CSV lisible");
        assert_eq!(steady.slow_outside_handover, 1);
        assert!(!steady.passed());
    }

    #[test]
    fn une_mesure_courte_ne_juge_pas_la_memoire() {
        let verdict = analyze(&format!("{HEADER}\n10,800,1,1,0,0,5,0,0,0,0,0,1\n")).expect("CSV lisible");
        assert_eq!(verdict.memory_flat, None);
        assert!(verdict.passed());
        assert!(verdict.to_string().contains("trop courte"));
    }

    #[test]
    fn un_csv_d_une_ancienne_version_ou_abime_est_refuse_clairement() {
        let old = analyze("t_s,mem_mb,entities,frames,slow_frames,worst_ms,slot,cue,slot_seq\n10,800,1,1,0,5,0,0,0\n");
        assert!(old.expect_err("colonnes manquantes").contains("slow_steady"));
        let broken = analyze(&format!("{HEADER}\n10,abc,1,1,0,0,5,0,0,0,0,0,1\n"));
        assert!(broken.expect_err("ligne illisible").contains("ligne 2"));
        assert!(analyze("").is_err());
        let empty = analyze(&format!("{HEADER}\n"));
        assert!(empty.expect_err("aucune mesure").contains("aucune ligne"));
    }
}
