//! Blows: how the arms strike, and what is heard, seen and felt when they land.
//!
//! A blow is a few places the wrist goes through, seen from the eyes (`-Z` is where the player looks,
//! `+X` its right), and where what it holds points there: wound up, struck fast, followed through,
//! and out of the view.
//! [`super::held_items`] poses the arm along them. When it lands, what it meets is looked for here as
//! the server judges it: a body bleeds or leaks (see [`super::wounds`]), the rest sounds as what it's made of.

use super::aiming::Bodies;
use super::camera::CameraShake;
use super::camera::PlayerCamera;
use super::effects::Effects;
use super::impact_sounds::sound_of;
use super::rumble::Rumble;
use crate::AppState;
use crate::audio::{PlaySound, SoundEffect, distance_volume};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use lightyear::prelude::Controlled;
use sukid_shared::arena::Arena;
use sukid_shared::doors::{self, Door, DoorStyle, DoorSwing};
use sukid_shared::items::{ItemKind, ItemUsage};
use sukid_shared::life::Life;
use sukid_shared::npc::NpcCaster;
use sukid_shared::obstacles;
use sukid_shared::player;
use sukid_shared::props::PropCaster;
use sukid_shared::protocol::{Position, Stance};
use sukid_shared::train::{self, CarDoors, CarPlace};

/// How much a blow shakes the camera of who strikes, when it lands and when it meets nothing; and
/// how much more a heavy one does.
const LANDED_SHAKE: f32 = 0.38;
const MISSED_SHAKE: f32 = 0.16;
const HEAVY_SHAKE: f32 = 0.2;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        land_blows
            .after(super::held_items::show_uses)
            .run_if(in_state(AppState::InGame)),
    );
}

/// The ways to strike.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Blow {
    /// A club swung across, from the right or back from the left.
    Slash { back: bool },
    /// Something heavy brought down from above.
    Smash,
    /// A fist, or whatever is in it.
    Punch { left: bool },
    /// The butt of a gun.
    Butt,
}

/// Where a wrist is, from the eyes, and where what it holds points, in the space of the view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Pose {
    pub wrist: Vec3,
    pub points: Vec3,
    /// Whether it's the left one.
    pub left: bool,
}

/// A place a wrist goes through: when, from 0 (the start of the blow) to 1, where, and where what it
/// holds points.
type Key = (f32, [f32; 3], [f32; 3]);

/// The place in a blow where it lands: the third.
const LANDS: usize = 2;

const SLASH: [Key; 5] = [
    (0.0, [0.26, -0.06, -0.26], [0.3, 1.0, 0.1]),
    (0.12, [0.34, 0.06, -0.18], [0.7, 0.8, 0.35]),
    (0.32, [0.06, -0.14, -0.48], [0.05, 0.12, -1.0]),
    (0.55, [-0.2, -0.32, -0.32], [-0.9, -0.35, -0.45]),
    (1.0, [0.2, -0.65, -0.05], [-0.1, -0.5, -0.9]),
];
const BACKSLASH: [Key; 5] = [
    (0.0, [0.02, -0.12, -0.34], [-0.5, 0.8, -0.2]),
    (0.12, [-0.14, -0.02, -0.28], [-0.9, 0.5, 0.05]),
    (0.32, [0.08, -0.14, -0.48], [-0.05, 0.1, -1.0]),
    (0.55, [0.4, -0.26, -0.3], [0.95, -0.2, -0.3]),
    (1.0, [0.36, -0.55, -0.15], [0.7, -0.6, -0.4]),
];
const SMASH: [Key; 5] = [
    (0.0, [0.2, 0.0, -0.28], [0.1, 1.0, -0.1]),
    (0.16, [0.18, 0.14, -0.16], [0.1, 0.8, 0.6]),
    (0.34, [0.06, -0.2, -0.48], [0.0, -0.1, -1.0]),
    (0.55, [0.04, -0.38, -0.4], [0.0, -0.6, -0.8]),
    (1.0, [0.14, -0.6, -0.2], [0.1, -0.9, -0.4]),
];
/// The right fist's: the left one's is its reflection.
const PUNCH: [Key; 5] = [
    (0.0, [0.2, -0.2, -0.26], [-0.1, 0.4, -1.0]),
    (0.12, [0.25, -0.17, -0.14], [-0.15, 0.4, -1.0]),
    (0.32, [0.03, -0.055, -0.44], [-0.25, 0.1, -1.0]),
    (0.55, [0.06, -0.08, -0.38], [-0.2, 0.15, -1.0]),
    (1.0, [0.24, -0.4, -0.2], [-0.1, 0.2, -1.0]),
];
const BUTT: [Key; 5] = [
    (0.0, [0.12, -0.2, -0.34], [-0.2, 0.2, -1.0]),
    (0.14, [0.24, -0.14, -0.2], [-0.6, 0.6, -0.5]),
    (0.32, [0.02, -0.1, -0.5], [-0.8, 0.6, 0.1]),
    (0.5, [0.0, -0.14, -0.46], [-0.8, 0.5, 0.0]),
    (1.0, [0.12, -0.26, -0.32], [-0.1, 0.0, -1.0]),
];

