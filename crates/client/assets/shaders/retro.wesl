// The PS2-era material (see render.rs): a texture times a tint times a light computed per vertex, in a haze
// computed per vertex. Nothing is lit per pixel: across a triangle, light and haze are interpolated, as the
// hardware of the time did (Gouraud shading).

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
// sun direction, sun color, ambient, (fog color, how much snow covers the ground), (fog start, fog end, lamp count, fog max),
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
    let lit = base * in.light;
    if material.lighting == 3u {
        // Added to what's behind (Bevy's additive blending expects a zero alpha).
        return vec4<f32>(lit * colour.a, 0.0);
    }
    return vec4<f32>(mix(lit, world[3].rgb, in.fog), colour.a);
}
