pub mod asset_manager;
pub mod material;

pub use asset_manager::{AssetHandle, AssetManager};

pub use material::{
    MATERIAL_FILE_EXTENSION,
    MATERIAL_INSTANCE_FILE_EXTENSION,
    ColorParam,
    MaterialAsset,
    MaterialDomain,
    MaterialInstanceAsset,
    ResolvedMaterial,
    ShadingModel,
    Vec2Param,
    asset_relative_path_string,
    default_material_asset_path,
    default_material_instance_asset_path,
    is_material_file,
    is_material_instance_file,
    make_material_file_name,
    make_material_instance_file_name,
};