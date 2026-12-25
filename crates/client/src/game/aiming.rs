//! What the local player aims at.
//!
//! The crosshair is in the middle of the screen, and the camera is in the player's head, a few
//! centimeters from where the rules put its eyes (it follows the animated head, on a sphere around
//! it: see [`super::camera`]). The player aims from its eyes at whatever is under the crosshair.
//! The server only gets that direction, and looks from the player's eyes too, so it never depends
//! on the client's camera.

use super::camera::PlayerCamera;
use super::players::LocalPlayer;
use crate::AppState;
use bevy::ecs::system::SystemParam;
use bevy::math::ops;
use bevy::prelude::*;
use sukid_shared::aim::Aim;
use sukid_shared::arena::Arena;
use sukid_shared::doors::{self, Door, DoorSwing};
use sukid_shared::introduction::{Levers, used_lever};
use sukid_shared::life::Life;
use sukid_shared::map::Map;
use sukid_shared::npc::{NpcCaster, NpcHit, petted};
use sukid_shared::obstacles;
use sukid_shared::player;
use sukid_shared::props::{Grabbed, PropCaster, PropHit, PropKind};
use sukid_shared::protocol::{PlayerId, Position, Stance};
use sukid_shared::train::{self, CarDoors, CarPlace, Points, used_switch};
use sukid_shared::uses::{SwitchedOff, Usage};

/// Where the player aims when there's nothing under the crosshair, in meters.
const MAX_AIM_DISTANCE: f32 = 100.0;

/// What the local player could act on, as the server would decide it.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Target {
    #[default]
    Nothing,
    /// Within reach.
    Prop(PropHit),
    /// A creature to pet, within reach.
    Creature(NpcHit),
    /// The lever of a junction's switch, within reach: which way it is set, 0 straight on, 1 to a
    /// branch on the right, -1 on the left.
    Switch(i8),
    /// A lever of the introduction, not pulled yet, within reach.
    Lever,
    /// A prop that can be used, within reach.
    Usable(PropHit, Use),
    /// An engine mount with nothing on it, and whether the engine to find is up in a town (see the
    /// server's `mission.rs`), or down in the stations.
    EmptyMount { in_town: bool },
    /// The player already holds a prop.
    Grabbing,
}

/// What using a prop would do to it, as it is now (see [`sukid_shared::uses`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Use {
    MoveLever,
    SwitchOn,
    SwitchOff,
}

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Target>();
    app.add_systems(
        Update,
        find_target
            .run_if(in_state(AppState::InGame))
            .run_if(resource_exists::<Arena>),
    );
}

fn find_target(aiming: Aiming, mut target: ResMut<Target>) {
    target.set_if_neq(aiming.target());
}

/// Every player, where this client shows it: to stop lines at their bodies.
pub(super) type Bodies<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static Position,
        &'static Stance,
        Option<&'static Life>,
    ),
    With<PlayerId>,
>;

/// How far along the line from `origin` along `direction` the first living player's body is, but
/// `except`'s (the one the line starts from), up to `range`. The server judges shots the same
/// way, where the shooter saw the others.
pub(super) fn first_body(
    bodies: &Bodies,
    except: Entity,
    origin: Vec3,
    direction: Vec3,
    range: f32,
) -> Option<f32> {
    bodies
        .iter()
        .filter(|(entity, .., life)| *entity != except && life.is_none_or(|life| life.is_alive()))
        .filter_map(|(_, feet, stance, _)| {
            obstacles::cast_body(feet.0, *stance, origin, direction, range, 0.0)
        })
        .min_by(f32::total_cmp)
}

/// Works out where the local player aims.
#[derive(SystemParam)]
pub(super) struct Aiming<'w, 's> {
    camera: Query<'w, 's, &'static Transform, With<PlayerCamera>>,
    player: Query<
        'w,
        's,
        (
            Entity,
            &'static PlayerId,
            &'static Position,
            &'static Stance,
        ),
        LocalPlayer,
    >,
    grabbed: Query<'w, 's, &'static Grabbed>,
    props: PropCaster<'w, 's>,
    doors: Query<'w, 's, (Entity, &'static Door, &'static DoorSwing)>,
    arena: Res<'w, Arena>,
    bodies: Bodies<'w, 's>,
    creatures: NpcCaster<'w, 's>,
    cars: Query<'w, 's, (&'static CarPlace, &'static CarDoors)>,
    points: Query<'w, 's, &'static Points>,
    levers: Query<'w, 's, &'static Levers>,
    states: Query<'w, 's, (&'static Position, Has<SwitchedOff>), With<PropKind>>,
    map: Res<'w, Map>,
}

impl Aiming<'_, '_> {
    /// Where the local player aims, if it's in the game.
    pub fn aim(&self) -> Option<Aim> {
        let (camera, eye) = self.viewpoints()?;
        let (me, ..) = self.player.single().ok()?;
        let crosshair = Crosshair::new(camera, eye);
        let point = match self.held_distance() {
            // The held prop follows the crosshair: it must not be what the player aims at.
            Some(distance) => crosshair.point_at_distance(distance),
            None => crosshair.point_on_surface(
                &self.props,
                &self.bodies,
                &self.creatures,
                self.door_distance(&crosshair),
                me,
            ),
        };
        Some(Aim::from_direction(point - eye))
    }

