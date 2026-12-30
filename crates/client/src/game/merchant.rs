//! The merchant and its car (see [`sukid_shared::train::stall`]): an old tram, whose shutters fold up over a clerk of
//! clockwork, a cabinet of what it sells and a freight bay, all of it full of automata; and
//! the government's telephones it is called by. Their models are those of `merchant.py` and `automata.py` in
//! `tools/blender/fixtures/models/`, a piece each.
//!
//! The server says what the merchant is at ([`Stall`]), whom it refused and how often it was shot. All that is seen of
//! it is each client's: a [`Show`] on its car keeps the time of it, and [`Show::place`] says where each [`Part`] is
//! then. It pumps its car along to its bells, sings, follows with its eyes who comes near, reaches for what is bought at the end of
//! its lazy tongs, stamps it and sends it down to its tray, or out on its trolley. Shot, it hangs from its pole while
//! its shutters slam.

use super::carried_lamps::Carries;
use super::effects::Effects;
use super::handcar;
use super::models::{ModelStyle, Models};
use super::players::PlayerVisuals;
use super::render::{Lamp, falters};
use super::trains::{Dressed, TrainModels, draw_parts, effects_gain};
use crate::AppState;
use crate::audio::{MERCHANT_ORGAN, PlaySound, SoundEffect, WorldLoop};
use crate::settings::Settings;
use bevy::audio::GlobalVolume;
use bevy::prelude::*;
use core::f32::consts::{PI, TAU};
use sukid_shared::arena::Arena;
use sukid_shared::city::LampKind;
use sukid_shared::life::Life;
use sukid_shared::props::PropKind;
use sukid_shared::train::stall::{FREIGHT, Good, HANDOVER, SET_DOWN, Stage, Stall, Tone};
use sukid_shared::train::{CarDoors, CarKind, CarPlace};

/// The models of all that is drawn here: `train_<name>.glb`.
pub(super) const FIGURES: &[&str] = &[
    "merchant",
    "merchant_panes",
    "merchant_sash",
    "merchant_trolley",
    "merchant_shutter_bay",
    "merchant_shutter_booth",
    "merchant_shutter_shop",
    "merchant_torso_0",
    "merchant_torso_1",
    "merchant_torso_2",
    "merchant_head_0",
    "merchant_head_1",
    "merchant_head_2",
    "merchant_jaw",
    "merchant_eye",
    "merchant_sleeve",
    "merchant_link",
    "merchant_hand",
    "merchant_lever",
    "merchant_player",
    "merchant_stick",
    "merchant_bird",
    "merchant_orrery",
    "merchant_barrel",
    "merchant_pendulum",
    "merchant_monkey",
    "merchant_cymbal",
    "merchant_dancer",
    "merchant_wheel",
    "merchant_cog",
    "merchant_tag",
    "merchant_cord",
    "merchant_stamp",
    "merchant_digit_0",
    "merchant_digit_1",
    "merchant_digit_2",
    "merchant_digit_3",
    "merchant_digit_4",
    "merchant_digit_5",
    "merchant_digit_6",
    "merchant_digit_7",
    "merchant_digit_8",
    "merchant_digit_9",
    "telephone",
    "receiver",
];
const TORSOS: [&str; 3] = ["merchant_torso_0", "merchant_torso_1", "merchant_torso_2"];
const HEADS: [&str; 3] = ["merchant_head_0", "merchant_head_1", "merchant_head_2"];

/// Its windows' shutters, from the bay's: the middle of their upper edge, and how high each of their halves is.
const SHUTTERS: [(&str, f32, f32); 3] = [
    ("merchant_shutter_bay", -3.1, 1.12),
    ("merchant_shutter_booth", 0.0, 0.6),
    ("merchant_shutter_shop", 3.1, 0.9),
];
const HUNG: Vec3 = Vec3::new(0.0, 3.43, 1.5);
/// How far up they fold, in radians: short of flat, for their paint to be seen from the platform.
const FOLDED: f32 = 1.42;
/// The bay's window: its middle, its foot, the plane of its glass, and how high each of its three panes is.
const SASH: Vec3 = Vec3::new(-3.1, 1.16, 1.29);
const PANE: f32 = 2.24 / 3.0;
/// How much bigger than its model the merchant is, and where its waist is.
const GROWN: f32 = 1.2;
const WAIST: Vec3 = Vec3::new(0.0, 2.08, 0.42);
/// From its waist to its neck, and from there to its jaw's hinges and to its right eye; its left shoulder.
const NECK: Vec3 = Vec3::new(0.0, 0.53, 0.0);
const JAW: Vec3 = Vec3::new(0.0, 0.112, 0.0);
const EYE: Vec3 = Vec3::new(0.056, 0.232, 0.108);
const SHOULDER: Vec3 = Vec3::new(0.21, 0.42, 0.0);
/// How long its sleeves are, and the bars of its tongs, as many as each arm has.
const SLEEVE: f32 = 0.27 * GROWN;
const LINK: f32 = 0.27;
const LINKS: usize = 14;
/// Where its lever turns, how long it is to its handle, and how far it goes each way, in radians.
const LEVER: Vec3 = Vec3::new(-0.52, 2.0, 0.78);
const REACH: f32 = 0.56;
const PUMPS: f32 = 0.42;
/// Where its hands rest, on its counter, the left one first.
const RESTS: [Vec3; 2] = [Vec3::new(-0.36, 2.27, 0.92), Vec3::new(0.38, 2.27, 0.95)];
/// What it sells from its shelves passes here, on its counter, under its stamp.
const TRAP: Vec3 = Vec3::new(0.0, 2.21, 0.92);
/// When, in seconds from what is bought: its hand is on it, it is over the trap, the stamp is down, it goes down,
/// and it is on the tray.
const TAKES: f32 = 0.85;
const BRINGS: f32 = 1.65;
const STAMPS: f32 = 1.95;
const DROPS: f32 = 2.2;
const LANDS: f32 = 2.75;
/// How long what was handed over is still drawn for the prop to come, and its trolley to go back in, in seconds.
const LINGERS: f32 = 0.15;
const RETURNS: f32 = 1.3;
/// How long ago what never happened did, in seconds.
const LONG_AGO: f32 = 1000.0;
/// The time of its tune, in beats per second, three to a bar.
const TEMPO: f32 = 2.1;
/// How often its tram's bells ring as it comes, and how long after the first stroke the second one is, in seconds
/// (see `merchant` in `generate_sounds.py`).
const RINGS: f32 = 2.2;
const STROKE: f32 = 0.3;
/// How near a player must be for it to look, and to be spoken to, in meters.
const SEES: f32 = 12.0;
/// How far from its middle its organ is heard, in meters, and how loud.
const HEARD: f32 = 38.0;
const ORGAN: f32 = 0.3;
/// Where its bells are: on its pillars, either side of it.
const BELLS: Vec3 = Vec3::new(0.0, 2.0, 1.5);
/// Where its horn opens, which it speaks through.
const HORN: Vec3 = Vec3::new(-2.5, 2.4, 0.2);
/// The hook of a telephone's receiver from its middle, and how far below it hangs, off its hook.
const HOOK: Vec3 = Vec3::new(-0.295, 0.4, 0.02);
const CORD: f32 = 0.62;

