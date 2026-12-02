//! Les fils et les crochets de l'enregistreur : le chien de garde des images, le crochet de panique, le fil
//! d'écriture et le ménage des anciennes sessions.

use std::fs::{self, File};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use crossbeam_channel::{Receiver, Sender};
use serde_json::{Map, Value, json};
use crate::buffer::{LogBuffer, LogLine};
use crate::time::{compact_utc, epoch_ms, iso_utc};

impl Recorder {
    /// Surveille les images : un gel est journalisé (et, sous superviseur, le processus est abandonné pour être relancé).
    pub(super) fn watchdog_loop(&self, options: &StartOptions) {
        let s = &self.shared;
        let mut stalled_since: Option<u64> = None;
        while !s.stop.load(Ordering::Relaxed) {
            thread::sleep(Duration::from_millis(WATCHDOG_TICK_MS));
            let last = s.last_frame_up.load(Ordering::Relaxed);
            if last == 0 {
                continue; // Chargement : aucune image encore.
            }
            let gap = self.uptime_ms().saturating_sub(last - 1);
            match (gap >= options.stall_ms, stalled_since) {
                (true, None) => {
                    stalled_since = Some(last);
                    s.stalls.fetch_add(1, Ordering::Relaxed);
                    self.point(
                        Level::Error,
                        "watchdog.stall",
                        None,
                        Some("la boucle principale ne produit plus d'image"),
                        json!({ "gap_ms": gap, "last_frame": s.frame.load(Ordering::Relaxed) }),
                    );
                    self.flush(Duration::from_millis(200));
                }
                (true, Some(_)) => {
                    if options.restart_after_ms.is_some_and(|limit| gap >= limit) {
                        self.point(Level::Error, "watchdog.restart", None, None, json!({ "gap_ms": gap }));
                        self.flush(Duration::from_millis(500));
                        // Pas de relance d'ici : le processus gelé tient encore la carte son, le GPU et le plein
                        // écran. Il meurt (le système libère tout), et c'est le superviseur qui relance.
                        std::process::exit(STALL_EXIT_CODE);
                    }
                }
                (false, Some(since)) => {
                    stalled_since = None;
                    let ms = self.uptime_ms().saturating_sub(since.saturating_sub(1));
                    self.point(
                        Level::Warn,
                        "watchdog.recovered",
                        None,
                        None,
                        json!({ "stalled_ms": ms }),
                    );
                }
                (false, None) => {}
            }
        }
    }

    /// Consigne chaque panique (message, lieu, fil, trace) et vide la file avant que le processus ne tombe.
    pub(super) fn install_panic_hook(&self) {
        let recorder = self.clone();
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let location = info.location().map(|l| format!("{}:{}", l.file(), l.line()));
            let message = info
                .payload()
                .downcast_ref::<&str>()
                .map(|s| (*s).to_owned())
                .or_else(|| info.payload().downcast_ref::<String>().cloned())
                .unwrap_or_default();
            let mut backtrace = std::backtrace::Backtrace::force_capture().to_string();
            backtrace.truncate(MAX_BACKTRACE);
            recorder.point(
                Level::Error,
                "panic",
                location.as_deref(),
                Some(&message),
                json!({ "thread": thread::current().name().unwrap_or("?"), "backtrace": backtrace }),
            );
            recorder.flush(Duration::from_millis(500));
            previous(info);
        }));
    }
}

pub(super) fn write_loop(rx: &Receiver<Msg>, mut events: File, dir: &Path) {
    loop {
        match rx.recv() {
            Ok(Msg::Line(mut line)) => {
                line.push('\n');
                // Pas de tampon : chaque ligne part au système tout de suite, elle survit donc à un plantage.
                let _ = events.write_all(line.as_bytes());
            }
            Ok(Msg::Heartbeat(text)) => {
                let tmp = dir.join("heartbeat.json.tmp");
                if fs::write(&tmp, text).is_ok() {
                    let _ = fs::rename(&tmp, dir.join("heartbeat.json"));
                }
            }
            Ok(Msg::Flush(ack)) => {
                let _ = ack.send(());
            }
            Ok(Msg::Close) | Err(_) => break,
        }
    }
}

pub(super) fn write_json(path: &Path, value: &Value) {
    let _ = fs::write(path, serde_json::to_string_pretty(value).unwrap_or_default());
}

pub(super) fn prune_old_sessions(root: &Path) {
    let Ok(entries) = fs::read_dir(root) else { return };
    let mut sessions: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.is_dir()
                && p.file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with("session-"))
        })
        .collect();
    sessions.sort();
    let excess = sessions.len().saturating_sub(KEEP_SESSIONS - 1);
    for old in sessions.into_iter().take(excess) {
        let _ = fs::remove_dir_all(old);
    }
}
