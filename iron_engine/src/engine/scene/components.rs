use glam::{Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NameComponent {
    pub name: String,
}

impl NameComponent {
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into() }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Transform {
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            translation: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            scale: Vec3::ONE,
        }
    }
}

impl Transform {
    pub fn identity() -> Self {
        Self::default()
    }

    pub fn matrix(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.scale, self.rotation, self.translation)
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub enum MeshPrimitive {
    Cube { size: f32 },
    Plane { size: f32 },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeshRendererComponent {
    pub primitive: MeshPrimitive,

    #[serde(default)]
    pub material_asset_path: Option<String>,
}

impl MeshRendererComponent {
    pub fn cube(size: f32) -> Self {
        Self {
            primitive: MeshPrimitive::Cube { size },
            material_asset_path: None,
        }
    }

    pub fn plane(size: f32) -> Self {
        Self {
            primitive: MeshPrimitive::Plane { size },
            material_asset_path: None,
        }
    }

    pub fn set_material_path(&mut self, path: impl Into<String>) {
        self.material_asset_path = Some(path.into());
    }

    pub fn clear_material_path(&mut self) {
        self.material_asset_path = None;
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub enum LightComponent {
    Directional {
        direction: Vec3,
        color: Vec3,
        intensity: f32,
        ambient: f32,
    },
    Point {
        color: Vec3,
        intensity: f32,
        radius: f32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LandscapeCreateSettings {
    pub width: f32,
    pub depth: f32,
    pub resolution_x: u32,
    pub resolution_z: u32,
    pub max_height: f32,
}

impl Default for LandscapeCreateSettings {
    fn default() -> Self {
        Self {
            width: 64.0,
            depth: 64.0,
            resolution_x: 65,
            resolution_z: 65,
            max_height: 32.0,
        }
    }
}

impl LandscapeCreateSettings {
    pub fn clamped(mut self) -> Self {
        self.width = self.width.max(1.0);
        self.depth = self.depth.max(1.0);
        self.resolution_x = self.resolution_x.max(2);
        self.resolution_z = self.resolution_z.max(2);
        self.max_height = self.max_height.max(1.0);
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LandscapeBrushSettings {
    pub radius: f32,
    pub strength: f32,
    pub falloff: f32,
}

impl Default for LandscapeBrushSettings {
    fn default() -> Self {
        Self {
            radius: 4.0,
            strength: 2.0,
            falloff: 0.5,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LandscapeBrushOperation {
    Raise,
    Lower,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LandscapeComponent {
    pub width: f32,
    pub depth: f32,
    pub resolution_x: u32,
    pub resolution_z: u32,
    pub max_height: f32,
    pub heights: Vec<f32>,

    #[serde(default)]
    pub material_asset_path: Option<String>,
}

impl LandscapeComponent {
    pub fn new(settings: LandscapeCreateSettings) -> Self {
        let settings = settings.clamped();
        let sample_count = settings.resolution_x as usize * settings.resolution_z as usize;

        Self {
            width: settings.width,
            depth: settings.depth,
            resolution_x: settings.resolution_x,
            resolution_z: settings.resolution_z,
            max_height: settings.max_height,
            heights: vec![0.0; sample_count],
            material_asset_path: None,
        }
    }

    pub fn sample_count(&self) -> usize {
        self.heights.len()
    }

    pub fn vertex_count_x(&self) -> u32 {
        self.resolution_x
    }
    pub fn set_material_path(&mut self, path: impl Into<String>) {
        self.material_asset_path = Some(path.into());
    }

    pub fn clear_material_path(&mut self) {
        self.material_asset_path = None;
    }
    pub fn vertex_count_z(&self) -> u32 {
        self.resolution_z
    }

    pub fn cell_count_x(&self) -> u32 {
        self.resolution_x.saturating_sub(1)
    }

    pub fn cell_count_z(&self) -> u32 {
        self.resolution_z.saturating_sub(1)
    }

    pub fn grid_index(&self, x: u32, z: u32) -> usize {
        z as usize * self.resolution_x as usize + x as usize
    }

    pub fn height_at(&self, x: u32, z: u32) -> Option<f32> {
        if x >= self.resolution_x || z >= self.resolution_z {
            return None;
        }

        Some(self.heights[self.grid_index(x, z)])
    }

    pub fn set_height(&mut self, x: u32, z: u32, height: f32) -> bool {
        if x >= self.resolution_x || z >= self.resolution_z {
            return false;
        }

        let index = self.grid_index(x, z);
        self.heights[index] = height.clamp(-self.max_height, self.max_height);
        true
    }

    pub fn world_position_of(&self, x: u32, z: u32) -> Vec3 {
        let tx = if self.resolution_x <= 1 {
            0.0
        } else {
            x as f32 / (self.resolution_x - 1) as f32
        };

        let tz = if self.resolution_z <= 1 {
            0.0
        } else {
            z as f32 / (self.resolution_z - 1) as f32
        };

        let world_x = -self.width * 0.5 + tx * self.width;
        let world_z = -self.depth * 0.5 + tz * self.depth;
        let world_y = self.height_at(x, z).unwrap_or(0.0);

        Vec3::new(world_x, world_y, world_z)
    }

    pub fn nearest_grid_coord(&self, local_x: f32, local_z: f32) -> Option<(u32, u32)> {
        if local_x < -self.width * 0.5
            || local_x > self.width * 0.5
            || local_z < -self.depth * 0.5
            || local_z > self.depth * 0.5
        {
            return None;
        }

        let nx = ((local_x + self.width * 0.5) / self.width).clamp(0.0, 1.0);
        let nz = ((local_z + self.depth * 0.5) / self.depth).clamp(0.0, 1.0);

        let gx = (nx * (self.resolution_x - 1) as f32).round() as u32;
        let gz = (nz * (self.resolution_z - 1) as f32).round() as u32;

        Some((gx, gz))
    }

    pub fn apply_brush(
        &mut self,
        center_local_x: f32,
        center_local_z: f32,
        brush: LandscapeBrushSettings,
        operation: LandscapeBrushOperation,
        delta_seconds: f32,
    ) {
        let brush_radius = brush.radius.max(0.001);
        let brush_strength = brush.strength.max(0.0);
        let brush_falloff = brush.falloff.clamp(0.0, 1.0);

        let direction = match operation {
            LandscapeBrushOperation::Raise => 1.0,
            LandscapeBrushOperation::Lower => -1.0,
        };

        for z in 0..self.resolution_z {
            for x in 0..self.resolution_x {
                let world = self.world_position_of(x, z);

                let dx = world.x - center_local_x;
                let dz = world.z - center_local_z;
                let distance = (dx * dx + dz * dz).sqrt();

                if distance > brush_radius {
                    continue;
                }

                let normalized = 1.0 - (distance / brush_radius);
                let influence = smooth_falloff(normalized, brush_falloff);
                let delta = direction * brush_strength * influence * delta_seconds;

                let current = self.height_at(x, z).unwrap_or(0.0);
                let _ = self.set_height(x, z, current + delta);
            }
        }
    }
}

fn smooth_falloff(value: f32, falloff: f32) -> f32 {
    let value = value.clamp(0.0, 1.0);

    if falloff <= 0.001 {
        return 1.0;
    }

    let t = value.powf(1.0 + falloff * 3.0);
    t * t * (3.0 - 2.0 * t)
}