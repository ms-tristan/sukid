// Ink outline by inverted hull: the mesh is drawn a second time with its front faces culled, every vertex
// pushed outwards along its normal by a constant number of screen pixels. Only the rim of that shell shows
// around the model.

import bevy_pbr::render::{
    forward_io::{Vertex, VertexOutput, decompress_vertex},
    mesh_functions,
    skinning,
    view_transformations::position_world_to_clip,
    mesh_view_bindings::view,
};

struct Hull {
    colour: vec4<f32>,
    width: f32,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> hull: Hull;

@vertex
fn vertex(v: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let u = decompress_vertex(v, v.instance_index);
@if(SKINNED)
    let world_from_local = skinning::skin_model(u.joint_indices, u.joint_weights, v.instance_index);
@else
    let world_from_local = mesh_functions::get_world_from_local(v.instance_index);
@if(SKINNED)
    let normal = skinning::skin_normals(world_from_local, u.normal);
@else
    let normal = mesh_functions::mesh_normal_local_to_world(u.normal, v.instance_index);

    let world_position = mesh_functions::mesh_position_local_to_world(world_from_local, vec4<f32>(u.position, 1.0));
    var clip = position_world_to_clip(world_position.xyz);
    let clip_normal = view.clip_from_world * vec4<f32>(normalize(normal), 0.0);
    let half_viewport = view.viewport.zw * 0.5;
    let pixels = clip_normal.xy * half_viewport;
    if length(pixels) > 1e-6 {
        let offset = normalize(pixels) * hull.width / half_viewport;
        clip = vec4<f32>(clip.xy + offset * clip.w, clip.zw);
    }
    out.position = clip;
    return out;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    return hull.colour;
}
