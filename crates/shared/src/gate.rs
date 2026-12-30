//! The sealed gate, once a journey: two leaves of steel across the line, which rise only once the three boards
//! beside them have their fuses. All the fuses there are feed something already, a board each: the keeper's hut
//! beside the gate, the camp down the side tunnel before it, the station before that.
//!
//! Nothing says so. In that stretch the line is dead, and wherever there is light there is a fuse that makes it:
//! what players learn in the hut, three steps from the gate, and go looking for. A board without its fuse has
//! [`SwitchedOff`](crate::uses::SwitchedOff), and what it feeds is dark (see [`Circuit`]). The server's `gate.rs` has
//! the rules, the client's `game/gate.rs` shows them.
//!
//! The network grows all of it at once (see [`crate::city::tunnel::network`]), six modules one after the other.

use crate::city::tunnel::{BRANCH_OFFSET, Course, HALF_WIDTH, PLATFORM_HEIGHT, heading};
use crate::city::{Element, LampKind, Module, turn_by};
use crate::hall::needs_power;
use crate::map::{Map, Placement};
use crate::pose::Pose;
use crate::props::PropKind;
use bevy::math::{Vec2, Vec3, Vec3Swizzles};
use core::f32::consts::{FRAC_PI_2, PI};

/// The modules of a gate, in the order they are placed: the station, the line to the junction, whose branch the last
/// one closes, the line to the gate.
pub const COURSES: [Course; 6] = [
    Course::Station,
    Course::Straight,
    Course::JunctionLeft,
    Course::Straight,
    Course::Gate,
    Course::DeadEnd,
];
const STATION: usize = 0;
const JUNCTION: usize = 2;
const GATE: usize = 4;
const CAMP: usize = 5;

/// Where the way through the wall is, along the gate's module, in meters: its near face, its far one.
pub const WALL: [f32; 2] = [16.6, 17.6];
/// Half as wide as that way is, and how high.
pub const OPENING: Vec2 = Vec2::new(2.3, 4.3);
/// Where each leaf runs, along the module: the lower one, then the upper one behind it.
const LEAVES: [f32; 2] = [16.18, 16.42];
/// How far a leaf reaches over the one above it, in meters.
const OVERLAP: f32 = 0.06;
/// How long the gate takes to rise, in seconds.
pub const RISES: f32 = 15.0;
/// The keeper's hut: from its least corner to its greatest.
pub const HUT: [Vec3; 2] = [Vec3::new(7.0, 0.0, 4.6), Vec3::new(13.0, 2.6, 8.0)];

/// How thick its walls are.
pub const HUT_WALL: f32 = 0.12;

/// Where a fuse stands on its board, from the board's middle, and how near it is taken in, in meters.
pub const JAWS: Vec3 = Vec3::new(0.0, 0.02, 0.24);
pub const REACH: f32 = 0.5;

/// What a fuse gives its power to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(usize)]
pub enum Circuit {
    /// The keeper's hut.
    Hut,
    /// The camp, and the string of bulbs that leads to it.
    Camp,
    /// The station.
    Station,
    /// The dead line between them: lit once the gate rises.
    Line,
    /// Behind the gate: what is lit there shows only as it rises.
    Beyond,
}

impl Circuit {
    pub const ALL: [Self; 5] = [
        Self::Hut,
        Self::Camp,
        Self::Station,
        Self::Line,
        Self::Beyond,
    ];
}

/// A gate and what feeds it, where a map has them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Site {
    modules: [Module; 6],
}

impl Site {
    /// The gate of `map`, if it has one.
    pub fn of(map: &Map) -> Option<Self> {
        let modules = (map.elements.iter()).filter_map(|element| match element {
            Element::Module(module) => Some(*module),
            _ => None,
        });
        Self::among(&modules.collect::<Vec<_>>())
    }

    /// The gate among `modules`, in the order a network placed them.
    pub fn among(modules: &[Module]) -> Option<Self> {
        let first = find(modules)?;
        let modules = modules[first..].first_chunk().copied()?;
        Some(Self { modules })
    }

