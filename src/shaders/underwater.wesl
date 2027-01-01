// Changes the finished image while the camera is under water.

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;
import super::waves::smooth_noise;

// How far the image moves, relative to its height.
const WOBBLE = 0.005;
// The water takes away the red light first.
const TINT = vec3<f32>(0.62, 0.95, 1.0);
const RAY_COLOR = vec3<f32>(0.5, 0.85, 0.8);
const RAY_STRENGTH = 0.3;
// Brightness at the corners.
const CORNERS = 0.45;

struct UnderwaterView {
    // Directions from the center of the image to its right edge and its top edge.
    right: vec4<f32>,
    up: vec4<f32>,
    // Direction of the view. w is the time.
    forward: vec4<f32>,
    // Direction to the sun under water. w is the width of the image, relative to
    // its height.
    sun: vec4<f32>,
}

@group(0) @binding(0) var image: texture_2d<f32>;
@group(0) @binding(1) var image_sampler: sampler;
@group(0) @binding(2) var<uniform> settings: UnderwaterView;

// Color between the four nearest pixels. The sampler takes only one pixel, which
// would make the edges rough.
fn smooth_color(uv: vec2<f32>) -> vec3<f32> {
    let size = vec2<f32>(textureDimensions(image));
    let position = uv * size - 0.5;
    let corner = (floor(position) + 0.5) / size;
    let t = fract(position);
    let step = 1.0 / size;
    let top = mix(
        textureSampleLevel(image, image_sampler, corner, 0.0).rgb,
        textureSampleLevel(image, image_sampler, corner + vec2<f32>(step.x, 0.0), 0.0).rgb,
        t.x,
    );
    let bottom = mix(
        textureSampleLevel(image, image_sampler, corner + vec2<f32>(0.0, step.y), 0.0).rgb,
        textureSampleLevel(image, image_sampler, corner + step, 0.0).rgb,
        t.x,
    );
    return mix(top, bottom, t.y);
}

// Light of the sun between the waves, from 0 to 1. The rays are parallel, so they
// seem to come from one point.
fn sun_rays(direction: vec3<f32>, time: f32) -> f32 {
    let sun = settings.sun.xyz;
    let side = normalize(cross(sun, vec3<f32>(0.0, 1.0, 0.0)));
    let other = cross(side, sun);
    let around = vec2<f32>(dot(direction, side), dot(direction, other));
    // A point on a circle, so that the pattern has no seam.
    let angle = around / max(length(around), 1e-4);
    let wide = smooth_noise(angle * 5.0 + vec2<f32>(40.0 + 0.25 * time, 40.0));
    let thin = smooth_noise(angle * 13.0 + vec2<f32>(80.0, 80.0 - 0.4 * time));
    let rays = smoothstep(0.35, 0.9, 0.6 * wide + 0.4 * thin);
    // The rays fade in the deep water, and where they would all meet.
    return rays * smoothstep(-0.5, 0.6, direction.y) * smoothstep(0.0, 0.35, length(around));
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let time = settings.forward.w;
    let aspect = settings.sun.w;

    let point = in.uv * vec2<f32>(aspect, 1.0);
    let wobble = vec2<f32>(
        sin(point.y * 11.0 + 1.3 * time) + 0.5 * sin(point.y * 23.0 - 1.9 * time),
        sin(point.x * 9.0 + 1.1 * time) + 0.5 * sin(point.x * 19.0 + 1.7 * time),
    );
    let uv = in.uv + wobble * WOBBLE / vec2<f32>(aspect, 1.0);
    var color = smooth_color(uv) * TINT;

    let screen = vec2<f32>(2.0 * in.uv.x - 1.0, 1.0 - 2.0 * in.uv.y);
    let direction = normalize(settings.forward.xyz + screen.x * settings.right.xyz + screen.y * settings.up.xyz);
    color += RAY_COLOR * RAY_STRENGTH * sun_rays(direction, time);

    color *= mix(1.0, CORNERS, smoothstep(0.5, 1.5, length(screen)));
    return vec4<f32>(color, 1.0);
}
