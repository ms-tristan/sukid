//! What a store's breaker gives its power to (see [`sukid_shared::hall`]): [`Power`] says which halls have some, and
//! the steel shutters of their strongrooms roll up, and are gone once they are.

use crate::players::PlayerActionSystems;
use bevy::prelude::*;
use sukid_shared::arena::Arena;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::Position;
use sukid_shared::uses::SwitchedOff;

/// How fast a shutter rolls up, in meters per second.
const ROLLS: f32 = 0.85;

/// Whether each of the arena's halls has power, in its order: its breaker was thrown, or it has none.
#[derive(Resource, Debug, Default)]
pub(crate) struct Power(Vec<bool>);

impl Power {
    /// Whether the hall `p` is in has power, if it is in one.
    pub fn at(&self, arena: &Arena, p: Vec3) -> Option<bool> {
        let hall = arena.halls().iter().position(|hall| hall.contains(p))?;
        Some(self.0.get(hall).copied().unwrap_or(false))
    }
}

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<Power>();
    app.add_systems(
        FixedUpdate,
        (find_power, raise_shutters)
            .chain()
            .after(PlayerActionSystems),
    );
}

fn find_power(
    arena: Res<Arena>,
    breakers: Query<(&PropKind, &Position), With<SwitchedOff>>,
    mut power: ResMut<Power>,
) {
    let has_power = |hall: &sukid_shared::hall::Hall| {
        !(breakers.iter()).any(|(kind, at)| *kind == PropKind::Breaker && hall.contains(at.0))
    };
    power.0.clear();
    power.0.extend(arena.halls().iter().map(has_power));
}

/// A shutter in a hall with power goes up until all of it is over the way it shut. A saved game goes on from there:
/// how high it is says it all.
fn raise_shutters(
    time: Res<Time<Fixed>>,
    (arena, power): (Res<Arena>, Res<Power>),
    mut shutters: Query<(
        Entity,
        &PropKind,
        &mut Position,
        &mut avian3d::prelude::Position,
    )>,
    mut commands: Commands,
) {
    for (shutter, kind, mut at, mut body) in &mut shutters {
        if *kind != PropKind::Shutter || power.at(&arena, at.0) != Some(true) {
            continue;
        }
        let high = kind.definition().shape.size().y;
        let foot = at.0 - Vec3::Y * (high / 2.0);
        if foot.y - arena.ground(foot + Vec3::Y * 0.1) >= high {
            commands.entity(shutter).despawn();
            continue;
        }
        at.0.y += ROLLS * time.delta_secs();
        body.0 = at.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sukid_shared::city::{Element, Part, PartShape};
    use sukid_shared::map::Map;

    #[test]
    fn a_shutter_rolls_up_once_its_hall_has_power() {
        let mut map = Map::empty(Vec2::splat(40.0));
        map.elements.push(Element::Part(Part {
            group: 0,
            at: Vec3::new(0.0, 5.0, 0.0),
            yaw: 0.0,
            shape: PartShape::Interior {
                size: Vec3::new(20.0, 10.0, 20.0),
                gap: Vec4::ZERO,
            },
        }));
        let mut app = App::new();
        app.insert_resource(Arena::new(&map))
            .insert_resource(Time::<Fixed>::from_hz(64.0))
            .add_plugins(plugin);
        let mut stand = |x: f32, kind: PropKind| {
            let at = Vec3::new(x, kind.definition().shape.size().y / 2.0, 0.0);
            let body = avian3d::prelude::Position(at);
            app.world_mut().spawn((kind, Position(at), body)).id()
        };
        let (breaker, shutter) = (
            stand(-5.0, PropKind::Breaker),
            stand(5.0, PropKind::Shutter),
        );
        // In the street, where no breaker says anything.
        let outside = stand(30.0, PropKind::Shutter);
        app.world_mut().entity_mut(breaker).insert(SwitchedOff);
        let height = |app: &App, id| app.world().get::<Position>(id).map(|at| at.0.y);
        let run = |app: &mut App, seconds: usize| {
            for _ in 0..64 * seconds {
                let mut time = app.world_mut().resource_mut::<Time<Fixed>>();
                let tick = time.timestep();
                time.advance_by(tick);
                app.world_mut().run_schedule(FixedUpdate);
            }
        };
        let shut = height(&app, shutter);
        run(&mut app, 1);
        assert_eq!(height(&app, shutter), shut, "it waits for the breaker");
        app.world_mut().entity_mut(breaker).remove::<SwitchedOff>();
        run(&mut app, 2);
        assert!(height(&app, shutter) > shut, "it rolls up");
        run(&mut app, 5);
        assert_eq!(height(&app, shutter), None, "nothing is left in the way");
        assert_eq!(height(&app, outside), shut);
    }
}
