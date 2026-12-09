//! Generates Kedrovy, the winter map (`crates/shared/maps/kedrovy.sukmap`): its terrain, its
//! fixtures, props, creatures and places to appear, and the textures of its ground.
//!
//! ```sh
//! cargo run -p sukid_shared --example kedrovy
//! ```
//!
//! It was run once to lay the map out. Since then the map editor is its source: running this
//! again overwrites whatever the editor changed. The design is in
//! `.10x/specs/2026-12-01-kedrovy-map.md`.
//!
//! Every number below is in the meters the settlement was designed in; it is built
//! [`FIXTURE_SCALE`] times bigger, like the fixtures standing on it.

use bevy::math::{Mat3, Vec2, Vec3};
use core::f32::consts::{FRAC_PI_2, PI, TAU};
use std::path::Path;
use sukid_shared::arena::Arena;
use sukid_shared::city::{Clip, Element, FIXTURE_SCALE, Fixture, FixtureKind};
use sukid_shared::items::ItemKind;
use sukid_shared::map::{Creature, Map, Placement};
use sukid_shared::npc::NpcKind;
use sukid_shared::pack::{Asset, AssetKind, MapPack};
use sukid_shared::pickups::PickupKind;
use sukid_shared::pose::Pose;
use sukid_shared::props::PropKind;
use sukid_shared::sky::{MapSky, Weather};
use sukid_shared::terrain::{Surface, Terrain};

/// The settlement stands this high: the shelter and the pits are dug below it.
const D: f32 = 3.5;
/// How many times bigger than its numbers the settlement is built.
const S: f32 = FIXTURE_SCALE;
/// Where the garages stand (on a node of the grid), and the tunnel's portal.
const GARAGES: Vec2 = Vec2::new(-47.5, -45.0);
const PORTAL: Vec2 = Vec2::new(62.5, 0.0);
/// The ground's textures, in the order of the pack (their slots).
const GROUND: [&str; 4] = ["snow_ground", "packed_snow", "ice", "forest_snow"];
const SNOW: Surface = Surface::Custom(0);
const ROAD: Surface = Surface::Custom(1);
const ICE: Surface = Surface::Custom(2);
const FOREST: Surface = Surface::Custom(3);

fn main() {
    let mut map = Map::empty(Vec2::new(88.0, 62.0) * S);
    map.seed = 1979;
    // A winter night that stays one, under a snow that never melts.
    map.sky = MapSky {
        time: 0.95,
        weather: Weather::Snow,
        frozen: true,
        permanent_snow: true,
    };
    map.terrain = Some(terrain());
    map.elements = elements().into_iter().map(grown).collect();
    map.spawns = spawns();
    map.creatures = creatures();
    let arena = Arena::new(&map);
    map.props = props(&arena);
    map.check().expect("a sound map");
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("maps");
    let assets = GROUND
        .iter()
        .map(|name| Asset {
            name: (*name).to_owned(),
            kind: AssetKind::Texture,
            bytes: std::fs::read(folder.join("kedrovy_assets").join(format!("{name}.png")))
                .expect("the ground's textures (tools/generate_textures.py)"),
        })
        .collect();
    let pack = MapPack { map, assets };
    let path = folder.join("kedrovy.sukmap");
    pack.save(&path).expect("the map written");
    println!(
        "{}: {} elements, {} props, {} doors",
        path.display(),
        pack.map.elements.len(),
        pack.map.props.len(),
        arena.doors().len()
    );
}

// --- The ground ---------------------------------------------------------------------------------

/// A smooth step from 0 to 1 as `t` goes from 0 to 1.
fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Rolling bumps, the same everywhere they're asked: drifts, hummocks.
fn bumps(p: Vec2, scale: f32) -> f32 {
    ((p.x * 0.37 / scale).sin() * (p.y * 0.29 / scale).cos()
        + (p.x * 0.13 / scale + p.y * 0.21 / scale).sin())
        * 0.5
}

