// The world's one material (see render.rs). Everything, still or moving, is lit here by one rule, per pixel:
// an ambient light, the sun or the moon with its shadow map, and the lamps, each shaped (a cone, soft at its
// edge) and stopped by the walls (its own small shadow map, drawn once) and by who stands in its light. The
// air glows around the lamps. The distance to the eye goes in the picture's alpha, for print.wesl.

import bevy_pbr::render::{
    forward_io::{Vertex, decompress_vertex},
    mesh_functions,
    skinning,
    shadows::fetch_directional_shadow,
    view_transformations::position_world_to_clip,
    mesh_view_bindings::{view, globals, lights},
};

struct Retro {
    tint: vec4<f32>,
    // 0: what moves, 1: the scenery, 2: fullbright, 3: glow (fullbright, no haze), 4: what floats, 5: a mirror
    lighting: u32,
    alpha_cutoff: f32,
    scroll: vec2<f32>,
    // How polished it is, from 0 (plaster) up: 1 is glass, which shows what is before it.
    gloss: f32,
    // How much a texture's light and dark stand out as relief.
    relief: f32,
}

// A lamp: (position, range), (color, flicker seed or 0), (the way it points, the cosine of its edge),
// (the cosine of its heart, its tile in the shadow atlas or -1, less how far it goes if a wall stops it, 1 if the city's hours and power
// rule it or 2 if a hall's breaker does, 0 or, if a fuse feeds it, 1000 times one more than its circuit, and how far its fuse is).
struct Lamp {
    at: vec4<f32>,
    color: vec4<f32>,
    aim: vec4<f32>,
    more: vec4<f32>,
}

// What the panes of a plane show of the world before them (see reflections.rs): where in its picture what is
// seen at a point of the glass is, the plane, facing the eye, and how much of it is shown.
struct Reflection {
    clip_from_world: mat4x4<f32>,
    plane: vec4<f32>,
    shown: vec4<f32>,
}

// A light that passes a car's windows on its right, in the mist (see beam.rs): where it is, its color (black for
// none), and how much the mist takes of it; the middle of the car and how far its panes are from there; which way
// it is turned (cosine, sine), half its length, and its roof; its panes, each its middle and half its size, along
// the car and up.
struct Beam {
    at: vec4<f32>,
    color: vec4<f32>,
    car: vec4<f32>,
    turn: vec4<f32>,
    panes: array<vec4<f32>, 12>,
}

// What changes from frame to frame.
struct World {
    // Towards the sun or the moon, and how hard it rains.
    sun_direction: vec4<f32>,
    // Its light, and how much of the open the camera sees (0 in a tunnel).
    sun: vec4<f32>,
    // The light from above and from below, where the camera is. Their last numbers, and those of the next two: where a
    // hall's breaker is, and how far from it its lamps are lit (see hall.rs).
    sky: vec4<f32>,
    ground: vec4<f32>,
    // The same underground and in a hall, whatever the camera sees.
    below_sky: vec4<f32>,
    below_ground: vec4<f32>,
    // The haze's color, and how much snow covers the ground.
    fog: vec4<f32>,
    // Where it starts and ends, how thick it gets, and how much the air glows around the lamps.
    haze: vec4<f32>,
    // How many lamps move, how many of the list glow in the air, how many bodies stand in the light, how lit
    // the city's lamps are.
    counts: vec4<f32>,
    // Bodies: (foot, radius), (height, 0, 0, 0).
    bodies: array<vec4<f32>, 32>,
    // What stands around each four of them: (west, north, radius, the height nothing passes).
    groups: array<vec4<f32>, 4>,
    // The lamps something carries, then those whose glow is seen.
    moving: array<Lamp, 24>,
    glowing: array<Lamp, 16>,
    reflections: array<Reflection, 2>,
    // The camera's place: what is seen from elsewhere, in a mirror, has no such picture.
    eye: vec4<f32>,
    beam: Beam,
    // Where a hall's roof is gone, and if the moon shows there; which way it is turned (cosine, sine), half its size.
    gap: vec4<f32>,
    gap_side: vec4<f32>,
    // How far from its fuse each circuit's lamps are lit (see gate.rs); then how high the foot of the sealed gate is, and how open it
    // is from 0 to 1; where the gate is, and which way it looks.
    fed: array<vec4<f32>, 2>,
    gate: vec4<f32>,
}

// The map's lamps and, for each cell of the ground, the few that light it: (west, north, the cells' size, how
// many a row), then (rows, the bottom of the lowest storey, how high each is, how many there are), the lamps, and
// twelve indices per cell.
struct Lamps {
    grid: vec4<f32>,
    size: vec4<f32>,
    lamps: array<Lamp, 1296>,
    cells: array<vec4<u32>>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> material: Retro;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var base_texture: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var base_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var<storage, read> world: World;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var<storage, read> map: Lamps;
@group(constants::MATERIAL_BIND_GROUP) @binding(5) var lamp_shadows: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(6) var first_reflection: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(7) var second_reflection: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(8) var reflection_sampler: sampler;

// The side of a lamp's tile in the shadow atlas (lamp_shadows.rs), and how many a row.
const TILE: f32 = 48.0;
const TILES: u32 = 36u;
const LAMPS_PER_CELL: u32 = 12u;

struct Varyings {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) world_position: vec3<f32>,
    @location(2) normal: vec3<f32>,
    @location(3) tint: vec3<f32>,
    // 0 in the open, 1 under a roof, 1.5 in a hall, 2 underground.
    @location(4) shelter: f32,
@if(VISIBILITY_RANGE_DITHER)
    @location(5) @interpolate(flat) dither: i32,
}

