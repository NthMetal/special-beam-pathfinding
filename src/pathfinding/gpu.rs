use bevy::prelude::*;
use bevy::render::render_resource::ShaderType;

pub const EXPANSION_GROUPS: u32 = 20;
pub const NODES_PER_EXPANSION_GROUP: u32 = 2;
pub const TOTAL_NODES: u32 = EXPANSION_GROUPS * NODES_PER_EXPANSION_GROUP;
pub const WAYPOINT_WRITTEN: u32 = 1;
pub const WAYPOINT_GROUNDED: u32 = 2;

#[derive(Default, Component, Debug, ShaderType, Clone, Copy)]
pub struct GPUPathfindingEntity {
    pub entity_id: u32,
    pub skip: u32,
    pub target_position: Vec2,
    pub locomotion: u32,
    pub walk_speed: f32,
    pub walk_acceleration: f32,
    pub jump_velocity: f32,
    pub gravity: f32,
    pub float_height: f32,
    pub initial_velocity: Vec2,
    pub collider: GPUColliderAABB,
}
#[derive(Default, Clone, Debug, Copy, ShaderType)]
pub struct GPUColliderAABB {
    pub min: Vec2,
    pub max: Vec2,
}
#[derive(Default, Clone, Debug, Copy, ShaderType)]
pub struct GPUPathWaypoint {
    pub position: Vec2,
    pub action: u32,
    pub flags: u32,
}
#[derive(Component, Clone, Debug, Copy, ShaderType)]
pub struct GPUPathfindingOutput {
    pub entity_id: u32,
    pub current_pick_offset: u32,
    pub current_visited_offset: u32,
    pub waypoints_length: u32,
    pub completed_early: u32,
    pub target_position: Vec2,
    pub waypoints: [GPUPathWaypoint; TOTAL_NODES as usize]
}
impl Default for GPUPathfindingOutput {
    fn default() -> Self {
        Self {
            entity_id: Default::default(),
            current_pick_offset: Default::default(),
            current_visited_offset: Default::default(),
            waypoints_length: Default::default(),
            completed_early: Default::default(),
            target_position: Default::default(),
            waypoints: [GPUPathWaypoint::default(); TOTAL_NODES as usize],
        }
    }
}

impl GPUPathfindingEntity {
    pub fn new(
        entity: Entity,
        target: Option<Vec2>,
        locomotion: u32,
        walk_speed: f32,
        walk_acceleration: f32,
        jump_velocity: f32,
        gravity: f32,
        float_height: f32,
        initial_velocity: Vec2,
        collider: GPUColliderAABB,
        skip: bool,
    ) -> Self {
        let skip = if skip { 1 } else { 0 };
        Self {
            entity_id: entity.index_u32(),
            skip: skip,
            target_position: target.unwrap_or(Vec2::ZERO),
            locomotion: locomotion,
            walk_speed: walk_speed,
            walk_acceleration: walk_acceleration,
            jump_velocity: jump_velocity,
            gravity: gravity,
            float_height: float_height,
            initial_velocity: initial_velocity,
            collider,
        }
    }
}
