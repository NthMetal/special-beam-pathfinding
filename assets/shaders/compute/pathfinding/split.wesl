import super::shared::{
    BEAM_WIDTH, ACTION_COUNT, WORKGROUP_SIZE, TOTAL_NODES,
    pick_buffer,
    intermediate_output_buffer,
    final_output_buffer,
};

@compute @workgroup_size(32, 1, 1)
fn split(
    @builtin(workgroup_id) workgroup_id: vec3<u32>,
    @builtin(local_invocation_id) local_id: vec3<u32>,
) {
    let entity_index = workgroup_id.x;
    if final_output_buffer[entity_index].completed_early == 1u {
        return;
    }
    let thread_index = local_id.x;
    if thread_index >= WORKGROUP_SIZE {
        return;
    }

    let pick_slot = thread_index / ACTION_COUNT;
    let action_index = thread_index % ACTION_COUNT;

    // the 5 most recently picked winners sit at [current_pick_offset - BEAM_WIDTH .. current_pick_offset)
    let entity_pick_base = entity_index * TOTAL_NODES * BEAM_WIDTH;
    let last_pick_offset = final_output_buffer[entity_index].current_pick_offset - BEAM_WIDTH;
    let source_pick_index = entity_pick_base + last_pick_offset + pick_slot;

    let parent = pick_buffer[source_pick_index];
    let write_index = (entity_index * WORKGROUP_SIZE) + thread_index;

    intermediate_output_buffer[write_index] = parent;
    intermediate_output_buffer[write_index].current_action = action_index;
    intermediate_output_buffer[write_index].parent_index = source_pick_index;
}