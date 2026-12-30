import bevy_pbr::render::mesh_view_bindings::view;
import bevy_pbr::render::mesh_functions::{get_world_from_local, mesh_position_local_to_world};
import bevy_pbr::render::forward_io::{Vertex, decompress_vertex};
import bevy_pbr::render::view_transformations::position_world_to_clip;
import super::sky_color::{SkyColors, sky_gradient};
import super::waves::{WaveSettings, SEA_BED, FOAM_COLOR, wave_surface, ground_height, shore_foam};

const RIPPLE_SIZE = 10.0;
const RIPPLE_DIRECTION_1 = vec2<f32>(2.0, 0.0);
const RIPPLE_DIRECTION_2 = vec2<f32>(0.0, 1.0);
const RIPPLE_SPEED = 0.025;
const RIPPLE_STRENGTH = 0.35;
const RIPPLE_DISTANCE = 150.0;

// How fast the water hides the sand, per meter of depth.
const SAND_FADE = 0.9;

struct WaterSettings {
    deep_color: vec4<f32>,
    shallow_color: vec4<f32>,
    // Color of the water above the sand near the shore.
    lagoon_color: vec4<f32>,
    // Color of the sand under the water.
    sand_color: vec4<f32>,
    // Distances from the camera at which the haze starts and ends.
    haze: vec4<f32>,
}

@group(3) @binding(0) var<uniform> settings: WaterSettings;
@group(3) @binding(1) var<uniform> sky: SkyColors;
@group(3) @binding(2) var ripple_texture: texture_2d<f32>;
@group(3) @binding(3) var ripple_sampler: sampler;
@group(3) @binding(4) var<uniform> waves: WaveSettings;
@group(3) @binding(5) var sea_bed_texture: texture_2d<f32>;
@group(3) @binding(6) var sea_bed_sampler: sampler;

struct WaterVertex {
    @builtin(position) position: vec4<f32>,
    @location(0) world_position: vec3<f32>,
    // Position of the water before the waves move it.
    @location(1) rest: vec2<f32>,
}

@vertex
fn vertex(in: Vertex) -> WaterVertex {
    let local = decompress_vertex(in, in.instance_index).position;
    let world_from_local = get_world_from_local(in.instance_index);
    let rest = mesh_position_local_to_world(world_from_local, vec4<f32>(local, 1.0)).xyz;
    var out: WaterVertex;
    let ground = ground_height(waves, sea_bed_texture, sea_bed_sampler, rest.xz);
    out.world_position = rest + wave_surface(waves, rest.xz, waves.view.w, ground, 0.0).offset;
    out.rest = rest.xz;
    out.position = position_world_to_clip(out.world_position);
    return out;
}

fn ripples(point: vec2<f32>) -> vec2<f32> {
    let shift = waves.view.w * RIPPLE_SPEED;
    let uv = point / RIPPLE_SIZE;
    let first = textureSampleLevel(ripple_texture, ripple_sampler,
        uv + RIPPLE_DIRECTION_1 * shift, 0.0).xy;
    let second = textureSampleLevel(ripple_texture, ripple_sampler,
        uv + RIPPLE_DIRECTION_2 * shift, 0.0).xy;
    return first + second - 1.0;
}

@fragment
fn fragment(in: WaterVertex) -> @location(0) vec4<f32> {
    let to_camera = view.world_position - in.world_position;
    let camera_distance = length(to_camera);
    let V = to_camera / camera_distance;

    // Ripples fade with distance, because they would flicker there.
    let ripple = ripples(in.rest) * RIPPLE_STRENGTH * exp(-camera_distance / RIPPLE_DISTANCE);
    let rest_ground = ground_height(waves, sea_bed_texture, sea_bed_sampler, in.rest);
    let N = normalize(wave_surface(waves, in.rest, waves.view.w, rest_ground, camera_distance).normal + vec3<f32>(ripple.x, 0.0, ripple.y));

    var R = reflect(-V, N);
    R.y = abs(R.y);
    let facing = clamp(dot(N, V), 0.0, 1.0);
    let fresnel = 0.02 + 0.98 * pow(1.0 - facing, 5.0);

    // Crests let more light through than troughs.
    let crest = clamp(in.world_position.y * 0.25 + 0.5, 0.0, 1.0);
    var body = mix(settings.deep_color.rgb, settings.shallow_color.rgb, crest);

    // The water is opaque, so it shows the sand under it with its own color.
    let ground = ground_height(waves, sea_bed_texture, sea_bed_sampler, in.world_position.xz);
    let depth = max(in.world_position.y - ground, 0.0);
    let shallow = smoothstep(0.0, 1.0, (ground - SEA_BED) / -SEA_BED);
    body = mix(body, settings.lagoon_color.rgb, 0.85 * shallow);
    body = mix(body, settings.sand_color.rgb, shallow * exp(-depth * SAND_FADE));
    let sun_direction = sky.sun_direction.xyz;
    let glitter = sky.sun.rgb * pow(clamp(dot(R, sun_direction), 0.0, 1.0), 400.0) * 2.0;

    var color = mix(body, sky_gradient(sky, R), fresnel) + glitter;

    let foam = shallow * shore_foam(in.world_position.xz, depth, waves.view.w, camera_distance);
    color = mix(color, FOAM_COLOR, foam);

    // The water blends into the sky at the horizon.
    let haze = smoothstep(settings.haze.x, settings.haze.y, camera_distance);
    color = mix(color, sky.horizon.rgb, haze);
    return vec4<f32>(color, 1.0);
}
