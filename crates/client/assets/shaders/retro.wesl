// The PS2-era material (see render.rs): a texture times a tint times a light computed per vertex, in a haze
// computed per vertex. Nothing is lit per pixel: across a triangle, light and haze are interpolated, as the
// hardware of the time did (Gouraud shading).
//
// Underground, that light is then laid on in brush strokes (`painted_light`), as an illustrator would: each dab takes
// one tone, the shade turns cold, the lit side keeps the lamp's hue. It only ever tints and breaks up the light there
// is: where there is none (a blackout), it stays black.

import bevy_pbr::render::{
    forward_io::{Vertex, decompress_vertex},
    mesh_functions,
    skinning,
    view_transformations::position_world_to_clip,
    mesh_view_bindings::{view, globals},
};

struct Retro {
    tint: vec4<f32>,
    // 0: dynamic (computed here), 1: prelit (vertex colors), 2: fullbright, 3: glow (fullbright, no haze)
    lighting: u32,
    alpha_cutoff: f32,
    scroll: vec2<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> material: Retro;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var base_texture: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var base_sampler: sampler;
// (sun direction, how painted the light is), sun color, ambient, (fog color, how much snow covers the ground), (fog start, fog end, lamp count, fog max),
// how much the sun and the ambient light (and how many lamps aren't baked), then the lamps, light the prelit city compared to
// when it was baked, then per lamp: (position, range), (color, flicker seed or 0), those that aren't baked first (failing,
// or carried by a train's car)
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var<storage, read> world: array<vec4<f32>>;

const MAX_LIGHT: f32 = 2.0;
const FIRST_LAMP: u32 = 7u;

struct Varyings {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) light: vec3<f32>,
    @location(2) fog: f32,
    // How white the snow makes this vertex: only the prelit city in the open, and the more it faces
    // up.
    @location(3) snow: f32,
    // How far into fading in (negative) or out (positive) between two levels of detail, out of 16
    // (see `city::Detail`).
@if(VISIBILITY_RANGE_DITHER)
    @location(4) @interpolate(flat) dither: i32,
    // Where the brush strokes are laid: in the world on the city, on the thing itself if it moves, so that they
    // go with it. Then the way it faces there.
    @location(5) canvas: vec3<f32>,
    @location(6) canvas_normal: vec3<f32>,
    // In the world: towards the camera (as long as it is far), and the way it faces.
    @location(7) to_eye: vec3<f32>,
    @location(8) normal: vec3<f32>,
}

// Bevy's 4x4 ordered dither between levels of detail (`pbr_functions::visibility_range_dither`,
// whose module brings the standard material's bindings): a fading level leaves a checkered
// pattern of pixels out, as the consoles' screen-door transparency did.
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

// How lit a failing lamp is now (render.rs's `flicker`, from the same integers): steady, but one window of two seconds in
// three it stutters on and off.
fn flicker(seed: u32) -> f32 {
    let time = globals.time;
    if hash(u32(time * 0.5) ^ seed) % 3u != 0u {
        return 1.0;
    }
    return select(0.1, 1.0, (hash(u32(time * 15.0) ^ (seed * 0x9e3779b9u)) & 1u) == 1u);
}

// The light of the `i`th lamp at a point facing `normal`, flickering if it fails.
fn lamp_light(i: u32, position: vec3<f32>, normal: vec3<f32>) -> vec3<f32> {
    let lamp = world[FIRST_LAMP + 2u * i];
    let to_lamp = lamp.xyz - position;
    let distance = length(to_lamp);
    if distance >= lamp.w {
        return vec3<f32>(0.0);
    }
    let falloff = 1.0 - distance / lamp.w;
    let facing = max(dot(normal, to_lamp / max(distance, 1e-4)), 0.0) * 0.6 + 0.4;
    let color = world[FIRST_LAMP + 2u * i + 1u];
    var light = color.rgb * (falloff * falloff * facing);
    if color.w > 0.0 {
        light *= flicker(u32(color.w));
    }
    return light;
}

fn dynamic_light(position: vec3<f32>, normal: vec3<f32>) -> vec3<f32> {
    var light = world[2].rgb + world[1].rgb * max(dot(normal, world[0].xyz), 0.0);
    let lamps = u32(world[4].z);
    for (var i = 0u; i < lamps; i++) {
        light += lamp_light(i, position, normal);
    }
    return light;
}

