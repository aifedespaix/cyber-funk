//! Enregistrement des entrées du show (en-tête, plugin) et rejeu d'une session (`--replay`).
//!
//! ```text
//! show normal  : <session>/inputs.cfrec ◀─ InputRecordPlugin (graine, chemin et empreintes du show dans l'en-tête)
//! --replay S   : inputs.cfrec ─▶ même show (vérifié par empreinte) ─▶ cf_show::replay::replay ─▶ rapport, code 0/1/2
//! --replay S --replay-render : l'application complète, le chef piloté par l'enregistrement (ReplayDrivePlugin)
//! ```

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context as _, bail};
use cf_runtime::ShowPlugin;
use cf_runtime::show::InputRecordPlugin;
use cf_show::replay::{FILE_NAME, FORMAT_VERSION, Outcome, Recording, RecordingHeader, ReplayReport, fnv64};
use cf_show::sim::format_time;
use rand_pcg::Pcg32;

use crate::cli::Cli;

/// Empreinte du texte du show.
fn event_hash(show: &Path) -> u64 {
    std::fs::read(show).map_or(0, |bytes| fnv64(&bytes))
}

/// Empreinte des looks (`looks/*.ron`, triés par nom) et des cartons-titres : ce qui, avec le show, fait le spectacle.
fn assets_hash(assets: &Path) -> u64 {
    let mut files: Vec<PathBuf> = std::fs::read_dir(assets.join("looks")).map_or_else(
        |_| Vec::new(),
        |dir| dir.filter_map(Result::ok).map(|e| e.path()).collect(),
    );
    files.retain(|p| p.extension().is_some_and(|e| e == "ron"));
    files.sort();
    files.push(assets.join("titles/drop-titles.ron"));
    let mut all = Vec::new();
    for file in files {
        all.extend_from_slice(file.file_name().map_or(&b""[..], |n| n.as_encoded_bytes()));
        all.extend(std::fs::read(&file).unwrap_or_default());
    }
    fnv64(&all)
}

/// Le plugin d'enregistrement d'une session de show, ou rien (pas de show, `--no-record`, pas de journal de session,
/// auto-test, rejeu).
pub fn record_plugin(
    cli: &Cli,
    show: &ShowPlugin,
    session: Option<&cf_debuglog::Recorder>,
) -> Option<InputRecordPlugin> {
    if cli.no_record || cli.self_check || cli.replay.is_some() {
        return None;
    }
    let loaded = show.show.as_ref()?;
    let session = session?;
    let path = cli.show.as_deref();
    Some(InputRecordPlugin {
        path: session.dir().join(FILE_NAME),
        header: RecordingHeader {
            version: FORMAT_VERSION,
            app_version: env!("CARGO_PKG_VERSION").to_owned(),
            started_utc: cf_debuglog::iso_utc(cf_debuglog::epoch_ms()),
            show_path: path.map(|p| p.display().to_string()),
            event_name: loaded.event().settings.name.clone(),
            event_hash: path.map_or(0, event_hash),
            assets_hash: assets_hash(&cli.assets_dir),
            seed: show.seed,
        },
    })
}

/// Le fichier d'un argument `--replay` : un dossier de session (son `inputs.cfrec`) ou le fichier lui-même.
fn resolve(path: &Path) -> PathBuf {
    if path.is_dir() {
        path.join(FILE_NAME)
    } else {
        path.to_path_buf()
    }
}

/// Ouvre l'enregistrement et prépare `cli.show` : le show de l'en-tête, sauf si `--show` est donné. Refuse un show
/// dont le texte a changé depuis l'enregistrement (le rejeu ne prouverait rien) ; prévient si les looks ont changé.
///
/// # Errors
///
/// Enregistrement illisible ou d'une version future, show introuvable ou modifié.
pub fn prepare(cli: &mut Cli) -> anyhow::Result<Recording> {
    let Some(arg) = &cli.replay else {
        bail!("--replay manquant")
    };
    let file = resolve(arg);
    let recording = Recording::open(&file).with_context(|| format!("enregistrement {}", file.display()))?;
    let header = &recording.header;
    if cli.show.is_none() {
        cli.show = header.show_path.as_ref().map(PathBuf::from);
    }
    let Some(show) = cli.show.clone() else {
        bail!("l'enregistrement ne nomme pas de show : le donner avec --show");
    };
    let found = event_hash(&show);
    if found != header.event_hash {
        bail!(
            "le show {} a changé depuis l'enregistrement (empreinte {:016x}, enregistrée {:016x}) : rejouer avec le \
             fichier d'origine (--show)",
            show.display(),
            found,
            header.event_hash
        );
    }
    if assets_hash(&cli.assets_dir) != header.assets_hash {
        tracing::warn!("les looks ou les titres ont changé depuis l'enregistrement : un écart est probable");
    }
    Ok(recording)
}