impl Blow {
    /// The blow struck with `item`, or bare hands, after `struck` others: clubs swing back, fists
    /// take turns.
    pub fn with(item: Option<ItemKind>, struck: u32) -> Self {
        let odd = !struck.is_multiple_of(2);
        match item {
            Some(ItemKind::Bat) => Self::Slash { back: odd },
            Some(ItemKind::Hammer) => Self::Smash,
            Some(ItemKind::Pistol | ItemKind::Rifle) => Self::Butt,
            Some(
                ItemKind::Spray(_)
                | ItemKind::Throat
                | ItemKind::Part
                | ItemKind::Camera
                | ItemKind::Flashlight,
            ) => Self::Punch { left: false },
            None => Self::Punch { left: odd },
        }
    }

    /// How long it's shown, in seconds: less than the rules make it last.
    pub fn duration(self) -> f32 {
        match self {
            Self::Slash { .. } | Self::Butt => 0.42,
            Self::Smash => 0.7,
            Self::Punch { .. } => 0.36,
        }
    }

    fn keys(self) -> &'static [Key; 5] {
        match self {
            Self::Slash { back: false } => &SLASH,
            Self::Slash { back: true } => &BACKSLASH,
            Self::Smash => &SMASH,
            Self::Punch { .. } => &PUNCH,
            Self::Butt => &BUTT,
        }
    }

    /// How long after its start it lands, in seconds.
    fn lands(self) -> f32 {
        self.keys()[LANDS].0 * self.duration()
    }

    /// Where the wrist is at `progress` (0 to 1) along it: it speeds up until it lands.
    pub fn pose(self, progress: f32) -> Pose {
        let keys = self.keys();
        let next = (keys.iter().position(|(at, ..)| *at > progress))
            .unwrap_or(keys.len() - 1)
            .max(1);
        let ((from, a, a_points), (to, b, b_points)) = (keys[next - 1], keys[next]);
        let t = ((progress - from) / (to - from)).clamp(0.0, 1.0);
        let t = match next {
            LANDS => t * t,
            _ => t * (2.0 - t),
        };
        let left = self == Self::Punch { left: true };
        let side = Vec3::new(if left { -1.0 } else { 1.0 }, 1.0, 1.0);
        let between = |a: [f32; 3], b: [f32; 3]| Vec3::from(a).lerp(Vec3::from(b), t) * side;
        Pose {
            wrist: between(a, b),
            points: between(a_points, b_points).normalize(),
            left,
        }
    }

    /// The sound of it through the air: the heavier, the lower.
    pub fn whoosh(self) -> PlaySound {
        let speed = match self {
            Self::Slash { .. } => 1.0,
            Self::Smash => 0.72,
            Self::Butt => 0.9,
            Self::Punch { .. } => 1.3,
        };
        PlaySound::new(SoundEffect::Swing).with_speed(speed)
    }
}

