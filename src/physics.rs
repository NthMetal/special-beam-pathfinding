use avian2d::PhysicsPlugins;
use avian2d::dynamics::integrator::Gravity;
use avian2d::dynamics::solver::schedule::SubstepCount;
use avian2d::dynamics::rigid_body::{CoefficientCombine, DefaultFriction, DefaultRestitution, Friction, Restitution};
use avian2d::math::RVector;
use bevy::prelude::*;
// use bevy_tnua_avian2d::TnuaAvian2dPlugin;
use crate::avian_tnua_integration::TnuaAvian2dPlugin;

pub const TILE_SIZE: f32 = 16.0;
pub const GRAVITY: f32 = 1000.0;

use avian2d::prelude::PhysicsLayer;
use bevy::prelude::*;

#[derive(PhysicsLayer, Default)]
pub enum LayerNames {
    #[default]
    Default,
    Platform,
    Body,
}

#[derive(Component)]
pub struct OneWayPlatform;

pub struct PhysicsSetupPlugin;
impl Plugin for PhysicsSetupPlugin {
    fn build(&self, app: &mut App) {
        app
            .add_plugins((
                PhysicsPlugins::default()
                    .with_length_unit(TILE_SIZE)
                    .build(), // .disable::<ColliderHierarchyPlugin>()
            ))
            .add_plugins((
                TnuaAvian2dPlugin::new(FixedUpdate),
            ))
            // .insert_resource(Gravity(Vector::ZERO))
            .insert_resource(Gravity(RVector::NEG_Y * GRAVITY))
            .insert_resource(SubstepCount(4))
            .insert_resource(DefaultFriction(
                Friction::new(0.6).with_combine_rule(CoefficientCombine::GeometricMean)
            ))
            .insert_resource(DefaultRestitution(
                Restitution::ZERO.with_combine_rule(CoefficientCombine::Max)
            ))
        ;
    }
}
