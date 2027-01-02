//! The lamps that move with what carries them: a train's cars', its headlamp, a standing lamp's, the embers of a
//! samovar. They light what is around them and glow, as the city's do.

use super::PresentationSystems;
use super::coronas::Corona;
use super::flashlight;
use super::merchant;
use super::models::Shining;
use super::render::{CarriedLamps, Lamp, RetroMaterial, falters};
use super::switches::play;
use crate::audio::SoundEffect;
use bevy::prelude::*;
use sukid_shared::arena::Arena;
use sukid_shared::battery::Supply;
use sukid_shared::city::LampKind;
use sukid_shared::decorations::DecorationKind;
use sukid_shared::items::{ItemKind, Loaded};
use sukid_shared::props::PropKind;
use sukid_shared::samovar::{WARMTH, is_upright};
use sukid_shared::uses::SwitchedOff;

/// The light of a headlamp: an old bulb's, behind thick glass.
const HEADLAMP: Vec3 = Vec3::new(1.3, 1.02, 0.66);
/// From how much left in its batteries on a train's lamps falter.
const FALTERING: f32 = 0.5;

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
    // Down the track ahead of the train it is on.
    if kind == PropKind::Headlamp {
        return Some(Carries(vec![Lamp {
            underground: true,
            carried: true,
            color: HEADLAMP,
            aim: Vec3::X,
            ..Lamp::new(
                &Transform::from_xyz(0.24, 0.05, 0.0),
                520_000.0,
                34.0,
                LampKind::Sodium,
            )
        }]));
    }
    if kind == PropKind::Telephone {
        return Some(Carries(vec![merchant::telephone_lamp()]));
    }
    if kind == PropKind::Item(ItemKind::Flashlight) {
        return Some(Carries(vec![flashlight::lamp()]));
    }
    let (at, intensity, range, lamp) = match kind {
        // Under its hood, over the head of who stands in it.
        PropKind::Charger => (Vec3::new(0.53, 0.7, 0.0), 90_000.0, 4.5, LampKind::Bulb),
        PropKind::Decoration(DecorationKind::StandingLamp) => {
            (Vec3::Y * 0.62, 220_000.0, 8.0, LampKind::Bulb)
        }
        // Under its hood, on its fuse: whoever looks for one sees it from far down a dark line.
        PropKind::FuseBoard => (Vec3::new(0.0, 0.8, 0.2), 75_000.0, 4.0, LampKind::Bulb),
        PropKind::Samovar => (Vec3::Y * -0.41, 110_000.0, WARMTH, LampKind::Flame),
        _ => return None,
    };
    Some(Carries(vec![Lamp {
        // Its own light, day and night.
        underground: true,
        carried: true,
        ..Lamp::new(&Transform::from_translation(at), intensity, range, lamp)
    }]))
}

/// What carries lamps: where it is, and what tells whether they are lit.
type Carrier = (
    &'static Carries,
    &'static Transform,
    Option<&'static PropKind>,
    (
        Has<SwitchedOff>,
        Option<&'static Supply>,
        Option<&'static Loaded>,
    ),
);

/// Whether what carries lamps is lit at `time` seconds: until its switch turns it off, a samovar while it
/// stands, a train's car but for the moments its batteries fail it.
fn is_lit(
    turn: Quat,
    kind: Option<&PropKind>,
    (switched_off, supply, loaded): (bool, Option<&Supply>, Option<&Loaded>),
    time: f32,
) -> bool {
    !switched_off
        // A flashlight that was put down off.
        && loaded != Some(&Loaded(0))
        && (kind != Some(&PropKind::Samovar) || is_upright(turn))
        && !supply.is_some_and(|supply| falters(0xba77, faltering(*supply), time))
}

