use std::borrow::Cow;

use avian2d::collision::collider::{ColliderAabb, CollisionLayers};
use bevy::asset::RenderAssetUsages;
use bevy::material::descriptor::{BindGroupLayoutDescriptor, CachedComputePipelineId, ComputePipelineDescriptor};
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::render::render_asset::RenderAssets;
use bevy::render::renderer::{RenderContext, RenderDevice, RenderQueue};
use bevy::render::storage::{GpuShaderBuffer, ShaderBuffer};
use bevy::render::{MainWorld, Render, RenderApp, RenderStartup, RenderSystems};
use bevy::render::render_resource::binding_types::{storage_buffer, storage_buffer_read_only, uniform_buffer};
use bevy::render::render_resource::*;
use bevy::shader::ShaderCacheError;
use bevy::render::gpu_readback::{Readback, ReadbackComplete};
use strum_macros::EnumIs;

use crate::physics::{LayerNames, OneWayPlatform};

pub const CHUNK_SIZE: u32 = 512;

// const SHADER_ASSET_PATH: &str = "shaders/compute/pathfinding.wgsl";
pub const ACTION_COUNT: u32 = 5;
pub const BEAM_WIDTH: u32 = 5;
pub const WORKGROUP_SIZE: u32 = BEAM_WIDTH * ACTION_COUNT;
use crate::pathfinding::gpu::{EXPANSION_GROUPS, GPUColliderAABB, GPUPathfindingEntity, GPUPathfindingOutput, NODES_PER_EXPANSION_GROUP, TOTAL_NODES};


#[derive(Resource, Debug)]
pub struct WorldCollidersDirty(pub bool);
impl Default for WorldCollidersDirty {
    fn default() -> Self {
        Self(true)
    }
}
impl WorldCollidersDirty {
    pub fn mark(&mut self) {
        self.0 = true;
    }
    pub fn is_dirty(&self) -> bool {
        self.0
    }
    pub fn clear(&mut self) {
        self.0 = false;
    }
}

pub struct PathfindingPlugin;
impl Plugin for PathfindingPlugin {
    fn build(&self, app: &mut bevy::prelude::App) {
        app
            .init_resource::<WorldCollidersDirty>()
            .init_resource::<PathfindingReadbackResources>()
            .init_resource::<PathfindingState>()
            .init_resource::<PathfindingSettings>()
            .add_systems(Startup, (
                init_pathfinding_write_buffers,
                init_pathfinding_output_buffer_readback,
            ).chain())
            .add_systems(PostUpdate, resize_final_output_buffer)
        ;

        let render_app = app.sub_app_mut(RenderApp);

        render_app
            .init_resource::<PathfindingState>()
            .add_systems(RenderStartup, init_pathfinding_pipeline)
            .add_systems(ExtractSchedule, extract_pathfinding_resources)
            .add_systems(Render, update.in_set(RenderSystems::Prepare))
            .add_systems(Render, prepare_bind_group.in_set(RenderSystems::PrepareBindGroups))
            .add_systems(RenderGraph, pathfind)
        ;
    }

    fn finish(&self, app: &mut App) {
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };

        render_app.init_resource::<PathfindingPipelineResources>();
    }
}

#[derive(Default, Resource)]
pub struct PathfindingReadbackResources {
    pub final_output_buffer: Handle<ShaderBuffer>,
    pub last_read_length: u64,
}

pub fn init_pathfinding_write_buffers(
    mut pathfinding_readback_resources: ResMut<PathfindingReadbackResources>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
) {
    let init_size = GPUPathfindingOutput::min_size().get();
    let mut buffer = ShaderBuffer::with_size(init_size, RenderAssetUsages::default());
    buffer.copy_on_resize = true;
    let buffer_handle = buffers.add(buffer);
    pathfinding_readback_resources.final_output_buffer = buffer_handle;
}