/// A blow on its way, on who strikes it.
#[derive(Component, Clone, Copy, Debug)]
pub(super) struct Striking {
    /// When it lands, in seconds.
    left: f32,
    blow: Blow,
    usage: ItemUsage,
    direction: Vec3,
}

impl Striking {
    pub fn new(blow: Blow, usage: ItemUsage, direction: Vec3) -> Self {
        Self {
            left: blow.lands(),
            blow,
            usage,
            direction,
        }
    }
}

/// What a blow meets.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Met {
    /// Someone: `wounds` shows it, once the server says so.
    Body,
    /// Something, which sounds so, this fast.
    Thing(SoundEffect, f32),
    /// The city: dust comes off it.
    Wall,
}

/// Finds what a blow meets, as the server does (`hit_with_items`).
#[derive(SystemParam)]
struct Meeting<'w, 's> {
    arena: Res<'w, Arena>,
    doors: Query<'w, 's, (Entity, &'static Door, &'static DoorSwing)>,
    cars: Query<'w, 's, (&'static CarPlace, &'static CarDoors)>,
    props: PropCaster<'w, 's>,
    creatures: NpcCaster<'w, 's>,
    bodies: Bodies<'w, 's>,
}

impl Meeting<'_, '_> {
    /// The first thing on the way of `striker`'s blow from `eye`, and how far it is.
    fn first(&self, striker: Entity, eye: Vec3, blow: &Striking) -> Option<(f32, Met)> {
        let Striking {
            usage, direction, ..
        } = *blow;
        let wall = self.arena.raycast(eye, direction, usage.range);
        let range = wall.unwrap_or(usage.range);
        let doorways = self.arena.doors();
        let door = doors::nearest(self.doors.iter(), doorways, eye, direction, range);
        let door = door.map(|(door, distance)| {
            let style = (self.doors.get(door).ok())
                .and_then(|(_, door, _)| doorways.get(usize::from(door.0)))
                .map_or(DoorStyle::Flat, |doorway| doorway.style);
            (distance, door_sound(style))
        });
        let cars = self.cars.iter().map(|(place, doors)| ((), place, doors));
        let car = train::nearest(cars, eye, direction, range)
            .map(|(_, distance)| (distance, Met::Thing(SoundEffect::ImpactMetal, 0.8)));
        // Nothing beyond a wall, a door or a car is within reach.
        let solid = [wall.map(|wall| (wall, Met::Wall)), door, car];
        let solid = nearest(solid);
        let range = solid.map_or(range, |(distance, _)| distance);
        let prop = (self.props).cast_through(eye, direction, range, usage.radius, None);
        let prop = prop.map(|hit| {
            let (effect, speed) = sound_of(hit.kind);
            (hit.distance, Met::Thing(effect, speed))
        });
        let creature = (self.creatures).cast(eye, direction, range, usage.radius);
        let creature = creature.map(|hit| (hit.distance, Met::Body));
        let body = (self.bodies.iter())
            .filter(|(entity, .., life)| *entity != striker && life.is_none_or(Life::is_alive))
            .filter_map(|(_, feet, stance, _)| {
                obstacles::cast_body(feet.0, *stance, eye, direction, range, usage.radius)
            })
            .min_by(f32::total_cmp)
            .map(|distance| (distance, Met::Body));
        nearest([body, creature, prop, solid])
    }
}

fn nearest<const N: usize>(met: [Option<(f32, Met)>; N]) -> Option<(f32, Met)> {
    (met.into_iter().flatten()).min_by(|(a, _), (b, _)| a.total_cmp(b))
}

