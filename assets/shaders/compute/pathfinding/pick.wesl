import super::shared::{
    GPUPathfindingEntity,
    BEAM_WIDTH, WORKGROUP_SIZE, TOTAL_NODES, TARGET_DISTANCE_SQUARED,
    score, distance_squared, mark_region_visited,
    pathfinding_entity_buffer,
    pick_buffer,
    intermediate_output_buffer,
    final_output_buffer,
};

const MAX_F32: f32 = 3.4e38;
const NOT_FOUND: u32 = 0xFFFFFFFFu;

var<workgroup> scan: PickScanResult;

@compute @workgroup_size(WORKGROUP_SIZE, 1, 1)
fn pick(
    @builtin(workgroup_id) workgroup_id: vec3<u32>,
    @builtin(local_invocation_index) local_index: u32,
) {
    let entity_index = workgroup_id.x;
    let completed_early = final_output_buffer[entity_index].completed_early == 1u;
    let pathfinding_entity = pathfinding_entity_buffer[entity_index];
    if !completed_early {
        scan_candidate_approach(entity_index, pathfinding_entity, local_index);
    }
    workgroupBarrier();
    if completed_early || local_index != 0u {
        return;
    }
    let entity_pick_base = entity_index * TOTAL_NODES * BEAM_WIDTH;
    let write_offset = final_output_buffer[entity_index].current_pick_offset;

    var found_completed_index = NOT_FOUND;
    for (var i = 0u; i < WORKGROUP_SIZE; i++) {
        if scan.reached[i] != 0u {
            found_completed_index = i;
            break;
        }
    }

    if found_completed_index != NOT_FOUND {
        let winning_intermediate_index = (entity_index * WORKGROUP_SIZE) + found_completed_index;
        intermediate_output_buffer[winning_intermediate_index].completed = 1u;
        final_output_buffer[entity_index].completed_early = 1u;
        return;
    }

    var chosen: array<u32, BEAM_WIDTH>;

    var first_best_item = 0u;
    var first_best_score = MAX_F32;
    for (var i = 0u; i < WORKGROUP_SIZE; i++) {
        if scan.valid[i] != 0u && scan.selected_scores[i] < first_best_score {
            first_best_score = scan.selected_scores[i];
            first_best_item = i;
        }
    }
    chosen[0] = first_best_item;
    scan.valid[first_best_item] = 0u;

    var second_best_item = first_best_item;
    var second_best_score = MAX_F32;
    for (var i = 0u; i < WORKGROUP_SIZE; i++) {
        if scan.valid[i] != 0u && scan.selected_scores[i] < second_best_score {
            second_best_score = scan.selected_scores[i];
            second_best_item = i;
        }
    }
    chosen[1] = second_best_item;
    scan.valid[second_best_item] = 0u;

    for (var slot = 2u; slot < BEAM_WIDTH; slot++) {
        var best_candidate = NOT_FOUND;
        var best_min_dist = -1.0;

        for (var i = 0u; i < WORKGROUP_SIZE; i++) {
            if scan.valid[i] == 0u {
                continue;
            }

            let candidate_pos = intermediate_output_buffer[(entity_index * WORKGROUP_SIZE) + i].position;

            var min_dist = MAX_F32;
            for (var c = 0u; c < slot; c++) {
                let chosen_pos = intermediate_output_buffer[(entity_index * WORKGROUP_SIZE) + chosen[c]].position;
                min_dist = min(min_dist, distance(candidate_pos, chosen_pos));
            }

            if min_dist > best_min_dist {
                best_min_dist = min_dist;
                best_candidate = i;
            }
        }

        if best_candidate == NOT_FOUND {
            best_candidate = chosen[slot - 1u];
        }

        chosen[slot] = best_candidate;
        scan.valid[best_candidate] = 0u;
    }

    for (var k = 0u; k < BEAM_WIDTH; k++) {
        let winning_local_index = chosen[k];
        let intermediate_index = (entity_index * WORKGROUP_SIZE) + winning_local_index;
        let winner = intermediate_output_buffer[intermediate_index];
        let dest_index = entity_pick_base + write_offset + k;
        pick_buffer[dest_index] = winner;
        mark_region_visited(entity_index, winner.position);
    }

    final_output_buffer[entity_index].current_pick_offset = write_offset + BEAM_WIDTH;
}

struct PickScanResult {
    selected_scores: array<f32, WORKGROUP_SIZE>,
    valid: array<u32, WORKGROUP_SIZE>,
    reached: array<u32, WORKGROUP_SIZE>,
}

fn scan_candidate_approach(entity_index: u32, pathfinding_entity: GPUPathfindingEntity, i: u32) {
    let intermediate_index = (entity_index * WORKGROUP_SIZE) + i;
    let candidate = intermediate_output_buffer[intermediate_index];
    if candidate.score_modifier == 0.0 {
        scan.valid[i] = 0u;
        scan.selected_scores[i] = MAX_F32;
        scan.reached[i] = 0u;
        return;
    }
    scan.valid[i] = 1u;
    scan.selected_scores[i] = score(candidate, pathfinding_entity, entity_index, i);
    scan.reached[i] = select(0u, 1u, distance_squared(candidate, pathfinding_entity) <= TARGET_DISTANCE_SQUARED);
}


