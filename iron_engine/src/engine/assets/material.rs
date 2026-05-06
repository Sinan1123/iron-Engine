use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};
use ron::ser::PrettyConfig;
use serde::{Deserialize, Serialize};

pub const MATERIAL_FILE_EXTENSION: &str = "ironmat.ron";
pub const MATERIAL_INSTANCE_FILE_EXTENSION: &str = "ironmatinst.ron";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MaterialDomain {
    Surface,
    Landscape,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShadingModel {
    Lit,
    Unlit,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ColorParam {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Default for ColorParam {
    fn default() -> Self {
        Self::WHITE
    }
}

impl ColorParam {
    pub const WHITE: Self = Self {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: 1.0,
    };

    pub const BLACK: Self = Self {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 1.0,
    };

    pub fn white() -> Self {
        Self::WHITE
    }

    pub fn black() -> Self {
        Self::BLACK
    }

    pub fn to_array(self) -> [f32; 4] {
        [self.r, self.g, self.b, self.a]
    }

    pub fn clamped(self) -> Self {
        Self {
            r: self.r.clamp(0.0, 1.0),
            g: self.g.clamp(0.0, 1.0),
            b: self.b.clamp(0.0, 1.0),
            a: self.a.clamp(0.0, 1.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Vec2Param {
    pub x: f32,
    pub y: f32,
}

impl Default for Vec2Param {
    fn default() -> Self {
        Self::ONE
    }
}

impl Vec2Param {
    pub const ONE: Self = Self { x: 1.0, y: 1.0 };

    pub fn to_array(self) -> [f32; 2] {
        [self.x, self.y]
    }

    pub fn clamped(self) -> Self {
        Self {
            x: self.x.max(0.001),
            y: self.y.max(0.001),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MaterialAsset {
    pub name: String,
    pub domain: MaterialDomain,
    pub shading_model: ShadingModel,
    pub two_sided: bool,

    pub base_color_texture: Option<String>,
    pub normal_texture: Option<String>,
    pub orm_texture: Option<String>,
    pub emissive_texture: Option<String>,

    pub base_color_tint: ColorParam,
    pub emissive_color: ColorParam,

    pub roughness: f32,
    pub metallic: f32,
    pub normal_strength: f32,
    pub uv_scale: Vec2Param,
}

impl MaterialAsset {
    pub fn new(name: impl Into<String>, domain: MaterialDomain) -> Self {
        Self {
            name: name.into(),
            domain,
            shading_model: ShadingModel::Lit,
            two_sided: false,

            base_color_texture: None,
            normal_texture: None,
            orm_texture: None,
            emissive_texture: None,

            base_color_tint: ColorParam::WHITE,
            emissive_color: ColorParam::BLACK,

            roughness: 0.8,
            metallic: 0.0,
            normal_strength: 1.0,
            uv_scale: Vec2Param::ONE,
        }
    }

    pub fn default_surface(name: impl Into<String>) -> Self {
        Self::new(name, MaterialDomain::Surface)
    }

    pub fn default_landscape(name: impl Into<String>) -> Self {
        let mut material = Self::new(name, MaterialDomain::Landscape);
        material.roughness = 1.0;
        material
    }

    pub fn clamped(&self) -> Self {
        let mut material = self.clone();
        material.base_color_tint = material.base_color_tint.clamped();
        material.emissive_color = material.emissive_color.clamped();
        material.roughness = material.roughness.clamp(0.0, 1.0);
        material.metallic = material.metallic.clamp(0.0, 1.0);
        material.normal_strength = material.normal_strength.clamp(0.0, 8.0);
        material.uv_scale = material.uv_scale.clamped();
        material
    }

    pub fn save_to_path(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).with_context(|| {
                format!("Failed to create material directory {}", parent.display())
            })?;
        }

        let pretty = PrettyConfig::new();
        let clamped = self.clamped();

        let serialized = ron::ser::to_string_pretty(&clamped, pretty)
            .with_context(|| format!("Failed to serialize material {}", path.display()))?;

        fs::write(path, serialized)
            .with_context(|| format!("Failed to write material file {}", path.display()))?;

        Ok(())
    }

    pub fn load_from_path(path: &Path) -> Result<Self> {
        let content = fs::read_to_string(path)
            .with_context(|| format!("Failed to read material file {}", path.display()))?;

        let material: Self = ron::from_str(&content)
            .with_context(|| format!("Failed to parse material file {}", path.display()))?;

        Ok(material.clamped())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MaterialInstanceAsset {
    pub name: String,
    pub parent_material: String,

    pub override_base_color_texture: Option<String>,
    pub override_normal_texture: Option<String>,
    pub override_orm_texture: Option<String>,
    pub override_emissive_texture: Option<String>,

    pub override_base_color_tint: Option<ColorParam>,
    pub override_emissive_color: Option<ColorParam>,

    pub override_roughness: Option<f32>,
    pub override_metallic: Option<f32>,
    pub override_normal_strength: Option<f32>,
    pub override_uv_scale: Option<Vec2Param>,
}

impl MaterialInstanceAsset {
    pub fn new(name: impl Into<String>, parent_material: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            parent_material: parent_material.into(),

            override_base_color_texture: None,
            override_normal_texture: None,
            override_orm_texture: None,
            override_emissive_texture: None,

            override_base_color_tint: None,
            override_emissive_color: None,

            override_roughness: None,
            override_metallic: None,
            override_normal_strength: None,
            override_uv_scale: None,
        }
    }

    pub fn clamped(&self) -> Self {
        let mut instance = self.clone();

        if let Some(value) = instance.override_base_color_tint {
            instance.override_base_color_tint = Some(value.clamped());
        }

        if let Some(value) = instance.override_emissive_color {
            instance.override_emissive_color = Some(value.clamped());
        }

        if let Some(roughness) = instance.override_roughness.as_mut() {
            *roughness = roughness.clamp(0.0, 1.0);
        }

        if let Some(metallic) = instance.override_metallic.as_mut() {
            *metallic = metallic.clamp(0.0, 1.0);
        }

        if let Some(normal_strength) = instance.override_normal_strength.as_mut() {
            *normal_strength = normal_strength.clamp(0.0, 8.0);
        }

        if let Some(uv_scale) = instance.override_uv_scale {
            instance.override_uv_scale = Some(uv_scale.clamped());
        }

        instance
    }

    pub fn save_to_path(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).with_context(|| {
                format!(
                    "Failed to create material instance directory {}",
                    parent.display()
                )
            })?;
        }

        let pretty = PrettyConfig::new();
        let clamped = self.clamped();

        let serialized = ron::ser::to_string_pretty(&clamped, pretty).with_context(|| {
            format!(
                "Failed to serialize material instance {}",
                path.display()
            )
        })?;

        fs::write(path, serialized).with_context(|| {
            format!(
                "Failed to write material instance file {}",
                path.display()
            )
        })?;

        Ok(())
    }

    pub fn load_from_path(path: &Path) -> Result<Self> {
        let content = fs::read_to_string(path).with_context(|| {
            format!(
                "Failed to read material instance file {}",
                path.display()
            )
        })?;

        let material_instance: Self = ron::from_str(&content).with_context(|| {
            format!(
                "Failed to parse material instance file {}",
                path.display()
            )
        })?;

        Ok(material_instance.clamped())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedMaterial {
    pub material_asset_path: PathBuf,

    pub domain: MaterialDomain,
    pub shading_model: ShadingModel,
    pub two_sided: bool,

    pub base_color_texture: Option<String>,
    pub normal_texture: Option<String>,
    pub orm_texture: Option<String>,
    pub emissive_texture: Option<String>,

    pub base_color_tint: ColorParam,
    pub emissive_color: ColorParam,

    pub roughness: f32,
    pub metallic: f32,
    pub normal_strength: f32,
    pub uv_scale: Vec2Param,
}

impl ResolvedMaterial {
    pub fn from_material(material_path: &Path, material: &MaterialAsset) -> Self {
        Self {
            material_asset_path: material_path.to_path_buf(),

            domain: material.domain,
            shading_model: material.shading_model,
            two_sided: material.two_sided,

            base_color_texture: material.base_color_texture.clone(),
            normal_texture: material.normal_texture.clone(),
            orm_texture: material.orm_texture.clone(),
            emissive_texture: material.emissive_texture.clone(),

            base_color_tint: material.base_color_tint,
            emissive_color: material.emissive_color,

            roughness: material.roughness,
            metallic: material.metallic,
            normal_strength: material.normal_strength,
            uv_scale: material.uv_scale,
        }
    }

    pub fn apply_instance(mut self, instance: &MaterialInstanceAsset) -> Self {
        if let Some(value) = &instance.override_base_color_texture {
            self.base_color_texture = Some(value.clone());
        }

        if let Some(value) = &instance.override_normal_texture {
            self.normal_texture = Some(value.clone());
        }

        if let Some(value) = &instance.override_orm_texture {
            self.orm_texture = Some(value.clone());
        }

        if let Some(value) = &instance.override_emissive_texture {
            self.emissive_texture = Some(value.clone());
        }

        if let Some(value) = instance.override_base_color_tint {
            self.base_color_tint = value;
        }

        if let Some(value) = instance.override_emissive_color {
            self.emissive_color = value;
        }

        if let Some(value) = instance.override_roughness {
            self.roughness = value;
        }

        if let Some(value) = instance.override_metallic {
            self.metallic = value;
        }

        if let Some(value) = instance.override_normal_strength {
            self.normal_strength = value;
        }

        if let Some(value) = instance.override_uv_scale {
            self.uv_scale = value;
        }

        self
    }

    pub fn clamped(&self) -> Self {
        let mut material = self.clone();
        material.base_color_tint = material.base_color_tint.clamped();
        material.emissive_color = material.emissive_color.clamped();
        material.roughness = material.roughness.clamp(0.0, 1.0);
        material.metallic = material.metallic.clamp(0.0, 1.0);
        material.normal_strength = material.normal_strength.clamp(0.0, 8.0);
        material.uv_scale = material.uv_scale.clamped();
        material
    }
}

pub fn is_material_file(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.ends_with(MATERIAL_FILE_EXTENSION))
}

pub fn is_material_instance_file(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.ends_with(MATERIAL_INSTANCE_FILE_EXTENSION))
}

pub fn make_material_file_name(base_name: &str) -> String {
    format!("{base_name}.{}", MATERIAL_FILE_EXTENSION)
}

pub fn make_material_instance_file_name(base_name: &str) -> String {
    format!("{base_name}.{}", MATERIAL_INSTANCE_FILE_EXTENSION)
}

pub fn asset_relative_path_string(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

pub fn default_material_asset_path(parent_dir: &Path, base_name: &str) -> PathBuf {
    parent_dir.join(make_material_file_name(base_name))
}

pub fn default_material_instance_asset_path(parent_dir: &Path, base_name: &str) -> PathBuf {
    parent_dir.join(make_material_instance_file_name(base_name))
}