// What the lamps that aren't baked give a point of the prelit city: the failing ones, and those a train's cars carry.
fn failing_light(position: vec3<f32>, normal: vec3<f32>) -> vec3<f32> {
    var light = vec3<f32>(0.0);
    let failing = u32(world[5].w);
    for (var i = 0u; i < failing; i++) {
        light += lamp_light(i, position, normal);
    }
    return light;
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

    var normal = vec3<f32>(0.0, 1.0, 0.0);
@if(VERTEX_NORMALS && SKINNED)
    normal = normalize(skinning::skin_normals(world_from_local, u.normal));
@if(VERTEX_NORMALS && !SKINNED)
    normal = normalize(mesh_functions::mesh_normal_local_to_world(u.normal, v.instance_index));

    var vertex_color = vec3<f32>(1.0);
    // For the prelit city, the share of the baked light that comes from lamps, plus 2 under a roof
    // (see `render::shelter`), plus 4 more underground (see `render::below_ground`).
    var lamp_share = 0.0;
@if(VERTEX_COLORS)
    vertex_color = u.color.rgb;
@if(VERTEX_COLORS)
    lamp_share = u.color.a;
    let underground = lamp_share > 3.5;
    lamp_share -= select(0.0, 4.0, underground);
    let sheltered = lamp_share > 1.5;
    lamp_share -= select(0.0, 2.0, sheltered);

    var light = vec3<f32>(1.0);
    if material.lighting == 0u {
        light = dynamic_light(position, normal) * vertex_color;
    } else if material.lighting == 1u {
        // Underground, the time of day changes nothing, only the lamps' power.
        if underground {
            light = vertex_color * mix(1.0, world[6].w, lamp_share);
        } else {
            light = vertex_color * mix(world[5].rgb, world[6].rgb * world[6].w, lamp_share);
        }
        light += failing_light(position, normal);
    }
    out.light = min(light, vec3<f32>(MAX_LIGHT));
    out.snow = 0.0;
    if material.lighting == 1u && !sheltered {
        out.snow = world[3].w * smoothstep(0.5, 0.85, normal.y);
    }

    out.normal = normal;
    out.to_eye = view.world_position - position;
    out.canvas = position;
    out.canvas_normal = normal;
    if material.lighting == 0u {
        let size = vec3<f32>(length(world_from_local[0].xyz), length(world_from_local[1].xyz), length(world_from_local[2].xyz));
@if(SKINNED)
        out.canvas = u.position;
@else
        out.canvas = u.position * size;
@if(VERTEX_NORMALS)
        out.canvas_normal = u.normal;
    }

    out.uv = vec2<f32>(0.0);
@if(VERTEX_UVS_A)
    out.uv = u.uv + material.scroll * globals.time;

    let haze = world[4];
    let distance = length(position - view.world_position);
    out.fog = clamp((distance - haze.x) / (haze.y - haze.x), 0.0, 1.0) * haze.w;
    if material.lighting == 3u {
        out.fog = 0.0;
    }
@if(VISIBILITY_RANGE_DITHER)
    out.dither = mesh_functions::get_visibility_range_dither_level(
        v.instance_index, mesh_functions::get_world_from_local(v.instance_index)[3]);
    return out;
}

// How many strokes there are to a meter, and how far they show: beyond, they would shimmer on 448 lines.
const STROKES: f32 = 2.2;
const STROKES_FADE: vec2<f32> = vec2<f32>(14.0, 40.0);
// The colours of the shade, as bright as the light they take the place of.
const VIOLET: vec3<f32> = vec3<f32>(0.95, 0.72, 1.75);
const TEAL: vec3<f32> = vec3<f32>(0.42, 1.12, 1.3);

// The brush stroke on top at `p`: two numbers of its own, the first from -1 to 1, the second from 0 to 1. Strokes are
// thin, scattered over a grid, slanted more or less the same way, over one another, their edges ragged as bristles leave them.
fn stroke(p: vec2<f32>) -> vec2<f32> {
    let cell = vec2<i32>(floor(p));
    var top = 0u;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let at = cell + vec2<i32>(x, y);
            let h = hash(u32(at.x) ^ hash(u32(at.y)));
            let middle = vec2<f32>(at) + vec2<f32>(f32(h & 0xffu), f32((h >> 8u) & 0xffu)) / 255.0;
            let angle = 0.7 + (f32((h >> 16u) & 0xffu) / 255.0 - 0.5) * 1.3;
            let along = vec2<f32>(cos(angle), sin(angle));
            let d = p - middle;
            let across = dot(d, vec2<f32>(-along.y, along.x));
            let bristle = f32(hash(u32(i32(floor(across * 34.0))) ^ h) & 0xffu) / 255.0;
            let e = vec2<f32>(dot(d, along) / (0.6 + 0.4 * bristle), across / 0.2);
            if max(abs(e.x), abs(e.y)) < 1.0 && h > top {
                top = h;
            }
        }
    }
    let own = hash(top);
    return vec2<f32>(f32(own & 0xffffu) / 32767.5 - 1.0, f32(own >> 16u) / 65535.0);
}