// Bevy's 4x4 ordered dither between levels of detail (`pbr_functions::visibility_range_dither`,
// whose module brings the standard material's bindings).
@if(VISIBILITY_RANGE_DITHER)
const DITHER_THRESHOLD_MAP: vec4<u32> = vec4(0x0a020800u, 0x060e040cu, 0x09010b03u, 0x050d070fu);

@if(VISIBILITY_RANGE_DITHER)
fn is_dithered_out(frag_coord: vec4<f32>, dither: i32) -> bool {
    if dither == 0 {
        return false;
    }
    if dither <= -16 || dither >= 16 {
        return true;
    }
    let coords = vec2<u32>(floor(frag_coord.xy)) % 4u;
    let threshold = i32((DITHER_THRESHOLD_MAP[coords.y] >> (coords.x * 8u)) & 0xffu);
    return (dither >= 0 && dither + threshold >= 16) || (dither < 0 && 1 + dither + threshold <= 0);
}

// A hash of 32 bits (`lowbias32`), the same as render.rs's.
fn hash(n: u32) -> u32 {
    var x = n;
    x ^= x >> 16u;
    x *= 0x7feb352du;
    x ^= x >> 15u;
    x *= 0x846ca68bu;
    x ^= x >> 16u;
    return x;
}

// How lit a failing lamp is now (render.rs's `flicker`, from the same integers): steady, but one window of
// two seconds in three it stutters on and off.
fn flicker(seed: u32) -> f32 {
    let time = globals.time;
    if hash(u32(time * 0.5) ^ seed) % 3u != 0u {
        return 1.0;
    }
    return select(0.1, 1.0, (hash(u32(time * 15.0) ^ (seed * 0x9e3779b9u)) & 1u) == 1u);
}

// How much of its power a hall has at `p` (hall.rs's `at`).
fn hall_power(p: vec3<f32>) -> f32 {
    let breaker = vec3<f32>(world.sky.w, world.ground.w, world.below_sky.w);
    return clamp((world.below_ground.w - distance(p, breaker)) / 2.0, 0.0, 1.0);
}

// The first index of the lamps lighting the cell `p` is in, or -1 where there is none.
fn cell_of(p: vec3<f32>) -> i32 {
    let cell = vec2<i32>(floor((p.xz - map.grid.xy) / map.grid.z));
    let row = i32(map.grid.w);
    let storey = i32(floor((p.y - map.size.y) / map.size.z));
    if cell.x < 0 || cell.x >= row || cell.y < 0 || cell.y >= i32(map.size.x) || storey < 0
        || storey >= i32(map.size.w) {
        return -1;
    }
    return ((storey * i32(map.size.x) + cell.y) * row + cell.x) * i32(LAMPS_PER_CELL / 4u);
}

// How much of its fuse's power a lamp has, whose last number says which it is and how far: they come on, and go out, one after the
// other.
fn fed(circuit: f32) -> f32 {
    if circuit < 1000.0 {
        return 1.0;
    }
    let which = u32(circuit / 1000.0) - 1u;
    return clamp((world.fed[which / 4u][which % 4u] - circuit % 1000.0) / 2.0, 0.0, 1.0);
}

// How much of the light of a lamp behind the sealed gate comes to `p`: what passes under its foot, softer the further it goes.
fn under_the_gate(lamp: Lamp, p: vec3<f32>) -> f32 {
    if lamp.more.w < 5000.0 {
        return 1.0;
    }
    let here = dot(p.xz - world.gate.xy, world.gate.zw);
    let there = dot(lamp.at.xz - world.gate.xy, world.gate.zw);
    if here >= 0.0 {
        return 1.0;
    }
    let crossed = mix(lamp.at.y, p.y, there / (there - here));
    let soft = 0.015 - 0.05 * here;
    return 1.0 - smoothstep(world.fed[1].y - soft, world.fed[1].y + soft, crossed);
}

// How lit a lamp is now, by its flicker, the hours, its fuse and the city's power.
fn power(lamp: Lamp) -> f32 {
    var lit = mix(1.0, world.counts.w, lamp.more.z);
    if lamp.more.z > 1.5 {
        lit = hall_power(lamp.at.xyz);
    }
    if lamp.color.w > 0.0 {
        lit *= flicker(u32(lamp.color.w));
    }
    return lit * fed(lamp.more.w);
}

// Two axes across `n` (lamp_shadows.rs has the same).
fn across(n: vec3<f32>) -> mat3x3<f32> {
    let helper = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(n.y) > 0.9);
    let u = normalize(cross(helper, n));
    return mat3x3<f32>(u, cross(n, u), n);
}

// Where a lamp's tile has the way `d` (a unit vector, the lamp pointing along z), from 0 to 1: an octahedron
// unfolded, its seams behind the lamp.
fn unfold(d: vec3<f32>) -> vec2<f32> {
    let p = d.xy / (abs(d.x) + abs(d.y) + abs(d.z));
    let turned = (1.0 - abs(p.yx)) * select(vec2<f32>(-1.0), vec2<f32>(1.0), p >= vec2<f32>(0.0));
    return select(turned, p, d.z >= 0.0) * 0.5 + 0.5;
}

// The place on the octahedron (its coordinates add up to one) that `at` of a tile (0 to 1) is unfolded from.
fn folded(at: vec2<f32>) -> vec3<f32> {
    let p = at * 2.0 - 1.0;
    let z = 1.0 - abs(p.x) - abs(p.y);
    let under = max(-z, 0.0);
    return vec3<f32>(p + select(vec2<f32>(under), vec2<f32>(-under), p >= vec2<f32>(0.0)), z);
}

