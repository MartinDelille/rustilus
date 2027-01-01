// Adds wet sand and foam to the standard material of the islands.

import bevy_pbr::render::mesh_view_bindings::view;
import bevy_pbr::render::forward_io::{VertexOutput, FragmentOutput};
import bevy_pbr::render::pbr_fragment::pbr_input_from_standard_material;
import bevy_pbr::render::pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing};
import super::waves::{WaveSettings, FOAM_COLOR, water_height, shore_foam, foam_pattern};

// Time between two looks at the water of the past, in seconds.
const WET_STEP = 0.7;
const WET_STEPS = 5;
// How fast the wet ground dries, in meters of height per second.
const DRYING_SPEED = 0.35;
const WET_COLOR = 0.55;
// Extra light where the waves collect the light of the sun on the ground.
const CAUSTICS = 2.2;
const CAUSTICS_SIZE = 2.5;

@group(3) @binding(100) var<uniform> waves: WaveSettings;
@group(3) @binding(101) var sea_bed_texture: texture_2d<f32>;
@group(3) @binding(102) var sea_bed_sampler: sampler;

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);

    var foam = 0.0;
    let ground = in.world_position.y;
    if ground < waves.storm.x {
        let point = in.world_position.xz;
        let time = waves.view.w;
        let water = water_height(waves, sea_bed_texture, sea_bed_sampler, point, time);

        // Highest water of the last seconds. The search is slow, and the ground
        // under the water is always wet.
        var wet_height = water;
        if ground > water {
            for (var i = 1; i <= WET_STEPS; i++) {
                let age = f32(i) * WET_STEP;
                wet_height = max(wet_height, water_height(waves, sea_bed_texture, sea_bed_sampler, point, time - age) - age * DRYING_SPEED);
            }
        }
        let dry = smoothstep(0.05, 0.35, ground - wet_height);
        let camera_distance = distance(view.world_position, in.world_position.xyz);
        foam = shore_foam(point, ground - water, time, camera_distance);

        // Only wet ground in the air shines.
        let submerged = smoothstep(0.0, 0.3, water - ground);
        // Moving lines of light. Far away, they are too small to see.
        let detail = submerged * (1.0 - smoothstep(20.0, 70.0, camera_distance));
        var caustics = 0.0;
        if detail > 0.0 {
            caustics = detail * CAUSTICS * pow(foam_pattern(point / CAUSTICS_SIZE, 1.5 * time), 5.0);
        }
        let color = pbr_input.material.base_color.rgb * mix(WET_COLOR, 1.0, dry) * (1.0 + caustics);
        pbr_input.material.base_color = vec4<f32>(color, 1.0);
        pbr_input.material.perceptual_roughness = mix(0.45, 1.0, max(dry, submerged));
    }

    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    // Before the haze, which also covers the foam.
    out.color = vec4<f32>(mix(out.color.rgb, FOAM_COLOR, foam), out.color.a);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
