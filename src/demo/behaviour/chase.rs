use bevy::prelude::*;
use bevy::time::common_conditions::paused;

use crate::demo::movement::request::NPCPathfindingSystemParam;
use crate::demo::movement::route::{NPCPath, output_to_npc_steps};
use crate::demo::player::Player;
use crate::pathfinding::gpu::{GPUPathfindingEntity, GPUPathfindingOutput};

pub struct EnemyBehaviorAggroPlugin;
impl Plugin for EnemyBehaviorAggroPlugin {
    fn build(&self, app: &mut App) {
        app
            .add_systems(Update, (
                update_aggro_paths,
                select_aggro_output_path,
            ).run_if(not(paused)))
        ;
    }
}

#[derive(Component, Default)]
pub struct EnemyAggroActionTag;

pub fn update_aggro_paths(
    mut enemy_query: Query<(
        Entity,
        &mut GPUPathfindingEntity,
    ), With<EnemyAggroActionTag>>,
    player: Single<&Transform, With<Player>>,
    enemy_pathfinding: NPCPathfindingSystemParam,
) {
    let target_world = Some(player.translation.xy());
    for (
        enemy_entity,
        mut pathfinding_entity
    ) in enemy_query.iter_mut() {
        let Some(new_pathfinding_entity) = enemy_pathfinding.get_gpu_pathfinding_entity(enemy_entity, target_world) else {
            continue;
        };
        *pathfinding_entity = new_pathfinding_entity;
    }
}

pub fn select_aggro_output_path(
    mut enemy_query: Query<(
        &mut NPCPath,
        &GPUPathfindingEntity,
        &GPUPathfindingOutput,
        Ref<EnemyAggroActionTag>,
    ), Changed<GPUPathfindingOutput>>,
) {
    for (mut enemy_path, pathfinding_entity, pathfinding_output, aggro_action) in enemy_query.iter_mut() {
        let Some(path_steps) = output_to_npc_steps(pathfinding_output, pathfinding_entity) else {
            continue;
        };
        let new_enemy_path = NPCPath::toward(path_steps, pathfinding_entity.target_position);
        if aggro_action.is_added() {
            *enemy_path = new_enemy_path;
            continue;
        }
        if enemy_path.movement_steps.is_empty() {
            *enemy_path = new_enemy_path;
            continue;
        }
        let Some(current_step) = enemy_path.steps.last() else {
            *enemy_path = new_enemy_path;
            continue;
        };
        let Some(new_step) = new_enemy_path.steps.last() else {
            *enemy_path = new_enemy_path;
            continue;
        };
        let current_dist_squared = current_step.position.distance_squared(pathfinding_entity.target_position);
        let next_dist_squared = new_step.position.distance_squared(pathfinding_entity.target_position);
        if next_dist_squared < current_dist_squared {
            *enemy_path = new_enemy_path;
        }
    }
}