// Slow, smooth noise from 0 to 1.
fn wash(p: vec2<f32>) -> f32 {
    let cell = vec2<i32>(floor(p));
    let f = fract(p) * fract(p) * (3.0 - 2.0 * fract(p));
    var corners: array<f32, 4>;
    for (var i = 0; i < 4; i++) {
        let at = cell + vec2<i32>(i & 1, i >> 1u);
        corners[i] = f32(hash(u32(at.x) ^ hash(u32(at.y))) & 0xffffu) / 65535.0;
    }
    return mix(mix(corners[0], corners[1], f.x), mix(corners[2], corners[3], f.x), f.y);
}

// The `light` a surface gets, laid on in strokes.
fn painted_light(in: Varyings, light: vec3<f32>, painted: f32) -> vec3<f32> {
    let facing = abs(in.canvas_normal);
    var plane = in.canvas.xy;
    if facing.y >= facing.x && facing.y >= facing.z {
        plane = in.canvas.xz;
    } else if facing.x > facing.z {
        plane = in.canvas.zy;
    }
    let distance = length(in.to_eye);
    let near = 1.0 - smoothstep(STROKES_FADE.x, STROKES_FADE.y, distance);
    let dab = stroke(plane * STROKES);

    // The tone: bands with soft edges, which the strokes make ragged.
    let brightness = max(light.r, max(light.g, light.b));
    if brightness < 1e-4 {
        return light;
    }
    let tone = sqrt(brightness / MAX_LIGHT) * (1.0 + 0.1 * dab.x * near);
    let bands = tone * 7.0;
    let banded = (floor(bands) + smoothstep(0.25, 0.75, fract(bands))) / 7.0;
    let laid = banded * banded * MAX_LIGHT;

    // The hue: the lamp's, stronger, where it's lit; cold in the shade, from violet to teal in wide washes.
    let hue = light / brightness;
    let lit_hue = max(mix(vec3<f32>(dot(hue, vec3<f32>(0.299, 0.587, 0.114))), hue, 1.6), vec3<f32>(0.0));
    let shade_hue = mix(VIOLET, TEAL, smoothstep(0.25, 0.75, wash(plane * 0.33) + (dab.y - 0.5) * 0.3 * near));
    let result = laid * mix(shade_hue, lit_hue * 1.1, smoothstep(0.1, 0.4, tone));
    return mix(light, result, painted);
}

// The edge of a character, in the other colour, over its own: it stands out from the walls even dressed in black, but
// only by the light it gets. Not of a prop: seen from the side, the whole of a flat face would be an edge.
@if(SKINNED)
fn rim(in: Varyings) -> vec3<f32> {
    let edge = 1.0 - max(dot(normalize(in.normal), normalize(in.to_eye)), 0.0);
    let brightness = max(in.light.r, max(in.light.g, in.light.b));
    return select(TEAL, VIOLET, in.normal.y < 0.0) * (brightness * 0.5 * smoothstep(0.35, 0.8, edge));
}

@fragment
fn fragment(in: Varyings) -> @location(0) vec4<f32> {
@if(VISIBILITY_RANGE_DITHER)
    if is_dithered_out(in.position, in.dither) {
        discard;
    }
    let colour = textureSample(base_texture, base_sampler, in.uv) * material.tint;
    if material.alpha_cutoff > 0.0 && colour.a < material.alpha_cutoff {
        discard;
    }
    var base = colour.rgb;
    if in.snow > 0.0 {
        // Not flat white: a little of the ground's texture shows through.
        base = mix(base, vec3<f32>(0.93, 0.95, 1.0) * (0.8 + 0.2 * base.g), in.snow * 0.92);
    }
    var light = in.light;
    let painted = world[0].w;
    if painted > 0.0 && material.lighting <= 1u {
        light = painted_light(in, light, painted);
    }
    var lit = base * light;
@if(SKINNED)
    if painted > 0.0 && material.lighting == 0u {
        lit += rim(in) * painted;
    }
    if material.lighting == 3u {
        // Added to what's behind (Bevy's additive blending expects a zero alpha).
        return vec4<f32>(lit * colour.a, 0.0);
    }
    return vec4<f32>(mix(lit, world[3].rgb, in.fog), colour.a);
}