// The surface being drawn, without its relief.
var<private> face: vec3<f32>;

// How much of a lamp's light reaches a point no wall stands before, from its shadow map: nine places around,
// each blended with its neighbours, for a soft edge. The map holds how near the walls are (one over how far,
// measured on the octahedron): over a flat face, that is even across the map, so each place is compared with
// where the face itself would be there, and it never shades itself.
fn unshadowed(lamp: Lamp, p: vec3<f32>) -> f32 {
    if lamp.more.y < 0.0 {
        // A flashlight's, up to the wall it is on.
        let stops = -1.0 - lamp.more.y;
        return select(1.0, 1.0 - smoothstep(stops - 0.4, stops, dot(p - lamp.at.xyz, lamp.aim.xyz)), stops > 0.0);
    }
    let tile = u32(lamp.more.y);
    let corner = vec2<f32>(f32(tile % TILES), f32(tile / TILES)) * TILE;
    let axes = across(lamp.aim.xyz);
    let from_lamp = (p + face * 0.04 - lamp.at.xyz) * axes;
    let spot = unfold(from_lamp);
    let at = spot * TILE - 0.5;
    let base = floor(at);
    let part = at - base;
    let normal = face * axes;
    let here = from_lamp / (abs(from_lamp.x) + abs(from_lamp.y) + abs(from_lamp.z));
    let scale = lamp.at.w / min(dot(normal, from_lamp), -0.02);
    let near = scale * dot(normal, here);
    let step = 1.0 / TILE;
    let slope = scale * vec2<f32>(dot(normal, folded(spot + vec2<f32>(step, 0.0)) - here),
        dot(normal, folded(spot + vec2<f32>(0.0, step)) - here));
    var lit = 0.0;
    for (var y = -1; y <= 2; y++) {
        for (var x = -1; x <= 2; x++) {
            let texel = clamp(base + vec2<f32>(f32(x), f32(y)), vec2<f32>(0.0), vec2<f32>(TILE - 1.0));
            let wall = textureLoad(lamp_shadows, vec2<i32>(corner + texel), 0).r;
            let w = vec2<f32>(
                select(select(1.0, part.x, x == 2), 1.0 - part.x, x == -1),
                select(select(1.0, part.y, y == 2), 1.0 - part.y, y == -1),
            );
            let expected = max(near + dot(slope, texel - at), near * 0.25);
            lit += select(0.0, w.x * w.y, wall < expected * 1.03);
        }
    }
    return lit / 9.0;
}

// How much a body `near` meters away stands in the light: what moves isn't in its own way, nor is what it
// holds at arm's length.
fn apart(near: f32, radius: f32, itself: bool) -> f32 {
    return select(1.0, smoothstep(radius * 1.5, radius * 1.5 + 0.7, near), itself);
}

// How much light coming to `p` along `to_light` (a unit vector), from `distance` away, passes who stands
// there: each body is an upright capsule, whose shadow softens with the distance.
fn past_bodies(p: vec3<f32>, to_light: vec3<f32>, distance: f32, itself: bool) -> f32 {
    var lit = 1.0;
    let b = to_light.y;
    let flat = max(1.0 - b * b, 1e-3);
    // The way to the light, seen from above.
    let level = sqrt(flat);
    let way = to_light.xz / level;
    let bodies = u32(world.counts.z);
    for (var first = 0u; first < bodies; first += 4u) {
        // Most are nowhere near it, and this is asked of every lamp for every pixel: four at a time, to its
        // side, behind, past the light, or under it.
        let group = world.groups[first / 4u];
        let away = group.xy - p.xz;
        let widest = group.z + distance * 0.09;
        let ahead = dot(away, way);
        if abs(away.x * way.y - away.y * way.x) > widest || ahead < -widest || ahead > distance * level + widest
            || (b > 0.0 && (ahead - widest) * b > (group.w - p.y + widest) * level) {
            continue;
        }
        for (var i = first; i < min(first + 4u, bodies); i++) {
            let foot = world.bodies[2u * i];
            let radius = foot.w;
            let height = max(world.bodies[2u * i + 1u].x - 2.0 * radius, 0.0);
            let low = foot.xyz + vec3<f32>(0.0, radius, 0.0) - p;
            // The nearest points of the ray and of the capsule's axis (which is upright).
            let d = dot(to_light, low);
            let up = clamp((b * d - low.y) / flat, 0.0, height);
            let along = clamp(d + b * up, 0.0, distance);
            let gap = length(low + vec3<f32>(0.0, up, 0.0) - to_light * along);
            let near = length(low + vec3<f32>(0.0, clamp(-low.y, 0.0, height), 0.0));
            let soft = radius * 0.35 + along * 0.09;
            lit *= mix(1.0, smoothstep(radius - soft, radius + soft, gap), apart(near, radius, itself));
        }
    }
    return lit;
}

// How much of the light of all around a body hides from a point at its foot.
fn near_bodies(p: vec3<f32>, normal: vec3<f32>, itself: bool) -> f32 {
    var open = 1.0;
    let bodies = u32(world.counts.z);
    for (var i = 0u; i < bodies; i++) {
        let foot = world.bodies[2u * i];
        let radius = foot.w;
        let height = max(world.bodies[2u * i + 1u].x - 2.0 * radius, 0.0);
        let low = foot.xyz + vec3<f32>(0.0, radius, 0.0) - p;
        let to = low + vec3<f32>(0.0, clamp(-low.y, 0.0, height), 0.0);
        let d2 = max(dot(to, to), 1e-4);
        let hidden = clamp(max(dot(normal, to), 0.0) / sqrt(d2) * radius * radius / d2, 0.0, 1.0);
        open *= 1.0 - 0.85 * hidden * apart(sqrt(d2), radius, itself);
    }
    return open;
}

