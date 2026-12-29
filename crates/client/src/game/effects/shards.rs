//! Glass going to pieces. A pane cracks from a point: what its frame holds stays in it, in teeth (see
//! [`super::super::glass`]), and the rest falls, tumbles, and lies where it landed.
//!
//! Every piece is a right-angled triangle, which any triangle is cut in two of: one mesh, stretched, draws
//! them all.

use super::super::draw_distance::DrawDistance;
use super::*;
use bevy::asset::RenderAssetUsages;
use bevy::math::Vec3Swizzles;
use bevy::mesh::PrimitiveTopology;
use sukid_shared::train::{Car, CarPlace};

/// How many pieces lie around at most: past it, the oldest are gone.
const MOST: usize = 1500;
/// Further than this from the camera, a pane is only seen to glint as it breaks, in meters.
const SEEN_FROM: f32 = 45.0;
/// How far apart the cracks reach the frame, in meters.
const CRACKS: f32 = 0.35;
/// How far into the pane a tooth left in the frame reaches at most, in meters and as a share of the way to
/// where it cracked from: who climbs through goes by them.
const TOOTH: f32 = 0.26;
const TOOTH_SHARE: f32 = 0.45;
/// The longest side of a piece, in meters: from this, by chance, to twice as much. Past `LARGE` square meters, a
/// pane goes in as many pieces, larger.
const PIECE: f32 = 0.28;
const LARGE: f32 = 2.2;
/// How wide the edges of a piece are drawn, as a share of it, and how bright: white is the rest of it.
const EDGE: f32 = 0.14;
const BRIGHT: f32 = 2.4;
/// How far off what it lies on a piece is drawn, in meters.
const LIFT: f32 = 0.012;

/// A pane in pieces, around its middle: triangles, counter-clockwise, which make it up exactly.
pub(in crate::game) struct Cracked {
    /// What the frame holds.
    pub teeth: Vec<[Vec2; 3]>,
    /// What falls, each piece with its right angle first.
    pub pieces: Vec<[Vec2; 3]>,
}

/// Cracks a pane `size` wide and high.
pub(in crate::game) fn crack(size: Vec2, rng: &mut Rng) -> Cracked {
    let half = size / 2.0;
    let larger = (size.element_product() / LARGE).sqrt().max(1.0);
    let from = half * Vec2::new(rng.range(-0.3, 0.3), rng.range(-0.3, 0.3));
    // Where the cracks reach the frame, all around it from its lower left corner, its corners included.
    let sides = [size.x, size.y, size.x, size.y];
    let corners = [
        -half,
        half.with_y(-half.y),
        half,
        half.with_x(-half.x),
        -half,
    ];
    let mut around = Vec::new();
    for (side, long) in sides.into_iter().enumerate() {
        let count = (long / (CRACKS * larger)).round().clamp(1.0, 12.0) as usize;
        around.extend((0..count).map(|i| {
            let along =
                (i as f32 + if i == 0 { 0.0 } else { rng.range(-0.35, 0.35) }) / count as f32;
            corners[side].lerp(corners[side + 1], along)
        }));
    }
    let mut cracked = Cracked {
        teeth: Vec::new(),
        pieces: Vec::new(),
    };
    for (i, &a) in around.iter().enumerate() {
        let b = around[(i + 1) % around.len()];
        let foot = a.lerp(b, rng.range(0.2, 0.8));
        let (inwards, far) = (from - foot).normalize_and_length();
        // Some fell almost whole.
        let long = rng.range(0.35, 1.0) * if rng.chance(0.2) { 0.4 } else { 1.0 };
        let tip = foot + inwards * (long * TOOTH.min(far * TOOTH_SHARE));
        cracked.teeth.push([a, b, tip]);
        for triangle in [[from, a, tip], [from, tip, b]] {
            shatter(triangle, PIECE * larger, rng, &mut cracked.pieces);
        }
    }
    cracked
}

