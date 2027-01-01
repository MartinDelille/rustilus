import bevy_pbr::render::mesh_view_bindings::view;
import bevy_pbr::render::mesh_functions::{get_world_from_local, mesh_position_local_to_world};
import bevy_pbr::render::forward_io::{Vertex, decompress_vertex};
import bevy_pbr::render::view_transformations::position_world_to_clip;
import super::sky_color::{SkyColors, sky_gradient, sun_disc};
import super::waves::{WaveSettings, SEA_BED, FOAM_COLOR, WAVE_COUNT, wave_offset, wave_normal, ground_height, shore_foam, foam_pattern, smooth_noise};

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
// The ripples are too weak to see from this distance.
const LAST_RIPPLES = 6.0 * RIPPLE_DISTANCE;

// Color of the foam on the dark side of a crest.
const CREST_SHADOW = vec3<f32>(0.55, 0.72, 0.82);

// How fast the water hides the sand, per meter of depth.
const SAND_FADE = 0.9;

// How much the water bends the light.
const REFRACTION = 1.33;
// Brightness of the foam that hides the sun from a camera under water.
const FOAM_FROM_BELOW = 0.75;

// Same value as `POINTS` in `wake.rs`.
const WAKE_POINTS = 32;

struct WakeSettings {
    // For each point, from the stern to the oldest: x, z, half width, foam.
    points: array<vec4<f32>, WAKE_POINTS>,
    // Center of the hull at the water (x, z), direction of the bow (x, z).
    boat: vec4<f32>,
    // Half length and half width of the hull at the water, foam at the hull.
    hull: vec4<f32>,
    // Lowest (x, z) and highest (x, z) position of the foam.
    bounds: vec4<f32>,
}

struct WaterSettings {
    deep_color: vec4<f32>,
    shallow_color: vec4<f32>,
    // Color of the water above the sand near the shore.
    lagoon_color: vec4<f32>,
    // Color of the sand under the water.
    sand_color: vec4<f32>,
    // Distances from the camera at which the haze starts and ends.
    haze: vec4<f32>,
    haze_color: vec4<f32>,
}

@group(3) @binding(0) var<uniform> settings: WaterSettings;
@group(3) @binding(1) var<uniform> sky: SkyColors;
@group(3) @binding(2) var ripple_texture: texture_2d<f32>;
@group(3) @binding(3) var ripple_sampler: sampler;
@group(3) @binding(4) var<uniform> waves: WaveSettings;
@group(3) @binding(5) var sea_bed_texture: texture_2d<f32>;
@group(3) @binding(6) var sea_bed_sampler: sampler;
@group(3) @binding(7) var<uniform> wake: WakeSettings;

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
    out.world_position = rest + wave_offset(waves, rest.xz, waves.view.w, ground, WAVE_COUNT);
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

// Amount of foam next to the hull, from 0 to 1. The boat pushes the water away
// from the bow, so the foam becomes wider toward the stern.
fn hull_foam(point: vec2<f32>) -> f32 {
    let bow = wake.boat.zw;
    let from_center = point - wake.boat.xy;
    let along = dot(from_center, bow);
    let side = abs(dot(from_center, vec2<f32>(-bow.y, bow.x)));
    // From the stern (0) to the bow (1), like `hull_mesh` in `model.rs`.
    let t = clamp(0.5 + 0.5 * along / wake.hull.x, 0.0, 1.0);
    let hull_side = wake.hull.y * (1.0 - t * t * t) * min(0.75 + 0.5 * t, 1.0);
    let gap = length(max(vec2<f32>(side - hull_side, abs(along) - wake.hull.x), vec2<f32>(0.0)));
    let speed = wake.hull.z;
    let width = 0.2 + speed * (0.35 + 0.9 * (1.0 - t));
    return mix(0.45, 1.0, speed) * (1.0 - smoothstep(0.2, 1.0, gap / width));
}

// Amount of foam on the trail behind the boat, from 0 to 1.
fn trail_foam(point: vec2<f32>) -> f32 {
    var foam = 0.0;
    for (var i = 1; i < WAKE_POINTS; i++) {
        let start = wake.points[i - 1];
        let segment = wake.points[i] - start;
        let along = dot(point - start.xy, segment.xy) / max(dot(segment.xy, segment.xy), 1e-4);
        let nearest = start + segment * clamp(along, 0.0, 1.0);
        let spread = distance(point, nearest.xy) / nearest.z;
        foam = max(foam, nearest.w * (1.0 - smoothstep(0.4, 1.0, spread)));
    }
    return foam;
}

