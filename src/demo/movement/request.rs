use avian2d::dynamics::integrator::Gravity;
use avian2d::dynamics::rigid_body::{GravityScale, LinearVelocity};
use avian2d::prelude::{Collider, ShapeCastConfig, SpatialQuery, SpatialQueryFilter};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy_tnua::TnuaConfig;

use crate::physics::TILE_SIZE;
use crate::physics::LayerNames;
use crate::demo::movement::control_scheme::{NPCControlScheme, NPCControlSchemeConfig, NPCLocomotionType};
use crate::demo::movement::route::NPCPath;
use crate::demo::movement::body::NPCBody;
use crate::pathfinding::gpu::GPUPathfindingEntity;

// https://github.com/jumoel/mario-astar-robinbaumgarten

pub const FOOTING_SLACK: f32 = 4.0;

#[derive(SystemParam)]
pub struct NPCPathfindingSystemParam<'w, 's> {
    pub npc_query: Query<'w, 's, (
        &'static NPCBody,
        &'static Transform,
        &'static NPCPath,
        &'static NPCLocomotionType,
        &'static GravityScale,
        &'static TnuaConfig::<NPCControlScheme>,
        &'static LinearVelocity,
    )>,
    pub control_scheme_configs: Res<'w, Assets<NPCControlSchemeConfig>>,
    pub gravity: Res<'w, Gravity>,
    pub spatial_query: SpatialQuery<'w, 's>,
    // gizmos: Gizmos<'w, 's>,
}
impl<'w, 's> NPCPathfindingSystemParam<'w, 's> {
    pub fn get_gpu_pathfinding_entity(&self, npc_entity: Entity, target_world: Option<Vec2>) -> Option<GPUPathfindingEntity> {
        let (
            npc_body,
            transform,
            npc_path,
            locomotion,
            gravity_scale,
            control_config_handle,
            linear_velocity,
        ) = self.npc_query.get(npc_entity).ok()?;
        let control_config = self.control_scheme_configs.get(control_config_handle.0.id())?;
        let npc_position = transform.translation.xy();
        let gravity = self.gravity.0.y.abs() * **gravity_scale;

        let npc_close_to_target = target_world.map_or(false, |target| target.distance(npc_position) < (TILE_SIZE * 4.0));
        let target_tile = target_world.map_or(UVec2::ZERO, |target| (target/TILE_SIZE).floor().as_uvec2());
        let target_hasnt_moved = target_tile == npc_path.target_tile;
        let exhausted_existing_path = npc_path.movement_steps.is_empty();
        let should_skip = (npc_path.has_complete_path_to_target || npc_close_to_target) && target_hasnt_moved && !exhausted_existing_path;

        let locomotion_type = *locomotion as u32;
        Some(GPUPathfindingEntity::new(
            npc_entity,
            target_world,
            locomotion_type,
            control_config.basis.speed,
            control_config.basis.acceleration,
            self.jump_velocity(control_config),
            gravity,
            npc_body.path_clearance,
            **linear_velocity,
            npc_body.path_bounds(npc_position),
            should_skip,
        ))
    }

    pub fn climb_reach(&self, npc_entity: Entity) -> Option<f32> {
        let (_, _, _, _, gravity_scale, control_config_handle, ..) = self.npc_query.get(npc_entity).ok()?;
        let control_config = self.control_scheme_configs.get(control_config_handle.0.id())?;
        let jump_velocity = self.jump_velocity(control_config);
        Some(jump_velocity * jump_velocity / (2.0 * self.gravity.0.y.abs() * **gravity_scale))
    }

    pub fn footing(&self, npc_entity: Entity, from: Vec2, rise: f32, drop: f32) -> Option<Vec2> {
        let (npc_body, ..) = self.npc_query.get(npc_entity).ok()?;
        let size = npc_body.size;
        let cast_from = npc_body.path_position(from) + Vec2::Y * (rise + FOOTING_SLACK);
        let hit = self.spatial_query.cast_shape(
            &Collider::rectangle(size.x, size.y),
            cast_from,
            0.0,
            Dir2::NEG_Y,
            &ShapeCastConfig::from_max_distance(rise + drop + 2.0 * FOOTING_SLACK),
            &SpatialQueryFilter::from_mask([LayerNames::Default, LayerNames::Platform]),
        )?;
        (hit.distance > 0.0).then(|| cast_from - Vec2::Y * hit.distance) // 0 means it started inside terrain
    }

    // tnua uses the world's gravity for this, not the body's scaled gravity
    pub fn jump_velocity(&self, control_config: &NPCControlSchemeConfig) -> f32 {
        (2.0 * self.gravity.0.y.abs() * control_config.jump.height).sqrt()
    }

}
