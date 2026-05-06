#![allow(deprecated)]

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

use egui::{pos2, vec2, Align2, Color32, FontId, Stroke};
use glam::{EulerRot, Quat, Vec2, Vec3};
use image::ImageReader;

use crate::engine::{
    assets::{
        is_material_file, is_material_instance_file, ColorParam, MaterialAsset, MaterialDomain,
        MaterialInstanceAsset, ShadingModel, Vec2Param,
    },
    input::InputState,
    renderer::camera::{EditorCamera, EditorRay},
    scene::{
        LandscapeBrushOperation, LandscapeComponent, LightComponent, MeshPrimitive, Scene,
        Transform,
    },
};

use super::{
    ContentBrowser, EditorAction, EditorMode, EditorState, LandscapeEditorTab, MaterialEditorTab,
    ToolMode, TransformGizmoMode, ViewportRect,
};

const LIGHT_PICK_RADIUS_PX: f32 = 18.0;
const GIZMO_PICK_RADIUS_PX: f32 = 10.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GizmoAxis {
    X,
    Y,
    Z,
}

#[derive(Debug, Default)]
pub struct ViewportToolsState {
    active_axis: Option<GizmoAxis>,
    active_mode: Option<TransformGizmoMode>,
}

#[derive(Clone)]
struct PreviewTextureEntry {
    texture: egui::TextureHandle,
    modified: Option<SystemTime>,
}

#[derive(Default)]
pub struct EditorUi {
    preview_cache: HashMap<PathBuf, PreviewTextureEntry>,
}

