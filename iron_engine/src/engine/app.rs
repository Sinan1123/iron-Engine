use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::Arc,
};

use anyhow::{Context, Result};
use glam::{Quat, Vec3};
use tracing::{error, info, warn};
use winit::{
    application::ApplicationHandler,
    event::{DeviceEvent, DeviceId, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    window::{CursorGrabMode, Window, WindowId},
};

use crate::engine::{
    assets::{asset_relative_path_string, AssetManager, MaterialDomain},
    editor::{Editor, EditorAction, ViewportRect},
    input::InputState,
    renderer::Renderer,
    scene::{Entity, LandscapeCreateSettings, MeshPrimitive, Scene},
    time::Time,
    window::WindowConfig,
    EngineConfig,
};

const DEV_SCENE_PATH: &str = "assets/scenes/dev_scene.ron";

pub fn run(config: EngineConfig) -> Result<()> {
    let _ = tracing_subscriber::fmt().with_target(false).try_init();

    info!("Starting Iron Engine");

    let event_loop = EventLoop::new().context("Failed to create winit event loop")?;
    event_loop.set_control_flow(ControlFlow::Poll);

    let mut app = IronApplication::new(config);
    event_loop
        .run_app(&mut app)
        .context("Iron Engine event loop failed")?;

    Ok(())
}

pub struct IronApplication {
    config: EngineConfig,
    window: Option<Arc<Window>>,
    renderer: Option<Renderer>,
    editor: Option<Editor>,

    input: InputState,
    time: Time,

    scene: Scene,
    assets: AssetManager,
    rotating_cube: Option<Entity>,
    current_scene_path: PathBuf,

    last_viewport_rect: Option<ViewportRect>,
    camera_capture_active: bool,
}

impl IronApplication {
    pub fn new(config: EngineConfig) -> Self {
        let (scene, rotating_cube) = Self::build_default_scene();

        Self {
            config,
            window: None,
            renderer: None,
            editor: None,
            input: InputState::default(),
            time: Time::new(),
            scene,
            assets: AssetManager::new(),
            rotating_cube,
            current_scene_path: PathBuf::from(DEV_SCENE_PATH),
            last_viewport_rect: None,
            camera_capture_active: false,
        }
    }

    fn build_default_scene() -> (Scene, Option<Entity>) {
        let mut scene = Scene::new();

        let landscape = scene.create_landscape("Landscape", LandscapeCreateSettings::default());
        if let Some(transform) = scene.transform_mut(landscape) {
            transform.translation = Vec3::ZERO;
        }

        let cube = scene.create_cube("Rotating Cube", 1.5);
        if let Some(transform) = scene.transform_mut(cube) {
            transform.translation = Vec3::new(0.0, 0.75, 0.0);
        }

        let light = scene.create_directional_light(
            "Sun Light",
            Vec3::new(-0.35, -1.0, -0.45),
            Vec3::new(1.0, 0.97, 0.92),
            1.25,
            0.18,
        );

        if let Some(transform) = scene.transform_mut(light) {
            transform.translation = Vec3::new(3.0, 4.0, 2.0);
        }

        (scene, Some(cube))
    }

    fn create_window_renderer_and_editor(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }

        let window_config = WindowConfig::from(&self.config);

        let window = match event_loop.create_window(window_config.attributes()) {
            Ok(window) => Arc::new(window),
            Err(err) => {
                error!("Failed to create window: {err:?}");
                event_loop.exit();
                return;
            }
        };

        let renderer = match pollster::block_on(Renderer::new(
            Arc::clone(&window),
            self.config.clear_color,
        )) {
            Ok(renderer) => renderer,
            Err(err) => {
                error!("Failed to initialize renderer: {err:?}");
                event_loop.exit();
                return;
            }
        };

        let editor = Editor::new(window.as_ref());

        info!("Window, renderer and editor initialized");

        self.window = Some(window);
        self.renderer = Some(renderer);
        self.editor = Some(editor);
    }

    fn update_scene(&mut self) {
        let elapsed_seconds = self.time.elapsed_seconds();

        let Some(rotating_cube) = self.rotating_cube else {
            return;
        };

        if let Some(transform) = self.scene.transform_mut(rotating_cube) {
            transform.rotation = Quat::from_rotation_y(elapsed_seconds * 0.9)
                * Quat::from_rotation_x(elapsed_seconds * 0.45);
        }
    }

    fn refresh_scene_handles(&mut self) {
        self.rotating_cube = self.find_entity_by_name("Rotating Cube");
    }

    fn find_entity_by_name(&self, target_name: &str) -> Option<Entity> {
        self.scene.entities().iter().copied().find(|entity| {
            self.scene
                .name(*entity)
                .map(|name| name.name == target_name)
                .unwrap_or(false)
        })
    }

    fn focus_entity(&mut self, entity: Entity) {
        let Some(renderer) = self.renderer.as_mut() else {
            return;
        };

        let Some(transform) = self.scene.transform(entity) else {
            return;
        };

        let radius = if let Some(landscape) = self.scene.landscape(entity) {
            landscape.width.max(landscape.depth) * 0.5
        } else {
            match self.scene.mesh_renderer(entity).map(|m| m.primitive) {
                Some(MeshPrimitive::Cube { size }) => {
                    let max_scale = transform.scale.max_element();
                    0.866 * size * max_scale
                }
                Some(MeshPrimitive::Plane { size }) => {
                    let max_scale = transform.scale.max_element();
                    size * max_scale * 0.75
                }
                None => 1.5,
            }
        };

        renderer.focus_editor_camera(transform.translation, radius.max(1.0));
    }

    fn handle_editor_actions(&mut self, actions: Vec<EditorAction>) {
        for action in actions {
            match action {
                EditorAction::NewScene => {
                    let (scene, rotating_cube) = Self::build_default_scene();
                    self.scene = scene;
                    self.rotating_cube = rotating_cube;
                    self.current_scene_path = PathBuf::from(DEV_SCENE_PATH);
                    info!("Created new default scene");
                }

                EditorAction::OpenMaterialAssetEditor(path) => {
                    if let Some(editor) = self.editor.as_mut() {
                        editor.open_material_asset_editor(path.clone());
                    }
                    info!("Opened material editor: {}", path.display());
                }

                EditorAction::OpenMaterialInstanceEditor(path) => {
                    if let Some(editor) = self.editor.as_mut() {
                        editor.open_material_instance_editor(path.clone());
                    }
                    info!("Opened material instance editor: {}", path.display());
                }

                EditorAction::CloseMaterialEditor => {
                    if let Some(editor) = self.editor.as_mut() {
                        editor.close_material_editor();
                    }
                    info!("Closed material editor");
                }

                EditorAction::SaveScene => match self.scene.save_to_path(&self.current_scene_path) {
                    Ok(()) => info!("Scene saved to {}", self.current_scene_path.display()),
                    Err(err) => error!("Failed to save scene: {err:?}"),
                },

                EditorAction::LoadScene(path) => match Scene::load_from_path(&path) {
                    Ok(scene) => {
                        self.scene = scene;
                        self.current_scene_path = path.clone();
                        self.refresh_scene_handles();
                        info!("Scene loaded from {}", path.display());
                    }
                    Err(err) => {
                        error!("Failed to load scene {}: {err:?}", path.display());
                    }
                },

                EditorAction::OpenExternal(path) => {
                    if let Err(err) = open_with_system(&path) {
                        error!("Failed to open externally {}: {err:?}", path.display());
                    }
                }

                EditorAction::OpenInVsCode(path) => {
                    if let Err(err) = open_in_vscode(&path) {
                        error!("Failed to open in VS Code {}: {err:?}", path.display());
                    }
                }

                EditorAction::RevealInExplorer(path) => {
                    if let Err(err) = reveal_in_explorer(&path) {
                        error!("Failed to reveal in Explorer {}: {err:?}", path.display());
                    }
                }

                EditorAction::CreateFolder(parent_dir) => {
                    match create_unique_folder(&parent_dir, "NewFolder") {
                        Ok(path) => info!("Created folder {}", path.display()),
                        Err(err) => error!(
                            "Failed to create folder in {}: {err:?}",
                            parent_dir.display()
                        ),
                    }
                }

                EditorAction::CreateSceneAsset(parent_dir) => {
                    match create_unique_scene_asset(&parent_dir) {
                        Ok(path) => info!("Created scene asset {}", path.display()),
                        Err(err) => error!(
                            "Failed to create scene asset in {}: {err:?}",
                            parent_dir.display()
                        ),
                    }
                }

                EditorAction::CreateMaterial { parent_dir, domain } => {
                    let base_name = match domain {
                        MaterialDomain::Surface => "M_NewMaterial",
                        MaterialDomain::Landscape => "M_NewLandscapeMaterial",
                    };

                    match self.assets.create_material_asset(&parent_dir, base_name, domain) {
                        Ok((path, _handle)) => {
                            info!("Created material asset {}", path.display());
                        }
                        Err(err) => {
                            error!(
                                "Failed to create material asset in {}: {err:?}",
                                parent_dir.display()
                            );
                        }
                    }
                }

                EditorAction::CreateMaterialInstance {
                    parent_dir,
                    parent_material_path,
                } => {
                    let parent_material_string = match parent_material_path {
                        Some(path) => asset_relative_path_string(&path),
                        None => match self.assets.create_material_asset(
                            &parent_dir,
                            "M_BaseMaterial",
                            MaterialDomain::Surface,
                        ) {
                            Ok((path, _)) => asset_relative_path_string(&path),
                            Err(err) => {
                                error!(
                                    "Failed to create parent material in {}: {err:?}",
                                    parent_dir.display()
                                );
                                continue;
                            }
                        },
                    };

                    match self.assets.create_material_instance_asset(
                        &parent_dir,
                        "MI_NewMaterialInstance",
                        parent_material_string,
                    ) {
                        Ok((path, _handle)) => {
                            info!("Created material instance asset {}", path.display());
                        }
                        Err(err) => {
                            error!(
                                "Failed to create material instance in {}: {err:?}",
                                parent_dir.display()
                            );
                        }
                    }
                }

                EditorAction::DeletePath(path) => {
                    if let Err(err) = delete_path(&path) {
                        error!("Failed to delete {}: {err:?}", path.display());
                    } else {
                        info!("Deleted {}", path.display());
                    }
                }

                EditorAction::CreateLandscape(settings) => {
                    let entity = self.scene.create_landscape("Landscape", settings);
                    if let Some(transform) = self.scene.transform_mut(entity) {
                        transform.translation = Vec3::ZERO;
                    }
                    info!("Created landscape");
                }

                EditorAction::CreateDirectionalLight => {
                    let entity = self.scene.create_directional_light(
                        "Directional Light",
                        Vec3::new(-0.35, -1.0, -0.45),
                        Vec3::new(1.0, 0.97, 0.92),
                        1.0,
                        0.15,
                    );

                    if let Some(transform) = self.scene.transform_mut(entity) {
                        transform.translation = Vec3::new(3.0, 4.0, 2.0);
                    }

                    info!("Created directional light");
                }

                EditorAction::FocusEntity(entity) => {
                    self.focus_entity(entity);
                }
            }
        }
    }

    fn should_capture_camera(&self) -> bool {
        if !self.input.is_mouse_button_down(MouseButton::Right) {
            return false;
        }

        if self.camera_capture_active {
            return true;
        }

        match (self.last_viewport_rect, self.input.cursor_position()) {
            (Some(rect), Some((x, y))) => rect.contains_point(x, y),
            _ => false,
        }
    }

    fn apply_camera_capture_state(&mut self, window: &Window) {
        let should_capture = self.should_capture_camera();

        if should_capture == self.camera_capture_active {
            return;
        }

        if should_capture {
            window.set_cursor_visible(false);

            let grab_result = window
                .set_cursor_grab(CursorGrabMode::Locked)
                .or_else(|_| window.set_cursor_grab(CursorGrabMode::Confined));

            if let Err(err) = grab_result {
                warn!("Failed to grab cursor for viewport camera: {err:?}");
            }
        } else {
            window.set_cursor_visible(true);

            if let Err(err) = window.set_cursor_grab(CursorGrabMode::None) {
                warn!("Failed to release cursor grab: {err:?}");
            }
        }

        self.camera_capture_active = should_capture;
    }

    fn release_camera_capture(&mut self, window: &Window) {
        window.set_cursor_visible(true);

        if let Err(err) = window.set_cursor_grab(CursorGrabMode::None) {
            warn!("Failed to release cursor grab: {err:?}");
        }

        self.camera_capture_active = false;
    }
}

