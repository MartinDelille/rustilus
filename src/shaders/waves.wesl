// The waves, shared by the water and the islands. Same formula as `waves.rs`.

const TAU = 6.283185307;
const GRAVITY = 9.81;
const SEARCH_STEPS = 5;
// Same value as the length of `WAVES` in `waves.rs`.
const WAVE_COUNT = 8;
// The search for the water height uses only the first, longest waves. It runs many
// times per pixel, and near the shore the other waves are less than 2 cm high.
const SEARCH_WAVE_COUNT = 5;
// Same value as in `waves.rs`.
const SHORE_WAVES = 0.3;
// Same value as in `island.rs`.
const SEA_BED = -8.0;

// The final color on the screen, without light or shadow. Otherwise the foam is
// gray on the side of an island that the sun does not reach.
const FOAM_COLOR = vec3<f32>(1.0, 1.0, 0.97);

struct WaveSettings {
    // For each wave: direction x, direction z, steepness, wavelength.
    waves: array<vec4<f32>, WAVE_COUNT>,
    // Center of the waves (x, z), wave distance, time.
    view: vec4<f32>,
    // Map of the sea bed: center (x, z), length of the side, highest value.
    sea_bed: vec4<f32>,
}

// Size of the waves above ground at the height `ground`.
fn wave_size(ground: f32) -> f32 {
    return mix(1.0, SHORE_WAVES, clamp(1.0 - ground / SEA_BED, 0.0, 1.0));
}

// Size of the waves for the water that rests at `rest`, above ground at the height
// `ground`. The waves are full near the boat and flat far away.
fn wave_strength(settings: WaveSettings, rest: vec2<f32>, ground: f32) -> f32 {
    let boat_distance = distance(rest, settings.view.xy);
    return wave_size(ground) * (1.0 - smoothstep(0.4, 1.0, boat_distance / settings.view.z));
}

fn wave_phase(wave: vec4<f32>, rest: vec2<f32>, time: f32) -> f32 {
    let k = TAU / wave.w;
    return k * (dot(wave.xy, rest) - sqrt(GRAVITY / k) * time);
}

// Movement of the water that rests at `rest`, above ground at the height `ground`.
// Only the first `wave_count` waves move the water.
fn wave_offset(settings: WaveSettings, rest: vec2<f32>, time: f32, ground: f32, wave_count: i32) -> vec3<f32> {
    let strength = wave_strength(settings, rest, ground);
    if strength <= 0.0 {
        return vec3<f32>(0.0);
    }
    var offset = vec3<f32>(0.0);
    for (var i = 0; i < wave_count; i++) {
        let wave = settings.waves[i];
        let phase = wave_phase(wave, rest, time);
        let c = cos(phase);
        offset += vec3<f32>(wave.x * c, sin(phase), wave.y * c) * wave.z * wave.w / TAU;
    }
    return offset * strength;
}

// Normal of the water that rests at `rest`, from the derivatives of the movement.
//
// The normal ignores waves that are too small to see from `camera_distance`,
// because they would make a moire pattern.
fn wave_normal(settings: WaveSettings, rest: vec2<f32>, time: f32, ground: f32, camera_distance: f32) -> vec3<f32> {
    let up = vec3<f32>(0.0, 1.0, 0.0);
    let strength = wave_strength(settings, rest, ground);
    if strength <= 0.0 {
        return up;
    }
    var tangent = vec3<f32>(1.0, 0.0, 0.0);
    var binormal = vec3<f32>(0.0, 0.0, 1.0);
    for (var i = 0; i < WAVE_COUNT; i++) {
        let wave = settings.waves[i];
        let visible = 1.0 - smoothstep(10.0, 40.0, camera_distance / wave.w);
        if visible <= 0.0 {
            continue;
        }
        let d = wave.xy;
        let phase = wave_phase(wave, rest, time);
        let s = visible * wave.z * sin(phase);
        let c = visible * wave.z * cos(phase);
        tangent += vec3<f32>(-d.x * d.x * s, d.x * c, -d.x * d.y * s);
        binormal += vec3<f32>(-d.x * d.y * s, d.y * c, -d.y * d.y * s);
    }
    return normalize(mix(up, cross(binormal, tangent), strength));
}