// How much power what shines at `p` has, that no lamp seen near there tells: as much as the nearest one that lights it.
fn fed_at(p: vec3<f32>) -> f32 {
    let first = cell_of(p);
    var nearest = 1e6;
    var circuit = 0.0;
    if first >= 0 {
        for (var i = 0u; i < LAMPS_PER_CELL; i++) {
            let index = map.cells[u32(first) + i / 4u][i % 4u];
            if index == 0u {
                break;
            }
            let away = distance(p, map.lamps[index - 1u].at.xyz);
            if away < nearest {
                nearest = away;
                circuit = map.lamps[index - 1u].more.w;
            }
        }
    }
    return fed(circuit);
}

// What a light source at `p` gives: a lamp's bulb is as lit as its lamp, in its colour, too bright for the
// film (it blooms); anything else is only itself.
fn bulb(p: vec3<f32>, base: vec3<f32>, shelter: f32) -> vec3<f32> {
    var near = 0.0;
    var lit = vec3<f32>(0.0);
    for (var i = 0u; i < u32(world.counts.y); i++) {
        let lamp = world.glowing[i];
        let away = distance(p, lamp.at.xyz);
        if away < 1.2 {
            let share = pow(1.2 - away, 4.0) + 1e-4;
            near += share;
            let color = lamp.color.rgb / max(max(lamp.color.r, max(lamp.color.g, lamp.color.b)), 1e-3);
            lit += mix(color, vec3<f32>(1.0), 0.25) * ((0.06 + 5.0 * power(lamp)) * share);
        }
    }
    // A hall's own wait for its power, a little of their glass showing.
    if shelter > 1.25 && shelter < 1.75 {
        let on = hall_power(p);
        return base * select(0.03 + 1.3 * on, 0.03 + on * dot(lit, vec3<f32>(0.33)) / near, near > 0.0);
    }
    if near == 0.0 {
        // A tunnel's own has its fuse: what moves (an eye, a flashlight) has its battery.
        let on = select(1.0, fed_at(p), shelter > 1.75);
        return base * (0.03 + 1.27 * on);
    }
    return base * lit / near;
}

// How polished what is being drawn is: its material, or the rain on it.
var<private> gloss: f32;

struct Lit {
    diffuse: vec3<f32>,
    shine: vec3<f32>,
}

// How bright a lamp is at `distance` (a hot heart, a long tail, nothing past its range) and at `cosine` from
// the way it points: its cone, and the little its housing lets out.
fn reach(lamp: Lamp, distance: f32, cosine: f32) -> f32 {
    let r = distance / lamp.at.w;
    let window = max(1.0 - r * r * r * r, 0.0);
    let cone = mix(0.05, 1.0, smoothstep(lamp.aim.w, lamp.more.x, cosine));
    return 3.0 * window * window / (1.0 + 20.0 * r * r) * cone;
}

fn lamp_light(lamp: Lamp, p: vec3<f32>, normal: vec3<f32>, eye: vec3<f32>, itself: bool) -> Lit {
    var lit = Lit(vec3<f32>(0.0), vec3<f32>(0.0));
    let to_lamp = lamp.at.xyz - p;
    let distance = length(to_lamp);
    if distance >= lamp.at.w {
        return lit;
    }
    let l = to_lamp / max(distance, 1e-3);
    let facing = max(dot(normal, l), 0.0);
    let bright = reach(lamp, distance, dot(-l, lamp.aim.xyz)) * power(lamp) * under_the_gate(lamp, p);
    if bright < 0.002 {
        return lit;
    }
    // What it lights throws a little back, everywhere around: cheaper than bouncing light for real.
    let bounce = 0.07 * bright;
    var direct = 0.0;
    if facing > 0.0 {
        direct = bright * unshadowed(lamp, p);
        // Nobody's shadow is seen in a light this faint.
        let seen = smoothstep(0.01, 0.03, direct * facing);
        if seen > 0.0 {
            direct *= mix(1.0, past_bodies(p, l, distance, itself), seen);
        }
    }
    lit.diffuse = lamp.color.rgb * (direct * facing + bounce);
    if gloss > 0.0 && direct > 0.0 {
        let h = normalize(l + eye);
        let hard = mix(12.0, 220.0, gloss * gloss);
        let shine = pow(max(dot(normal, h), 0.0), hard) * (hard + 8.0) / 25.0;
        let grazing = 0.05 + 0.95 * pow(1.0 - max(dot(eye, h), 0.0), 5.0);
        lit.shine = lamp.color.rgb * (direct * facing * shine * grazing * gloss);
    }
    return lit;
}

// The glow of the air around the lamps between the eye and a point `reached` away along `ray`: what a point's
// light scatters along a line has a closed form. A cone's shows where the line passes nearest.
fn glow_of_the_air(eye: vec3<f32>, ray: vec3<f32>, reached: f32) -> vec3<f32> {
    var glow = vec3<f32>(0.0);
    let lamps = u32(world.counts.y);
    for (var i = 0u; i < lamps; i++) {
        let lamp = world.glowing[i];
        let from_lamp = eye - lamp.at.xyz;
        let b = dot(ray, from_lamp);
        let gap2 = max(dot(from_lamp, from_lamp) - b * b, 1e-4);
        let reach2 = lamp.at.w * lamp.at.w;
        if gap2 > reach2 {
            continue;
        }
        let s = 1.0 / sqrt(gap2 + 0.01);
        let scattered = s * (atan((reached + b) * s) - atan(b * s));
        let nearest = from_lamp + ray * clamp(-b, 0.0, reached);
        let cosine = dot(nearest / max(length(nearest), 1e-3), lamp.aim.xyz);
        let cone = mix(0.12, 1.0, smoothstep(lamp.aim.w - 0.1, lamp.more.x, cosine));
        let fade = 1.0 - gap2 / reach2;
        // None through the gate while it is shut.
        let seen = select(1.0, world.fed[1].z, lamp.more.w >= 5000.0);
        glow += lamp.color.rgb * (scattered * cone * fade * fade * power(lamp) * seen);
    }
    return glow * world.haze.w;
}