/// `--replay` sans rendu : rejoue, écrit le rapport, rend le code de sortie.
///
/// # Errors
///
/// Enregistrement ou show illisible.
pub fn run_logic(cli: &mut Cli) -> anyhow::Result<ExitCode> {
    let recording = prepare(cli)?;
    let plugin = crate::show_setup::show_plugin(cli)?;
    let Some(show) = plugin.show else {
        bail!("aucun show à rejouer")
    };
    let started = std::time::Instant::now();
    let report = cf_show::replay::replay::<Pcg32>(&recording, show, plugin.titles);
    let elapsed = started.elapsed().as_secs_f64();
    let mut out = std::io::stdout().lock();
    write_report(&mut out, &recording, &report, elapsed)?;
    Ok(if !report.identical() {
        ExitCode::from(1)
    } else if report.segments.iter().all(|s| s.replayed == 0) {
        ExitCode::from(2)
    } else {
        ExitCode::SUCCESS
    })
}

/// Le rapport lisible.
fn write_report(
    out: &mut impl std::io::Write,
    recording: &Recording,
    report: &ReplayReport,
    elapsed_s: f64,
) -> std::io::Result<()> {
    let h = &recording.header;
    writeln!(
        out,
        "Rejeu de « {} » (show {}, graine {}, enregistré par cyber-funk {} le {})",
        h.event_name,
        h.show_path.as_deref().unwrap_or("?"),
        h.seed,
        h.app_version,
        h.started_utc
    )?;
    writeln!(
        out,
        "{} images, {:.1} Mo, {} ; rejoué en {elapsed_s:.1} s",
        report.frames,
        recording.len_bytes() as f64 / 1e6,
        if report.complete {
            "fermé proprement"
        } else {
            "non fermé (plantage ou fin coupée)"
        }
    )?;
    for (i, segment) in report.segments.iter().enumerate() {
        let (from, to) = segment.span_s;
        let span = if from.is_nan() {
            "aucune image".to_owned()
        } else {
            format!("{} → {}", format_time(from), format_time(to))
        };
        let verdict = match &segment.outcome {
            Outcome::Identical => "identique".to_owned(),
            Outcome::Diverged(_) => "ÉCART".to_owned(),
            Outcome::NotReplayable(why) => format!("non rejouable : {why}"),
        };
        writeln!(
            out,
            "  segment {i} ({:?}) : {span}, {}/{} images rejouées — {verdict}",
            segment.start_label(),
            segment.replayed,
            segment.frames
        )?;
        if let Some(gap) = &segment.gap {
            writeln!(out, "    interrompu : {gap:?}")?;
        }
    }
    match report.first_divergence() {
        None => writeln!(
            out,
            "Trace identique : le chef du spectacle refait exactement la même chose."
        )?,
        Some(d) => {
            writeln!(
                out,
                "PREMIER ÉCART : image {} (image {} du segment), sim {} ({:.3} s)",
                d.global_frame,
                d.frame,
                format_time(d.now),
                d.now
            )?;
            writeln!(out, "  champs : {}", d.fields.join(", "))?;
            for line in d.detail.lines() {
                writeln!(out, "  {line}")?;
            }
        }
    }
    Ok(())
}

/// Libellé court d'un début de segment.
trait StartLabel {
    fn start_label(&self) -> String;
}

impl StartLabel for cf_show::replay::SegmentReport {
    fn start_label(&self) -> String {
        match &self.start {
            cf_show::replay::SegmentStart::Open { slot } => format!("ouverture, créneau {slot}"),
            cf_show::replay::SegmentStart::Resume(save) => format!("reprise, créneau {} cue {}", save.slot, save.cue),
            cf_show::replay::SegmentStart::Reloaded => "looks rechargés".to_owned(),
            cf_show::replay::SegmentStart::AfterGap => "après un trou".to_owned(),
        }
    }
}
