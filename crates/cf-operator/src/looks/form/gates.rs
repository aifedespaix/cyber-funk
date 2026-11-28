//! Les portes, les effets et les macros du formulaire : les sections qui suivent l'identité, les couches et la
//! palette (`super`), découpées pour garder chaque fichier sous 400 lignes.

use bevy_egui::egui;
use cf_show::model::look::MAX_CUT_BEATS;
use cf_show::model::{EventName, Look, Macro, MacroDrive, ParamPath, ShotId, ShotTier, StuntKind, StuntTier};

use super::super::vocab;
use super::Form;

impl Form<'_> {
    pub(super) fn gates_flight(&mut self, look: &mut Look) {
        let g = &mut look.gates;
        self.int(
            "Étage de vol le plus haut",
            "gates.max_floor",
            &mut g.max_floor,
            0..=cf_show::model::look::MAX_FLOOR,
        );
        self.param(
            "Fréquence des envols",
            "gates.flight_rate",
            &mut g.flight_rate,
            ParamPath::FlightRate,
        );
        self.check("Envols seulement sur un drop", &mut g.flight_on_drop_only);
        self.check("Figures en vol (tonneaux, saltos)", &mut g.tricks);
        self.check("Ascension permise", &mut g.ascension);
        self.param(
            "Attente entre cascades (×)",
            "gates.stunt_gap_scale",
            &mut g.stunt_gap_scale,
            ParamPath::StuntGapScale,
        );
        self.set::<StuntTier>(
            "Rangs de cascades",
            "gates.stunt_tiers",
            &mut g.stunt_tiers,
            vocab::STUNT_TIERS.iter().copied(),
        );
        self.set::<StuntKind>(
            "Cascades permises",
            "gates.stunt_kinds",
            &mut g.stunt_kinds,
            vocab::STUNT_KINDS.iter().copied(),
        );
    }

    pub(super) fn gates_camera(&mut self, look: &mut Look) {
        let g = &mut look.gates;
        self.set::<ShotTier>(
            "Rangs de plans",
            "gates.shot_tiers",
            &mut g.shot_tiers,
            vocab::SHOT_TIERS.iter().copied(),
        );
        self.set::<ShotId>(
            "Plans interdits",
            "gates.shot_block",
            &mut g.shot_block,
            crate::tabs::debug::shot_names::shot_ids(),
        );
        self.ui.label("Temps musicaux entre deux coupes :");
        self.int(
            "  calme",
            "gates.cut_grid.calm",
            &mut g.cut_grid.calm,
            1..=MAX_CUT_BEATS,
        );
        self.int(
            "  groove",
            "gates.cut_grid.groove",
            &mut g.cut_grid.groove,
            1..=MAX_CUT_BEATS,
        );
        self.int("  pic", "gates.cut_grid.peak", &mut g.cut_grid.peak, 1..=MAX_CUT_BEATS);
        self.check("Salves de coupes sur les drops", &mut g.salvo);
    }

    pub(super) fn gates_world(&mut self, look: &mut Look) {
        let g = &mut look.gates;
        self.set::<EventName>(
            "Événements du trafic",
            "gates.events",
            &mut g.events,
            vocab::EVENTS.iter().copied(),
        );
        self.param(
            "Fréquence des événements",
            "gates.event_rate",
            &mut g.event_rate,
            ParamPath::EventRate,
        );
        self.param(
            "Astéroïdes par minute",
            "gates.meteor_rate",
            &mut g.meteor_rate,
            ParamPath::MeteorRate,
        );
        self.check("Pluies d'astéroïdes", &mut g.meteor_shower);
        self.param("Allure (×)", "gates.cruise", &mut g.cruise, ParamPath::Cruise);
        self.param(
            "Trafic au sol",
            "gates.ground_traffic",
            &mut g.ground_traffic,
            ParamPath::GroundTraffic,
        );
    }

    pub(super) fn effects(&mut self, look: &mut Look) {
        let fx = &mut look.gates.fx;
        self.param(
            "Décalage RVB",
            "gates.fx.rgb_split",
            &mut fx.rgb_split,
            ParamPath::FxRgbSplit,
        );
        self.param("Flashs (demande)", "gates.fx.flash", &mut fx.flash, ParamPath::FxFlash);
        self.ui
            .weak("Le limiteur photosensible plafonne les flashs quoi qu'on demande ici (WCAG 2.3.1).");
        self.param(
            "Pulsation de la ville",
            "gates.fx.city_pulse",
            &mut fx.city_pulse,
            ParamPath::FxCityPulse,
        );
    }

    /// Une liste blanche : une case par valeur connue, plus celles du fichier qui ne sont pas au vocabulaire.
    fn set<T: vocab::Slug>(
        &mut self,
        label: &str,
        path: &str,
        list: &mut Vec<T>,
        known: impl Iterator<Item = &'static str>,
    ) {
        let mut names: Vec<String> = known.map(str::to_owned).collect();
        for item in list.iter() {
            if !names.iter().any(|n| n == item.slug()) {
                names.push(item.slug().to_owned());
            }
        }
        let id = self.ui.id().with(path);
        egui::CollapsingHeader::new(format!("{label} ({})", list.len()))
            .id_salt(id)
            .show(self.ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for name in &names {
                        let mut on = list.iter().any(|i| i.slug() == name);
                        if ui.checkbox(&mut on, name).changed() {
                            if on {
                                if let Some(item) = T::from_slug(name) {
                                    list.push(item);
                                }
                            } else {
                                list.retain(|i| i.slug() != name);
                            }
                        }
                    }
                });
            });
        self.flag(path);
    }

    pub(super) fn macros(&mut self, look: &mut Look) {
        let mut remove = None;
        for (i, m) in look.macros.iter_mut().enumerate() {
            let path = format!("macros[{i}]");
            self.ui.group(|ui| {
                let mut form = Form {
                    ui,
                    issues: self.issues,
                };
                form.row("Nom du potard", &format!("{path}.name"), |ui| {
                    ui.add(egui::TextEdit::singleline(&mut m.name).desired_width(160.0));
                    if ui.small_button("✕ Retirer la macro").clicked() {
                        remove = Some(i);
                    }
                });
                form.drives(m, &path);
            });
        }
        if let Some(i) = remove {
            look.macros.remove(i);
        }
        if look.macros.len() < cf_show::model::params::MAX_MACROS && self.ui.button("+ Macro").clicked() {
            look.macros.push(Macro {
                name: format!("Potard {}", look.macros.len() + 1),
                drives: vec![MacroDrive {
                    param: ParamPath::Cruise,
                    at_zero: 0.9,
                    at_one: 1.2,
                }],
            });
        }
        self.flag("macros");
    }

    fn drives(&mut self, m: &mut Macro, path: &str) {
        let mut remove = None;
        for (j, drive) in m.drives.iter_mut().enumerate() {
            self.ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt(format!("{path}.drive{j}"))
                    .selected_text(drive.param.as_str())
                    .show_ui(ui, |ui| {
                        for p in ParamPath::ALL {
                            if ui.selectable_label(drive.param == p, p.as_str()).clicked() {
                                drive.param = p;
                                // Une valeur d'une autre plage serait refusée : on repart de la plage du paramètre.
                                drive.at_zero = *p.range().start();
                                drive.at_one = *p.range().end();
                            }
                        }
                    });
                ui.label("à 0 :");
                ui.add(egui::DragValue::new(&mut drive.at_zero).speed(0.01));
                ui.label("à 1 :");
                ui.add(egui::DragValue::new(&mut drive.at_one).speed(0.01));
                if ui.small_button("✕").on_hover_text("Retirer ce paramètre").clicked() {
                    remove = Some(j);
                }
            });
            self.flag(&format!("{path}.drives[{j}][1]"));
            self.flag(&format!("{path}.drives[{j}][2]"));
        }
        if let Some(j) = remove {
            m.drives.remove(j);
        }
        let unused = ParamPath::ALL
            .into_iter()
            .find(|p| m.drives.iter().all(|d| d.param != *p));
        if m.drives.len() < cf_show::model::params::MAX_DRIVES
            && let Some(param) = unused
            && self.ui.small_button("+ Paramètre").clicked()
        {
            m.drives.push(MacroDrive {
                param,
                at_zero: *param.range().start(),
                at_one: *param.range().end(),
            });
        }
        self.flag(&format!("{path}.drives"));
    }
}