    fn target(&self) -> Target {
        if self.held_distance().is_some() {
            return Target::Grabbing;
        }
        // Through the encoded aim: that's the only one the server knows.
        let Some(((_, eye), aim)) = self.viewpoints().zip(self.aim()) else {
            return Target::Nothing;
        };
        let prop = self.props.target(eye, aim);
        match petted(self.creatures.target(eye, aim), prop) {
            Some(creature) => Target::Creature(creature),
            None => (self.switch(eye, aim, prop.map(|prop| prop.distance)))
                .or_else(|| self.lever(eye, aim, prop.map(|prop| prop.distance)))
                .or(prop.map(|prop| match self.usage(prop) {
                    Some(usage) => Target::Usable(prop, usage),
                    None => Target::Prop(prop),
                }))
                .or_else(|| self.empty_mount(eye, aim))
                .unwrap_or_default(),
        }
    }

    /// What using a prop would do, if it can be used now: an engine, only on a car's mount.
    fn usage(&self, prop: PropHit) -> Option<Use> {
        let usage = prop.kind.usage()?;
        let (position, is_off) = self.states.get(prop.entity).ok()?;
        match usage {
            Usage::Lever => (self.cars.iter())
                .any(|(place, _)| train::on_engine_mount(place, position.0))
                .then_some(Use::MoveLever),
            Usage::Switch if is_off => Some(Use::SwitchOn),
            Usage::Switch => Some(Use::SwitchOff),
        }
    }

    /// The engine mount of the car the player is in, if it looks at it, no prop in front of it.
    fn empty_mount(&self, eye: Vec3, aim: Aim) -> Option<Target> {
        let (place, _) = self.cars.iter().find(|(place, _)| place.holds(eye))?;
        train::cast_engine_mount(place, eye, aim.direction(), player::REACH)?;
        // The introduction leaves it to be found.
        let introduction = self.arena.introduction();
        if introduction.is_some_and(|site| site.contains(place.position)) {
            return None;
        }
        let in_town = (self.map.props.iter()).any(|prop| prop.kind == PropKind::Engine);
        Some(Target::EmptyMount { in_town })
    }

    /// The switch whose lever the player aims at, nearer than the prop it does, if any.
    fn switch(&self, eye: Vec3, aim: Aim, prop: Option<f32>) -> Option<Target> {
        let index = used_switch(&self.arena, self.cars.iter(), eye, aim.direction(), prop)?;
        let side = self.arena.rails().switches().get(index)?.side as i8;
        let set = self.points.iter().any(|points| points.is_set(index));
        Some(Target::Switch(if set { side } else { 0 }))
    }

    /// The introduction's lever the player aims at, nearer than the prop it does, if any.
    fn lever(&self, eye: Vec3, aim: Aim, prop: Option<f32>) -> Option<Target> {
        let levers = *self.levers.single().ok()?;
        let direction = aim.direction();
        used_lever(&self.arena, levers, self.cars.iter(), eye, direction, prop)?;
        Some(Target::Lever)
    }

    /// The camera, as it was when the player last saw the crosshair, and the player's eyes.
    fn viewpoints(&self) -> Option<(&Transform, Vec3)> {
        let camera = self.camera.single().ok()?;
        let (_, _, feet, stance) = self.player.single().ok()?;
        Some((camera, player::eye_position(feet.0, *stance)))
    }

    /// How far along the crosshair's line the first door is, if any: a closed door is aimed at,
    /// not what stands behind it (the eyes are a little off the camera: aiming beyond the door
    /// would aim from them past its edge).
    fn door_distance(&self, crosshair: &Crosshair) -> Option<f32> {
        doors::nearest(
            self.doors.iter(),
            self.arena.doors(),
            crosshair.start,
            crosshair.direction,
            MAX_AIM_DISTANCE,
        )
        .map(|(_, distance)| distance)
    }

