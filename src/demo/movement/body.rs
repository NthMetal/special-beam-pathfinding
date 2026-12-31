use bevy::prelude::*;

use crate::pathfinding::gpu::GPUColliderAABB;

#[derive(Component, Clone, Debug)]
pub struct NPCBody {
    pub size: Vec2,
    pub path_clearance: f32,
}
impl NPCBody {
    pub fn path_position(&self, position: Vec2) -> Vec2 {
        position
    }

    pub fn path_bounds(&self, position: Vec2) -> GPUColliderAABB {
        let center = self.path_position(position);
        let half_size = self.size / 2.0;
        GPUColliderAABB { min: center - half_size, max: center + half_size }
    }
}
