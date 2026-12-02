//! Visite en drone : un drone rattrape la voiture, la caméra le suit… puis **devient** le drone. Il fait le tour de la voiture,
//! entre par une vitre, se promène dans l'habitacle pendant que la voiture roule, ressort par l'autre vitre (ou la même),
//! puis s'éloigne en regardant la voiture, à la façon d'un drone de tournage. Le tirage change l'ordre des regards dans
//! l'habitacle, les côtés d'entrée et de sortie, le sens et l'ampleur de l'orbite et la vue finale.
//!
//! # Une trajectoire analytique
//!
//! Tout est une fonction du temps, dans le repère de la voiture ([`Plan::position`], [`Plan::orientation`]) : aucune
//! simulation, donc aucune dérive, et la trajectoire se teste telle quelle (continuité, drone dans l'habitacle…). Six temps :
//!
//! 1. **arrivée** : le drone arrive de loin derrière, plus vite que la voiture, et freine sur le départ de l'orbite ;
//! 2. **orbite** autour de la voiture, regard sur elle, de quoi finir pile à la vitre d'entrée ;
//! 3. **entrée** par la vitre, en courbe (Hermite) : la tangente de l'orbite devient celle du passage ;
//! 4. **habitacle** : quatre regards (tableau de bord, pare-brise, vitres, banquette) enchaînés par des fondus entre
//!    orientations ;
//! 5. **sortie** par une vitre, puis le regard revient sur la voiture ;
//! 6. **vue de drone** : devant la voiture, tourné vers l'arrière (« vers le derrière »), ou derrière elle, en poursuite, au
//!    gré d'une dérive lente de drone.
//!
//! # La caméra
//!
//! L'événement publie la pose de la caméra ([`TrafficEvent::pov`]) et le plan `drone-pov` du réalisateur la prend telle quelle.
//! Pendant les premières secondes, la caméra **suit** le drone par l'arrière ; elle glisse ensuite dans le drone (`w` de 0 à
//! 1 entre `CHASE_FROM` et `CHASE_TO`). Une fois dedans, le corps du drone disparaît (il serait collé à l'objectif).
//!
//! # Règles tenues
//!
//! - aucun véhicule de la flotte ni entité : le drone est fait de points lumineux, le projecteur sous lui est un faisceau
//!   publié dans la scène ;
//! - aucune variation de luminance brusque : les points du drone ont un éclat quasi constant (règle 7).

use bevy::color::LinearRgba;
use bevy::math::{DVec3, Quat, Vec3};
use cf_render::SceneColor;

use crate::traffic::event::{EventCtx, PovView, TrafficEvent};

mod aim;
mod plan;

use crate::traffic::events::common::{pin, smooth};
use plan::{CHASE_BACK_M, CHASE_FROM, CHASE_TO, Plan, look};

#[derive(Debug)]
pub(crate) struct DroneTourEvent {
    age: f32,
    plan: Plan,
    view: Option<PovView>,
    previous: Option<DVec3>,
    ice: LinearRgba,
    tint: LinearRgba,
    alarm: LinearRgba,
}

impl DroneTourEvent {
    pub(crate) fn new(ctx: &mut EventCtx<'_>) -> Self {
        let plan = Plan::roll(ctx);
        Self {
            age: 0.0,
            plan,
            view: None,
            previous: None,
            ice: ctx.frame.named(SceneColor::Ice),
            tint: ctx.frame.named(SceneColor::Mint),
            alarm: ctx.frame.named(SceneColor::Alarm),
        }
    }

    /// Le corps du drone : un cœur blanc, quatre hélices teintées, un feu rouge à l'arrière. Des points lumineux, `fade` de
    /// 0 à 1.
    fn body(&self, ctx: &mut EventCtx<'_>, at: DVec3, q: Quat, fade: f32) {
        if fade < 0.02 {
            return;
        }
        let right = q * Vec3::X;
        let forward = q * Vec3::NEG_Z;
        let flat = |v: Vec3| Vec3::new(v.x, 0.0, v.z).normalize_or_zero();
        let (r, f) = (flat(right), flat(forward));
        ctx.glints.add(at, 0.9, self.ice, 2.4 * fade);
        for (i, (sx, sz)) in [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)]
            .into_iter()
            .enumerate()
        {
            let offset = (r * sx + f * sz) * 0.55;
            let shimmer = 0.85 + 0.15 * (self.age * 11.0 + i as f32 * 1.7).sin();
            ctx.glints
                .add(at + offset.as_dvec3(), 0.7, self.tint, 1.7 * fade * shimmer);
        }
        ctx.glints.add(
            at - (f * 0.7).as_dvec3() + DVec3::new(0.0, 0.1, 0.0),
            0.55,
            self.alarm,
            2.0 * fade,
        );
    }
}

