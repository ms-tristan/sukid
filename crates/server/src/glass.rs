//! The glass of the map, which breaks (see [`sukid_shared::glass`]): one entity holds which panes
//! are broken, for every client to see. What breaks them is in [`crate::combat`]: the shots and
//! blows that go through them, and blasts. A car's are its own (see [`CarDoors::broken`]).
//!
//! A whole window stops props as a body of its own, which goes with its glass.

use avian3d::prelude::{Collider, Position as BodyPosition, RigidBody, Rotation as BodyRotation};
use bevy::prelude::*;
use lightyear::prelude::*;
use sukid_shared::arena::Arena;
use sukid_shared::explosions::BLAST_RADIUS;
use sukid_shared::glass::{BEHIND_SURFACE, BrokenPanes, Window};
use sukid_shared::train::{self, CarDoors};

/// How far around a blast glass breaks, in meters.
pub(crate) const SHATTERING: f32 = BLAST_RADIUS * 0.8;

/// Panes of a car breaking: the bits of all those broken then.
#[derive(Message, Clone, Copy, Debug)]
pub(crate) struct CarBreaks {
    pub car: Entity,
    pub panes: u32,
}

/// A whole window of the city, by its pane.
#[derive(Component)]
struct WholeWindow(usize);

pub(crate) fn plugin(app: &mut App) {
    app.add_message::<CarBreaks>();
    app.add_systems(
        PreUpdate,
        glaze.run_if(resource_exists_and_changed::<Arena>),
    );
    app.add_systems(FixedUpdate, (open_windows, break_cars));
}

/// The map's panes, whole: one entity for all of them.
fn glaze(
    arena: Res<Arena>,
    glazing: Query<Entity, Or<(With<BrokenPanes>, With<WholeWindow>)>>,
    mut commands: Commands,
) {
    for old in &glazing {
        commands.entity(old).despawn();
    }
    if arena.panes().is_empty() {
        return;
    }
    commands.spawn((
        Name::new("Glazing"),
        BrokenPanes::default(),
        Replicate::to_clients(NetworkTarget::All),
    ));
    for window in arena.windows() {
        commands.spawn(whole(window));
    }
}

fn whole(window: &Window) -> impl Bundle {
    (
        Name::new("Window"),
        WholeWindow(window.pane),
        RigidBody::Static,
        Collider::cuboid(window.size.x, window.size.y, window.size.z),
        BodyPosition(window.center),
        BodyRotation(Quat::from_rotation_y(window.yaw)),
    )
}

/// Makes whole again the broken panes `within` says, by where their middles are.
pub(crate) fn mend(
    arena: &Arena,
    broken: &mut BrokenPanes,
    within: impl Fn(Vec3) -> bool,
    commands: &mut Commands,
) {
    for (index, pane) in arena.panes().iter().enumerate() {
        if !broken.is_broken(index) || !within(pane.center) {
            continue;
        }
        broken.mend(index);
        if let Some(window) = arena.windows().iter().find(|window| window.pane == index) {
            commands.spawn(whole(window));
        }
    }
}

/// Lets props through the windows just broken.
fn open_windows(
    glazing: Query<&BrokenPanes, Changed<BrokenPanes>>,
    windows: Query<(Entity, &WholeWindow)>,
    mut commands: Commands,
) {
    for broken in &glazing {
        for (window, _) in windows.iter().filter(|(_, w)| broken.is_broken(w.0)) {
            commands.entity(window).despawn();
        }
    }
}

/// Breaks the cars' panes.
fn break_cars(
    mut breaks: MessageReader<CarBreaks>,
    mut cars: Query<(&mut CarDoors, &mut Collider)>,
) {
    for CarBreaks { car, panes } in breaks.read() {
        if let Ok((mut doors, mut collider)) = cars.get_mut(*car) {
            doors.broken |= panes;
            *collider = train::body(*doors);
        }
    }
}

/// The whole panes a shot or a blow goes through, from `origin` along `direction` (a unit vector),
/// up to `stop` meters, where it hits something, and a little behind the city's surface `wall`
/// meters away, if it meets the city (the glass is in its wall).
pub(crate) fn along(
    arena: &Arena,
    broken: &BrokenPanes,
    origin: Vec3,
    direction: Vec3,
    stop: f32,
    wall: Option<f32>,
) -> Vec<usize> {
    let reach = wall.map_or(stop, |wall| stop.min(wall + BEHIND_SURFACE));
    arena
        .panes()
        .iter()
        .enumerate()
        .filter(|(index, pane)| {
            !broken.is_broken(*index) && pane.cast(origin, direction, reach).is_some()
        })
        .map(|(index, _)| index)
        .collect()
}

/// The whole panes a blast at `at` reaches.
pub(crate) fn around(arena: &Arena, broken: &BrokenPanes, at: Vec3) -> Vec<usize> {
    arena
        .panes()
        .iter()
        .enumerate()
        .filter(|(index, pane)| {
            let reach = SHATTERING + pane.half.max_element();
            !broken.is_broken(*index) && pane.center.distance(at) < reach
        })
        .map(|(index, _)| index)
        .collect()
}

/// Breaks `panes`: the component only changes, and is sent again, if there are some.
pub(crate) fn shatter(glazing: &mut Query<&mut BrokenPanes>, panes: &[usize]) {
    if panes.is_empty() {
        return;
    }
    if let Ok(mut broken) = glazing.single_mut() {
        for &pane in panes {
            broken.break_pane(pane);
        }
    }
}
