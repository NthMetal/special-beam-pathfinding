use avian2d::dynamics::rigid_body::forces::WriteRigidBodyForces;
use avian2d::prelude::Forces;
use bevy::prelude::*;
use bevy_tnua::prelude::{TnuaBuiltinWalk, TnuaController};
use bevy_tnua::{TnuaConfig, TnuaGhostOverwrites, TnuaGhostSensor, TnuaSensorsEntities, TnuaUserControlsSystems};
use bevy_tnua::control_helpers::TnuaSimpleFallThroughPlatformsHelper;

use crate::demo::movement::FlyingTag;
use crate::demo::movement::control_scheme::{NPCControlScheme, NPCControlSchemeConfig};
use crate::demo::movement::route::NPCPath;
use crate::demo::movement::body::NPCBody;

pub struct NPCMovementFlyingPlugin;
impl Plugin for NPCMovementFlyingPlugin {
    fn build(&self, app: &mut App) {
        app
            .add_systems(FixedUpdate, (
                move_flying_npcs,
            ).in_set(TnuaUserControlsSystems))
        ;
    }
}

pub fn move_flying_npcs(
    mut query: Query<
        (
            &Transform,
            &NPCBody,
            &mut NPCPath,
            Forces,
            &TnuaConfig::<NPCControlScheme>,
            &mut TnuaController<NPCControlScheme>,
            &TnuaSensorsEntities<NPCControlScheme>,
            &mut TnuaGhostOverwrites<NPCControlScheme>,
            &mut TnuaSimpleFallThroughPlatformsHelper,
        ),
        With<FlyingTag>,
    >,
    sensors_query: Query<&TnuaGhostSensor>,
    time: Res<Time>,
    control_scheme_configs: Res<Assets<NPCControlSchemeConfig>>,
) {
    for (
        transform,
        npc_body,
        mut path,
        mut forces,
        control_config_handle,
        mut controller,
        tnua_sensors,
        mut ghost_overwrite,
        mut fall_through_helper,
    ) in query.iter_mut() {
        let Some(ghost_sensor) = tnua_sensors.ground.and_then(|e| sensors_query.get(e).ok()) else {
            continue;
        };
        let mut fall_handle = fall_through_helper.with(&mut ghost_overwrite.ground, ghost_sensor, -100.0);
        controller.initiate_action_feeding();

        let Some(control_config) = control_scheme_configs.get(control_config_handle.0.id()) else {
            continue;
        };

        let position = transform.translation.xy();
        let Some(next_step) = path.next_step(npc_body.path_bounds(position), time.delta()) else {
            fall_handle.dont_fall();
            controller.basis = TnuaBuiltinWalk::default();
            continue;
        };

        let delta = next_step.position - npc_body.path_position(position);

        fall_handle.try_falling(true);


        let direction = delta.normalize_or_zero();
        let max_velocity = control_config.basis.speed;

        let desired_velocity = direction * max_velocity;

        let linear_velocity = forces.linear_velocity_mut();

        let acceleration = control_config.basis.acceleration;

        let delta_velocity = desired_velocity - *linear_velocity;

        let max_delta = acceleration * time.delta_secs();

        *linear_velocity += delta_velocity.clamp_length_max(max_delta) * Vec2::new(2.0, 1.0);
    }
}