impl EditorUi {
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        ctx: &egui::Context,
        state: &mut EditorState,
        content_browser: &mut ContentBrowser,
        viewport_tools: &mut ViewportToolsState,
        scene: &mut Scene,
        input: &InputState,
        camera: EditorCamera,
        frame_index: u64,
        delta_seconds: f32,
        elapsed_seconds: f32,
        material_preview_texture_id: Option<egui::TextureId>,
        actions: &mut Vec<EditorAction>,
    ) {
        self.ensure_valid_selection(state, scene);

        self.draw_top_menu(ctx, state, actions);
        self.draw_hierarchy_panel(ctx, state, scene);
        self.draw_inspector_panel(ctx, state, content_browser, scene, actions);
        self.draw_center_region(ctx, state, content_browser, actions);

        self.handle_viewport_interaction(
            ctx,
            state,
            content_browser,
            viewport_tools,
            scene,
            input,
            camera,
            delta_seconds,
            actions,
        );

        self.draw_scene_overlays(ctx, state, scene, camera, input);
        self.draw_console_overlay(
            ctx,
            state,
            content_browser,
            scene,
            frame_index,
            delta_seconds,
            elapsed_seconds,
        );
        self.draw_material_editor_windows(
            ctx,
            state,
            content_browser,
            material_preview_texture_id,
            actions,
        );

        if ctx.input(|i| i.pointer.any_released()) {
            content_browser.clear_dragged_path();
        }
    }

    fn ensure_valid_selection(&self, state: &mut EditorState, scene: &Scene) {
        if state.selected_entity.is_none()
            || state
                .selected_entity
                .is_some_and(|entity| !scene.entities().contains(&entity))
        {
            state.selected_entity = scene.entities().first().copied();
        }
    }

    fn draw_top_menu(
        &mut self,
        ctx: &egui::Context,
        state: &mut EditorState,
        actions: &mut Vec<EditorAction>,
    ) {
        egui::TopBottomPanel::top("iron_editor_top_menu").show(ctx, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.label(egui::RichText::new("Iron Engine").strong());

                ui.separator();

                ui.menu_button("File", |ui| {
                    if ui.button("New Scene").clicked() {
                        actions.push(EditorAction::NewScene);
                        ui.close();
                    }

                    if ui.button("Save Scene").clicked() {
                        actions.push(EditorAction::SaveScene);
                        ui.close();
                    }
                });

                ui.menu_button("View", |ui| {
                    ui.checkbox(&mut state.hierarchy_visible, "Hierarchy");
                    ui.checkbox(&mut state.inspector_visible, "Inspector");
                    ui.checkbox(&mut state.asset_browser_visible, "Content Browser");
                    ui.checkbox(&mut state.console_visible, "Console");
                });

                ui.separator();

                ui.label("Tool:");
                tool_button(ui, &mut state.tool_mode, ToolMode::Select, "Select");
                tool_button(ui, &mut state.tool_mode, ToolMode::Landscape, "Landscape");
                tool_button(ui, &mut state.tool_mode, ToolMode::Light, "Light");

                ui.separator();

                match state.tool_mode {
                    ToolMode::Select => {}
                    ToolMode::Landscape => {
                        if ui.button("Create Landscape").clicked() {
                            actions.push(EditorAction::CreateLandscape(
                                state.landscape_create_settings.clamped(),
                            ));
                        }
                    }
                    ToolMode::Light => {
                        if ui.button("Add Directional Light").clicked() {
                            actions.push(EditorAction::CreateDirectionalLight);
                        }
                    }
                }

                ui.separator();

                if ui
                    .selectable_label(state.mode == EditorMode::Edit, "Edit")
                    .clicked()
                {
                    state.mode = EditorMode::Edit;
                }

                if ui
                    .selectable_label(state.mode == EditorMode::Play, "Play")
                    .clicked()
                {
                    state.mode = EditorMode::Play;
                }

                ui.separator();

                if ui.button("Save").clicked() {
                    actions.push(EditorAction::SaveScene);
                }

                let mode_text = match state.mode {
                    EditorMode::Edit => {
                        egui::RichText::new("Mode: Edit").color(egui::Color32::LIGHT_BLUE)
                    }
                    EditorMode::Play => {
                        egui::RichText::new("Mode: Play").color(egui::Color32::LIGHT_GREEN)
                    }
                };

                ui.label(mode_text);
            });
        });
    }

    fn draw_hierarchy_panel(
        &mut self,
        ctx: &egui::Context,
        state: &mut EditorState,
        scene: &mut Scene,
    ) {
        if !state.hierarchy_visible {
            return;
        }

        egui::SidePanel::left("iron_editor_hierarchy")
            .resizable(true)
            .default_width(230.0)
            .show(ctx, |ui| {
                ui.heading("Hierarchy");
                ui.separator();

                ui.horizontal(|ui| {
                    if ui.button("+ Cube").clicked() {
                        let entity =
                            scene.create_cube(format!("Cube {}", scene.entity_count()), 1.0);

                        if let Some(transform) = scene.transform_mut(entity) {
                            transform.translation = Vec3::ZERO;
                        }

                        state.selected_entity = Some(entity);
                    }

                    let can_delete = state.selected_entity.is_some();
                    if ui
                        .add_enabled(can_delete, egui::Button::new("Delete Selected"))
                        .clicked()
                    {
                        if let Some(entity) = state.selected_entity {
                            scene.destroy_entity(entity);
                            state.selected_entity = scene.entities().first().copied();
                        }
                    }
                });

                ui.separator();

                egui::ScrollArea::vertical()
                    .id_salt("iron_editor_hierarchy_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for entity in scene.entities().to_vec() {
                            let name = scene
                                .name(entity)
                                .map(|name| name.name.as_str())
                                .unwrap_or("Unnamed Entity");

                            let icon = if scene.light(entity).is_some() {
                                "☀"
                            } else if scene.landscape(entity).is_some() {
                                "▤"
                            } else if matches!(
                                scene.mesh_renderer(entity).map(|m| m.primitive),
                                Some(MeshPrimitive::Plane { .. })
                            ) {
                                "▦"
                            } else {
                                "◼"
                            };

                            let selected = state.selected_entity == Some(entity);
                            let label = format!("{icon} {name}  #{}", entity.id());

                            if ui
                                .add_sized(
                                    [ui.available_width(), 0.0],
                                    egui::Button::new(label).selected(selected),
                                )
                                .clicked()
                            {
                                state.selected_entity = Some(entity);
                            }
                        }
                    });
            });
    }

    fn draw_inspector_panel(
        &mut self,
        ctx: &egui::Context,
        state: &mut EditorState,
        content_browser: &ContentBrowser,
        scene: &mut Scene,
        actions: &mut Vec<EditorAction>,
    ) {
        if !state.inspector_visible {
            return;
        }

        egui::SidePanel::right("iron_editor_inspector")
            .resizable(true)
            .default_width(380.0)
            .show(ctx, |ui| {
                ui.heading("Inspector");
                ui.separator();

                egui::ScrollArea::vertical()
                    .id_salt("iron_editor_inspector_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        self.draw_scene_inspector(ui, state, content_browser, scene);

                        if state.tool_mode == ToolMode::Landscape
                            || state
                                .selected_entity
                                .is_some_and(|entity| scene.landscape(entity).is_some())
                        {
                            ui.separator();
                            self.draw_landscape_mode_panel(ui, state, scene, actions);
                        }

                        ui.separator();
                        self.draw_content_inspector(ui, state, content_browser, actions);
                    });
            });
    }

    fn draw_center_region(
        &mut self,
        ctx: &egui::Context,
        state: &mut EditorState,
        content_browser: &mut ContentBrowser,
        actions: &mut Vec<EditorAction>,
    ) {
        egui::CentralPanel::default()
            .frame(egui::Frame::default().fill(egui::Color32::TRANSPARENT))
            .show(ctx, |ui| {
                if state.asset_browser_visible {
                    egui::TopBottomPanel::bottom("iron_editor_bottom_panel_inside_center")
                        .resizable(true)
                        .default_height(340.0)
                        .show_inside(ui, |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("iron_editor_bottom_content_scroll")
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    content_browser.draw(ui, actions);
                                });
                        });
                }

                let rect = ui.max_rect();
                state.viewport_rect_points = Some(rect);

                egui::Frame::default()
                    .fill(egui::Color32::TRANSPARENT)
                    .show(ui, |ui| {
                        ui.set_min_size(rect.size());

                        egui::Frame::default()
                            .fill(egui::Color32::from_rgba_unmultiplied(10, 12, 18, 120))
                            .corner_radius(egui::CornerRadius::same(6))
                            .inner_margin(egui::Margin::same(8))
                            .show(ui, |ui| {
                                ui.label(egui::RichText::new("Viewport").strong());
                                ui.small("RMB + Mouse: look around");
                                ui.small("RMB + WASD: move camera");
                                ui.small("Select Mode: LMB select / gizmo");
                                ui.small("Landscape Mode: LMB sculpt on landscape");
                                ui.small("Ctrl + Shift + F: focus selected");
                            });
                    });
            });

        if let Some(rect) = state.viewport_rect_points {
            let toolbar_rect = egui::Area::new("iron_editor_gizmo_toolbar".into())
                .order(egui::Order::Foreground)
                .fixed_pos(pos2(rect.left() + 12.0, rect.top() + 12.0))
                .show(ctx, |ui| {
                    let response = egui::Frame::default()
                        .fill(egui::Color32::from_rgba_unmultiplied(8, 10, 16, 220))
                        .stroke(egui::Stroke::new(1.0, egui::Color32::from_gray(70)))
                        .corner_radius(egui::CornerRadius::same(6))
                        .inner_margin(egui::Margin::same(6))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                gizmo_mode_button(
                                    ui,
                                    &mut state.transform_gizmo_mode,
                                    TransformGizmoMode::Location,
                                    "Location",
                                );
                                gizmo_mode_button(
                                    ui,
                                    &mut state.transform_gizmo_mode,
                                    TransformGizmoMode::Rotation,
                                    "Rotation",
                                );
                                gizmo_mode_button(
                                    ui,
                                    &mut state.transform_gizmo_mode,
                                    TransformGizmoMode::Scale,
                                    "Scale",
                                );
                            });
                        });

                    response.response.rect
                });

            state.viewport_toolbar_rect_points = Some(toolbar_rect.inner);
        }
    }

    fn draw_scene_inspector(
        &mut self,
        ui: &mut egui::Ui,
        state: &mut EditorState,
        content_browser: &ContentBrowser,
        scene: &mut Scene,
    ) {
        ui.collapsing("Scene Inspector", |ui| {
            let Some(entity) = state.selected_entity else {
                ui.label("No entity selected.");
                return;
            };

            ui.label(format!("Entity ID: {}", entity.id()));
            ui.separator();

            if let Some(name) = scene.name_mut(entity) {
                ui.collapsing("Name", |ui| {
                    ui.text_edit_singleline(&mut name.name);
                });
            }

            if let Some(transform) = scene.transform_mut(entity) {
                ui.separator();
                self.draw_transform_inspector(ui, transform);
            }

            if let Some(mesh_renderer) = scene.mesh_renderer_mut(entity) {
                ui.separator();

                ui.collapsing("Mesh Renderer", |ui| {
                    match &mut mesh_renderer.primitive {
                        MeshPrimitive::Cube { size } => {
                            ui.label("Primitive: Cube");
                            ui.add(egui::DragValue::new(size).prefix("Size ").speed(0.05));
                            *size = (*size).max(0.05);
                        }
                        MeshPrimitive::Plane { size } => {
                            ui.label("Primitive: Plane / Placeholder Terrain Surface");
                            ui.add(egui::DragValue::new(size).prefix("Size ").speed(0.25));
                            *size = (*size).max(1.0);
                        }
                    }

                    ui.separator();

                    draw_asset_slot(
                        ui,
                        "Assigned Material",
                        &mut mesh_renderer.material_asset_path,
                        content_browser,
                        is_material_assignable_path,
                    );
                });
            }

            if let Some(landscape) = scene.landscape_mut(entity) {
                ui.separator();
                self.draw_landscape_component_inspector(ui, landscape, content_browser);
            }

            if let Some(light) = scene.light_mut(entity) {
                ui.separator();
                self.draw_light_inspector(ui, light);
            }
        });
    }

    fn draw_transform_inspector(&self, ui: &mut egui::Ui, transform: &mut Transform) {
        ui.collapsing("Transform", |ui| {
            ui.label("Translation");
            ui.horizontal(|ui| {
                ui.add(
                    egui::DragValue::new(&mut transform.translation.x)
                        .prefix("X ")
                        .speed(0.05),
                );
                ui.add(
                    egui::DragValue::new(&mut transform.translation.y)
                        .prefix("Y ")
                        .speed(0.05),
                );
                ui.add(
                    egui::DragValue::new(&mut transform.translation.z)
                        .prefix("Z ")
                        .speed(0.05),
                );
            });

            ui.separator();

            ui.label("Rotation");
            let (rx, ry, rz) = transform.rotation.to_euler(EulerRot::XYZ);
            let mut rotation_degrees = [rx.to_degrees(), ry.to_degrees(), rz.to_degrees()];

            ui.horizontal(|ui| {
                ui.add(
                    egui::DragValue::new(&mut rotation_degrees[0])
                        .prefix("X ")
                        .speed(0.5),
                );
                ui.add(
                    egui::DragValue::new(&mut rotation_degrees[1])
                        .prefix("Y ")
                        .speed(0.5),
                );
                ui.add(
                    egui::DragValue::new(&mut rotation_degrees[2])
                        .prefix("Z ")
                        .speed(0.5),
                );
            });

            transform.rotation = Quat::from_euler(
                EulerRot::XYZ,
                rotation_degrees[0].to_radians(),
                rotation_degrees[1].to_radians(),
                rotation_degrees[2].to_radians(),
            );

            ui.separator();

            ui.label("Scale");
            ui.horizontal(|ui| {
                ui.add(
                    egui::DragValue::new(&mut transform.scale.x)
                        .prefix("X ")
                        .speed(0.05),
                );
                ui.add(
                    egui::DragValue::new(&mut transform.scale.y)
                        .prefix("Y ")
                        .speed(0.05),
                );
                ui.add(
                    egui::DragValue::new(&mut transform.scale.z)
                        .prefix("Z ")
                        .speed(0.05),
                );
            });

            transform.scale.x = transform.scale.x.max(0.01);
            transform.scale.y = transform.scale.y.max(0.01);
            transform.scale.z = transform.scale.z.max(0.01);
        });
    }

    fn draw_light_inspector(&self, ui: &mut egui::Ui, light: &mut LightComponent) {
        ui.collapsing("Light Component", |ui| match light {
            LightComponent::Directional {
                direction,
                color,
                intensity,
                ambient,
            } => {
                ui.label("Type: Directional Light");

                ui.separator();
                ui.label("Direction");
                ui.horizontal(|ui| {
                    ui.add(
                        egui::DragValue::new(&mut direction.x)
                            .prefix("X ")
                            .speed(0.05),
                    );
                    ui.add(
                        egui::DragValue::new(&mut direction.y)
                            .prefix("Y ")
                            .speed(0.05),
                    );
                    ui.add(
                        egui::DragValue::new(&mut direction.z)
                            .prefix("Z ")
                            .speed(0.05),
                    );
                });

                ui.separator();
                ui.label("Color");
                ui.horizontal(|ui| {
                    ui.add(
                        egui::DragValue::new(&mut color.x)
                            .prefix("R ")
                            .speed(0.01),
                    );
                    ui.add(
                        egui::DragValue::new(&mut color.y)
                            .prefix("G ")
                            .speed(0.01),
                    );
                    ui.add(
                        egui::DragValue::new(&mut color.z)
                            .prefix("B ")
                            .speed(0.01),
                    );
                });

                color.x = color.x.clamp(0.0, 10.0);
                color.y = color.y.clamp(0.0, 10.0);
                color.z = color.z.clamp(0.0, 10.0);

                ui.add(
                    egui::DragValue::new(intensity)
                        .prefix("Intensity ")
                        .speed(0.05),
                );
                *intensity = (*intensity).clamp(0.0, 10.0);

                ui.add(
                    egui::DragValue::new(ambient)
                        .prefix("Ambient ")
                        .speed(0.02),
                );
                *ambient = (*ambient).clamp(0.0, 1.0);
            }

            LightComponent::Point {
                color,
                intensity,
                radius,
            } => {
                ui.label("Type: Point Light");

                ui.horizontal(|ui| {
                    ui.add(
                        egui::DragValue::new(&mut color.x)
                            .prefix("R ")
                            .speed(0.01),
                    );
                    ui.add(
                        egui::DragValue::new(&mut color.y)
                            .prefix("G ")
                            .speed(0.01),
                    );
                    ui.add(
                        egui::DragValue::new(&mut color.z)
                            .prefix("B ")
                            .speed(0.01),
                    );
                });

                ui.add(
                    egui::DragValue::new(intensity)
                        .prefix("Intensity ")
                        .speed(0.05),
                );
                ui.add(
                    egui::DragValue::new(radius)
                        .prefix("Radius ")
                        .speed(0.05),
                );
            }
        });
    }

    fn draw_landscape_component_inspector(
        &self,
        ui: &mut egui::Ui,
        landscape: &mut LandscapeComponent,
        content_browser: &ContentBrowser,
    ) {
        ui.collapsing("Landscape Component", |ui| {
            ui.label(format!("Width: {:.2}", landscape.width));
            ui.label(format!("Depth: {:.2}", landscape.depth));
            ui.label(format!("Resolution X: {}", landscape.resolution_x));
            ui.label(format!("Resolution Z: {}", landscape.resolution_z));
            ui.label(format!("Max Height: {:.2}", landscape.max_height));
            ui.label(format!("Samples: {}", landscape.sample_count()));

            ui.separator();

            draw_asset_slot(
                ui,
                "Landscape Material",
                &mut landscape.material_asset_path,
                content_browser,
                is_material_assignable_path,
            );
        });
    }

    fn draw_landscape_mode_panel(
        &mut self,
        ui: &mut egui::Ui,
        state: &mut EditorState,
        scene: &Scene,
        actions: &mut Vec<EditorAction>,
    ) {
        ui.heading("Landscape Mode");
        ui.separator();

        ui.horizontal(|ui| {
            landscape_tab_button(
                ui,
                &mut state.landscape_tab,
                LandscapeEditorTab::Manage,
                "Manage",
            );
            landscape_tab_button(
                ui,
                &mut state.landscape_tab,
                LandscapeEditorTab::Sculpt,
                "Sculpt",
            );
            landscape_tab_button(
                ui,
                &mut state.landscape_tab,
                LandscapeEditorTab::Paint,
                "Paint",
            );
        });

        ui.separator();

        match state.landscape_tab {
            LandscapeEditorTab::Manage => {
                self.draw_landscape_manage_tab(ui, state, scene, actions);
            }
            LandscapeEditorTab::Sculpt => {
                self.draw_landscape_sculpt_tab(ui, state, scene);
            }
            LandscapeEditorTab::Paint => {
                self.draw_landscape_paint_tab(ui);
            }
        }
    }

    fn draw_landscape_manage_tab(
        &self,
        ui: &mut egui::Ui,
        state: &mut EditorState,
        scene: &Scene,
        actions: &mut Vec<EditorAction>,
    ) {
        ui.label(egui::RichText::new("Create Landscape").strong());

        ui.add(
            egui::DragValue::new(&mut state.landscape_create_settings.width)
                .prefix("Width ")
                .speed(1.0),
        );
        ui.add(
            egui::DragValue::new(&mut state.landscape_create_settings.depth)
                .prefix("Depth ")
                .speed(1.0),
        );
        ui.add(
            egui::DragValue::new(&mut state.landscape_create_settings.resolution_x)
                .prefix("Resolution X ")
                .speed(1.0),
        );
        ui.add(
            egui::DragValue::new(&mut state.landscape_create_settings.resolution_z)
                .prefix("Resolution Z ")
                .speed(1.0),
        );
        ui.add(
            egui::DragValue::new(&mut state.landscape_create_settings.max_height)
                .prefix("Max Height ")
                .speed(0.5),
        );

        state.landscape_create_settings = state.landscape_create_settings.clamped();

        ui.separator();

        if ui.button("Create Landscape").clicked() {
            actions.push(EditorAction::CreateLandscape(
                state.landscape_create_settings.clamped(),
            ));
        }

        ui.separator();

        if let Some(entity) = state.selected_entity {
            if let Some(landscape) = scene.landscape(entity) {
                ui.label(egui::RichText::new("Selected Landscape").strong());
                ui.label(format!("Entity: {}", entity.id()));
                ui.label(format!(
                    "Resolution: {} x {}",
                    landscape.resolution_x, landscape.resolution_z
                ));
                ui.label(format!("Size: {:.1} x {:.1}", landscape.width, landscape.depth));
                ui.label(format!("Samples: {}", landscape.sample_count()));
            } else {
                ui.label("Selected entity is not a landscape.");
            }
        } else {
            ui.label("No landscape selected.");
        }
    }

    fn draw_landscape_sculpt_tab(
        &self,
        ui: &mut egui::Ui,
        state: &mut EditorState,
        scene: &Scene,
    ) {
        ui.label(egui::RichText::new("Sculpt Tools").strong());

        ui.horizontal(|ui| {
            if ui
                .selectable_label(
                    state.landscape_brush_operation == LandscapeBrushOperation::Raise,
                    "Raise",
                )
                .clicked()
            {
                state.landscape_brush_operation = LandscapeBrushOperation::Raise;
            }

            if ui
                .selectable_label(
                    state.landscape_brush_operation == LandscapeBrushOperation::Lower,
                    "Lower",
                )
                .clicked()
            {
                state.landscape_brush_operation = LandscapeBrushOperation::Lower;
            }
        });

        ui.separator();

        ui.add(
            egui::DragValue::new(&mut state.landscape_brush_settings.radius)
                .prefix("Brush Radius ")
                .speed(0.25),
        );

        ui.add(
            egui::DragValue::new(&mut state.landscape_brush_settings.strength)
                .prefix("Brush Strength ")
                .speed(0.1),
        );

        ui.add(
            egui::DragValue::new(&mut state.landscape_brush_settings.falloff)
                .prefix("Brush Falloff ")
                .speed(0.05),
        );

        state.landscape_brush_settings.radius = state.landscape_brush_settings.radius.max(0.1);
        state.landscape_brush_settings.strength = state.landscape_brush_settings.strength.max(0.0);
        state.landscape_brush_settings.falloff =
            state.landscape_brush_settings.falloff.clamp(0.0, 1.0);

        ui.separator();

        ui.label("Usage:");
        ui.small("1. Select Landscape tool");
        ui.small("2. Select a landscape entity");
        ui.small("3. Hold left mouse on the viewport terrain area");

        ui.separator();

        if let Some(entity) = state.selected_entity {
            if scene.landscape(entity).is_some() {
                ui.label("Landscape sculpt target ready.");
            } else {
                ui.colored_label(Color32::YELLOW, "Selected entity is not a landscape.");
            }
        } else {
            ui.colored_label(Color32::YELLOW, "No landscape selected.");
        }
    }

    fn draw_landscape_paint_tab(&self, ui: &mut egui::Ui) {
        ui.label(egui::RichText::new("Paint Tools").strong());
        ui.separator();
        ui.small("Paint layers will come after terrain material assignment.");
        ui.small("Next step: scene component material slots + object material binding.");
    }

    fn draw_content_inspector(
        &mut self,
        ui: &mut egui::Ui,
        state: &mut EditorState,
        content_browser: &ContentBrowser,
        actions: &mut Vec<EditorAction>,
    ) {
        ui.collapsing("Content Inspector", |ui| {
            let Some(selected_path) = content_browser.selected_path().map(PathBuf::from) else {
                ui.label("No content selected.");
                return;
            };

            let metadata = fs::metadata(&selected_path).ok();
            let is_dir = metadata.as_ref().is_some_and(|m| m.is_dir());
            let is_file = metadata.as_ref().is_some_and(|m| m.is_file());

            ui.label(
                egui::RichText::new(
                    selected_path
                        .file_name()
                        .map(|name| name.to_string_lossy().to_string())
                        .unwrap_or_else(|| selected_path.to_string_lossy().to_string()),
                )
                .strong(),
            );

            ui.add(
                egui::Label::new(
                    egui::RichText::new(selected_path.to_string_lossy()).monospace(),
                )
                .wrap(),
            );

            ui.separator();
            ui.label(format!("Type: {}", asset_type_label(&selected_path, is_dir)));

            if is_file {
                if let Some(meta) = metadata {
                    ui.label(format!("Size: {}", format_bytes(meta.len())));
                }
            }

            ui.separator();

            ui.horizontal_wrapped(|ui| {
                if ui.button("Open").clicked() {
                    push_open_action_for_path(&selected_path, actions);
                }

                if ui.button("Explorer").clicked() {
                    actions.push(EditorAction::RevealInExplorer(selected_path.clone()));
                }

                if ui.button("VS Code").clicked() {
                    actions.push(EditorAction::OpenInVsCode(selected_path.clone()));
                }

                if ui.button("Delete").clicked() {
                    actions.push(EditorAction::DeletePath(selected_path.clone()));
                }
            });

            if selected_path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("ron"))
                && !is_material_file(&selected_path)
                && !is_material_instance_file(&selected_path)
            {
                ui.separator();

                if ui.button("Load Scene Asset").clicked() {
                    actions.push(EditorAction::LoadScene(selected_path.clone()));
                }
            }

            if is_material_file(&selected_path) {
                ui.separator();
                self.draw_material_asset_editor(ui, state, &selected_path, content_browser);
            } else if is_material_instance_file(&selected_path) {
                ui.separator();
                self.draw_material_instance_editor(ui, state, &selected_path, content_browser);
            }
        });
    }

    fn draw_material_asset_editor(
        &mut self,
        ui: &mut egui::Ui,
        state: &mut EditorState,
        path: &Path,
        content_browser: &ContentBrowser,
    ) {
        ui.heading("Material Editor");
        ui.separator();

        let needs_reload = state.material_editor.material_asset_draft_path.as_deref() != Some(path);

        if needs_reload {
            state.material_editor.material_asset_draft_path = Some(path.to_path_buf());
            state.material_editor.material_asset_draft = MaterialAsset::load_from_path(path).ok();
        }

        let Some(material) = state.material_editor.material_asset_draft.as_mut() else {
            ui.colored_label(Color32::RED, "Failed to load material.");
            return;
        };

        let before = material.clone();

        ui.horizontal(|ui| {
            ui.label("Name");
            ui.text_edit_singleline(&mut material.name);
        });

        ui.horizontal(|ui| {
            ui.label("Domain");
            egui::ComboBox::from_id_salt(("material_domain_combo", path))
                .selected_text(match material.domain {
                    MaterialDomain::Surface => "Surface",
                    MaterialDomain::Landscape => "Landscape",
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut material.domain, MaterialDomain::Surface, "Surface");
                    ui.selectable_value(
                        &mut material.domain,
                        MaterialDomain::Landscape,
                        "Landscape",
                    );
                });
        });

        ui.horizontal(|ui| {
            ui.label("Shading");
            egui::ComboBox::from_id_salt(("material_shading_combo", path))
                .selected_text(match material.shading_model {
                    ShadingModel::Lit => "Lit",
                    ShadingModel::Unlit => "Unlit",
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut material.shading_model, ShadingModel::Lit, "Lit");
                    ui.selectable_value(
                        &mut material.shading_model,
                        ShadingModel::Unlit,
                        "Unlit",
                    );
                });
        });

        ui.checkbox(&mut material.two_sided, "Two Sided");

        ui.separator();
        ui.label(egui::RichText::new("Texture Slots").strong());

        draw_asset_slot(
            ui,
            "Base Color Texture",
            &mut material.base_color_texture,
            content_browser,
            is_image_asset_path,
        );
        draw_asset_slot(
            ui,
            "Normal Texture",
            &mut material.normal_texture,
            content_browser,
            is_image_asset_path,
        );
        draw_asset_slot(
            ui,
            "ORM Texture",
            &mut material.orm_texture,
            content_browser,
            is_image_asset_path,
        );
        draw_asset_slot(
            ui,
            "Emissive Texture",
            &mut material.emissive_texture,
            content_browser,
            is_image_asset_path,
        );

        ui.separator();
        ui.label(egui::RichText::new("Scalar / Vector Parameters").strong());

        edit_color_param(ui, "Base Color Tint", &mut material.base_color_tint);
        edit_color_param(ui, "Emissive Color", &mut material.emissive_color);

        ui.add(
            egui::Slider::new(&mut material.roughness, 0.0..=1.0)
                .text("Roughness")
                .clamping(egui::SliderClamping::Always),
        );

        ui.add(
            egui::Slider::new(&mut material.metallic, 0.0..=1.0)
                .text("Metallic")
                .clamping(egui::SliderClamping::Always),
        );

        ui.add(
            egui::Slider::new(&mut material.normal_strength, 0.0..=8.0)
                .text("Normal Strength")
                .clamping(egui::SliderClamping::Always),
        );

        edit_vec2_param(ui, "UV Scale", &mut material.uv_scale);

        *material = material.clamped();

        if *material != before {
            let _ = material.save_to_path(path);
        }

        ui.separator();

        if ui.button("Save Material").clicked() {
            let _ = material.save_to_path(path);
        }

        ui.small("Texture slot'una content browser'dan png/jpg sürükleyip bırakabilirsin.");
    }

    fn draw_material_instance_editor(
        &mut self,
        ui: &mut egui::Ui,
        state: &mut EditorState,
        path: &Path,
        content_browser: &ContentBrowser,
    ) {
        ui.heading("Material Instance Editor");
        ui.separator();

        let needs_reload =
            state.material_editor.material_instance_draft_path.as_deref() != Some(path);

        if needs_reload {
            state.material_editor.material_instance_draft_path = Some(path.to_path_buf());
            state.material_editor.material_instance_draft =
                MaterialInstanceAsset::load_from_path(path).ok();
        }

        let Some(instance) = state.material_editor.material_instance_draft.as_mut() else {
            ui.colored_label(Color32::RED, "Failed to load material instance.");
            return;
        };

        let before = instance.clone();

        ui.horizontal(|ui| {
            ui.label("Name");
            ui.text_edit_singleline(&mut instance.name);
        });

        ui.horizontal(|ui| {
            ui.label("Parent Material");
            ui.text_edit_singleline(&mut instance.parent_material);
        });

        ui.separator();
        ui.label(egui::RichText::new("Texture Overrides").strong());

        draw_asset_slot(
            ui,
            "Override Base Color Texture",
            &mut instance.override_base_color_texture,
            content_browser,
            is_image_asset_path,
        );
        draw_asset_slot(
            ui,
            "Override Normal Texture",
            &mut instance.override_normal_texture,
            content_browser,
            is_image_asset_path,
        );
        draw_asset_slot(
            ui,
            "Override ORM Texture",
            &mut instance.override_orm_texture,
            content_browser,
            is_image_asset_path,
        );
        draw_asset_slot(
            ui,
            "Override Emissive Texture",
            &mut instance.override_emissive_texture,
            content_browser,
            is_image_asset_path,
        );

        ui.separator();
        ui.label(egui::RichText::new("Parameter Overrides").strong());

        edit_optional_color_param(
            ui,
            "Override Base Color Tint",
            &mut instance.override_base_color_tint,
        );
        edit_optional_color_param(
            ui,
            "Override Emissive Color",
            &mut instance.override_emissive_color,
        );
        edit_optional_f32(ui, "Override Roughness", &mut instance.override_roughness, 0.0, 1.0);
        edit_optional_f32(ui, "Override Metallic", &mut instance.override_metallic, 0.0, 1.0);
        edit_optional_f32(
            ui,
            "Override Normal Strength",
            &mut instance.override_normal_strength,
            0.0,
            8.0,
        );
        edit_optional_vec2_param(ui, "Override UV Scale", &mut instance.override_uv_scale);

        *instance = instance.clamped();

        if *instance != before {
            let _ = instance.save_to_path(path);
        }

        ui.separator();

        if ui.button("Save Material Instance").clicked() {
            let _ = instance.save_to_path(path);
        }

        ui.small("Texture slot'una content browser'dan png/jpg sürükleyip bırakabilirsin.");
    }

    fn draw_scene_overlays(
        &mut self,
        ctx: &egui::Context,
        state: &EditorState,
        scene: &Scene,
        camera: EditorCamera,
        input: &InputState,
    ) {
        let Some(viewport_rect_points) = state.viewport_rect_points else {
            return;
        };

        let Some(viewport_rect) =
            ViewportRect::from_egui_rect(viewport_rect_points, ctx.pixels_per_point())
        else {
            return;
        };

        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("iron_editor_scene_overlay_painter"),
        ));

        for (entity, _) in scene.lights() {
            let Some(transform) = scene.transform(entity) else {
                continue;
            };

            let Some(screen_px) = camera.project_world_to_viewport_pixels(
                transform.translation,
                viewport_rect.x,
                viewport_rect.y,
                viewport_rect.width,
                viewport_rect.height,
            ) else {
                continue;
            };

            let center = pos2(
                screen_px.x / ctx.pixels_per_point(),
                screen_px.y / ctx.pixels_per_point(),
            );

            let selected = state.selected_entity == Some(entity);

            painter.circle_filled(
                center,
                if selected { 12.0 } else { 10.0 },
                Color32::from_rgb(245, 195, 75),
            );

            painter.circle_stroke(
                center,
                if selected { 14.0 } else { 12.0 },
                Stroke::new(
                    if selected { 3.0 } else { 1.5 },
                    if selected {
                        Color32::WHITE
                    } else {
                        Color32::from_rgb(90, 70, 20)
                    },
                ),
            );

            painter.text(
                center,
                Align2::CENTER_CENTER,
                "☀",
                FontId::proportional(14.0),
                Color32::BLACK,
            );
        }

        if let Some(entity) = state.selected_entity {
            if let Some(transform) = scene.transform(entity) {
                if let Some(screen_px) = camera.project_world_to_viewport_pixels(
                    transform.translation,
                    viewport_rect.x,
                    viewport_rect.y,
                    viewport_rect.width,
                    viewport_rect.height,
                ) {
                    let center = pos2(
                        screen_px.x / ctx.pixels_per_point(),
                        screen_px.y / ctx.pixels_per_point(),
                    );

                    painter.circle_stroke(center, 18.0, Stroke::new(2.0, Color32::YELLOW));
                    painter.circle_stroke(center, 22.0, Stroke::new(1.0, Color32::WHITE));

                    let label = scene
                        .name(entity)
                        .map(|name| name.name.as_str())
                        .unwrap_or("Selected");

                    painter.text(
                        pos2(center.x, center.y - 28.0),
                        Align2::CENTER_BOTTOM,
                        label,
                        FontId::proportional(14.0),
                        Color32::WHITE,
                    );

                    if state.tool_mode == ToolMode::Select {
                        draw_transform_gizmo(
                            &painter,
                            ctx.pixels_per_point(),
                            state.transform_gizmo_mode,
                            camera,
                            viewport_rect,
                            transform.translation,
                        );
                    }
                }
            }
        }

        if state.tool_mode == ToolMode::Landscape {
            if let Some(selected_entity) = state.selected_entity {
                if scene.landscape(selected_entity).is_some() {
                    if let Some((entity, local_x, local_z, _)) =
                        pick_landscape_hit(scene, camera, viewport_rect, input.cursor_position())
                    {
                        if entity == selected_entity {
                            if let Some(transform) = scene.transform(entity) {
                                let world_center = transform
                                    .matrix()
                                    .transform_point3(Vec3::new(local_x, 0.0, local_z));

                                if let Some(screen_px) = camera.project_world_to_viewport_pixels(
                                    world_center,
                                    viewport_rect.x,
                                    viewport_rect.y,
                                    viewport_rect.width,
                                    viewport_rect.height,
                                ) {
                                    let center = pos2(
                                        screen_px.x / ctx.pixels_per_point(),
                                        screen_px.y / ctx.pixels_per_point(),
                                    );

                                    let pixels_per_world = 1.0
                                        / camera_world_per_pixel(
                                            camera,
                                            world_center,
                                            viewport_rect.height,
                                        )
                                        .max(0.0001);

                                    let radius_px =
                                        state.landscape_brush_settings.radius * pixels_per_world;

                                    painter.circle_stroke(
                                        center,
                                        radius_px,
                                        Stroke::new(2.0, Color32::from_rgb(255, 170, 60)),
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    fn draw_console_overlay(
        &mut self,
        ctx: &egui::Context,
        state: &EditorState,
        content_browser: &ContentBrowser,
        scene: &Scene,
        frame_index: u64,
        delta_seconds: f32,
        elapsed_seconds: f32,
    ) {
        if !state.console_visible {
            return;
        }

        let Some(rect) = state.viewport_rect_points else {
            return;
        };

        let panel_width = 360.0;
        let x = (rect.right() - panel_width - 12.0).max(rect.left() + 12.0);
        let y = rect.top() + 56.0;

        egui::Area::new("iron_editor_console_overlay".into())
            .order(egui::Order::Foreground)
            .fixed_pos(egui::pos2(x, y))
            .show(ctx, |ui| {
                egui::Frame::default()
                    .fill(egui::Color32::from_rgba_unmultiplied(8, 10, 16, 210))
                    .stroke(egui::Stroke::new(1.0, egui::Color32::from_gray(70)))
                    .corner_radius(egui::CornerRadius::same(6))
                    .inner_margin(egui::Margin::same(8))
                    .show(ui, |ui| {
                        ui.set_width(panel_width);

                        ui.label(egui::RichText::new("Console").strong());
                        ui.separator();
                        ui.monospace(format!("Frame: {frame_index}"));
                        ui.monospace(format!("Delta: {:.4} ms", delta_seconds * 1000.0));
                        ui.monospace(format!("Elapsed: {:.2} s", elapsed_seconds));
                        ui.monospace(format!("Entities: {}", scene.entity_count()));
                        ui.monospace(format!("Landscapes: {}", scene.landscapes().count()));
                        ui.monospace(format!(
                            "Mode: {}",
                            match state.mode {
                                EditorMode::Edit => "Edit",
                                EditorMode::Play => "Play",
                            }
                        ));
                        ui.monospace(format!("Tool: {}", tool_mode_name(state.tool_mode)));
                        ui.monospace(format!(
                            "Transform: {}",
                            transform_mode_name(state.transform_gizmo_mode)
                        ));
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(format!(
                                    "Current Dir: {}",
                                    content_browser.current_dir().to_string_lossy()
                                ))
                                .monospace(),
                            )
                            .wrap(),
                        );

                        if let Some(selected) = content_browser.selected_path() {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(format!(
                                        "Selected: {}",
                                        selected.to_string_lossy()
                                    ))
                                    .monospace(),
                                )
                                .wrap(),
                            );
                        }
                    });
            });
    }

    fn draw_material_editor_windows(
        &mut self,
        ctx: &egui::Context,
        state: &mut EditorState,
        content_browser: &ContentBrowser,
        material_preview_texture_id: Option<egui::TextureId>,
        actions: &mut Vec<EditorAction>,
    ) {
        if let Some(path) = state.material_editor.open_material_asset.clone() {
            let mut open = true;

            egui::Window::new(format!(
                "Material Editor - {}",
                path.file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("Material")
            ))
            .id(egui::Id::new(("material_editor_window", path.clone())))
            .open(&mut open)
            .default_size(egui::vec2(980.0, 640.0))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt(("material_editor_asset_scroll", &path))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        state.material_editor.selected_tab = Some(MaterialEditorTab::Surface);

                        ui.horizontal(|ui| {
                            ui.heading("Material");
                            ui.separator();
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(path.to_string_lossy()).monospace(),
                                )
                                .wrap(),
                            );
                        });

                        ui.separator();

                        ui.columns(2, |columns| {
                            let (left_cols, right_cols) = columns.split_at_mut(1);
                            let left = &mut left_cols[0];
                            let right = &mut right_cols[0];

                            left.group(|ui| {
                                self.draw_material_asset_preview_panel(
                                    ui,
                                    ctx,
                                    state,
                                    &path,
                                    material_preview_texture_id,
                                );
                            });

                            right.group(|ui| {
                                self.draw_material_asset_editor(ui, state, &path, content_browser);
                            });
                        });
                    });
            });

            if !open {
                actions.push(EditorAction::CloseMaterialEditor);
            }
        }

        if let Some(path) = state.material_editor.open_material_instance.clone() {
            let mut open = true;

            egui::Window::new(format!(
                "Material Instance Editor - {}",
                path.file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("Material Instance")
            ))
            .id(egui::Id::new(("material_instance_editor_window", path.clone())))
            .open(&mut open)
            .default_size(egui::vec2(980.0, 640.0))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt(("material_editor_instance_scroll", &path))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        state.material_editor.selected_tab = Some(MaterialEditorTab::Instance);

                        ui.horizontal(|ui| {
                            ui.heading("Material Instance");
                            ui.separator();
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(path.to_string_lossy()).monospace(),
                                )
                                .wrap(),
                            );
                        });

                        ui.separator();

                        ui.columns(2, |columns| {
                            let (left_cols, right_cols) = columns.split_at_mut(1);
                            let left = &mut left_cols[0];
                            let right = &mut right_cols[0];

                            left.group(|ui| {
                                self.draw_material_instance_preview_panel(
                                    ui,
                                    ctx,
                                    state,
                                    &path,
                                    material_preview_texture_id,
                                );
                            });

                            right.group(|ui| {
                                self.draw_material_instance_editor(
                                    ui,
                                    state,
                                    &path,
                                    content_browser,
                                );
                            });
                        });
                    });
            });

            if !open {
                actions.push(EditorAction::CloseMaterialEditor);
            }
        }
    }

    fn draw_material_asset_preview_panel(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        state: &EditorState,
        material_path: &Path,
        material_preview_texture_id: Option<egui::TextureId>,
    ) {
        let texture_path = state
            .material_editor
            .material_asset_draft
            .as_ref()
            .and_then(|material| {
                material
                    .base_color_texture
                    .as_deref()
                    .and_then(|path| resolve_preview_asset_path(material_path, path))
            });

        self.draw_texture_preview_panel(
            ui,
            ctx,
            "Material Preview",
            texture_path.as_deref(),
            material_preview_texture_id,
        );
    }

    fn draw_material_instance_preview_panel(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        state: &EditorState,
        instance_path: &Path,
        material_preview_texture_id: Option<egui::TextureId>,
    ) {
        let texture_path = state
            .material_editor
            .material_instance_draft
            .as_ref()
            .and_then(|instance| {
                if let Some(texture) = instance.override_base_color_texture.as_deref() {
                    return resolve_preview_asset_path(instance_path, texture);
                }

                let parent_path =
                    resolve_preview_asset_path(instance_path, &instance.parent_material)?;
                let parent_material = MaterialAsset::load_from_path(&parent_path).ok()?;
                let base = parent_material.base_color_texture?;
                resolve_preview_asset_path(&parent_path, &base)
            });

        self.draw_texture_preview_panel(
            ui,
            ctx,
            "Instance Preview",
            texture_path.as_deref(),
            material_preview_texture_id,
        );
    }

    fn draw_texture_preview_panel(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        title: &str,
        texture_path: Option<&Path>,
        material_preview_texture_id: Option<egui::TextureId>,
    ) {
        ui.set_min_height(520.0);
        ui.heading("Preview");
        ui.separator();

        let (preview_rect, _) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), 260.0),
            egui::Sense::hover(),
        );

        let painter = ui.painter();

        painter.rect_filled(preview_rect, 8.0, egui::Color32::from_rgb(28, 28, 34));
        painter.rect_stroke(
            preview_rect,
            8.0,
            egui::Stroke::new(1.0, egui::Color32::from_gray(80)),
            egui::StrokeKind::Outside,
        );

        painter.text(
            preview_rect.center_top() + egui::vec2(0.0, 18.0),
            egui::Align2::CENTER_TOP,
            title,
            egui::FontId::proportional(18.0),
            egui::Color32::WHITE,
        );

        if let Some(texture_id) = material_preview_texture_id {
            let draw_size = egui::vec2(
                (preview_rect.width() - 24.0).max(64.0),
                (preview_rect.height() - 48.0).max(64.0),
            );

            let image_rect = egui::Rect::from_center_size(
                preview_rect.center() + egui::vec2(0.0, 10.0),
                draw_size,
            );

            painter.image(
                texture_id,
                image_rect,
                egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );

            ui.add_space(270.0);
            ui.add(egui::Label::new("GPU material preview.").wrap());
            ui.add(
                egui::Label::new("Scene shader ile aynı material pipeline kullanılıyor.").wrap(),
            );
            return;
        }

        if let Some(texture_path) = texture_path {
            if let Some(texture) = self.load_preview_texture(ctx, texture_path) {
                let image_size = texture.size_vec2();
                let max_size = egui::vec2(
                    (preview_rect.width() - 24.0).max(32.0),
                    (preview_rect.height() - 48.0).max(32.0),
                );

                let scale = (max_size.x / image_size.x)
                    .min(max_size.y / image_size.y)
                    .min(1.0);

                let draw_size = image_size * scale;
                let image_rect = egui::Rect::from_center_size(
                    preview_rect.center() + egui::vec2(0.0, 10.0),
                    draw_size,
                );

                painter.image(
                    texture.id(),
                    image_rect,
                    egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );

                ui.add_space(270.0);
                ui.add(egui::Label::new("Base Color texture canlı preview.").wrap());
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(texture_path.to_string_lossy()).monospace(),
                    )
                    .wrap(),
                );
                return;
            }
        }

        let sphere_center = preview_rect.center() + egui::vec2(0.0, 10.0);
        painter.circle_filled(
            sphere_center,
            68.0,
            egui::Color32::from_rgb(140, 140, 150),
        );
        painter.circle_stroke(
            sphere_center,
            68.0,
            egui::Stroke::new(2.0, egui::Color32::WHITE),
        );

        ui.add_space(270.0);
        ui.add(egui::Label::new("Texture bulunamadı veya atanmadı.").wrap());
        ui.add(egui::Label::new("Texture atanır atanmaz burada preview görünecek.").wrap());
    }

    fn load_preview_texture(
        &mut self,
        ctx: &egui::Context,
        path: &Path,
    ) -> Option<egui::TextureHandle> {
        let modified = fs::metadata(path).ok().and_then(|m| m.modified().ok());

        let needs_reload = match self.preview_cache.get(path) {
            Some(entry) => entry.modified != modified,
            None => true,
        };

        if needs_reload {
            let image = ImageReader::open(path).ok()?.decode().ok()?;
            let rgba = image.to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];

            let color_image = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());

            let texture = ctx.load_texture(
                format!("material_preview::{}", path.to_string_lossy()),
                color_image,
                egui::TextureOptions::LINEAR,
            );

            self.preview_cache.insert(
                path.to_path_buf(),
                PreviewTextureEntry {
                    texture: texture.clone(),
                    modified,
                },
            );

            return Some(texture);
        }

        self.preview_cache.get(path).map(|entry| entry.texture.clone())
    }

    fn handle_viewport_interaction(
        &mut self,
        ctx: &egui::Context,
        state: &mut EditorState,
        content_browser: &ContentBrowser,
        viewport_tools: &mut ViewportToolsState,
        scene: &mut Scene,
        input: &InputState,
        camera: EditorCamera,
        delta_seconds: f32,
        actions: &mut Vec<EditorAction>,
    ) {
        match state.tool_mode {
            ToolMode::Select => self.handle_select_mode_interaction(
                ctx,
                state,
                viewport_tools,
                scene,
                input,
                camera,
                actions,
            ),
            ToolMode::Landscape => self.handle_landscape_mode_interaction(
                ctx,
                state,
                scene,
                input,
                camera,
                delta_seconds,
            ),
            ToolMode::Light => {}
        }

        self.handle_asset_drop_to_viewport(ctx, state, content_browser, scene, input, camera);
    }

    fn handle_select_mode_interaction(
        &mut self,
        ctx: &egui::Context,
        state: &mut EditorState,
        viewport_tools: &mut ViewportToolsState,
        scene: &mut Scene,
        input: &InputState,
        camera: EditorCamera,
        actions: &mut Vec<EditorAction>,
    ) {
        let Some(viewport_rect_points) = state.viewport_rect_points else {
            return;
        };

        let Some(viewport_rect) =
            ViewportRect::from_egui_rect(viewport_rect_points, ctx.pixels_per_point())
        else {
            return;
        };

        if let Some(entity) = state.selected_entity {
            if input.was_key_pressed(winit::keyboard::KeyCode::KeyF)
                && is_ctrl_down(input)
                && is_shift_down(input)
            {
                actions.push(EditorAction::FocusEntity(entity));
            }
        }

        if input.was_mouse_button_released(winit::event::MouseButton::Left) {
            viewport_tools.active_axis = None;
            viewport_tools.active_mode = None;
        }

        let cursor = input.cursor_position();

        let cursor_in_viewport = cursor
            .map(|(x, y)| viewport_rect.contains_point(x, y))
            .unwrap_or(false);

        let cursor_in_toolbar = cursor
            .zip(state.viewport_toolbar_rect_points)
            .map(|((x, y), rect)| {
                let point = pos2(
                    x as f32 / ctx.pixels_per_point(),
                    y as f32 / ctx.pixels_per_point(),
                );
                rect.contains(point)
            })
            .unwrap_or(false);

        let selected_origin = state
            .selected_entity
            .and_then(|entity| scene.transform(entity).map(|t| t.translation));

        let gizmo_hit = selected_origin.and_then(|origin| {
            detect_gizmo_hit(
                state.transform_gizmo_mode,
                camera,
                viewport_rect,
                origin,
                cursor,
            )
        });

        if input.was_mouse_button_pressed(winit::event::MouseButton::Left)
            && cursor_in_viewport
            && !cursor_in_toolbar
        {
            if let Some(axis) = gizmo_hit {
                viewport_tools.active_axis = Some(axis);
                viewport_tools.active_mode = Some(state.transform_gizmo_mode);
            } else if let Some(hit_entity) = pick_entity(scene, camera, viewport_rect, cursor) {
                state.selected_entity = Some(hit_entity);
            } else if let Some((landscape_entity, _, _, _)) =
                pick_landscape_hit(scene, camera, viewport_rect, cursor)
            {
                state.selected_entity = Some(landscape_entity);
            } else {
                state.selected_entity = None;
            }
        }

        if input.is_mouse_button_down(winit::event::MouseButton::Left) {
            if let (Some(entity), Some(axis), Some(mode)) = (
                state.selected_entity,
                viewport_tools.active_axis,
                viewport_tools.active_mode,
            ) {
                if let Some(transform) = scene.transform_mut(entity) {
                    apply_gizmo_drag(
                        transform,
                        mode,
                        axis,
                        camera,
                        viewport_rect,
                        input.mouse_delta(),
                    );
                }
            }
        }
    }

    fn handle_landscape_mode_interaction(
        &mut self,
        ctx: &egui::Context,
        state: &mut EditorState,
        scene: &mut Scene,
        input: &InputState,
        camera: EditorCamera,
        delta_seconds: f32,
    ) {
        let Some(viewport_rect_points) = state.viewport_rect_points else {
            return;
        };

        let Some(viewport_rect) =
            ViewportRect::from_egui_rect(viewport_rect_points, ctx.pixels_per_point())
        else {
            return;
        };

        let cursor = input.cursor_position();

        let cursor_in_viewport = cursor
            .map(|(x, y)| viewport_rect.contains_point(x, y))
            .unwrap_or(false);

        let cursor_in_toolbar = cursor
            .zip(state.viewport_toolbar_rect_points)
            .map(|((x, y), rect)| {
                let point = pos2(
                    x as f32 / ctx.pixels_per_point(),
                    y as f32 / ctx.pixels_per_point(),
                );
                rect.contains(point)
            })
            .unwrap_or(false);

        if !cursor_in_viewport || cursor_in_toolbar {
            return;
        }

        if input.was_mouse_button_pressed(winit::event::MouseButton::Left) {
            if let Some((entity, _, _, _)) =
                pick_landscape_hit(scene, camera, viewport_rect, cursor)
            {
                state.selected_entity = Some(entity);
            }
        }

        if !input.is_mouse_button_down(winit::event::MouseButton::Left) {
            return;
        }

        let Some(selected_entity) = state.selected_entity else {
            return;
        };

        let Some((hit_entity, local_x, local_z, _)) =
            pick_landscape_hit(scene, camera, viewport_rect, cursor)
        else {
            return;
        };

        if hit_entity != selected_entity {
            return;
        }

        let brush = state.landscape_brush_settings;
        let op = state.landscape_brush_operation;

        if let Some(landscape) = scene.landscape_mut(selected_entity) {
            landscape.apply_brush(local_x, local_z, brush, op, delta_seconds);
        }
    }

    fn handle_asset_drop_to_viewport(
        &mut self,
        ctx: &egui::Context,
        state: &mut EditorState,
        content_browser: &ContentBrowser,
        scene: &mut Scene,
        input: &InputState,
        camera: EditorCamera,
    ) {
        let Some(dragged_path) = content_browser.dragged_path() else {
            return;
        };

        if !is_material_assignable_path(dragged_path) {
            return;
        }

        if !ctx.input(|i| i.pointer.any_released()) {
            return;
        }

        let Some(viewport_rect_points) = state.viewport_rect_points else {
            return;
        };

        let Some(viewport_rect) =
            ViewportRect::from_egui_rect(viewport_rect_points, ctx.pixels_per_point())
        else {
            return;
        };

        let cursor = input.cursor_position();

        let cursor_in_viewport = cursor
            .map(|(x, y)| viewport_rect.contains_point(x, y))
            .unwrap_or(false);

        if !cursor_in_viewport {
            return;
        }

        let target_entity = pick_entity(scene, camera, viewport_rect, cursor)
            .or_else(|| {
                pick_landscape_hit(scene, camera, viewport_rect, cursor)
                    .map(|(entity, _, _, _)| entity)
            })
            .or(state.selected_entity);

        let Some(entity) = target_entity else {
            return;
        };

        let material_path = normalize_asset_path(dragged_path);

        if let Some(mesh_renderer) = scene.mesh_renderer_mut(entity) {
            mesh_renderer.material_asset_path = Some(material_path.clone());
            state.selected_entity = Some(entity);
            return;
        }

        if let Some(landscape) = scene.landscape_mut(entity) {
            landscape.material_asset_path = Some(material_path);
            state.selected_entity = Some(entity);
        }
    }
}

