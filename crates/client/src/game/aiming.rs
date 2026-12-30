//! What the local player aims at.
//!
//! The crosshair is in the middle of the screen, and the camera is in the player's head, a few
//! centimeters from where the rules put its eyes (it follows the animated head, on a sphere around
//! it: see [`super::camera`]). The player aims from its eyes at whatever is under the crosshair.
//! The server only gets that direction, and looks from the player's eyes too, so it never depends
//! on the client's camera.

use super::camera::PlayerCamera;
use super::players::LocalPlayer;
use super::trains::ridden;
use crate::AppState;
use bevy::ecs::system::SystemParam;
use bevy::math::ops;
use bevy::prelude::*;
use lightyear::prelude::PeerId;
use sukid_shared::aim::Aim;
use sukid_shared::arena::Arena;
use sukid_shared::battery::{self, Charger, Power};
use sukid_shared::city::tunnel;
use sukid_shared::doors::{self, Door, DoorSwing};
use sukid_shared::introduction::{Levers, used_lever};
use sukid_shared::items::Salvage;
use sukid_shared::life::Life;
use sukid_shared::map::Map;
use sukid_shared::npc::{NpcCaster, NpcHit, NpcKind, petted};
use sukid_shared::obstacles;
use sukid_shared::player;
use sukid_shared::props::{Grabbed, PropCaster, PropHit, PropKind};
use sukid_shared::protocol::{FramePosition, PlayerId, Position, Stance};
use sukid_shared::ragdoll::{Corpse, Remains};
use sukid_shared::train::stall::{Good, Stall, Tone};
use sukid_shared::train::{
    self, Bolted, Car, CarControls, CarDoors, CarPlace, Control, Points, pump, used_control,
    used_switch,
};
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
    /// A piece others left bolted there, within reach, and how far it is loosened, in hundredths.
    Bolted(PropKind, u8),
    /// A zombie's body with a part left in it, within reach, and how far it is out, in hundredths.
    Strip(NpcKind, u8),
    /// A creature to pet, within reach.
    Creature(NpcHit),
    /// The lever of a junction's switch, within reach: which way it is set, 0 straight on, 1 to a
    /// branch on the right, -1 on the left.
    Switch(i8),
    /// A lever of the introduction, not pulled yet, within reach.
    Lever,
    /// A prop that can be used, within reach.
    Usable(PropHit, Use),
    /// The brake of a train, within reach, on or off.
    Brake(bool),
    /// The lever of a coupler holding another train, within reach.
    Coupler,
    /// The button of its horn, within reach, and whether the train has one.
    HornButton(bool),
    /// A handle of a handcar's pump, within reach.
    Pump,
    /// Something for sale in the merchant's car, within reach.
    Good(Good),
    /// A teammate on its feet, within reach, who may be given power.
    Teammate(PeerId),
    /// The mount of an engine, a charger or a horn with nothing on it, and whether the engine to find is up in a town
    /// (see the server's `mission.rs`), or down in the stations.
    EmptyMount { kind: PropKind, in_town: bool },
    /// The player already holds a prop.
    Grabbing,
}