/// Which of its car's lamps are the footlights of its booth, and where they shine: up at its face.
pub(super) const FOOTLIGHTS: usize = 1;
pub(super) const STAGE: Vec3 = Vec3::new(0.0, 0.8, -0.6);

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        (
            (raise, play, lay_out, pose, light).chain(),
            (hang, ring, dangle).chain(),
        )
            .run_if(in_state(AppState::InGame).and_then(resource_exists::<Arena>)),
    );
}

/// What stands still of its car, and its wheels.
pub(super) fn fit(on: &mut ChildSpawnerCommands, models: &TrainModels) {
    draw_parts(on, models.figure("merchant"));
    handcar::axles(on, models, &[-4.5, -2.7, 2.7, 4.5]);
}

/// What moves of it, a child of its car: `usize` says which one of several, 0 the left one of two.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
enum Part {
    /// The light behind its panes.
    Panes,
    Shutter {
        window: usize,
        half: usize,
    },
    Sash(usize),
    Trolley(usize),
    Lever,
    Torso,
    Head,
    Jaw,
    Eye(usize),
    Sleeve(usize),
    Link {
        arm: usize,
        index: usize,
    },
    Hand(usize),
    Stamp,
    Player(usize),
    Stick {
        player: usize,
        hand: usize,
    },
    Bird,
    Orrery,
    Barrel,
    Pendulum,
    Monkey,
    Cymbal(usize),
    Dancer,
    Wheel,
    Cog(usize),
    /// The eye in a jar.
    Jarred,
    Good(usize),
    Tag(usize),
}

/// What a merchant's car plays: on the car, its clocks in seconds.
#[derive(Component, Debug)]
struct Show {
    /// Its tune's, which runs down when it is broken, and how fast it runs.
    tune: f32,
    pace: f32,
    time: f32,
    /// How far each side's shutters are up, the booth's first.
    open: [f32; 2],
    /// How far its lever went, in pumps.
    pumped: f32,
    /// How long ago its bells rang.
    rang: f32,
    /// What it looks at, in its car's frame.
    gaze: Vec3,
    hands: [Vec3; 2],
    /// The stand of what it hands over, and how long it has been at it; the one it handed over before.
    handing: Option<(usize, f32)>,
    handed: Option<(usize, f32)>,
    /// How long ago it refused someone, was shot, broke, and how long it speaks still.
    refused: f32,
    hit: f32,
    broken: Option<f32>,
    speaks: f32,
    /// What is on its stands, and how it was last.
    goods: Vec<Option<Good>>,
    last: Stall,
}

/// From 0 to 1 as `time` goes from `from` to `to`, slow at both ends.
fn ease(time: f32, from: f32, to: f32) -> f32 {
    let share = ((time - from) / (to - from)).clamp(0.0, 1.0);
    share * share * (3.0 - 2.0 * share)
}

/// Which way its first shoulder, its first hand are: -1, the others 1.
fn side(index: usize) -> f32 {
    index as f32 * 2.0 - 1.0
}

/// The place of `outer`, then of `at` in it, turned by `turn`.
fn on(outer: Transform, at: Vec3, turn: Quat) -> Transform {
    outer * Transform::from_translation(at).with_rotation(turn)
}

impl Show {
    fn new(stall: &Stall, doors: &CarDoors) -> Self {
        Self {
            tune: 0.0,
            pace: 1.0,
            time: 0.0,
            open: doors.sides,
            pumped: 0.0,
            rang: LONG_AGO,
            gaze: Vec3::new(0.0, 2.6, 6.0),
            hands: RESTS,
            handing: None,
            handed: None,
            refused: LONG_AGO,
            hit: LONG_AGO,
            broken: (stall.stage == Stage::Broken).then_some(LONG_AGO),
            speaks: 0.0,
            goods: Vec::new(),
            last: stall.clone(),
        }
    }

    /// Whether it has its hands on its lever: as it comes, and as it leaves.
    fn pumps(&self) -> bool {
        self.broken.is_none() && matches!(self.last.stage, Stage::Coming | Stage::Leaving)
    }

    /// How far it hangs, broken.
    fn hangs(&self) -> f32 {
        self.broken.map_or(0.0, |since| ease(since, 0.0, 0.6))
    }

    /// The share of its way out what is on its trolley has gone, up to the edge and from there onto the platform.
    fn out(&self, stand: usize) -> f32 {
        match (self.handing, self.handed) {
            (Some((handing, since)), _) if handing == stand => {
                let edge = HANDOVER - SET_DOWN;
                0.5 * ease(since, 0.9, edge) + 0.5 * ease(since, edge, HANDOVER)
            }
            (_, Some((handed, since))) if handed == stand => 1.0 - ease(since, 0.3, RETURNS),
            _ => 0.0,
        }
    }

    /// How far up the panes of the bay's window are.
    fn sash(&self) -> f32 {
        match (self.handing, self.handed) {
            (Some((stand, since)), _) if stand < FREIGHT => ease(since, 0.1, 1.0),
            (_, Some((stand, since))) if stand < FREIGHT => {
                1.0 - ease(since, RETURNS, RETURNS + 0.8)
            }
            _ => 0.0,
        }
    }

    /// The angle of its lever.
    fn lever(&self) -> f32 {
        let pull = match self.handing {
            // Twice, for the trolley.
            Some((stand, since)) if stand < FREIGHT && since < 2.1 => (since / 2.1 * TAU).sin(),
            _ => 0.0,
        };
        PUMPS * ((self.pumped * TAU).sin() + pull)
    }

