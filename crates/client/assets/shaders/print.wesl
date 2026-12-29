// The world's picture as a lithograph (see print.rs): polished floors mirror what stands over them, corners
// darken, then every zone prints it with its own inks, in bands of light with a grain between them, and a dark
// line around things. The picture's alpha says how far each pixel is (see retro.wesl).

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

struct Print {
    clip_from_world: mat4x4<f32>,
    // The eye (and how far things have lines), and the rays through the picture's middle, right and top edges.
    eye: vec4<f32>,
    forward: vec4<f32>,
    right: vec4<f32>,
    up: vec4<f32>,
    // The zone's inks: for the dark, the middle and the light, and how much each covers the colours (alpha).
    dark_ink: vec4<f32>,
    middle_ink: vec4<f32>,
    light_ink: vec4<f32>,
    // Exposure, contrast, saturation, how strong the bands are.
    tone: vec4<f32>,
    // How strong the lines, the grain, the corners' shade and the mirrors are.
    marks: vec4<f32>,
}

@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var picture_sampler: sampler;
@group(0) @binding(2) var<uniform> print: Print;

const SKY: f32 = 4000.0;
const LUMA: vec3<f32> = vec3<f32>(0.2126, 0.7152, 0.0722);

fn texel_at(at: vec2<i32>) -> vec4<f32> {
    let size = vec2<i32>(textureDimensions(picture));
    return textureLoad(picture, clamp(at, vec2<i32>(0), size - 1), 0);
}

fn far(alpha: f32) -> f32 {
    return select(16.0 * sqrt(abs(alpha)), SKY, abs(abs(alpha) - 1.0) < 5e-4);
}

fn ray_at(uv: vec2<f32>) -> vec3<f32> {
    let ndc = uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0);
    return normalize(print.forward.xyz + print.right.xyz * ndc.x + print.up.xyz * ndc.y);
}

fn place(at: vec2<i32>) -> vec3<f32> {
    let uv = (vec2<f32>(at) + 0.5) / vec2<f32>(textureDimensions(picture));
    return print.eye.xyz + ray_at(uv) * far(texel_at(at).a);
}

// What a polished floor mirrors at `p`: the picture where the mirrored ray meets what is drawn.
fn mirrored(p: vec3<f32>, ray: vec3<f32>, jitter: f32) -> vec4<f32> {
    let way = reflect(ray, vec3<f32>(0.0, 1.0, 0.0));
    var step = 0.18;
    var gone = step * (0.4 + jitter);
    for (var i = 0; i < 28; i++) {
        let at = p + way * gone;
        let clip = print.clip_from_world * vec4<f32>(at, 1.0);
        if clip.w <= 0.0 {
            break;
        }
        let uv = clip.xy / clip.w * vec2<f32>(0.5, -0.5) + 0.5;
        if any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) {
            break;
        }
        let texel = textureSampleLevel(picture, picture_sampler, uv, 0.0);
        let behind = length(at - print.eye.xyz) - far(texel.a);
        if behind > 0.0 && behind < step * 2.5 + 0.2 {
            let edge = min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y));
            return vec4<f32>(texel.rgb, smoothstep(0.0, 0.08, edge));
        }
        gone += step;
        step *= 1.16;
    }
    return vec4<f32>(0.0);
}

// Bayer's 8x8 matrix, from 0 to 1, without a table.
fn bayer(at: vec2<u32>) -> f32 {
    var value = 0u;
    var x = at.x ^ at.y;
    var y = at.y;
    for (var bit = 0u; bit < 3u; bit++) {
        value = (value << 2u) | (((x >> bit) & 1u) << 1u) | ((y >> bit) & 1u);
    }
    return (f32(value) + 0.5) / 64.0;
}