impl ApplicationHandler for IronApplication {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        self.create_window_renderer_and_editor(event_loop);
    }

    fn device_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _device_id: DeviceId,
        event: DeviceEvent,
    ) {
        self.input.handle_device_event(&event);
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        let Some(window) = self.window.as_ref().cloned() else {
            return;
        };

        if window.id() != window_id {
            return;
        }

        let egui_response = self
            .editor
            .as_mut()
            .map(|editor| editor.on_window_event(window.as_ref(), &event))
            .unwrap_or_default();

        self.input.handle_window_event(&event);

        if egui_response.repaint {
            window.request_redraw();
        }

        match event {
            WindowEvent::CloseRequested => {
                self.release_camera_capture(window.as_ref());
                info!("Close requested");
                event_loop.exit();
            }

            WindowEvent::Resized(new_size) => {
                if let Some(renderer) = self.renderer.as_mut() {
                    renderer.resize(new_size);
                }
            }

            WindowEvent::RedrawRequested => {
                self.time.tick();

                let is_playing = self
                    .editor
                    .as_ref()
                    .map(|editor| editor.is_playing())
                    .unwrap_or(false);

                if is_playing {
                    self.update_scene();
                }

                let editor_camera = self
                    .renderer
                    .as_ref()
                    .map(|renderer| renderer.editor_camera())
                    .unwrap_or_default();

                let egui_frame = self.editor.as_mut().map(|editor| {
                    editor.run_frame(
                        window.as_ref(),
                        &mut self.scene,
                        &self.input,
                        editor_camera,
                        self.time.frame_index(),
                        self.time.delta_seconds(),
                        self.time.elapsed_seconds(),
                    )
                });

                let actions = egui_frame
                    .as_ref()
                    .map(|frame| frame.actions.clone())
                    .unwrap_or_default();

                self.handle_editor_actions(actions);

                self.last_viewport_rect = egui_frame.as_ref().and_then(|frame| frame.viewport_rect);

                self.apply_camera_capture_state(window.as_ref());

                let Some(renderer) = self.renderer.as_mut() else {
                    return;
                };

                renderer.update_editor_camera(
                    &self.input,
                    self.time.delta_seconds(),
                    self.camera_capture_active,
                );

                if let Err(err) = renderer.render(&self.scene, egui_frame) {
                    error!("Render error: {err:?}");
                }

                self.input.end_frame();
            }

            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(window) = self.window.as_ref() {
            window.request_redraw();
        }
    }
}

