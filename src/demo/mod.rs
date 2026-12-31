use bevy::prelude::*;

mod behaviour;
mod boxes;
mod controls;
mod map;
mod movement;
mod player;
mod route_gizmos;

pub struct DemoPlugin;
impl Plugin for DemoPlugin {
    fn build(&self, app: &mut App) {
        app
            .add_plugins((
                map::MapPlugin,
                player::PlayerPlugin,
                movement::NPCMovementPlugin,
                boxes::BoxesPlugin,
                behaviour::chase::EnemyBehaviorAggroPlugin,
                behaviour::wander::NPCBehaviorWanderPlugin,
                controls::ControlsPlugin,
                route_gizmos::RouteGizmosPlugin,
            ))
        ;
    }
}
