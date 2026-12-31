use bevy::prelude::*;
use bevy_tnua::TnuaScheme;
use bevy_tnua::prelude::{TnuaBuiltinJump, TnuaBuiltinWalk};

#[derive(TnuaScheme)]
#[scheme(basis = TnuaBuiltinWalk)]
pub enum NPCControlScheme {
    Jump(TnuaBuiltinJump),
}

// matches LOCOMOTION_* in the shaders
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum NPCLocomotionType {
    Grounded,
    Flying,
}
