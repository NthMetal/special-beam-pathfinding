use std::ops::Range;

use bevy::prelude::*;
use bevy::time::common_conditions::paused;
use rand::RngExt;

use crate::demo::movement::control_scheme::NPCLocomotionType;
use crate::demo::movement::body::NPCBody;
use crate::demo::movement::route::TARGET_DISTANCE_REACHED_SQUARED;
use crate::demo::movement::route::{NPCPath, output_to_npc_steps};
use crate::demo::movement::request::NPCPathfindingSystemParam;
use crate::pathfinding::gpu::{GPUPathfindingEntity, GPUPathfindingOutput};

pub const WANDER_RADIUS: f32 = 300.0;
pub const WANDER_MIN_DISTANCE: f32 = 64.0;
pub const WANDER_SCAN_STEP: f32 = 16.0;
pub const WANDER_STROLL_SECONDS: Range<f32> = 3.0..8.0;
pub const WANDER_REST_SECONDS: Range<f32> = 1.0..2.5;
pub const WANDER_PLANNING_SECONDS: f32 = 3.0;

pub struct NPCBehaviorWanderPlugin;
impl Plugin for NPCBehaviorWanderPlugin {
    fn build(&self, app: &mut App) {
        app
            .add_systems(Update, (
                plan_wander_legs,
                follow_wander_legs,
            ).chain().run_if(not(paused)))
        ;
    }
}

#[derive(Component, Clone, Copy, Debug)]
pub struct NPCAnchor(pub Vec2);

#[derive(Component)]
pub struct NPCWanderActionTag {
    pub leg: WanderLeg,
    pub timer: Timer,
    pub heading: f32,
    pub stroll: f32,
    pub stalled: bool,
}
impl Default for NPCWanderActionTag {
    fn default() -> Self {
        Self {
            leg: WanderLeg::Resting,
            timer: Timer::default(),
            heading: if rand::random::<bool>() { 1.0 } else { -1.0 },
            stroll: rand::rng().random_range(WANDER_STROLL_SECONDS),
            stalled: false,
        }
    }
}
impl NPCWanderActionTag {
    pub fn next_leg(&mut self) {
        self.leg = WanderLeg::Resting;
        if self.stroll > 0.0 {
            self.timer = Timer::default();
            return;
        }
        let mut rng = rand::rng();
        self.timer = Timer::from_seconds(rng.random_range(WANDER_REST_SECONDS), TimerMode::Once);
        self.stroll = rng.random_range(WANDER_STROLL_SECONDS);
    }

    pub fn turn_back(&mut self) {
        self.heading = -self.heading;
        if self.stalled {
            self.stroll = 0.0;
        }
        self.stalled = !self.stalled;
        self.next_leg();
    }

    pub fn next_destination(&mut self, npc_pathfinding: &NPCPathfindingSystemParam, npc_entity: Entity, anchor: Vec2, position: Vec2) -> Option<Vec2> {
        if (position.x - anchor.x) * self.heading > WANDER_RADIUS {
            self.heading = -self.heading;
        }
        let reach = npc_pathfinding.climb_reach(npc_entity)?;
        let mut rng = rand::rng();
        let mut distance = rng.random_range(WANDER_MIN_DISTANCE..WANDER_RADIUS);
        while distance >= WANDER_MIN_DISTANCE {
            let from = Vec2::new(position.x + self.heading * distance, position.y);
            // below too, or it only ever finds the floor it's standing on
            let rise = rng.random_range(-reach..=reach);
            if let Some(spot) = npc_pathfinding.footing(npc_entity, from, rise, reach) {
                return Some(spot);
            }
            distance -= WANDER_SCAN_STEP;
        }
        None
    }
}

#[derive(Clone, Copy)]
pub enum WanderLeg {
    Resting,
    Planning(Vec2),
    Walking(Vec2),
}

pub fn anywhere_near(anchor: Vec2) -> Vec2 {
    let mut rng = rand::rng();
    let distance = rng.random_range(WANDER_MIN_DISTANCE..WANDER_RADIUS);
    let angle = rng.random_range(0.0..std::f32::consts::TAU);
    anchor + Vec2::new(angle.cos(), angle.sin()) * distance
}

pub fn plan_wander_legs(
    mut npc_query: Query<(
        Entity,
        &NPCAnchor,
        &NPCLocomotionType,
        &Transform,
        &mut GPUPathfindingEntity,
        &mut NPCWanderActionTag,
    )>,
    npc_pathfinding: NPCPathfindingSystemParam,
    time: Res<Time>,
) {
    for (npc_entity, npc_anchor, locomotion, transform, mut pathfinding_entity, mut wander) in npc_query.iter_mut() {
        wander.timer.tick(time.delta());
        match wander.leg {
            WanderLeg::Walking(_) => {
                wander.stroll -= time.delta_secs();
            },
            WanderLeg::Planning(_) => {
                if !wander.timer.is_finished() { continue; }
                *pathfinding_entity = GPUPathfindingEntity::default();
                wander.turn_back();
            },
            WanderLeg::Resting => {
                if !wander.timer.is_finished() { continue; }

                let position = transform.translation.xy();
                let anchor = npc_anchor.0;
                let destination = match locomotion {
                    NPCLocomotionType::Grounded => wander.next_destination(&npc_pathfinding, npc_entity, anchor, position),
                    _ => Some(anywhere_near(anchor)),
                };
                let Some(destination) = destination else {
                    wander.turn_back();
                    continue;
                };
                let Some(request) = npc_pathfinding.get_gpu_pathfinding_entity(npc_entity, Some(destination)) else {
                    wander.turn_back();
                    continue;
                };
                *pathfinding_entity = request;
                wander.leg = WanderLeg::Planning(destination);
                wander.timer = Timer::from_seconds(WANDER_PLANNING_SECONDS, TimerMode::Once);
            },
        }
    }
}

pub fn follow_wander_legs(
    mut npc_query: Query<(
        &NPCBody,
        &Transform,
        &mut NPCPath,
        &mut GPUPathfindingEntity,
        Ref<GPUPathfindingOutput>,
        &mut NPCWanderActionTag,
    )>,
) {
    for (npc_body, transform, mut npc_path, mut pathfinding_entity, pathfinding_output, mut wander) in npc_query.iter_mut() {
        match wander.leg {
            WanderLeg::Resting => {},
            WanderLeg::Planning(destination) => {
                if !pathfinding_output.is_changed() || pathfinding_output.target_position != destination { continue; }
                let Some(steps) = output_to_npc_steps(&pathfinding_output, &pathfinding_entity) else {
                    continue;
                };
                // stop asking, the planner replans every request each cycle
                *pathfinding_entity = GPUPathfindingEntity::default();
                let reaches = steps.last().is_some_and(|step| {
                    step.position.distance_squared(destination) < TARGET_DISTANCE_REACHED_SQUARED
                });
                if !reaches {
                    wander.turn_back();
                    continue;
                }
                *npc_path = NPCPath::toward(steps, destination);
                wander.leg = WanderLeg::Walking(destination);
                wander.stalled = false;
            },
            WanderLeg::Walking(destination) => {
                if !npc_path.movement_steps.is_empty() { continue; }
                let position = npc_body.path_position(transform.translation.xy());
                if position.distance_squared(destination) > TARGET_DISTANCE_REACHED_SQUARED {
                    wander.heading = -wander.heading;
                }
                wander.next_leg();
            },
        }
    }
}
