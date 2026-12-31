use bevy::prelude::*;
use bevy_tnua::prelude::{TnuaBuiltinJump, TnuaBuiltinWalk, TnuaController};
use bevy_tnua::{TnuaGhostOverwrites, TnuaGhostSensor, TnuaSensorsEntities, TnuaUserControlsSystems};
use bevy_tnua::control_helpers::TnuaSimpleFallThroughPlatformsHelper;
use strum_macros::EnumIs;

use crate::demo::movement::GroundedTag;
use crate::demo::movement::control_scheme::NPCControlScheme;
use crate::demo::movement::route::NPCPath;
use crate::demo::movement::body::NPCBody;

pub struct NPCMovementGroundedPlugin;
impl Plugin for NPCMovementGroundedPlugin {
    fn build(&self, app: &mut App) {
        app
            .add_systems(FixedUpdate, (
                move_grounded_npcs,
            ).in_set(TnuaUserControlsSystems))
        ;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Reflect)]
#[derive(EnumIs)]
pub enum NPCGroundedPathfindAction {
    Left,
    Right,
    LeftJump,
    RightJump,
    DropDown,
}
impl NPCGroundedPathfindAction {
    // action ids from update.wesl
    pub fn from_id(action_id: u32) -> Option<Self> {
        match action_id {
            0 => Some(Self::Left),
            1 => Some(Self::Right),
            2 => Some(Self::DropDown),
            3 => Some(Self::LeftJump),
            4 => Some(Self::RightJump),
            _ => None,
        }
    }

    pub fn is_walk(self) -> bool {
        self.is_left() || self.is_right()
    }

    pub fn is_jump(self) -> bool {
        self.is_left_jump() || self.is_right_jump()
    }
}

pub fn move_grounded_npcs(
    mut query: Query<
        (
            &Transform,
            &NPCBody,
            &mut NPCPath,
            &mut TnuaController<NPCControlScheme>,
            &TnuaSensorsEntities<NPCControlScheme>,
            &mut TnuaGhostOverwrites<NPCControlScheme>,
            &mut TnuaSimpleFallThroughPlatformsHelper,
            &mut GroundedTag,
        ),
    >,
    sensors_query: Query<&TnuaGhostSensor>,
    time: Res<Time>,
) {
    for (transform, npc_body, mut path, mut controller, tnua_sensors, mut ghost_overwrite, mut fall_through_helper, mut grounded)
        in query.iter_mut()
    {
        let Some(ghost_sensor) = tnua_sensors.ground.and_then(|e| sensors_query.get(e).ok()) else {
            continue;
        };
        let mut fall_handle = fall_through_helper.with(&mut ghost_overwrite.ground, ghost_sensor, -100.0);
        controller.initiate_action_feeding();

        let position = transform.translation.xy();
        let Some(next_step) = path.next_step(npc_body.path_bounds(position), time.delta()) else {
            fall_handle.dont_fall();
            controller.basis = TnuaBuiltinWalk::default();
            continue;
        };
        let next_action = NPCGroundedPathfindAction::from_id(next_step.action_id);

        let delta = next_step.position - npc_body.path_position(position);
        if delta.x != 0.0 {
            grounded.facing = delta.x.signum();
        }

        // only jump on the ground, tnua saves a mid-air jump for landing
        let on_ground = controller.is_airborne().is_ok_and(|airborne| !airborne);
        if next_action.is_some_and(|action| action.is_jump()) && on_ground {
            controller.action_trigger(NPCControlScheme::Jump(TnuaBuiltinJump {
                allow_in_air: false,
                ..Default::default()
            }));
        }
        if next_action.is_some_and(|action| action.is_drop_down()) {
            fall_handle.try_falling(true);
        } else {
            fall_handle.dont_fall();
        }

        let desired_motion = Vec3::new(grounded.facing, 0.0, 0.0);

        controller.basis = TnuaBuiltinWalk { desired_motion, ..Default::default() };
    }
}