fn in_the_car(p: vec3<f32>) -> vec3<f32> {
    let d = p - world.beam.car.xyz;
    let turn = world.beam.turn;
    return vec3<f32>(d.x * turn.x - d.z * turn.y, d.y, d.x * turn.y + d.z * turn.x);
}

// How much of the beam comes to `p`, along `to_light` (a unit vector) from `distance` away: in the car, by its
// windows only, their edges softer the further in; and past who stands there.
fn beam_at(p: vec3<f32>, to_light: vec3<f32>, distance: f32, itself: bool) -> f32 {
    let beam = world.beam;
    let here = in_the_car(p);
    let wall = beam.car.w;
    let light = in_the_car(beam.at.xyz);
    // It throws its light straight across the track, no wider than its hood lets it.
    let aside = abs(here.x - light.x) / max(light.z - here.z, 0.4);
    if aside >= beam.at.w {
        return 0.0;
    }
    var lit = (1.0 - smoothstep(0.5 * beam.at.w, beam.at.w, aside)) / (1.0 + 0.045 * distance * distance);
    if here.z < wall && abs(here.x) < beam.turn.z {
        if here.z < -wall || here.y > beam.turn.w {
            return 0.0;
        }
        let crossed = mix(here, light, (wall - here.z) / (light.z - wall + wall - here.z)).xy;
        let soft = 0.015 + 0.05 * (wall - here.z) / (light.z - wall);
        var open = 0.0;
        for (var i = 0u; i < 12u; i++) {
            let past = abs(crossed - beam.panes[i].xy) - beam.panes[i].zw;
            open = max(open, 1.0 - smoothstep(-soft, soft, max(past.x, past.y)));
        }
        lit *= open;
    }
    if lit > 0.002 {
        lit *= past_bodies(p, to_light, distance, itself);
    }
    return lit;
}

// The beam on a surface.
fn beam_light(p: vec3<f32>, normal: vec3<f32>, eye: vec3<f32>, itself: bool) -> Lit {
    var lit = Lit(vec3<f32>(0.0), vec3<f32>(0.0));
    let to_light = world.beam.at.xyz - p;
    let distance = length(to_light);
    let l = to_light / distance;
    let facing = dot(normal, l);
    if facing <= 0.0 {
        return lit;
    }
    let direct = facing * beam_at(p, l, distance, itself);
    lit.diffuse = world.beam.color.rgb * direct;
    if gloss > 0.0 {
        let h = normalize(l + eye);
        let hard = mix(12.0, 220.0, gloss * gloss);
        let grazing = 0.05 + 0.95 * pow(1.0 - max(dot(eye, h), 0.0), 5.0);
        lit.shine = lit.diffuse * (pow(max(dot(normal, h), 0.0), hard) * (hard + 8.0) / 25.0 * grazing * gloss);
    }
    return lit;
}

// The beam in the mist, between the eye and a point `reached` away along `ray`: looked for at a few places, not
// the same for two pixels side by side, for its edges not to show as steps. Mist shines most towards the light.
const PLACES: u32 = 20u;
fn beam_in_the_air(eye: vec3<f32>, ray: vec3<f32>, reached: f32, pixel: vec2<f32>) -> vec3<f32> {
    let far = min(reached, 15.0) / f32(PLACES);
    let shift = fract(52.9829189 * fract(dot(floor(pixel), vec2<f32>(0.06711056, 0.00583715))));
    var seen = 0.0;
    for (var i = 0u; i < PLACES; i++) {
        let p = eye + ray * ((f32(i) + shift) * far);
        let to_light = world.beam.at.xyz - p;
        let distance = length(to_light);
        let l = to_light / distance;
        let towards = 0.5 + 0.5 * dot(ray, l);
        // The car is shut: the tunnel's air is the thicker, and who hangs on at a window is dark against it.
        let thick = select(1.0, 8.0, in_the_car(p).z > world.beam.car.w + 0.6);
        seen += beam_at(p, l, distance, false) * thick * (0.35 + 1.4 * towards * towards * towards);
    }
    return world.beam.color.rgb * (seen * far * world.beam.color.w);
}

// Where `p` is of what the moon lights through the gap of a hall's roof: its place from the middle of the gap, seen
// from the moon, in the gap's frame, from -1 to 1 between its edges.
fn under_the_gap(p: vec3<f32>) -> vec2<f32> {
    let sun = world.sun_direction.xyz;
    let d = p.xz + sun.xz * ((world.gap.y - p.y) / max(sun.y, 0.1)) - world.gap.xz;
    let side = world.gap_side;
    return vec2<f32>(d.x * side.x - d.y * side.y, d.x * side.y + d.y * side.x) / side.zw;
}