fn tool_button(ui: &mut egui::Ui, current: &mut ToolMode, target: ToolMode, label: &str) {
    if ui.selectable_label(*current == target, label).clicked() {
        *current = target;
    }
}

fn landscape_tab_button(
    ui: &mut egui::Ui,
    current: &mut LandscapeEditorTab,
    target: LandscapeEditorTab,
    label: &str,
) {
    if ui.selectable_label(*current == target, label).clicked() {
        *current = target;
    }
}

fn gizmo_mode_button(
    ui: &mut egui::Ui,
    current: &mut TransformGizmoMode,
    target: TransformGizmoMode,
    label: &str,
) {
    if ui.selectable_label(*current == target, label).clicked() {
        *current = target;
    }
}

fn tool_mode_name(mode: ToolMode) -> &'static str {
    match mode {
        ToolMode::Select => "Select",
        ToolMode::Landscape => "Landscape",
        ToolMode::Light => "Light",
    }
}

fn transform_mode_name(mode: TransformGizmoMode) -> &'static str {
    match mode {
        TransformGizmoMode::Location => "Location",
        TransformGizmoMode::Rotation => "Rotation",
        TransformGizmoMode::Scale => "Scale",
    }
}

fn is_ctrl_down(input: &InputState) -> bool {
    input.is_key_down(winit::keyboard::KeyCode::ControlLeft)
        || input.is_key_down(winit::keyboard::KeyCode::ControlRight)
}

