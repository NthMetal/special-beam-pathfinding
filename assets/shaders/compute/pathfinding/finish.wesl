import super::shared::{
    GPUSimState,
    BEAM_WIDTH, WORKGROUP_SIZE, TOTAL_NODES,
    distance_squared, visited_adjusted_score,
    waypoint_from_sim_state,
    pathfinding_entity_buffer,
    pick_buffer,
    intermediate_output_buffer,
    final_output_buffer,
};

@compute @workgroup_size(1, 1, 1)
fn finish(
    @builtin(workgroup_id) workgroup_id: vec3<u32>,
) {
    let entity_index = workgroup_id.x;
    let pathfinding_entity = pathfinding_entity_buffer[entity_index];
    let entity_pick_base = entity_index * TOTAL_NODES * BEAM_WIDTH;

    var write_cursor = 0u;
    var current_index: u32;

    if (final_output_buffer[entity_index].completed_early == 1u) {
        var completed_state: GPUSimState;
        for (var i = 0u; i < WORKGROUP_SIZE; i = i + 1u) {
            let idx = (entity_index * WORKGROUP_SIZE) + i;
            if (intermediate_output_buffer[idx].completed == 1u) {
                completed_state = intermediate_output_buffer[idx];
                break;
            }
        }
        final_output_buffer[entity_index].waypoints[write_cursor] = waypoint_from_sim_state(completed_state);
        write_cursor += 1u;
        current_index = completed_state.parent_index;
    } else {
        let current_offset = final_output_buffer[entity_index].current_pick_offset;
        let last_group_start = current_offset - BEAM_WIDTH;
        var best_index = 0u;
        var best_score = 3.4e38;
        for (var k = 0u; k < BEAM_WIDTH; k = k + 1u) {
            let pick_index = entity_pick_base + last_group_start + k;
            let candidate = pick_buffer[pick_index];
            let candidate_score = visited_adjusted_score(distance_squared(candidate, pathfinding_entity), entity_index, candidate.position);
            if (candidate_score < best_score) {
                best_score = candidate_score;
                best_index = pick_index;
            }
        }
        current_index = best_index;
    }

    loop {
        let state = pick_buffer[current_index];
        final_output_buffer[entity_index].waypoints[write_cursor] = waypoint_from_sim_state(state);
        write_cursor += 1u;

        if (current_index < entity_pick_base + BEAM_WIDTH) {
            break; // reached a root, no more parents
        }
        current_index = state.parent_index;
    }

    final_output_buffer[entity_index].waypoints_length = write_cursor;
    final_output_buffer[entity_index].entity_id = pathfinding_entity.entity_id;
    final_output_buffer[entity_index].target_position = pathfinding_entity.target_position;
}
