//! La mise en forme d'une ligne du journal (`seq`, horloges, niveau, phase, nom, référence, libellé, détails) et
//! son envoi au fil d'écriture, sans jamais bloquer l'appelant.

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
    #[allow(clippy::too_many_arguments)] // Les champs d'une ligne du journal, rassemblés en un seul endroit.
    pub(super) fn emit(
        &self,
        level: Level,
        phase: Phase,
        ev: &str,
        sid: Option<u64>,
        reference: Option<&str>,
        label: Option<&str>,
        data: Value,
    ) {
        let s = &self.shared;
        s.records.fetch_add(1, Ordering::Relaxed);
        match level {
            Level::Warn => {
                s.warns.fetch_add(1, Ordering::Relaxed);
            }
            Level::Error => {
                s.errors.fetch_add(1, Ordering::Relaxed);
            }
            Level::Debug | Level::Info => {}
        }
        let seq = s.seq.fetch_add(1, Ordering::Relaxed) + 1;
        let up = self.uptime_ms();
        let frame = s.frame.load(Ordering::Relaxed);
        // Tous les faits (ponctuels ou qui durent, dont ceux de la couche `tracing`) passent ici : le tampon de
        // l'interface opérateur voit donc exactement ce que voit `events.jsonl`.
        s.log.push(LogLine {
            seq,
            uptime_ms: up,
            frame,
            level,
            ev: ev.to_owned(),
            label: label.unwrap_or_default().to_owned(),
        });
        let mut line = Map::new();
        line.insert("seq".into(), json!(seq));
        line.insert("wall".into(), json!(iso_utc(epoch_ms())));
        line.insert("up".into(), json!(up));
        line.insert("sim".into(), json!(s.sim_ms.load(Ordering::Relaxed)));
        line.insert("frame".into(), json!(frame));
        line.insert("lvl".into(), json!(level.as_str()));
        line.insert("ph".into(), json!(phase.as_str()));
        line.insert("ev".into(), json!(ev));
        if let Some(sid) = sid {
            line.insert("sid".into(), json!(sid));
        }
        if let Some(reference) = reference {
            line.insert("ref".into(), json!(reference));
        }
        if let Some(label) = label {
            line.insert("label".into(), json!(label));
        }
        if !data.is_null() {
            line.insert("d".into(), data);
        }
        let _ = s.tx.send(Msg::Line(Value::Object(line).to_string()));
    }
}