// The moon in the dust and the snow under the gap of a hall's roof, between the eye and a point `reached` away along
// `ray`: a slanted shaft, whose sides the ray meets in two places; looked at in a few between them.
fn moon_in_the_air(eye: vec3<f32>, ray: vec3<f32>, reached: f32, pixel: vec2<f32>) -> vec3<f32> {
    let origin = under_the_gap(eye);
    let way = under_the_gap(eye + ray) - origin;
    let step = select(way, vec2<f32>(1e-5), abs(way) < vec2<f32>(1e-5));
    let one = (-1.0 - origin) / step;
    let other = (1.0 - origin) / step;
    let into = min(one, other);
    let out_of = max(one, other);
    let start = max(max(into.x, into.y), 0.0);
    var end = min(min(out_of.x, out_of.y), reached);
    if ray.y > 0.0 {
        end = min(end, (world.gap.y - eye.y) / ray.y);
    }
    if end <= start {
        return vec3<f32>(0.0);
    }
    let shift = fract(52.9829189 * fract(dot(floor(pixel), vec2<f32>(0.06711056, 0.00583715))));
    let far = (end - start) / 6.0;
    var seen = 0.0;
    for (var i = 0; i < 6; i++) {
        let p = eye + ray * (start + (f32(i) + shift) * far);
        let edge = 1.0 - abs(under_the_gap(p));
        let dust = noise(p * 0.55 + vec3<f32>(0.0, globals.time * 0.12, 0.0));
        seen += smoothstep(0.0, 0.35, edge.x) * smoothstep(0.0, 0.35, edge.y) * (0.45 + 1.1 * dust);
    }
    return world.sun.rgb * (seen * far * 0.05);
}

// `n` made a unit vector, or up where there is none (the tip of a cone).
fn upright(n: vec3<f32>) -> vec3<f32> {
    let long = length(n);
    // Not a number is not over anything either.
    if long > 1e-4 {
        return n / long;
    }
    return vec3<f32>(0.0, 1.0, 0.0);
}

// The light around what floats at `p` (smoke, snow, dust), whatever way it faces. Worked out at its corners:
// there are many such things, small or soft, one over the other.
fn light_in_the_air(p: vec3<f32>) -> vec3<f32> {
    var light = mix(world.ground.rgb, world.sky.rgb, 0.6) + world.sun.rgb * 0.35;
    for (var i = 0u; i < u32(world.counts.x); i++) {
        light += lamp_in_the_air(world.moving[i], p);
    }
    let first = cell_of(p);
    if first >= 0 {
        for (var i = 0u; i < LAMPS_PER_CELL; i++) {
            let index = map.cells[u32(first) + i / 4u][i % 4u];
            if index == 0u {
                break;
            }
            light += lamp_in_the_air(map.lamps[index - 1u], p);
        }
    }
    return light;
}

fn lamp_in_the_air(lamp: Lamp, p: vec3<f32>) -> vec3<f32> {
    let to_lamp = lamp.at.xyz - p;
    let distance = length(to_lamp);
    if distance >= lamp.at.w {
        return vec3<f32>(0.0);
    }
    face = to_lamp / max(distance, 1e-3);
    let bright = reach(lamp, distance, dot(-face, lamp.aim.xyz)) * power(lamp) * under_the_gate(lamp, p);
    if bright < 0.01 {
        return vec3<f32>(0.0);
    }
    return lamp.color.rgb * (0.8 * bright * unshadowed(lamp, p));
}

@vertex
fn vertex(v: Vertex) -> Varyings {
    var out: Varyings;
    let u = decompress_vertex(v, v.instance_index);
@if(SKINNED)
    let world_from_local = skinning::skin_model(u.joint_indices, u.joint_weights, v.instance_index);
@else
    let world_from_local = mesh_functions::get_world_from_local(v.instance_index);

    let position = mesh_functions::mesh_position_local_to_world(world_from_local, vec4<f32>(u.position, 1.0)).xyz;
    out.position = position_world_to_clip(position);
    out.world_position = position;

    out.normal = vec3<f32>(0.0, 1.0, 0.0);
@if(VERTEX_NORMALS && SKINNED)
    out.normal = upright(skinning::skin_normals(world_from_local, u.normal));
@if(VERTEX_NORMALS && !SKINNED)
    out.normal = upright(mesh_functions::mesh_normal_local_to_world(u.normal, v.instance_index));

    out.tint = vec3<f32>(1.0);
    out.shelter = 0.0;
@if(VERTEX_COLORS) {
    out.tint = u.color.rgb;
    out.shelter = u.color.a;
}
    if material.lighting == 4u {
        out.tint *= light_in_the_air(position);
    }
    out.uv = vec2<f32>(0.0);
@if(VERTEX_UVS_A)
    out.uv = u.uv + material.scroll * globals.time;
@if(VISIBILITY_RANGE_DITHER)
    out.dither = mesh_functions::get_visibility_range_dither_level(
        v.instance_index, mesh_functions::get_world_from_local(v.instance_index)[3]);
    return out;
}

// The normal leaned as if the light parts of the texture stood out over the dark ones: as far apart as a pixel
// covers, and in the same mip, for the relief to fade away in the distance and not shimmer.
fn relieved(normal: vec3<f32>, p: vec3<f32>, uv: vec2<f32>, luma: f32) -> vec3<f32> {
    let weights = vec3<f32>(0.3, 0.59, 0.11);
    // Which way u and v grow on the surface.
    let px = dpdx(p);
    let py = dpdy(p);
    let ux = dpdx(uv);
    let uy = dpdy(uv);
    let texel = 1.0 / vec2<f32>(textureDimensions(base_texture));
    let step = max(texel, max(abs(ux), abs(uy)));
    let u = textureSampleGrad(base_texture, base_sampler, uv + vec2<f32>(step.x, 0.0), ux, uy).rgb;
    let v = textureSampleGrad(base_texture, base_sampler, uv + vec2<f32>(0.0, step.y), ux, uy).rgb;
    let across_u = (dot(u, weights) - luma) * texel.x / step.x;
    let across_v = (dot(v, weights) - luma) * texel.y / step.y;
    let rx = cross(py, normal);
    let ry = cross(normal, px);
    let tangent = rx * ux.x + ry * uy.x;
    let bitangent = rx * ux.y + ry * uy.y;
    let scale = 1.0 / sqrt(max(max(dot(tangent, tangent), dot(bitangent, bitangent)), 1e-12));
    return normalize(normal - (tangent * across_u + bitangent * across_v) * scale * material.relief);
}