/// Cuts a triangle across its longest side until none is much longer than `piece`, then each part in two
/// right-angled ones.
fn shatter([a, b, c]: [Vec2; 3], piece: f32, rng: &mut Rng, pieces: &mut Vec<[Vec2; 3]>) {
    // Turned for its longest side to be the one from `a` to `b`.
    let sides = [(a, b, c), (b, c, a), (c, a, b)];
    let (a, b, c) = (sides.into_iter())
        .max_by(|x, y| (x.0.distance_squared(x.1)).total_cmp(&y.0.distance_squared(y.1)))
        .unwrap_or((a, b, c));
    let long = a.distance(b);
    if long > piece * rng.range(1.0, 2.0) {
        let cut = a.lerp(b, rng.range(0.35, 0.65));
        shatter([a, cut, c], piece, rng, pieces);
        shatter([cut, b, c], piece, rng, pieces);
    } else if long > 0.0 {
        let foot = a + (b - a) * ((c - a).dot(b - a) / (long * long));
        pieces.extend([[foot, c, a], [foot, b, c]]);
    }
}

/// How the mesh of all pieces ([`piece_mesh`]) is placed to be this one, in the plane of its pane.
fn placed([corner, a, b]: [Vec2; 3]) -> Transform {
    let (x, wide) = (a - corner).normalize_and_length();
    Transform {
        translation: ((corner + a + b) / 3.0).extend(0.0),
        rotation: Quat::from_rotation_z(x.to_angle()),
        scale: Vec3::new(wide, corner.distance(b), 1.0),
    }
}

/// A triangle of glass, counter-clockwise, as triangles: its broken edges, `EDGE` of its size wide, catch the
/// light (they are more than white, see retro.wesl). Its first side is held, if it is `held` in a frame.
pub(in crate::game) fn with_edges([a, b, c]: [Vec2; 3], held: bool) -> Vec<([Vec2; 3], f32)> {
    let middle = (a + b + c) / 3.0;
    let inner = |p: Vec2| p.lerp(middle, EDGE);
    let (x, y, z) = match held {
        true => (a.lerp(b, EDGE / 2.0), b.lerp(a, EDGE / 2.0), inner(c)),
        false => (inner(a), inner(b), inner(c)),
    };
    let mut triangles = vec![([x, y, z], 1.0)];
    let sides = [(b, c, y, z), (c, a, z, x), (a, b, x, y)];
    for (p, q, p_in, q_in) in sides.into_iter().take(if held { 2 } else { 3 }) {
        triangles.extend([([p, q, q_in], BRIGHT), ([p, q_in, p_in], BRIGHT)]);
    }
    triangles
}

/// A right-angled triangle whose short sides are one meter, along `x` and `y`, around its middle, seen
/// from both sides. It has all that the mesh of a pane has: they are drawn the same way, and the first pieces to
/// fall don't wait for theirs to be made ready.
pub(super) fn piece_mesh() -> Mesh {
    let corners = [(-1.0, -1.0), (2.0, -1.0), (-1.0, 2.0)].map(|(x, y)| Vec2::new(x, y) / 3.0);
    let (mut positions, mut normals, mut colors) = (Vec::new(), Vec::new(), Vec::new());
    for side in [1.0, -1.0] {
        for (mut triangle, bright) in with_edges(corners, false) {
            if side < 0.0 {
                triangle.reverse();
            }
            positions.extend(triangle.map(|p| p.extend(0.0)));
            normals.extend([Vec3::Z * side; 3]);
            colors.extend([[bright, bright, bright, 0.0]; 3]);
        }
    }
    let uvs = vec![Vec2::ZERO; positions.len()];
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
}

/// A piece of glass falling, or lying where it fell: in the world, or in the car it is a child of.
#[derive(Component, Debug)]
pub(in crate::game) struct Shard {
    velocity: Vec3,
    spin: Vec3,
    age: f32,
    /// How it lies, once it landed.
    lies: Option<Quat>,
}

