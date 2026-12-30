//! Generates the "Zarya", the department store over a metro station (`crates/shared/maps/mall.sukmap`): its ground, its
//! station, the store in parts, and who and what is in it.
//!
//! ```sh
//! cargo run -p sukid_shared --example mall
//! ```
//!
//! The store itself is a script (`tools/blender/fixtures/models/univermag.py`): run this after building it again. Every
//! number below is in the metres it was designed in, [`FIXTURE_SCALE`] times smaller than it is built.

use bevy::math::{Vec2, Vec3, Vec4};
use core::f32::consts::{FRAC_PI_2, PI};
use std::path::Path;
use sukid_shared::arena::Arena;
use sukid_shared::city::tunnel::ModuleKind;
use sukid_shared::city::{Element, FIXTURE_SCALE, Fixture, FixtureKind, Module, Part, PartShape};
use sukid_shared::decorations::DecorationKind;
use sukid_shared::items::ItemKind;
use sukid_shared::map::{Creature, Map, Placement};
use sukid_shared::npc::NpcKind;
use sukid_shared::pack::MapPack;
use sukid_shared::pickups::PickupKind;
use sukid_shared::pose::Pose;
use sukid_shared::props::PropKind;
use sukid_shared::sky::{MapSky, Weather};
use sukid_shared::terrain::Terrain;

const S: f32 = FIXTURE_SCALE;
/// How high the street is, in meters: the station's hall lies [`DEPTH`] below it.
const GROUND: f32 = 4.0;
const DEPTH: f32 = 8.0;
/// Where the station's entry is, so that its stairs come up in the hole of the store's floor, towards the nave.
const STATION: Vec2 = Vec2::new(-48.0, 53.0);
/// The tops of the store's three floors, over the street, and how far from the middle of its nave the shops' fronts are.
const FLOORS: [f32; 3] = [0.15, 4.9, 9.65];
const FRONT: f32 = 7.8;
/// The top of a counter, over its floor.
const COUNTER: f32 = 1.01;

fn main() {
    let mut map = Map::empty(Vec2::new(60.0, 64.0));
    map.seed = 1980;
    // Five to twelve, as all the store's clocks: the moon stands over the hole of the vault, and the snow falls
    // through it.
    map.sky = MapSky {
        time: 0.9965,
        weather: Weather::Snow,
        frozen: true,
        permanent_snow: true,
    };
    map.terrain = Some(terrain());
    let module = |kind, at: Vec2, yaw| {
        Element::Module(Module {
            kind,
            at,
            height: GROUND - DEPTH,
            yaw,
        })
    };
    map.elements = vec![
        Element::Ground,
        module(ModuleKind::StationExitEnd, STATION, FRAC_PI_2),
        module(ModuleKind::DeadEndBuffer, STATION, -FRAC_PI_2),
        module(
            ModuleKind::DeadEndBricked,
            STATION - Vec2::new(0.0, 80.0),
            FRAC_PI_2,
        ),
    ];
    let store = Fixture {
        kind: FixtureKind::Univermag,
        at: Vec2::ZERO,
        yaw: 0.0,
        height: 0.0,
    };
    let parts = store.broken_apart(GROUND, "Univermag", &mut map.groups);
    map.elements.extend(parts.into_iter().map(Element::Part));
    map.elements.push(Element::Part(room()));
    map.spawns = [(-18.5, 2.6), (-18.5, -2.6), (-17.0, 0.0), (-20.0, 3.4)]
        .map(|(x, z)| Pose::on_ground(Vec2::new(x, z) * S).facing(-FRAC_PI_2))
        .to_vec();
    map.props = props();
    map.creatures = creatures();
    map.check().expect("a sound map");
    let arena = Arena::new(&map);
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("maps/mall.sukmap");
    let pack = MapPack::of(map);
    pack.save(&path).expect("the map written");
    println!(
        "{}: {} elements, {} props, {} doors",
        path.display(),
        pack.map.elements.len(),
        pack.map.props.len(),
        arena.doors().len()
    );
}

/// Where something of a shop is, in the world: `at` from the middle of its front, its goods towards `-z`. The shop's
/// middle is `x` along the nave, on a floor and a side of it (-1 or 1).
fn shop(x: f32, floor: usize, side: f32) -> impl Fn(Vec3) -> Vec3 {
    move |at| {
        let along = Vec3::new(-side * at.x, at.y, -side * at.z);
        (Vec3::new(x, FLOORS[floor], side * FRONT) + along) * S + Vec3::Y * GROUND
    }
}

