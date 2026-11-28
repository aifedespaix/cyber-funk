//! Le formulaire d'un look : couches, palette, teinte, portes, effets, macros. Il écrit dans une copie du look ;
//! l'éditeur valide et décide ce qui part vers le projecteur.
//!
//! Les nombres se tapent comme on veut (une valeur hors plage n'est pas bloquée par le champ) : c'est la validation
//! de `cf-show` qui la refuse, avec le chemin du champ et la plage permise, affichés sous le champ en rouge.

mod gates;

use bevy_egui::egui;
use cf_show::model::{CustomTheme, DJ_PALETTES, HexColor, Look, PaletteRef, ParamPath, PresetTheme, Theme};
use cf_show::validate::Issue;

use super::vocab;

const RED: egui::Color32 = egui::Color32::LIGHT_RED;

/// Dessine tout le formulaire. `issues` : les problèmes du brouillon, rattachés à leur champ par leur chemin.
pub(crate) fn draw(ui: &mut egui::Ui, look: &mut Look, issues: &[Issue]) {
    let mut f = Form { ui, issues };
    f.identity(look);
    f.section("Couches", true, |f| f.layers(look));
    f.section("Palette et teinte", true, |f| f.palette(look));
    f.section("Portes : vol et cascades", false, |f| f.gates_flight(look));
    f.section("Portes : caméra", false, |f| f.gates_camera(look));
    f.section("Portes : trafic, astéroïdes, allure", false, |f| f.gates_world(look));
    f.section("Effets", true, |f| f.effects(look));
    f.section("Macros (potards)", false, |f| f.macros(look));
}

struct Form<'a> {
    ui: &'a mut egui::Ui,
    issues: &'a [Issue],
}

