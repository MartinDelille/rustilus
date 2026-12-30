//! Noise textures that repeat without a visible seam.

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use fastnoise_lite::FastNoiseLite;

/// A square grid of noise values from 0 to 1 that repeats in both directions.
pub struct TileableNoise {
    size: usize,
    values: Vec<f32>,
}

impl TileableNoise {
    pub fn new(noise: &FastNoiseLite, size: usize) -> Self {
        let period = size as f32;
        let mut values = Vec::with_capacity(size * size);
        for row in 0..size {
            for column in 0..size {
                let (x, y) = (column as f32, row as f32);
                let (u, v) = (x / period, y / period);
                // Blend with the noise one period away, so that opposite
                // edges have the same value.
                let top =
                    noise.get_noise_2d(x, y) * (1.0 - u) + noise.get_noise_2d(x - period, y) * u;
                let bottom = noise.get_noise_2d(x, y - period) * (1.0 - u)
                    + noise.get_noise_2d(x - period, y - period) * u;
                values.push(top * (1.0 - v) + bottom * v);
            }
        }

        let (min, max) = values.iter().fold((f32::MAX, f32::MIN), |(min, max), v| {
            (min.min(*v), max.max(*v))
        });
        let range = (max - min).max(f32::EPSILON);
        for value in &mut values {
            *value = (*value - min) / range;
        }
        Self { size, values }
    }

    fn get(&self, column: usize, row: usize) -> f32 {
        self.values[(row % self.size) * self.size + column % self.size]
    }

    /// A texture with the noise value in the red channel.
    pub fn to_image(&self) -> Image {
        let data = self.values.iter().map(|v| to_byte(*v)).collect();
        self.image(data, TextureFormat::R8Unorm)
    }

    /// A normal map, for a surface where the noise is the height.
    pub fn to_normal_map(&self, bump_strength: f32) -> Image {
        let size = self.size;
        let mut data = Vec::with_capacity(size * size * 4);
        for row in 0..size {
            for column in 0..size {
                let here = self.get(column, row);
                let dx = (here - self.get(column + 1, row)) * bump_strength;
                let dy = (here - self.get(column, row + 1)) * bump_strength;
                let normal = Vec3::new(dx, dy, 1.0).normalize() * 0.5 + 0.5;
                data.extend([to_byte(normal.x), to_byte(normal.y), to_byte(normal.z), 255]);
            }
        }
        self.image(data, TextureFormat::Rgba8Unorm)
    }

    fn image(&self, data: Vec<u8>, format: TextureFormat) -> Image {
        let mut image = Image::new(
            Extent3d {
                width: self.size as u32,
                height: self.size as u32,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            data,
            format,
            RenderAssetUsages::RENDER_WORLD,
        );
        image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
            address_mode_u: ImageAddressMode::Repeat,
            address_mode_v: ImageAddressMode::Repeat,
            ..ImageSamplerDescriptor::linear()
        });
        image
    }
}

fn to_byte(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opposite_edges_match() {
        let noise = TileableNoise::new(&FastNoiseLite::new(), 64);
        let largest_step_inside = (0..63)
            .map(|i| (noise.get(i, 10) - noise.get(i + 1, 10)).abs())
            .fold(0.0, f32::max);
        let step_across_edge = (noise.get(63, 10) - noise.get(64, 10)).abs();
        assert!(step_across_edge <= largest_step_inside * 2.0);
    }
}