/// How high the mountain rises over the settlement at `p`: from x 50 m eastwards, with the cut of
/// the road towards the portal.
fn mountain(p: Vec2) -> f32 {
    let rise = 40.0 * smooth((p.x - 50.0) / 26.0) + 6.0 * smooth((p.x - 80.0) / 60.0);
    let rough = 2.5 * bumps(p, 2.0).abs() * smooth((p.x - 55.0) / 10.0);
    let mut height = rise + rough;
    // The road's cut, narrowing into the portal.
    if p.x < PORTAL.x + 2.0 {
        let open = smooth((p.y.abs() - 5.5) / 7.0);
        height *= open;
    }
    height
}

/// The height of the ground at `p`, in meters.
fn height(p: Vec2) -> f32 {
    let (x, z) = (p.x, p.y);
    let mut h = D;
    // North: the forest's slope, from behind the garages.
    if z < -48.0 {
        h += 2.85 * smooth((-48.0 - z) / 8.0) + 0.09 * (-56.0 - z).max(0.0) + 0.8 * bumps(p, 1.5);
    }
    // South: the river's bank, the ice, the far bank.
    if z > 36.0 {
        let bank = smooth((z - 37.0) / 9.0);
        let far = smooth((z - 82.0) / 18.0);
        h = h - (h - 1.0) * bank + far * (D + 7.0 + 1.5 * bumps(p, 2.0));
    }
    // East: the mountain.
    h += mountain(p);
    // Snowbanks pushed by the plough along the road, broken where people cross.
    let side = z.signum();
    let open_north = (-30.0..-22.0).contains(&x) || (29.0..39.0).contains(&x) || x < -68.0;
    let open_south = (-36.0..-16.0).contains(&x) || (10.0..50.0).contains(&x);
    let open = if side < 0.0 { open_north } else { open_south };
    if !open && x < PORTAL.x - 8.0 {
        h += 0.9 * (1.0 - (z.abs() - 7.5).abs() / 2.5).max(0.0);
    }
    // The garages: level in front, dug under the shelter, the slope at their roofs' height behind.
    let local = p - GARAGES;
    if (-10.0..=0.0).contains(&local.x) && (-15.0..=-2.5).contains(&local.y) {
        return 0.0;
    }
    if (-15.0..=15.0).contains(&local.x) {
        if (-7.5..=0.0).contains(&local.y) {
            return D;
        }
        if (-17.6..-10.0).contains(&local.y) && local.x.abs() <= 13.6 {
            return D + 2.75;
        }
    }
    // The tunnel: the road under its vault, the rock beside it at its cap's height.
    let tunnel = p - PORTAL;
    if (-2.5..=32.5).contains(&tunnel.x) {
        if tunnel.y.abs() <= 5.0 {
            return D;
        }
        // Behind the portal's face: in front of it, this would ramp up the road's shoulders.
        if tunnel.y.abs() <= 10.0 && tunnel.x >= 2.5 {
            return D + 16.0;
        }
    }
    // The road itself, flat.
    if z.abs() <= 5.0 && x < PORTAL.x {
        return D;
    }
    // Down to the plain at the edge of the terrain, beyond everything.
    let edge = smooth(((x.abs() - 125.0) / 25.0).max((z.abs() - 95.0) / 25.0));
    h * (1.0 - edge) + 0.5 * edge
}

/// What the ground at `p` is painted with.
fn surface(p: Vec2) -> Surface {
    let (x, z) = (p.x, p.y);
    if z > 45.0 && z < 80.0 {
        return ICE;
    }
    if mountain(p) > 9.0 {
        return Surface::Rock;
    }
    if z < -58.0 || z > 82.0 || mountain(p) > 3.0 {
        return FOREST;
    }
    let paths = [
        // The road, and the paths trodden from it.
        (z.abs() <= 5.0 && x < PORTAL.x + 30.0),
        ((-26.5..=-22.5).contains(&x) && (-30.0..=-5.0).contains(&z)),
        ((-26.5..=17.5).contains(&x) && (-30.0..=-27.0).contains(&z)),
        ((-62.5..=-25.0).contains(&x) && (-45.0..=-40.0).contains(&z)),
        ((17.5..=30.0).contains(&x) && (-32.5..=-29.5).contains(&z)),
        ((-35.0..=-15.0).contains(&x) && (5.0..=10.0).contains(&z)),
        ((-80.0..=-70.0).contains(&x) && (-12.5..=-5.0).contains(&z)),
        ((12.5..=35.0).contains(&x) && (5.0..=8.0).contains(&z)),
    ];
    if paths.into_iter().any(|on| on) {
        return ROAD;
    }
    SNOW
}

