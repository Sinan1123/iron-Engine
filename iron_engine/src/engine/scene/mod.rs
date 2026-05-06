pub mod components;

use std::{
    collections::BTreeMap,
    fs,
    path::Path,
};

use anyhow::{Context, Result};
use ron::ser::PrettyConfig;
use serde::{Deserialize, Serialize};

pub use components::*;

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct Entity(u64);

impl Entity {
    pub fn id(self) -> u64 {
        self.0
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Scene {
    next_entity_id: u64,
    entity_order: Vec<Entity>,

    names: BTreeMap<Entity, NameComponent>,
    transforms: BTreeMap<Entity, Transform>,
    mesh_renderers: BTreeMap<Entity, MeshRendererComponent>,
    lights: BTreeMap<Entity, LightComponent>,
    landscapes: BTreeMap<Entity, LandscapeComponent>,
}

impl Default for Scene {
    fn default() -> Self {
        Self::new()
    }
}

impl Scene {
    pub fn new() -> Self {
        Self {
            next_entity_id: 1,
            entity_order: Vec::new(),
            names: BTreeMap::new(),
            transforms: BTreeMap::new(),
            mesh_renderers: BTreeMap::new(),
            lights: BTreeMap::new(),
            landscapes: BTreeMap::new(),
        }
    }

    pub fn entity_count(&self) -> usize {
        self.entity_order.len()
    }

    pub fn entities(&self) -> &[Entity] {
        &self.entity_order
    }

    pub fn create_cube(&mut self, name: impl Into<String>, size: f32) -> Entity {
        let entity = self.alloc_entity();
        self.names.insert(entity, NameComponent::new(name));
        self.transforms.insert(entity, Transform::default());
        self.mesh_renderers
            .insert(entity, MeshRendererComponent::cube(size.max(0.01)));
        entity
    }

    pub fn create_plane(&mut self, name: impl Into<String>, size: f32) -> Entity {
        let entity = self.alloc_entity();
        self.names.insert(entity, NameComponent::new(name));
        self.transforms.insert(entity, Transform::default());
        self.mesh_renderers
            .insert(entity, MeshRendererComponent::plane(size.max(1.0)));
        entity
    }

    pub fn create_directional_light(
        &mut self,
        name: impl Into<String>,
        direction: glam::Vec3,
        color: glam::Vec3,
        intensity: f32,
        ambient: f32,
    ) -> Entity {
        let entity = self.alloc_entity();
        self.names.insert(entity, NameComponent::new(name));
        self.transforms.insert(entity, Transform::default());
        self.lights.insert(
            entity,
            LightComponent::Directional {
                direction,
                color,
                intensity,
                ambient,
            },
        );
        entity
    }

    pub fn create_point_light(
        &mut self,
        name: impl Into<String>,
        color: glam::Vec3,
        intensity: f32,
        radius: f32,
    ) -> Entity {
        let entity = self.alloc_entity();
        self.names.insert(entity, NameComponent::new(name));
        self.transforms.insert(entity, Transform::default());
        self.lights.insert(
            entity,
            LightComponent::Point {
                color,
                intensity,
                radius,
            },
        );
        entity
    }

    pub fn create_landscape(
        &mut self,
        name: impl Into<String>,
        settings: LandscapeCreateSettings,
    ) -> Entity {
        let settings = settings.clamped();
        let entity = self.alloc_entity();

        self.names.insert(entity, NameComponent::new(name));
        self.transforms.insert(entity, Transform::default());

        self.landscapes
            .insert(entity, LandscapeComponent::new(settings));

        self.mesh_renderers.insert(
            entity,
            MeshRendererComponent::plane(settings.width.max(settings.depth)),
        );

        entity
    }

    pub fn destroy_entity(&mut self, entity: Entity) {
        self.entity_order.retain(|current| *current != entity);
        self.names.remove(&entity);
        self.transforms.remove(&entity);
        self.mesh_renderers.remove(&entity);
        self.lights.remove(&entity);
        self.landscapes.remove(&entity);
    }

    pub fn name(&self, entity: Entity) -> Option<&NameComponent> {
        self.names.get(&entity)
    }

    pub fn name_mut(&mut self, entity: Entity) -> Option<&mut NameComponent> {
        self.names.get_mut(&entity)
    }

    pub fn transform(&self, entity: Entity) -> Option<&Transform> {
        self.transforms.get(&entity)
    }

    pub fn transform_mut(&mut self, entity: Entity) -> Option<&mut Transform> {
        self.transforms.get_mut(&entity)
    }

    pub fn mesh_renderer(&self, entity: Entity) -> Option<&MeshRendererComponent> {
        self.mesh_renderers.get(&entity)
    }

    pub fn mesh_renderer_mut(&mut self, entity: Entity) -> Option<&mut MeshRendererComponent> {
        self.mesh_renderers.get_mut(&entity)
    }

    pub fn light(&self, entity: Entity) -> Option<&LightComponent> {
        self.lights.get(&entity)
    }

    pub fn light_mut(&mut self, entity: Entity) -> Option<&mut LightComponent> {
        self.lights.get_mut(&entity)
    }

    pub fn landscape(&self, entity: Entity) -> Option<&LandscapeComponent> {
        self.landscapes.get(&entity)
    }

    pub fn landscape_mut(&mut self, entity: Entity) -> Option<&mut LandscapeComponent> {
        self.landscapes.get_mut(&entity)
    }

    pub fn mesh_renderers(
        &self,
    ) -> impl Iterator<Item = (Entity, &MeshRendererComponent)> + '_ {
        self.mesh_renderers.iter().map(|(entity, component)| (*entity, component))
    }

    pub fn lights(&self) -> impl Iterator<Item = (Entity, &LightComponent)> + '_ {
        self.lights.iter().map(|(entity, component)| (*entity, component))
    }

    pub fn landscapes(
        &self,
    ) -> impl Iterator<Item = (Entity, &LandscapeComponent)> + '_ {
        self.landscapes.iter().map(|(entity, component)| (*entity, component))
    }

    pub fn save_to_path(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).with_context(|| {
                format!("Failed to create scene directory {}", parent.display())
            })?;
        }

        let pretty = PrettyConfig::new();
        let serialized = ron::ser::to_string_pretty(self, pretty)
            .with_context(|| format!("Failed to serialize scene {}", path.display()))?;

        fs::write(path, serialized)
            .with_context(|| format!("Failed to write scene file {}", path.display()))?;

        Ok(())
    }

    pub fn load_from_path(path: &Path) -> Result<Self> {
        let content = fs::read_to_string(path)
            .with_context(|| format!("Failed to read scene file {}", path.display()))?;

        let mut scene: Scene = ron::from_str(&content)
            .with_context(|| format!("Failed to parse scene file {}", path.display()))?;

        scene.rebuild_after_load();
        Ok(scene)
    }

    fn alloc_entity(&mut self) -> Entity {
        let entity = Entity(self.next_entity_id);
        self.next_entity_id += 1;
        self.entity_order.push(entity);
        entity
    }

    fn rebuild_after_load(&mut self) {
        self.entity_order.sort();
        self.entity_order.dedup();

        let max_id = self.entity_order.iter().map(|entity| entity.id()).max().unwrap_or(0);

        self.next_entity_id = max_id + 1;
    }
}