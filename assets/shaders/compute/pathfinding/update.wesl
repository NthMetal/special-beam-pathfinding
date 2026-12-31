import super::shared::{
    GPUColliderAABB, GPUPathfindingEntity, GPUSimState,
    WORKGROUP_SIZE, TICK_DT, PHYSICS_STEPS_PER_NODE,
    LOCOMOTION_FLYING,
    settings,
    world_collider_buffer,
    world_platform_buffer,
    pathfinding_entity_buffer,
    intermediate_output_buffer,
    final_output_buffer,
};

@compute @workgroup_size(WORKGROUP_SIZE, 1, 1)
fn update(
    @builtin(workgroup_id) workgroup_id: vec3<u32>,
    @builtin(local_invocation_index) local_index: u32,
) {
    let entity_index = workgroup_id.x;
    if final_output_buffer[entity_index].completed_early == 1u {
        return;
    }
    let intermediate_index = (entity_index * WORKGROUP_SIZE) + local_index;
    var state = intermediate_output_buffer[intermediate_index];
    if state.completed == 1u || state.score_modifier == 0.0 {
        return;
    }

    let pathfinding_entity = pathfinding_entity_buffer[entity_index];
    for (var step = 0u; step < PHYSICS_STEPS_PER_NODE; step = step + 1u) {
        if pathfinding_entity.locomotion == LOCOMOTION_FLYING {
            state = update_flying(state, pathfinding_entity);
        } else {
            state = update_grounded(state, pathfinding_entity);
        }
    }
    state.line_of_sight = select(0u, 1u, has_line_of_sight(state.position, pathfinding_entity.target_position));
    intermediate_output_buffer[intermediate_index] = state;
}

fn update_grounded(state_in: GPUSimState, pathfinding_entity: GPUPathfindingEntity) -> GPUSimState {
    var state = state_in;
    let action = state.current_action;
    var direction = 0.0;
    if action == 0u || action == 3u {
        direction = -1.0;
    } else if action == 1u || action == 4u {
        direction = 1.0;
    }
    let max_change = pathfinding_entity.walk_acceleration * TICK_DT;
    state.velocity.x += clamp(direction * pathfinding_entity.walk_speed - state.velocity.x, -max_change, max_change);
    if (action == 3u || action == 4u) && state.grounded == 1u {
        state.velocity.y = pathfinding_entity.jump_velocity;
    }
    state.velocity.y -= pathfinding_entity.gravity * TICK_DT;

    let delta = state.velocity * TICK_DT;
    let moved = move_body(state.position, delta, pathfinding_entity, action != 2u);
    state.position += moved;
    state.velocity = select(state.velocity, vec2<f32>(0.0), moved != delta);
    state.grounded = select(0u, 1u, moved.y > delta.y);
    state.distance_traveled += abs(moved.x);
    return state;
}

fn update_flying(state_in: GPUSimState, pathfinding_entity: GPUPathfindingEntity) -> GPUSimState {
    var state = state_in;
    var direction = vec2<f32>(0.0, 0.0);
    switch state.current_action {
        case 0u: { direction = vec2<f32>(-1.0, 0.0); }
        case 1u: { direction = vec2<f32>(1.0, 0.0); }
        case 2u: { direction = vec2<f32>(0.0, -1.0); }
        case 3u: { direction = vec2<f32>(0.0, 1.0); }
        default: {}
    }
    let max_change = vec2<f32>(pathfinding_entity.walk_acceleration * TICK_DT);
    state.velocity += clamp(direction * pathfinding_entity.walk_speed - state.velocity, -max_change, max_change);

    let delta = state.velocity * TICK_DT;
    let moved = move_body(state.position, delta, pathfinding_entity, false);
    state.position += moved;
    state.velocity = select(state.velocity, vec2<f32>(0.0), moved != delta);
    state.distance_traveled += length(moved);
    return state;
}

fn move_body(position: vec2<f32>, delta: vec2<f32>, pathfinding_entity: GPUPathfindingEntity, land_on_platforms: bool) -> vec2<f32> {
    let half_size = (pathfinding_entity.collider.max - pathfinding_entity.collider.min) / 2.0;
    let clearance = pathfinding_entity.float_height;
    let moved_x = move_axis(GPUColliderAABB(position - half_size, position + half_size), 0u, delta.x, clearance, false);
    let across = position + vec2<f32>(moved_x, 0.0);
    let moved_y = move_axis(GPUColliderAABB(across - half_size, across + half_size), 1u, delta.y, clearance, land_on_platforms && delta.y < 0.0);
    return vec2<f32>(moved_x, moved_y);
}

fn move_axis(body: GPUColliderAABB, axis: u32, delta: f32, clearance: f32, platforms: bool) -> f32 {
    var moved = delta;
    for (var i = 0u; i < settings.collider_buffer_length; i = i + 1u) {
        moved = clip(body, world_collider_buffer[i], axis, moved, clearance);
    }
    if platforms {
        for (var i = 0u; i < settings.platform_buffer_length; i = i + 1u) {
            moved = clip(body, world_platform_buffer[i], axis, moved, clearance);
        }
    }
    return moved;
}

fn clip(body: GPUColliderAABB, obstacle: GPUColliderAABB, axis: u32, delta: f32, clearance: f32) -> f32 {
    let across = 1u - axis;
    if obstacle.min[across] >= body.max[across] - clearance || obstacle.max[across] <= body.min[across] + clearance {
        return delta;
    }
    var gap = body.min[axis] - obstacle.max[axis];
    if delta > 0.0 {
        gap = obstacle.min[axis] - body.max[axis];
    }
    if gap < -clearance {
        return delta;
    }
    let room = max(gap - clearance, 0.0);
    return clamp(delta, -room, room);
}

fn has_line_of_sight(start: vec2<f32>, end: vec2<f32>) -> bool {
    for (var i = 0u; i < settings.collider_buffer_length; i = i + 1u) {
        if segment_intersects_aabb(start, end, world_collider_buffer[i]) {
            return false;
        }
    }
    return true;
}

fn segment_intersects_aabb(start: vec2<f32>, end: vec2<f32>, aabb: GPUColliderAABB) -> bool {
    var t_min = 0.0;
    var t_max = 1.0;
    for (var axis = 0u; axis < 2u; axis = axis + 1u) {
        let d = end[axis] - start[axis];
        if abs(d) < 0.0001 {
            if start[axis] < aabb.min[axis] || start[axis] > aabb.max[axis] {
                return false;
            }
            continue;
        }
        let t1 = (aabb.min[axis] - start[axis]) / d;
        let t2 = (aabb.max[axis] - start[axis]) / d;
        t_min = max(t_min, min(t1, t2));
        t_max = min(t_max, max(t1, t2));
    }
    return t_min <= t_max;
}