    /// A place of one of its modules, in the world.
    fn at(&self, module: usize, local: Vec3) -> Vec3 {
        let module = &self.modules[module];
        let flat = turn_by(local.xz(), module.yaw);
        module.pivot() + Vec3::new(flat.x, local.y, flat.y)
    }

    /// Where `p` is in one of its modules.
    fn local(&self, module: usize, p: Vec3) -> Vec3 {
        let module = &self.modules[module];
        let from = p - module.pivot();
        let flat = turn_by(from.xz(), -module.yaw);
        Vec3::new(flat.x, from.y, flat.y)
    }

    fn placed(&self, module: usize, kind: PropKind, foot: Vec3, yaw: f32) -> Placement {
        let up = Vec3::Y * (kind.definition().shape.size().y / 2.0);
        Placement::new(
            kind,
            self.at(module, foot + up),
            self.modules[module].yaw + yaw,
        )
    }

    /// The boards that hold a fuse as a game starts, what each feeds, facing along `+z` of its own.
    pub fn sources(&self) -> [(Circuit, Placement); 3] {
        // The hut's is seen through its door from the gate's; the camp's from the junction; the station's stands at
        // the end of the platform, where a train going on passes it.
        let board = PropKind::FuseBoard;
        let deep = off_the_wall();
        let hut = Vec3::new(HUT[0].x + HUT_WALL + deep, 0.0, 5.8);
        let camp = Vec3::new(10.6, 0.0, deep - HALF_WIDTH);
        let station = Vec3::new(69.6, PLATFORM_HEIGHT, 4.4);
        [
            (Circuit::Hut, self.placed(GATE, board, hut, FRAC_PI_2)),
            (Circuit::Camp, self.placed(CAMP, board, camp, 0.0)),
            (
                Circuit::Station,
                self.placed(STATION, board, station, -FRAC_PI_2),
            ),
        ]
    }

    /// The three boards of the gate, side by side on its wall.
    pub fn panel(&self) -> [Placement; 3] {
        let deep = off_the_wall();
        [3.7, 4.65, 5.6].map(|z| {
            let foot = Vec3::new(WALL[0] - deep, 0.0, z);
            self.placed(GATE, PropKind::FuseBoard, foot, -FRAC_PI_2)
        })
    }

    /// Where the middle of a leaf of the gate is once it is `open`, from 0 to 1: the lower one goes up behind which the
    /// upper one waits, then takes it along.
    pub fn leaf(&self, leaf: usize, open: f32) -> Vec3 {
        let high = PropKind::GateLeaf.definition().shape.size().y;
        let least = (high - OVERLAP) * leaf as f32;
        // Clear of the way, both of them.
        let foot = least.max(open.clamp(0.0, 1.0) * (OPENING.y + 0.05));
        self.at(GATE, Vec3::new(LEAVES[leaf], foot + high / 2.0, 0.0))
    }

    /// How open the gate is with the middle of its lower leaf at `at`.
    pub fn openness(&self, at: Vec3) -> f32 {
        let least = self.leaf(0, 0.0).y;
        ((at.y - least) / (self.leaf(0, 1.0).y - least)).clamp(0.0, 1.0)
    }

    /// Whether what is at `at` is the lower leaf of the gate, however high.
    pub fn is_lower_leaf(&self, at: Vec3) -> bool {
        self.leaf(0, 0.0).xz().distance(at.xz()) < 0.1
    }

    /// The middle of the way through, on the floor, and how the module is turned: `+x` goes on.
    pub fn threshold(&self) -> (Vec3, f32) {
        let at = Vec3::new(WALL[0], 0.0, 0.0);
        (self.at(GATE, at), self.modules[GATE].yaw)
    }

    /// Where the string of bulbs hangs from: each hook, from the mouth of the side tunnel to the camp's board.
    pub fn festoon(&self) -> Vec<Vec3> {
        const ASIDE: f32 = 2.7;
        let end = self.modules[JUNCTION].kind.extent().1.x;
        let along = (0..5).map(|i| end - 13.0 + 3.2 * i as f32);
        along
            .map(|x| self.at(JUNCTION, Vec3::new(x, 3.1, ASIDE - BRANCH_OFFSET)))
            .chain([2.8, 6.0, 9.2].map(|x| self.at(CAMP, Vec3::new(x, 3.1, ASIDE))))
            .collect()
    }