/// What using a prop would do to it, as it is now (see [`sukid_shared::uses`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Use {
    MoveLever,
    /// A horn, set on a car.
    Sound,
    /// Nothing: its train has no power.
    Unpowered,
    /// A charger, with a battery on it.
    TakeOut,
    SwitchOn,
    SwitchOff,
    /// A breaker, once.
    Throw,
    /// A telephone on its hook.
    Call,
    /// One off it.
    Listen,
    /// A kit, if the player has none of its sort.
    PutOn,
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
    camera: Query<'w, 's, (&'static Transform, &'static PlayerCamera)>,
    player: Query<
        'w,
        's,
        (
            Entity,
            &'static PlayerId,
            &'static Position,
            &'static FramePosition,
            &'static Stance,
        ),
        LocalPlayer,
    >,
    rides: Query<'w, 's, (&'static Car, &'static CarPlace)>,
    grabbed: Query<'w, 's, &'static Grabbed>,
    props: PropCaster<'w, 's>,
    doors: Query<'w, 's, (Entity, &'static Door, &'static DoorSwing)>,
    arena: Res<'w, Arena>,
    bodies: Bodies<'w, 's>,
    robots: Query<'w, 's, (Entity, &'static PlayerId), With<Power>>,
    creatures: NpcCaster<'w, 's>,
    cars: Query<
        'w,
        's,
        (
            &'static CarPlace,
            &'static CarDoors,
            Option<&'static CarControls>,
        ),
    >,
    points: Query<'w, 's, &'static Points>,
    levers: Query<'w, 's, &'static Levers>,
    flat: Query<'w, 's, &'static CarPlace, With<SwitchedOff>>,
    states: Query<'w, 's, (&'static PropKind, &'static Position, Has<SwitchedOff>)>,
    bolted: Query<'w, 's, &'static Bolted>,
    corpses: Query<'w, 's, &'static Corpse>,
    salvages: Query<'w, 's, (&'static Corpse, &'static Salvage)>,
    chargers: Query<'w, 's, &'static Charger>,
    stalls: Query<'w, 's, (&'static CarPlace, &'static CarDoors, &'static Stall)>,
    tones: Query<'w, 's, (), With<Tone>>,
    map: Res<'w, Map>,
}

impl Aiming<'_, '_> {
    /// Where the local player aims, if it's in the game.
    pub fn aim(&self) -> Option<Aim> {
        let (camera, eye) = self.viewpoints()?;
        let (me, ..) = self.player.single().ok()?;
        let crosshair = Crosshair::new(&camera, eye);
        let point = match self.held_distance() {
            // The held prop follows the crosshair: it must not be what the player aims at.
            Some(distance) => crosshair.point_at_distance(distance),
            None => crosshair.point_on_surface(
                &self.props,
                &self.bodies,
                &self.creatures,
                self.wall_distance(&crosshair),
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
        if let Some(teammate) = self.teammate(eye, aim) {
            return Target::Teammate(teammate);
        }
        if self.pumps(eye, aim) {
            return Target::Pump;
        }
        let prop = self.props.target(eye, aim);
        if let Some(good) = self.good(eye, aim, prop.map(|prop| prop.distance)) {
            return Target::Good(good);
        }
        match petted(self.creatures.target(eye, aim), prop) {
            Some(creature) => Target::Creature(creature),
            None => (self.switch(eye, aim, prop.map(|prop| prop.distance)))
                .or_else(|| self.lever(eye, aim, prop.map(|prop| prop.distance)))
                .or_else(|| self.control(eye, aim, prop.and_then(PropHit::in_front)))
                .or(prop.and_then(|prop| {
                    let Bolted(loosened) = *self.bolted.get(prop.entity).ok()?;
                    Some(Target::Bolted(prop.kind, (loosened * 100.0) as u8))
                }))
                .or(prop.and_then(|prop| self.strip(prop)))
                .or(prop.map(|prop| match self.usage(prop) {
                    Some(usage) => Target::Usable(prop, usage),
                    None => Target::Prop(prop),
                }))
                .or_else(|| self.empty_mount(eye, aim))
                .unwrap_or_default(),
        }
    }

    /// What the merchant would sell the player, no prop in front of it.
    fn good(&self, eye: Vec3, aim: Aim, prop: Option<f32>) -> Option<Good> {
        self.stalls.iter().find_map(|(place, doors, stall)| {
            let car = (*place, *doors);
            let (stand, distance) = stall.aimed(&self.arena, car, eye, aim.direction())?;
            let is_first = prop.is_none_or(|prop| distance < prop);
            is_first.then(|| stall.goods.get(stand).copied().flatten())?
        })
    }

    /// Whether the player is at a handle of the pump of the handcar it rides, its hands empty or not.
    fn pumps(&self, eye: Vec3, aim: Aim) -> bool {
        let ride = self.player.single().ok().and_then(|(_, _, _, frame, _)| {
            let (_, place) = (self.rides.iter()).find(|(car, _)| frame.car == Some(**car))?;
            pump::pushes(place, frame.feet, eye, aim.direction())?;
            Some(place)
        });
        ride.is_some_and(|place| {
            (self.states.iter()).any(|(kind, at, _)| {
                *kind == PropKind::Pump && train::is_seated(place.kind, *kind, place.to_local(at.0))
            })
        })
    }

    /// The body `prop` is of, if there is a part left in it.
    fn strip(&self, prop: PropHit) -> Option<Target> {
        let body = self.corpses.get(prop.entity).ok()?;
        let (_, salvage) = (self.salvages.iter()).find(|(corpse, _)| corpse.id == body.id)?;
        match body.of {
            Remains::Npc(npc) => Some(Target::Strip(npc.kind, (salvage.0 * 100.0) as u8)),
            Remains::Player(_) => None,
        }
    }

    /// The teammate the player looks at, nothing in front of it, if both run on batteries.
    fn teammate(&self, eye: Vec3, aim: Aim) -> Option<PeerId> {
        let (me, ..) = self.player.single().ok()?;
        self.robots.get(me).ok()?;
        let direction = aim.direction();
        let reach = self.props.line_length(eye, direction, player::REACH);
        let standing = (self.robots.iter())
            .filter(|(player, ..)| *player != me)
            .filter_map(|(player, id)| {
                let (_, feet, stance, life) = self.bodies.get(player).ok()?;
                (life.is_none_or(Life::is_alive)).then_some((id.0, feet.0, *stance))
            });
        battery::teammate(eye, direction, reach, standing)
    }

    /// What using a prop would do, if it can be used now: an engine, only on a car's mount.
    fn usage(&self, prop: PropHit) -> Option<Use> {
        let usage = prop.kind.usage()?;
        let (_, position, is_off) = self.states.get(prop.entity).ok()?;
        match usage {
            Usage::Lever => (self.cars.iter())
                .find(|(place, ..)| {
                    train::is_seated(place.kind, prop.kind, place.to_local(position.0))
                })
                .map(|(place, ..)| match self.is_flat(place) {
                    true => Use::Unpowered,
                    false => Use::MoveLever,
                }),
            Usage::Sound => (self.cars.iter())
                .any(|(place, ..)| {
                    train::is_seated(place.kind, prop.kind, place.to_local(position.0))
                })
                .then_some(Use::Sound),
            Usage::TakeOut => {
                let charger = self.chargers.get(prop.entity).ok()?;
                charger
                    .batteries
                    .iter()
                    .any(Option::is_some)
                    .then_some(Use::TakeOut)
            }
            Usage::Switch if is_off => Some(Use::SwitchOn),
            Usage::Switch => Some(Use::SwitchOff),
            Usage::Throw => is_off.then_some(Use::Throw),
            Usage::Call if self.tones.contains(prop.entity) => Some(Use::Listen),
            Usage::Call => Some(Use::Call),
            Usage::PutOn => Some(Use::PutOn),
        }
    }

    /// Whether the car at `place` has no power.
    fn is_flat(&self, place: &CarPlace) -> bool {
        self.flat.iter().any(|flat| flat == place)
    }

    /// A mount of the car the player is on or in, or one on the front of a car it isn't in, with nothing on it,
    /// if it looks at it, no prop in front of it.
    fn empty_mount(&self, eye: Vec3, aim: Aim) -> Option<Target> {
        let direction = aim.direction();
        let (place, kind) = self.cars.iter().find_map(|(place, ..)| {
            let kinds: &[PropKind] = match (place.kind.is_closed(), place.holds(eye)) {
                (true, true) => &[PropKind::Engine, PropKind::Charger],
                (true, false) => &[PropKind::Horn, PropKind::Headlamp],
                (false, true) => &[
                    PropKind::Charger,
                    PropKind::Pump,
                    PropKind::Headlamp,
                    PropKind::Horn,
                ],
                (false, false) => &[],
            };
            let aimed = |&&kind: &&PropKind| {
                train::cast_mount(kind, place, eye, direction, player::REACH).is_some()
            };
            Some((place, *kinds.iter().find(aimed)?))
        })?;
        // The introduction leaves it to be found.
        let introduction = self.arena.introduction();
        if introduction.is_some_and(|site| site.contains(place.position)) {
            return None;
        }
        let in_town = (self.map.props.iter()).any(|prop| prop.kind == PropKind::Engine);
        Some(Target::EmptyMount { kind, in_town })
    }

    /// The brake or the horn's button the player aims at, nearer than the prop it does, if any.
    fn control(&self, eye: Vec3, aim: Aim, prop: Option<f32>) -> Option<Target> {
        let direction = aim.direction();
        let (place, brake, control, _) = (self.cars.iter())
            .filter_map(|(place, doors, controls)| {
                let coupled = controls.map_or([false; 2], |controls| controls.coupled);
                let (control, distance) =
                    used_control(&self.arena, *place, (*doors, coupled), eye, direction, prop)?;
                Some((place, controls?.brake, control, distance))
            })
            .min_by(|(.., a), (.., b)| a.total_cmp(b))?;
        match control {
            Control::Brake(_) => Some(Target::Brake(brake)),
            Control::Button(_) => Some(Target::HornButton(self.has_horn(place))),
            Control::EndDoor(_) => None,
            Control::Coupler(_) => Some(Target::Coupler),
        }
    }

    /// Whether a horn is set on the train of the car at `place`, as far as this client can tell.
    // shortcut: any train as near as the longest reaches counts, ask the server if trains stand closer.
    fn has_horn(&self, place: &CarPlace) -> bool {
        let reach = 4.0 * tunnel::car::LENGTH;
        (self.states.iter())
            .filter(|(kind, ..)| **kind == PropKind::Horn)
            .any(|(kind, at, _)| {
                (self.cars.iter())
                    .filter(|(car, ..)| car.position.distance(place.position) < reach)
                    .any(|(car, ..)| train::is_seated(car.kind, *kind, car.to_local(at.0)))
            })
    }

    /// The switch whose lever the player aims at, nearer than the prop it does, if any.
    fn switch(&self, eye: Vec3, aim: Aim, prop: Option<f32>) -> Option<Target> {
        let index = used_switch(&self.arena, self.near(), eye, aim.direction(), prop)?;
        let side = self.arena.rails().switches().get(index)?.side as i8;
        let set = self.points.iter().any(|points| points.is_set(index));
        Some(Target::Switch(if set { side } else { 0 }))
    }

    /// The introduction's lever the player aims at, nearer than the prop it does, if any.
    fn lever(&self, eye: Vec3, aim: Aim, prop: Option<f32>) -> Option<Target> {
        let levers = *self.levers.single().ok()?;
        let direction = aim.direction();
        used_lever(&self.arena, levers, self.near(), eye, direction, prop)?;
        Some(Target::Lever)
    }

    /// The cars, which may be in front of what the player aims at.
    fn near(&self) -> impl Iterator<Item = (&CarPlace, &CarDoors)> + Clone {
        (self.cars.iter()).map(|(place, doors, _)| (place, doors))
    }

    /// The camera, as it was when the player last saw the crosshair, and the player's eyes. A passenger's
    /// are both where its car is now: at full speed it goes on by the width of a lever between the last
    /// tick, the last picture and this one.
    fn viewpoints(&self) -> Option<(Transform, Vec3)> {
        let (camera, view) = self.camera.single().ok()?;
        let (_, _, position, frame, stance) = self.player.single().ok()?;
        let mut camera = *camera;
        let mut feet = position.0;
        if let Some(car) = ridden(frame, &self.rides) {
            feet = car.to_world(frame.feet);
            camera.translation += feet - view.feet;
        }
        Some((camera, player::eye_position(feet, *stance)))
    }

    /// How far along the crosshair's line the first door or wall of a train is, if any: a closed door is
    /// aimed at, not what stands behind it (the eyes are a little off the camera: aiming beyond the door
    /// would aim from them past its edge, and beyond a car's wall, past what is on it).
    fn wall_distance(&self, crosshair: &Crosshair) -> Option<f32> {
        let (start, direction) = (crosshair.start, crosshair.direction);
        let cars = (self.cars.iter())
            .filter(|(place, ..)| place.is_near(start))
            .filter_map(|(place, ..)| {
                train::opaque_wall(*place, start, direction, MAX_AIM_DISTANCE)
            });
        let door = doors::nearest(
            self.doors.iter(),
            self.arena.doors(),
            start,
            direction,
            MAX_AIM_DISTANCE,
        )
        .map(|(_, distance)| distance);
        cars.chain(door).min_by(f32::total_cmp)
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

    /// The first point of the line on a prop, a player (but `me`), a creature, a door or a
    /// train's wall (`wall` meters along it) or the city.
    fn point_on_surface(
        &self,
        props: &PropCaster,
        bodies: &Bodies,
        creatures: &NpcCaster,
        wall: Option<f32>,
        me: Entity,
    ) -> Vec3 {
        let length = props.line_length(self.start, self.direction, MAX_AIM_DISTANCE);
        let length = wall.map_or(length, |wall| wall.min(length));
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

    #[test]
    fn a_passenger_aims_at_the_same_thing_however_far_its_car_has_gone() {
        use bevy::ecs::system::RunSystemOnce;
        use lightyear::prelude::{Controlled, PeerId};
        use sukid_shared::map::LoadMap;
        use sukid_shared::props::PropPlugin;

        let feet = Vec3::new(-8.0, 1.15, 0.6);
        let eyes_to_camera = Vec3::new(0.02, 0.05, 0.03);
        // Drawn at the origin, its last tick a little further, and now further still.
        let viewpoints = |gone: f32| {
            let mut app = App::new();
            app.add_plugins(PropPlugin);
            LoadMap(Map::empty(Vec2::splat(100.0))).apply(app.world_mut());
            let place = CarPlace {
                position: Vec3::X * gone,
                speed: 8.0,
                ..default()
            };
            app.world_mut().spawn((Car { train: 1, index: 0 }, place));
            app.world_mut().spawn((
                (super::super::players::PlayerVisuals, Controlled),
                PlayerId(PeerId::Netcode(1)),
                Position(feet + Vec3::X * gone * 0.5),
                FramePosition {
                    car: Some(Car { train: 1, index: 0 }),
                    feet,
                },
                Stance::default(),
            ));
            let eye = player::eye_position(feet, Stance::default());
            let at = Transform::from_translation(eye + eyes_to_camera);
            let camera = app.world_mut().spawn((PlayerCamera::default(), at)).id();
            let mut view = app.world_mut().get_mut::<PlayerCamera>(camera).unwrap();
            view.feet = feet;
            app.world_mut()
                .run_system_once(|aiming: Aiming| aiming.viewpoints())
                .unwrap()
                .unwrap()
        };
        for gone in [0.0, 0.25] {
            let (camera, eye) = viewpoints(gone);
            let feet = feet + Vec3::X * gone;
            assert!(eye.distance(player::eye_position(feet, Stance::default())) < 1e-4);
            assert!((camera.translation - eye).distance(eyes_to_camera) < 1e-4);
        }
    }
}
