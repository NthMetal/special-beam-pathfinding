@group(0) @binding(0) var<uniform> settings: PathfindingSettings;
@group(0) @binding(1) var<storage, read> chunk_indicies_buffer: array<GPUChunkIndices>;
@group(0) @binding(2) var<storage, read> world_collider_buffer: array<GPUColliderAABB>;
@group(0) @binding(3) var<storage, read> world_platform_buffer: array<GPUColliderAABB>;
@group(0) @binding(4) var<storage, read> pathfinding_entity_buffer: array<GPUPathfindingEntity>;
@group(0) @binding(5) var<storage, read_write> visited_buffer: array<vec2<f32>>;
@group(0) @binding(6) var<storage, read_write> pick_buffer: array<GPUSimState>;
@group(0) @binding(7) var<storage, read_write> intermediate_output_buffer: array<GPUSimState>;
@group(0) @binding(8) var<storage, read_write> final_output_buffer: array<GPUPathfindingOutput>;

// todo: check naming on some of these (like is final- always final-)

struct PathfindingSettings {
    chunk_indices_length: u32,
    collider_buffer_length: u32,
    platform_buffer_length: u32,
    intermediate_buffer_length: u32,
    targets_buffer_length: u32,
}
struct GPUColliderAABB {
    min: vec2<f32>,
    max: vec2<f32>,
}
struct GPUPathfindingEntity {
    entity_id: u32,
    skip: u32,
    target_position: vec2<f32>,
    locomotion: u32,
    walk_speed: f32,
    walk_acceleration: f32,
    jump_velocity: f32,
    gravity: f32,
    float_height: f32,
    initial_velocity: vec2<f32>,
    collider: GPUColliderAABB,
}

struct GPUSimState {
    score_modifier: f32,
    line_of_sight: u32,
    position: vec2<f32>,
    velocity: vec2<f32>,
    grounded: u32,
    on_platform: u32,
    dropping_through: u32,
    distance_traveled: f32,
    last_waypoint_index: u32,
    completed: u32,
    current_action: u32,
    parent_index: u32,
}

struct GPUPathWaypoint {
    position: vec2<f32>,
    action: u32,
    flags: u32,
}
struct GPUPathfindingOutput {
    entity_id: u32,
    current_pick_offset: u32,
    current_visited_offset: u32,
    waypoints_length: u32,
    completed_early: u32,
    target_position: vec2<f32>,
    waypoints: array<GPUPathWaypoint, TOTAL_NODES>,
}

struct GPUChunkIndices {
    chunk_coordinate: vec2<u32>,
    colliders_start_stop: vec2<u32>,
    platforms_start_stop: vec2<u32>,
}

const CHUNK_SIZE: u32 = 512;

const BEAM_WIDTH: u32 = 5;
const ACTION_COUNT: u32 = 5;
const WORKGROUP_SIZE: u32 = BEAM_WIDTH * ACTION_COUNT;
const EXPANSION_GROUPS: u32 = 20;
const NODES_PER_EXPANSION_GROUP: u32 = 2;
const TOTAL_NODES: u32 = EXPANSION_GROUPS * NODES_PER_EXPANSION_GROUP;

const TICK_DT: f32 = 1.0 / 30.0;
const PHYSICS_STEPS_PER_NODE: u32 = 8u;

const TARGET_DISTANCE_SQUARED: f32 = 32.0 * 32.0;
const DISTANCE_TRAVELED_BONUS: f32 = 4.0;
const LOS_BLOCKED_MULTIPLIER: f32 = 8.0;
const VISITED_REGION_SIZE: f32 = 32.0;
const VISITED_PENALTY: f32 = 2000000.0;
const NEARBY_NODE_DISTANCE_SQ: f32 = 24.0 * 24.0;
const NEARBY_NODE_PENALTY: f32 = 2000000.0;

const LOS_MAX_STEPS: u32 = 8u;

const LOCOMOTION_GROUNDED: u32 = 0u;
const LOCOMOTION_FLYING: u32 = 1u;

fn score(sim_state: GPUSimState, pathfind_entity: GPUPathfindingEntity, entity_index: u32, self_local_index: u32) -> f32 {
    var ranking_score = distance_squared(sim_state, pathfind_entity) - DISTANCE_TRAVELED_BONUS * sim_state.distance_traveled;
    if (sim_state.line_of_sight == 0u) {
        ranking_score = ranking_score * LOS_BLOCKED_MULTIPLIER;
    }
    ranking_score = visited_adjusted_score(ranking_score, entity_index, sim_state.position);
    if (min_distance_sq_to_others(entity_index, self_local_index, sim_state.position) <= NEARBY_NODE_DISTANCE_SQ) {
        ranking_score = ranking_score + NEARBY_NODE_PENALTY;
    }
    return ranking_score;
}

fn distance_squared(sim_state: GPUSimState, pathfind_entity: GPUPathfindingEntity) -> f32 {
    let current_position = sim_state.position;
    let target_position = pathfind_entity.target_position;
    let delta = current_position - target_position;
    let distance_squared = dot(delta, delta);
    return distance_squared;
}

fn visited_adjusted_score(raw_score: f32, entity_index: u32, candidate_position: vec2<f32>) -> f32 {
    if (is_region_visited(entity_index, candidate_position)) {
        return raw_score + VISITED_PENALTY;
    }
    return raw_score;
}

fn region_key(position: vec2<f32>) -> vec2<f32> {
    return floor(position / VISITED_REGION_SIZE);
}

fn is_region_visited(entity_index: u32, position: vec2<f32>) -> bool {
    let key = region_key(position);
    let base = entity_index * TOTAL_NODES;
    let count = final_output_buffer[entity_index].current_visited_offset;
    for (var i = 0u; i < count; i = i + 1u) {
        if (all(visited_buffer[base + i] == key)) {
            return true;
        }
    }
    return false;
}

fn mark_region_visited(entity_index: u32, position: vec2<f32>) {
    let key = region_key(position);
    if (is_region_visited(entity_index, position)) {
        return;
    }
    let count = final_output_buffer[entity_index].current_visited_offset;
    if (count >= TOTAL_NODES) {
        return;
    }
    let base = entity_index * TOTAL_NODES;
    visited_buffer[base + count] = key;
    final_output_buffer[entity_index].current_visited_offset = count + 1u;
}

fn min_distance_sq_to_others(entity_index: u32, self_local_index: u32, position: vec2<f32>) -> f32 {
    var min_dist_sq = 3.4e38;
    for (var i = 0u; i < WORKGROUP_SIZE; i = i + 1u) {
        if (i == self_local_index) {
            continue;
        }
        let other = intermediate_output_buffer[(entity_index * WORKGROUP_SIZE) + i];
        if (other.score_modifier == 0.0) {
            continue; // pruned/invalid candidate, ignore
        }
        let delta = position - other.position;
        let d = dot(delta, delta);
        if (d < min_dist_sq) {
            min_dist_sq = d;
        }
    }
    return min_dist_sq;
}

fn collider_center(collider_aabb: GPUColliderAABB) -> vec2<f32> {
    return (collider_aabb.min + collider_aabb.max) / 2.0;
}

fn waypoint_from_sim_state(sim_state: GPUSimState) -> GPUPathWaypoint {
    var waypoint: GPUPathWaypoint;
    waypoint.position = sim_state.position;
    waypoint.action = sim_state.current_action;
    // bit 0 written, bit 1 grounded
    waypoint.flags = 1u | (sim_state.grounded << 1u);
    return waypoint;
}