    fn handle(&self) -> Vec3 {
        LEVER + Quat::from_rotation_z(-self.lever()) * Vec3::Y * REACH
    }

    /// Where what is on a stand of its car is now, on its way to whoever bought it.
    fn good(&self, stand: usize) -> Option<Transform> {
        let layout = CarKind::Merchant.layout().stall.as_ref()?;
        let stall = Stall {
            goods: self.goods.clone(),
            ..default()
        };
        let (_, rests) = stall.good(layout, stand)?;
        let (_, given) = stall.given(layout, stand)?;
        if self.handed.is_some_and(|(handed, _)| handed == stand) {
            return Some(given);
        }
        let Some((_, since)) = self.handing.filter(|(handing, _)| *handing == stand) else {
            return Some(rests);
        };
        if stand < FREIGHT {
            let at = rests.translation.lerp(given.translation, self.out(stand));
            return Some(rests.with_translation(at));
        }
        // Off its shelf towards the window, along to the trap, then down under the counter.
        let high = rests.translation.y - layout.stands[stand].y;
        let trap = TRAP + Vec3::Y * high;
        let along = ease(since, TAKES, BRINGS);
        let clear = (Vec3::Z * 0.25 + Vec3::Y * 0.1) * (along * PI).sin();
        let at = match since < DROPS {
            true => rests.translation.lerp(trap, along) + clear,
            false => trap.lerp(given.translation, ease(since, DROPS, LANDS)),
        };
        Some(rests.with_translation(at))
    }

    /// Where its hands are to be.
    fn reach(&self) -> [Vec3; 2] {
        if self.broken.is_some() {
            return [-1.0, 1.0].map(|side| Vec3::new(side * 0.4, 1.95, 0.62));
        }
        if self.pumps() {
            return [0.0, 0.07].map(|up| self.handle() + Vec3::Y * up);
        }
        let [mut left, mut right] = RESTS;
        // Its fingers drum on its counter, now and then.
        if (self.time * 0.13).fract() > 0.7 {
            right.y += 0.025 * (self.time * 14.0).sin().max(0.0);
        }
        // It speaks with its hands.
        if self.speaks > 0.0 {
            let beat = (self.time * 5.0).sin();
            left += Vec3::new(-0.12, 0.3 + 0.07 * beat, 0.1);
            right += Vec3::new(0.12, 0.3 - 0.07 * beat, 0.1);
        }
        // "None of that."
        if self.refused < 1.2 {
            right = Vec3::new(0.3 + 0.11 * (self.refused * 14.0).sin(), 2.72, 1.05);
        }
        if let Some((stand, since)) = self.handing {
            if stand < FREIGHT {
                left = self.handle();
            } else {
                if since < DROPS {
                    right = self.good(stand).map_or(right, |at| at.translation);
                    // It is there before what it takes moves.
                    right.z += 0.04;
                }
                let raised = TRAP + Vec3::new(-0.05, 0.62, 0.05);
                let struck = TRAP + Vec3::new(0.0, 0.2, 0.02);
                if (BRINGS - 0.5..DROPS).contains(&since) {
                    let down =
                        ease(since, STAMPS - 0.12, STAMPS) - ease(since, STAMPS + 0.1, DROPS);
                    left = raised.lerp(struck, down);
                }
            }
        }
        [left, right]
    }

    /// Lets `dt` seconds pass, `stall` as the server says it now. `looks_at` is who is nearest, in its car's frame,
    /// `waits` whether what it hands over does.
    fn advance(
        &mut self,
        dt: f32,
        stall: &Stall,
        (place, doors): (&CarPlace, &CarDoors),
        looks_at: Option<Vec3>,
        waits: bool,
    ) {
        self.time += dt;
        self.rang += dt;
        self.refused += dt;
        self.hit += dt;
        self.speaks -= dt;
        if stall.refused != self.last.refused {
            self.refused = 0.0;
        }
        if stall.hits != self.last.hits {
            self.hit = 0.0;
        }
        match (&mut self.broken, stall.stage) {
            (Some(since), _) => *since += dt,
            (broken @ None, Stage::Broken) => *broken = Some(0.0),
            _ => {}
        }
        // Broken, its tune runs down.
        let pace = f32::from(u8::from(self.broken.is_none()));
        self.pace += (pace - self.pace) * (1.6 * dt).min(1.0);
        self.tune += dt * self.pace;
        for (open, to) in self.open.iter_mut().zip(doors.sides) {
            *open += (to - *open).clamp(-1.6 * dt, 1.1 * dt);
        }
        if let Some((_, since)) = &mut self.handed {
            *since += dt;
        }
        match (stall.handing.map(usize::from), &mut self.handing) {
            (Some(stand), Some((handing, since))) if stand == *handing => {
                if !waits {
                    *since += dt;
                }
            }
            (Some(stand), handing) => *handing = Some((stand, 0.0)),
            (None, handing) => {
                if let Some((stand, _)) = handing.take() {
                    self.handed = Some((stand, 0.0));
                }
            }
        }
        self.last = stall.clone();
        if self.pumps() {
            self.pumped += place.speed.abs() * 0.16 * dt;
        } else {
            // It leaves its lever upright.
            self.pumped = (self.pumped * 2.0).round() / 2.0;
        }
        if self.broken.is_none() {
            let wanders = Vec3::new(3.0 * (self.time * 0.31).sin(), 2.4, 5.0);
            let gaze = looks_at.unwrap_or(wanders);
            self.gaze += (gaze - self.gaze) * (5.0 * dt).min(1.0);
        }
        let quick = 1.0 - (-14.0 * dt).exp();
        let reach = self.reach();
        for (hand, to) in self.hands.iter_mut().zip(reach) {
            // Its tongs run out as fast as clockwork does.
            let step = (to - *hand) * quick;
            *hand += step.clamp_length_max(9.0 * dt);
        }
    }

