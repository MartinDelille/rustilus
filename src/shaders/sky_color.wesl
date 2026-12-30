// Color of the sky without the clouds, shared by the sky and the water.

struct SkyColors {
    zenith: vec4<f32>,
    horizon: vec4<f32>,
    // Color of the sun. w is the size of the disc.
    sun: vec4<f32>,
    // Direction to the sun. w is the softness of the disc edge.
    sun_direction: vec4<f32>,
}

fn sky_gradient(colors: SkyColors, direction: vec3<f32>) -> vec3<f32> {
    return mix(colors.horizon.rgb, colors.zenith.rgb, clamp(direction.y, 0.0, 1.0));
}

fn sun_disc(colors: SkyColors, direction: vec3<f32>) -> vec3<f32> {
    let sun_distance = distance(direction, colors.sun_direction.xyz);
    let power = 1.0 - clamp(sun_distance / colors.sun.w, 0.0, 1.0);
    return colors.sun.rgb * clamp(power / colors.sun_direction.w, power, 1.0);
}