fn create_unique_folder(parent_dir: &Path, base_name: &str) -> Result<PathBuf> {
    fs::create_dir_all(parent_dir)
        .with_context(|| format!("Failed to create parent dir {}", parent_dir.display()))?;

    for index in 0..10_000 {
        let candidate = if index == 0 {
            parent_dir.join(base_name)
        } else {
            parent_dir.join(format!("{base_name}_{index}"))
        };

        if !candidate.exists() {
            fs::create_dir_all(&candidate)
                .with_context(|| format!("Failed to create folder {}", candidate.display()))?;
            return Ok(candidate);
        }
    }

    anyhow::bail!("Could not find a unique folder name in {}", parent_dir.display())
}

fn create_unique_scene_asset(parent_dir: &Path) -> Result<PathBuf> {
    fs::create_dir_all(parent_dir)
        .with_context(|| format!("Failed to create parent dir {}", parent_dir.display()))?;

    for index in 0..10_000 {
        let file_name = if index == 0 {
            "NewScene.ron".to_string()
        } else {
            format!("NewScene_{index}.ron")
        };

        let candidate = parent_dir.join(file_name);

        if !candidate.exists() {
            let (scene, _) = IronApplication::build_default_scene();
            scene
                .save_to_path(&candidate)
                .with_context(|| format!("Failed to save new scene {}", candidate.display()))?;
            return Ok(candidate);
        }
    }

    anyhow::bail!(
        "Could not find a unique scene asset name in {}",
        parent_dir.display()
    )
}