    /// Its waist, all of it leaning as it pumps, bobbing to its tune, thrown back by a shot.
    fn waist(&self) -> Transform {
        let beat = (self.tune * TEMPO * PI).sin() * self.pace;
        let jolt = (-self.hit * 5.0).exp() * (self.hit * 34.0).sin();
        let away = (self.gaze - WAIST).xz();
        let turn = away.x.atan2(away.y).clamp(-1.0, 1.0) * 0.35;
        let hangs = self.hangs();
        let pumps = f32::from(u8::from(self.pumps()));
        Transform::from_translation(WAIST + Vec3::Y * (0.012 * beat.abs() - 0.05 * hangs))
            .with_rotation(
                Quat::from_rotation_y(turn * (1.0 - hangs) + 0.5 * jolt)
                    * Quat::from_rotation_z(
                        0.035 * beat - 0.55 * self.lever() * pumps + 0.16 * hangs,
                    )
                    * Quat::from_rotation_x(0.12 * pumps + 0.3 * hangs - 0.25 * jolt),
            )
            .with_scale(Vec3::splat(GROWN))
    }

    /// Its head, and where its eyes look from there, across and up.
    fn head(&self) -> (Transform, Vec2) {
        let waist = self.waist();
        let neck = on(waist, NECK, Quat::IDENTITY);
        let eyes = neck.translation + Vec3::Y * EYE.y * GROWN;
        let line = neck.rotation.inverse() * (self.gaze - eyes);
        let across = line.x.atan2(line.z);
        let up = line.y.atan2(line.xz().length());
        let hangs = self.hangs();
        let no = if self.refused < 1.2 {
            0.5 * (self.refused * 15.0).sin() * (1.2 - self.refused)
        } else {
            0.0
        };
        let jolt = (-self.hit * 4.0).exp() * (self.hit * 27.0).sin();
        // By fits and starts, as clockwork turns.
        let step = |angle: f32| (angle / 0.09).round() * 0.09;
        let (yaw, pitch) = (step(across.clamp(-1.1, 1.1)), step(up.clamp(-0.4, 0.4)));
        let left = Vec2::new(across - yaw, up - pitch).clamp(Vec2::splat(-0.5), Vec2::splat(0.5));
        let turn = Quat::from_rotation_y((yaw + no) * (1.0 - hangs) + 0.9 * jolt)
            * Quat::from_rotation_x(-pitch * (1.0 - hangs) + 0.75 * hangs)
            * Quat::from_rotation_z(0.3 * hangs + 0.3 * jolt);
        // Broken, they roll up.
        let look = left.lerp(Vec2::new(0.35, 0.7), hangs);
        (on(waist, NECK, turn), look)
    }

    /// How far its jaw is down, in radians.
    fn jaw(&self) -> f32 {
        let sings = 0.09 * (self.tune * TEMPO * PI).sin().max(0.0) * self.pace;
        let speaks = match self.speaks > 0.0 {
            true => 0.32 * (self.time * 11.0).sin().abs() * (0.6 + 0.4 * (self.time * 3.7).sin()),
            false => 0.0,
        };
        let effort = if self.pumps() { 0.16 } else { 0.0 };
        sings.max(speaks).max(effort).max(0.5 * self.hangs())
    }

    /// An arm of its: its shoulder, its elbow and its wrist.
    fn arm(&self, arm: usize) -> [Vec3; 3] {
        let shoulder = self.waist() * (SHOULDER * Vec3::new(side(arm), 1.0, 1.0));
        let wrist = self.hands[arm];
        let way = (wrist - shoulder).normalize_or(Vec3::NEG_Y);
        let out = Vec3::new(0.45 * side(arm), -0.75, 0.1);
        [
            shoulder,
            shoulder + (way + out).normalize_or(Vec3::NEG_Y) * SLEEVE,
            wrist,
        ]
    }