    /// The dead end someone camped in.
    pub fn camp(&self) -> Module {
        self.modules[CAMP]
    }

    /// How high the line is there, and how it is turned: all of it is as straight as its junction's branch.
    pub fn floor(&self) -> f32 {
        self.modules[GATE].height
    }

    pub fn yaw(&self) -> f32 {
        self.modules[GATE].yaw
    }

    /// Everything of it the server spawns.
    pub fn props(&self) -> Vec<Placement> {
        let sources = self.sources();
        let fuses = sources.map(|(_, board)| Placement {
            kind: PropKind::Fuse,
            pose: Pose {
                position: seat(board.pose.position, board.orientation()),
                ..board.pose
            },
        });
        let leaves = [0, 1].map(|leaf| {
            Placement::new(
                PropKind::GateLeaf,
                self.leaf(leaf, 0.0),
                self.modules[GATE].yaw,
            )
        });
        (sources.into_iter().map(|(_, board)| board))
            .chain(self.panel())
            .chain(fuses)
            .chain(leaves)
            .collect()
    }

    /// The zombies that sit slumped there, their backs to a wall, looking along `-z` of their own: one by the camp's
    /// board, those behind the gate.
    pub fn slumped(&self) -> [Pose; 4] {
        let wall = HALF_WIDTH - 0.36;
        [
            (CAMP, 12.2, -1.0),
            (GATE, WALL[1] + 1.6, 1.0),
            (GATE, WALL[1] + 3.0, -1.0),
            (GATE, WALL[1] + 4.7, 1.0),
        ]
        .map(|(module, x, side)| {
            let at = self.at(module, Vec3::new(x, 0.0, side * wall));
            let turn = if side > 0.0 { 0.0 } else { PI };
            Pose::at(at).facing(self.modules[module].yaw + turn)
        })
    }

    /// What a lamp of `kind` at `p` gets its power from there, if it needs any: the rest of the world has its own.
    pub fn circuit(&self, p: Vec3, kind: LampKind) -> Option<Circuit> {
        needs_power(kind).then(|| self.circuit_at(p)).flatten()
    }

    /// What feeds what is at `p`.
    pub fn circuit_at(&self, p: Vec3) -> Option<Circuit> {
        let module = (0..self.modules.len()).find(|&module| {
            let (min, max) = self.modules[module].kind.extent();
            let local = self.local(module, p);
            // Its lamps are in it, off its walls.
            local.cmpgt(min).all() && local.cmplt(max).all()
        })?;
        let local = self.local(module, p);
        Some(match module {
            STATION => Circuit::Station,
            CAMP => Circuit::Camp,
            JUNCTION if self.festoon().iter().any(|hook| hook.distance(p) < 2.0) => Circuit::Camp,
            GATE if local.x > WALL[1] => Circuit::Beyond,
            // Its lamp over the door too.
            GATE if local.z > HUT[0].z - 0.3 && local.x < HUT[1].x + 0.8 && local.y < 3.2 => {
                Circuit::Hut
            }
            _ => Circuit::Line,
        })
    }

    /// Where what a circuit is given comes from: its lamps come on, and go out, from there.
    pub fn source(&self, circuit: Circuit) -> Vec3 {
        let of = |wanted| self.sources().into_iter().find(|(fed, _)| *fed == wanted);
        of(circuit).map_or(self.threshold().0, |(_, board)| board.pose.position)
    }

    /// Whether a train's coupler at `coupler` is stopped by the leaf whose middle is at `at`: until it is over the
    /// highest car.
    pub fn stops(&self, coupler: Vec3, at: Vec3) -> bool {
        let half = PropKind::GateLeaf.definition().shape.size() / 2.0;
        let along = (coupler - at).dot(heading(self.modules[GATE].yaw));
        let aside = (coupler - at).with_y(0.0).length_squared() - along * along;
        // A tick of the fastest train is shorter.
        along.abs() < 0.6 && aside < half.z * half.z && at.y - half.y < OPENING.y
    }
}

/// How far from the wall behind it the middle of a board is, in meters.
fn off_the_wall() -> f32 {
    PropKind::FuseBoard.definition().shape.size().z / 2.0 + 0.01
}

