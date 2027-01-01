import bevy_pbr::render::mesh_view_bindings::{view, globals};
import bevy_pbr::render::forward_io::{Vertex, decompress_vertex};
import super::sky_color::{SkyColors, sky_gradient, sun_disc};

const CLOUD_DIRECTION_1 = vec2<f32>(1.0, 0.0);
const CLOUD_DIRECTION_2 = vec2<f32>(1.0, 2.0);
const CLOUD_SPEED = 0.005;
const CLOUD_SCALE = vec2<f32>(0.05, 0.15);
const CLOUD_DISTANCE = 0.04;

@group(3) @binding(0) var<uniform> colors: SkyColors;
@group(3) @binding(1) var cloud_texture: texture_2d<f32>;
@group(3) @binding(2) var cloud_sampler: sampler;
// Color of the water around the camera. w is 1 under water and 0 above.
@group(3) @binding(3) var<uniform> water: vec4<f32>;

struct SkyVertex {
    @builtin(position) position: vec4<f32>,
    @location(0) direction: vec3<f32>,
}

@vertex
fn vertex(in: Vertex) -> SkyVertex {
    let direction = decompress_vertex(in, in.instance_index).position;
    var out: SkyVertex;
    out.direction = direction;
    out.position = view.clip_from_world * vec4<f32>(view.world_position + direction * 10.0, 1.0);
    // Depth is reversed, so 0 is behind everything else.
    out.position.z = 0.0;
    return out;
}

@fragment
fn fragment(in: SkyVertex) -> @location(0) vec4<f32> {
    if water.w > 0.0 {
        return vec4<f32>(water.rgb, 1.0);
    }
    let direction = normalize(in.direction);
    let plane = direction.xz / max(direction.y, 0.001);
    let shift = globals.time * CLOUD_SPEED;
    let noise_1 = textureSampleLevel(cloud_texture, cloud_sampler,
        plane * CLOUD_SCALE.x + CLOUD_DIRECTION_1 * shift, 0.0).r;
    let noise_2 = textureSampleLevel(cloud_texture, cloud_sampler,
        plane * CLOUD_SCALE.y + CLOUD_DIRECTION_2 * shift, 0.0).r;
    // Clouds disappear near the horizon.
    let haze = smoothstep(0.0, 1.0, CLOUD_DISTANCE / max(direction.y, 0.001));
    let clouds = clamp(noise_1 - noise_2 - haze, 0.0, 1.0);

    let color = sky_gradient(colors, direction) + clouds + sun_disc(colors, direction);
    return vec4<f32>(color, 1.0);
}