    /// Where a part is in its car's frame; `None` when it isn't seen.
    fn place(&self, part: Part) -> Option<Transform> {
        let at = Transform::from_translation;
        let beat = self.tune * TEMPO;
        let bar = (beat / 3.0).fract();
        Some(match part {
            Part::Panes => {
                let is_out = self.pace < 0.9 && falters(3, 11, self.time);
                return (self.pace > 0.2 && !is_out).then(Transform::default);
            }
            Part::Shutter { window, half } => {
                let (_, x, high) = SHUTTERS[window];
                let open = self.open[usize::from(window != 1)];
                let fold = FOLDED * ease(open, 0.0, 1.0);
                let upper = Quat::from_rotation_x(-fold);
                let hinge = HUNG.with_x(x);
                match half {
                    0 => at(hinge).with_rotation(upper),
                    _ => at(hinge + upper * Vec3::new(0.0, -high, -0.045 * fold.sin()))
                        .with_rotation(Quat::from_rotation_x(fold)),
                }
            }
            Part::Sash(pane) => {
                let up = PANE * pane as f32 + self.sash() * PANE * (2 - pane) as f32;
                at(SASH + Vec3::new(0.0, up, -0.035 * pane as f32))
            }
            Part::Trolley(stand) => {
                let stall = CarKind::Merchant.layout().stall.as_ref()?;
                let foot = *stall.stands.get(stand)?;
                at(foot.lerp(foot.with_z(stall.apron), self.out(stand)))
            }
            Part::Lever => at(LEVER).with_rotation(Quat::from_rotation_z(-self.lever())),
            Part::Torso => self.waist(),
            Part::Head => self.head().0,
            Part::Jaw => on(self.head().0, JAW, Quat::from_rotation_x(self.jaw())),
            Part::Eye(eye) => {
                let (head, look) = self.head();
                let turn = Quat::from_rotation_y(look.x) * Quat::from_rotation_x(-look.y);
                on(head, EYE * Vec3::new(side(eye), 1.0, 1.0), turn)
            }
            Part::Sleeve(arm) => {
                let [shoulder, elbow, _] = self.arm(arm);
                let turn = Quat::from_rotation_arc(Vec3::X, (elbow - shoulder).normalize());
                at(shoulder)
                    .with_rotation(turn)
                    .with_scale(Vec3::splat(GROWN))
            }
            Part::Link { arm, index } => {
                let [_, elbow, wrist] = self.arm(arm);
                let along = (wrist - elbow).normalize_or(Vec3::Z);
                let long = (wrist - elbow).length() / LINKS as f32;
                let lean = (long / LINK).min(1.0).acos();
                // Two bars across each other, a bar in two.
                let (cell, way) = (index / 2, side(index % 2));
                let flat = along.cross(Vec3::Y).normalize_or(Vec3::X);
                let up = flat.cross(along);
                let bar = along * lean.cos() + up * lean.sin() * way;
                let turn = Mat3::from_cols(bar, flat.cross(bar), flat);
                at(elbow + along * long * (cell as f32 + 0.5) + flat * 0.004 * way)
                    .with_rotation(Quat::from_mat3(&turn))
            }
            Part::Hand(arm) => {
                let [_, elbow, wrist] = self.arm(arm);
                let along = (wrist - elbow).normalize_or(Vec3::Z) + Vec3::Z * 0.8;
                let ahead = along.with_y(along.y * 0.4).normalize_or(Vec3::Z);
                let flat = ahead.cross(Vec3::Y).normalize_or(Vec3::X);
                let turn = Mat3::from_cols(ahead, flat.cross(ahead), flat);
                at(wrist)
                    .with_rotation(Quat::from_mat3(&turn))
                    .with_scale(Vec3::splat(GROWN))
            }
            Part::Stamp => match self.handing {
                Some((stand, since))
                    if stand >= FREIGHT && (BRINGS - 0.45..DROPS + 0.1).contains(&since) =>
                {
                    at(self.hands[0] + Vec3::new(0.02, -0.13, 0.08))
                }
                _ => at(Vec3::new(-0.78, 2.206, 0.98)),
            },
            Part::Player(player) => {
                let nods = Quat::from_rotation_z(0.07 * (beat * PI + player as f32 * PI).sin());
                at(Vec3::new(1.55 * side(player), 1.8, 1.41)).with_rotation(nods)
            }
            Part::Stick { player, hand } => {
                let up = if self.pumps() {
                    // Down as the tram's bells are heard, one hand after the other.
                    let since = self.rang - STROKE * hand as f32;
                    (since.abs().min((RINGS - since).abs()) * 5.0).min(1.0)
                } else {
                    // Each strikes in turn, the two of them a beat apart.
                    let turn = beat * PI + PI * (hand + player) as f32;
                    turn.sin().max(0.0) * self.pace
                };
                on(
                    self.place(Part::Player(player))?,
                    Vec3::new(0.055 * side(hand), 0.225, 0.0),
                    Quat::from_rotation_y(-0.35 * side(hand)) * Quat::from_rotation_x(-0.9 * up),
                )
            }
            Part::Bird => {
                let hop = (self.tune * 0.7).fract();
                let turn = ((self.tune * 0.7).floor() * 2.4).sin() * 1.2;
                let up = if hop < 0.12 {
                    (hop / 0.12 * PI).sin()
                } else {
                    0.0
                };
                at(Vec3::new(-2.25, 2.862 + 0.03 * up, 0.55)).with_rotation(
                    Quat::from_rotation_y(turn)
                        * Quat::from_rotation_x(0.3 * (beat * PI).sin().max(0.0)),
                )
            }
            Part::Orrery => at(Vec3::new(3.72, 3.56, 0.86))
                .with_rotation(Quat::from_rotation_y(self.tune * 0.5)),
            Part::Barrel => at(Vec3::new(3.1, 1.35, 1.32))
                .with_rotation(Quat::from_rotation_x(self.tune * 0.42)),
            Part::Pendulum => at(Vec3::new(3.1, 3.08, 0.2)).with_rotation(Quat::from_rotation_z(
                0.35 * (self.tune * PI).sin() * self.pace,
            )),
            Part::Monkey => at(Vec3::new(-3.95, 2.6, -0.68))
                .with_rotation(Quat::from_rotation_y(0.4 + 0.06 * (beat * PI).sin())),
            Part::Cymbal(hand) => {
                // On the first beat of three.
                let apart = (bar * 5.0).min(1.0) - ease(bar, 0.85, 1.0);
                let flip = if hand == 0 { 0.0 } else { PI };
                on(
                    self.place(Part::Monkey)?,
                    Vec3::new(0.055 * side(hand), 0.13, 0.02),
                    Quat::from_rotation_y(side(hand) * (0.75 * apart - 0.42))
                        * Quat::from_rotation_z(flip),
                )
            }
            Part::Dancer => at(Vec3::new(3.06, 2.75, 0.42))
                .with_rotation(Quat::from_rotation_y(self.tune * 1.7)),
            Part::Wheel => at(Vec3::new(-4.25, 3.05, -0.55))
                .with_rotation(Quat::from_rotation_z(-self.tune * 0.9)),
            Part::Cog(cog) => {
                // The second in the first's teeth.
                let way = -side(cog);
                let turn = self.tune * 0.7 * way + cog as f32 * PI / 16.0;
                at(Vec3::new(-3.62 + 0.36 * cog as f32, 3.2, -0.5))
                    .with_rotation(Quat::from_rotation_z(turn))
            }
            Part::Jarred => {
                let eye = Vec3::new(2.69, 2.17 + 0.12, 0.62);
                let look = (self.gaze - eye).normalize_or(Vec3::Z);
                let turn = Quat::from_rotation_y(look.x.atan2(look.z))
                    * Quat::from_rotation_x(-look.y.clamp(-1.0, 1.0).asin());
                at(eye + Vec3::Y * 0.008 * (self.time * 1.3).sin())
                    .with_rotation(turn)
                    .with_scale(Vec3::splat(1.1))
            }
            Part::Good(stand) => {
                let place = self.good(stand)?;
                // Under its trap, it isn't seen from over the counter.
                place
            }
            Part::Tag(stand) => {
                if self.handing.is_some_and(|(handing, _)| handing == stand) {
                    return None;
                }
                let stall = CarKind::Merchant.layout().stall.as_ref()?;
                let foot = *stall.stands.get(stand)?;
                match stand < FREIGHT {
                    true => at(foot.with_z(1.08)).with_scale(Vec3::splat(2.0)),
                    false => at(foot + Vec3::new(0.0, 0.0, 0.2)).with_scale(Vec3::splat(1.15)),
                }
                .with_rotation(Quat::from_rotation_x(-0.3))
            }
        })
    }
}

