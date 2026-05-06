use crate::engine::assets::{ResolvedMaterial, ShadingModel};

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct MaterialUniform {
    pub base_color_tint: [f32; 4],
    pub emissive_color: [f32; 4],
    pub uv_scale_roughness_metallic: [f32; 4],
    pub normal_shading_flags: [f32; 4],
    pub emissive_flags_padding: [f32; 4],
}

impl Default for MaterialUniform {
    fn default() -> Self {
        Self {
            base_color_tint: [1.0, 1.0, 1.0, 1.0],
            emissive_color: [0.0, 0.0, 0.0, 1.0],
            uv_scale_roughness_metallic: [1.0, 1.0, 0.5, 0.0],
            normal_shading_flags: [1.0, 0.0, 0.0, 0.0],
            emissive_flags_padding: [0.0, 0.0, 0.0, 0.0],
        }
    }
}

impl MaterialUniform {
    pub fn from_resolved(
        material: &ResolvedMaterial,
        has_normal_texture: bool,
        has_orm_texture: bool,
        has_emissive_texture: bool,
    ) -> Self {
        let shading_model = match material.shading_model {
            ShadingModel::Lit => 0.0,
            ShadingModel::Unlit => 1.0,
        };

        Self {
            base_color_tint: material.base_color_tint.to_array(),
            emissive_color: material.emissive_color.to_array(),
            uv_scale_roughness_metallic: [
                material.uv_scale.x,
                material.uv_scale.y,
                material.roughness,
                material.metallic,
            ],
            normal_shading_flags: [
                material.normal_strength,
                shading_model,
                if has_normal_texture { 1.0 } else { 0.0 },
                if has_orm_texture { 1.0 } else { 0.0 },
            ],
            emissive_flags_padding: [
                if has_emissive_texture { 1.0 } else { 0.0 },
                0.0,
                0.0,
                0.0,
            ],
        }
    }
}