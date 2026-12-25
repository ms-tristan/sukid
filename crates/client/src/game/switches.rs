//! The junctions' switches (see [`sukid_shared::train::Switch`]): as one is set, the lever of its
//! stand leans over with a clunk, and its two blades, the ends of the rails between those of the other
//! way, slide across and strike home: one against its rail, the other clear of it.
//!
//! The introduction's levers are the same, pulled once and for all.

use super::draw_distance::DrawDistance;
use super::models::{self, ModelStyle, PartAssets};
use crate::AppState;
use crate::audio::{PlaySound, SoundEffect, distance_volume};
use bevy::prelude::*;
use sukid_shared::arena::Arena;
use sukid_shared::city::tunnel::BLADE;
use sukid_shared::introduction::Levers;
use sukid_shared::train::Points;

/// How far the lever leans to either side, in radians.
const LEVER_LEAN: f32 = 0.5;
/// Where it turns, on its stand.
const LEVER_PIVOT: Vec3 = Vec3::new(-0.19, 0.3, 0.0);
/// How far the tip of a blade set aside is from its rail, in meters.
const BLADE_GAP: f32 = 0.18;
/// How long a switch takes to move, in seconds: a pull, and the blades strike.
const THROW_TIME: f32 = 0.45;

/// The models of a stand, of its lever and of a blade.
#[derive(Resource)]
struct SwitchModels([Vec<PartAssets>; 3]);

impl FromWorld for SwitchModels {
    fn from_world(world: &mut World) -> Self {
        let lever = models::lever().into_iter().map(|part| part.scaled(1.8));
        Self(
            [
                models::switch_stand(),
                lever.collect(),
                models::switch_blade(),
            ]
            .map(|parts| models::prepare(parts, world)),
        )
    }
}

/// What is drawn of a switch: its stand, its blades.
#[derive(Component, Clone)]
struct Drawn;

/// What sets something turning: a switch, or a lever of the introduction, by its index.
#[derive(Clone, Copy)]
enum Pulled {
    Switch(usize),
    Lever(usize),
}

/// What turns as a switch is set: which switch, how it is turned straight on, then set onto the
/// branch, and how far it is from the one to the other, from 0 to 1.
#[derive(Component)]
struct Turning {
    by: Pulled,
    turns: [Quat; 2],
    now: f32,
}

impl Turning {
    fn new(by: Pulled, turns: [Quat; 2]) -> Self {
        let now = 0.0;
        Self { by, turns, now }
    }
}

/// Marks what strikes home at the end of its move: the first blade of each switch, for both.
#[derive(Component)]
struct Strikes;

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<SwitchModels>();
    app.add_systems(
        Update,
        (draw, clunk, heave, turn)
            .chain()
            .run_if(in_state(AppState::InGame))
            .run_if(resource_exists::<Arena>),
    );
}

fn draw(
    arena: Res<Arena>,
    drawn: Query<Entity, With<Drawn>>,
    models: Res<SwitchModels>,
    mut commands: Commands,
) {
    if !arena.is_changed() && !drawn.is_empty() {
        return;
    }
    for old in &drawn {
        commands.entity(old).despawn();
    }
    let [stand_model, lever_model, blade_model] = &models.0;
    let style = ModelStyle::default();
    let shown = (
        Drawn,
        DespawnOnExit(AppState::InGame),
        Visibility::default(),
    );
    let switches = arena.rails().switches().iter().enumerate();
    let switches = switches.map(|(index, at)| (Pulled::Switch(index), at.stand(), at.side));
    let levers = (arena.introduction().into_iter())
        .flat_map(|site| site.stands())
        .enumerate()
        .map(|(index, at)| (Pulled::Lever(index), at, 1.0));
    for (by, at, side) in switches.chain(levers) {
        let stand = commands
            .spawn((
                Name::new("Switch"),
                shown.clone(),
                at,
                DrawDistance::of_size(1.0),
            ))
            .id();
        models::attach(&mut commands, stand, stand_model, &style);
        let turns = [-1.0, 1.0].map(|way| Quat::from_rotation_x(way * side * LEVER_LEAN));
        let lever = commands
            .spawn((
                ChildOf(stand),
                Turning::new(by, turns),
                Transform::from_translation(LEVER_PIVOT).with_rotation(turns[0]),
                Visibility::default(),
            ))
            .id();
        models::attach(&mut commands, lever, lever_model, &style);
    }
    for (switch, at) in arena.rails().switches().iter().enumerate() {
        for (way, [heel, tip]) in at.blades.into_iter().enumerate() {
            let set = Quat::from_rotation_arc(Vec3::X, (tip - heel).normalize());
            // Off its rail, both towards the middle of the track: opposite ways.
            let aside = at.side * [1.0, -1.0][way] * (BLADE_GAP / BLADE).asin();
            let off = Quat::from_rotation_y(-aside) * set;
            let turns = if way == 0 { [set, off] } else { [off, set] };
            let blade = commands
                .spawn((
                    Name::new("Switch blade"),
                    shown.clone(),
                    Turning::new(Pulled::Switch(switch), turns),
                    Transform::from_translation(heel).with_rotation(turns[0]),
                    DrawDistance::of_size(1.0),
                ))
                .id();
            if way == 0 {
                commands.entity(blade).insert(Strikes);
            }
            models::attach(&mut commands, blade, blade_model, &style);
        }
    }
}