pub fn init_pathfinding_output_buffer_readback(
    mut commands: Commands,
    readback_buffer: Res<PathfindingReadbackResources>,
) {
    commands
        .spawn(Readback::buffer(readback_buffer.final_output_buffer.clone()))
        .observe(move |
            event: On<ReadbackComplete>,
            mut pathfind_entity_query: Query<(Entity, &mut GPUPathfindingOutput), With<GPUPathfindingEntity>>,
            state: Res<PathfindingState>,
        | {
            if state.is_stopped() { return; }
            let data: Vec<GPUPathfindingOutput> = event.to_shader_type();
            let outputs_by_entity: HashMap<u32, &GPUPathfindingOutput> =
                data.iter().map(|output| (output.entity_id, output)).collect();
            for (entity, mut pathfinding_output) in pathfind_entity_query.iter_mut() {
                let Some(new_pathfinding_output) = outputs_by_entity.get(&entity.index_u32()) else {
                    continue;
                };
                *pathfinding_output = **new_pathfinding_output;
            }

        }
    );
}

pub fn resize_final_output_buffer(
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    mut pathfinding_readback_resources: ResMut<PathfindingReadbackResources>,
    pathfind_entity_query: Query<&GPUPathfindingEntity>,
    state: Res<PathfindingState>,
) {
    if !state.is_finish() { return; }
    let Some(mut final_output_shader_buffer) = buffers.get_mut(pathfinding_readback_resources.final_output_buffer.id()) else {
        return;
    };
    let length = pathfind_entity_query.iter().count();
    let next_length = length.next_power_of_two() as u64;
    if pathfinding_readback_resources.last_read_length != next_length {
        pathfinding_readback_resources.last_read_length = next_length;
        let size = GPUPathfindingOutput::min_size().get();
        let buffer_size = next_length * size;
        final_output_shader_buffer.resize_buffer(buffer_size);
    }
    // final_output_shader_buffer.resize_in_place(buffer_data.size());
    // figure out if a resize is needed based on how many enemies are here
}

#[derive(Resource, Default, Clone, Copy, Debug)]
#[derive(EnumIs)]
pub enum PathfindingState {
    Loading,
    Initialize,
    RunBatches { batch_group: u32 },
    Finish,
    #[default]
    Stopped,
}

#[derive(Default, Resource)]
pub struct PathfindingPipelineResources {
    pub settings_uniform_buffer: UniformBuffer<PathfindingSettings>,
    pub chunk_indicies_buffer: StorageBuffer<Vec<GPUChunkIndices>>,
    pub world_collider_buffer: StorageBuffer<Vec<GPUColliderAABB>>,
    pub world_platform_buffer: StorageBuffer<Vec<GPUColliderAABB>>,
    pub pathfinding_targets_buffer: StorageBuffer<Vec<GPUPathfindingEntity>>,
    pub visited_buffer: Option<Buffer>, // StorageBuffer<Vec<Vec2>>,
    pub pick_buffer: Option<Buffer>, // StorageBuffer<Vec<GPUSimState>>,
    pub intermediate_output_buffer: Option<Buffer>, // StorageBuffer<Vec<GPUSimState>>,
    pub final_output_buffer: Handle<ShaderBuffer>,
    pub bind_group: Option<BindGroup>,
    pub pathfind_entity_count: u32,
    pub last_intermediate_processed_length: u32,
    pub world_colliders_need_upload: bool,
}

#[derive(Resource, Default, Clone, Debug, Copy, ShaderType)]
pub struct PathfindingSettings {
    pub chunk_indices_length: u32,
    pub collider_buffer_length: u32,
    pub platform_buffer_length: u32,
    pub intermediate_buffer_length: u32,
    pub targets_buffer_length: u32,
}


#[derive(Default, Clone, Debug, Copy, ShaderType)]
pub struct GPUSimState {
    pub score_modifier: f32,
    pub line_of_sight: u32,
    pub position: Vec2,
    pub velocity: Vec2,
    pub grounded: u32,
    pub on_platform: u32,
    pub dropping_through: u32,
    pub distance_traveled: f32,
    pub last_waypoint_index: u32,
    pub completed: u32,
    pub current_action: u32,
    pub parent_index: u32,
}

