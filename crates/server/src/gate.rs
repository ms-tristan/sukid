//! The sealed gate (see [`sukid_shared::gate`]): a fuse let go of at a board's jaws is held there, and gives its power
//! to what the board feeds. A board without one is [`SwitchedOff`]. With one on each of the three beside it, the
//! gate rises, for good, and all that slept near its siren hears it.
//!
//! Nothing of it is kept but where the fuses and the leaves are, which a save has.

use crate::npcs::Noise;
use crate::players::PlayerActionSystems;
use avian3d::prelude::{Position as BodyPosition, RigidBody, Rotation as BodyRotation};
use bevy::prelude::*;
use sukid_shared::arena::Arena;
use sukid_shared::gate::{Circuit, REACH, RISES, Site, seat};
use sukid_shared::map::Placement;
use sukid_shared::props::{Grabbed, PropKind};
use sukid_shared::protocol::{Orientation, Position};
use sukid_shared::uses::SwitchedOff;

/// How far a fuse torn off its board is heard, in meters: the station's, whose every machine stops at once, from one
/// end of its platform to the other.
const TORN: f32 = 14.0;
const STATION_STOPS: f32 = 75.0;
/// How far the gate's siren is heard, in meters.
const SIREN: f32 = 45.0;

/// The gate of the map, if it has one: it is read off the arena once.
#[derive(Resource, Default)]
struct Gate(Option<Site>);

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<Gate>();
    app.add_systems(
        FixedUpdate,
        (
            find_gate.run_if(resource_exists_and_changed::<Arena>),
            seat_fuses,
            raise_gate,
        )
            .chain()
            .after(PlayerActionSystems),
    );
}

fn find_gate(arena: Res<Arena>, mut gate: ResMut<Gate>) {
    gate.0 = arena.gate();
}

/// Holds each fuse let go of near a board on it, the nearest one a board, and says which boards have none.
#[allow(clippy::type_complexity)]
fn seat_fuses(
    gate: Res<Gate>,
    boards: Query<(Entity, &PropKind, &Position, &Orientation, Has<SwitchedOff>)>,
    mut fuses: Query<(
        Entity,
        &PropKind,
        &mut BodyPosition,
        &mut BodyRotation,
        &RigidBody,
        Has<Grabbed>,
    )>,
    mut noises: MessageWriter<Noise>,
    mut commands: Commands,
) {
    let mut held = Vec::new();
    for (board, _, at, turn, was_off) in
        (boards.iter()).filter(|(_, kind, ..)| **kind == PropKind::FuseBoard)
    {
        let jaws = seat(at.0, turn.0);
        let nearest = (fuses.iter())
            .filter(|(fuse, kind, .., is_grabbed)| {
                **kind == PropKind::Fuse && !is_grabbed && !held.contains(fuse)
            })
            .map(|(fuse, _, body, ..)| (fuse, body.0.distance(jaws)))
            .filter(|(_, distance)| *distance < REACH)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let Some((fuse, _)) = nearest else {
            if !was_off {
                commands.entity(board).insert(SwitchedOff);
                let is_this = |source: &Placement| source.pose.position.distance(at.0) < 0.1;
                let sources = gate.0.into_iter().flat_map(|site| site.sources());
                let fed = sources.into_iter().find(|(_, source)| is_this(source));
                if let Some((circuit, _)) = fed {
                    let reach = match circuit {
                        Circuit::Station => STATION_STOPS,
                        _ => TORN,
                    };
                    noises.write(Noise { at: at.0, reach });
                }
            }
            continue;
        };
        held.push(fuse);
        if was_off {
            commands.entity(board).remove::<SwitchedOff>();
        }
        if let Ok((_, _, mut body, mut facing, kind, _)) = fuses.get_mut(fuse)
            && (*kind != RigidBody::Static || body.0.distance(jaws) > 0.01)
        {
            (body.0, facing.0) = (jaws, turn.0);
            commands.entity(fuse).insert(RigidBody::Static);
        }
    }
    for (fuse, kind, .., body, _) in &fuses {
        if *kind == PropKind::Fuse && *body == RigidBody::Static && !held.contains(&fuse) {
            commands.entity(fuse).insert(RigidBody::Dynamic);
        }
    }
}

