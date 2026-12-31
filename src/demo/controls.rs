use avian2d::prelude::{LinearVelocity, PhysicsDebugPlugin, PhysicsGizmos};
use bevy::color::palettes::css::ORANGE;
use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::prelude::*;
use bevy_egui::{EguiContexts, EguiPlugin, EguiPrimaryContextPass, egui};

use crate::demo::boxes::{BoxControllers, BoxKind, spawn_box};
use crate::demo::map::TiledMap;
use crate::demo::player::{Player, player_start};
use crate::demo::route_gizmos::action_color;
use crate::pathfinding::gpu::{EXPANSION_GROUPS, GPUPathfindingEntity};
use crate::pathfinding::planner::PathfindingState;

const LEGEND: [(u32, &str); 5] = [
    (0, "walk or fly left"),
    (1, "walk or fly right"),
    (2, "drop, or fly down"),
    (3, "jump left, or fly up"),
    (4, "jump right, or stop"),
];
const SPAWN_MANY: usize = 10;

#[derive(Resource)]
pub struct DemoControls {
    folded: bool,
    pub show_routes: bool,
    spawn_many: bool,
}
impl Default for DemoControls {
    fn default() -> Self {
        Self {
            folded: false,
            show_routes: true,
            spawn_many: false,
        }
    }
}

#[derive(Resource, Default)]
struct PlannerWatch {
    frames: u32,
    last_cycle_frames: Option<u32>,
    waiting: bool,
}

pub struct ControlsPlugin;
impl Plugin for ControlsPlugin {
    fn build(&self, app: &mut App) {
        app
            .add_plugins((
                EguiPlugin::default(),
                PhysicsDebugPlugin,
                FrameTimeDiagnosticsPlugin::default(),
            ))
            .insert_gizmo_config(
                PhysicsGizmos::none().with_collider_color(ORANGE.into()),
                GizmoConfig { enabled: false, ..default() },
            )
            .init_resource::<DemoControls>()
            .init_resource::<PlannerWatch>()
            .add_systems(Update, watch_planner)
            .add_systems(EguiPrimaryContextPass, draw_controls)
        ;
    }
}

fn watch_planner(
    state: Res<PathfindingState>,
    mut watch: ResMut<PlannerWatch>,
    mut previous: Local<PathfindingState>,
) {
    // the planner stays on Finish while nothing asks for a route
    watch.waiting = state.is_finish() && previous.is_finish();
    if state.is_loading() && !previous.is_loading() {
        watch.frames = 0;
    }
    if !watch.waiting {
        watch.frames += 1;
        if state.is_finish() {
            watch.last_cycle_frames = Some(watch.frames);
        }
    }
    *previous = *state;
}

fn draw_controls(
    mut contexts: EguiContexts,
    mut controls: ResMut<DemoControls>,
    mut commands: Commands,
    box_controllers: Res<BoxControllers>,
    boxes: Query<(Entity, &BoxKind)>,
    mut requests: Query<&mut GPUPathfindingEntity>,
    mut player: Single<(&mut Transform, &mut LinearVelocity), With<Player>>,
    mut time: ResMut<Time<Virtual>>,
    mut gizmo_configs: ResMut<GizmoConfigStore>,
    planner_state: Res<PathfindingState>,
    planner_watch: Res<PlannerWatch>,
    diagnostics: Res<DiagnosticsStore>,
    map: Res<TiledMap>,
) -> Result {
    let ctx = contexts.ctx_mut()?;
    if controls.folded {
        egui::Area::new(egui::Id::new("show_controls"))
            .anchor(egui::Align2::LEFT_TOP, egui::vec2(4.0, 4.0))
            .show(ctx, |ui| {
                if ui.button("Show controls").clicked() {
                    controls.folded = false;
                }
            });
        return Ok(());
    }

    let mut root = egui::Ui::new(
        ctx.clone(),
        egui::Id::new("root"),
        egui::UiBuilder::new()
            .layer_id(egui::LayerId::background())
            .max_rect(ctx.viewport_rect()),
    );
    egui::Panel::top("controls").show(&mut root, |ui| {
        ui.horizontal(|ui| {
            if ui.button("Hide controls").clicked() {
                controls.folded = true;
            }
            ui.separator();
            for kind in BoxKind::ALL {
                if ui.button(format!("Spawn {}", kind.name().to_lowercase())).clicked() {
                    let count = if controls.spawn_many { SPAWN_MANY } else { 1 };
                    for _ in 0..count {
                        spawn_box(&mut commands, &box_controllers, &map, kind);
                    }
                }
            }
            ui.checkbox(&mut controls.spawn_many, format!("×{SPAWN_MANY}"));
            if ui.button("Despawn all").clicked() {
                for (entity, _) in &boxes {
                    commands.entity(entity).despawn();
                }
            }
            ui.separator();
            for kind in BoxKind::ALL {
                let count = boxes.iter().filter(|(_, box_kind)| **box_kind == kind).count();
                ui.colored_label(egui_color(kind.color()), format!("{}: {count}", kind.name()));
            }
        });
        ui.horizontal(|ui| {
            ui.checkbox(&mut controls.show_routes, "Show routes");
            let (physics_gizmos, _) = gizmo_configs.config_mut::<PhysicsGizmos>();
            ui.checkbox(&mut physics_gizmos.enabled, "Collider outlines");
            let mut paused = time.is_paused();
            if ui.toggle_value(&mut paused, "Pause").changed() {
                if paused {
                    time.pause();
                } else {
                    time.unpause();
                }
                for mut request in &mut requests {
                    request.skip = u32::from(paused);
                }
            }
            if ui.button("Reset player").clicked() && let Some(start) = player_start(&map) {
                let (transform, velocity) = &mut *player;
                transform.translation = start.extend(transform.translation.z);
                **velocity = LinearVelocity::ZERO;
            }
            ui.separator();
            let fps = diagnostics.get(&FrameTimeDiagnosticsPlugin::FPS).and_then(|fps| fps.smoothed()).unwrap_or(0.0);
            ui.label(format!("FPS: {fps:.0}"));
            if let Some(frames) = planner_watch.last_cycle_frames {
                ui.label(format!("Last cycle: {frames} frames"));
            }
            let planner = match *planner_state {
                PathfindingState::Loading => "loading".to_string(),
                PathfindingState::Initialize => "starting".to_string(),
                PathfindingState::RunBatches { batch_group } => format!("step {} of {EXPANSION_GROUPS}", batch_group + 1),
                PathfindingState::Finish if !planner_watch.waiting => "finishing".to_string(),
                PathfindingState::Finish | PathfindingState::Stopped => "waiting".to_string(),
            };
            ui.label(format!("Planner: {planner}"));
        });
        ui.horizontal(|ui| {
            ui.label("Waypoints:");
            for (action_id, meaning) in LEGEND {
                let (rect, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
                ui.painter().circle_stroke(rect.center(), 5.0, egui::Stroke::new(2.0, egui_color(action_color(action_id))));
                ui.label(meaning);
            }
        });
    });
    Ok(())
}

fn egui_color(color: Color) -> egui::Color32 {
    let [red, green, blue, _] = color.to_srgba().to_u8_array();
    egui::Color32::from_rgb(red, green, blue)
}
