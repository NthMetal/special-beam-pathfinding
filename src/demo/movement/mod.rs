use bevy::prelude::*;
use bevy_tnua::prelude::TnuaControllerPlugin;

use crate::demo::movement::control_scheme::NPCControlScheme;
use crate::demo::movement::flying::NPCMovementFlyingPlugin;
use crate::demo::movement::grounded::NPCMovementGroundedPlugin;

pub mod body;
pub mod control_scheme;
pub mod flying;
pub mod grounded;
pub mod request;
pub mod route;

pub struct NPCMovementPlugin;
impl Plugin for NPCMovementPlugin {
    fn build(&self, app: &mut App) {
        app
            .add_plugins((
                TnuaControllerPlugin::<NPCControlScheme>::new(FixedUpdate),
                NPCMovementFlyingPlugin,
                NPCMovementGroundedPlugin,
            ))
        ;
    }
}

#[derive(Component, Debug, Clone, Copy, Default, Reflect)]
pub struct GroundedTag {
    pub facing: f32,
}
#[derive(Component, Debug, Clone, Copy, Default, Reflect)]
pub struct FlyingTag;