fn is_shift_down(input: &InputState) -> bool {
    input.is_key_down(winit::keyboard::KeyCode::ShiftLeft)
        || input.is_key_down(winit::keyboard::KeyCode::ShiftRight)
}

fn detect_gizmo_hit(
    mode: TransformGizmoMode,
    camera: EditorCamera,
    viewport_rect: ViewportRect,
    origin: Vec3,
    cursor: Option<(f64, f64)>,
) -> Option<GizmoAxis> {
    let (cursor_x, cursor_y) = cursor?;
    let cursor = Vec2::new(cursor_x as f32, cursor_y as f32);

    let center = camera.project_world_to_viewport_pixels(
        origin,
        viewport_rect.x,
        viewport_rect.y,
        viewport_rect.width,
        viewport_rect.height,
    )?;

    match mode {
        TransformGizmoMode::Location | TransformGizmoMode::Scale => {
            let handle_world_length = gizmo_world_length(camera, origin);

            let x_end = camera.project_world_to_viewport_pixels(
                origin + Vec3::X * handle_world_length,
                viewport_rect.x,
                viewport_rect.y,
                viewport_rect.width,
                viewport_rect.height,
            )?;
            let y_end = camera.project_world_to_viewport_pixels(
                origin + Vec3::Y * handle_world_length,
                viewport_rect.x,
                viewport_rect.y,
                viewport_rect.width,
                viewport_rect.height,
            )?;
            let z_end = camera.project_world_to_viewport_pixels(
                origin + Vec3::Z * handle_world_length,
                viewport_rect.x,
                viewport_rect.y,
                viewport_rect.width,
                viewport_rect.height,
            )?;

            let x_dist = distance_point_to_segment(cursor, center, x_end);
            let y_dist = distance_point_to_segment(cursor, center, y_end);
            let z_dist = distance_point_to_segment(cursor, center, z_end);

            let mut best: Option<(GizmoAxis, f32)> = None;

            for (axis, dist) in [
                (GizmoAxis::X, x_dist),
                (GizmoAxis::Y, y_dist),
                (GizmoAxis::Z, z_dist),
            ] {
                if dist <= GIZMO_PICK_RADIUS_PX {
                    match best {
                        Some((_, best_dist)) if dist >= best_dist => {}
                        _ => best = Some((axis, dist)),
                    }
                }
            }

            best.map(|(axis, _)| axis)
        }
        TransformGizmoMode::Rotation => {
            let distance = cursor.distance(center);

            for (axis, radius) in [
                (GizmoAxis::X, 36.0),
                (GizmoAxis::Y, 50.0),
                (GizmoAxis::Z, 64.0),
            ] {
                if (distance - radius).abs() <= 6.0 {
                    return Some(axis);
                }
            }

            None
        }
    }
}

