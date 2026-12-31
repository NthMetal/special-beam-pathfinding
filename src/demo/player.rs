use avian2d::prelude::*;
use bevy::input::InputSystems;
use bevy::prelude::*;
use bevy_tnua::builtins::{TnuaBuiltinJumpConfig, TnuaBuiltinWalkConfig};
use bevy_tnua::control_helpers::TnuaSimpleFallThroughPlatformsHelper;
use bevy_tnua::prelude::{TnuaBuiltinJump, TnuaBuiltinWalk, TnuaController, TnuaControllerPlugin};
use bevy_tnua::{TnuaConfig, TnuaGhostOverwrites, TnuaGhostSensor, TnuaNotPlatform, TnuaScheme, TnuaSensorsEntities, TnuaUserControlsSystems};
// use bevy_tnua_avian2d::TnuaAvian2dSensorShape;
use crate::avian_tnua_integration::TnuaAvian2dSensorShape;

use crate::demo::map::TiledMap;
use crate::physics::GRAVITY;
use crate::physics::LayerNames;

const PLAYER_SIZE: Vec2 = Vec2::new(24.0, 48.0);
const PLAYER_COLOR: Color = Color::srgb(0.2, 0.4, 1.0);
// has to clear the 1.49 collision margin or contacts fight the spring
const FLOAT_HEIGHT: f32 = 2.05;

const LEFT_KEYS: [KeyCode; 2] = [KeyCode::KeyA, KeyCode::ArrowLeft];
const RIGHT_KEYS: [KeyCode; 2] = [KeyCode::KeyD, KeyCode::ArrowRight];
const DOWN_KEYS: [KeyCode; 2] = [KeyCode::KeyS, KeyCode::ArrowDown];
const JUMP_KEY: KeyCode = KeyCode::Space;

#[derive(Component)]
pub struct Player;

#[derive(TnuaScheme)]
#[scheme(basis = TnuaBuiltinWalk)]
enum PlayerControlScheme {
    Jump(TnuaBuiltinJump),
}

// a frame can run zero or several fixed steps, so the press is kept until one reads it
#[derive(Resource, Default)]
struct DropPressed(bool);

pub struct PlayerPlugin;
impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app
            .add_plugins(TnuaControllerPlugin::<PlayerControlScheme>::new(FixedUpdate))
            .init_resource::<DropPressed>()
            .add_systems(Startup, spawn_player)
            .add_systems(PreUpdate, keep_drop_press.after(InputSystems))
            .add_systems(FixedUpdate, control_player.in_set(TnuaUserControlsSystems))
        ;
    }
}

pub fn player_start(map: &TiledMap) -> Option<Vec2> {
    let start = map.points("player").next()?;
    Some(start + Vec2::Y * (PLAYER_SIZE.y / 2.0 + FLOAT_HEIGHT))
}

fn spawn_player(
    mut commands: Commands,
    mut control_scheme_configs: ResMut<Assets<PlayerControlSchemeConfig>>,
    map: Res<TiledMap>,
) {
    let Some(position) = player_start(&map) else {
        return;
    };
    commands.spawn((
        Player,
        Sprite::from_color(PLAYER_COLOR, PLAYER_SIZE),
        Transform::from_translation(position.extend(1.0)),
        RigidBody::Dynamic,
        Collider::rectangle(PLAYER_SIZE.x, PLAYER_SIZE.y),
        CollisionMargin(1.49),
        LockedAxes::ROTATION_LOCKED,
        Friction::ZERO.with_combine_rule(CoefficientCombine::Min),
        Restitution::ZERO.with_combine_rule(CoefficientCombine::Min),
        GravityScale(1.5),
        CollisionLayers::new([LayerNames::Body], [LayerNames::Default]),
    )).insert((
        TnuaController::<PlayerControlScheme>::default(),
        TnuaConfig::<PlayerControlScheme>(control_scheme_configs.add(PlayerControlSchemeConfig {
            basis: TnuaBuiltinWalkConfig {
                float_height: FLOAT_HEIGHT,
                acceleration: 450.0,
                air_acceleration: 450.0,
                speed: 150.0,
                spring_strength: 4000.0,
                spring_dampening: 1.0,
                cling_distance: 1.0,
                ..default()
            },
            jump: TnuaBuiltinJumpConfig {
                height: 200.0,
                shorten_extra_gravity: GRAVITY * 2.0,
                ..default()
            },
        })),
        TnuaAvian2dSensorShape(Collider::rectangle(PLAYER_SIZE.x - 0.1, PLAYER_SIZE.y - 0.1)),
        TnuaGhostOverwrites::<PlayerControlScheme>::default(),
        TnuaSimpleFallThroughPlatformsHelper::default(),
        TnuaNotPlatform,
    ));
}

fn keep_drop_press(keyboard: Res<ButtonInput<KeyCode>>, mut drop_pressed: ResMut<DropPressed>) {
    if keyboard.any_just_pressed(DOWN_KEYS) || keyboard.just_pressed(JUMP_KEY) {
        drop_pressed.0 = true;
    }
}

fn control_player(
    mut query: Query<(
        &mut TnuaController<PlayerControlScheme>,
        &TnuaSensorsEntities<PlayerControlScheme>,
        &mut TnuaGhostOverwrites<PlayerControlScheme>,
        &mut TnuaSimpleFallThroughPlatformsHelper,
    )>,
    sensors_query: Query<&TnuaGhostSensor>,
    keyboard: Res<ButtonInput<KeyCode>>,
    mut drop_pressed: ResMut<DropPressed>,
) {
    let drop_just_pressed = std::mem::take(&mut drop_pressed.0);
    for (mut controller, tnua_sensors, mut ghost_overwrite, mut fall_through_helper) in query.iter_mut() {
        let Some(ghost_sensor) = tnua_sensors.ground.and_then(|e| sensors_query.get(e).ok()) else {
            continue;
        };
        let left = keyboard.any_pressed(LEFT_KEYS);
        let right = keyboard.any_pressed(RIGHT_KEYS);
        let down = keyboard.any_pressed(DOWN_KEYS);
        let jump = keyboard.pressed(JUMP_KEY);

        controller.initiate_action_feeding();
        let mut fall_handle = fall_through_helper.with(&mut ghost_overwrite.ground, ghost_sensor, -100.0);
        if down && jump {
            fall_handle.try_falling(drop_just_pressed);
        } else {
            fall_handle.dont_fall();
        }

        let mut direction = Vec3::ZERO;
        if left {
            direction -= Vec3::X;
        }
        if right {
            direction += Vec3::X;
        }
        controller.basis = TnuaBuiltinWalk {
            desired_motion: direction,
            ..Default::default()
        };

        if jump && !down {
            controller.action(PlayerControlScheme::Jump(TnuaBuiltinJump::default()));
        }
    }
}
