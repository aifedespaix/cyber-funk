//! Le retour des diagnostics vers le runtime ([`FrameFeedback`]) : voyant de santé et battement de cœur du journal lisent
//! la cadence des images et le coût du verrou final sans dépendre du rendu.

use bevy::prelude::*;
use cf_runtime::feedback::{FrameFeedback, LockPassCosts, PassCost};

use super::snapshot::DiagnosticsSnapshot;
use crate::{postfx::CEILING_PASS_LABEL, postfx::MEASURE_IN_PASS_LABEL, postfx::MEASURE_PASS_LABEL};

/// Coût de la passe dont le dernier segment du chemin est `label`.
fn pass(snapshot: &DiagnosticsSnapshot, label: &str) -> Option<PassCost> {
    snapshot
        .passes
        .iter()
        .find(|p| p.name.rsplit('/').next() == Some(label))
        .map(|p| PassCost {
            cpu_ms: p.cpu_ms,
            gpu_ms: p.gpu_ms,
        })
}

/// Recopie de l'instantané ce que lit le runtime. `CfSet::Present`, après `collect_snapshot` ; seul écrivain.
pub(super) fn publish_frame_feedback(snapshot: Res<DiagnosticsSnapshot>, mut feedback: ResMut<FrameFeedback>) {
    let next = FrameFeedback {
        frame_samples: snapshot.frame_samples,
        fps: snapshot.fps,
        frame_p99_ms: snapshot.frame_p99_ms,
        gpu_total_ms: snapshot.gpu_total_ms,
        lock_passes: LockPassCosts {
            ceiling: pass(&snapshot, CEILING_PASS_LABEL),
            measure_in: pass(&snapshot, MEASURE_IN_PASS_LABEL),
            measure: pass(&snapshot, MEASURE_PASS_LABEL),
        },
    };
    if *feedback != next {
        *feedback = next;
    }
}
