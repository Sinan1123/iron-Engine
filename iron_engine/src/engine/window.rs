use winit::{
    dpi::LogicalSize,
    window::{Window, WindowAttributes},
};

use crate::engine::EngineConfig;

#[derive(Debug, Clone)]
pub struct WindowConfig {
    pub title: String,
    pub width: u32,
    pub height: u32,
}

impl WindowConfig {
    pub fn attributes(&self) -> WindowAttributes {
        Window::default_attributes()
            .with_title(self.title.clone())
            .with_inner_size(LogicalSize::new(self.width as f64, self.height as f64))
    }
}

impl From<&EngineConfig> for WindowConfig {
    fn from(config: &EngineConfig) -> Self {
        Self {
            title: config.app_name.clone(),
            width: config.window_width,
            height: config.window_height,
        }
    }
}