use avian2d::prelude::*;
use bevy::prelude::*;
use bevy_tnua::builtins::{TnuaBuiltinJumpConfig, TnuaBuiltinWalkConfig};
use bevy_tnua::control_helpers::TnuaSimpleFallThroughPlatformsHelper;
use bevy_tnua::prelude::TnuaController;
use bevy_tnua::{TnuaConfig, TnuaGhostOverwrites, TnuaNotPlatform};
// use bevy_tnua_avian2d::TnuaAvian2dSensorShape;
use crate::avian_tnua_integration::TnuaAvian2dSensorShape;
use rand::seq::IteratorRandom;

use crate::demo::behaviour::chase::EnemyAggroActionTag;
use crate::demo::behaviour::wander::{NPCAnchor, NPCWanderActionTag};
use crate::demo::map::TiledMap;
use crate::demo::movement::{FlyingTag, GroundedTag};
use crate::demo::movement::body::NPCBody;
use crate::demo::movement::control_scheme::{NPCControlScheme, NPCControlSchemeConfig, NPCLocomotionType};
use crate::demo::movement::route::NPCPath;
use crate::pathfinding::gpu::{GPUPathfindingEntity, GPUPathfindingOutput};
use crate::physics::LayerNames;

const BOX_SIZE: Vec2 = Vec2::new(24.0, 48.0);
const WALKER_FLOAT_HEIGHT: f32 = 1.5;
const PATH_CLEARANCE: f32 = 1.5;

#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum BoxKind {
    Red,
    Green,
    Yellow,
    Purple,
}
impl BoxKind {
    pub const ALL: [Self; 4] = [Self::Red, Self::Green, Self::Yellow, Self::Purple];

    pub fn name(self) -> &'static str {
        match self {
            Self::Red => "Red",
            Self::Green => "Green",
            Self::Yellow => "Yellow",
            Self::Purple => "Purple",
        }
    }

    pub fn color(self) -> Color {
        match self {
            Self::Red => Color::srgb(1.0, 0.2, 0.2),
            Self::Green => Color::srgb(0.2, 0.8, 0.2),
            Self::Yellow => Color::srgb(1.0, 0.85, 0.1),
            Self::Purple => Color::srgb(0.65, 0.3, 0.9),
        }
    }

    fn locomotion(self) -> NPCLocomotionType {
        match self {
            Self::Red | Self::Yellow => NPCLocomotionType::Grounded,
            Self::Green | Self::Purple => NPCLocomotionType::Flying,
        }
    }

    fn chases(self) -> bool {
        matches!(self, Self::Red | Self::Green)
    }
}

#[derive(Resource)]
pub struct BoxControllers {
    walker: Handle<NPCControlSchemeConfig>,
    flyer: Handle<NPCControlSchemeConfig>,
}

pub struct BoxesPlugin;
impl Plugin for BoxesPlugin {
    fn build(&self, app: &mut App) {
        app
            .add_systems(Startup, add_box_controllers)
        ;
    }
}

fn add_box_controllers(
    mut commands: Commands,
    mut control_scheme_configs: ResMut<Assets<NPCControlSchemeConfig>>,
) {
    commands.insert_resource(BoxControllers {
        walker: control_scheme_configs.add(NPCControlSchemeConfig {
            basis: TnuaBuiltinWalkConfig {
                speed: 150.0,
                acceleration: 450.0,
                air_acceleration: 450.0,
                float_height: WALKER_FLOAT_HEIGHT,
                cling_distance: 1.0,
                spring_strength: 400.0,
                spring_dampening: 1.2,
                free_fall_extra_gravity: 60.0,
                ..default()
            },
            jump: TnuaBuiltinJumpConfig {
                height: 200.0,
                shorten_extra_gravity: 2.0, // low, a box only holds jump for one frame
                ..default()
            },
        }),
        flyer: control_scheme_configs.add(NPCControlSchemeConfig {
            basis: TnuaBuiltinWalkConfig {
                speed: 150.0,
                acceleration: 450.0,
                air_acceleration: 0.0,
                float_height: 0.0,
                cling_distance: 0.0,
                spring_strength: 0.0,
                spring_dampening: 0.0,
                free_fall_extra_gravity: 0.0,
                ..default()
            },
            jump: TnuaBuiltinJumpConfig {
                height: 200.0,
                shorten_extra_gravity: 2.0,
                ..default()
            },
        }),
    });
}

pub fn spawn_box(commands: &mut Commands, controllers: &BoxControllers, map: &TiledMap, kind: BoxKind) {
    let Some(spawn_point) = map.points("spawn").choose(&mut rand::rng()) else {
        return;
    };
    let position = spawn_point + Vec2::Y * (BOX_SIZE.y / 2.0 + WALKER_FLOAT_HEIGHT);
    let locomotion = kind.locomotion();
    let mut entity_commands = commands.spawn((
        kind,
        Sprite::from_color(kind.color(), BOX_SIZE),
        Transform::from_translation(position.extend(0.5)),
        RigidBody::Dynamic,
        LockedAxes::ROTATION_LOCKED,
        Collider::rectangle(BOX_SIZE.x, BOX_SIZE.y),
        CollisionLayers::new([LayerNames::Body], [LayerNames::Default]),
        Friction::ZERO.with_combine_rule(CoefficientCombine::Min),
        Restitution::ZERO.with_combine_rule(CoefficientCombine::Max),
        TnuaNotPlatform,
    ));
    entity_commands.insert((
        NPCBody {
            size: BOX_SIZE,
            path_clearance: PATH_CLEARANCE,
        },
        locomotion,
        NPCPath::default(),
        GPUPathfindingEntity::default(),
        GPUPathfindingOutput::default(),
    )).insert((
        TnuaController::<NPCControlScheme>::default(),
        TnuaAvian2dSensorShape(Collider::rectangle(BOX_SIZE.x - 0.1, BOX_SIZE.y - 0.1)),
        TnuaGhostOverwrites::<NPCControlScheme>::default(),
        TnuaSimpleFallThroughPlatformsHelper::default(),
    ));
    match locomotion {
        NPCLocomotionType::Grounded => entity_commands.insert((
            GroundedTag::default(),
            GravityScale(1.5),
            TnuaConfig::<NPCControlScheme>(controllers.walker.clone()),
        )),
        NPCLocomotionType::Flying => entity_commands.insert((
            FlyingTag,
            GravityScale(0.0),
            TnuaConfig::<NPCControlScheme>(controllers.flyer.clone()),
        )),
    };
    if kind.chases() {
        entity_commands.insert(EnemyAggroActionTag);
    } else {
        entity_commands.insert((NPCWanderActionTag::default(), NPCAnchor(position)));
    }
}