// Smooth noise in space, from 0 to 1.
fn noise(p: vec3<f32>) -> f32 {
    let i = vec3<i32>(floor(p));
    let f = fract(p);
    let w = f * f * (3.0 - 2.0 * f);
    var sum = 0.0;
    for (var k = 0; k < 8; k++) {
        let corner = vec3<i32>(k & 1, (k >> 1) & 1, k >> 2);
        let at = i + corner;
        let n = f32(hash(u32(at.x) ^ hash(u32(at.y) ^ hash(u32(at.z)))) & 0xffffu) / 65535.0;
        let c = vec3<f32>(corner);
        let share = mix(1.0 - w, w, c);
        sum += n * share.x * share.y * share.z;
    }
    return sum;
}

// What a mirror shows (see mirrors.rs): the world, drawn already from the other side of the glass, its silver
// eaten by the years from the edges in.
fn mirror(uv: vec2<f32>, p: vec3<f32>, shown: vec3<f32>, distance: f32) -> vec4<f32> {
    let side = min(uv, 1.0 - uv);
    let eaten = noise(p * 7.0) * 0.6 + noise(p * 31.0) * 0.4 - min(side.x, side.y * 2.0) * 5.0;
    let seen = shown * mix(1.0, 0.2, smoothstep(0.42, 0.62, eaten));
    // As far as what is in it, for the print: between four places, polished floors (below zero) or not. Nothing
    // was drawn yet in a mirror only seen from afar.
    let far = abs(textureGather(3, base_texture, base_sampler, uv));
    let part = fract(uv * vec2<f32>(textureDimensions(base_texture)) - 0.5);
    let behind = mix(mix(far.w, far.z, part.x), mix(far.x, far.y, part.x), part.y);
    return vec4<f32>(seen, select(distance * distance / 256.0, behind, behind > 0.0));
}

// What a pane shows at `p` of what is before it, and how much of it is a picture: of the nearest panes, the world
// itself, waving a little as old glass does; of the others, the light there, from the sky or the ground.
fn before_glass(p: vec3<f32>, eye: vec3<f32>, shelter: f32) -> vec4<f32> {
    let way = reflect(-eye, face);
    var seen = mix(world.ground.rgb, world.fog.rgb, smoothstep(-0.35, 0.0, way.y));
    seen = mix(seen, world.sky.rgb, smoothstep(0.1, 0.8, way.y));
    seen += world.sun.rgb * (6.0 * pow(max(dot(way, world.sun_direction.xyz), 0.0), 600.0));
    if shelter > 1.25 {
        seen = mix(world.below_ground.rgb, world.below_sky.rgb, 0.5 + 0.5 * way.y);
    } else if shelter > 0.5 {
        seen *= 0.4;
    }
    var pictured = 0.0;
    if distance(view.world_position, world.eye.xyz) < 0.02 {
        for (var i = 0; i < 2; i++) {
            let one = world.reflections[i];
            let off = dot(one.plane.xyz, p) - one.plane.w;
            if one.shown.x <= 0.0 || dot(one.plane.xyz, face) < 0.995 || abs(off) > 0.1 {
                continue;
            }
            let at = one.clip_from_world * vec4<f32>(p - one.plane.xyz * off, 1.0);
            let wave = vec2<f32>(noise(p * 2.7), noise(p * 2.7 + 31.0)) - 0.5;
            let uv = at.xy / at.w * vec2<f32>(0.5, -0.5) + 0.5 + wave * 0.012;
            var picture = textureSampleLevel(first_reflection, reflection_sampler, uv, 0.0).rgb;
            if i == 1 {
                picture = textureSampleLevel(second_reflection, reflection_sampler, uv, 0.0).rgb;
            }
            seen = mix(seen, picture, one.shown.x);
            pictured = max(pictured, one.shown.x);
        }
    }
    return vec4<f32>(seen, pictured);
}

