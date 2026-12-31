//! A texture with the height of the ground around the boat or the free camera,
//! for the shaders.

use bevy::{
    asset::RenderAssetUsages,
    image::ImageSampler,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

use crate::{
    boat::Boat,
    camera::OrbitCamera,
    island::{Island, SEA_BED},
    ocean,
};

/// Number of pixels along each side of the map.
const PIXELS: usize = 768;
/// Size of a pixel, in meters.
const PIXEL_SIZE: f32 = 2.0;
/// Length of the side of the map, in meters.
const SIZE: f32 = PIXELS as f32 * PIXEL_SIZE;
/// Height of the highest value in the map. The lowest value is [`SEA_BED`].
const TOP: f32 = 4.0;
/// The boat or the camera moves this far from the center before the map follows it.
const UPDATE_DISTANCE: f32 = 100.0;

/// The map is a square around `center`. Outside of it, the shaders use the
/// height of the sea bed.
#[derive(Resource, Debug)]
pub struct SeaBedMap {
    pub image: Handle<Image>,
    center: Vec2,
}

impl SeaBedMap {
    /// Center of the map (x, z), length of its side, and height of its highest
    /// value.
    pub fn settings(&self) -> Vec4 {
        self.center.extend(SIZE).extend(TOP)
    }
}

impl FromWorld for SeaBedMap {
    fn from_world(world: &mut World) -> Self {
        let mut images = world.resource_mut::<Assets<Image>>();
        Self {
            image: images.add(image(vec![0; PIXELS * PIXELS])),
            center: Vec2::ZERO,
        }
    }
}

pub struct SeaBedPlugin;

impl Plugin for SeaBedPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SeaBedMap>()
            .add_systems(PostUpdate, update_map.before(ocean::update_waves));
    }
}

fn update_map(
    boat: Single<&Transform, With<Boat>>,
    camera: Single<&OrbitCamera>,
    islands: Query<&Island>,
    new_islands: Query<&Island, Added<Island>>,
    mut removed: RemovedComponents<Island>,
    mut map: ResMut<SeaBedMap>,
    mut images: ResMut<Assets<Image>>,
) {
    let center = camera.detail_center(boat.translation).xz();
    // Most new islands are too far away to be on the map.
    let is_new = new_islands
        .iter()
        .any(|island| island.center().distance(map.center) < SIZE);
    // An island that disappears is off the map, unless all of them do.
    let is_empty = removed.read().count() > 0 && islands.is_empty();
    if !is_new && !is_empty && center.distance(map.center) < UPDATE_DISTANCE {
        return;
    }
    // Whole pixels, so that the shores do not change when the map moves.
    map.center = (center / PIXEL_SIZE).round() * PIXEL_SIZE;

    let pixels = draw(islands.iter(), map.center);
    if images.insert(&map.image, image(pixels)).is_err() {
        warn!("the map of the sea bed has no image");
    }
}

/// Writes the height of each pixel. Rows go along X, columns go along Z.
fn draw<'a>(islands: impl Iterator<Item = &'a Island>, center: Vec2) -> Vec<u8> {
    let corner = center - SIZE / 2.0;
    let mut pixels = vec![0; PIXELS * PIXELS];
    for island in islands {
        let half_size = Vec2::splat(island.size() / 2.0);
        let limit = Vec2::splat(PIXELS as f32);
        let to_pixel = |point: Vec2| ((point - corner) / PIXEL_SIZE).clamp(Vec2::ZERO, limit);
        let first = to_pixel(island.center() - half_size).as_usizevec2();
        let last = to_pixel(island.center() + half_size).ceil().as_usizevec2();
        for row in first.y..last.y {
            for column in first.x..last.x {
                let pixel_center = Vec2::new(column as f32, row as f32) + 0.5;
                let point = corner + pixel_center * PIXEL_SIZE;
                if let Some(height) = island.height(point) {
                    let value = (height - SEA_BED) / (TOP - SEA_BED) * 255.0;
                    let pixel = &mut pixels[row * PIXELS + column];
                    *pixel = (*pixel).max(value.round() as u8);
                }
            }
        }
    }
    pixels
}

fn image(pixels: Vec<u8>) -> Image {
    let mut image = Image::new(
        Extent3d {
            width: PIXELS as u32,
            height: PIXELS as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::R8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::linear();
    image
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::island::Archipelago;

    #[test]
    fn the_map_contains_the_heights_of_the_islands() {
        let islands = Archipelago::default().islands_near(Vec2::ZERO, SIZE);
        let center = Vec2::new(40.0, -20.0);
        let pixels = draw(islands.iter(), center);

        let mut land = 0;
        for (index, pixel) in pixels.iter().enumerate() {
            let pixel_center = Vec2::new((index % PIXELS) as f32, (index / PIXELS) as f32) + 0.5;
            let point = center - SIZE / 2.0 + pixel_center * PIXEL_SIZE;
            let height = islands
                .iter()
                .filter_map(|island| island.height(point))
                .fold(SEA_BED, f32::max)
                .min(TOP);
            let drawn = SEA_BED + f32::from(*pixel) / 255.0 * (TOP - SEA_BED);
            assert!((drawn - height).abs() < 0.03, "{drawn} m, not {height} m");
            land += usize::from(height > 0.0);
        }
        assert!(land > 1000);
    }
}
