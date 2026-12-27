//! Glass that breaks: the panes of windows, a shop's front, a car's windscreen. Every box of a
//! map's parts made of a glass material is a pane (see [`crate::city::Material::is_glass`]).
//!
//! The server breaks panes where shots and blows go through them, and around blasts, and keeps
//! which are broken in one replicated component ([`BrokenPanes`]) on one entity, whatever their
//! number: a pane is its place among the arena's ([`crate::arena::Arena::panes`]). Clients stop
//! drawing a broken pane, and show it shatter.
//!
//! The walls are laid out whole, their windows included: [`cut_windows`] opens each window in the
//! wall it is in, and the glass fills it until it breaks. Then who fits through it goes through (see
//! [`crate::arena::Arena::set_broken`]), predicted as any move: both sides know what is broken.

use bevy::math::{Quat, Vec2, Vec3, Vec3Swizzles};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::arena::Arena;
use crate::city::{Material, Part, PartShape, Solid, turn_by};
use crate::player;

/// How far behind the city's surface a shot still breaks a pane, in meters: the glass sits in the
/// middle of its wall, which the city's colliders cover.
pub const BEHIND_SURFACE: f32 = 0.45;
/// The thickest wall a window is cut in, in meters: a floor slab its glass crosses is no wall.
const THICKEST_WALL: f32 = 0.7;
/// Thicker than this, a box of glass isn't a window's, in meters: a tram's cabin, a jar.
const THICKEST_PANE: f32 = 0.05;
/// Smaller than this, it isn't one either.
const SMALLEST_WINDOW: f32 = 0.2;
/// How far from the middle of the glass its bars reach, in meters, and what backs it is.
const BAR: f32 = 0.06;
const BACKING: f32 = 0.3;
/// How thick a window that no wall is around stops bodies, in meters.
const ALONE: f32 = 0.05;

/// A pane of glass, in the world: a box around `center`, `half` its size along its sides, turned
/// by `yaw` (and tilted, for a windscreen, which its box takes in).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pane {
    pub center: Vec3,
    pub half: Vec3,
    pub yaw: f32,
    pub material: Material,
    /// Whether something fills the window behind it (a curtain, a shut door): nobody enters there,
    /// broken or not.
    pub backed: bool,
}

impl Pane {
    /// How far along the line from `origin` along `direction` (a unit vector) it is met, up to
    /// `range`.
    pub fn cast(&self, origin: Vec3, direction: Vec3, range: f32) -> Option<f32> {
        let half = self.half.max(Vec3::splat(0.01));
        let (enter, _) = crossed(self.center, half, self.yaw, origin, direction, range)?;
        Some(enter)
    }

    /// Whether it is a window's, upright and thin, which a wall opens around.
    fn is_window(&self) -> bool {
        let (wide, thin) = self.sides();
        !self.backed && thin <= THICKEST_PANE && wide.min(2.0 * self.half.y) >= SMALLEST_WINDOW
    }

    /// Whether a body fits through it once broken, crouching at least.
    fn is_passable(&self) -> bool {
        self.sides().0 >= 2.0 * player::RADIUS && 2.0 * self.half.y >= player::CROUCH_HEIGHT
    }

    /// Whether a box (its middle, and half its size) is a bar across it, which breaks with it: who
    /// goes through it doesn't go through a bar.
    pub fn is_barred_by(&self, at: Vec3, half: Vec3) -> bool {
        // The bars are boxes of the window, turned as it is; the frame round it reaches past it.
        let from = Quat::from_rotation_y(-self.yaw) * (at - self.center);
        let within = self.half.max(Vec3::splat(BAR)) - half - from.abs();
        within.min_element() >= 0.0 && self.is_window() && self.is_passable()
    }

    /// How wide and how thick it is, in meters.
    fn sides(&self) -> (f32, f32) {
        let (x, z) = (2.0 * self.half.x, 2.0 * self.half.z);
        (x.max(z), x.min(z))
    }
}

/// The panes among `parts`, in their order.
pub fn panes(parts: &[Part]) -> Vec<Pane> {
    let boxes = |glass: bool| {
        parts.iter().filter_map(move |part| match part.shape {
            PartShape::Box { material, .. } => {
                (material.is_glass() == glass).then(|| (part.bounds(), material))
            }
            _ => None,
        })
    };
    let opaque: Vec<_> = boxes(false).map(|(bounds, _)| bounds).collect();
    boxes(true)
        .map(|((center, half, yaw), material)| {
            let backed = opaque.iter().any(|&(at, size, turn)| {
                let near = at.distance_squared(center) < (size + half).length_squared();
                // How far past the pane it reaches on each side, in the pane's frame.
                let past = || {
                    let size = turn_by(size.xz(), turn - yaw).abs().extend(size.y).xzy();
                    let from = Quat::from_rotation_y(-yaw) * (at - center);
                    size - half - from.abs()
                };
                let through = if half.x < half.z { 0 } else { 2 };
                near && {
                    let mut past = past();
                    let off = (Quat::from_rotation_y(-yaw) * (at - center))[through].abs();
                    past[through] = 0.0;
                    past.min_element() > -0.01 && off < BACKING
                }
            });
            Pane {
                center,
                half,
                yaw,
                material,
                backed,
            }
        })
        .collect()
}

