use bevy::prelude::*;
use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};

use crate::demo::behaviour::chase::EnemyAggroActionTag;
use crate::demo::behaviour::wander::{NPCWanderActionTag, WanderLeg};
use crate::demo::boxes::BoxKind;
use crate::demo::controls::DemoControls;
use crate::demo::movement::body::NPCBody;
use crate::demo::movement::route::NPCPath;
use crate::demo::player::Player;

const DESTINATION_HALF_SIZE: f32 = 8.0;

pub struct RouteGizmosPlugin;
impl Plugin for RouteGizmosPlugin {
    fn build(&self, app: &mut App) {
        app
            .add_systems(Update, (
                draw_enemy_paths,
                draw_destinations,
            ).run_if(|controls: Res<DemoControls>| controls.show_routes))
        ;
    }
}

fn draw_destinations(
    mut gizmos: Gizmos,
    player: Single<&Transform, With<Player>>,
    chasers: Query<&BoxKind, With<EnemyAggroActionTag>>,
    wanderers: Query<(&BoxKind, &NPCWanderActionTag)>,
) {
    let player_position = player.translation.xy();
    for kind in &chasers {
        gizmos.cross_2d(player_position, DESTINATION_HALF_SIZE, kind.color());
    }
    for (kind, wander) in &wanderers {
        let (WanderLeg::Planning(destination) | WanderLeg::Walking(destination)) = wander.leg else {
            continue;
        };
        gizmos.cross_2d(destination, DESTINATION_HALF_SIZE, kind.color());
    }
}

pub fn action_color(action_id: u32) -> Color {
    match action_id {
        0 => Color::srgb(1.0, 0.0, 0.0),
        1 => Color::srgb(0.0, 0.0, 1.0),
        2 => Color::srgb(1.0, 1.0, 0.0),
        3 => Color::srgb(0.0, 1.0, 1.0),
        4 => Color::srgb(0.0, 1.0, 0.0),
        _ => Color::BLACK,
    }
}

pub(crate) fn draw_enemy_paths(
    mut gizmos: Gizmos,
    enemy_query: Query<(Entity, &NPCBody, &Transform, &NPCPath)>,
) {
    for (entity, enemy_body, transform, path) in &enemy_query {
        if path.steps.is_empty() {
            continue;
        }

        let mut rng = StdRng::seed_from_u64(entity.to_bits());

        let hue = rng.random_range(0.0..360.0);
        let saturation = rng.random_range(0.7..1.0);

        let mut prev = enemy_body.path_position(transform.translation.truncate());

        let mut skipped_first = false;
        for step in &path.steps {
            if !skipped_first {
                skipped_first = true;
                continue;
            }
            let lightness = rng.random_range(0.35..0.75);
            let color = Color::hsl(hue, saturation, lightness);

            gizmos.line_2d(prev, step.position, color);
            prev = step.position;

            gizmos.circle_2d(step.position, 6.0, action_color(step.action_id));
        }
    }
}
