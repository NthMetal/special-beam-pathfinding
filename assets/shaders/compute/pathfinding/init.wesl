import super::shared::{
    ACTION_COUNT, WORKGROUP_SIZE, TOTAL_NODES,
    collider_center,
    settings,
    pathfinding_entity_buffer,
    intermediate_output_buffer,
    final_output_buffer,
};

@compute @workgroup_size(32, 1, 1)
fn init(
    @builtin(workgroup_id) workgroup_id: vec3<u32>,
    @builtin(local_invocation_id) local_id: vec3<u32>,
) {
    let entity_index = workgroup_id.x;
    let thread_index = local_id.x;
    if thread_index >= WORKGROUP_SIZE {
        return;
    }
    let pathfinding_entity = pathfinding_entity_buffer[entity_index];
    let intermediate_index = (entity_index * WORKGROUP_SIZE) + thread_index;

    let action = thread_index / ACTION_COUNT;
    let action_index = thread_index % ACTION_COUNT;

    let initial_position = collider_center(pathfinding_entity.collider);
    intermediate_output_buffer[intermediate_index].position = initial_position;
    intermediate_output_buffer[intermediate_index].velocity = pathfinding_entity.initial_velocity;
    intermediate_output_buffer[intermediate_index].grounded = 1u;
    intermediate_output_buffer[intermediate_index].on_platform = 0u;
    intermediate_output_buffer[intermediate_index].dropping_through = 0u;
    intermediate_output_buffer[intermediate_index].last_waypoint_index = 0u;
    intermediate_output_buffer[intermediate_index].distance_traveled = 0.0;
    intermediate_output_buffer[intermediate_index].completed = 0;
    intermediate_output_buffer[intermediate_index].current_action = action;
    if action_index == 0u {
        intermediate_output_buffer[intermediate_index].score_modifier = 1.0;
    }
    if thread_index == 0u {
        final_output_buffer[entity_index].entity_id = pathfinding_entity.entity_id;
        final_output_buffer[entity_index].current_pick_offset = 0u;
        final_output_buffer[entity_index].waypoints_length = 0u;
        final_output_buffer[entity_index].completed_early = 0u;
        final_output_buffer[entity_index].current_visited_offset = 0u;
        for (var w = 0u; w < TOTAL_NODES; w = w + 1u) {
            final_output_buffer[entity_index].waypoints[w].position = vec2<f32>(0.0, 0.0);
            final_output_buffer[entity_index].waypoints[w].action = 0u;
            final_output_buffer[entity_index].waypoints[w].flags = 0u;
        }
    }
    // clear outputs past the targets, or readback applies them as stale routes
    if entity_index == 0u && thread_index == 0u {
        for (var stale = settings.targets_buffer_length; stale < arrayLength(&final_output_buffer); stale = stale + 1u) {
            final_output_buffer[stale].entity_id = 0u;
            final_output_buffer[stale].waypoints_length = 0u;
        }
    }
}