impl Effects<'_, '_> {
    /// A pane breaking, `half` its size along its sides around `center`, turned by `yaw`: its pieces fall
    /// on both sides of it, glinting. Those of a car's, whose frame it is in, fall in the car.
    pub fn shatter(
        &mut self,
        center: Vec3,
        half: Vec3,
        yaw: f32,
        car: Option<(Entity, &Transform)>,
    ) {
        // Across it, whichever way that is: its pieces are cut in the plane of the two others.
        let (size, across) = match half.min_position() {
            0 => (
                half.zy(),
                Quat::from_rotation_y(core::f32::consts::FRAC_PI_2),
            ),
            1 => (
                half.xz(),
                Quat::from_rotation_x(core::f32::consts::FRAC_PI_2),
            ),
            _ => (half.xy(), Quat::IDENTITY),
        };
        let pane =
            Transform::from_translation(center).with_rotation(Quat::from_rotation_y(yaw) * across);
        let out = pane.rotation * Vec3::Z;
        let in_world = |at: Vec3| car.map_or(at, |(_, car)| car.transform_point(at));
        self.glints(in_world(center), size, |at| {
            in_world(pane.transform_point(at))
        });
        let eye = self.viewer.as_ref().map(|viewer| viewer.translation());
        if eye.is_some_and(|eye| eye.distance(in_world(center)) > SEEN_FROM) {
            return;
        }
        // As the panes themselves: a car's dither out with it, the city's don't.
        let far = DrawDistance::of_size(0.1);
        let far = match car {
            Some(_) => far,
            None => far.measured_from_bounds(),
        };
        for piece in crack(size * 2.0, self.rng()).pieces {
            let place = pane * placed(piece);
            // From the middle outwards, and enough to land out of the wall.
            let away = (place.translation - center) * self.rng().range(0.2, 1.2);
            let side = if self.rng().chance(0.5) { 1.0 } else { -1.0 };
            let thrown = out * (side * self.rng().range(0.6, 2.2));
            let spin = self.scatter(Vec3::ZERO, 1.0) * self.rng().range(1.0, 9.0);
            let mut shard = self.commands.spawn((
                Name::new("Piece of glass"),
                Shard {
                    velocity: away + thrown,
                    spin,
                    age: 0.0,
                    lies: None,
                },
                Mesh3d(self.assets.shard.0.clone()),
                MeshMaterial3d(self.assets.shard.1.clone()),
                place,
                far,
                DespawnOnExit(AppState::InGame),
            ));
            if let Some((car, _)) = car {
                shard.insert(ChildOf(car));
            }
        }
    }

    /// Glass dust glinting as a pane breaks, `half` its size: `place` says where in the world a point of it is.
    fn glints(&mut self, center: Vec3, half: Vec2, place: impl Fn(Vec3) -> Vec3) {
        let count = (half.x * half.y * 30.0).clamp(4.0, 20.0) as usize;
        for _ in 0..count {
            let rng = self.rng();
            let local = Vec2::new(rng.range(-half.x, half.x), rng.range(-half.y, half.y));
            let (lifetime, size) = (rng.range(0.4, 0.9), rng.range(0.03, 0.08));
            let at = place(local.extend(0.0));
            let velocity = self.scatter(at - center, 1.2) * self.rng().range(0.8, 3.0);
            self.spawn_sprite(
                at,
                Sprite {
                    velocity,
                    acceleration: Vec3::NEG_Y * GRAVITY,
                    ..Sprite::new(Look::Shard, (size, size * 0.6), lifetime)
                },
            );
        }
    }
}

