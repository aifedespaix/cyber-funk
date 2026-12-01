//! Banc du rejeu : un show « en direct » simulé (musique synthétique, monde qui prend des ordres et marque la fraîcheur,
//! guichet de flashs partagé qui s'ouvre au hasard), enregistré en mémoire comme le ferait le fil `cf-replay`.

#![allow(dead_code, reason = "chaque binaire de test n'utilise qu'une partie du banc")]

use std::sync::Arc;

use cf_control::Action;
use cf_show::director::{Order, ShowDirector, ShowEvent, ShowInput};
use cf_show::drop::DropTitles;
use cf_show::limiter::FlashGate;
use cf_show::load::LoadedShow;
use cf_show::replay::file::block_bytes;
use cf_show::replay::{
    Block, Fingerprint, FrameInput, InputRecorder, RecordStats, RecordingHeader, SegmentStart, ShowAudio, local_ms,
};
use cf_show::sim::SyntheticMusic;
use rand_core::{Rng, SeedableRng};
use rand_pcg::Pcg32;

/// Pas d'image.
pub const DT: f32 = 1.0 / 60.0;

/// L'en-tête d'un enregistrement de test.
pub fn header(seed: u64) -> RecordingHeader {
    RecordingHeader {
        version: cf_show::replay::FORMAT_VERSION,
        app_version: "test".to_owned(),
        started_utc: "2026-12-01T00:00:00Z".to_owned(),
        show_path: None,
        event_name: "test".to_owned(),
        event_hash: 0,
        assets_hash: 0,
        seed,
    }
}

/// Un show en direct, enregistré.
pub struct Live {
    pub director: ShowDirector<Pcg32>,
    pub recorder: InputRecorder,
    blocks: crossbeam_channel::Receiver<Block>,
    back: crossbeam_channel::Sender<Vec<u8>>,
    file: Vec<u8>,
    pub music: SyntheticMusic,
    world: Pcg32,
    gate: Arc<FlashGate>,
    pub now: f64,
    pub frames: u64,
    events: Vec<ShowEvent>,
    actions: Vec<Action>,
    show: LoadedShow,
    titles: DropTitles,
    seed: u64,
    /// Blocs à jeter au lieu de les écrire (simule un disque qui ne suit pas).
    pub drop_blocks: Vec<u32>,
}

impl Live {
    pub fn new(show: &LoadedShow, titles: DropTitles, seed: u64) -> Self {
        let (tx, blocks) = crossbeam_channel::bounded(64);
        let (back, back_rx) = crossbeam_channel::bounded(64);
        let mut recorder = InputRecorder::new(tx, back_rx, Arc::new(RecordStats::default()));
        recorder.segment(&SegmentStart::Open { slot: 0 });
        let gate = Arc::new(FlashGate::new());
        let mut director = ShowDirector::new(show, titles.clone(), seed).unwrap();
        director.link_flashes(&gate);
        Self {
            director,
            recorder,
            blocks,
            back,
            file: header(seed).to_bytes().unwrap(),
            music: SyntheticMusic::club(126.0, true),
            world: Pcg32::seed_from_u64(seed ^ 0xABCD),
            gate,
            now: 0.0,
            frames: 0,
            events: Vec::new(),
            actions: Vec::new(),
            show: show.clone(),
            titles,
            seed,
            drop_blocks: Vec::new(),
        }
    }

    /// Reset de l'opérateur : chef neuf au créneau `slot`, nouveau segment.
    pub fn reset(&mut self, slot: usize) {
        self.director = ShowDirector::new_at(&self.show, self.titles.clone(), self.seed, slot).unwrap();
        self.director.link_flashes(&self.gate);
        self.recorder.segment(&SegmentStart::Open { slot: slot as u16 });
    }

