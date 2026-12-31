use std::collections::VecDeque;
use std::time::Duration;

use bevy::prelude::*;

use crate::demo::movement::control_scheme::NPCLocomotionType;
use crate::demo::movement::grounded::NPCGroundedPathfindAction;
use crate::pathfinding::gpu::{GPUColliderAABB, GPUPathfindingEntity, GPUPathfindingOutput, WAYPOINT_GROUNDED, WAYPOINT_WRITTEN};
use crate::physics::TILE_SIZE;

pub const TARGET_DISTANCE_REACHED_SQUARED: f32 = 32.0 * 32.0;
pub const SHORTCUT_MIN_LOOKAHEAD: usize = 5;
pub const SHORTCUT_DISTANCE_SQUARED: f32 = 32.0 * 32.0;
pub const STUCK_RETRIES: u32 = 2;

#[derive(Debug, Clone, Copy, Reflect)]
pub struct NPCPathStep {
    pub position: Vec2,
    pub action_id: u32,
    pub grounded: bool,
}

#[derive(Component, Debug, Clone, Default, Reflect)]
pub struct NPCPath {
    pub steps: Vec<NPCPathStep>,
    pub movement_steps: VecDeque<NPCPathStep>,
    pub has_complete_path_to_target: bool,
    pub target_tile: UVec2,
    pub step_timeout: Timer,
    pub path_timeout: Timer,
    pub retries: u32,
    pub fewest_left: Option<usize>,
}
impl NPCPath {
    pub fn toward(steps: Vec<NPCPathStep>, target: Vec2) -> Self {
        Self {
            has_complete_path_to_target: steps.last().is_some_and(|step| {
                step.position.distance_squared(target) < TARGET_DISTANCE_REACHED_SQUARED
            }),
            target_tile: (target / TILE_SIZE).floor().as_uvec2(),
            step_timeout: Timer::from_seconds(1.0, TimerMode::Once),
            path_timeout: Timer::from_seconds(steps.len() as f32 / 2.0, TimerMode::Once),
            movement_steps: steps.clone().into(),
            steps,
            ..Default::default()
        }
    }

    pub fn next_step(&mut self, bounds: GPUColliderAABB, delta: Duration) -> Option<NPCPathStep> {
        if self.movement_steps.is_empty() { return None; }
        self.step_timeout.tick(delta);
        self.path_timeout.tick(delta);
        if self.path_timeout.is_finished() {
            self.movement_steps.clear();
            return None;
        }
        if self.step_timeout.is_finished() {
            self.back_up();
        }
        self.skip_ahead((bounds.min + bounds.max) / 2.0);
        self.drop_reached(bounds);
        let left = self.movement_steps.len();
        if self.fewest_left.is_none_or(|fewest| left < fewest) {
            self.fewest_left = Some(left);
            self.retries = 0;
        }
        self.movement_steps.front().copied()
    }

    pub fn back_up(&mut self) {
        self.retries += 1;
        if self.retries > STUCK_RETRIES {
            self.movement_steps.clear();
            return;
        }
        let walked = self.steps.len() - self.movement_steps.len();
        if let Some(previous) = walked.checked_sub(1) {
            self.movement_steps.push_front(self.steps[previous]);
        }
        self.step_timeout.reset();
    }

    pub fn skip_ahead(&mut self, center: Vec2) {
        let furthest_close = self.movement_steps.iter()
            .enumerate()
            .skip(SHORTCUT_MIN_LOOKAHEAD)
            .filter(|(_, step)| step.position.distance_squared(center) <= SHORTCUT_DISTANCE_SQUARED)
            .map(|(index, _)| index)
            .last();
        if let Some(index) = furthest_close {
            self.movement_steps.drain(0..index);
            self.step_timeout.reset();
        }
    }

    pub fn drop_reached(&mut self, bounds: GPUColliderAABB) {
        while let Some(step) = self.movement_steps.front() {
            let inside = step.position.distance_squared(step.position.clamp(bounds.min, bounds.max)) < 1.0;
            if !inside { break; }
            self.movement_steps.pop_front();
            self.step_timeout.reset();
        }
    }
}

pub fn output_to_npc_steps(pathfinding_output: &GPUPathfindingOutput, pathfinding_entity: &GPUPathfindingEntity) -> Option<Vec<NPCPathStep>> {
    if pathfinding_entity.skip == 1u32 { return None; }
    let valid_len = pathfinding_output.waypoints_length as usize;
    if valid_len == 0 { return None; }
    let mut path_steps = vec![];

    for waypoint in pathfinding_output.waypoints[..valid_len].iter().rev() {
        if waypoint.flags & WAYPOINT_WRITTEN == 0 {
            continue;
        }
        path_steps.push(NPCPathStep {
            position: waypoint.position,
            action_id: waypoint.action,
            grounded: waypoint.flags & WAYPOINT_GROUNDED != 0,
        });
    }
    // the npc has usually passed the first step by now, but a jump or drop still has to happen
    let grounded = pathfinding_entity.locomotion == NPCLocomotionType::Grounded as u32;
    let starts_with_jump_or_drop = grounded && path_steps.first()
        .and_then(|step| NPCGroundedPathfindAction::from_id(step.action_id))
        .is_some_and(|action| !action.is_walk());
    if !path_steps.is_empty() && !starts_with_jump_or_drop {
        path_steps.remove(0);
    }

    return Some(path_steps);
}