/// Moves the pieces of glass until they lie on something, and clears the oldest away.
pub(super) fn fall(
    time: Res<Time>,
    arena: Res<Arena>,
    mut shards: Query<(Entity, &mut Shard, &mut Transform, Option<&ChildOf>)>,
    cars: Query<(&Transform, &CarPlace), (With<Car>, Without<Shard>)>,
    mut commands: Commands,
) {
    let dt = time.delta_secs();
    for (entity, mut shard, mut transform, parent) in &mut shards {
        shard.age += dt;
        if let Some(lies) = shard.lies {
            if transform.rotation != lies {
                transform.rotation = transform.rotation.rotate_towards(lies, 12.0 * dt);
            }
            continue;
        }
        shard.velocity.y -= GRAVITY * dt;
        transform.translation += shard.velocity * dt;
        let spin = shard.spin * dt;
        transform.rotate(Quat::from_euler(EulerRot::XYZ, spin.x, spin.y, spin.z));
        let at = transform.translation;
        let car = parent.and_then(|parent| cars.get(parent.0).ok());
        // What fell in a car lies on its floor, and what fell out of it on the ground, which it leaves behind.
        let layout = car.map(|(_, place)| place.kind.layout());
        let car = car.map(|(transform, _)| transform);
        let aboard = layout.filter(|layout| {
            let inside = layout.inside.1;
            at.x.abs() < inside.x && at.z.abs() < inside.z && at.y > layout.floor() - 0.2
        });
        let ground = if let Some(layout) = aboard {
            layout.floor()
        } else {
            let above = car.map_or(0.0, |car| car.translation.y);
            let at = car.map_or(at, |car| car.transform_point(at));
            arena.ground(at + Vec3::Y * 0.05) - above
        };
        if at.y > ground + LIFT {
            continue;
        }
        transform.translation.y = ground + LIFT;
        if let Some(car) = car.filter(|_| aboard.is_none()) {
            // Not `remove_parent_in_place`, whose place is the last frame's: it would hang in the air.
            *transform = car.mul_transform(*transform);
            commands.entity(entity).remove::<ChildOf>();
        }
        let normal = transform.rotation * Vec3::Z;
        let flat = Vec3::Y * if normal.y < 0.0 { -1.0 } else { 1.0 };
        shard.lies = Some(Quat::from_rotation_arc(normal, flat) * transform.rotation);
    }
    let over = shards.iter().len().saturating_sub(MOST);
    if over > 0 {
        let mut all: Vec<_> = (shards.iter())
            .map(|(e, shard, ..)| (shard.age, e))
            .collect();
        all.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
        for (_, oldest) in all.into_iter().take(over) {
            commands.entity(oldest).despawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area([a, b, c]: [Vec2; 3]) -> f32 {
        (b - a).perp_dot(c - a) / 2.0
    }

    #[test]
    fn a_pane_goes_to_pieces_that_make_it_up() {
        for (seed, size) in [
            (1, (2.1, 1.0)),
            (2, (0.45, 0.75)),
            (3, (4.0, 2.6)),
            (4, (0.1, 0.1)),
        ] {
            let size = Vec2::from(size);
            let cracked = crack(size, &mut Rng::new(seed));
            let all = || cracked.teeth.iter().chain(&cracked.pieces);
            assert!(all().all(|&piece| area(piece) >= -1e-6), "{size}");
            let whole: f32 = all().map(|&piece| area(piece)).sum();
            assert!((whole - size.x * size.y).abs() < 1e-3, "{whole} {size}");
            let inside = |p: &Vec2| (p.abs() - size / 2.0).max_element() < 1e-4;
            assert!(all().flatten().all(inside), "{size}");
            assert!(
                cracked.pieces.len() < 400,
                "{size} {}",
                cracked.pieces.len()
            );
        }
    }

    #[test]
    fn who_climbs_through_goes_by_what_is_left() {
        let size = Vec2::new(1.4, 1.4);
        for seed in 0..20 {
            for tooth in crack(size, &mut Rng::new(seed)).teeth {
                for corner in tooth {
                    let from_the_frame = (size / 2.0 - corner.abs()).min_element();
                    assert!(from_the_frame <= TOOTH, "{corner}");
                }
            }
        }
    }

    /// The one mesh, placed, has the corners of the piece.
    #[test]
    fn a_piece_is_drawn_as_it_was_cut() {
        for piece in crack(Vec2::new(1.0, 0.8), &mut Rng::new(7)).pieces {
            let place = placed(piece);
            let corners = [(-1.0, -1.0), (2.0, -1.0), (-1.0, 2.0)];
            for (corner, (x, y)) in piece.into_iter().zip(corners) {
                let drawn = place.transform_point(Vec3::new(x / 3.0, y / 3.0, 0.0));
                assert!(
                    drawn.distance(corner.extend(0.0)) < 1e-3,
                    "{drawn} {corner}"
                );
            }
        }
    }
}