impl TrafficEvent for DroneTourEvent {
    fn structure(&self) -> bool {
        true
    }

    /// Le drone reste près de la voiture tout du long : elle garde son étage.
    fn proximity(&self, _ctx: &EventCtx<'_>) -> bool {
        true
    }

    fn pov(&self) -> Option<PovView> {
        self.view
    }

    fn update(&mut self, dt: f32, ctx: &mut EventCtx<'_>) -> bool {
        self.age += dt;
        if self.age > self.plan.total() {
            self.view = None;
            return false;
        }
        let t = self.age;
        let car = ctx.frame.car;
        let eyes = self.plan.position(t);
        let q_eyes = self.plan.orientation(t);

        // Du suivi par l'arrière à la vue du drone : `w` de 0 à 1.
        let w = smooth(CHASE_FROM, CHASE_TO, t);
        let (rig, q_rig) = if w >= 1.0 {
            (eyes, q_eyes)
        } else {
            let heading = self.plan.heading(t);
            let behind = eyes - heading * CHASE_BACK_M + Vec3::new(self.plan.enter_side * 1.4, 1.9, 0.0);
            let q_chase = look(eyes + heading * 3.0 - behind);
            (behind.lerp(eyes, w), q_chase.slerp(q_eyes, w))
        };
        let fov = 66.0 + (self.plan.fov(t) - 66.0) * w;
        let position = car + rig.as_dvec3();
        let velocity = match self.previous {
            Some(before) if dt > 1e-4 => ((position - before) / f64::from(dt)).as_vec3(),
            _ => Vec3::new(0.0, 0.0, -ctx.frame.speed),
        };
        self.previous = Some(position);
        self.view = Some(PovView {
            position,
            forward: q_rig * Vec3::NEG_Z,
            velocity,
            fov_deg: fov,
        });

        // Le corps n'existe que tant que la caméra est dehors ; un projecteur le relie à la voiture.
        let drone = car + eyes.as_dvec3();
        let visible = 1.0 - smooth(0.55, 0.9, w);
        self.body(ctx, drone, q_eyes, visible);
        if visible > 0.5 && eyes.y > 1.8 {
            pin(ctx, drone, car.x as f32, car.z, self.ice);
        }
        true
    }

    fn end(&mut self, _ctx: &mut EventCtx<'_>) {
        self.view = None;
        self.previous = None;
    }
}

#[cfg(test)]
mod tests {
    use super::plan::{CAR_CENTRE, PHASES, Phase, WINDOW_X};
    use super::*;
    use crate::traffic::events::test_rig::Rig;

    fn plans(count: u32) -> Vec<Plan> {
        (0..count)
            .map(|seed| {
                let mut rig = Rig::new(u64::from(seed));
                let event = rig.start(DroneTourEvent::new);
                event.plan
            })
            .collect()
    }

    /// La position et le regard sont continus, de la naissance à la fin : pas un saut d'une image à l'autre.
    #[test]
    fn la_trajectoire_est_continue() {
        for (seed, plan) in plans(24).iter().enumerate() {
            let dt = 1.0 / 60.0;
            let mut t = 0.0;
            let mut before = (plan.position(0.0), plan.orientation(0.0));
            while t < plan.total() {
                t += dt;
                let now = (plan.position(t), plan.orientation(t));
                let step = now.0.distance(before.0);
                assert!(step < 0.6, "graine {seed} : saut de {step} m à t = {t} s");
                let turn = now.1.angle_between(before.1);
                assert!(
                    turn < 0.12,
                    "graine {seed} : saut de regard de {turn} rad à t = {t} s ({:?}, débuts {:?})",
                    plan.phase_at(t),
                    PHASES.map(|p| plan.start(p))
                );
                before = now;
            }
        }
    }

    #[test]
    fn la_visite_dure_une_trentaine_de_secondes_ou_un_peu_plus() {
        for plan in plans(24) {
            assert!((28.0..52.0).contains(&plan.total()), "{} s", plan.total());
        }
    }

