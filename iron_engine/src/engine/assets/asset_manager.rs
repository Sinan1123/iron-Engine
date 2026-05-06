use std::{
    collections::HashMap,
    marker::PhantomData,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};

use super::material::{
    default_material_asset_path,
    default_material_instance_asset_path,
    MaterialAsset,
    MaterialDomain,
    MaterialInstanceAsset,
};

#[derive(Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AssetHandle<T> {
    id: u64,
    _marker: PhantomData<fn() -> T>,
}

impl<T> AssetHandle<T> {
    pub fn id(self) -> u64 {
        self.id
    }

    fn from_raw(id: u64) -> Self {
        Self {
            id,
            _marker: PhantomData,
        }
    }
}

impl<T> Copy for AssetHandle<T> {}

impl<T> Clone for AssetHandle<T> {
    fn clone(&self) -> Self {
        *self
    }
}

#[derive(Debug, Default)]
pub struct AssetManager {
    next_id: u64,

    materials: HashMap<u64, MaterialAsset>,
    material_paths: HashMap<PathBuf, AssetHandle<MaterialAsset>>,

    material_instances: HashMap<u64, MaterialInstanceAsset>,
    material_instance_paths: HashMap<PathBuf, AssetHandle<MaterialInstanceAsset>>,
}

impl AssetManager {
    pub fn new() -> Self {
        Self {
            next_id: 1,
            materials: HashMap::new(),
            material_paths: HashMap::new(),
            material_instances: HashMap::new(),
            material_instance_paths: HashMap::new(),
        }
    }

    pub fn clear(&mut self) {
        self.next_id = 1;
        self.materials.clear();
        self.material_paths.clear();
        self.material_instances.clear();
        self.material_instance_paths.clear();
    }

    pub fn register_material(&mut self, asset: MaterialAsset) -> AssetHandle<MaterialAsset> {
        let handle = self.alloc_handle();
        self.materials.insert(handle.id(), asset);
        handle
    }

    pub fn register_material_instance(
        &mut self,
        asset: MaterialInstanceAsset,
    ) -> AssetHandle<MaterialInstanceAsset> {
        let handle = self.alloc_handle();
        self.material_instances.insert(handle.id(), asset);
        handle
    }

    pub fn insert_material_with_path(
        &mut self,
        path: impl AsRef<Path>,
        asset: MaterialAsset,
    ) -> AssetHandle<MaterialAsset> {
        let normalized = normalize_path(path);

        if let Some(existing_handle) = self.material_paths.get(&normalized).copied() {
            self.materials.insert(existing_handle.id(), asset);
            return existing_handle;
        }

        let handle = self.register_material(asset);
        self.material_paths.insert(normalized, handle);
        handle
    }

    pub fn insert_material_instance_with_path(
        &mut self,
        path: impl AsRef<Path>,
        asset: MaterialInstanceAsset,
    ) -> AssetHandle<MaterialInstanceAsset> {
        let normalized = normalize_path(path);

        if let Some(existing_handle) = self.material_instance_paths.get(&normalized).copied() {
            self.material_instances.insert(existing_handle.id(), asset);
            return existing_handle;
        }

        let handle = self.register_material_instance(asset);
        self.material_instance_paths.insert(normalized, handle);
        handle
    }

    pub fn material(&self, handle: AssetHandle<MaterialAsset>) -> Option<&MaterialAsset> {
        self.materials.get(&handle.id())
    }

    pub fn material_mut(
        &mut self,
        handle: AssetHandle<MaterialAsset>,
    ) -> Option<&mut MaterialAsset> {
        self.materials.get_mut(&handle.id())
    }

    pub fn material_instance(
        &self,
        handle: AssetHandle<MaterialInstanceAsset>,
    ) -> Option<&MaterialInstanceAsset> {
        self.material_instances.get(&handle.id())
    }

    pub fn material_instance_mut(
        &mut self,
        handle: AssetHandle<MaterialInstanceAsset>,
    ) -> Option<&mut MaterialInstanceAsset> {
        self.material_instances.get_mut(&handle.id())
    }

    pub fn find_material_by_path(
        &self,
        path: impl AsRef<Path>,
    ) -> Option<AssetHandle<MaterialAsset>> {
        self.material_paths.get(&normalize_path(path)).copied()
    }

    pub fn find_material_instance_by_path(
        &self,
        path: impl AsRef<Path>,
    ) -> Option<AssetHandle<MaterialInstanceAsset>> {
        self.material_instance_paths
            .get(&normalize_path(path))
            .copied()
    }

    pub fn material_path(
        &self,
        handle: AssetHandle<MaterialAsset>,
    ) -> Option<&Path> {
        self.material_paths
            .iter()
            .find_map(|(path, stored_handle)| {
                if *stored_handle == handle {
                    Some(path.as_path())
                } else {
                    None
                }
            })
    }

    pub fn material_instance_path(
        &self,
        handle: AssetHandle<MaterialInstanceAsset>,
    ) -> Option<&Path> {
        self.material_instance_paths
            .iter()
            .find_map(|(path, stored_handle)| {
                if *stored_handle == handle {
                    Some(path.as_path())
                } else {
                    None
                }
            })
    }

    pub fn load_material_from_path(
        &mut self,
        path: impl AsRef<Path>,
    ) -> Result<AssetHandle<MaterialAsset>> {
        let path = path.as_ref();
        let asset = MaterialAsset::load_from_path(path)
            .with_context(|| format!("Failed to load material {}", path.display()))?;
        Ok(self.insert_material_with_path(path, asset))
    }