fn delete_path(path: &Path) -> Result<()> {
    if !path.exists() {
        return Ok(());
    }

    if path.is_dir() {
        fs::remove_dir_all(path)
            .with_context(|| format!("Failed to delete directory {}", path.display()))?;
    } else {
        fs::remove_file(path)
            .with_context(|| format!("Failed to delete file {}", path.display()))?;
    }

    Ok(())
}

fn reveal_in_explorer(path: &Path) -> Result<()> {
    if path.is_dir() {
        Command::new("explorer.exe")
            .arg(path)
            .spawn()
            .with_context(|| format!("Failed to open Explorer for {}", path.display()))?;
    } else {
        let arg = format!("/select,{}", path.to_string_lossy());
        Command::new("explorer.exe")
            .arg(arg)
            .spawn()
            .with_context(|| format!("Failed to reveal file {}", path.display()))?;
    }

    Ok(())
}

fn open_in_vscode(path: &Path) -> Result<()> {
    match Command::new("code").arg(path).spawn() {
        Ok(_) => Ok(()),
        Err(_) => open_with_system(path),
    }
}

fn open_with_system(path: &Path) -> Result<()> {
    let path_string = path.to_string_lossy().to_string();

    Command::new("cmd")
        .args(["/C", "start", "", &path_string])
        .spawn()
        .with_context(|| format!("Failed to open with system {}", path.display()))?;

    Ok(())
}