    /// Dans l'habitacle, le drone reste entre les portes, sous le toit, du pare-brise à la lunette.
    #[test]
    fn le_drone_se_promene_dans_l_habitacle() {
        for plan in plans(24) {
            let start = plan.start(Phase::Inside);
            let mut t = start;
            while t < start + plan.duration(Phase::Inside) {
                let p = plan.position(t);
                assert!(
                    p.x.abs() < 0.9 && (0.9..1.45).contains(&p.y) && p.z.abs() < 1.8,
                    "hors de l'habitacle : {p:?} à {t}"
                );
                t += 0.1;
            }
        }
    }

    /// Il passe bien par la vitre à l'entrée comme à la sortie : une fois à `|x|` proche de la vitre, à hauteur de vitre.
    #[test]
    fn le_drone_passe_par_la_vitre() {
        for plan in plans(24) {
            for (phase, side) in [(Phase::Enter, plan.enter_side), (Phase::Exit, plan.exit_side)] {
                let start = plan.start(phase);
                let through = (0..200)
                    .map(|i| plan.position(start + plan.duration(phase) * i as f32 / 200.0))
                    .any(|p| (p.x - side * WINDOW_X).abs() < 0.15 && (0.95..1.35).contains(&p.y) && p.z.abs() < 0.7);
                assert!(through, "{phase:?} ne passe pas par la vitre");
            }
        }
    }

    /// L'orbite finit à la vitre d'entrée, quel que soit le sens.
    #[test]
    fn l_orbite_finit_sur_le_cote_d_entree() {
        for plan in plans(24) {
            let end = plan.orbit_at(1.0);
            assert!(end.x * plan.enter_side > 3.5, "{end:?}");
            assert!(end.z.abs() < 0.5 + CAR_CENTRE.z, "{end:?}");
        }
    }

    #[test]
    fn le_tirage_varie_d_une_graine_a_l_autre() {
        let all = plans(24);
        let distinct = |f: &dyn Fn(&Plan) -> i32| {
            let mut seen: Vec<i32> = all.iter().map(f).collect();
            seen.sort_unstable();
            seen.dedup();
            seen.len()
        };
        assert_eq!(distinct(&|p| (p.enter_side * 10.0) as i32), 2);
        assert!(distinct(&|p| i32::from(p.reverse_shot)) == 2, "deux vues finales");
        assert!(distinct(&|p| (p.total() * 4.0) as i32) > 12, "des durées variées");
        assert!(
            distinct(&|p| (p.looks[2].0 * 10.0) as i32 + (p.looks[3].1 * 100.0) as i32) > 3,
            "des regards variés"
        );
    }

    #[test]
    fn l_evenement_publie_la_camera_a_chaque_image_puis_se_termine() {
        let mut rig = Rig::new(8);
        let mut event = rig.start(DroneTourEvent::new);
        let total = event.plan.total();
        let mut frames = 0;
        let mut inside_body = 0;
        while rig.step(&mut event, 1.0 / 60.0, |_| {}) {
            frames += 1;
            let view = event.pov().expect("la caméra du drone");
            assert!(view.position.is_finite() && (view.forward.length() - 1.0).abs() < 1e-3);
            assert!((60.0..115.0).contains(&view.fov_deg), "{}", view.fov_deg);
            // Une fois dans le drone, plus de corps collé à l'objectif.
            if event.age > CHASE_TO + 0.1 && rig.glints.used() > 0 {
                inside_body += 1;
            }
            assert!(frames < 60 * 60, "ne finit jamais");
        }
        rig.end(&mut event);
        assert_eq!(inside_body, 0, "le corps du drone reste affiché dans l'objectif");
        assert!(event.pov().is_none());
        assert!((frames as f32 / 60.0 - total).abs() < 0.2);
    }

    #[test]
    fn la_camera_suit_d_abord_le_drone_par_l_arriere_puis_s_y_installe() {
        let mut rig = Rig::new(3);
        let mut event = rig.start(DroneTourEvent::new);
        let mut early = None;
        let mut late = None;
        while rig.step(&mut event, 1.0 / 60.0, |_| {}) {
            let car = rig.frame().car;
            let eyes = car + event.plan.position(event.age).as_dvec3();
            let view = event.pov().expect("caméra");
            let gap = view.position.distance(eyes);
            if event.age > 1.0 && early.is_none() {
                early = Some(gap);
            }
            if event.age > CHASE_TO + 0.5 && late.is_none() {
                late = Some(gap);
            }
        }
        assert!(
            early.is_some_and(|g| g > 5.0),
            "au début la caméra est derrière : {early:?}"
        );
        assert!(late.is_some_and(|g| g < 1e-3), "ensuite elle est le drone : {late:?}");
    }
}
