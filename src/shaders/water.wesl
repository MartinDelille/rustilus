import bevy_pbr::render::mesh_view_bindings::view;
import bevy_pbr::render::mesh_functions::{get_world_from_local, mesh_position_local_to_world};
import bevy_pbr::render::forward_io::{Vertex, decompress_vertex};
import bevy_pbr::render::view_transformations::position_world_to_clip;
import super::sky_color::{SkyColors, sky_gradient};

const TAU = 6.283185307;
const GRAVITY = 9.81;

const RIPPLE_SIZE = 10.0;
const RIPPLE_DIRECTION_1 = vec2<f32>(2.0, 0.0);
const RIPPLE_DIRECTION_2 = vec2<f32>(0.0, 1.0);
const RIPPLE_SPEED = 0.025;
const RIPPLE_STRENGTH = 0.35;
const RIPPLE_DISTANCE = 150.0;

struct WaterSettings {
    // For each wave: direction x, direction z, steepness, wavelength.
    waves: array<vec4<f32>, 3>,
    deep_color: vec4<f32>,
    shallow_color: vec4<f32>,
    // Center of the waves (x, z), wave distance, time.
    view: vec4<f32>,
    // Distances from the camera at which the haze starts and ends.
    haze: vec4<f32>,
}

@group(3) @binding(0) var<uniform> settings: WaterSettings;
@group(3) @binding(1) var<uniform> sky: SkyColors;
@group(3) @binding(2) var ripple_texture: texture_2d<f32>;
@group(3) @binding(3) var ripple_sampler: sampler;

struct WaterVertex {
    @builtin(position) position: vec4<f32>,
    @location(0) world_position: vec3<f32>,
    // Position of the water before the waves move it.
    @location(1) rest: vec2<f32>,
}

struct Surface {
    offset: vec3<f32>,
    normal: vec3<f32>,
}

// Same formula as `waves.rs`. The normal comes from the derivatives.
//
// The normal ignores waves that are too small to see from `camera_distance`,
// because they would make a moire pattern.
fn surface(rest: vec2<f32>, camera_distance: f32) -> Surface {
    var offset = vec3<f32>(0.0);
    var tangent = vec3<f32>(1.0, 0.0, 0.0);
    var binormal = vec3<f32>(0.0, 0.0, 1.0);
    for (var i = 0; i < 3; i++) {
        let wave = settings.waves[i];
        let d = wave.xy;
        let steepness = wave.z;
        let k = TAU / wave.w;
        let phase = k * (dot(d, rest) - sqrt(GRAVITY / k) * settings.view.w);
        let s = steepness * sin(phase);
        let c = steepness * cos(phase);
        offset += vec3<f32>(d.x * c, s, d.y * c) / k;
        let visible = 1.0 - smoothstep(10.0, 40.0, camera_distance / wave.w);
        tangent += visible * vec3<f32>(-d.x * d.x * s, d.x * c, -d.x * d.y * s);
        binormal += visible * vec3<f32>(-d.x * d.y * s, d.y * c, -d.y * d.y * s);
    }
    // The waves are full near the boat and flat far away.
    let boat_distance = distance(rest, settings.view.xy);
    let strength = 1.0 - smoothstep(0.4, 1.0, boat_distance / settings.view.z);
    var out: Surface;
    out.offset = offset * strength;
    out.normal = normalize(mix(vec3<f32>(0.0, 1.0, 0.0), cross(binormal, tangent), strength));
    return out;
}

@vertex
fn vertex(in: Vertex) -> WaterVertex {
    let local = decompress_vertex(in, in.instance_index).position;
    let world_from_local = get_world_from_local(in.instance_index);
    let rest = mesh_position_local_to_world(world_from_local, vec4<f32>(local, 1.0)).xyz;
    var out: WaterVertex;
    out.world_position = rest + surface(rest.xz, 0.0).offset;
    out.rest = rest.xz;
    out.position = position_world_to_clip(out.world_position);
    return out;
}

fn ripples(point: vec2<f32>) -> vec2<f32> {
    let shift = settings.view.w * RIPPLE_SPEED;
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
    let N = normalize(surface(in.rest, camera_distance).normal + vec3<f32>(ripple.x, 0.0, ripple.y));

    var R = reflect(-V, N);
    R.y = abs(R.y);
    let facing = clamp(dot(N, V), 0.0, 1.0);
    let fresnel = 0.02 + 0.98 * pow(1.0 - facing, 5.0);

    // Crests let more light through than troughs.
    let crest = clamp(in.world_position.y * 0.25 + 0.5, 0.0, 1.0);
    let body = mix(settings.deep_color.rgb, settings.shallow_color.rgb, crest);
    let sun_direction = sky.sun_direction.xyz;
    let glitter = sky.sun.rgb * pow(clamp(dot(R, sun_direction), 0.0, 1.0), 400.0) * 2.0;

    var color = mix(body, sky_gradient(sky, R), fresnel) + glitter;

    // The water blends into the sky at the horizon.
    let haze = smoothstep(settings.haze.x, settings.haze.y, camera_distance);
    color = mix(color, sky.horizon.rgb, haze);
    return vec4<f32>(color, 1.0);
}