fn terrain() -> Terrain {
    // The grid as designed, whose nodes the functions above are written for, and the one built:
    // the same nodes, spread 15% further. Each node takes its height from the design's node of the
    // same place in the grid, exactly: the dug edges of the garages fall on nodes.
    let design = Terrain::covering(Vec2::new(150.0, 120.0), 2.5).expect("a terrain");
    assert_eq!(
        design.cell(),
        2.5,
        "the garages and the tunnel are laid on a 2.5 m grid"
    );
    let mut terrain = Terrain::covering(Vec2::new(172.5, 138.0), 2.875).expect("a terrain");
    assert_eq!(
        (terrain.columns(), terrain.rows(), terrain.cell()),
        (design.columns(), design.rows(), 2.5 * S),
        "the built grid is the designed one, bigger"
    );
    for row in 0..terrain.rows() {
        for column in 0..terrain.columns() {
            let at = design.node_position(column, row);
            terrain.set_node(column, row, height(at).max(0.0) * S);
        }
    }
    for row in 0..terrain.rows() - 1 {
        for column in 0..terrain.columns() - 1 {
            let at = design.cell_position(column, row);
            terrain.set_surface(column, row, surface(at));
        }
    }
    terrain
}

// --- What stands on it --------------------------------------------------------------------------

fn fixture(kind: FixtureKind, x: f32, z: f32, yaw: f32) -> Element {
    Element::Fixture(Fixture {
        kind,
        at: Vec2::new(x, z),
        yaw,
        height: 0.0,
    })
}

/// An element laid out in design meters, as big as it is built.
fn grown(element: Element) -> Element {
    match element {
        Element::Fixture(fixture) => Element::Fixture(Fixture {
            at: fixture.at * S,
            height: fixture.height * S,
            ..fixture
        }),
        Element::Clip(clip) => Element::Clip(Clip {
            at: clip.at * S,
            height: clip.height * S,
            size: clip.size * S,
            ..clip
        }),
        element => element,
    }
}

/// A wall for bodies, from `a` to `b` on the ground plane, `high` meters tall.
fn clip(a: Vec2, b: Vec2, high: f32) -> Element {
    let along = b - a;
    Element::Clip(Clip {
        at: (a + b) / 2.0,
        yaw: (-along.y).atan2(along.x),
        scale: 1.0,
        height: -2.0,
        size: Vec3::new(along.length(), high, 0.6),
    })
}

