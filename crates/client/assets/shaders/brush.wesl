// The picture of the world gone over with a brush (see screen.rs), underground: an oriented Kuwahara filter. Around
// each pixel, four sectors are laid along the edge that crosses it, and it takes the colour of the most even one: the
// grain of the photographs melts into flat strokes that follow the shapes, whose edges stay sharp.

import bevy_ui_render::ui_vertex_output::UiVertexOutput;

struct Brush {
    source_size: vec2<f32>,
    // How much of it shows, from 0 to 1.
    strength: f32,
}

@group(1) @binding(0) var<uniform> brush: Brush;
@group(1) @binding(1) var world_picture: texture_2d<f32>;
@group(1) @binding(2) var world_sampler: sampler;

// How far a stroke reaches along the edges and across them, in pixels of the picture, in `REACH` steps each way.
const LENGTH: f32 = 4.5;
const WIDTH: f32 = 2.2;
const REACH: i32 = 3;
// How crisp the strokes are against one another.
const SHARPEN: f32 = 0.35;

// Compared as the eye does, not as light adds up: most of the tunnels is dark.
fn seen(uv: vec2<f32>) -> vec3<f32> {
    return sqrt(max(textureSampleLevel(world_picture, world_sampler, uv, 0.0).rgb, vec3<f32>(0.0)));
}

fn luma(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.299, 0.587, 0.114));
}

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let pixel = 1.0 / brush.source_size;
    let here = seen(in.uv);

    // Along the edge: across the way the brightness changes. Where it hardly does, a slanted hand.
    let wide = pixel * 1.5;
    let gradient = vec2<f32>(
        luma(seen(in.uv + vec2<f32>(wide.x, 0.0))) - luma(seen(in.uv - vec2<f32>(wide.x, 0.0))),
        luma(seen(in.uv + vec2<f32>(0.0, wide.y))) - luma(seen(in.uv - vec2<f32>(0.0, wide.y))),
    );
    let slant = vec2<f32>(0.8, -0.6);
    let steep = length(gradient);
    let edge = vec2<f32>(-gradient.y, gradient.x) / max(steep, 1e-4);
    let turned = edge * select(-1.0, 1.0, dot(edge, slant) >= 0.0);
    let along = normalize(mix(slant, turned, smoothstep(0.02, 0.08, steep)) + vec2<f32>(1e-4, 0.0));
    let across = vec2<f32>(-along.y, along.x);

    var all = vec3<f32>(0.0);
    var best = here;
    var evenest = 1e9;
    for (var sector = 0; sector < 4; sector++) {
        let side = vec2<f32>(select(-1.0, 1.0, (sector & 1) == 0), select(-1.0, 1.0, (sector & 2) == 0));
        var sum = vec3<f32>(0.0);
        var squares = vec3<f32>(0.0);
        for (var j = 0; j <= REACH; j++) {
            for (var i = 0; i <= REACH; i++) {
                let step = vec2<f32>(f32(i), f32(j)) / f32(REACH) * vec2<f32>(LENGTH, WIDTH) * side;
                let c = seen(in.uv + (along * step.x + across * step.y) * pixel);
                sum += c;
                squares += c * c;
            }
        }
        let count = f32((REACH + 1) * (REACH + 1));
        let mean = sum / count;
        let spread = dot(squares / count - mean * mean, vec3<f32>(1.0));
        all += mean * 0.25;
        if spread < evenest {
            evenest = spread;
            best = mean;
        }
    }
    var stroke = max(best + (best - all) * SHARPEN, vec3<f32>(0.0));
    // A lamp far off is a few pixels, which the brush would wipe away: lights are dabbed on top, untouched.
    stroke = mix(stroke, max(stroke, here), smoothstep(0.55, 0.8, luma(here)));
    let result = mix(here, stroke, brush.strength);
    return vec4<f32>(result * result, 1.0);
}