/// Where the line from `origin` along `direction` (a unit vector) goes into a box and out of it,
/// up to `range`: a box around `center`, `half` its size along its sides, turned by `yaw`.
pub fn crossed(
    center: Vec3,
    half: Vec3,
    yaw: f32,
    origin: Vec3,
    direction: Vec3,
    range: f32,
) -> Option<(f32, f32)> {
    let unturn = Quat::from_rotation_y(-yaw);
    let (o, d) = (unturn * (origin - center), unturn * direction);
    let (mut enter, mut leave) = (0.0_f32, range);
    for axis in 0..3 {
        let h = half[axis];
        if d[axis].abs() < 1e-9 {
            if o[axis].abs() > h {
                return None;
            }
            continue;
        }
        let (a, b) = ((-h - o[axis]) / d[axis], (h - o[axis]) / d[axis]);
        enter = enter.max(a.min(b));
        leave = leave.min(a.max(b));
    }
    (enter <= leave).then_some((enter, leave))
}

/// A window in a wall: what its glass fills of it, as thick as the wall, until it breaks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window {
    /// Its pane, by its place among the arena's.
    pub pane: usize,
    pub center: Vec3,
    pub size: Vec3,
    pub yaw: f32,
    /// Whether who climbs through it, broken, fits.
    pub passable: bool,
}

/// Opens in `solids` the windows of `panes`, and returns them.
pub fn cut_windows(solids: &mut Vec<Solid>, panes: &[Pane]) -> Vec<Window> {
    let mut windows = Vec::new();
    for (index, pane) in panes.iter().enumerate().filter(|(_, p)| p.is_window()) {
        let mut window = None;
        *solids = core::mem::take(solids)
            .into_iter()
            .flat_map(|solid| match opened(solid, pane) {
                Some((pieces, hole)) => {
                    window = window.or(Some(hole));
                    pieces
                }
                None => vec![solid],
            })
            .collect();
        let passable = pane.is_passable();
        // Alone, only glass who would go through it bumps into: not a picture's on a wall.
        let alone = || {
            (
                2.0 * pane.half.max(Vec3::splat(ALONE / 2.0)),
                pane.center,
                pane.yaw,
            )
        };
        let (size, center, yaw) = match window {
            Some(hole) => hole,
            None if passable => alone(),
            None => continue,
        };
        windows.push(Window {
            pane: index,
            center,
            size,
            yaw,
            passable,
        });
    }
    windows
}

/// `solid` with the hole of `pane` in it, if it is the wall (or a part of the wall) around it: what
/// is left of it, and the size, the middle and the yaw of the whole hole.
fn opened(solid: Solid, pane: &Pane) -> Option<(Vec<Solid>, (Vec3, Vec3, f32))> {
    let Solid::Block { center, size, yaw } = solid else {
        return None;
    };
    // In the wall's frame: `along` it, and through it.
    let wide = if pane.half.x > pane.half.z {
        Vec2::X
    } else {
        Vec2::Y
    };
    let wide = turn_by(wide, pane.yaw - yaw).abs();
    let (along, through) = match wide {
        wide if wide.x > 0.999 => (0, 2),
        wide if wide.y > 0.999 => (2, 0),
        _ => return None,
    };
    let at = Quat::from_rotation_y(-yaw) * (pane.center - center);
    if size[through] > THICKEST_WALL || at[through].abs() > size[through] / 2.0 {
        return None;
    }
    let half = Vec2::new(pane.half.x.max(pane.half.z), pane.half.y);
    let middle = Vec2::new(at[along], at.y);
    let edge = Vec2::new(size[along], size.y) / 2.0;
    let (low, high) = ((middle - half).max(-edge), (middle + half).min(edge));
    if (high - low).min_element() < 0.01 {
        return None;
    }
    let turned = Quat::from_rotation_y(yaw);
    let piece = |low: Vec2, high: Vec2| {
        let mut offset = Vec3::Y * (low.y + high.y) / 2.0;
        offset[along] = (low.x + high.x) / 2.0;
        let mut size = size.with_y(high.y - low.y);
        size[along] = high.x - low.x;
        (center + turned * offset, size)
    };
    let pieces = [
        (-edge, Vec2::new(low.x, edge.y)),
        (Vec2::new(high.x, -edge.y), edge),
        (Vec2::new(low.x, -edge.y), Vec2::new(high.x, low.y)),
        (Vec2::new(low.x, high.y), Vec2::new(high.x, edge.y)),
    ];
    let pieces = pieces
        .into_iter()
        .filter(|(low, high)| (*high - *low).min_element() > 1e-3)
        .map(|(low, high)| {
            let (center, size) = piece(low, high);
            Solid::Block { center, size, yaw }
        })
        .collect();
    let (center, size) = piece(middle - half, middle + half);
    Some((pieces, (size, center, yaw)))
}