// Height of the ground at `point` (x, z). The islands disappear smoothly at the
// edge of the map.
fn ground_height(settings: WaveSettings, map: texture_2d<f32>, map_sampler: sampler, point: vec2<f32>) -> f32 {
    let position = (point - settings.sea_bed.xy) / settings.sea_bed.z;
    let value = textureSampleLevel(map, map_sampler, position + 0.5, 0.0).r;
    let edge = max(abs(position.x), abs(position.y));
    return mix(SEA_BED, settings.sea_bed.w, value * (1.0 - smoothstep(0.35, 0.42, edge)));
}

// Height of the water at `point` (x, z). Same search as in `waves.rs`.
fn water_height(settings: WaveSettings, map: texture_2d<f32>, map_sampler: sampler, point: vec2<f32>, time: f32) -> f32 {
    // The water does not move there, so the search would find 0.
    if distance(point, settings.view.xy) >= settings.view.z {
        return 0.0;
    }
    var rest = point;
    var offset = vec3<f32>(0.0);
    for (var i = 0; i <= SEARCH_STEPS; i++) {
        let ground = ground_height(settings, map, map_sampler, rest);
        offset = wave_offset(settings, rest, time, ground, SEARCH_WAVE_COUNT);
        rest = point - offset.xz;
    }
    return offset.y;
}

fn random(cell: vec2<f32>) -> f32 {
    let p = fract(cell * vec2<f32>(0.1031, 0.1030));
    let q = p + dot(p, p.yx + 33.33);
    return fract((q.x + q.y) * q.x * 7.0);
}

fn smooth_noise(point: vec2<f32>) -> f32 {
    let cell = floor(point);
    let f = fract(point);
    let t = f * f * (3.0 - 2.0 * f);
    let near = mix(random(cell), random(cell + vec2<f32>(1.0, 0.0)), t.x);
    let far = mix(random(cell + vec2<f32>(0.0, 1.0)), random(cell + vec2<f32>(1.0, 1.0)), t.x);
    return mix(near, far, t.y);
}

// Bright lines around dark holes, like the bubbles of foam. From 0 to 1.
fn foam_pattern(point: vec2<f32>, time: f32) -> f32 {
    let drift = vec2<f32>(0.25, 0.15) * time;
    // The bend hides the square grid of the noise.
    let bend = vec2<f32>(smooth_noise(point * 0.8 + 7.0), smooth_noise(point * 0.8 + 31.0));
    let bent = point + 1.2 * bend;
    let large = 1.0 - abs(2.0 * smooth_noise(bent * 1.3 + drift) - 1.0);
    let small = 1.0 - abs(2.0 * smooth_noise(bent * 3.7 - drift) - 1.0);
    return 0.6 * large + 0.4 * small;
}

// Amount of foam where the ground is `height` meters above or below the water.
//
// The foam is solid at the edge of the water, and opens into lines farther away.
// From a large `camera_distance`, the lines are too small to see.
fn shore_foam(point: vec2<f32>, height: f32, time: f32, camera_distance: f32) -> f32 {
    let width = 0.25 + 0.5 * smooth_noise(point * 0.25 + 0.1 * time);
    let spread = abs(height) / width;
    if spread > 1.0 {
        return 0.0;
    }
    let detail = 1.0 - smoothstep(40.0, 150.0, camera_distance);
    let pattern = mix(0.5, foam_pattern(point, time), detail);
    return smoothstep(spread - 0.12, spread + 0.12, pattern) * (1.0 - smoothstep(0.8, 1.0, spread));
}