@fragment
fn fragment(in: Varyings) -> @location(0) vec4<f32> {
@if(VISIBILITY_RANGE_DITHER)
    if is_dithered_out(in.position, in.dither) {
        discard;
    }
    let texel = textureSample(base_texture, base_sampler, in.uv);
    var colour = texel * material.tint;
    if material.alpha_cutoff > 0.0 && colour.a < material.alpha_cutoff {
        discard;
    }
    let p = in.world_position;
    let to_eye = view.world_position - p;
    let distance = length(to_eye);
    let eye = to_eye / max(distance, 1e-4);
    var base = colour.rgb;
    if material.lighting == 3u {
        return vec4<f32>(base * in.tint * colour.a, 0.0);
    }
    if material.lighting == 5u {
        return mirror(in.uv, p, base, distance);
    }

    gloss = material.gloss;
    var normal = upright(in.normal);
    let flat = normal;
    face = flat;
    var lit = base * in.tint;
    var shine = vec3<f32>(0.0);
    if material.lighting == 2u {
        lit = bulb(p, lit, in.shelter);
    } else if material.lighting < 2u {
        let itself = material.lighting == 0u;
        let sheltered = in.shelter > 0.5;
        let underground = in.shelter > 1.75;
        if material.relief > 0.0 {
            normal = relieved(normal, p, in.uv, dot(texel.rgb, vec3<f32>(0.3, 0.59, 0.11)));
        }
        if material.lighting == 1u {
            // Years of dirt, in the world and not in the texture: it hides how it repeats.
            let dirt = noise(p * 0.45) * 0.6 + noise(p * 1.9) * 0.4;
            base *= mix(0.62, 1.12, smoothstep(0.25, 0.75, dirt));
            if !sheltered {
                let snow = world.fog.w * smoothstep(0.45, 0.8, flat.y);
                base = mix(base, vec3<f32>(0.5, 0.55, 0.64) * (0.7 + 0.3 * texel.g), snow * 0.95);
                // Rain darkens the ground, and stands in puddles where it is low.
                let wet = world.sun_direction.w * (1.0 - snow) * smoothstep(0.7, 0.95, flat.y);
                let puddle = wet * smoothstep(0.5, 0.56, noise(p * 0.5) * 0.75 + noise(p * 2.3) * 0.25);
                base *= 1.0 - 0.4 * wet - 0.25 * puddle;
                gloss = mix(mix(gloss, 0.45, wet), 0.9, puddle);
                normal = normalize(mix(normal, flat, puddle));
                // What is wet shines of the sky, the more the lower one looks at it.
                shine += world.fog.rgb * (0.5 * wet * pow(1.0 - clamp(eye.y, 0.0, 1.0), 4.0));
            }
        }
        let up = 0.5 + 0.5 * normal.y;
        var ambient = mix(world.ground.rgb, world.sky.rgb, up);
        if in.shelter > 1.25 {
            ambient = mix(world.below_ground.rgb, world.below_sky.rgb, up);
        } else if sheltered {
            ambient *= 0.4;
        }
        var light = ambient * in.tint * near_bodies(p, normal, itself);
        if lights.n_directional_lights > 0u && !underground {
            let facing = max(dot(normal, world.sun_direction.xyz), 0.0);
            if facing > 0.0 {
                let view_z = dot(vec4<f32>(view.view_from_world[0].z, view.view_from_world[1].z,
                    view.view_from_world[2].z, view.view_from_world[3].z), vec4<f32>(p, 1.0));
                let sun = facing * fetch_directional_shadow(0u, vec4<f32>(p, 1.0), flat, view_z, in.position.xy);
                light += world.sun.rgb * sun;
            }
        }
        for (var i = 0u; i < u32(world.counts.x); i++) {
            let one = lamp_light(world.moving[i], p, normal, eye, itself);
            light += one.diffuse;
            shine += one.shine;
        }
        let first = cell_of(p);
        if first >= 0 {
            for (var i = 0u; i < LAMPS_PER_CELL; i++) {
                let index = map.cells[u32(first) + i / 4u][i % 4u];
                if index == 0u {
                    break;
                }
                let one = lamp_light(map.lamps[index - 1u], p, normal, eye, itself);
                light += one.diffuse;
                shine += one.shine;
            }
        }
        if world.beam.color.g > 0.0 {
            let one = beam_light(p, normal, eye, itself);
            light += one.diffuse;
            shine += one.shine;
        }
        lit = base * light + shine;
        if gloss >= 1.0 {
            // The more it is seen from the side, the more it shows of what is before it, and the less of what
            // is behind. A broken edge (more than white) is nearly solid, and pale whatever the glass is.
            let share = 0.2 + 0.75 * pow(1.0 - max(dot(flat, eye), 0.0), 4.0);
            let seen = before_glass(p, eye, in.shelter);
            let solid = select(min(colour.a * in.tint.r, 0.9), 1.0, material.tint.a >= 1.0);
            base = select(base, vec3<f32>(0.6, 0.68, 0.7), in.tint.r > 1.0);
            let clear = (1.0 - solid) * (1.0 - share);
            lit = base * light * solid * (1.0 - share) + seen.rgb * share + shine * (1.0 - seen.a);
            // Blended, it is multiplied by its opacity.
            lit /= 1.0 - clear;
            colour.a = 1.0 - clear;
        }
    }
    // Seen through, what is behind has its own haze already.
    let haze = clamp((distance - world.haze.x) / (world.haze.y - world.haze.x), 0.0, 1.0) * world.haze.z;
    let sunwards = pow(0.5 - 0.5 * dot(eye, world.sun_direction.xyz), 2.0);
    let air = world.fog.rgb * mix(vec3<f32>(1.0), mix(vec3<f32>(0.6, 0.74, 1.05), vec3<f32>(1.12, 1.0, 0.86), sunwards), world.sun.w);
    lit = mix(lit, air, haze);
    if material.tint.a >= 1.0 {
        lit += glow_of_the_air(view.world_position, -eye, distance);
        if world.beam.color.g > 0.0 {
            lit += beam_in_the_air(view.world_position, -eye, distance, in.position.xy);
        }
        if world.gap.w > 0.0 {
            lit += moon_in_the_air(view.world_position, -eye, distance, in.position.xy);
        }
    }
    if colour.a < 1.0 && material.alpha_cutoff == 0.0 {
        return vec4<f32>(lit, colour.a);
    }
    var alpha = 1.0;
@if(FILM) {
    // For print.wesl: how far this is, below zero where the floor is polished.
    // Its square, which sixteen bits hold twice as finely; one exactly is the sky's.
    let far = distance * distance / 256.0;
    alpha = select(far, 1.002, abs(far - 1.0) < 0.002);
    alpha = select(alpha, -alpha, gloss > 0.55 && flat.y > 0.9);
}
    return vec4<f32>(lit, alpha);
}