fn elements() -> Vec<Element> {
    use FixtureKind as K;
    let mut e = vec![Element::Ground];
    // The buildings.
    e.push(fixture(K::PanelBlock, -2.5, -20.0, 0.0));
    e.push(fixture(K::Garages, GARAGES.x, GARAGES.y, 0.0));
    e.push(fixture(K::BoilerHouse, 37.5, -32.5, 0.0));
    e.push(fixture(K::Shop, 22.5, 7.5, PI));
    e.push(fixture(K::MilitiaPost, -75.0, -10.5, 0.0));
    e.push(fixture(K::Substation, 46.0, 14.0, -FRAC_PI_2));
    e.push(fixture(K::Tunnel, PORTAL.x, PORTAL.y, -FRAC_PI_2));
    // Along the road: lamps on both sides, the bus stop, the kiosk, the telephone, the memorial.
    for x in [-80.0, -55.0, -30.0, -5.0, 20.0, 45.0] {
        e.push(fixture(K::StreetLamp, x, -7.0, 0.0));
    }
    for x in [-67.5, -42.5, -17.5, 7.5, 32.5] {
        e.push(fixture(K::StreetLamp, x, 7.0, PI));
    }
    // Lamps of the road beyond the closed barrier, unreachable, into the dark.
    for x in [-105.0, -130.0] {
        e.push(fixture(K::StreetLamp, x, -7.0, 0.0));
    }
    e.push(fixture(K::BusStop, -30.0, 8.6, PI));
    e.push(fixture(K::Kiosk, -23.0, 9.0, PI));
    e.push(fixture(K::PhoneBooth, -19.5, 8.4, PI + 0.2));
    e.push(fixture(K::Memorial, -7.5, 16.0, PI));
    e.push(fixture(K::RoadSign, -85.0, 6.5, PI));
    e.push(fixture(K::RoadSign, 50.0, -6.5, 0.0));
    // The heating pipes: from the boiler house to the block, and over the road to the shop.
    e.push(fixture(K::PipeRun, 19.0, -30.0, 0.0));
    e.push(fixture(K::PipeRun, 33.5, -23.5, FRAC_PI_2));
    e.push(fixture(K::PipeRun, 33.5, -11.5, FRAC_PI_2));
    e.push(fixture(K::PipeArch, 33.5, 0.5, FRAC_PI_2));
    e.push(fixture(K::PipeRun, 39.5, 6.5, 0.0));
    // The courtyard: hockey box, playground, benches, laundry, bins, a snowman, the watchman's fire.
    e.push(fixture(K::HockeyBox, -12.5, -35.0, 0.0));
    e.push(fixture(K::Rocket, 6.0, -34.0, 0.4));
    e.push(fixture(K::Swings, 11.5, -40.0, 0.3));
    e.push(fixture(K::PullUpBar, 2.0, -42.5, -0.1));
    e.push(fixture(K::Bench, 8.5, -29.0, PI));
    e.push(fixture(K::Bench, 15.0, -34.0, -FRAC_PI_2));
    e.push(fixture(K::Clothesline, 14.5, -45.0, 0.2));
    e.push(fixture(K::Bins, 19.5, -19.0, -FRAC_PI_2));
    e.push(fixture(K::Snowman, -1.0, -45.5, 0.6));
    e.push(fixture(K::FireBarrel, -31.5, -41.5, 0.0));
    e.push(fixture(K::StreetLamp, -4.0, -30.5, FRAC_PI_2));
    e.push(fixture(K::StreetLamp, -27.0, -38.0, 0.0));
    // Fences: the gardens south of the road, the boiler house's yard.
    e.push(fixture(K::WoodenFence, 4.0, 30.0, 0.0));
    e.push(fixture(K::WoodenFence, 12.5, 31.0, 0.15));
    e.push(fixture(K::WoodenFence, -4.5, 29.5, -0.1));
    e.push(fixture(K::ConcreteFence, 46.0, -24.0, FRAC_PI_2));
    e.push(fixture(K::ConcreteFence, 50.0, -48.0, 0.0));
    e.push(fixture(K::Bench, -12.5, 20.5, PI));
    e.push(fixture(K::Bench, -2.5, 20.5, PI));
    // The taiga: pines and firs to the north and on the far bank, birches in the settlement.
    let mut rng = sukid_shared::city::rng::Rng::new(1979);
    for k in 0..70 {
        let x = rng.range(-150.0, 150.0);
        let z = rng.range(-118.0, -57.0);
        let near_garages = (x - GARAGES.x).abs() < 16.0 && z > -64.0;
        if near_garages || (x > 50.0 && z > -70.0) {
            continue;
        }
        let kind = if k % 3 == 0 { K::Fir } else { K::Pine };
        e.push(fixture(kind, x, z, rng.range(0.0, TAU)));
    }
    for _ in 0..40 {
        let x = rng.range(-150.0, 120.0);
        let z = rng.range(84.0, 118.0);
        e.push(fixture(K::Pine, x, z, rng.range(0.0, TAU)));
    }
    for _ in 0..16 {
        let x = rng.range(75.0, 150.0);
        let z = rng.range(-110.0, 110.0);
        if z.abs() > 14.0 {
            e.push(fixture(K::Fir, x, z, rng.range(0.0, TAU)));
        }
    }
    for (x, z) in [
        (-27.5, -12.0),
        (-24.0, -26.0),
        (17.0, -13.0),
        (-36.0, 14.0),
        (-30.0, 22.0),
        (3.0, 22.0),
        (38.0, 26.0),
        (-50.0, 18.0),
        (-62.0, -22.0),
        (-40.0, -28.0),
        (23.0, -45.0),
        (-85.0, -25.0),
        (-70.0, 24.0),
        (52.0, 30.0),
    ] {
        e.push(fixture(K::Birch, x, z, rng.range(0.0, TAU)));
    }
    for (x, z) in [(-58.0, 12.0), (40.0, 33.0), (-88.0, 20.0), (54.0, -40.0)] {
        e.push(fixture(K::Rocks, x, z, rng.range(0.0, TAU)));
    }
    // Beyond the limits: the town down the valley, the ridges.
    e.push(fixture(K::FarBlocks, -270.0, 40.0, 0.25));
    e.push(fixture(K::FarBlocks, -300.0, -60.0, -0.2));
    e.push(fixture(K::Ridge, 190.0, -80.0, FRAC_PI_2));
    e.push(fixture(K::Ridge, 200.0, 90.0, FRAC_PI_2 + 0.3));
    e.push(fixture(K::Ridge, -40.0, -200.0, 0.1));
    e.push(fixture(K::Ridge, 60.0, 210.0, -0.2));
    // Invisible walls where the mountain could be climbed: along its foot, and along the road's
    // edges in the cut, whose banks are as steep as the rock (the terrain has no slope too steep
    // to walk).
    e.push(clip(Vec2::new(53.0, -62.0), Vec2::new(53.0, -6.6), 60.0));
    e.push(clip(Vec2::new(53.0, 6.6), Vec2::new(53.0, 62.0), 60.0));
    e.push(clip(Vec2::new(53.0, -6.6), Vec2::new(62.6, -6.6), 60.0));
    e.push(clip(Vec2::new(53.0, 6.6), Vec2::new(62.6, 6.6), 60.0));
    e
}

