use std::{
    fs,
    path::{Path, PathBuf},
};

use crate::engine::assets::{is_material_file, is_material_instance_file, MaterialDomain};

use super::EditorAction;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AssetEntryKind {
    Directory,
    File,
}

#[derive(Debug, Clone)]
struct AssetEntry {
    path: PathBuf,
    name: String,
    kind: AssetEntryKind,
    children: Vec<AssetEntry>,
}

impl AssetEntry {
    fn scan(path: &Path) -> std::io::Result<Self> {
        let metadata = fs::metadata(path)?;
        let kind = if metadata.is_dir() {
            AssetEntryKind::Directory
        } else {
            AssetEntryKind::File
        };

        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| path.to_string_lossy().to_string());

        let mut children = Vec::new();

        if kind == AssetEntryKind::Directory {
            for entry in fs::read_dir(path)?.filter_map(Result::ok) {
                let child_path = entry.path();

                if let Some(file_name) = child_path.file_name() {
                    if file_name == ".iron" {
                        continue;
                    }
                }

                if let Ok(child) = Self::scan(&child_path) {
                    children.push(child);
                }
            }

            children.sort_by(|a, b| match (a.kind, b.kind) {
                (AssetEntryKind::Directory, AssetEntryKind::File) => std::cmp::Ordering::Less,
                (AssetEntryKind::File, AssetEntryKind::Directory) => std::cmp::Ordering::Greater,
                _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            });
        }

        Ok(Self {
            path: path.to_path_buf(),
            name,
            kind,
            children,
        })
    }
}

#[derive(Debug)]
pub struct ContentBrowser {
    root_path: PathBuf,
    current_dir: PathBuf,
    selected_path: Option<PathBuf>,

    back_history: Vec<PathBuf>,
    forward_history: Vec<PathBuf>,

    dragged_path: Option<PathBuf>,
}

impl ContentBrowser {
    pub fn new(root_path: impl Into<PathBuf>) -> Self {
        let root_path = root_path.into();
        let _ = fs::create_dir_all(&root_path);

        Self {
            current_dir: root_path.clone(),
            root_path,
            selected_path: None,
            back_history: Vec::new(),
            forward_history: Vec::new(),
            dragged_path: None,
        }
    }
    pub fn dragged_path(&self) -> Option<&Path> {
        self.dragged_path.as_deref()
    }

    pub fn clear_dragged_path(&mut self) {
        self.dragged_path = None;
    }
    pub fn selected_path(&self) -> Option<&Path> {
        self.selected_path.as_deref()
    }

    pub fn current_dir(&self) -> &Path {
        &self.current_dir
    }

