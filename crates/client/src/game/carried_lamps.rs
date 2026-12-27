//! The lamps that move with what carries them: a train's cars', a standing lamp's, the embers of a
//! samovar. They light what is around them and glow, as the city's do.

use super::PresentationSystems;
use super::coronas::Corona;
use super::models::Shining;
use super::render::{CarriedLamps, Lamp, RetroMaterial};
use super::switches::play;
use crate::audio::SoundEffect;
use bevy::prelude::*;
use sukid_shared::city::LampKind;
use sukid_shared::decorations::DecorationKind;
use sukid_shared::props::PropKind;
use sukid_shared::samovar::{WARMTH, is_upright};
use sukid_shared::uses::SwitchedOff;

/// The lamps something carries, placed in its frame.
#[derive(Component)]
pub(super) struct Carries(pub Vec<Lamp>);

/// The glow of a lamp something carries, which follows it.
#[derive(Component, Clone, Copy)]
struct CarriedCorona {
    by: Entity,
    /// Which of its lamps.
    lamp: usize,
}

pub(super) fn plugin(app: &mut App) {
    app.add_systems(Update, click);
    app.add_systems(
        PostUpdate,
        (give_coronas, carry_lamps, carry_coronas, dim_shades)
            .chain()
            .after(PresentationSystems::SyncTransforms)
            .before(PresentationSystems::Camera),
    );
}

/// The lamp of a prop, if it has one. A samovar's embers light what it warms.
pub(super) fn of_prop(kind: PropKind) -> Option<Carries> {
    let (at, intensity, range, lamp) = match kind {
        PropKind::Decoration(DecorationKind::StandingLamp) => {
            (Vec3::Y * 0.62, 220_000.0, 8.0, LampKind::Bulb)
        }
        PropKind::Samovar => (Vec3::Y * -0.41, 110_000.0, WARMTH, LampKind::Flame),
        _ => return None,
    };
    Some(Carries(vec![Lamp {
        // Its own light, day and night.
        underground: true,
        key: Some(0),
        ..Lamp::new(&Transform::from_translation(at), intensity, range, lamp)
    }]))
}

/// What carries lamps: where it is, and what tells whether they are lit.
type Carrier = (
    &'static Carries,
    &'static Transform,
    Option<&'static PropKind>,
    Has<SwitchedOff>,
);

/// Whether what carries lamps is lit: until its switch turns it off, a samovar while it stands.
fn is_lit(turn: Quat, kind: Option<&PropKind>, switched_off: bool) -> bool {
    !switched_off && (kind != Some(&PropKind::Samovar) || is_upright(turn))
}

fn give_coronas(new: Query<(Entity, &Carries), Added<Carries>>, mut commands: Commands) {
    for (by, Carries(lamps)) in &new {
        for (lamp, corona) in lamps.iter().map(Corona::lamp).enumerate() {
            if let Some(corona) = corona {
                let name = Name::new("Carried lamp's corona");
                commands.spawn((name, CarriedCorona { by, lamp }, corona));
            }
        }
    }
}

/// Every carried lamp where it is now, for the light every material reads.
fn carry_lamps(carriers: Query<(Entity, Carrier)>, mut carried: ResMut<CarriedLamps>) {
    let mut carriers: Vec<_> = carriers.iter().collect();
    // In the same order on every frame.
    carriers.sort_unstable_by_key(|(entity, _)| *entity);
    let lamps: Vec<Lamp> = carriers
        .into_iter()
        .flat_map(|(_, (Carries(lamps), place, kind, off))| {
            // One that is out stays in the list: a list of another size binds every material again.
            let power = f32::from(u8::from(is_lit(place.rotation, kind, off)));
            lamps.iter().map(move |lamp| Lamp {
                position: place.transform_point(lamp.position),
                aim: place.rotation * lamp.aim,
                brightness: lamp.brightness * power,
                ..*lamp
            })
        })
        .collect();
    if carried.0 != lamps {
        carried.0 = lamps;
    }
}

/// Moves the glows of carried lamps with them, and puts out those of what is gone.
fn carry_coronas(
    carriers: Query<Carrier>,
    mut coronas: Query<(Entity, &CarriedCorona, &mut Corona)>,
    mut commands: Commands,
) {
    for (entity, corona, mut glow) in &mut coronas {
        match carriers.get(corona.by) {
            Ok((Carries(lamps), place, kind, off)) => glow.follow(
                is_lit(place.rotation, kind, off)
                    .then(|| place.transform_point(lamps[corona.lamp].position)),
            ),
            Err(_) => commands.entity(entity).despawn(),
        }
    }
}

/// What shines in the model of what carries lamps doesn't once they are out.
fn dim_shades(
    carriers: Query<(Carrier, &Children)>,
    mut parts: Query<(&Shining, &mut MeshMaterial3d<RetroMaterial>)>,
) {
    for ((_, place, kind, off), children) in &carriers {
        let is_lit = is_lit(place.rotation, kind, off);
        for &child in children {
            let Ok((shining, mut material)) = parts.get_mut(child) else {
                continue;
            };
            let look = if is_lit { &shining.on } else { &shining.off };
            if material.0 != *look {
                material.0 = look.clone();
            }
        }
    }
}

/// A switch clicks, on or off.
fn click(
    listener: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    off: Query<Entity, Added<SwitchedOff>>,
    mut on: RemovedComponents<SwitchedOff>,
    // Not those of the props that come into sight.
    props: Query<(&GlobalTransform, Ref<Carries>)>,
    mut commands: Commands,
) {
    for prop in off.iter().chain(on.read()) {
        if let Ok((at, lamps)) = props.get(prop)
            && !lamps.is_added()
        {
            let at = at.translation();
            play(&mut commands, &listener, SoundEffect::Lever, at, 1.8);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lamps_follow_what_carries_them_until_they_are_out() {
        let mut app = App::new();
        app.init_resource::<CarriedLamps>();
        app.add_systems(Update, carry_lamps);
        let lamp = PropKind::Decoration(DecorationKind::StandingLamp);
        let mut spawn = |kind: PropKind| {
            let at = Transform::from_xyz(3.0, 1.0, 0.0);
            let carries = of_prop(kind).unwrap();
            app.world_mut().spawn((kind, carries, at)).id()
        };
        let (lamp, samovar) = (spawn(lamp), spawn(PropKind::Samovar));
        let lit = |app: &mut App| {
            app.update();
            let lamps = &app.world().resource::<CarriedLamps>().0;
            [LampKind::Bulb, LampKind::Flame].map(|kind| {
                lamps
                    .iter()
                    .any(|lamp| lamp.kind == kind && lamp.brightness > 0.0)
            })
        };
        assert_eq!(lit(&mut app), [true, true]);
        let lamps = &app.world().resource::<CarriedLamps>().0;
        assert!(
            lamps
                .iter()
                .any(|lamp| lamp.position == Vec3::new(3.0, 1.62, 0.0))
        );
        // One switched off, the other spilt.
        app.world_mut().entity_mut(lamp).insert(SwitchedOff);
        let spilt = Quat::from_rotation_z(1.5);
        app.world_mut()
            .get_mut::<Transform>(samovar)
            .unwrap()
            .rotation = spilt;
        assert_eq!(lit(&mut app), [false, false]);
        app.world_mut().entity_mut(lamp).remove::<SwitchedOff>();
        assert_eq!(lit(&mut app), [true, false]);
    }
}