// --- Who and what is there ----------------------------------------------------------------------

fn spawns() -> Vec<Pose> {
    [
        (-60.0, 0.0, -FRAC_PI_2),
        (-26.0, 13.5, 0.0),
        (-6.0, -46.0, PI),
        (19.0, -38.0, 0.5),
        (10.0, -1.0, FRAC_PI_2),
        (6.0, 25.0, 0.0),
        (-40.0, -22.0, -2.5),
        (44.0, -2.0, FRAC_PI_2),
    ]
    .into_iter()
    .map(|(x, z, yaw)| Pose::on_ground(Vec2::new(x, z) * S).facing(yaw))
    .collect()
}

fn creatures() -> Vec<Creature> {
    let creature = |kind, at: Vec2, yaw| Creature::new(kind, at * S, yaw);
    vec![
        // Cats keep warm in the boiler house, and one in the stairwell of the block.
        creature(NpcKind::Cat, Vec2::new(34.0, -36.0), 0.4),
        creature(NpcKind::Cat, Vec2::new(28.5, -35.5), 2.0),
        creature(NpcKind::Cat, Vec2::new(-11.0, -24.6), 1.0),
        // Pigeons on the square of the memorial.
        creature(NpcKind::Pigeon, Vec2::new(-9.5, 11.5), 0.0),
        creature(NpcKind::Pigeon, Vec2::new(-6.0, 12.5), 2.0),
    ]
}

/// A prop resting on what is under `(x, z)` at about `y` (a floor, a table, a shelf): its pose
/// lifted so it lies on it.
fn on(arena: &Arena, kind: PropKind, x: f32, y: f32, z: f32, yaw: f32) -> Placement {
    let mut placement = Placement::new(kind, Vec3::new(x, 0.0, z), yaw);
    let size = kind.definition().shape.size();
    let half = (Mat3::from_quat(placement.orientation()).abs() * size).y / 2.0;
    let surface = arena.ground(Vec3::new(x, y + 0.3, z));
    placement.pose.position.y = surface + half + 0.02;
    placement
}

/// A point of a fixture placed at `origin`, turned by `yaw`: where its layout's `local` point is.
fn at(origin: Vec2, yaw: f32, local: Vec3) -> Vec3 {
    let turned = sukid_shared::city::turn_by(Vec2::new(local.x, local.z), yaw) + origin;
    Vec3::new(turned.x, local.y, turned.y)
}