/// Opens the arena's broken windows, as the server says: before anything moves.
pub(crate) fn open_windows(glazing: Query<&BrokenPanes>, mut arena: ResMut<Arena>) {
    if let Ok(broken) = glazing.single()
        && arena.broken() != broken
    {
        // Not a new map: nothing to build again.
        arena.bypass_change_detection().set_broken(broken.clone());
    }
}

/// Which panes of the arena are broken, a bit each: on one entity the server spawns, replicated to
/// every client.
#[derive(Component, Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, Reflect)]
pub struct BrokenPanes(pub Vec<u64>);

impl BrokenPanes {
    pub fn is_broken(&self, pane: usize) -> bool {
        self.0
            .get(pane / 64)
            .is_some_and(|bits| bits & (1 << (pane % 64)) != 0)
    }

    /// Breaks a pane: returns whether it was whole.
    pub fn break_pane(&mut self, pane: usize) -> bool {
        if self.is_broken(pane) {
            return false;
        }
        let word = pane / 64;
        if self.0.len() <= word {
            self.0.resize(word + 1, 0);
        }
        self.0[word] |= 1 << (pane % 64);
        true
    }

    /// Makes a pane whole again.
    pub fn mend(&mut self, pane: usize) {
        if let Some(bits) = self.0.get_mut(pane / 64) {
            *bits &= !(1 << (pane % 64));
        }
    }

    /// The broken panes, in order.
    pub fn broken(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.0.len() * 64).filter(|&pane| self.is_broken(pane))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panes_break_once_and_stay_broken() {
        let mut broken = BrokenPanes::default();
        assert!(broken.break_pane(3) && broken.break_pane(130));
        assert!(!broken.break_pane(3));
        assert_eq!(broken.broken().collect::<Vec<_>>(), vec![3, 130]);
        assert!(!broken.is_broken(64));
        broken.mend(130);
        broken.mend(500);
        assert_eq!(broken.broken().collect::<Vec<_>>(), vec![3]);
    }

    #[test]
    fn a_line_through_a_window_meets_its_pane() {
        let pane = Pane {
            center: Vec3::new(0.0, 1.5, 0.0),
            half: Vec3::new(0.6, 0.7, 0.005),
            yaw: 0.0,
            material: Material::Glass,
            backed: false,
        };
        let hit = pane
            .cast(Vec3::new(0.2, 1.4, 5.0), Vec3::NEG_Z, 10.0)
            .unwrap();
        // A pane is at least 2 cm thick to a line: glass drawn flat is still met.
        assert!((hit - 4.99).abs() < 1e-4, "{hit}");
        assert_eq!(pane.cast(Vec3::new(2.0, 1.4, 5.0), Vec3::NEG_Z, 10.0), None);
        assert_eq!(pane.cast(Vec3::new(0.2, 1.4, 5.0), Vec3::NEG_Z, 3.0), None);
    }

    /// Where a player running at a window 1 m up in a thick wall, and jumping, gets in three seconds.
    fn through(broken: bool) -> Vec3 {
        use crate::arena::Arena;
        use crate::city::Element;
        use crate::city::Material::{Glass, PaintWhite};
        use crate::map::Map;
        use crate::player::{PlayerState, step};
        use crate::protocol::{Actions, PlayerInput, Position};
        let part = |y: f32, shape: PartShape| {
            Element::Part(Part {
                group: 0,
                at: Vec3::new(0.0, y, 0.0),
                yaw: 0.0,
                shape,
            })
        };
        let drawn = |size: Vec3, material: Material| PartShape::Box {
            size,
            material,
            faces: Default::default(),
            tilt: Vec2::ZERO,
            solid: false,
        };
        let wall = PartShape::Collider {
            size: Vec3::new(8.0, 5.0, 0.4),
            clip: false,
        };
        let mut map = Map::empty(Vec2::splat(20.0));
        map.elements = vec![
            Element::Ground,
            part(2.5, wall),
            part(1.7, drawn(Vec3::new(1.4, 1.4, 0.01), Glass)),
            // A bar across it.
            part(1.7, drawn(Vec3::new(0.05, 1.4, 0.05), PaintWhite)),
        ];
        let mut arena = Arena::new(&map);
        assert!(!arena.panes()[0].backed && arena.windows()[0].passable);
        // Glass stops no shot, and brick does.
        let shot = |x: f32| arena.stops_shot(Vec3::new(x, 1.7, 5.0), Vec3::NEG_Z, 10.0);
        assert_eq!(shot(0.3), None);
        assert!((shot(2.0).unwrap() - 4.8).abs() < 1e-3);
        let mut panes = BrokenPanes::default();
        if broken {
            panes.break_pane(0);
        }
        arena.set_broken(panes);
        let mut state = PlayerState {
            position: Position(Vec3::new(0.0, 0.0, 2.0)),
            ..Default::default()
        };
        let input = PlayerInput::new(Vec2::NEG_Y, Actions::JUMP);
        for _ in 0..64 * 3 {
            state = step(input, state, &arena, core::iter::empty(), 1.0 / 64.0);
        }
        state.position.0
    }

    #[test]
    fn a_window_lets_players_through_once_broken() {
        assert!(through(false).z > 0.2);
        let inside = through(true);
        assert!(inside.z < -0.6, "{inside}");
    }
}