fn door_sound(style: DoorStyle) -> Met {
    match style {
        DoorStyle::Flat | DoorStyle::Plank => Met::Thing(SoundEffect::ImpactWood, 0.9),
        DoorStyle::Entrance | DoorStyle::Glazed | DoorStyle::Garage | DoorStyle::Hatch => {
            Met::Thing(SoundEffect::ImpactMetal, 0.85)
        }
        DoorStyle::Blast => Met::Thing(SoundEffect::ImpactMetal, 0.6),
    }
}

/// Lands the blows on their way: heard and seen on what they meet, felt by who strikes.
fn land_blows(
    time: Res<Time>,
    mut strikers: Query<(
        Entity,
        &mut Striking,
        &Position,
        &Stance,
        Option<&Life>,
        Has<Controlled>,
    )>,
    camera: Single<&Transform, With<PlayerCamera>>,
    meeting: Meeting,
    mut shake: ResMut<CameraShake>,
    mut effects: Effects,
    mut commands: Commands,
) {
    for (striker, mut blow, feet, stance, life, is_local) in &mut strikers {
        blow.left -= time.delta_secs();
        if blow.left > 0.0 {
            continue;
        }
        commands.entity(striker).remove::<Striking>();
        if !life.is_none_or(Life::is_alive) {
            continue;
        }
        let eye = player::eye_position(feet.0, *stance);
        let met = meeting.first(striker, eye, &blow);
        if is_local {
            let heavy = if blow.blow == Blow::Smash {
                HEAVY_SHAKE
            } else {
                0.0
            };
            match met {
                Some(_) => {
                    shake.add(LANDED_SHAKE + heavy);
                    commands.trigger(Rumble::Blow);
                }
                None => shake.add(MISSED_SHAKE + heavy / 2.0),
            }
        }
        let Some((distance, met)) = met else {
            continue;
        };
        let at = eye + blow.direction * distance;
        let sound = match met {
            Met::Body => continue,
            Met::Thing(effect, speed) => PlaySound::new(effect).with_speed(speed),
            Met::Wall => {
                effects.dust(at, blow.direction);
                PlaySound::new(SoundEffect::HitWall)
            }
        };
        let volume = distance_volume(camera.translation, at);
        if volume > 0.0 {
            commands.trigger(sound.with_volume(volume).at(at));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sukid_shared::config::TICK_DURATION;
    use sukid_shared::items;

    fn blows() -> impl Iterator<Item = (Option<ItemKind>, Blow)> {
        let hands = ItemKind::ALL.map(Some).into_iter().chain([None]);
        hands.flat_map(|item| [0, 1].map(|struck| (item, Blow::with(item, struck))))
    }

    #[test]
    fn blows_are_over_before_the_next_and_land_early() {
        for (item, blow) in blows() {
            let cooldown = items::blow(item).cooldown as f32 * TICK_DURATION.as_secs_f32();
            assert!(blow.duration() < cooldown, "{item:?}");
            // The server hurts at once: later than this would look late.
            assert!(blow.lands() < 0.25, "{item:?}");
        }
    }

    #[test]
    fn a_blow_lands_in_front_at_arm_s_length_under_the_crosshair() {
        for (item, blow) in blows() {
            let lands = blow.keys()[LANDS].0;
            let (start, struck) = (blow.pose(0.0), blow.pose(lands));
            assert!(struck.wrist.z < start.wrist.z - 0.1, "{item:?}");
            assert!(struck.wrist.x.abs() < 0.1 && struck.wrist.y < 0.0);
        }
    }

    #[test]
    fn fists_take_turns_and_clubs_swing_back() {
        let hands = [0, 1].map(|struck| Blow::with(None, struck).pose(0.0));
        assert!(hands[0].wrist.x > 0.0 && !hands[0].left);
        assert!(hands[1].wrist.x < 0.0 && hands[1].left);
        let bat = [0, 1].map(|struck| Blow::with(Some(ItemKind::Bat), struck));
        assert_ne!(bat[0], bat[1]);
    }
}