/// How often a train's lamps falter with so little left, in windows out of sixteen (see [`falters`]): now and
/// then from half a battery down, then more and more, all the time on its last.
fn faltering(Supply(left): Supply) -> u32 {
    let gone = (1.0 - left / FALTERING).max(0.0);
    (16.0 * gone * gone).ceil() as u32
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
pub(super) fn carry_lamps(
    time: Res<Time>,
    arena: Option<Res<Arena>>,
    carriers: Query<(Entity, Carrier)>,
    mut carried: ResMut<CarriedLamps>,
) {
    let now = time.elapsed_secs_wrapped();
    let arena = arena.as_deref();
    let mut carriers: Vec<_> = carriers.iter().collect();
    // In the same order on every frame.
    carriers.sort_unstable_by_key(|(entity, _)| *entity);
    let lamps: Vec<Lamp> = carriers
        .into_iter()
        .flat_map(|(_, (Carries(lamps), place, kind, power))| {
            // One that is out stays in the list: a list of another size binds every material again.
            let power = f32::from(u8::from(is_lit(place.rotation, kind, power, now)));
            lamps.iter().map(move |lamp| {
                let (position, aim) = (
                    place.transform_point(lamp.position),
                    place.rotation * lamp.aim,
                );
                Lamp {
                    position,
                    aim,
                    brightness: lamp.brightness * power,
                    beam: (lamp.beam).map(|far| match arena {
                        Some(arena) if power > 0.0 => stopped(arena, position, aim, far),
                        _ => far,
                    }),
                    ..*lamp
                }
            })
        })
        .collect();
    if carried.0 != lamps {
        carried.0 = lamps;
    }
}

/// How far a beam of light from `at` along `aim` goes, up to `far`: past the furthest wall it is on, or it would
/// light the other side of it, what moves having no shadow map.
fn stopped(arena: &Arena, at: Vec3, aim: Vec3, far: f32) -> f32 {
    let (right, up) = aim.any_orthonormal_pair();
    let ways = [Vec3::ZERO, right, up, -right, -up].map(|aside| (aim + aside * 0.36).normalize());
    let walls = ways.map(|way| arena.stops_shot(at, way, far).unwrap_or(far) * way.dot(aim));
    walls.into_iter().fold(0.0, f32::max) + 0.7
}

/// Moves the glows of carried lamps with them, and puts out those of what is gone.
fn carry_coronas(
    time: Res<Time>,
    carriers: Query<Carrier>,
    mut coronas: Query<(Entity, &CarriedCorona, &mut Corona)>,
    mut commands: Commands,
) {
    let now = time.elapsed_secs_wrapped();
    for (entity, corona, mut glow) in &mut coronas {
        match carriers.get(corona.by) {
            Ok((Carries(lamps), place, kind, power)) => {
                let lamp = &lamps[corona.lamp];
                let is_lit = lamp.brightness > 0.01 && is_lit(place.rotation, kind, power, now);
                glow.follow(is_lit.then(|| place.transform_point(lamp.position)));
            }
            Err(_) => commands.entity(entity).despawn(),
        }
    }
}

/// What shines in the model of what carries lamps doesn't once they are out.
fn dim_shades(
    time: Res<Time>,
    carriers: Query<(Carrier, &Children)>,
    mut parts: Query<(&Shining, &mut MeshMaterial3d<RetroMaterial>)>,
) {
    let now = time.elapsed_secs_wrapped();
    for ((_, place, kind, power), children) in &carriers {
        let is_lit = is_lit(place.rotation, kind, power, now);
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

/// A switch clicks, on or off: a flashlight's too, as a blow on it turns it.
fn click(
    listener: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    off: Query<Entity, Added<SwitchedOff>>,
    mut on: RemovedComponents<SwitchedOff>,
    turned: Query<Entity, (Changed<Loaded>, With<Carries>)>,
    // Not those of the props that come into sight.
    props: Query<(&GlobalTransform, Ref<Carries>, &PropKind)>,
    mut commands: Commands,
) {
    for prop in off.iter().chain(on.read()).chain(&turned) {
        if let Ok((at, lamps, kind)) = props.get(prop)
            && !lamps.is_added()
            // Its fuse is heard instead.
            && *kind != PropKind::FuseBoard
        {
            let at = at.translation();
            let (click, speed) = match kind {
                PropKind::Item(_) => (SoundEffect::TorchClick, 1.0),
                _ => (SoundEffect::Lever, 1.8),
            };
            play(&mut commands, &listener, click, at, speed);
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
        app.init_resource::<Time>();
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
        // A flashlight put down is as it was in the hand.
        app.world_mut().despawn(lamp);
        let kind = PropKind::Item(ItemKind::Flashlight);
        let flashlight = (kind, of_prop(kind).unwrap(), Transform::default());
        let flashlight = app.world_mut().spawn(flashlight).id();
        for left in [1, 0, 1] {
            app.world_mut().entity_mut(flashlight).insert(Loaded(left));
            assert_eq!(lit(&mut app), [left > 0, false]);
        }
    }

    #[test]
    fn a_trains_lamps_falter_more_and_more_as_its_batteries_drain() {
        let dark = |left| {
            let out = |i: &u32| {
                let power = (false, Some(&Supply(left)), None);
                !is_lit(Quat::IDENTITY, None, power, *i as f32 / 60.0)
            };
            // Of ten minutes.
            (0..36_000).filter(out).count() as f32 / 36_000.0
        };
        assert_eq!([dark(1.0), dark(FALTERING)], [0.0; 2]);
        let shares = [0.45, 0.3, 0.2, 0.1, 0.0].map(dark);
        assert!(shares.is_sorted_by(|a, b| a < b), "{shares:?}");
        assert!(0.0 < shares[0] && shares[0] < 0.06, "{shares:?}");
        // Never out for good before they are flat.
        assert!((0.4..0.6).contains(&shares[4]), "{shares:?}");
    }
}
