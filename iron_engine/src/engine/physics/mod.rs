use glam::Vec3;

#[derive(Debug, Clone, Copy)]
pub struct PhysicsConfig {
    pub gravity: Vec3,
    pub fixed_timestep: f32,
}

impl Default for PhysicsConfig {
    fn default() -> Self {
        Self {
            gravity: Vec3::new(0.0, -9.81, 0.0),
            fixed_timestep: 1.0 / 60.0,
        }
    }
}

#[derive(Debug, Default)]
pub struct PhysicsWorld {
    pub config: PhysicsConfig,
}

impl PhysicsWorld {
    pub fn new(config: PhysicsConfig) -> Self {
        Self { config }
    }

    pub fn step(&mut self) {
        // Rapier entegrasyonu sonraki milestone’da buraya gelecek.
    }
}