/// What is found in the store, each thing where it was sold, but what it takes to open its strongroom: the breaker, up in
/// the booth. A prop is placed by its middle, a little over what it lies on.
fn props() -> Vec<Placement> {
    let lying = |kind: PropKind, at: Vec3, yaw: f32| {
        let placed = Placement::new(kind, at, yaw);
        // Items lie on their side, whatever that is.
        let size = kind.definition().shape.size();
        let half = (placed.orientation().inverse() * Vec3::Y).abs().dot(size) / 2.0;
        Placement::new(kind, at + Vec3::Y * (half + 0.02), yaw)
    };
    let item = PropKind::Item;
    let supply = PropKind::Pickup;
    let furnishing = PropKind::Decoration;
    let hunter = shop(9.0, 0, -1.0);
    let photo = shop(-3.0, 2, 1.0);
    let strongroom = shop(22.5, 0, -1.0);
    let cloakroom = shop(-25.5, 0, 1.0);
    let furniture = shop(-15.0, 1, 1.0);
    let toys = shop(-15.0, 2, -1.0);
    let crockery = shop(9.0, 1, 1.0);
    let cafe = shop(-15.0, 2, 1.0);
    let hardware = shop(9.0, 0, 1.0);
    let nave = |x: f32, floor: usize, z: f32| Vec3::new(x, FLOORS[floor], z) * S + Vec3::Y * GROUND;
    let on = |x: f32, z: f32| Vec3::new(x, COUNTER, z);
    let breaker = PropKind::Breaker.definition().shape.size();
    let shutter = PropKind::Shutter.definition().shape.size();
    vec![
        // On the booth's back wall, its blades down.
        Placement::new(
            PropKind::Breaker,
            nave(29.65, 2, 0.0) + Vec3::new(-breaker.z / 2.0, 1.55, 0.0),
            -FRAC_PI_2,
        ),
        Placement::new(
            PropKind::Shutter,
            strongroom(Vec3::ZERO) + Vec3::Y * shutter.y / 2.0,
            0.0,
        ),
        // Self-service: two trolleys in their bay, one by the fountain, one that went over upstairs, and what
        // somebody was wheeling away.
        lying(
            PropKind::Trolley,
            cloakroom(Vec3::new(-3.0, 0.0, -1.4)),
            0.0,
        ),
        lying(
            PropKind::Trolley,
            cloakroom(Vec3::new(-2.9, 0.0, -2.5)),
            0.1,
        ),
        lying(PropKind::Trolley, nave(-14.6, 0, 3.0), 0.7),
        lying(PropKind::Trolley, nave(6.4, 1, -6.2), 2.8),
        lying(PropKind::Trolley, nave(-4.6, 2, 6.0), 1.9),
        // Hunting and fishing: a rifle left, and what it fires.
        lying(item(ItemKind::Rifle), hunter(on(-3.4, -4.55)), 0.2),
        lying(item(ItemKind::Pistol), hunter(on(-1.1, -4.6)), 1.1),
        lying(supply(PickupKind::Ammo), hunter(on(-2.2, -4.65)), 0.1),
        lying(supply(PickupKind::Ammo), hunter(on(-4.6, -4.65)), -0.3),
        lying(
            supply(PickupKind::Ammo),
            hunter(Vec3::new(1.4, 0.0, -6.4)),
            0.5,
        ),
        lying(
            item(ItemKind::Hammer),
            hardware(Vec3::new(0.2, 0.0, -3.4)),
            0.8,
        ),
        lying(
            item(ItemKind::Bat),
            shop(-3.0, 2, -1.0)(Vec3::new(0.3, 0.0, -2.0)),
            0.8,
        ),
        lying(item(ItemKind::Camera), photo(on(3.9, -3.0)), PI + 0.35),
        lying(supply(PickupKind::FirstAid), cafe(on(1.3, -5.45)), 0.2),
        lying(
            supply(PickupKind::FirstAid),
            hardware(Vec3::new(-0.8, 0.0, -6.2)),
            0.2,
        ),
        // Up in the booth, by its desk, for what throwing the breaker brings.
        lying(supply(PickupKind::Ammo), nave(26.1, 2, 2.2), 1.5),
        // What makes a car a home.
        lying(
            furnishing(DecorationKind::Armchair),
            furniture(Vec3::new(4.2, 0.0, -5.2)),
            2.6,
        ),
        lying(
            furnishing(DecorationKind::StandingLamp),
            furniture(Vec3::new(-1.9, 0.0, -5.9)),
            0.0,
        ),
        lying(
            furnishing(DecorationKind::TeddyBear),
            toys(Vec3::new(2.4, 0.0, -5.2)),
            0.4,
        ),
        lying(
            furnishing(DecorationKind::TeddyBear),
            toys(Vec3::new(3.3, 0.0, -5.5)),
            -0.3,
        ),
        lying(
            furnishing(DecorationKind::PottedPlant),
            cafe(Vec3::new(4.9, 0.0, -1.2)),
            0.0,
        ),
        lying(PropKind::Samovar, crockery(Vec3::new(0.0, 0.0, -2.2)), 0.0),
        // Behind the shutter: what a crew came for.
        lying(
            PropKind::Battery,
            strongroom(Vec3::new(-0.8, 0.43, -5.3)),
            0.0,
        ),
        lying(
            PropKind::Battery,
            strongroom(Vec3::new(0.8, 0.43, -5.3)),
            0.0,
        ),
        lying(
            supply(PickupKind::Ammo),
            strongroom(Vec3::new(-2.6, 0.0, -5.6)),
            0.3,
        ),
        lying(
            supply(PickupKind::Ammo),
            strongroom(Vec3::new(-2.6, 0.0, -4.9)),
            0.0,
        ),
        lying(
            supply(PickupKind::FirstAid),
            strongroom(Vec3::new(2.6, 0.0, -5.4)),
            0.2,
        ),
        lying(item(ItemKind::Rifle), strongroom(on(-4.6, -3.0)), 1.6),
        lying(
            furnishing(DecorationKind::Gnome),
            strongroom(on(4.6, -3.4)),
            -1.2,
        ),
        lying(
            furnishing(DecorationKind::Radio),
            strongroom(Vec3::new(3.0, 0.0, -2.0)),
            -0.6,
        ),
    ]
}