/// Moves what turns to where its switch is set: at once what was set when the player came.
fn turn(
    time: Res<Time>,
    points: Query<Ref<Points>>,
    levers: Query<Ref<Levers>>,
    mut turning: Query<(&mut Turning, &mut Transform, Has<Strikes>)>,
    listener: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    mut commands: Commands,
) {
    let (points, levers) = (points.iter().next(), levers.iter().next());
    for (mut turning, mut transform, strikes) in &mut turning {
        // Where it is set, and whether it was so when the player came.
        let set = match turning.by {
            Pulled::Switch(index) => {
                (points.as_ref()).map(|points| (points.is_set(index), points.is_added()))
            }
            Pulled::Lever(index) => {
                (levers.as_ref()).map(|levers| (levers.is_pulled(index), levers.is_added()))
            }
        };
        let Some((set, is_added)) = set else {
            continue;
        };
        let target = f32::from(u8::from(set));
        let left = target - turning.now;
        if left == 0.0 {
            continue;
        }
        let step = time.delta_secs() / THROW_TIME;
        let there = is_added || left.abs() <= step;
        turning.now = match there {
            true => target,
            false => turning.now + step.copysign(left),
        };
        transform.rotation = turning.turns[0].lerp(turning.turns[1], turning.now);
        if there && strikes && !is_added {
            let at = transform.translation;
            play(&mut commands, &listener, SoundEffect::RailClack, at, 0.8);
        }
    }
}

/// A lever clunks as it is pulled: not those that were when the player came.
fn clunk(
    arena: Res<Arena>,
    points: Query<Ref<Points>>,
    listener: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    mut heard: Local<Points>,
    mut commands: Commands,
) {
    let Some(points) = points.iter().next().filter(DetectChanges::is_changed) else {
        return;
    };
    for (index, switch) in arena.rails().switches().iter().enumerate() {
        if !points.is_added() && points.is_set(index) != heard.is_set(index) {
            let at = switch.stand().translation + Vec3::Y * 0.5;
            play(&mut commands, &listener, SoundEffect::ImpactMetal, at, 0.7);
        }
    }
    *heard = Points::clone(&points);
}

/// A lever of the introduction, heavier.
fn heave(
    arena: Res<Arena>,
    levers: Query<Ref<Levers>>,
    listener: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    mut heard: Local<Levers>,
    mut commands: Commands,
) {
    let changed = levers.iter().next().filter(DetectChanges::is_changed);
    let (Some(levers), Some(site)) = (changed, arena.introduction()) else {
        return;
    };
    for (index, stand) in site.stands().enumerate() {
        if !levers.is_added() && levers.is_pulled(index) && !heard.is_pulled(index) {
            let at = stand.translation + Vec3::Y * 0.5;
            play(&mut commands, &listener, SoundEffect::Lever, at, 1.0);
        }
    }
    *heard = *levers;
}

/// A mechanism heard at `at`.
pub(super) fn play(
    commands: &mut Commands,
    listener: &Option<Single<&GlobalTransform, With<SpatialListener>>>,
    effect: SoundEffect,
    at: Vec3,
    speed: f32,
) {
    let volume = listener
        .as_ref()
        .map_or(0.0, |ear| distance_volume(ear.translation(), at));
    if volume > 0.0 {
        commands.trigger(
            PlaySound::new(effect)
                .at(at)
                .with_volume(volume)
                .with_speed(speed),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::time::Duration;

    #[derive(Resource, Default)]
    struct Struck(usize);

    #[test]
    fn a_switch_set_slides_across_and_strikes_once_not_when_a_player_comes() {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<Struck>()
            .add_systems(Update, turn)
            .add_observer(|_: On<PlaySound>, mut struck: ResMut<Struck>| struck.0 += 1);
        app.world_mut()
            .spawn((GlobalTransform::default(), SpatialListener::default()));
        let turns = [Quat::IDENTITY, Quat::from_rotation_y(0.04)];
        let blade = app
            .world_mut()
            .spawn((
                Turning::new(Pulled::Switch(0), turns),
                Transform::default(),
                Strikes,
            ))
            .id();
        // Set before the player came: there at once, in silence.
        let points = app.world_mut().spawn(Points(vec![true])).id();
        let mut after = |seconds: f32, set: Option<bool>| {
            if let Some(set) = set {
                app.world_mut().entity_mut(points).insert(Points(vec![set]));
            }
            let step = Duration::from_secs_f32(seconds);
            app.world_mut().resource_mut::<Time>().advance_by(step);
            app.update();
            let now = app.world().get::<Turning>(blade).unwrap().now;
            (now, app.world().resource::<Struck>().0)
        };
        assert_eq!(after(0.01, None), (1.0, 0));
        // Set back, it takes its time, then strikes.
        let (now, struck) = after(THROW_TIME / 2.0, Some(false));
        assert!((now - 0.5).abs() < 1e-3 && struck == 0, "{now} {struck}");
        assert_eq!(after(THROW_TIME, None), (0.0, 1));
        assert_eq!(after(THROW_TIME, None), (0.0, 1));
    }
}