/// The parts of a merchant that looks like `look`, but its goods, and the model of each.
fn parts(look: u8) -> Vec<(Part, &'static str)> {
    let look = usize::from(look) % HEADS.len();
    let mut parts = vec![
        (Part::Panes, "merchant_panes"),
        (Part::Lever, "merchant_lever"),
        (Part::Torso, TORSOS[look]),
        (Part::Head, HEADS[look]),
        (Part::Jaw, "merchant_jaw"),
        (Part::Stamp, "merchant_stamp"),
        (Part::Bird, "merchant_bird"),
        (Part::Orrery, "merchant_orrery"),
        (Part::Barrel, "merchant_barrel"),
        (Part::Pendulum, "merchant_pendulum"),
        (Part::Monkey, "merchant_monkey"),
        (Part::Dancer, "merchant_dancer"),
        (Part::Wheel, "merchant_wheel"),
        (Part::Jarred, "merchant_eye"),
    ];
    for (window, (name, ..)) in SHUTTERS.into_iter().enumerate() {
        parts.push((Part::Sash(window), "merchant_sash"));
        parts.extend([0, 1].map(|half| (Part::Shutter { window, half }, name)));
    }
    for index in 0..2 {
        parts.extend([
            (Part::Trolley(index), "merchant_trolley"),
            (Part::Eye(index), "merchant_eye"),
            (Part::Sleeve(index), "merchant_sleeve"),
            (Part::Hand(index), "merchant_hand"),
            (Part::Player(index), "merchant_player"),
            (Part::Cymbal(index), "merchant_cymbal"),
            (Part::Cog(index), "merchant_cog"),
        ]);
        let player = index;
        parts.extend([0, 1].map(|hand| (Part::Stick { player, hand }, "merchant_stick")));
        let arm = index;
        parts.extend((0..2 * LINKS).map(|index| (Part::Link { arm, index }, "merchant_link")));
    }
    parts
}

/// Gives a merchant's car all that moves on it, and its organ.
fn raise(
    models: Res<TrainModels>,
    assets: Res<AssetServer>,
    cars: Query<(Entity, &Stall, &CarDoors), (With<Dressed>, Without<Show>)>,
    mut commands: Commands,
) {
    for (car, stall, doors) in &cars {
        let show = Show::new(stall, doors);
        commands.entity(car).with_children(|on| {
            for (part, name) in parts(stall.look) {
                let at = show.place(part).unwrap_or_default();
                on.spawn((part, at, Visibility::default()))
                    .with_children(|on| draw_parts(on, models.figure(name)));
            }
            on.spawn((
                Name::new("Organ"),
                Organ,
                WorldLoop::new(assets.load(MERCHANT_ORGAN)),
                Transform::from_xyz(3.1, 1.6, 1.4),
            ));
        });
        commands.entity(car).insert(show);
    }
}

/// The loop of its tune, a child of its car.
#[derive(Component)]
struct Organ;

/// Lets each merchant's time pass, with what is heard and flies off as it does.
#[allow(clippy::type_complexity)]
fn play(
    time: Res<Time>,
    (settings, global): (Res<Settings>, Res<GlobalVolume>),
    listener: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    mut cars: Query<(
        &mut Show,
        &Stall,
        &CarPlace,
        &CarDoors,
        &Transform,
        &Children,
    )>,
    players: Query<(&GlobalTransform, &Life), With<PlayerVisuals>>,
    mut organs: Query<&mut WorldLoop, With<Organ>>,
    mut effects: Effects,
    mut commands: Commands,
) {
    let dt = time.delta_secs();
    let gain = effects_gain(&settings, &global);
    for (mut show, stall, place, doors, at, children) in &mut cars {
        let show = &mut *show;
        let alive = || {
            (players.iter())
                .filter(|(_, life)| life.is_alive())
                .map(|(player, _)| player.translation())
        };
        let car = at.compute_affine().inverse();
        let nearest = alive()
            .map(|player| car.transform_point3(player) + Vec3::Y * 1.4)
            .filter(|player| player.distance(WAIST) < SEES)
            .min_by(|a, b| {
                let far = |player: &Vec3| player.distance(WAIST);
                far(a).total_cmp(&far(b))
            });
        let since = show.handing.map_or(0.0, |(_, since)| since);
        let waits = stall.is_waiting(*place, since, alive());
        let (before, was) = (
            show.last.clone(),
            (show.open, show.jaw(), since, show.pumped),
        );
        show.advance(dt, stall, (place, doors), nearest, waits);

        let mut sound = |effect: SoundEffect, from: Vec3, volume: f32| {
            commands.trigger(PlaySound::new(effect).at(*at * from).with_volume(volume));
        };
        let has_changed = before.stage != stall.stage;
        // All the way in from the tunnel; then twice as it sets off, as any tram.
        let comes = stall.stage == Stage::Coming && show.rang > RINGS;
        if comes || (has_changed && stall.stage == Stage::Leaving && show.broken.is_none()) {
            show.rang = 0.0;
            sound(SoundEffect::MerchantBell, BELLS, 1.0);
        }
        if has_changed && stall.stage == Stage::Open {
            show.speaks = 2.2;
            sound(SoundEffect::MerchantSpeaks, HORN, 0.8);
        }
        // Each time shutters set off, up or down.
        for (side, (was, to)) in was.0.into_iter().zip(doors.sides).enumerate() {
            let starts = (was == 0.0 && to > 0.0) || (was == 1.0 && to < 1.0);
            if starts && show.open[side] != was {
                sound(SoundEffect::Shutter, HUNG, 1.0);
            }
        }
        if stall.refused != before.refused {
            show.speaks = 0.5;
            sound(SoundEffect::MerchantRefuses, HORN, 0.9);
        }
        if stall.hits != before.hits {
            let chest = *at * (WAIST + Vec3::Y * 0.5);
            effects.sparks(chest, 14);
            sound(SoundEffect::ImpactMetal, WAIST, 1.0);
        }
        if let (Some(since), true) = (show.broken, show.pace > 0.05) {
            // What is left in it goes off by itself.
            if (since * 7.0).fract() < 7.0 * dt && falters(7, 9, show.time) {
                effects.sparks(*at * (WAIST + NECK * GROWN), 7);
            }
        }
        if let Some((stand, now)) = show.handing {
            let passes = |moment: f32| was.2 < moment && now >= moment;
            if stand >= FREIGHT && passes(STAMPS) {
                sound(SoundEffect::MerchantStamps, TRAP, 1.0);
            }
            if stand < FREIGHT && passes(0.1) {
                sound(SoundEffect::MerchantRatchet, SASH, 0.8);
            }
        } else if since > 0.0 {
            show.speaks = 1.2;
            sound(SoundEffect::MerchantRings, TRAP, 0.8);
        }
        // Its jaw claps shut as it speaks.
        if was.1 > 0.12 && show.jaw() <= 0.12 && show.speaks > 0.0 {
            sound(SoundEffect::JawClacks, WAIST + NECK, 0.5);
        }
        if (was.3 * 2.0).floor() != (show.pumped * 2.0).floor() && show.pumps() {
            sound(SoundEffect::MerchantRatchet, LEVER, 0.45);
        }
        // It calls out to who stands there, now and then.
        if nearest.is_some()
            && stall.stage == Stage::Open
            && show.handing.is_none()
            && show.speaks < -9.0
        {
            show.speaks = 1.6;
            sound(SoundEffect::MerchantSpeaks, HORN, 0.55);
        }

        let heard = listener.as_ref().map_or(0.0, |listener| {
            (1.0 - listener.translation().distance(at.translation) / HEARD).max(0.0)
        });
        for &child in children {
            if let Ok(mut organ) = organs.get_mut(child) {
                // Behind its shutters, less; dying, lower and lower.
                let volume = gain * ORGAN * (0.45 + 0.55 * show.open[1]) * heard * heard;
                organ.set(volume * show.pace.min(1.0), show.pace.max(0.25));
            }
        }
    }
}