    /// Une image : `actions` reçues ; `hidden` données au chef sans être enregistrées (écart injecté).
    pub fn frame(&mut self, actions: &[Action], hidden: &[Action]) {
        self.now += f64::from(DT);
        let heard = self.music.frame(DT);
        let audio = ShowAudio::capture(&heard.audio);
        let seen = audio.apply_to(&heard.audio);
        let local = local_ms(80_000.0 + self.now);
        self.actions.clear();
        self.actions.extend_from_slice(actions);
        self.recorder.begin_frame(&FrameInput {
            dt: DT,
            now: self.now,
            local_ms: local,
            audio,
            real_drop: heard.real_drop,
            actions: &self.actions,
            tape: self.director.tape(),
        });
        self.actions.extend_from_slice(hidden);
        // Le budget de l'écran : ouvert une image sur quatre, au hasard (les autres effets prennent le reste).
        self.gate.set_open(self.world.next_u32().is_multiple_of(4));
        self.director.update(&ShowInput {
            dt: DT,
            now: self.now,
            local_time_s: f64::from(local) / 1000.0,
            audio: &seen,
            real_drop: heard.real_drop,
            actions: &self.actions,
        });
        self.events.clear();
        self.events.extend(self.director.drain_events());
        let fp = Fingerprint::of(self.director.state(), &self.events);
        self.recorder.end_frame(self.director.density_gate(), &fp);
        self.frames += 1;
        self.world_acts();
        self.collect();
    }

    /// Le monde, après le chef : prend des ordres, des déclencheurs, marque la fraîcheur, demande des ralentis.
    fn world_acts(&mut self) {
        let roll = self.world.next_u32() % 100;
        let d = &mut self.director;
        for order in Order::ALL {
            if self.world.next_u32().is_multiple_of(3) {
                d.take(order);
            }
        }
        if roll < 30 {
            d.take_trigger_where(|id| id.0.starts_with('s'));
        }
        if roll < 5 {
            d.freshness_mut().mark("shot:poursuite", self.now);
        }
        if roll == 7 {
            d.request_time_scale(0.3, 1.5);
        }
    }

    fn collect(&mut self) {
        while let Ok(Block { seq, payload }) = self.blocks.try_recv() {
            if !self.drop_blocks.contains(&seq) {
                self.file.extend_from_slice(&block_bytes(seq, &payload));
            }
            let _ = self.back.try_send(payload);
        }
    }

    /// Fin propre : les octets du fichier.
    pub fn finish(mut self) -> Vec<u8> {
        self.recorder.finish();
        self.collect();
        self.file
    }
}

/// Une action au hasard parmi celles qui touchent le chef (et quelques-unes qu'il ignore).
pub fn any_action(rng: &mut impl Rng) -> Action {
    use cf_control::{CueIndex, DjIndex, Layer, Level, MacroIndex, Switch, TitleId, TriggerId};
    let switch = |r: u32| [Switch::On, Switch::Off, Switch::Toggle][(r % 3) as usize];
    let level = |r: u32| {
        let v = (r % 1000) as f32 / 1000.0;
        if r.is_multiple_of(2) {
            Level::Set(v)
        } else {
            Level::Shift(v - 0.5)
        }
    };
    let r = rng.next_u32();
    match rng.next_u32() % 22 {
        0 => Action::Go,
        1 => Action::Back,
        2 => Action::GotoCue(CueIndex((r % 4) as u16)),
        3 => Action::Hold(switch(r)),
        4 => Action::NextDj,
        5 => Action::PrevDj,
        6 => Action::ArmDj(DjIndex((r % 2) as u16)),
        7 => Action::ForceDrop,
        8 => Action::SkipShot,
        9 => Action::ShowDj,
        10 => Action::Title(TitleId::new("carton-libre")),
        11 => Action::Trigger(TriggerId::new(if r.is_multiple_of(2) { "storm" } else { "convoy" })),
        12 => Action::RandomEvent,
        13 => Action::Ascension,
        14 => Action::Macro {
            index: MacroIndex((r % 8) as u8),
            value: level(r),
        },
        15 => Action::Master(level(r)),
        16 => Action::LayerFade {
            layer: [Layer::Background, Layer::World, Layer::Foreground, Layer::Overlay][(r % 4) as usize],
            value: level(r),
        },
        17 => Action::Blackout(switch(r)),
        18 => Action::SafeLook,
        19 => Action::FlashKill(switch(r)),
        20 => Action::Breathing(switch(r)),
        _ => Action::NudgePhase { beats: 0.25 },
    }
}

impl Live {
    /// Reprise après plantage : chef neuf depuis une sauvegarde, nouveau segment.
    pub fn resume(&mut self, save: &cf_show::persist::ShowSave) {
        self.director = ShowDirector::resume_from(&self.show, self.titles.clone(), save).unwrap();
        self.director.link_flashes(&self.gate);
        self.recorder.segment(&SegmentStart::Resume(Box::new(save.clone())));
    }
}