// A film's curve: a toe, a shoulder, never burnt flat.
fn film(c: vec3<f32>) -> vec3<f32> {
    return clamp((c * (2.51 * c + 0.03)) / (c * (2.43 * c + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let at = vec2<i32>(in.position.xy);
    let here = texel_at(at);
    let distance = far(here.a);
    let ray = ray_at(in.uv);
    let p = print.eye.xyz + ray * distance;
    let grain = bayer(vec2<u32>(at));
    var c = max(here.rgb, vec3<f32>(0.0));

    if here.a < 0.0 && distance < 80.0 && print.marks.w > 0.0 {
        let grazing = 0.12 + 0.88 * pow(1.0 - clamp(-ray.y, 0.0, 1.0), 4.0);
        let seen = mirrored(p, ray, grain);
        c += seen.rgb * (seen.a * grazing * print.marks.w * clamp(1.6 - distance / 50.0, 0.0, 1.0));
    }

    // Lines: over a flat face, one over the depth is even across the picture; where it bends, something ends.
    let deep = distance * dot(ray, normalize(print.forward.xyz));
    var bend = 0.0;
    var open = 1.0;
    if distance < SKY {
        let flatness = 1.0 / deep;
        for (var i = 0; i < 2; i++) {
            let way = select(vec2<i32>(1, 0), vec2<i32>(0, 1), i == 1);
            let size = vec2<f32>(textureDimensions(picture));
            let a = far(texel_at(at + way).a) * dot(ray_at(in.uv + vec2<f32>(way) / size), normalize(print.forward.xyz));
            let b = far(texel_at(at - way).a) * dot(ray_at(in.uv - vec2<f32>(way) / size), normalize(print.forward.xyz));
            // Only what stands in front is inked, just inside its edge.
            bend = max(bend, (2.0 * flatness - 1.0 / a - 1.0 / b) / flatness);
        }
        // Corners: how much of what is around stands over the face here.
        // Three pixels apart: nearer, the sixteen bits of the distance would show as rings.
        let right = place(at + vec2<i32>(3, 0)) - p;
        let left = p - place(at - vec2<i32>(3, 0));
        let below = place(at + vec2<i32>(0, 3)) - p;
        let above = p - place(at - vec2<i32>(0, 3));
        let dx = select(left, right, dot(right, right) < dot(left, left));
        let dy = select(above, below, dot(below, below) < dot(above, above));
        let normal = normalize(cross(dy, dx));
        let wide = clamp(0.55 * f32(textureDimensions(picture).y) / deep, 3.0, 60.0);
        var shut = 0.0;
        for (var i = 0; i < 10; i++) {
            let turn = (f32(i) + grain) * 2.399963;
            let radius = wide * sqrt((f32(i) + 0.5) / 10.0);
            let near = place(at + vec2<i32>(vec2<f32>(cos(turn), sin(turn)) * radius)) - p;
            let d2 = dot(near, near);
            shut += max(dot(near, normal) / sqrt(d2 + 1e-4) - 0.12, 0.0) / (1.0 + d2 * 2.5);
        }
        open = clamp(1.0 - shut * 0.24 * print.marks.z, 0.0, 1.0);
    }
    c *= mix(1.0, open, clamp(1.4 - distance / 40.0, 0.0, 1.0));

    // The tones, then the inks: the dark, the middle and the light of the picture each lean to the zone's.
    c = film(c * print.tone.x);
    c = pow(c, vec3<f32>(1.0 / 2.2));
    c = clamp(mix(vec3<f32>(0.42), c, print.tone.y), vec3<f32>(0.0), vec3<f32>(1.0));
    let luma = dot(c, LUMA);
    c = max(mix(vec3<f32>(luma), c, print.tone.z), vec3<f32>(0.0));
    let to_middle = smoothstep(0.0, 0.42, luma);
    let to_light = smoothstep(0.38, 0.95, luma);
    let ink = mix(mix(print.dark_ink, print.middle_ink, to_middle), print.light_ink, to_light);
    // An ink as light as what it prints.
    let printed = ink.rgb * (luma / max(dot(ink.rgb, LUMA), 0.02));
    c = mix(c, min(printed, vec3<f32>(1.0)), ink.a);
    // The dark is never black: it is the zone's darkest ink.
    c = max(c, print.dark_ink.rgb * 0.16 * (1.0 - to_middle));

    // The bands of a print, a grain between two of them.
    if print.tone.w > 0.0 {
        let bands = 9.0;
        let value = max(max(c.r, max(c.g, c.b)), 1e-3);
        let step = floor(value * bands + 0.5 + (grain - 0.5) * print.marks.y) / bands;
        c *= mix(1.0, step / value, print.tone.w);
    }
    let line = smoothstep(0.035, 0.12, bend) * clamp(1.2 - distance / print.eye.w, 0.0, 1.0) * print.marks.x;
    c = mix(c, print.dark_ink.rgb * 0.1, line);
    return vec4<f32>(pow(clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(2.2)), 1.0);
}
