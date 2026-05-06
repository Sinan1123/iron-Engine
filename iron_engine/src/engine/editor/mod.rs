pub mod content_browser;
pub mod ui;

use std::path::PathBuf;

use egui_winit::EventResponse;
use winit::{event::WindowEvent, window::Window};

use crate::engine::{
    assets::{MaterialAsset, MaterialDomain, MaterialInstanceAsset},
    input::InputState,
    renderer::camera::EditorCamera,
    scene::{
        Entity, LandscapeBrushOperation, LandscapeBrushSettings, LandscapeCreateSettings, Scene,
    },
};

pub use content_browser::ContentBrowser;
pub use ui::{EditorUi, ViewportToolsState};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorMode {
    Edit,
    Play,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolMode {
    Select,
    Landscape,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransformGizmoMode {
    Location,
    Rotation,
    Scale,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LandscapeEditorTab {
    Manage,
    Sculpt,
    Paint,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaterialEditorTab {
    Surface,
    Instance,
}

#[derive(Debug, Clone, PartialEq)]
pub enum EditorAction {
    NewScene,
    SaveScene,
    LoadScene(PathBuf),

    OpenExternal(PathBuf),
    OpenInVsCode(PathBuf),
    RevealInExplorer(PathBuf),

    OpenMaterialAssetEditor(PathBuf),
    OpenMaterialInstanceEditor(PathBuf),
    CloseMaterialEditor,

    CreateFolder(PathBuf),
    CreateSceneAsset(PathBuf),

    CreateMaterial {
        parent_dir: PathBuf,
        domain: MaterialDomain,
    },
    CreateMaterialInstance {
        parent_dir: PathBuf,
        parent_material_path: Option<PathBuf>,
    },

    DeletePath(PathBuf),

    CreateLandscape(LandscapeCreateSettings),
    CreateDirectionalLight,
    FocusEntity(Entity),
}

#[derive(Debug, Clone, Copy)]
pub struct ViewportRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl ViewportRect {
    pub fn from_egui_rect(rect: egui::Rect, pixels_per_point: f32) -> Option<Self> {
        let x = (rect.left() * pixels_per_point).round().max(0.0) as u32;
        let y = (rect.top() * pixels_per_point).round().max(0.0) as u32;
        let width = (rect.width() * pixels_per_point).round().max(0.0) as u32;
        let height = (rect.height() * pixels_per_point).round().max(0.0) as u32;

        if width == 0 || height == 0 {
            return None;
        }

        Some(Self {
            x,
            y,
            width,
            height,
        })
    }

    pub fn contains_point(&self, x: f64, y: f64) -> bool {
        let x = x as u32;
        let y = y as u32;

        x >= self.x
            && x < self.x.saturating_add(self.width)
            && y >= self.y
            && y < self.y.saturating_add(self.height)
    }
}

#[derive(Debug, Default, Clone)]
pub struct MaterialEditorState {
    pub open_material_asset: Option<PathBuf>,
    pub open_material_instance: Option<PathBuf>,
    pub selected_tab: Option<MaterialEditorTab>,

    pub material_asset_draft_path: Option<PathBuf>,
    pub material_asset_draft: Option<MaterialAsset>,

    pub material_instance_draft_path: Option<PathBuf>,
    pub material_instance_draft: Option<MaterialInstanceAsset>,
}

#[derive(Debug)]
pub struct EditorState {
    pub mode: EditorMode,
    pub tool_mode: ToolMode,
    pub transform_gizmo_mode: TransformGizmoMode,

    pub hierarchy_visible: bool,
    pub inspector_visible: bool,
    pub asset_browser_visible: bool,
    pub console_visible: bool,

    pub selected_entity: Option<Entity>,

    pub viewport_rect_points: Option<egui::Rect>,
    pub viewport_toolbar_rect_points: Option<egui::Rect>,

    pub landscape_tab: LandscapeEditorTab,
    pub landscape_create_settings: LandscapeCreateSettings,
    pub landscape_brush_settings: LandscapeBrushSettings,
    pub landscape_brush_operation: LandscapeBrushOperation,

    pub material_editor: MaterialEditorState,
}

impl Default for EditorState {
    fn default() -> Self {
        Self {
            mode: EditorMode::Edit,
            tool_mode: ToolMode::Select,
            transform_gizmo_mode: TransformGizmoMode::Location,

            hierarchy_visible: true,
            inspector_visible: true,
            asset_browser_visible: true,
            console_visible: true,

            selected_entity: None,

            viewport_rect_points: None,
            viewport_toolbar_rect_points: None,

            landscape_tab: LandscapeEditorTab::Manage,
            landscape_create_settings: LandscapeCreateSettings::default(),
            landscape_brush_settings: LandscapeBrushSettings::default(),
            landscape_brush_operation: LandscapeBrushOperation::Raise,

            material_editor: MaterialEditorState::default(),
        }
    }
}

pub struct EguiFrame {
    pub textures_delta: egui::TexturesDelta,
    pub paint_jobs: Vec<egui::ClippedPrimitive>,
    pub pixels_per_point: f32,
    pub viewport_rect: Option<ViewportRect>,
    pub actions: Vec<EditorAction>,
}

pub struct Editor {
    egui_ctx: egui::Context,
    egui_state: egui_winit::State,
    ui: EditorUi,
    state: EditorState,
    content_browser: ContentBrowser,
    viewport_tools: ViewportToolsState,
}

impl Editor {
    pub fn new(window: &Window) -> Self {
        let egui_ctx = egui::Context::default();
        egui_ctx.set_visuals(egui::Visuals::dark());

        let egui_state = egui_winit::State::new(
            egui_ctx.clone(),
            egui::ViewportId::ROOT,
            window,
            Some(window.scale_factor() as f32),
            window.theme(),
            None,
        );

        Self {
            egui_ctx,
            egui_state,
            ui: EditorUi::default(),
            state: EditorState::default(),
            content_browser: ContentBrowser::new("assets"),
            viewport_tools: ViewportToolsState::default(),
        }
    }

    pub fn is_playing(&self) -> bool {
        self.state.mode == EditorMode::Play
    }

    pub fn open_material_asset_editor(&mut self, path: PathBuf) {
        self.state.material_editor.open_material_asset = Some(path.clone());
        self.state.material_editor.open_material_instance = None;
        self.state.material_editor.selected_tab = Some(MaterialEditorTab::Surface);

        self.state.material_editor.material_asset_draft_path = Some(path.clone());
        self.state.material_editor.material_asset_draft = MaterialAsset::load_from_path(&path).ok();

        self.state.material_editor.material_instance_draft_path = None;
        self.state.material_editor.material_instance_draft = None;
    }

    pub fn open_material_instance_editor(&mut self, path: PathBuf) {
        self.state.material_editor.open_material_instance = Some(path.clone());
        self.state.material_editor.open_material_asset = None;
        self.state.material_editor.selected_tab = Some(MaterialEditorTab::Instance);

        self.state.material_editor.material_instance_draft_path = Some(path.clone());
        self.state.material_editor.material_instance_draft =
            MaterialInstanceAsset::load_from_path(&path).ok();

        self.state.material_editor.material_asset_draft_path = None;
        self.state.material_editor.material_asset_draft = None;
    }

    pub fn close_material_editor(&mut self) {
        self.state.material_editor.open_material_asset = None;
        self.state.material_editor.open_material_instance = None;
        self.state.material_editor.selected_tab = None;
    }

    pub fn on_window_event(&mut self, window: &Window, event: &WindowEvent) -> EventResponse {
        self.egui_state.on_window_event(window, event)
    }

    pub fn run_frame(
        &mut self,
        window: &Window,
        scene: &mut Scene,
        input: &InputState,
        camera: EditorCamera,
        frame_index: u64,
        delta_seconds: f32,
        elapsed_seconds: f32,
    ) -> EguiFrame {
        self.state.viewport_rect_points = None;
        self.state.viewport_toolbar_rect_points = None;

        let raw_input = self.egui_state.take_egui_input(window);
        let ctx = self.egui_ctx.clone();

        ctx.begin_pass(raw_input);

        let mut actions = Vec::new();

        self.ui.draw(
            &ctx,
            &mut self.state,
            &mut self.content_browser,
            &mut self.viewport_tools,
            scene,
            input,
            camera,
            frame_index,
            delta_seconds,
            elapsed_seconds,
            None,
            &mut actions,
        );

        let full_output = ctx.end_pass();

        let egui::FullOutput {
            platform_output,
            textures_delta,
            shapes,
            pixels_per_point,
            ..
        } = full_output;

        self.egui_state
            .handle_platform_output(window, platform_output);

        let paint_jobs = ctx.tessellate(shapes, pixels_per_point);

        let viewport_rect = self
            .state
            .viewport_rect_points
            .and_then(|rect| ViewportRect::from_egui_rect(rect, pixels_per_point));

        EguiFrame {
            textures_delta,
            paint_jobs,
            pixels_per_point,
            viewport_rect,
            actions,
        }
    }
}
