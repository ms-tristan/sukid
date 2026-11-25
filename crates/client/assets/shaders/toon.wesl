// Cel shading: Bevy's full lighting (sun, cast shadows, lamps, ambient) is computed, then brought down to a few
// hard tones: deep shadow, shadow, light, and the glare of lamps. The tint is hard-edged too: bluish in shadow,
// amber in light, with no gradient in between.

import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::alpha_discard,
    mesh_view_bindings::view,
};

@if(PREPASS_PIPELINE)
import bevy_pbr::{
    prepass::io::{VertexOutput, FragmentOutput},
    deferred::functions::deferred_output,
};
@else
import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

struct Toon {
    full_sun: f32,
    // The drawn pattern: 0 flat, 1 stone, 2 plaster, 3 wood, 4 slate, 5 tile, 6 cobbles, 7 flagstones
    pattern: u32,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> toon: Toon;

fn hash(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.547);
}

fn hash2(p: vec2<f32>) -> vec2<f32> {
    return fract(sin(vec2<f32>(dot(p, vec2<f32>(127.1, 311.7)), dot(p, vec2<f32>(269.5, 183.3)))) * 43758.547);
}

fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(hash(i), hash(i + vec2<f32>(1.0, 0.0)), u.x),
        mix(hash(i + vec2<f32>(0.0, 1.0)), hash(i + vec2<f32>(1.0, 1.0)), u.x),
        u.y,
    );
}

// Large-scale variations, never repeated, like a painted background
fn blotches(p: vec2<f32>) -> f32 {
    return noise(p) * 0.57 + noise(p * 2.13 + 17.0) * 0.29 + noise(p * 4.37 + 41.0) * 0.14;
}

// --- Drawn patterns ---------------------------------------------------------------------------------------
// Everything is computed from the world position, and every block, cobble or tile picks its own shape and
// shade at random: nothing repeats. Joints are dark strokes, as if inked.

// A stroke of width `w` (metres) where `d` (distance to the edge) is small, softened by one pixel
fn stroke(d: f32, w: f32, uv: vec2<f32>) -> f32 {
    let px = length(fwidth(uv));
    return 1.0 - smoothstep(w, w + px, d);
}

// A surface frame: u horizontal along the face, v upwards (or along the slope)
fn surface_uv(p: vec3<f32>, n: vec3<f32>) -> vec2<f32> {
    if abs(n.y) > 0.97 {
        return p.xz;
    }
    let t = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), n));
    let b = cross(n, t);
    return vec2<f32>(dot(p, t), dot(p, b));
}

// Courses of blocks of varied lengths: (joint stroke, block shade)
fn blocks(uv: vec2<f32>, h: f32, len: f32, joint: f32) -> vec2<f32> {
    let course = floor(uv.y / h);
    let w = len * (0.7 + 0.6 * hash(vec2<f32>(course, 1.3)));
    let x = (uv.x + hash(vec2<f32>(course, 7.1)) * w) / w;
    let fx = fract(x) * w;
    let fy = fract(uv.y / h) * h;
    let d = min(min(fx, w - fx), min(fy, h - fy));
    return vec2<f32>(stroke(d, joint, uv), hash(vec2<f32>(floor(x), course)));
}

// Irregular cobbles (Voronoi cells): (joint stroke, cobble shade)
fn cobbles(p: vec2<f32>, size: f32, joint: f32) -> vec2<f32> {
    let q = p / size;
    let n = floor(q);
    let f = fract(q);
    var d1 = 8.0;
    var d2 = 8.0;
    var id = vec2<f32>(0.0);
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            let g = vec2<f32>(f32(i), f32(j));
            let r = g + 0.15 + 0.7 * hash2(n + g) - f;
            let d = dot(r, r);
            if d < d1 {
                d2 = d1;
                d1 = d;
                id = n + g;
            } else if d < d2 {
                d2 = d;
            }
        }
    }
    let edge = (sqrt(d2) - sqrt(d1)) * 0.5 * size;
    return vec2<f32>(stroke(edge, joint, p), hash(id));
}