    /// How far from its eyes the player holds a prop, if it does.
    fn held_distance(&self) -> Option<f32> {
        let (_, id, ..) = self.player.single().ok()?;
        self.grabbed
            .iter()
            .find(|grabbed| grabbed.by == id.0)
            .map(|grabbed| grabbed.distance)
    }
}

/// The line that the crosshair covers, starting next to the player's eyes: what is between the
/// camera and the player isn't aimed at.
struct Crosshair {
    start: Vec3,
    direction: Vec3,
    eye: Vec3,
}

impl Crosshair {
    fn new(camera: &Transform, eye: Vec3) -> Self {
        let direction = *camera.forward();
        let along = (eye - camera.translation).dot(direction).max(0.0);
        Self {
            start: camera.translation + direction * along,
            direction,
            eye,
        }
    }

    /// The first point of the line on a prop, a player (but `me`), a creature, a door (`door`
    /// meters along it) or the city.
    fn point_on_surface(
        &self,
        props: &PropCaster,
        bodies: &Bodies,
        creatures: &NpcCaster,
        door: Option<f32>,
        me: Entity,
    ) -> Vec3 {
        let length = props.line_length(self.start, self.direction, MAX_AIM_DISTANCE);
        let length = door.map_or(length, |door| door.min(length));
        let length = first_body(bodies, me, self.start, self.direction, length).unwrap_or(length);
        let length = creatures
            .cast(self.start, self.direction, length, 0.0)
            .map_or(length, |hit| hit.distance);
        self.start + self.direction * length
    }

    /// The point of the line at some distance from the eyes (or the closest to it).
    fn point_at_distance(&self, distance: f32) -> Vec3 {
        let gap = self.start.distance_squared(self.eye);
        let along = ops::sqrt((distance * distance - gap).max(0.0));
        self.start + self.direction * along
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A camera behind the right shoulder of a player looking towards `-Z`.
    fn crosshair() -> Crosshair {
        let eye = Vec3::Y * 1.6;
        let camera = Transform::from_xyz(0.6, 1.5, 4.0);
        Crosshair::new(&camera, eye)
    }

    #[test]
    fn the_line_starts_next_to_the_eyes() {
        let crosshair = crosshair();
        assert!(crosshair.start.distance(Vec3::new(0.6, 1.5, 0.0)) < 1e-5);
        // A camera ahead of the player doesn't look back.
        let ahead = Transform::from_xyz(0.0, 1.6, -2.0);
        let crosshair = Crosshair::new(&ahead, Vec3::Y * 1.6);
        assert_eq!(crosshair.start, ahead.translation);
    }

    #[test]
    fn held_props_stay_at_their_distance_under_the_crosshair() {
        let crosshair = crosshair();
        let point = crosshair.point_at_distance(2.5);
        assert!((point.distance(crosshair.eye) - 2.5).abs() < 1e-4);
        assert!((point.x - 0.6).abs() < 1e-5 && (point.y - 1.5).abs() < 1e-5);
        // Closer than the line gets: the closest point.
        assert_eq!(crosshair.point_at_distance(0.1), crosshair.start);
    }

    #[test]
    fn the_player_aims_at_the_prop_or_the_ground_under_the_crosshair() {
        use bevy::ecs::system::RunSystemOnce;
        use sukid_shared::map::LoadMap;
        use sukid_shared::props::{PropKind, PropPlugin};
        use sukid_shared::protocol::Orientation;

        let mut app = App::new();
        app.add_plugins(PropPlugin);
        LoadMap(Map::town_square()).apply(app.world_mut());
        app.world_mut().spawn((
            PropKind::Crate,
            Position(Vec3::new(0.6, 1.5, -5.0)),
            Orientation::default(),
        ));
        app.world_mut().flush();
        let me = app.world_mut().spawn_empty().id();
        let mut point = |camera: Transform| {
            app.world_mut()
                .run_system_once(
                    move |props: PropCaster, bodies: Bodies, creatures: NpcCaster| {
                        Crosshair::new(&camera, Vec3::Y * 1.6)
                            .point_on_surface(&props, &bodies, &creatures, None, me)
                    },
                )
                .unwrap()
        };
        let on_crate = point(Transform::from_xyz(0.6, 1.5, 4.0));
        assert!(
            on_crate.distance(Vec3::new(0.6, 1.5, -4.6)) < 1e-3,
            "{on_crate}"
        );
        let camera = Transform::from_xyz(0.6, 3.0, 4.0);
        // The square is raised.
        let ground = Vec3::new(3.0, 0.15, -3.0);
        let on_ground = point(camera.looking_at(ground, Vec3::Y));
        assert!(on_ground.distance(ground) < 1e-3, "{on_ground}");
        let nothing = point(camera.looking_at(Vec3::new(0.6, 9.0, 0.0), Vec3::Y));
        assert!(nothing.length() > 50.0, "{nothing}");
    }
}
