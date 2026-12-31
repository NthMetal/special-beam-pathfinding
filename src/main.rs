use bevy::prelude::*;
use bevy::window::WindowResolution;

mod avian_tnua_integration;
mod demo;
mod pathfinding;
mod physics;

fn main() {
    App::new()
        .add_plugins((
            DefaultPlugins.set(WindowPlugin {
                primary_window: Some(Window {
                    title: "Pathfinding demo".into(),
                    resolution: WindowResolution::new(1280, 720),
                    resizable: false,
                    ..default()
                }),
                ..default()
            }),
            physics::PhysicsSetupPlugin,
            pathfinding::planner::PathfindingPlugin,
            demo::DemoPlugin,
        ))
        .run();
}
