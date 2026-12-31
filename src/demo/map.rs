use avian2d::prelude::*;
use bevy::asset::io::file::FileAssetReader;
use bevy::prelude::*;
use bevy::sprite::Anchor;
use bevy_tnua::TnuaGhostPlatform;
use serde::Deserialize;

use crate::pathfinding::planner::{CHUNK_SIZE, WorldCollidersDirty};
use crate::physics::TILE_SIZE;
use crate::physics::{LayerNames, OneWayPlatform};

// a collider can't cross a chunk edge, the planner only files it under the chunk of its centre
const CHUNK_TILES: usize = (CHUNK_SIZE as f32 / TILE_SIZE) as usize;

const TERRAIN_COLOR: Color = Color::srgb(0.3, 0.3, 0.3);
const PLATFORM_COLOR: Color = Color::srgb(0.7, 0.7, 0.7);

const MAP_PATH: &str = "assets/maps/demo.tmj";

// expects a finite map with CSV tile layers
#[derive(Resource, Deserialize)]
pub struct TiledMap {
    width: usize,
    height: usize,
    layers: Vec<TiledLayer>,
}

#[derive(Deserialize)]
struct TiledLayer {
    name: String,
    #[serde(default)]
    data: Vec<u32>,
    #[serde(default)]
    objects: Vec<TiledObject>,
}

#[derive(Deserialize)]
struct TiledObject {
    name: String,
    x: f32,
    y: f32,
}

impl TiledMap {
    fn load() -> Self {
        let json = std::fs::read_to_string(FileAssetReader::get_base_path().join(MAP_PATH)).expect("the map file to exist");
        serde_json::from_str(&json).expect("the map to be a Tiled map")
    }

    pub fn points(&self, name: &str) -> impl Iterator<Item = Vec2> {
        let top = self.height as f32 * TILE_SIZE;
        self.layers.iter()
            .flat_map(|layer| &layer.objects)
            .filter(move |object| object.name == name)
            .map(move |object| Vec2::new(object.x, top - object.y))
    }

    fn rows(&self, name: &str) -> impl Iterator<Item = &[u32]> {
        self.layers.iter()
            .filter(move |layer| layer.name == name)
            .flat_map(move |layer| layer.data.chunks(self.width))
    }

    fn row_bottom(&self, row: usize) -> f32 {
        (self.height - 1 - row) as f32 * TILE_SIZE
    }
}

pub struct MapPlugin;
impl Plugin for MapPlugin {
    fn build(&self, app: &mut App) {
        app
            .insert_resource(TiledMap::load())
            .add_systems(Startup, (
                spawn_map,
                spawn_camera,
            ))
        ;
    }
}

fn runs(row: &[u32]) -> Vec<(usize, usize)> {
    let mut runs: Vec<(usize, usize)> = vec![];
    let mut previous_is_tile = false;
    for (column, tile) in row.iter().enumerate() {
        let is_tile = *tile != 0;
        if is_tile {
            match runs.last_mut() {
                Some((_, length)) if previous_is_tile && column % CHUNK_TILES != 0 => *length += 1,
                _ => runs.push((column, 1)),
            }
        }
        previous_is_tile = is_tile;
    }
    runs
}

fn spawn_map(mut commands: Commands, map: Res<TiledMap>, mut world_colliders_dirty: ResMut<WorldCollidersDirty>) {
    world_colliders_dirty.mark();
    for (row, tiles) in map.rows("terrain").enumerate() {
        let bottom = map.row_bottom(row);
        for (start, length) in runs(tiles) {
            let size = Vec2::new(length as f32 * TILE_SIZE, TILE_SIZE);
            let center = Vec2::new(start as f32 * TILE_SIZE + size.x / 2.0, bottom + TILE_SIZE / 2.0);
            commands.spawn((
                Sprite::from_color(TERRAIN_COLOR, size),
                Transform::from_translation(center.extend(0.0)),
                RigidBody::Static,
                Collider::rectangle(size.x, size.y),
                CollisionLayers::new([LayerNames::Default], [
                    LayerNames::Default,
                    LayerNames::Body,
                ]),
            ));
        }
    }
    for (row, tiles) in map.rows("platforms").enumerate() {
        let bottom = map.row_bottom(row);
        for (start, length) in runs(tiles) {
            let width = length as f32 * TILE_SIZE;
            let surface = Vec2::new(start as f32 * TILE_SIZE + width / 2.0, bottom + TILE_SIZE);
            commands.spawn((
                Sprite::from_color(PLATFORM_COLOR, Vec2::new(width, TILE_SIZE / 4.0)),
                Anchor::TOP_CENTER,
                Transform::from_translation(surface.extend(0.0)),
                RigidBody::Static,
                Collider::segment(
                    Vec2 { x: -width / 2.0, y: 0.0 },
                    Vec2 { x: width / 2.0, y: 0.0 }
                ),
                CollisionLayers::new([LayerNames::Platform], [
                    LayerNames::Platform,
                ]),
                OneWayPlatform,
                TnuaGhostPlatform,
            ));
        }
    }
}

fn spawn_camera(mut commands: Commands, map: Res<TiledMap>) {
    let map_size = Vec2::new(map.width as f32, map.height as f32) * TILE_SIZE;
    commands.spawn((
        Camera2d,
        Transform::from_translation((map_size / 2.0).extend(0.0)),
    ));
}