/// Puts what it sells on its stands, each with its ticket, and takes away what it sold.
fn lay_out(
    trains: Res<TrainModels>,
    models: Res<Models>,
    mut cars: Query<(Entity, &mut Show, &Children)>,
    parts: Query<&Part>,
    mut commands: Commands,
) {
    for (car, mut show, children) in &mut cars {
        // Until the prop it became is there.
        let is_gone = |stand: usize| {
            show.handed
                .is_none_or(|(handed, since)| handed != stand || since > LINGERS)
        };
        let goods: Vec<_> = (show.last.goods.iter().enumerate())
            .map(|(stand, good)| {
                good.or_else(|| *show.goods.get(stand)?)
                    .filter(|_| good.is_some() || !is_gone(stand))
            })
            .collect();
        if goods == show.goods {
            continue;
        }
        let was = |stand: usize| show.goods.get(stand).copied().flatten();
        for &child in children {
            if let Ok(&(Part::Good(stand) | Part::Tag(stand))) = parts.get(child)
                && was(stand) != goods.get(stand).copied().flatten()
            {
                commands.entity(child).despawn();
            }
        }
        for (stand, good) in goods.iter().enumerate() {
            let Some(good) = good.filter(|_| was(stand) != *good) else {
                continue;
            };
            let place = (Transform::default(), Visibility::default(), ChildOf(car));
            let thing = commands.spawn((Part::Good(stand), place)).id();
            if handcar::is_fitted(good.kind) {
                commands
                    .entity(thing)
                    .with_children(|on| handcar::draw_prop(on, &trains, good.kind));
            } else {
                models.attach(&mut commands, thing, good.kind, &ModelStyle::default());
            }
            let place = (Transform::default(), Visibility::default(), ChildOf(car));
            commands
                .spawn((Part::Tag(stand), place))
                .with_children(|on| ticket(on, &trains, good.price));
        }
        show.goods = goods;
    }
}

/// The ticket of a price, its figures side by side.
fn ticket(on: &mut ChildSpawnerCommands, models: &TrainModels, price: u16) {
    draw_parts(on, models.figure("merchant_tag"));
    let figures = price.to_string();
    let middle = (figures.len() as f32 - 1.0) / 2.0;
    for (index, figure) in figures.chars().enumerate() {
        let at = Vec3::new((index as f32 - middle) * 0.05, 0.05, 0.0035);
        on.spawn((Transform::from_translation(at), Visibility::default()))
            .with_children(|on| {
                draw_parts(on, models.figure(&format!("merchant_digit_{figure}")));
            });
    }
}

/// Puts each part where its merchant has it now.
fn pose(
    cars: Query<(&Show, &Children)>,
    mut parts: Query<(&Part, &mut Transform, &mut Visibility)>,
) {
    for (show, children) in &cars {
        for &child in children {
            let Ok((part, mut at, mut visibility)) = parts.get_mut(child) else {
                continue;
            };
            let place = show.place(*part);
            visibility.set_if_neq(match place {
                Some(_) => Visibility::Inherited,
                None => Visibility::Hidden,
            });
            if let Some(place) = place {
                at.set_if_neq(place);
            }
        }
    }
}

/// Behind its shutters, its shelves' lamps light nothing outside.
fn light(mut cars: Query<(&Show, &mut Carries), Changed<Show>>) {
    for (show, mut lamps) in &mut cars {
        let kind = CarKind::Merchant;
        for (index, lamp) in kind.layout().lamps.iter().enumerate() {
            // Those of its booth stand in its middle.
            let open = show.open[usize::from(lamp.at.x != 0.0)];
            let lit = match show.broken {
                Some(_) if falters(index as u32, 12, show.time) => 0.0,
                _ => open * show.pace.max(0.3),
            };
            let whole = Lamp::new(&Transform::IDENTITY, lamp.intensity, lamp.range, lamp.kind);
            let brightness = whole.brightness * lit;
            if let Some(lamp) = lamps.0.get_mut(index)
                && (lamp.brightness - brightness).abs() > 1e-4
            {
                lamp.brightness = brightness;
            }
        }
    }
}

/// Marks the telephones drawn.
#[derive(Component)]
struct Hung;

/// The receiver of a telephone, and its cord, children of it: how long the receiver has been off its hook, swinging.
#[derive(Component, Default)]
struct Receiver(f32);

#[derive(Component)]
struct Cord;

/// How a telephone's receiver hangs: from its cord's end, `since` seconds after it was let go, or on its hook.
fn receiver(since: Option<f32>) -> (Vec3, Quat) {
    match since {
        Some(since) => {
            let swing = 0.25 * (-0.35 * since).exp() * (since * 4.2).sin();
            let drop = CORD * ease(since, 0.0, 0.25);
            let turn = Quat::from_rotation_x(swing);
            (HOOK + turn * (Vec3::NEG_Y * drop), turn)
        }
        None => (HOOK, Quat::IDENTITY),
    }
}