/// Who waits in the dark: Grandfather Frost on his plinth, before the tree, facing whoever comes up from the metro; and
/// zombies among the dummies, at the buffet's table, or on a footbridge, looking at the tree.
fn creatures() -> Vec<Creature> {
    let standing = |kind, at: Vec3, yaw: f32| Creature {
        kind,
        pose: Pose::at(at + Vec3::Y * 0.02).facing(yaw),
    };
    let zombie = |at, yaw| standing(NpcKind::Zombie, at, yaw);
    let nave = |x: f32, floor: usize, z: f32| Vec3::new(x, FLOORS[floor], z) * S + Vec3::Y * GROUND;
    let women = shop(-15.0, 1, -1.0);
    let men = shop(-3.0, 1, -1.0);
    let buffet = shop(-25.5, 0, -1.0);
    let cloakroom = shop(-25.5, 0, 1.0);
    let furniture = shop(-15.0, 1, 1.0);
    let toys = shop(-15.0, 2, -1.0);
    let cafe = shop(-15.0, 2, 1.0);
    let flat = |x: f32, z: f32| Vec3::new(x, 0.0, z);
    vec![
        standing(
            NpcKind::Frost,
            nave(8.7, 0, 0.0) + Vec3::Y * 0.53 * S,
            FRAC_PI_2,
        ),
        zombie(women(flat(0.4, -2.2)), PI - 0.2),
        zombie(women(flat(-3.4, -2.3)), PI + 0.3),
        zombie(men(flat(3.3, -2.3)), PI + 0.2),
        zombie(men(flat(-3.2, -2.2)), PI),
        zombie(buffet(flat(0.0, -2.9)), PI),
        zombie(cloakroom(flat(-1.9, -5.0)), 0.3),
        zombie(furniture(flat(1.7, -3.6)), -FRAC_PI_2),
        zombie(toys(flat(0.4, -5.0)), PI + 0.2),
        zombie(cafe(flat(-1.9, -2.6)), 0.0),
        // Seen from below as one comes up: somebody up there, looking at the tree.
        zombie(nave(-16.4, 1, 0.0), -FRAC_PI_2),
        zombie(nave(18.0, 2, 6.2), 0.3),
    ]
}

/// The store's inside: as long, as wide and as high as it is built, open where its vault fell in.
fn room() -> Part {
    let size = Vec3::new(60.0, 20.0, 30.0) * S;
    Part {
        group: 0,
        at: Vec3::new(0.0, GROUND + size.y / 2.0, 0.0),
        yaw: 0.0,
        shape: PartShape::Interior {
            size,
            // From the vault's glass up to the top of the room, the moon moves by half a meter.
            gap: Vec4::new(-15.0, 0.2, -9.0, 5.2) * S,
        },
    }
}

/// The street: flat, as far as the fog that closes it.
fn terrain() -> Terrain {
    let mut terrain = Terrain::covering(Vec2::new(100.0, 84.0), 4.0).expect("a terrain");
    for row in 0..terrain.rows() {
        for column in 0..terrain.columns() {
            terrain.set_node(column, row, GROUND);
        }
    }
    terrain
}