// Foam on the crests of a high sea, from 0 to 1. Lines of foam slide down the
// back and the front of the wave.
fn crest_foam(height: f32, rest: vec2<f32>, camera_distance: f32) -> f32 {
    let level = height / waves.sea.z;
    if waves.storm.y <= 0.0 || level < 0.1 {
        return 0.0;
    }
    // Large bubbles, as in a drawing.
    let detail = 1.0 - smoothstep(150.0, 500.0, camera_distance);
    let pattern = mix(0.5, foam_pattern(rest / 5.0, waves.view.w), detail);
    // Some holes stay in the foam, also at the top.
    let cover = 0.55 * waves.storm.y * smoothstep(0.1, 0.7, level);
    return smoothstep(0.95 - cover, 1.05 - cover, pattern);
}

// Foam of the boat at `point` (x, z). The bubbles move with the water that rests
// at `rest`.
fn boat_foam(point: vec2<f32>, rest: vec2<f32>, camera_distance: f32) -> f32 {
    if any(point < wake.bounds.xy) || any(point > wake.bounds.zw) {
        return 0.0;
    }
    let amount = max(hull_foam(point), trail_foam(point));
    if amount <= 0.0 {
        return 0.0;
    }
    let detail = 1.0 - smoothstep(40.0, 150.0, camera_distance);
    let pattern = mix(0.5, foam_pattern(rest, waves.view.w), detail);
    return smoothstep(0.88 - amount, 1.12 - amount, pattern) * smoothstep(0.0, 0.2, amount);
}

// Color of the surface for a camera under water. Overhead, the sky is visible
// through the water. Farther away, the surface reflects the deep water.
fn color_from_below(V: vec3<f32>, N: vec3<f32>) -> vec3<f32> {
    // Zero when all the light is reflected.
    let to_sky = refract(-V, -N, REFRACTION);
    let reflected = pow(1.0 - clamp(dot(to_sky, N), 0.0, 1.0), 5.0);
    let light = sky_gradient(sky, to_sky) + sun_disc(sky, to_sky);
    return mix(light * mix(settings.shallow_color.rgb, vec3<f32>(1.0), 0.6), settings.deep_color.rgb, reflected);
}

@fragment
fn fragment(in: WaterVertex, @builtin(front_facing) is_from_above: bool) -> @location(0) vec4<f32> {
    let to_camera = view.world_position - in.world_position;
    let camera_distance = length(to_camera);
    let V = to_camera / camera_distance;

    // The water blends into the sky at the horizon, or into the water around the
    // camera.
    let haze = smoothstep(settings.haze.x, settings.haze.y, camera_distance);
    if haze >= 1.0 {
        return vec4<f32>(settings.haze_color.rgb, 1.0);
    }

    // Ripples fade with distance, because they would flicker there.
    var ripple = vec2<f32>(0.0);
    if camera_distance < LAST_RIPPLES {
        ripple = ripples(in.rest) * gusts(in.rest) * RIPPLE_STRENGTH * exp(-camera_distance / RIPPLE_DISTANCE);
    }
    let rest_ground = ground_height(waves, sea_bed_texture, sea_bed_sampler, in.rest);
    let N = normalize(wave_normal(waves, in.rest, waves.view.w, rest_ground, camera_distance) + vec3<f32>(ripple.x, 0.0, ripple.y));

    if !is_from_above {
        let foam = max(
            boat_foam(in.world_position.xz, in.rest, camera_distance),
            crest_foam(in.world_position.y, in.rest, camera_distance),
        );
        let color = mix(color_from_below(V, N), FOAM_COLOR * FOAM_FROM_BELOW, foam);
        return vec4<f32>(mix(color, settings.haze_color.rgb, haze), 1.0);
    }

    var R = reflect(-V, N);
    R.y = abs(R.y);
    let facing = clamp(dot(N, V), 0.0, 1.0);
    let fresnel = 0.02 + 0.98 * pow(1.0 - facing, 5.0);

    // Crests let more light through than troughs.
    let crest = clamp(in.world_position.y * min(0.25, 0.5 / waves.sea.z) + 0.5, 0.0, 1.0);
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

    let foam = max(
        shallow * shore_foam(in.world_position.xz, depth, waves.view.w, camera_distance),
        boat_foam(in.world_position.xz, in.rest, camera_distance),
    );
    // Without shadows, a crest that is close to the camera is a white surface.
    let light = clamp(dot(N, sun_direction), 0.0, 1.0);
    let crest_color = FOAM_COLOR * mix(CREST_SHADOW, vec3<f32>(1.0), smoothstep(0.0, 0.5, light));
    color = mix(color, crest_color, crest_foam(in.world_position.y, in.rest, camera_distance));
    color = mix(color, FOAM_COLOR, foam);

    color = mix(color, settings.haze_color.rgb, haze);
    return vec4<f32>(color, 1.0);
}
