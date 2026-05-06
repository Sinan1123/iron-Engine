pub mod app;
pub mod assets;
pub mod editor;
pub mod input;
pub mod physics;
pub mod renderer;
pub mod scene;
pub mod time;
pub mod window;

pub use app::run;

#[derive(Debug, Clone)]
pub struct EngineConfig {
    pub app_name: String,
    pub window_width: u32,
    pub window_height: u32,
    pub resizable: bool,
    pub clear_color: [f64; 4],
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            app_name: "Iron Engine".to_string(),
            window_width: 1600,
            window_height: 900,
            resizable: true,
            clear_color: [0.06, 0.07, 0.10, 1.0],
        }
    }
}

impl EngineConfig {
    pub fn new(app_name: impl Into<String>) -> Self {
        Self {
            app_name: app_name.into(),
            ..Self::default()
        }
    }
}