    pub fn load_material_instance_from_path(
        &mut self,
        path: impl AsRef<Path>,
    ) -> Result<AssetHandle<MaterialInstanceAsset>> {
        let path = path.as_ref();
        let asset = MaterialInstanceAsset::load_from_path(path).with_context(|| {
            format!("Failed to load material instance {}", path.display())
        })?;
        Ok(self.insert_material_instance_with_path(path, asset))
    }

    pub fn save_material_to_path(
        &mut self,
        handle: AssetHandle<MaterialAsset>,
        path: impl AsRef<Path>,
    ) -> Result<()> {
        let path = normalize_path(path);

        let asset = self
            .materials
            .get(&handle.id())
            .with_context(|| format!("Unknown material handle {}", handle.id()))?;

        asset.save_to_path(&path).with_context(|| {
            format!("Failed to save material to {}", path.display())
        })?;

        self.material_paths.insert(path, handle);
        Ok(())
    }

    pub fn save_material_instance_to_path(
        &mut self,
        handle: AssetHandle<MaterialInstanceAsset>,
        path: impl AsRef<Path>,
    ) -> Result<()> {
        let path = normalize_path(path);

        let asset = self
            .material_instances
            .get(&handle.id())
            .with_context(|| format!("Unknown material instance handle {}", handle.id()))?;

        asset.save_to_path(&path).with_context(|| {
            format!(
                "Failed to save material instance to {}",
                path.display()
            )
        })?;

        self.material_instance_paths.insert(path, handle);
        Ok(())
    }

    pub fn create_material_asset(
        &mut self,
        parent_dir: impl AsRef<Path>,
        base_name: &str,
        domain: MaterialDomain,
    ) -> Result<(PathBuf, AssetHandle<MaterialAsset>)> {
        let parent_dir = parent_dir.as_ref();
        let path = unique_material_path(parent_dir, base_name);

        let asset = match domain {
            MaterialDomain::Surface => MaterialAsset::default_surface(base_name),
            MaterialDomain::Landscape => MaterialAsset::default_landscape(base_name),
        };

        let handle = self.insert_material_with_path(&path, asset);
        self.save_material_to_path(handle, &path)?;

        Ok((path, handle))
    }

    pub fn create_material_instance_asset(
        &mut self,
        parent_dir: impl AsRef<Path>,
        base_name: &str,
        parent_material_path: impl Into<String>,
    ) -> Result<(PathBuf, AssetHandle<MaterialInstanceAsset>)> {
        let parent_dir = parent_dir.as_ref();
        let path = unique_material_instance_path(parent_dir, base_name);

        let asset = MaterialInstanceAsset::new(base_name, parent_material_path.into());
        let handle = self.insert_material_instance_with_path(&path, asset);
        self.save_material_instance_to_path(handle, &path)?;

        Ok((path, handle))
    }

    pub fn remove_material(
        &mut self,
        handle: AssetHandle<MaterialAsset>,
    ) -> Option<MaterialAsset> {
        self.material_paths.retain(|_, stored_handle| *stored_handle != handle);
        self.materials.remove(&handle.id())
    }

    pub fn remove_material_instance(
        &mut self,
        handle: AssetHandle<MaterialInstanceAsset>,
    ) -> Option<MaterialInstanceAsset> {
        self.material_instance_paths
            .retain(|_, stored_handle| *stored_handle != handle);
        self.material_instances.remove(&handle.id())
    }

    pub fn all_materials(
        &self,
    ) -> impl Iterator<Item = (AssetHandle<MaterialAsset>, &MaterialAsset)> + '_ {
        self.materials
            .iter()
            .map(|(id, asset)| (AssetHandle::from_raw(*id), asset))
    }

    pub fn all_material_instances(
        &self,
    ) -> impl Iterator<Item = (AssetHandle<MaterialInstanceAsset>, &MaterialInstanceAsset)> + '_ {
        self.material_instances
            .iter()
            .map(|(id, asset)| (AssetHandle::from_raw(*id), asset))
    }

    fn alloc_handle<T>(&mut self) -> AssetHandle<T> {
        let handle = AssetHandle::from_raw(self.next_id);
        self.next_id += 1;
        handle
    }
}

fn normalize_path(path: impl AsRef<Path>) -> PathBuf {
    path.as_ref().to_path_buf()
}

fn unique_material_path(parent_dir: &Path, base_name: &str) -> PathBuf {
    let base_candidate = default_material_asset_path(parent_dir, base_name);

    if !base_candidate.exists() {
        return base_candidate;
    }

    for index in 1..10_000 {
        let candidate = default_material_asset_path(parent_dir, &format!("{base_name}_{index}"));
        if !candidate.exists() {
            return candidate;
        }
    }

    default_material_asset_path(parent_dir, &format!("{base_name}_overflow"))
}

fn unique_material_instance_path(parent_dir: &Path, base_name: &str) -> PathBuf {
    let base_candidate = default_material_instance_asset_path(parent_dir, base_name);

    if !base_candidate.exists() {
        return base_candidate;
    }

    for index in 1..10_000 {
        let candidate =
            default_material_instance_asset_path(parent_dir, &format!("{base_name}_{index}"));
        if !candidate.exists() {
            return candidate;
        }
    }

    default_material_instance_asset_path(parent_dir, &format!("{base_name}_overflow"))
}