/// Where a fuse stands on the board at `board`, turned by `turn`.
pub fn seat(board: Vec3, turn: bevy::math::Quat) -> Vec3 {
    board + turn * JAWS
}

/// The first of the modules of the gate, among those of a network in the order they were placed.
pub fn find(modules: &[Module]) -> Option<usize> {
    modules.windows(COURSES.len()).position(|run| {
        (run.iter().zip(COURSES)).all(|(module, course)| module.kind.course() == course)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arena::Arena;
    use crate::city;
    use crate::city::tunnel::{ModuleKind, car, dressing};
    use crate::obstacles::Obstacle;
    use crate::player;
    use crate::protocol::Stance;
    use avian3d::collision::collider::contact_query::intersection_test;
    use bevy::math::Quat;
    use bevy::transform::components::Transform;

    /// A gate alone, turned as the network may turn it.
    fn gate() -> (Map, Site) {
        use ModuleKind::*;
        let mut next = crate::city::tunnel::Portal {
            at: Vec3::new(30.0, 0.0, -20.0),
            yaw: -FRAC_PI_2,
        };
        let mut camp = next;
        let mut map = Map::empty(Vec2::splat(260.0));
        for kind in [StationSide, StraightLong, JunctionLeft, StraightShort, Gate] {
            let module = Module::joined_to(kind, next);
            next = module.portals()[1];
            if let Some(&branch) = module.portals().get(2) {
                camp = branch;
            }
            map.elements.push(Element::Module(module));
        }
        let end = Module::joined_to(DeadEndBricked, camp);
        map.elements.push(Element::Module(end));
        let site = Site::of(&map).expect("a gate");
        (map, site)
    }

    #[test]
    fn everything_of_it_stands_free_and_the_fuses_on_their_boards() {
        let (map, site) = gate();
        let arena = Arena::new(&map);
        let props = site.props();
        for prop in &props {
            let shape = prop.kind.definition().shape;
            let collider = shape.collider();
            let solid = Obstacle {
                collider: &collider,
                position: prop.pose.position + Vec3::Y * 0.02,
                orientation: prop.orientation(),
            };
            let hit = intersection_test(
                solid.collider,
                solid.position,
                solid.orientation,
                arena.collider(),
                Vec3::ZERO,
                Quat::IDENTITY,
            );
            assert_eq!(hit, Ok(false), "{prop:?} in a wall");
        }
        let of = |kind| props.iter().filter(move |prop| prop.kind == kind);
        assert_eq!(of(PropKind::FuseBoard).count(), 6);
        assert_eq!(of(PropKind::Fuse).count(), 3);
        // Each before its board, which a player can walk up to.
        for board in of(PropKind::FuseBoard) {
            let fuses = of(PropKind::Fuse).filter(|fuse| {
                let seat = seat(board.pose.position, board.orientation());
                fuse.pose.position.distance(seat) < 0.01
            });
            let is_a_source = site.sources().iter().any(|(_, source)| source == board);
            assert_eq!(fuses.count(), usize::from(is_a_source));
            let before = board.pose.position + board.orientation() * Vec3::new(0.0, -0.98, 0.9);
            assert!(arena.has_room(before, player::HEIGHT), "{board:?}");
        }
        for zombie in site.slumped() {
            let feet = zombie.position + Vec3::Y * 0.02;
            assert!(
                arena.has_room(feet, player::body_height(Stance::Standing)),
                "{zombie:?}"
            );
        }
    }

    #[test]
    fn it_shuts_the_line_until_it_is_up_and_lets_a_car_through_then() {
        let (_, site) = gate();
        let size = PropKind::GateLeaf.definition().shape.size();
        let (low, high) = (site.leaf(0, 0.0), site.leaf(1, 0.0));
        assert!((low.y - size.y / 2.0).abs() < 1e-3 && high.y + size.y / 2.0 >= OPENING.y);
        assert!(
            high.y - size.y / 2.0 < low.y + size.y / 2.0,
            "a gap between the leaves"
        );
        assert!(size.z / 2.0 > OPENING.x, "a gap beside them");
        for leaf in [0, 1] {
            let foot = site.leaf(leaf, 1.0).y - size.y / 2.0;
            const { assert!(OPENING.y > crate::city::tunnel::RAIL_TOP + car::HEIGHT) };
            assert!(foot > OPENING.y);
            assert!(foot + size.y < 7.0, "through the ceiling");
        }
        for open in [0.0, 0.3, 1.0] {
            assert!((site.openness(site.leaf(0, open)) - open).abs() < 1e-3);
            assert!(site.is_lower_leaf(site.leaf(0, open)));
            assert!(!site.is_lower_leaf(site.leaf(1, open)));
        }
        // What a train has at its front, and what it hasn't come to.
        let (threshold, yaw) = site.threshold();
        let coupler = |along: f32| threshold + Vec3::Y * 0.9 + heading(yaw) * along;
        assert!(site.stops(coupler(-0.4), low) && !site.stops(coupler(-2.0), low));
        assert!(!site.stops(coupler(-0.4), site.leaf(0, 1.0)));
        assert!(site.stops(coupler(-0.4), site.leaf(0, 0.9)));
    }

    #[test]
    fn each_of_its_lamps_has_one_circuit_whose_fuse_is_where_its_light_comes_from() {
        let (map, site) = gate();
        #[derive(Default)]
        struct Lamps(Vec<(Vec3, LampKind)>);
        impl city::Canvas for Lamps {
            fn light(&mut self, at: Transform, _: f32, _: f32, kind: LampKind) {
                self.0.push((at.translation, kind));
            }
        }
        let mut lamps = Lamps::default();
        city::build(&map, &mut lamps);
        let mut fed = [0; Circuit::ALL.len()];
        for (at, kind) in lamps.0 {
            let circuit = site.circuit(at, kind);
            if let Some(circuit) = circuit {
                fed[circuit as usize] += 1;
            }
            assert!(
                circuit.is_some() || !needs_power(kind),
                "{at} burns by itself"
            );
        }
        let [hut, camp, station, line, beyond] = fed;
        assert_eq!((hut, beyond), (2, 1), "{fed:?}");
        assert!(camp >= 8 && station > 10 && line > 8, "{fed:?}");
        for (circuit, board) in site.sources() {
            assert_eq!(site.circuit_at(board.pose.position), Some(circuit));
            assert_eq!(site.source(circuit), board.pose.position);
        }
        assert_eq!(site.circuit(Vec3::ZERO, LampKind::Bulb), None);
        for board in site.panel() {
            assert_eq!(site.circuit_at(board.pose.position), Some(Circuit::Line));
        }
    }

    #[test]
    fn its_string_of_bulbs_leads_to_the_camp_clear_of_the_trains() {
        let (map, site) = gate();
        let hooks = site.festoon();
        for span in hooks.windows(2) {
            assert!((2.0..4.0).contains(&span[0].distance(span[1])), "{hooks:?}");
        }
        let board = site.source(Circuit::Camp);
        assert!(hooks.last().unwrap().xz().distance(board.xz()) < 7.0);
        let rails = Arena::new(&map).rails().to_vec();
        let near = |p: Vec3| {
            (rails.iter())
                .flat_map(|rail| (0..=60).map(|i| rail.point(rail.length * i as f32 / 60.0)))
                .map(|on| on.xz().distance(p.xz()))
                .fold(f32::MAX, f32::min)
        };
        assert!(
            hooks
                .iter()
                .all(|&hook| near(hook) > car::WIDTH / 2.0 + 0.4),
            "{hooks:?}"
        );
        for part in dressing::parts(&map) {
            assert!(part.is_sound(), "{part:?}");
        }
        // The hut's things are in it, and leave the way from its door to its board.
        let within = |p: Vec3| {
            let local = site.local(GATE, p);
            (local.cmpgt(HUT[0]) & local.cmplt(HUT[1]))
                .all()
                .then_some(local)
        };
        let things: Vec<_> = (dressing::parts(&map).into_iter())
            .filter_map(|part| within(part.at))
            .collect();
        assert!(things.len() > 10, "{things:?}");
        assert!(
            things.iter().all(|at| at.z > 6.6 || at.z < 5.1),
            "{things:?}"
        );
    }
}