fn draw_transform_gizmo(
    painter: &egui::Painter,
    pixels_per_point: f32,
    mode: TransformGizmoMode,
    camera: EditorCamera,
    viewport_rect: ViewportRect,
    origin: Vec3,
) {
    let Some(center_px) = camera.project_world_to_viewport_pixels(
        origin,
        viewport_rect.x,
        viewport_rect.y,
        viewport_rect.width,
        viewport_rect.height,
    ) else {
        return;
    };

    let center = pos2(center_px.x / pixels_per_point, center_px.y / pixels_per_point);

    match mode {
        TransformGizmoMode::Location | TransformGizmoMode::Scale => {
            let handle_world_length = gizmo_world_length(camera, origin);

            for (dir, color) in [
                (Vec3::X, Color32::from_rgb(220, 70, 70)),
                (Vec3::Y, Color32::from_rgb(80, 220, 100)),
                (Vec3::Z, Color32::from_rgb(80, 150, 255)),
            ] {
                let Some(end_px) = camera.project_world_to_viewport_pixels(
                    origin + dir * handle_world_length,
                    viewport_rect.x,
                    viewport_rect.y,
                    viewport_rect.width,
                    viewport_rect.height,
                ) else {
                    continue;
                };

                let end = pos2(end_px.x / pixels_per_point, end_px.y / pixels_per_point);

                painter.line_segment([center, end], Stroke::new(2.5, color));

                match mode {
                    TransformGizmoMode::Location => {
                        painter.circle_filled(end, 4.5, color);
                    }
                    TransformGizmoMode::Scale => {
                        let rect = egui::Rect::from_center_size(end, vec2(9.0, 9.0));
                        painter.rect_filled(rect, 1.0, color);
                    }
                    TransformGizmoMode::Rotation => {}
                }
            }

            painter.circle_filled(center, 4.0, Color32::WHITE);
        }
        TransformGizmoMode::Rotation => {
            for (radius, color) in [
                (36.0, Color32::from_rgb(220, 70, 70)),
                (50.0, Color32::from_rgb(80, 220, 100)),
                (64.0, Color32::from_rgb(80, 150, 255)),
            ] {
                painter.circle_stroke(center, radius, Stroke::new(2.0, color));
            }

            painter.circle_filled(center, 4.0, Color32::WHITE);
        }
    }
}