#[derive(Default, Clone, Debug, Copy, ShaderType, PartialEq, Eq)]
pub struct GPUChunkIndices {
    pub chunk_coordinate: UVec2,
    pub colliders_start_stop: UVec2,
    pub platforms_start_stop: UVec2,
}

pub fn extract_pathfinding_resources(
    mut main_world: ResMut<MainWorld>,
    mut pathfinding_pipeline_resources: ResMut<PathfindingPipelineResources>,
    mut pathfinding_state: ResMut<PathfindingState>,
    mut pathfinding_entity_query: Local<Option<QueryState<&'static GPUPathfindingEntity>>>,
) {
    // set target buffers
    let mut pathfinding_entities = vec![];
    pathfinding_entity_query.get_or_insert_with(|| main_world.query::<&GPUPathfindingEntity>())
        .iter(&main_world)
        .filter(|pathfind_entity| pathfind_entity.entity_id != 0 && pathfind_entity.skip == 0)
        .for_each(|pathfind_entity | pathfinding_entities.push(*pathfind_entity));
    // the output buffer is only resized between cycles
    let output_capacity = main_world.get_resource::<PathfindingReadbackResources>()
        .map_or(1, |readback| readback.last_read_length.max(1));
    pathfinding_entities.truncate(output_capacity as usize);
    // info!("pathfinding_entities: {:?} -- {:?}", pathfinding_entities.len(), pathfinding_entities);
    let pathfinding_entities_len = pathfinding_entities.len() as u32;

    // info!("1 -- pathfinding_state: {:?} -- {:?}", pathfinding_state, pathfinding_entities_len);
    if pathfinding_state.is_stopped() {
        if pathfinding_entities_len > 0 { // there's entities that need pathfinding, start it
            *pathfinding_state = PathfindingState::Loading;
        } else {
            return;
        }
    }

    // info!("2 -- pathfinding_state: {:?} -- {:?}", pathfinding_state, pathfinding_entities_len);
    if pathfinding_state.is_loading() {
        let colliders_dirty = main_world
            .get_resource::<WorldCollidersDirty>()
            .is_none_or(|dirty| dirty.is_dirty());
        if colliders_dirty {
        // build chunk map for world
        let mut chunks: HashMap<UVec2, (Vec<GPUColliderAABB>, Vec<GPUColliderAABB>)> = HashMap::new();
        for (aabb, layers, is_platform) in main_world
            .query::<(&ColliderAabb, &CollisionLayers, Has<OneWayPlatform>)>()
            .iter(&main_world)
        {
            if !layers.memberships.has_all([LayerNames::Default]) && !layers.memberships.has_all([LayerNames::Platform]) {
                continue;
            }

            let position = aabb.center();
            let chunk_coordinate = UVec2::new(
                (position.x / CHUNK_SIZE as f32) as u32,
                (position.y / CHUNK_SIZE as f32) as u32,
            );

            let gpu_aabb = GPUColliderAABB { min: aabb.min, max: aabb.max };
            let entry = chunks.entry(chunk_coordinate).or_default();
            if is_platform {
                entry.1.push(gpu_aabb);
            } else {
                entry.0.push(gpu_aabb);
            }
        }
        // set world collider buffers and chunk indicies
        let mut gpu_colliders = vec![];
        let mut gpu_platforms = vec![];
        let mut chunk_indices = Vec::with_capacity(chunks.keys().len());
        for (chunk_coordinate, (colliders, platforms)) in chunks {
            let collider_start = gpu_colliders.len() as u32;
            gpu_colliders.extend(colliders);
            let collider_stop = gpu_colliders.len() as u32;

            let platform_start = gpu_platforms.len() as u32;
            gpu_platforms.extend(platforms);
            let platform_stop = gpu_platforms.len() as u32;

            chunk_indices.push(GPUChunkIndices {
                chunk_coordinate,
                colliders_start_stop: UVec2::new(collider_start, collider_stop),
                platforms_start_stop: UVec2::new(platform_start, platform_stop),
            });
        }

        pathfinding_pipeline_resources.world_collider_buffer.set(gpu_colliders);
        pathfinding_pipeline_resources.world_platform_buffer.set(gpu_platforms);
        pathfinding_pipeline_resources.chunk_indicies_buffer.set(chunk_indices);
        pathfinding_pipeline_resources.world_colliders_need_upload = true;
        if let Some(mut dirty) = main_world.get_resource_mut::<WorldCollidersDirty>() {
            dirty.clear();
        }
        }

        let base_settings_uniform_buffer = main_world.get_resource::<PathfindingSettings>().expect("readback resource to exist");
        let mut settings_uniform_buffer = *base_settings_uniform_buffer;
        settings_uniform_buffer.collider_buffer_length = pathfinding_pipeline_resources.world_collider_buffer.get().len() as u32;
        settings_uniform_buffer.platform_buffer_length = pathfinding_pipeline_resources.world_platform_buffer.get().len() as u32;
        settings_uniform_buffer.chunk_indices_length = pathfinding_pipeline_resources.chunk_indicies_buffer.get().len() as u32;
        settings_uniform_buffer.targets_buffer_length = pathfinding_entities_len;
        // info!("Settings: {:?}", settings_uniform_buffer);

        pathfinding_pipeline_resources.pathfind_entity_count = pathfinding_entities_len;
        pathfinding_pipeline_resources.pathfinding_targets_buffer.set(pathfinding_entities);
        pathfinding_pipeline_resources.settings_uniform_buffer = UniformBuffer::from(settings_uniform_buffer);
    }

    // set final output buffer handle
    let extract_readback_resource = main_world.get_resource::<PathfindingReadbackResources>().expect("readback resource to exist");
    pathfinding_pipeline_resources.final_output_buffer = extract_readback_resource.final_output_buffer.clone();

    // update pathfinding state in main world
    if let Some(mut main_world_pathfinding_state) = main_world.get_resource_mut::<PathfindingState>() {
        *main_world_pathfinding_state = *pathfinding_state;
    }
}