    pub fn draw(&mut self, ui: &mut egui::Ui, actions: &mut Vec<EditorAction>) {
        self.sanitize_paths();

        let root_entry = match AssetEntry::scan(&self.root_path) {
            Ok(entry) => entry,
            Err(err) => {
                ui.colored_label(
                    egui::Color32::LIGHT_RED,
                    format!("Failed to scan assets folder: {err}"),
                );
                return;
            }
        };

        self.draw_toolbar(ui, actions);
        ui.separator();

        let available_height = ui.available_height().max(180.0);

        ui.horizontal(|ui| {
            egui::Resize::default()
                .id_salt("content_browser_tree_resize")
                .default_width(145.0)
                .min_width(110.0)
                .max_width(260.0)
                .default_height(available_height)
                .resizable([true, false])
                .show(ui, |ui| {
                    ui.set_min_height(available_height);
                    ui.take_available_width();

                    egui::Frame::group(ui.style())
                        .fill(egui::Color32::from_rgb(22, 22, 26))
                        .show(ui, |ui| {
                            ui.heading("Folders");
                            ui.separator();

                            egui::ScrollArea::vertical()
                                .id_salt("content_browser_tree_scroll")
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    self.draw_directory_node(ui, &root_entry, actions, true);
                                });
                        });
                });

            ui.separator();

            ui.vertical(|ui| {
                ui.set_min_height(available_height);
                ui.take_available_width();

                egui::Frame::group(ui.style())
                    .fill(egui::Color32::from_rgb(22, 22, 26))
                    .show(ui, |ui| {
                        ui.heading("Content");
                        ui.separator();

                        match find_entry(&root_entry, &self.current_dir) {
                            Some(entry) => {
                                egui::ScrollArea::vertical()
                                    .id_salt("content_browser_content_scroll")
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        self.draw_content_grid(ui, entry, actions);

                                        let empty_area = ui.allocate_response(
                                            egui::vec2(
                                                ui.available_width(),
                                                ui.available_height().max(120.0),
                                            ),
                                            egui::Sense::click(),
                                        );

                                        if empty_area.clicked() {
                                            self.selected_path = None;
                                        }

                                        empty_area.context_menu(|ui| {
                                            self.draw_create_menu_for_dir(
                                                ui,
                                                self.current_dir.clone(),
                                                actions,
                                            );

                                            ui.separator();

                                            if ui.button("Open in Explorer").clicked() {
                                                actions.push(EditorAction::RevealInExplorer(
                                                    self.current_dir.clone(),
                                                ));
                                                ui.close();
                                            }

                                            if ui.button("Open in VS Code").clicked() {
                                                actions.push(EditorAction::OpenInVsCode(
                                                    self.current_dir.clone(),
                                                ));
                                                ui.close();
                                            }
                                        });
                                    });
                            }
                            None => {
                                ui.colored_label(
                                    egui::Color32::LIGHT_RED,
                                    "Current content browser directory not found.",
                                );
                            }
                        }
                    });
            });
        });
    }

    fn draw_toolbar(&mut self, ui: &mut egui::Ui, actions: &mut Vec<EditorAction>) {
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(!self.back_history.is_empty(), egui::Button::new("←"))
                .clicked()
            {
                self.go_back();
            }

            if ui
                .add_enabled(!self.forward_history.is_empty(), egui::Button::new("→"))
                .clicked()
            {
                self.go_forward();
            }

            let can_go_up = self.current_dir != self.root_path;
            if ui
                .add_enabled(can_go_up, egui::Button::new("↑"))
                .clicked()
            {
                self.go_up();
            }

            ui.separator();

            if ui.button("New Folder").clicked() {
                actions.push(EditorAction::CreateFolder(self.current_dir.clone()));
            }

            if ui.button("New Scene").clicked() {
                actions.push(EditorAction::CreateSceneAsset(self.current_dir.clone()));
            }

            if ui.button("New Material").clicked() {
                actions.push(EditorAction::CreateMaterial {
                    parent_dir: self.current_dir.clone(),
                    domain: MaterialDomain::Surface,
                });
            }

            if ui.button("New MI").clicked() {
                let parent_material_path = self
                    .selected_path
                    .as_ref()
                    .filter(|path| is_material_file(path))
                    .cloned();

                actions.push(EditorAction::CreateMaterialInstance {
                    parent_dir: self.current_dir.clone(),
                    parent_material_path,
                });
            }

            if ui.button("Explorer").clicked() {
                actions.push(EditorAction::RevealInExplorer(self.current_dir.clone()));
            }

            if ui.button("VS Code").clicked() {
                actions.push(EditorAction::OpenInVsCode(self.current_dir.clone()));
            }
        });

        ui.horizontal_wrapped(|ui| {
            if ui
                .selectable_label(self.current_dir == self.root_path, "assets")
                .clicked()
            {
                self.navigate_to_dir(self.root_path.clone(), true);
            }

            let relative = self
                .current_dir
                .strip_prefix(&self.root_path)
                .ok()
                .map(PathBuf::from)
                .unwrap_or_default();

            let mut accumulated = self.root_path.clone();

            for component in relative.components() {
                let part = component.as_os_str().to_string_lossy().to_string();

                ui.label(">");

                accumulated.push(&part);

                if ui.button(&part).clicked() {
                    self.navigate_to_dir(accumulated.clone(), true);
                }
            }
        });
    }

    fn sanitize_paths(&mut self) {
        if !self.root_path.exists() {
            let _ = fs::create_dir_all(&self.root_path);
        }

        if !self.current_dir.exists() || !self.current_dir.is_dir() {
            self.current_dir = self.root_path.clone();
        }

        if self
            .selected_path
            .as_ref()
            .is_some_and(|path| !path.exists())
        {
            self.selected_path = None;
        }
    }

    fn navigate_to_dir(&mut self, dir: PathBuf, push_history: bool) {
        if !dir.exists() || !dir.is_dir() {
            return;
        }

        if dir == self.current_dir {
            self.selected_path = Some(dir);
            return;
        }

        if push_history {
            self.back_history.push(self.current_dir.clone());
            self.forward_history.clear();
        }

        self.current_dir = dir.clone();
        self.selected_path = Some(dir);
    }

    fn go_back(&mut self) {
        let Some(previous) = self.back_history.pop() else {
            return;
        };

        self.forward_history.push(self.current_dir.clone());
        self.current_dir = previous.clone();
        self.selected_path = Some(previous);
    }

    fn go_forward(&mut self) {
        let Some(next) = self.forward_history.pop() else {
            return;
        };

        self.back_history.push(self.current_dir.clone());
        self.current_dir = next.clone();
        self.selected_path = Some(next);
    }

    fn go_up(&mut self) {
        if self.current_dir == self.root_path {
            return;
        }

        if let Some(parent) = self.current_dir.parent() {
            if parent == self.root_path || parent.starts_with(&self.root_path) {
                self.navigate_to_dir(parent.to_path_buf(), true);
            }
        }
    }

    fn draw_directory_node(
        &mut self,
        ui: &mut egui::Ui,
        entry: &AssetEntry,
        actions: &mut Vec<EditorAction>,
        is_root: bool,
    ) {
        if entry.kind != AssetEntryKind::Directory {
            return;
        }

        ui.push_id(("tree_node", entry.path.to_string_lossy().to_string()), |ui| {
            let selected = self.current_dir == entry.path;
            let is_open = self.current_dir.starts_with(&entry.path);

            let title = if selected {
                egui::RichText::new(format!("📁 {}", entry.name))
                    .color(egui::Color32::LIGHT_BLUE)
            } else {
                egui::RichText::new(format!("📁 {}", entry.name))
            };

            let response = egui::CollapsingHeader::new(title)
                .id_salt(("tree_header", entry.path.to_string_lossy().to_string()))
                .default_open(is_open)
                .show(ui, |ui| {
                    for child in &entry.children {
                        if child.kind == AssetEntryKind::Directory {
                            self.draw_directory_node(ui, child, actions, false);
                        }
                    }
                });

            if response.header_response.clicked() {
                self.navigate_to_dir(entry.path.clone(), true);
            }

            response.header_response.context_menu(|ui| {
                if ui.button("Open").clicked() {
                    self.navigate_to_dir(entry.path.clone(), true);
                    ui.close();
                }

                self.draw_create_menu_for_dir(ui, entry.path.clone(), actions);

                ui.separator();

                if ui.button("Open in Explorer").clicked() {
                    actions.push(EditorAction::RevealInExplorer(entry.path.clone()));
                    ui.close();
                }

                if ui.button("Open in VS Code").clicked() {
                    actions.push(EditorAction::OpenInVsCode(entry.path.clone()));
                    ui.close();
                }

                if !is_root && ui.button("Delete").clicked() {
                    actions.push(EditorAction::DeletePath(entry.path.clone()));
                    ui.close();
                }
            });
        });
    }

    fn draw_content_grid(
        &mut self,
        ui: &mut egui::Ui,
        current_entry: &AssetEntry,
        actions: &mut Vec<EditorAction>,
    ) {
        let tile_width = 110.0;
        let tile_height = 78.0;

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);

            for child in &current_entry.children {
                self.draw_content_tile(ui, child, tile_width, tile_height, actions);
            }
        });
    }

    fn draw_content_tile(
        &mut self,
        ui: &mut egui::Ui,
        entry: &AssetEntry,
        tile_width: f32,
        tile_height: f32,
        actions: &mut Vec<EditorAction>,
    ) {
        ui.push_id(("content_tile", entry.path.to_string_lossy().to_string()), |ui| {
            let selected = self
                .selected_path
                .as_ref()
                .map(|path| path == &entry.path)
                .unwrap_or(false);

            let icon = match entry.kind {
                AssetEntryKind::Directory => "📁",
                AssetEntryKind::File => file_icon(&entry.path),
            };

            let frame = egui::Frame::group(ui.style())
                .fill(if selected {
                    egui::Color32::from_rgb(35, 65, 95)
                } else {
                    egui::Color32::from_rgb(28, 28, 32)
                })
                .stroke(egui::Stroke::new(
                    1.0,
                    if selected {
                        egui::Color32::LIGHT_BLUE
                    } else {
                        egui::Color32::from_gray(60)
                    },
                ))
                .corner_radius(egui::CornerRadius::same(6))
                .inner_margin(egui::Margin::same(6));

            let response = frame
                .show(ui, |ui| {
                    let inner = ui.allocate_ui_with_layout(
                        egui::vec2(tile_width, tile_height),
                        egui::Layout::top_down(egui::Align::Center),
                        |ui| {
                            ui.add_space(2.0);
                            ui.label(egui::RichText::new(icon).size(24.0));
                            ui.add_space(4.0);

                            let name = truncate_name(&entry.name, 18);
                            ui.label(
                                egui::RichText::new(name)
                                    .size(12.0)
                                    .color(egui::Color32::WHITE),
                            );
                        },
                    );

                    inner.response
                })
                .response
                .interact(egui::Sense::click_and_drag());

            if response.clicked() {
                self.selected_path = Some(entry.path.clone());

                if entry.kind == AssetEntryKind::Directory {
                    self.navigate_to_dir(entry.path.clone(), true);
                }
            }
            if response.drag_started() || response.dragged() {
                self.dragged_path = Some(entry.path.clone());
                ui.ctx().request_repaint();
            }
            if response.double_clicked() {
                match entry.kind {
                    AssetEntryKind::Directory => {
                        self.navigate_to_dir(entry.path.clone(), true);
                    }
                    AssetEntryKind::File => {
                        push_open_action_for_path(&entry.path, actions);
                    }
                }
            }

            response.context_menu(|ui| match entry.kind {
                AssetEntryKind::Directory => {
                    if ui.button("Open").clicked() {
                        self.navigate_to_dir(entry.path.clone(), true);
                        ui.close();
                    }

                    self.draw_create_menu_for_dir(ui, entry.path.clone(), actions);

                    ui.separator();

                    if ui.button("Open in Explorer").clicked() {
                        actions.push(EditorAction::RevealInExplorer(entry.path.clone()));
                        ui.close();
                    }

                    if ui.button("Open in VS Code").clicked() {
                        actions.push(EditorAction::OpenInVsCode(entry.path.clone()));
                        ui.close();
                    }

                    if ui.button("Delete").clicked() {
                        actions.push(EditorAction::DeletePath(entry.path.clone()));
                        ui.close();
                    }
                }
                AssetEntryKind::File => {
                    if ui.button("Open").clicked() {
                        push_open_action_for_path(&entry.path, actions);
                        ui.close();
                    }

                    if is_material_file(&entry.path) {
                        if ui.button("Create Material Instance").clicked() {
                            let parent_dir = entry
                                .path
                                .parent()
                                .unwrap_or(self.current_dir.as_path())
                                .to_path_buf();

                            actions.push(EditorAction::CreateMaterialInstance {
                                parent_dir,
                                parent_material_path: Some(entry.path.clone()),
                            });
                            ui.close();
                        }
                    }

                    ui.separator();

                    if ui.button("Open in Explorer").clicked() {
                        actions.push(EditorAction::RevealInExplorer(entry.path.clone()));
                        ui.close();
                    }

                    if ui.button("Open in VS Code").clicked() {
                        actions.push(EditorAction::OpenInVsCode(entry.path.clone()));
                        ui.close();
                    }

                    if ui.button("Delete").clicked() {
                        actions.push(EditorAction::DeletePath(entry.path.clone()));
                        ui.close();
                    }
                }
            });
        });
    }

    fn draw_create_menu_for_dir(
        &self,
        ui: &mut egui::Ui,
        target_dir: PathBuf,
        actions: &mut Vec<EditorAction>,
    ) {
        if ui.button("New Folder").clicked() {
            actions.push(EditorAction::CreateFolder(target_dir.clone()));
            ui.close();
        }

        if ui.button("New Scene").clicked() {
            actions.push(EditorAction::CreateSceneAsset(target_dir.clone()));
            ui.close();
        }

        ui.separator();

        if ui.button("New Material").clicked() {
            actions.push(EditorAction::CreateMaterial {
                parent_dir: target_dir.clone(),
                domain: MaterialDomain::Surface,
            });
            ui.close();
        }

        if ui.button("New Landscape Material").clicked() {
            actions.push(EditorAction::CreateMaterial {
                parent_dir: target_dir.clone(),
                domain: MaterialDomain::Landscape,
            });
            ui.close();
        }

        if ui.button("New Material Instance").clicked() {
            let parent_material_path = self
                .selected_path
                .as_ref()
                .filter(|path| is_material_file(path))
                .cloned();

            actions.push(EditorAction::CreateMaterialInstance {
                parent_dir: target_dir,
                parent_material_path,
            });
            ui.close();
        }
    }
}

fn find_entry<'a>(entry: &'a AssetEntry, target: &Path) -> Option<&'a AssetEntry> {
    if entry.path == target {
        return Some(entry);
    }

    for child in &entry.children {
        if let Some(found) = find_entry(child, target) {
            return Some(found);
        }
    }

    None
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

fn file_icon(path: &Path) -> &'static str {
    if is_material_file(path) {
        return "🧩";
    }

    if is_material_instance_file(path) {
        return "🧷";
    }

    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase());

    match extension.as_deref() {
        Some("png" | "jpg" | "jpeg" | "bmp" | "tga") => "🖼",
        Some("wav" | "ogg" | "mp3") => "🔊",
        Some("gltf" | "glb" | "fbx" | "obj") => "🧱",
        Some("wgsl") => "✨",
        Some("rs") => "🦀",
        Some("ron") => "📄",
        _ => "📄",
    }
}

fn truncate_name(name: &str, max_chars: usize) -> String {
    let count = name.chars().count();
    if count <= max_chars {
        return name.to_string();
    }

    let truncated: String = name.chars().take(max_chars.saturating_sub(3)).collect();
    format!("{truncated}...")
}