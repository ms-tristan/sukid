// The pictures put on screen like a PS2 on a TV (see screen.rs): the world through the colour filter, the
// interface over it, stretched smoothly, optionally through a composite video signal. In game, the world loses its
// colors when the player dies, flushes red when it's hurt, and is black while its eyes are shut.

import bevy_ui_render::ui_vertex_output::UiVertexOutput;

struct Screen {
    colour_filter: vec4<f32>,
    source_size: vec2<f32>,
    composite: u32,
    show_world: u32,
    death: f32,
    hurt: f32,
    dark: f32,
    // How painted the world is, underground.
    painted: f32,
}

@group(1) @binding(0) var<uniform> screen: Screen;
@group(1) @binding(1) var world_picture: texture_2d<f32>;
@group(1) @binding(2) var world_sampler: sampler;
@group(1) @binding(3) var interface_picture: texture_2d<f32>;
@group(1) @binding(4) var interface_sampler: sampler;

// The console worked on gamma-encoded values: the filter and the signal apply to them.
fn encode(c: vec3<f32>) -> vec3<f32> {
    return pow(max(c, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.2));
}

fn decode(c: vec3<f32>) -> vec3<f32> {
    return pow(max(c, vec3<f32>(0.0)), vec3<f32>(2.2));
}

// The colours of an illustration, underground: more contrast and more colour, a violet blue in the shade against amber
// in the light, and the corners closing in. All of it multiplies: what is black stays black.
fn graded(c: vec3<f32>, uv: vec2<f32>) -> vec3<f32> {
    let tone = dot(c, vec3<f32>(0.299, 0.587, 0.114));
    let vivid = max(mix(vec3<f32>(tone), c, 1.35), vec3<f32>(0.0));
    let split = mix(vec3<f32>(0.90, 0.88, 1.28), vec3<f32>(1.14, 1.02, 0.84), smoothstep(0.12, 0.6, tone));
    let contrast = mix(1.05, 1.25, smoothstep(0.05, 0.5, tone));
    let corner = length((uv - vec2<f32>(0.5)) * vec2<f32>(1.0, 0.85));
    return vivid * split * contrast * (1.0 - 0.45 * smoothstep(0.35, 0.75, corner));
}

// The frame at `uv`, `dx` picture pixels sideways, gamma-encoded: the filtered world under the interface.
fn frame(uv: vec2<f32>, dx: f32) -> vec3<f32> {
    let at = uv + vec2<f32>(dx / screen.source_size.x, 0.0);
    var world = vec3<f32>(0.0);
    if screen.show_world != 0u {
        let c = encode(textureSample(world_picture, world_sampler, at).rgb);
        var filtered = c + c * screen.colour_filter.rgb * screen.colour_filter.a;
        filtered = mix(filtered, graded(filtered, uv), screen.painted);
        // Death: a washed-out, dimmed sepia, as the console's games faded to their game over.
        let grey = dot(filtered, vec3<f32>(0.299, 0.587, 0.114));
        let sepia = grey * vec3<f32>(1.0, 0.86, 0.72) * 0.7;
        filtered = mix(filtered, sepia, screen.death);
        // Hurt: red at the edges first, as if the eyes went red.
        let edge = clamp(length(uv - vec2<f32>(0.5)) * 1.6, 0.0, 1.0);
        filtered = mix(filtered, vec3<f32>(0.75, 0.05, 0.03), screen.hurt * (0.25 + 0.5 * edge));
        // Eyes shut: black.
        filtered *= 1.0 - screen.dark;
        world = decode(filtered);
    }
    // The interface was drawn over a transparent picture: its colors are premultiplied.
    let overlay = textureSample(interface_picture, interface_sampler, at);
    return encode(overlay.rgb + world * (1.0 - overlay.a));
}

const TO_YIQ = mat3x3<f32>(
    vec3<f32>(0.299, 0.596, 0.211),
    vec3<f32>(0.587, -0.274, -0.523),
    vec3<f32>(0.114, -0.322, 0.312),
);
const FROM_YIQ = mat3x3<f32>(
    vec3<f32>(1.0, 1.0, 1.0),
    vec3<f32>(0.956, -0.272, -1.106),
    vec3<f32>(0.621, -0.647, 1.703),
);

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    var c = frame(in.uv, 0.0);
    if screen.composite != 0u {
        // The brightness is a little soft; the colors bleed wider, sideways, as in a composite signal.
        let left = frame(in.uv, -0.75);
        let right = frame(in.uv, 0.75);
        let luma = (left + 2.0 * c + right) * 0.25;
        let chroma = (frame(in.uv, -2.5) + left + c + right + frame(in.uv, 2.5)) * 0.2;
        let yiq = vec3<f32>((TO_YIQ * luma).x, (TO_YIQ * chroma).yz);
        c = FROM_YIQ * yiq;
        // Faint interlaced lines: every other line of the picture is a little darker.
        let line = floor(in.uv.y * screen.source_size.y);
        c *= 1.0 - 0.035 * (line - 2.0 * floor(line * 0.5));
    }
    return vec4<f32>(decode(clamp(c, vec3<f32>(0.0), vec3<f32>(1.0))), 1.0);
}
