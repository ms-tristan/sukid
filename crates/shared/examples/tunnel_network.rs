//! Grows a tunnel network from a seed and writes a picture of it from above (SVG) and its map
//! (RON, for the server's `--map`, the editor or the `photo` example), and the map the server's
//! `--seed` runs, Kedrovy over one of its stations (a `.sukmap`, which brings Kedrovy's textures).
//!
//! ```sh
//! cargo run -p sukid_shared --example tunnel_network -- <seed> <dir>
//! ```
//!
//! In the picture, shells are grey, the track black, stations blue (stairs to the surface) or
//! purple (none), junctions green, dead ends red, and the first station circled; a journey's rockfalls are
//! crossed out in red, its map of the lines is an orange dot, and what others left on the rails dots: yellow
//! the wagon, brown the handcar, blue the metro car.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::Instant;
use sukid_shared::city::tunnel::network::{NetworkParams, generate_under};
use sukid_shared::city::tunnel::{Course, HALF_WIDTH, LINING, Stretch};
use sukid_shared::city::{Element, PartShape};
use sukid_shared::decorations::DecorationKind;
use sukid_shared::pack::MapPack;
use sukid_shared::props::PropKind;
use sukid_shared::train::CarKind;

fn main() {
    let mut args = std::env::args().skip(1);
    let seed: u64 = args
        .next()
        .and_then(|seed| seed.parse().ok())
        .expect("usage: tunnel_network <seed> <dir>");
    let dir = PathBuf::from(args.next().unwrap_or_else(|| ".".into()));

    let params = NetworkParams::JOURNEY;
    let started = Instant::now();
    let towns = ["kedrovy", "mall"].map(|town| {
        let maps = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("maps");
        MapPack::load(&maps.join(format!("{town}.sukmap"))).expect("a town opens")
    });
    let (network, with_towns) = generate_under(seed, &params, &towns);
    let took = started.elapsed();
    let map = network.map();
    let surface = network.stations.iter().filter(|s| s.surface).count();
    println!(
        "seed {seed}: {} modules, {:.0} m of track, {} junctions, {} stations ({surface} to the \
         surface), {:.0} x {:.0} m, grown in {took:.1?}",
        network.modules.len(),
        network.track,
        network.junctions,
        network.stations.len(),
        2.0 * network.reach.x,
        2.0 * network.reach.y,
    );
    for station in &network.stations {
        println!(
            "  station {:>3}: {:>5.0} m along, {}",
            station.module,
            station.distance,
            if station.surface {
                "to the surface"
            } else {
                "deep"
            }
        );
    }

    let half = map.half_extent;
    let mut svg = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' viewBox='{} {} {} {}' width='1000' \
         height='{:.0}' style='background:#f4f1ea'>\n",
        -half.x,
        -half.y,
        2.0 * half.x,
        2.0 * half.y,
        1000.0 * half.y / half.x,
    );
    let path = |stretch: &Stretch| {
        let pieces = (stretch.length / 2.0).ceil().max(1.0) as usize;
        (0..=pieces)
            .map(|i| {
                let p = stretch.point(stretch.length * i as f32 / pieces as f32);
                format!("{:.2},{:.2}", p.x, p.z)
            })
            .collect::<Vec<_>>()
            .join(" ")
    };
    let line = |svg: &mut String, stretch: &Stretch, color: &str, width: f32| {
        let _ = writeln!(
            svg,
            "<polyline points='{}' fill='none' stroke='{color}' stroke-width='{width}'/>",
            path(stretch)
        );
    };
    for module in &network.modules {
        for part in module.kind.parts() {
            let placed = part.placed(module.pivot(), module.yaw);
            if let (PartShape::Bore { .. }, Some(stretch)) = (placed.shape, placed.stretch()) {
                line(&mut svg, &stretch, "#b9b3a7", 2.0 * (HALF_WIDTH + LINING));
            }
        }
    }
    for module in &network.modules {
        for rail in module.rails() {
            line(&mut svg, &rail, "#222", 1.2);
        }
        let middle = module.kind.extent();
        let middle = (middle.0 + middle.1) / 2.0;
        let at = sukid_shared::city::turn_by(bevy::math::Vec2::new(middle.x, middle.z), module.yaw)
            + module.at;
        let mark = match module.kind.course() {
            Course::JunctionLeft | Course::JunctionRight => Some(("#2a9d4b", 7.0)),
            Course::DeadEnd => Some(("#d1453b", 6.0)),
            Course::Gate => Some(("#111", 12.0)),
            _ => None,
        };
        if let Some((color, r)) = mark {
            let _ = writeln!(
                svg,
                "<circle cx='{:.1}' cy='{:.1}' r='{r}' fill='{color}'/>",
                at.x, at.y
            );
        }
    }
    for (i, station) in network.stations.iter().enumerate() {
        let module = network.modules[station.module];
        let (min, max) = module.kind.extent();
        let color = if station.surface {
            "#2f6fd1"
        } else {
            "#8a4fbf"
        };
        let _ = writeln!(
            svg,
            "<rect x='{:.1}' y='{:.1}' width='{:.1}' height='{:.1}' fill='{color}' \
             transform='translate({:.2},{:.2}) rotate({:.1})'/>",
            min.x,
            min.z,
            max.x - min.x,
            max.z - min.z,
            module.at.x,
            module.at.y,
            -module.yaw.to_degrees(),
        );
        if i == 0 {
            let _ = writeln!(
                svg,
                "<circle cx='{:.1}' cy='{:.1}' r='30' fill='none' stroke='#2f6fd1' \
                 stroke-width='3'/>",
                module.at.x, module.at.y
            );
        }
    }
    for element in &with_towns.map.elements {
        let Element::Train(train) = element else {
            continue;
        };
        let color = match train.kind {
            CarKind::Flat => "#e0b020",
            CarKind::Handcar => "#8a5a30",
            CarKind::Metro | CarKind::Merchant => "#2070e0",
        };
        let _ = writeln!(
            svg,
            "<circle cx='{:.1}' cy='{:.1}' r='7' fill='{color}' stroke='black'/>",
            train.at.x, train.at.y
        );
    }
    for prop in &with_towns.map.props {
        let (x, y) = (prop.pose.position.x, prop.pose.position.z);
        let mark = match prop.kind {
            PropKind::Rockfall => format!(
                "<path d='M{} {}l24 24m0 -24l-24 24' stroke='#d11' stroke-width='6'/>",
                x - 12.0,
                y - 12.0
            ),
            PropKind::Decoration(DecorationKind::LineMap) => {
                format!("<circle cx='{x}' cy='{y}' r='9' fill='#f80' stroke='#222'/>")
            }
            _ => continue,
        };
        let _ = writeln!(svg, "{mark}");
    }
    let limit = params.half_extent;
    let _ = writeln!(
        svg,
        "<rect x='{}' y='{}' width='{}' height='{}' fill='none' stroke='#999' \
         stroke-dasharray='8 8'/>\n</svg>",
        -limit,
        -limit,
        2.0 * limit,
        2.0 * limit
    );

    std::fs::create_dir_all(&dir).expect("a directory to write into");
    let svg_path = dir.join(format!("network-{seed}.svg"));
    let map_path = dir.join(format!("network-{seed}.ron"));
    std::fs::write(&svg_path, svg).expect("the picture is written");
    std::fs::write(&map_path, map.to_ron().expect("written")).expect("the map is written");
    let towns_path = dir.join(format!("network-{seed}-towns.sukmap"));
    with_towns
        .save(&towns_path)
        .expect("the map with its towns is written");
    println!(
        "{}\n{}\n{}",
        svg_path.display(),
        map_path.display(),
        towns_path.display()
    );
}
