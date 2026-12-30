import bevy_pbr::render::mesh_view_bindings::view;
import bevy_pbr::render::mesh_functions::{get_world_from_local, mesh_position_local_to_world};
import bevy_pbr::render::forward_io::{Vertex, decompress_vertex};
import bevy_pbr::render::view_transformations::position_world_to_clip;
import super::sky_color::{SkyColors, sky_gradient};
import super::waves::{WaveSettings, SEA_BED, FOAM_COLOR, WAVE_COUNT, wave_surface, ground_height, shore_foam, smooth_noise};

// Two layers of ripples. Their sizes have no simple ratio and the second layer
// is rotated, so that the repeated texture is not visible.
const RIPPLE_SIZE_1 = 7.0;
const RIPPLE_SIZE_2 = 17.0;
// Cosine and sine of the rotation of the second layer.
const RIPPLE_ROTATION = vec2<f32>(0.8, 0.6);
// Movement of the layers, in meters per second.
const RIPPLE_VELOCITY_1 = vec2<f32>(0.5, 0.0);
const RIPPLE_VELOCITY_2 = vec2<f32>(0.0, 0.25);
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
    out.world_position = rest + wave_surface(waves, rest.xz, waves.view.w, ground, 0.0, WAVE_COUNT).offset;
    out.rest = rest.xz;
    out.position = position_world_to_clip(out.world_position);
    return out;
}

fn ripples(point: vec2<f32>) -> vec2<f32> {
    let time = waves.view.w;
    let turn = mat2x2<f32>(
        RIPPLE_ROTATION.x, RIPPLE_ROTATION.y,
        -RIPPLE_ROTATION.y, RIPPLE_ROTATION.x,
    );
    let first = textureSampleLevel(ripple_texture, ripple_sampler,
        (point + RIPPLE_VELOCITY_1 * time) / RIPPLE_SIZE_1, 0.0).xy;
    let second = textureSampleLevel(ripple_texture, ripple_sampler,
        (turn * point + RIPPLE_VELOCITY_2 * time) / RIPPLE_SIZE_2, 0.0).xy;
    // The product with the matrix on the right turns the slope back.
    return 2.0 * first - 1.0 + (2.0 * second - 1.0) * turn;
}

// Strength of the ripples: gusts make some areas rough and leave others smooth.
fn gusts(point: vec2<f32>) -> f32 {
    let drift = vec2<f32>(1.5, 1.0) * waves.view.w;
    let large = smooth_noise((point - drift) / 140.0);
    let small = smooth_noise((point - 1.6 * drift) / 50.0 + 17.0);
    return mix(0.4, 1.4, smoothstep(0.2, 0.8, 0.6 * large + 0.4 * small));
}

@fragment
fn fragment(in: WaterVertex) -> @location(0) vec4<f32> {
    let to_camera = view.world_position - in.world_position;
    let camera_distance = length(to_camera);
    let V = to_camera / camera_distance;

    // Ripples fade with distance, because they would flicker there.
    let ripple = ripples(in.rest) * gusts(in.rest) * RIPPLE_STRENGTH * exp(-camera_distance / RIPPLE_DISTANCE);
    let rest_ground = ground_height(waves, sea_bed_texture, sea_bed_sampler, in.rest);
    let N = normalize(wave_surface(waves, in.rest, waves.view.w, rest_ground, camera_distance, WAVE_COUNT).normal + vec3<f32>(ripple.x, 0.0, ripple.y));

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