impl Form<'_> {
    fn section(&mut self, title: &str, open: bool, body: impl FnOnce(&mut Form<'_>)) {
        let flagged = self.issues.iter().any(|i| section_of(&i.path) == title);
        let text = if flagged {
            egui::RichText::new(format!("{title}  ⚠")).color(RED)
        } else {
            egui::RichText::new(title)
        };
        let issues = self.issues;
        egui::CollapsingHeader::new(text)
            .id_salt(title)
            .default_open(open || flagged)
            .show(self.ui, |ui| body(&mut Form { ui, issues }));
    }

    /// Le message du problème de ce champ, sous le champ.
    fn flag(&mut self, path: &str) {
        for issue in self.issues.iter().filter(|i| i.path == path) {
            self.ui.colored_label(RED, format!("⚠ {}", issue.message));
        }
    }

    fn row(&mut self, label: &str, path: &str, add: impl FnOnce(&mut egui::Ui)) {
        let bad = self.issues.iter().any(|i| i.path == path);
        self.ui.horizontal(|ui| {
            let text = if bad {
                egui::RichText::new(label).color(RED)
            } else {
                egui::RichText::new(label)
            };
            ui.add_sized([190.0, 20.0], egui::Label::new(text));
            add(ui);
        });
        self.flag(path);
    }

    /// Un nombre à glisser (ou à taper : la plage n'est pas imposée ici, c'est la validation qui juge).
    fn number(&mut self, label: &str, path: &str, value: &mut f32, range: std::ops::RangeInclusive<f32>) {
        let shown = range.clone();
        self.row(label, path, |ui| {
            ui.add(
                egui::Slider::new(value, shown)
                    .clamping(egui::SliderClamping::Never)
                    .max_decimals(3),
            );
        });
    }

    fn param(&mut self, label: &str, path: &str, value: &mut f32, param: ParamPath) {
        self.number(label, path, value, param.range());
    }

    fn int(&mut self, label: &str, path: &str, value: &mut u8, range: std::ops::RangeInclusive<u8>) {
        self.row(label, path, |ui| {
            ui.add(egui::DragValue::new(value).range(0..=u8::MAX).speed(0.2));
            ui.weak(format!("{} à {}", range.start(), range.end()));
        });
    }

    fn check(&mut self, label: &str, value: &mut bool) {
        self.ui.checkbox(value, label);
    }

    fn identity(&mut self, look: &mut Look) {
        self.row("Nom affiché", "name", |ui| {
            ui.add(egui::TextEdit::singleline(&mut look.name).desired_width(280.0));
        });
        self.ui
            .weak(format!("Identifiant : {} · monde : {}", look.id, look.world));
    }

    fn layers(&mut self, look: &mut Look) {
        let l = &mut look.layers;
        self.param(
            "Fond (ciel, planètes)",
            "layers.background",
            &mut l.background,
            ParamPath::LayerBackground,
        );
        self.param(
            "Monde (ville, voiture)",
            "layers.world",
            &mut l.world,
            ParamPath::LayerWorld,
        );
        self.param(
            "Avant-plan (logo du DJ)",
            "layers.foreground",
            &mut l.foreground,
            ParamPath::LayerForeground,
        );
        self.param(
            "Surcouche 2D (cartons)",
            "layers.overlay",
            &mut l.overlay,
            ParamPath::LayerOverlay,
        );
    }

    fn palette(&mut self, look: &mut Look) {
        #[derive(PartialEq, Clone, Copy)]
        enum Kind {
            Inherit,
            Dj,
            Preset,
            Custom,
        }
        let mut kind = match look.palette {
            PaletteRef::Inherit => Kind::Inherit,
            PaletteRef::Dj => Kind::Dj,
            PaletteRef::Preset(_) => Kind::Preset,
            PaletteRef::Custom(_) => Kind::Custom,
        };
        let before = kind;
        self.row("Origine de la palette", "palette", |ui| {
            for (k, label) in [
                (Kind::Inherit, "Inchangée"),
                (Kind::Dj, "Celle du DJ"),
                (Kind::Preset, "Thème livré"),
                (Kind::Custom, "Personnalisée"),
            ] {
                ui.selectable_value(&mut kind, k, label);
            }
        });
        if kind != before {
            look.palette = match kind {
                Kind::Inherit => PaletteRef::Inherit,
                Kind::Dj => PaletteRef::Dj,
                Kind::Preset => PaletteRef::Preset(PresetTheme::Velvet),
                Kind::Custom => vocab::starter_custom().map_or(PaletteRef::Inherit, PaletteRef::Custom),
            };
        }
        match &mut look.palette {
            PaletteRef::Preset(preset) => {
                self.row("Thème", "palette", |ui| {
                    egui::ComboBox::from_id_salt("look_preset")
                        .selected_text(vocab::preset_label(*preset))
                        .show_ui(ui, |ui| {
                            for (p, label) in vocab::PRESETS {
                                ui.selectable_value(preset, p, label);
                            }
                        });
                });
            }
            PaletteRef::Custom(custom) => self.custom_colors(custom),
            PaletteRef::Inherit | PaletteRef::Dj => {}
        }
        self.param(
            "Rotation de teinte (°)",
            "hue_shift_deg",
            &mut look.hue_shift_deg,
            ParamPath::HueShift,
        );
    }

    fn custom_colors(&mut self, custom: &mut CustomTheme) {
        self.ui.horizontal(|ui| {
            for (label, color) in [
                ("encre", &mut custom.ink),
                ("velours", &mut custom.velvet),
                ("cyan", &mut custom.cyan),
                ("braise", &mut custom.ember),
                ("glace", &mut custom.ice),
            ] {
                let mut rgb = vocab::rgb_of(color);
                if ui.color_edit_button_srgb(&mut rgb).on_hover_text(label).changed()
                    && let Ok(hex) = HexColor::new(format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]))
                {
                    *color = hex;
                }
            }
            egui::ComboBox::from_id_salt("look_from_dj_palette")
                .selected_text("Partir d'une palette…")
                .show_ui(ui, |ui| {
                    for palette in DJ_PALETTES {
                        if ui.selectable_label(false, palette.label).clicked()
                            && let Some(Theme::Custom(theme)) = palette.theme()
                        {
                            *custom = theme;
                        }
                    }
                });
        });
    }
}

/// Le titre de section d'un chemin de problème (`gates.cruise` ↦ portes…), pour marquer la section d'un ⚠.
fn section_of(path: &str) -> &'static str {
    let head = path.split(['.', '[']).next().unwrap_or("");
    match head {
        "layers" => "Couches",
        "palette" | "hue_shift_deg" => "Palette et teinte",
        "macros" => "Macros (potards)",
        "gates" => match path.trim_start_matches("gates.").split(['.', '[']).next().unwrap_or("") {
            "max_floor"
            | "flight_rate"
            | "flight_on_drop_only"
            | "tricks"
            | "ascension"
            | "stunt_gap_scale"
            | "stunt_tiers"
            | "stunt_kinds" => "Portes : vol et cascades",
            "shot_tiers" | "shot_block" | "cut_grid" | "salvo" => "Portes : caméra",
            "fx" => "Effets",
            _ => "Portes : trafic, astéroïdes, allure",
        },
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_probleme_marque_la_section_de_son_champ() {
        assert_eq!(section_of("gates.flight_rate"), "Portes : vol et cascades");
        assert_eq!(section_of("gates.cut_grid.calm"), "Portes : caméra");
        assert_eq!(section_of("gates.fx.flash"), "Effets");
        assert_eq!(section_of("gates.cruise"), "Portes : trafic, astéroïdes, allure");
        assert_eq!(section_of("layers.world"), "Couches");
        assert_eq!(section_of("hue_shift_deg"), "Palette et teinte");
        assert_eq!(section_of("macros[0].drives[1][2]"), "Macros (potards)");
    }
}