fn props(arena: &Arena) -> Vec<Placement> {
    use ItemKind::*;
    use PickupKind::*;
    let mut props = Vec::new();
    let mut put = |kind: PropKind, p: Vec3, yaw: f32| {
        let p = p * S;
        props.push(on(arena, kind, p.x, p.y, p.z, yaw));
    };
    let item = PropKind::Item;
    let supply = PropKind::Pickup;
    // The militia post: the pistol and its rounds on the desk, first aid in the lookout.
    let post = Vec2::new(-75.0, -10.5);
    put(
        item(Pistol),
        at(post, 0.0, Vec3::new(0.5, D + 3.85, 1.95)),
        0.3,
    );
    put(
        supply(Ammo),
        at(post, 0.0, Vec3::new(1.3, D + 3.85, 1.9)),
        0.0,
    );
    put(
        supply(FirstAid),
        at(post, 0.0, Vec3::new(-2.0, D + 3.1, 2.2)),
        0.5,
    );
    // The shelter: the rifle on the radio room's table, rounds on the armoury's crates, first aid
    // on the hall's table.
    let g = GARAGES;
    put(
        item(Rifle),
        at(g, 0.0, Vec3::new(-2.4, D - 2.45, -10.45)),
        0.0,
    );
    put(
        supply(Ammo),
        at(g, 0.0, Vec3::new(-3.7, D - 2.2, -12.2)),
        0.2,
    );
    put(
        supply(FirstAid),
        at(g, 0.0, Vec3::new(-7.4, D - 2.45, -9.0)),
        0.0,
    );
    // Garage 6: the hammer on the bench, the bat by the tyres.
    put(
        item(Hammer),
        at(g, 0.0, Vec3::new(4.6, D + 0.97, -5.5)),
        0.4,
    );
    put(item(Bat), at(g, 0.0, Vec3::new(6.0, D + 0.05, -1.4)), 1.2);
    // The block: a hammer in the flat being redone, rounds in the hunter's room.
    let block = Vec2::new(-2.5, -20.0);
    put(
        item(Hammer),
        at(block, 0.0, Vec3::new(-3.6, D + 7.9, 2.6)),
        0.3,
    );
    put(
        supply(Ammo),
        at(block, 0.0, Vec3::new(-8.4, D + 10.95, 4.4)),
        0.1,
    );
    // The boiler house: first aid in the booth; fuel barrels by the coal store.
    let boiler = Vec2::new(37.5, -32.5);
    put(
        supply(FirstAid),
        at(boiler, 0.0, Vec3::new(1.55, D + 0.9, -0.6)),
        0.0,
    );
    for (x, z) in [(12.0, -1.5), (12.8, -0.8), (13.1, -1.9)] {
        put(PropKind::Barrel, at(boiler, 0.0, Vec3::new(x, D, z)), 0.0);
    }
    // The shop: first aid in the office; crates and planks in its yard.
    let shop = Vec2::new(22.5, 7.5);
    put(
        supply(FirstAid),
        at(shop, PI, Vec3::new(6.3, D + 0.9, -2.2)),
        0.0,
    );
    put(PropKind::Crate, at(shop, PI, Vec3::new(4.0, D, -13.5)), 0.3);
    put(PropKind::Crate, at(shop, PI, Vec3::new(4.9, D, -13.2)), 1.0);
    put(
        PropKind::Plank,
        at(shop, PI, Vec3::new(-5.0, D, -13.2)),
        0.6,
    );
    // The courtyard and the lane: a ball by the hockey box, crates by the garages, a heavy crate.
    put(PropKind::Ball, Vec3::new(-3.0, D, -31.5), 0.0);
    put(PropKind::Crate, Vec3::new(-36.5, D, -43.0), 0.4);
    put(PropKind::HeavyCrate, Vec3::new(-58.0, D, -42.5), 0.1);
    put(PropKind::Plank, Vec3::new(-40.0, D, -42.0), 1.4);
    // The road: a barrel by the militia's blocks, one left by the tunnel's lorry.
    put(PropKind::Barrel, Vec3::new(-84.0, D, -6.5), 0.0);
    put(PropKind::Barrel, Vec3::new(80.5, D, -3.5), 0.0);
    props
}