/// Draws the telephones that aren't yet.
fn hang(
    models: Res<TrainModels>,
    phones: Query<(Entity, &PropKind), (With<Visibility>, Without<Hung>)>,
    mut commands: Commands,
) {
    if !models.are_ready() {
        return;
    }
    let phones = phones
        .iter()
        .filter(|(_, kind)| **kind == PropKind::Telephone);
    for (phone, _) in phones {
        commands.entity(phone).insert(Hung).with_children(|on| {
            draw_parts(on, models.figure("telephone"));
            let at = Transform::from_translation(HOOK);
            on.spawn((Receiver::default(), at, Visibility::default()))
                .with_children(|on| draw_parts(on, models.figure("receiver")));
            on.spawn((Cord, at, Visibility::Hidden))
                .with_children(|on| draw_parts(on, models.figure("merchant_cord")));
        });
    }
}

/// What is heard in a telephone off its hook, by who stands there, and the click as it is hung up.
fn ring(
    changed: Query<(&Tone, &GlobalTransform), Changed<Tone>>,
    mut hung_up: RemovedComponents<Tone>,
    phones: Query<&GlobalTransform, With<Hung>>,
    mut commands: Commands,
) {
    for (tone, at) in &changed {
        let effect = match tone {
            Tone::Ringing => SoundEffect::PhoneRings,
            Tone::Answered => SoundEffect::PhoneAnswers,
            Tone::Busy => SoundEffect::PhoneBusy,
        };
        commands.trigger(PlaySound::new(effect).at(at.translation()).with_volume(0.8));
    }
    for at in hung_up.read().filter_map(|phone| phones.get(phone).ok()) {
        let click = PlaySound::new(SoundEffect::PhoneClicks);
        commands.trigger(click.at(at.translation()).with_volume(0.7));
    }
}

/// Hangs each receiver on its hook, or from its cord while there is something to hear in it.
#[allow(clippy::type_complexity)]
fn dangle(
    time: Res<Time>,
    phones: Query<(Has<Tone>, &Children), With<Hung>>,
    mut receivers: Query<(&mut Receiver, &mut Transform), Without<Cord>>,
    mut cords: Query<(&mut Transform, &mut Visibility), With<Cord>>,
) {
    for (is_off, children) in &phones {
        let mut place = (HOOK, Quat::IDENTITY);
        for &child in children {
            if let Ok((mut receiver_, mut at)) = receivers.get_mut(child) {
                receiver_.0 = if is_off {
                    receiver_.0 + time.delta_secs()
                } else {
                    0.0
                };
                place = receiver(is_off.then_some(receiver_.0));
                at.set_if_neq(Transform::from_translation(place.0).with_rotation(place.1));
            }
        }
        for &child in children {
            if let Ok((mut at, mut visibility)) = cords.get_mut(child) {
                visibility.set_if_neq(match is_off {
                    true => Visibility::Inherited,
                    false => Visibility::Hidden,
                });
                let long = place.0.distance(HOOK).max(1e-3);
                at.set_if_neq(
                    Transform::from_translation(HOOK)
                        .with_rotation(place.1)
                        .with_scale(Vec3::new(1.0, long, 1.0)),
                );
            }
        }
    }
}

/// The lamp over a telephone, for who looks for it.
pub(super) fn telephone_lamp() -> Lamp {
    Lamp {
        underground: true,
        carried: true,
        aim: Vec3::NEG_Y,
        ..Lamp::new(
            &Transform::from_xyz(0.0, 0.8, 0.22),
            70_000.0,
            4.0,
            LampKind::Bulb,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A merchant's car standing open, everything on its stands.
    fn stall() -> (Stall, CarDoors) {
        let mut stall = Stall {
            stage: Stage::Open,
            ..Stall::default()
        };
        let stands = &CarKind::Merchant.layout().stall.as_ref().unwrap().stands;
        let kit = Good {
            kind: PropKind::Battery,
            price: 12,
        };
        stall.goods = vec![Some(kit); stands.len()];
        let doors = CarDoors {
            sides: [1.0; 2],
            ..CarDoors::default()
        };
        (stall, doors)
    }

    #[test]
    fn every_model_it_is_made_of_is_there() {
        let models = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/models/fixtures");
        let parts = (0..3).flat_map(parts).map(|(_, name)| name);
        for name in FIGURES.iter().copied().chain(parts) {
            assert!(FIGURES.contains(&name), "{name} isn't loaded");
            let path = format!("{models}/train_{name}.glb");
            assert!(std::path::Path::new(&path).is_file(), "missing {path}");
        }
    }

    #[test]
    fn whatever_it_does_its_parts_stay_on_its_car_and_what_it_sells_ends_where_it_is_given() {
        let (open, doors) = stall();
        let place = CarPlace::default();
        let layout = CarKind::Merchant.layout().stall.as_ref().unwrap();
        for stand in 0..layout.stands.len() {
            let mut stall = open.clone();
            let mut show = Show::new(&stall, &doors);
            show.goods.clone_from(&stall.goods);
            for step in 0..64 * 12 {
                let time = step as f32 / 64.0;
                // It hands something over, refuses, is shot, breaks, then leaves.
                stall.handing = (1.0..1.0 + HANDOVER).contains(&time).then_some(stand as u8);
                stall.refused = u8::from(time > 6.0);
                stall.hits = u8::from(time > 7.0);
                stall.stage = match time {
                    ..8.0 => Stage::Open,
                    ..10.0 => Stage::Broken,
                    _ => Stage::Leaving,
                };
                let nearest = (time > 0.5).then_some(Vec3::new(1.0, 2.0, 3.0));
                show.advance(1.0 / 64.0, &stall, (&place, &doors), nearest, false);
                for (part, name) in parts(stall.look) {
                    let Some(at) = show.place(part) else { continue };
                    assert!(at.is_finite(), "{part:?} at {time}: {at:?}");
                    assert!(
                        at.translation.abs().cmplt(Vec3::new(6.5, 4.5, 4.0)).all(),
                        "{name} flew off to {at:?} at {time}"
                    );
                }
                if (1.0 + HANDOVER - 0.02..1.0 + HANDOVER).contains(&time) {
                    let (good, given) = (show.good(stand).unwrap(), stall.given(layout, stand));
                    let given = given.unwrap().1.translation;
                    let off = good.translation.distance(given);
                    assert!(off < 0.05, "{stand} is {off} m from where it goes");
                }
            }
        }
    }
}