fn apply_gizmo_drag(
    transform: &mut Transform,
    mode: TransformGizmoMode,
    axis: GizmoAxis,
    camera: EditorCamera,
    viewport_rect: ViewportRect,
    mouse_delta: (f64, f64),
) {
    let mouse_delta = Vec2::new(mouse_delta.0 as f32, mouse_delta.1 as f32);

    if mouse_delta.length_squared() <= f32::EPSILON {
        return;
    }

    match mode {
        TransformGizmoMode::Location => {
            let Some(axis_screen) =
                projected_axis_screen_dir(camera, viewport_rect, transform.translation, axis)
            else {
                return;
            };

            let projected_pixels = mouse_delta.dot(axis_screen);
            let world_per_pixel =
                camera_world_per_pixel(camera, transform.translation, viewport_rect.height);

            transform.translation += gizmo_axis_world(axis) * projected_pixels * world_per_pixel;
        }
        TransformGizmoMode::Scale => {
            let Some(axis_screen) =
                projected_axis_screen_dir(camera, viewport_rect, transform.translation, axis)
            else {
                return;
            };

            let projected_pixels = mouse_delta.dot(axis_screen);
            let world_per_pixel =
                camera_world_per_pixel(camera, transform.translation, viewport_rect.height);

            let delta = projected_pixels * world_per_pixel * 0.5;

            match axis {
                GizmoAxis::X => transform.scale.x = (transform.scale.x + delta).max(0.01),
                GizmoAxis::Y => transform.scale.y = (transform.scale.y + delta).max(0.01),
                GizmoAxis::Z => transform.scale.z = (transform.scale.z + delta).max(0.01),
            }
        }
        TransformGizmoMode::Rotation => {
            let angle_delta = (mouse_delta.x + mouse_delta.y) * 0.01;
            transform.rotation =
                Quat::from_axis_angle(gizmo_axis_world(axis), angle_delta) * transform.rotation;
        }
    }
}

