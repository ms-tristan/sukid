//! Spray paint (see [`sukid_shared::paint`]): where a can's use lands, [`crate::combat`] says, as it
//! does for every item, and sends it here ([`Sprayed`]). A splat is made there, in the frame of what
//! it's on, unless one of its colour already covers the place: holding a can still sends nothing
//! more. A player sprayed in the face, looking at the can, is told.

use bevy::prelude::*;
use lightyear::prelude::input::native::ActionState;
use lightyear::prelude::server::ClientOf;
use lightyear::prelude::*;
use sukid_shared::arena::Arena;
use sukid_shared::explosions::EventChannel;
use sukid_shared::life::Life;
use sukid_shared::paint::{Canvas, Paint, PaintedEyes, SPLAT_SIZE, Splat, Splats};
use sukid_shared::protocol::{Heading, Orientation, PlayerInput, Position};
use sukid_shared::train::CarPlace;

/// At most this many splats on the world, and on anything else: the oldest go first.
// shortcut: a bound on what newcomers are sent, not a budget per player; give each sprayer its
// own if some players fill the world with paint.
pub(crate) const MAX_ON_THE_WORLD: usize = 4096;
pub(crate) const MAX_ON_ONE: usize = 512;
/// A splat whose middle is closer than this to one of its colour isn't made, in meters.
const COVERED: f32 = SPLAT_SIZE * 0.3;
/// How much a player must face the can to get its paint in the eyes: the cosine of the angle.
const FACING: f32 = 0.5;

pub(crate) fn plugin(app: &mut App) {
    app.add_message::<Sprayed>();
    app.add_systems(
        PreUpdate,
        stretch_canvas.run_if(resource_exists_and_changed::<Arena>),
    );
    app.add_systems(FixedUpdate, wash);
}

/// A can's use that reached something, `distance` meters from the eyes at `eye`, along
/// `direction` (a unit vector).
#[derive(Message, Clone, Copy, Debug)]
pub(crate) struct Sprayed {
    pub eye: Vec3,
    pub direction: Vec3,
    pub distance: f32,
    pub paint: Paint,
    pub on: Painted,
}

/// What a spray reached.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Painted {
    /// The city or the ground.
    World,
    Car(Entity),
    Prop(Entity),
    /// A player or a creature, standing at `feet` as the sprayer saw it, the spray landing in its
    /// head or not.
    Body {
        target: Entity,
        feet: Vec3,
        head: bool,
    },
}

/// The world's frame for its splats: one entity, a new one with a new map (the old splats go with
/// the old one).
pub(crate) fn stretch_canvas(canvases: Query<Entity, With<Canvas>>, mut commands: Commands) {
    for old in &canvases {
        commands.entity(old).despawn();
    }
    commands.spawn((
        Name::new("Canvas"),
        Canvas,
        Replicate::to_clients(NetworkTarget::All),
    ));
}

/// Makes the splats of the sprays that reached something.
pub(crate) fn spray(
    mut sprays: MessageReader<Sprayed>,
    canvas: Single<Entity, With<Canvas>>,
    cars: Query<&CarPlace>,
    props: Query<(&Position, &Orientation)>,
    bodies: Query<(
        &Heading,
        Option<&ActionState<PlayerInput>>,
        Option<&ControlledBy>,
    )>,
    painted: Query<&Splats>,
    splats: Query<&Splat>,
    mut eyes: Query<&mut MessageSender<PaintedEyes>, (With<ClientOf>, With<Connected>)>,
    mut commands: Commands,
) {
    for spray in sprays.read() {
        let direction = spray.direction;
        let frame = match spray.on {
            Painted::World => Some((*canvas, Transform::IDENTITY)),
            Painted::Car(car) => cars.get(car).ok().map(|place| (car, place.transform())),
            Painted::Prop(prop) => props.get(prop).ok().map(|(at, turned)| {
                (
                    prop,
                    Transform::from_translation(at.0).with_rotation(turned.0),
                )
            }),
            Painted::Body { target, feet, head } => {
                bodies.get(target).ok().map(|(heading, input, controller)| {
                    let looking = input
                        .is_some_and(|input| input.0.aim().direction().dot(-direction) > FACING);
                    if let Some(controller) = controller.filter(|_| head && looking)
                        && let Ok(mut sender) = eyes.get_mut(controller.owner)
                    {
                        sender.send::<EventChannel>(PaintedEyes { paint: spray.paint });
                    }
                    (
                        target,
                        Transform::from_translation(feet).with_rotation(heading.to_quat()),
                    )
                })
            }
        };
        let Some((on, frame)) = frame else {
            continue;
        };
        let to_frame = frame.rotation.inverse();
        let splat = Splat {
            on,
            at: to_frame * (spray.eye + direction * spray.distance - frame.translation),
            direction: to_frame * direction,
            paint: spray.paint,
        };
        let already = painted
            .get(on)
            .map(|list| list.collection().clone())
            .unwrap_or_default();
        let covered = splats
            .iter_many(&already)
            .filter_map(Result::ok)
            .any(|other| other.paint == splat.paint && other.at.distance(splat.at) < COVERED);
        if covered {
            continue;
        }
        let most = if on == *canvas {
            MAX_ON_THE_WORLD
        } else {
            MAX_ON_ONE
        };
        for &oldest in already
            .iter()
            .take((already.len() + 1).saturating_sub(most))
        {
            commands.entity(oldest).despawn();
        }
        commands.spawn((splat, Replicate::to_clients(NetworkTarget::All)));
    }
}

/// Players come back from the dead clean.
fn wash(players: Query<(Entity, &Life), (Changed<Life>, With<Splats>)>, mut commands: Commands) {
    for (player, life) in &players {
        if life.is_alive() {
            commands.entity(player).despawn_related::<Splats>();
        }
    }
}