// Applies a pattern: joints darken, each element has its own shade
fn draw_pattern(albedo: vec3<f32>, p: vec3<f32>, n: vec3<f32>, pattern: u32) -> vec3<f32> {
    let uv = surface_uv(p, n);
    var c = albedo;
    if pattern == 1u {
        let b = blocks(uv, 0.5, 1.1, 0.018);
        c = c * (0.9 + 0.16 * b.y) * (1.0 - 0.28 * b.x);
    } else if pattern == 2u {
        // Plaster: faint rain streaks
        let streak = noise(vec2<f32>(uv.x * 3.0, uv.y * 0.35));
        c = c * (0.92 + 0.1 * streak);
    } else if pattern == 3u {
        // Wood grain
        let grain = noise(vec2<f32>(uv.x * 0.8, uv.y * 14.0)) * noise(vec2<f32>(uv.y * 0.8, uv.x * 14.0));
        c = c * (0.85 + 0.35 * grain);
    } else if pattern == 4u || pattern == 5u {
        // Slates and tiles: staggered courses along the slope
        let h = select(0.32, 0.26, pattern == 5u);
        let b = blocks(vec2<f32>(uv.x, -uv.y), h, select(0.45, 0.3, pattern == 5u), 0.02);
        c = c * (0.82 + 0.3 * b.y) * (1.0 - 0.5 * b.x);
    } else if pattern == 6u {
        let b = cobbles(p.xz, 0.28, 0.018);
        c = c * (0.86 + 0.24 * b.y) * (1.0 - 0.35 * b.x);
    } else if pattern == 7u {
        let b = cobbles(p.xz, 0.5, 0.02);
        c = c * (0.86 + 0.22 * b.y) * (1.0 - 0.35 * b.x);
    }
    return c;
}

fn band(i: f32, threshold: f32, w: f32) -> f32 {
    return smoothstep(threshold - w, threshold + w, i);
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);

    let p = in.world_position.xyz;
    var albedo = pbr_input.material.base_color.rgb * mix(0.86, 1.08, blotches(p.xz * 0.04 + vec2<f32>(p.y * 0.05)));
    // Patterns cost per pixel and vanish in the distance: past 70 m they fade out, past 90 m they are skipped
    let distance = length(p - view.world_position);
    if distance < 90.0 && toon.pattern != 0u {
        let drawn = draw_pattern(albedo, p, normalize(in.world_normal), toon.pattern);
        albedo = mix(drawn, albedo, smoothstep(70.0, 90.0, distance));
    }
    pbr_input.material.base_color = vec4<f32>(albedo, pbr_input.material.base_color.a);
    pbr_input.material.base_color = alpha_discard(
        pbr_input.material.flags,
        pbr_input.material.alpha_cutoff,
        pbr_input.material.base_color,
    );

    var out: FragmentOutput;
@if(PREPASS_PIPELINE) {
    out = deferred_output(in, pbr_input);
} @else {
    var colour = apply_pbr_lighting(pbr_input);
    if dot(pbr_input.material.emissive.rgb, vec3<f32>(1.0)) <= 0.0 {
        let lighting = colour.rgb / max(albedo, vec3<f32>(0.02));
        let i = dot(lighting, vec3<f32>(0.2126, 0.7152, 0.0722)) / toon.full_sun;
        let w = 0.02;
        var level = 0.045;
        level = mix(level, 0.13, band(i, 0.03, w * 0.5));
        level = mix(level, 0.36, band(i, 0.14, w));
        level = mix(level, 0.7, band(i, 1.4, w * 4.0));
        let lit = band(i, 0.14, w);
        let tint = mix(vec3<f32>(0.82, 0.86, 1.12), vec3<f32>(1.12, 0.96, 0.82), lit);
        colour = vec4<f32>(albedo * tint * level * toon.full_sun, colour.a);
    }
    out.color = main_pass_post_lighting_processing(pbr_input, colour);
}
    return out;
}