fn projected_axis_screen_dir(
    camera: EditorCamera,
    viewport_rect: ViewportRect,
    origin: Vec3,
    axis: GizmoAxis,
) -> Option<Vec2> {
    let handle_world_length = gizmo_world_length(camera, origin);

    let start = camera.project_world_to_viewport_pixels(
        origin,
        viewport_rect.x,
        viewport_rect.y,
        viewport_rect.width,
        viewport_rect.height,
    )?;

    let end = camera.project_world_to_viewport_pixels(
        origin + gizmo_axis_world(axis) * handle_world_length,
        viewport_rect.x,
        viewport_rect.y,
        viewport_rect.width,
        viewport_rect.height,
    )?;

    let dir = end - start;
    if dir.length_squared() <= 0.0001 {
        return None;
    }

    Some(dir.normalize())
}

fn gizmo_world_length(camera: EditorCamera, origin: Vec3) -> f32 {
    (camera.position.distance(origin) * 0.18).max(0.75)
}

fn camera_world_per_pixel(camera: EditorCamera, world_position: Vec3, viewport_height: u32) -> f32 {
    let distance = camera.position.distance(world_position).max(0.1);
    let height = viewport_height.max(1) as f32;
    2.0 * (camera.fov_y_radians * 0.5).tan() * distance / height
}

fn gizmo_axis_world(axis: GizmoAxis) -> Vec3 {
    match axis {
        GizmoAxis::X => Vec3::X,
        GizmoAxis::Y => Vec3::Y,
        GizmoAxis::Z => Vec3::Z,
    }
}

fn pick_entity(
    scene: &Scene,
    camera: EditorCamera,
    viewport_rect: ViewportRect,
    cursor: Option<(f64, f64)>,
) -> Option<crate::engine::scene::Entity> {
    let (cursor_x, cursor_y) = cursor?;
    let cursor_vec = Vec2::new(cursor_x as f32, cursor_y as f32);

    let mut best_light: Option<(crate::engine::scene::Entity, f32)> = None;

    for (entity, _) in scene.lights() {
        let Some(transform) = scene.transform(entity) else {
            continue;
        };

        let Some(screen_px) = camera.project_world_to_viewport_pixels(
            transform.translation,
            viewport_rect.x,
            viewport_rect.y,
            viewport_rect.width,
            viewport_rect.height,
        ) else {
            continue;
        };

        let dist = cursor_vec.distance(screen_px);
        if dist <= LIGHT_PICK_RADIUS_PX {
            match best_light {
                Some((_, best_dist)) if dist >= best_dist => {}
                _ => best_light = Some((entity, dist)),
            }
        }
    }

    if let Some((entity, _)) = best_light {
        return Some(entity);
    }

    let ray = camera.ray_from_viewport_pixels(
        cursor_x,
        cursor_y,
        viewport_rect.x,
        viewport_rect.y,
        viewport_rect.width,
        viewport_rect.height,
    )?;

    let mut best_hit: Option<(crate::engine::scene::Entity, f32)> = None;

    for (entity, mesh_renderer) in scene.mesh_renderers() {
        let Some(transform) = scene.transform(entity) else {
            continue;
        };

        let hit_distance = match mesh_renderer.primitive {
            MeshPrimitive::Cube { size } => raycast_cube(&ray, transform, size),
            MeshPrimitive::Plane { size } => raycast_plane(&ray, transform, size),
        };

        if let Some(distance) = hit_distance {
            match best_hit {
                Some((_, best_distance)) if distance >= best_distance => {}
                _ => best_hit = Some((entity, distance)),
            }
        }
    }

    best_hit.map(|(entity, _)| entity)
}

fn pick_landscape_hit(
    scene: &Scene,
    camera: EditorCamera,
    viewport_rect: ViewportRect,
    cursor: Option<(f64, f64)>,
) -> Option<(crate::engine::scene::Entity, f32, f32, f32)> {
    let (cursor_x, cursor_y) = cursor?;
    let ray = camera.ray_from_viewport_pixels(
        cursor_x,
        cursor_y,
        viewport_rect.x,
        viewport_rect.y,
        viewport_rect.width,
        viewport_rect.height,
    )?;

    let mut best_hit: Option<(crate::engine::scene::Entity, f32, f32, f32)> = None;

    for (entity, landscape) in scene.landscapes() {
        let Some(transform) = scene.transform(entity) else {
            continue;
        };

        let inv_model = transform.matrix().inverse();
        let local_origin = inv_model.transform_point3(ray.origin);
        let local_dir = inv_model.transform_vector3(ray.direction);

        if local_dir.y.abs() < 0.00001 {
            continue;
        }

        let t = -local_origin.y / local_dir.y;
        if t < 0.0 {
            continue;
        }

        let hit_local = local_origin + local_dir * t;

        let half_width = landscape.width * 0.5;
        let half_depth = landscape.depth * 0.5;

        if hit_local.x < -half_width
            || hit_local.x > half_width
            || hit_local.z < -half_depth
            || hit_local.z > half_depth
        {
            continue;
        }

        match best_hit {
            Some((_, _, _, best_t)) if t >= best_t => {}
            _ => best_hit = Some((entity, hit_local.x, hit_local.z, t)),
        }
    }

    best_hit
}

fn raycast_cube(ray: &EditorRay, transform: &Transform, size: f32) -> Option<f32> {
    let model = transform.matrix() * glam::Mat4::from_scale(Vec3::splat(size));
    let inv_model = model.inverse();

    let local_origin = inv_model.transform_point3(ray.origin);
    let local_dir = inv_model.transform_vector3(ray.direction);

    ray_aabb_intersection(local_origin, local_dir, Vec3::splat(-0.5), Vec3::splat(0.5))
}

fn raycast_plane(ray: &EditorRay, transform: &Transform, size: f32) -> Option<f32> {
    let model = transform.matrix() * glam::Mat4::from_scale(Vec3::splat(size));
    let inv_model = model.inverse();

    let local_origin = inv_model.transform_point3(ray.origin);
    let local_dir = inv_model.transform_vector3(ray.direction);

    if local_dir.y.abs() < 0.00001 {
        return None;
    }

    let t = -local_origin.y / local_dir.y;
    if t < 0.0 {
        return None;
    }

    let hit = local_origin + local_dir * t;

    if hit.x < -0.5 || hit.x > 0.5 || hit.z < -0.5 || hit.z > 0.5 {
        return None;
    }

    Some(t)
}