/// Raises the leaves once each board beside them has its fuse, whatever becomes of those then: how high the lower one
/// is says how far they are.
fn raise_gate(
    time: Res<Time<Fixed>>,
    gate: Res<Gate>,
    dead: Query<(&PropKind, &Position), With<SwitchedOff>>,
    mut leaves: Query<(&PropKind, &mut Position, &mut BodyPosition), Without<SwitchedOff>>,
    mut noises: MessageWriter<Noise>,
) {
    let Some(site) = gate.0 else {
        return;
    };
    let is_leaf = |kind: &PropKind| *kind == PropKind::GateLeaf;
    let lower = (leaves.iter())
        .find(|(kind, at, _)| is_leaf(kind) && site.is_lower_leaf(at.0))
        .map(|(_, at, _)| site.openness(at.0));
    let Some(open) = lower.filter(|open| *open < 1.0) else {
        return;
    };
    let lacks_one = |board: &Placement| {
        (dead.iter()).any(|(kind, at)| {
            *kind == PropKind::FuseBoard && at.0.distance(board.pose.position) < 0.1
        })
    };
    if open <= 0.0 {
        if site.panel().iter().any(lacks_one) {
            return;
        }
        info!("The gate rises");
        let at = site.threshold().0;
        noises.write(Noise { at, reach: SIREN });
    }
    let open = (open + time.delta_secs() / RISES).min(1.0);
    for (_, mut at, mut body) in leaves.iter_mut().filter(|(kind, ..)| is_leaf(kind)) {
        let leaf = usize::from(!site.is_lower_leaf(at.0));
        at.0 = site.leaf(leaf, open);
        body.0 = at.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::message::MessageCursor;
    use lightyear::prelude::PeerId;
    use sukid_shared::city::tunnel::network::{NetworkParams, generate};

    #[test]
    fn it_rises_with_its_three_fuses_alone_and_a_station_loses_its_power_aloud() {
        let map = generate(1, &NetworkParams::JOURNEY).map_with(&[]).map;
        let mut app = App::new();
        app.insert_resource(Arena::new(&map))
            .insert_resource(Time::<Fixed>::from_hz(64.0))
            .add_message::<Noise>()
            .add_plugins(plugin);
        let site = Site::of(&map).expect("a gate");
        let mut fuses = Vec::new();
        for prop in site.props() {
            let (at, turn) = (prop.pose.position, prop.orientation());
            let body = match prop.kind.is_fixed() {
                true => RigidBody::Static,
                false => RigidBody::Dynamic,
            };
            let placed = (Position(at), Orientation(turn));
            let id = (app.world_mut())
                .spawn((
                    prop.kind,
                    placed,
                    BodyPosition(at),
                    BodyRotation(turn),
                    body,
                ))
                .id();
            if prop.kind == PropKind::Fuse {
                fuses.push(id);
            }
        }
        let mut heard = MessageCursor::<Noise>::default();
        let mut run = |app: &mut App, ticks: usize| -> Vec<f32> {
            for _ in 0..ticks {
                let mut time = app.world_mut().resource_mut::<Time<Fixed>>();
                let tick = time.timestep();
                time.advance_by(tick);
                app.world_mut().run_schedule(FixedUpdate);
            }
            let noises = app.world().resource::<Messages<Noise>>();
            heard.read(noises).map(|noise| noise.reach).collect()
        };
        let dead = |app: &mut App| {
            let mut boards = app
                .world_mut()
                .query_filtered::<&PropKind, With<SwitchedOff>>();
            boards.iter(app.world()).count()
        };
        let open = |app: &mut App| {
            let mut leaves = app.world_mut().query::<(&PropKind, &Position)>();
            (leaves.iter(app.world()))
                .find(|(kind, at)| **kind == PropKind::GateLeaf && site.is_lower_leaf(at.0))
                .map(|(_, at)| site.openness(at.0))
        };
        assert!(run(&mut app, 2).is_empty(), "nothing is torn off yet");
        assert_eq!(dead(&mut app), 3, "those of the gate");
        let body = |app: &App, id| *app.world().get::<RigidBody>(id).unwrap();
        assert!(
            fuses
                .iter()
                .all(|&fuse| body(&app, fuse) == RigidBody::Static)
        );
        // Off the station's board, by hand.
        let by = Grabbed {
            by: PeerId::Netcode(1),
            distance: 1.0,
            grip: Vec3::ZERO,
        };
        app.world_mut().entity_mut(fuses[2]).insert(by);
        assert_eq!(run(&mut app, 2), [STATION_STOPS]);
        assert_eq!(dead(&mut app), 4);
        assert_eq!(body(&app, fuses[2]), RigidBody::Dynamic);
        // Each let go of near one of the gate's, which takes it in.
        app.world_mut().entity_mut(fuses[2]).remove::<Grabbed>();
        for (index, (&fuse, board)) in fuses.iter().zip(site.panel()).enumerate() {
            assert_eq!(open(&mut app), Some(0.0), "with {index} fuses");
            let jaws = seat(board.pose.position, board.orientation());
            app.world_mut().get_mut::<BodyPosition>(fuse).unwrap().0 = jaws + Vec3::Y * 0.3;
            run(&mut app, 2);
            let at = app.world().get::<BodyPosition>(fuse).unwrap().0;
            assert!(at.distance(jaws) < 0.01, "{at} is not in its jaws");
        }
        assert_eq!(dead(&mut app), 3, "those they came from");
        // It goes on up though one is taken back.
        app.world_mut().get_mut::<BodyPosition>(fuses[0]).unwrap().0 += Vec3::Y * 9.0;
        run(&mut app, 64 * 5);
        let half = open(&mut app).unwrap();
        assert!((0.3..0.4).contains(&half), "{half}");
        run(&mut app, 64 * 11);
        assert_eq!(open(&mut app), Some(1.0));
    }
}