pub fn prepare_bind_group(
    render_device: Res<RenderDevice>,
    render_queue: Res<RenderQueue>,
    mut pathfinding_pipeline_resources: ResMut<PathfindingPipelineResources>,
    pipeline_cache: Res<PipelineCache>,
    pipeline: Res<PathfindingPipeline>,
    buffers: Res<RenderAssets<GpuShaderBuffer>>,
    pathfinding_state: Res<PathfindingState>,
) {
    if pathfinding_state.is_stopped() { return; }
    if pathfinding_pipeline_resources.world_colliders_need_upload
        || pathfinding_pipeline_resources.world_collider_buffer.buffer().is_none()
        || pathfinding_pipeline_resources.world_platform_buffer.buffer().is_none()
        || pathfinding_pipeline_resources.chunk_indicies_buffer.buffer().is_none()
    {
        pathfinding_pipeline_resources.chunk_indicies_buffer.write_buffer(&render_device, &render_queue);
        pathfinding_pipeline_resources.world_collider_buffer.write_buffer(&render_device, &render_queue);
        pathfinding_pipeline_resources.world_platform_buffer.write_buffer(&render_device, &render_queue);
        pathfinding_pipeline_resources.world_colliders_need_upload = false;
    }
    pathfinding_pipeline_resources.pathfinding_targets_buffer.write_buffer(&render_device, &render_queue);
    pathfinding_pipeline_resources.settings_uniform_buffer.write_buffer(&render_device, &render_queue);

    // info!("3 -- pathfinding_state: {:?} -- [{:?}] -- {:?} -- {:?}", pathfinding_state, pathfinding_pipeline_resources.intermediate_output_buffer.is_some(), pathfinding_pipeline_resources.last_intermediate_processed_length, pathfinding_pipeline_resources.pathfind_entity_count);
    if pathfinding_state.is_initialize() {
    // if let PathfindingState::RunBatches { batch_group } = *pathfinding_state && batch_group == 0 {
        if pathfinding_pipeline_resources.intermediate_output_buffer.is_none() || pathfinding_pipeline_resources.last_intermediate_processed_length != pathfinding_pipeline_resources.pathfind_entity_count {
            let size = GPUSimState::min_size().get();
            let buffer_size = pathfinding_pipeline_resources.pathfind_entity_count.max(1) * WORKGROUP_SIZE * size as u32;
            pathfinding_pipeline_resources.intermediate_output_buffer = Some(render_device.create_buffer(&BufferDescriptor {
                label: Some("intermediate_output_buffer"),
                size: buffer_size as u64,
                usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
            pathfinding_pipeline_resources.last_intermediate_processed_length = pathfinding_pipeline_resources.pathfind_entity_count;
        }

        let size = GPUSimState::min_size().get();
        let buffer_size =  pathfinding_pipeline_resources.pathfind_entity_count.max(1) * BEAM_WIDTH * TOTAL_NODES * size as u32;
        pathfinding_pipeline_resources.pick_buffer = Some(render_device.create_buffer(&BufferDescriptor {
            label: Some("pick_buffer"),
            size: buffer_size as u64,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }));

        let size = Vec2::min_size().get();
        let buffer_size = pathfinding_pipeline_resources.pathfind_entity_count.max(1) * TOTAL_NODES * size as u32;
        pathfinding_pipeline_resources.visited_buffer = Some(render_device.create_buffer(&BufferDescriptor {
            label: Some("visited_buffer"),
            size: buffer_size as u64,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }));
    }

    let Some(settings_uniform_binding_resource) = pathfinding_pipeline_resources.settings_uniform_buffer.binding() else {
        warn!("Failed to get world_collider_buffer binding");
        return;
    };
    let Some(chunk_indicies_buffer_binding_resource) = pathfinding_pipeline_resources.chunk_indicies_buffer.binding() else {
        warn!("Failed to get chunk_indicies_buffer binding");
        return;
    };
    let Some(world_collider_buffer_binding_resource) = pathfinding_pipeline_resources.world_collider_buffer.binding() else {
        warn!("Failed to get world_collider_buffer binding");
        return;
    };
    let Some(world_platform_buffer_binding_resource) = pathfinding_pipeline_resources.world_platform_buffer.binding() else {
        warn!("Failed to get world_platform_buffer binding");
        return;
    };
    let Some(pathfinding_targets_buffer_binding_resource) = pathfinding_pipeline_resources.pathfinding_targets_buffer.binding() else {
        warn!("Failed to get pathfinding_targets_buffer binding");
        return;
    };
    let Some(intermediate_output_buffer) = &pathfinding_pipeline_resources.intermediate_output_buffer else {
        warn!("Failed to get intermediate_output_buffer binding");
        return;
    };
    let Some(visited_buffer) = &pathfinding_pipeline_resources.visited_buffer else {
        warn!("Failed to get visited_buffer binding");
        return;
    };
    let Some(pick_buffer) = &pathfinding_pipeline_resources.pick_buffer else {
        warn!("Failed to get pick_buffer binding");
        return;
    };
    let Some(final_output_buffer) = buffers.get(pathfinding_pipeline_resources.final_output_buffer.id()) else {
        warn!("Failed to get final_output_buffer binding");
        return;
    };
    let bind_group = render_device.create_bind_group(
        "pathfind_bind_group",
        &pipeline_cache.get_bind_group_layout(&pipeline.layout),
        &BindGroupEntries::sequential((
            settings_uniform_binding_resource,
            chunk_indicies_buffer_binding_resource,
            world_collider_buffer_binding_resource,
            world_platform_buffer_binding_resource,
            pathfinding_targets_buffer_binding_resource,
            visited_buffer.as_entire_binding(),
            pick_buffer.as_entire_binding(),
            intermediate_output_buffer.as_entire_binding(),
            final_output_buffer.buffer.as_entire_binding(),
        )),
    );

    pathfinding_pipeline_resources.bind_group = Some(bind_group);
}

pub fn update(
    pipeline: Res<PathfindingPipeline>,
    pipeline_cache: Res<PipelineCache>,
    mut state: ResMut<PathfindingState>,
) {
    if state.is_stopped() { return; }
    // if the corresponding pipeline has loaded, transition to the next stage
    match *state {
        PathfindingState::Loading => {
            let pipelines = [
                pipeline.init_pipeline,
                pipeline.update_pipeline,
                pipeline.pick_pipeline,
                pipeline.split_pipeline,
                pipeline.finish_pipeline,
            ];
            let mut all_ready = true;
            for (index, pipeline_id) in pipelines.iter().enumerate() {
                match pipeline_cache.get_compute_pipeline_state(*pipeline_id) {
                    CachedPipelineState::Ok(_) => {}
                    CachedPipelineState::Err(ShaderCacheError::ShaderNotLoaded(_)) => {
                        all_ready = false;
                    }
                    CachedPipelineState::Err(err) => {
                        panic!("Error Loading Pipeline:{index}\n{err}");
                    }
                    _ => {
                        all_ready = false;
                    }
                }
            }

            if all_ready {
                *state = PathfindingState::Initialize;
            }
        }
        PathfindingState::Initialize => {
            *state = PathfindingState::RunBatches {
                batch_group: 0,
            };
        },
        PathfindingState::RunBatches { batch_group } => {
            let next_batch_group = batch_group + 1;
            *state = match next_batch_group {
                0..EXPANSION_GROUPS => PathfindingState::RunBatches {
                    batch_group: next_batch_group,
                },
                _ => PathfindingState::Finish
            }
        },
        PathfindingState::Finish => {
            *state = PathfindingState::Stopped;
        },
        PathfindingState::Stopped => {}
    };
}

pub fn pathfind(
    mut render_context: RenderContext,
    pipeline_cache: Res<PipelineCache>,
    pipeline: Res<PathfindingPipeline>,
    state: Res<PathfindingState>,
    pathfinding_pipeline_resources: Res<PathfindingPipelineResources>,
) {
    let Some(bind_group) = &pathfinding_pipeline_resources.bind_group else {
        return;
    };
    if state.is_stopped() { return; }
    let mut pass = render_context
        .command_encoder()
        .begin_compute_pass(&ComputePassDescriptor {
            label: Some("pathfinding_pass"),
            ..default()
        });
    pass.set_bind_group(0, bind_group, &[]);

    let Some(init_pipeline) = pipeline_cache.get_compute_pipeline(pipeline.init_pipeline) else { return; };
    let Some(update_pipeline) = pipeline_cache.get_compute_pipeline(pipeline.update_pipeline) else { return; };
    let Some(pick_pipeline) = pipeline_cache.get_compute_pipeline(pipeline.pick_pipeline) else { return; };
    let Some(split_pipeline) = pipeline_cache.get_compute_pipeline(pipeline.split_pipeline) else { return; };
    let Some(finish_pipeline) = pipeline_cache.get_compute_pipeline(pipeline.finish_pipeline) else { return; };

    let pathfind_entity_count = pathfinding_pipeline_resources.pathfind_entity_count;
    match *state {
        PathfindingState::Loading | PathfindingState::Stopped => return,
        PathfindingState::Initialize => {
            pass.set_pipeline(init_pipeline);
            pass.dispatch_workgroups(pathfind_entity_count, 1, 1);
        }
        PathfindingState::RunBatches { batch_group: _ } => {
            // pick reads all 25 update results, so it can't share update's dispatch
            for _ in 0..NODES_PER_EXPANSION_GROUP {
                pass.set_pipeline(update_pipeline);
                pass.dispatch_workgroups(pathfind_entity_count, 1, 1);
                pass.set_pipeline(pick_pipeline);
                pass.dispatch_workgroups(pathfind_entity_count, 1, 1);
                pass.set_pipeline(split_pipeline);
                pass.dispatch_workgroups(pathfind_entity_count, 1, 1);
            }
        },
        PathfindingState::Finish => {
            pass.set_pipeline(finish_pipeline);
            pass.dispatch_workgroups(pathfind_entity_count, 1, 1);
        },
    }
}

#[derive(Resource)]
pub struct PathfindingPipeline {
    pub layout: BindGroupLayoutDescriptor,
    pub init_pipeline: CachedComputePipelineId,
    pub update_pipeline: CachedComputePipelineId,
    pub pick_pipeline: CachedComputePipelineId,
    pub split_pipeline: CachedComputePipelineId,
    pub finish_pipeline: CachedComputePipelineId,
}

pub fn init_pathfinding_pipeline(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    pipeline_cache: Res<PipelineCache>,
) {
    let texture_bind_group_layout = BindGroupLayoutDescriptor::new(
        "pathfinding_binding_layout",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::COMPUTE,
            (
                uniform_buffer::<PathfindingSettings>(false),
                storage_buffer_read_only::<Vec<GPUChunkIndices>>(false), // chunk indicies buffer
                storage_buffer_read_only::<Vec<GPUColliderAABB>>(false), // world aabb collider buffer
                storage_buffer_read_only::<Vec<GPUColliderAABB>>(false), // world aabb platform buffer
                storage_buffer_read_only::<Vec<GPUPathfindingEntity>>(false), // pathfinding start/end targets
                storage_buffer::<Vec<Vec2>>(false), // visited buffer
                storage_buffer::<Vec<GPUSimState>>(false), // picked options
                storage_buffer::<Vec<GPUSimState>>(false), // intermediate outputs
                storage_buffer::<Vec<GPUPathfindingOutput>>(false), // final outputs
            ),
        ),
    );
    
    let init_pipeline = pipeline_cache.queue_compute_pipeline(ComputePipelineDescriptor {
        layout: vec![texture_bind_group_layout.clone()],
        shader: asset_server.load("shaders/compute/pathfinding/init.wesl"),
        entry_point: Some(Cow::from("init")),
        ..default()
    });
    let update_pipeline = pipeline_cache.queue_compute_pipeline(ComputePipelineDescriptor {
        layout: vec![texture_bind_group_layout.clone()],
        shader: asset_server.load("shaders/compute/pathfinding/update.wesl"),
        entry_point: Some(Cow::from("update")),
        ..default()
    });
    let pick_pipeline = pipeline_cache.queue_compute_pipeline(ComputePipelineDescriptor {
        layout: vec![texture_bind_group_layout.clone()],
        shader: asset_server.load("shaders/compute/pathfinding/pick.wesl"),
        entry_point: Some(Cow::from("pick")),
        ..default()
    });
    let split_pipeline = pipeline_cache.queue_compute_pipeline(ComputePipelineDescriptor {
        layout: vec![texture_bind_group_layout.clone()],
        shader: asset_server.load("shaders/compute/pathfinding/split.wesl"),
        entry_point: Some(Cow::from("split")),
        ..default()
    });
    let finish_pipeline = pipeline_cache.queue_compute_pipeline(ComputePipelineDescriptor {
        layout: vec![texture_bind_group_layout.clone()],
        shader: asset_server.load("shaders/compute/pathfinding/finish.wesl"),
        entry_point: Some(Cow::from("finish")),
        ..default()
    });
    commands.insert_resource(PathfindingPipeline {
        layout: texture_bind_group_layout,
        init_pipeline,
        update_pipeline,
        pick_pipeline,
        split_pipeline,
        finish_pipeline,
    });
}