fn ray_aabb_intersection(origin: Vec3, dir: Vec3, min: Vec3, max: Vec3) -> Option<f32> {
    let inv_x = if dir.x.abs() > 0.000001 {
        1.0 / dir.x
    } else {
        f32::INFINITY
    };
    let inv_y = if dir.y.abs() > 0.000001 {
        1.0 / dir.y
    } else {
        f32::INFINITY
    };
    let inv_z = if dir.z.abs() > 0.000001 {
        1.0 / dir.z
    } else {
        f32::INFINITY
    };

    let mut tmin = (min.x - origin.x) * inv_x;
    let mut tmax = (max.x - origin.x) * inv_x;
    if tmin > tmax {
        std::mem::swap(&mut tmin, &mut tmax);
    }

    let mut tymin = (min.y - origin.y) * inv_y;
    let mut tymax = (max.y - origin.y) * inv_y;
    if tymin > tymax {
        std::mem::swap(&mut tymin, &mut tymax);
    }

    if tmin > tymax || tymin > tmax {
        return None;
    }

    if tymin > tmin {
        tmin = tymin;
    }
    if tymax < tmax {
        tmax = tymax;
    }

    let mut tzmin = (min.z - origin.z) * inv_z;
    let mut tzmax = (max.z - origin.z) * inv_z;
    if tzmin > tzmax {
        std::mem::swap(&mut tzmin, &mut tzmax);
    }

    if tmin > tzmax || tzmin > tmax {
        return None;
    }

    if tzmin > tmin {
        tmin = tzmin;
    }
    if tzmax < tmax {
        tmax = tzmax;
    }

    if tmax < 0.0 {
        None
    } else {
        Some(tmin.max(0.0))
    }
}

fn distance_point_to_segment(point: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let ab_len_sq = ab.length_squared();

    if ab_len_sq <= f32::EPSILON {
        return point.distance(a);
    }

    let t = ((point - a).dot(ab) / ab_len_sq).clamp(0.0, 1.0);
    let closest = a + ab * t;
    point.distance(closest)
}

fn push_open_action_for_path(path: &Path, actions: &mut Vec<EditorAction>) {
    if is_material_file(path) {
        actions.push(EditorAction::OpenMaterialAssetEditor(path.to_path_buf()));
        return;
    }

    if is_material_instance_file(path) {
        actions.push(EditorAction::OpenMaterialInstanceEditor(path.to_path_buf()));
        return;
    }

    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase());

    match extension.as_deref() {
        Some("ron") => actions.push(EditorAction::LoadScene(path.to_path_buf())),
        Some("rs" | "wgsl" | "toml" | "json" | "txt" | "md" | "yml" | "yaml") => {
            actions.push(EditorAction::OpenInVsCode(path.to_path_buf()))
        }
        _ => actions.push(EditorAction::OpenExternal(path.to_path_buf())),
    }
}

fn asset_type_label(path: &Path, is_dir: bool) -> String {
    if is_dir {
        return "Directory".to_string();
    }

    let path_text = path.to_string_lossy().to_ascii_lowercase();

    if path_text.ends_with(".ironmat.ron") {
        return "Material Asset".to_string();
    }

    if path_text.ends_with(".ironmatinst.ron") {
        return "Material Instance Asset".to_string();
    }

    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase());

    match extension.as_deref() {
        Some("png" | "jpg" | "jpeg" | "bmp" | "tga") => "Texture/Image".to_string(),
        Some("wav" | "ogg" | "mp3") => "Audio".to_string(),
        Some("gltf" | "glb" | "fbx" | "obj") => "Model".to_string(),
        Some("ron") => "RON Asset / Scene".to_string(),
        Some("json") => "JSON Asset".to_string(),
        Some("toml") => "TOML Config".to_string(),
        Some("wgsl") => "Shader".to_string(),
        Some("rs") => "Rust Script/Code".to_string(),
        Some(ext) => format!("File (.{ext})"),
        None => "File".to_string(),
    }
}

fn format_bytes(size: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;

    let size_f = size as f64;

    if size_f >= GB {
        format!("{:.2} GB", size_f / GB)
    } else if size_f >= MB {
        format!("{:.2} MB", size_f / MB)
    } else if size_f >= KB {
        format!("{:.2} KB", size_f / KB)
    } else {
        format!("{size} B")
    }
}

fn normalize_asset_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn is_material_assignable_path(path: &Path) -> bool {
    is_material_file(path) || is_material_instance_file(path)
}

fn is_image_asset_path(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase())
        .is_some_and(|ext| matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "bmp" | "tga"))
}

fn resolve_preview_asset_path(base_file: &Path, raw_path: &str) -> Option<PathBuf> {
    let raw = PathBuf::from(raw_path);

    if raw.is_absolute() {
        return Some(raw);
    }

    if raw.exists() {
        return Some(raw);
    }

    if raw.starts_with("assets") {
        return Some(raw);
    }

    if let Some(parent) = base_file.parent() {
        let candidate = parent.join(&raw);
        if candidate.exists() {
            return Some(candidate);
        }
    }

    Some(PathBuf::from("assets").join(raw))
}

fn draw_asset_slot<F>(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut Option<String>,
    content_browser: &ContentBrowser,
    accept: F,
) where
    F: Fn(&Path) -> bool,
{
    ui.label(label);

    let current_text = value
        .clone()
        .unwrap_or_else(|| "Drop asset here".to_string());

    let desired_size = egui::vec2(ui.available_width(), 56.0);
    let (rect, response) = ui.allocate_exact_size(desired_size, egui::Sense::click());

    let dragged_valid = content_browser.dragged_path().is_some_and(|path| accept(path));
    let hovered_as_drop_target = response.hovered() && dragged_valid;

    let fill = if hovered_as_drop_target {
        egui::Color32::from_rgb(50, 90, 70)
    } else {
        egui::Color32::from_rgb(40, 40, 46)
    };

    let stroke = if hovered_as_drop_target {
        egui::Stroke::new(2.0, egui::Color32::LIGHT_GREEN)
    } else {
        egui::Stroke::new(1.0, egui::Color32::from_gray(90))
    };

    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 6.0, fill);
    painter.rect_stroke(rect, 6.0, stroke, egui::StrokeKind::Outside);

    let text_rect = rect.shrink2(egui::vec2(8.0, 8.0));
    ui.put(
        text_rect,
        egui::Label::new(
            egui::RichText::new(current_text)
                .size(13.0)
                .color(egui::Color32::WHITE),
        )
        .wrap(),
    );

    if hovered_as_drop_target {
        ui.ctx().request_repaint();

        if let Some(dragged) = content_browser.dragged_path() {
            if ui.ctx().input(|i| i.pointer.any_released()) {
                *value = Some(normalize_asset_path(dragged));
            }
        }
    }

    ui.horizontal_wrapped(|ui| {
        if ui.button("Use Selected").clicked() {
            if let Some(selected) = content_browser.selected_path() {
                if accept(selected) {
                    *value = Some(normalize_asset_path(selected));
                }
            }
        }

        if ui.button("Clear").clicked() {
            *value = None;
        }
    });

    if let Some(current) = value.as_mut() {
        ui.text_edit_singleline(current);

        if current.trim().is_empty() {
            *value = None;
        }
    }

    ui.add_space(6.0);
}

fn edit_color_param(ui: &mut egui::Ui, label: &str, value: &mut ColorParam) {
    ui.collapsing(label, |ui| {
        ui.add(
            egui::Slider::new(&mut value.r, 0.0..=1.0)
                .text("R")
                .clamping(egui::SliderClamping::Always),
        );
        ui.add(
            egui::Slider::new(&mut value.g, 0.0..=1.0)
                .text("G")
                .clamping(egui::SliderClamping::Always),
        );
        ui.add(
            egui::Slider::new(&mut value.b, 0.0..=1.0)
                .text("B")
                .clamping(egui::SliderClamping::Always),
        );
        ui.add(
            egui::Slider::new(&mut value.a, 0.0..=1.0)
                .text("A")
                .clamping(egui::SliderClamping::Always),
        );
    });
}

fn edit_vec2_param(ui: &mut egui::Ui, label: &str, value: &mut Vec2Param) {
    ui.collapsing(label, |ui| {
        ui.add(
            egui::DragValue::new(&mut value.x)
                .prefix("X ")
                .speed(0.01),
        );
        ui.add(
            egui::DragValue::new(&mut value.y)
                .prefix("Y ")
                .speed(0.01),
        );

        value.x = value.x.max(0.001);
        value.y = value.y.max(0.001);
    });
}

fn edit_optional_color_param(ui: &mut egui::Ui, label: &str, value: &mut Option<ColorParam>) {
    ui.collapsing(label, |ui| {
        let enabled = value.is_some();
        let mut enabled_local = enabled;

        ui.checkbox(&mut enabled_local, "Override");

        if enabled_local && value.is_none() {
            *value = Some(ColorParam::default());
        } else if !enabled_local {
            *value = None;
        }

        if let Some(current) = value.as_mut() {
            ui.add(
                egui::Slider::new(&mut current.r, 0.0..=1.0)
                    .text("R")
                    .clamping(egui::SliderClamping::Always),
            );
            ui.add(
                egui::Slider::new(&mut current.g, 0.0..=1.0)
                    .text("G")
                    .clamping(egui::SliderClamping::Always),
            );
            ui.add(
                egui::Slider::new(&mut current.b, 0.0..=1.0)
                    .text("B")
                    .clamping(egui::SliderClamping::Always),
            );
            ui.add(
                egui::Slider::new(&mut current.a, 0.0..=1.0)
                    .text("A")
                    .clamping(egui::SliderClamping::Always),
            );
        }
    });
}

fn edit_optional_f32(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut Option<f32>,
    min: f32,
    max: f32,
) {
    ui.horizontal(|ui| {
        let mut enabled = value.is_some();
        if ui.checkbox(&mut enabled, label).changed() {
            if enabled && value.is_none() {
                *value = Some(min);
            } else if !enabled {
                *value = None;
            }
        }

        if let Some(current) = value.as_mut() {
            ui.add(egui::Slider::new(current, min..=max).clamping(egui::SliderClamping::Always));
        }
    });
}

fn edit_optional_vec2_param(ui: &mut egui::Ui, label: &str, value: &mut Option<Vec2Param>) {
    ui.collapsing(label, |ui| {
        let mut enabled = value.is_some();
        ui.checkbox(&mut enabled, "Override");

        if enabled && value.is_none() {
            *value = Some(Vec2Param::default());
        } else if !enabled {
            *value = None;
        }

        if let Some(current) = value.as_mut() {
            ui.add(
                egui::DragValue::new(&mut current.x)
                    .prefix("X ")
                    .speed(0.01),
            );
            ui.add(
                egui::DragValue::new(&mut current.y)
                    .prefix("Y ")
                    .speed(0.01),
            );

            current.x = current.x.max(0.001);
            current.y = current.y.max(0.001);
        }
    });
}