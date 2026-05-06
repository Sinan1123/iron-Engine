pub mod camera;
pub mod material;
pub mod mesh;
pub mod pipeline;
pub mod shader;
pub mod texture;

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
};

use anyhow::{bail, Context, Result};
use egui::TextureId;
use egui_wgpu::{Renderer as EguiRenderer, RendererOptions, ScreenDescriptor};
use glam::{Mat4, Vec3, Vec4};
use tracing::{debug, info, warn};
use wgpu::util::DeviceExt;
use winit::{dpi::PhysicalSize, window::Window};

use crate::engine::{
    assets::{
        ColorParam, MaterialAsset, MaterialDomain, MaterialInstanceAsset, ResolvedMaterial,
        ShadingModel, Vec2Param, is_material_file, is_material_instance_file,
    },
    editor::{EguiFrame, ViewportRect},
    input::InputState,
    scene::{Entity, LightComponent, MeshPrimitive, Scene},
};

use self::{
    camera::{CameraUniform, EditorCamera},
    material::MaterialUniform,
    mesh::{GpuMesh, Mesh, Vertex},
    texture::{DepthTexture, Texture2D},
};

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct ModelUniform {
    model: [[f32; 4]; 4],
}

impl ModelUniform {
    fn from_matrix(matrix: Mat4) -> Self {
        Self {
            model: matrix.to_cols_array_2d(),
        }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct LightUniform {
    direction: [f32; 4],
    color_intensity: [f32; 4],
    ambient: [f32; 4],
}

impl Default for LightUniform {
    fn default() -> Self {
        Self {
            direction: Vec4::new(-0.35, -1.0, -0.45, 0.0).to_array(),
            color_intensity: Vec4::new(1.0, 0.97, 0.92, 1.25).to_array(),
            ambient: Vec4::new(0.18, 0.20, 0.24, 0.0).to_array(),
        }
    }
}

impl LightUniform {
    fn from_scene(scene: &Scene) -> Self {
        let mut result = Self::default();

        for (_, light) in scene.lights() {
            if let LightComponent::Directional {
                direction,
                color,
                intensity,
                ambient,
            } = *light
            {
                let dir = if direction.length_squared() <= f32::EPSILON {
                    Vec3::new(-0.35, -1.0, -0.45).normalize()
                } else {
                    direction.normalize()
                };

                result.direction = Vec4::new(dir.x, dir.y, dir.z, 0.0).to_array();
                result.color_intensity =
                    Vec4::new(color.x, color.y, color.z, intensity).to_array();
                result.ambient = Vec4::new(ambient, ambient, ambient, 0.0).to_array();
                break;
            }
        }

        result
    }
}

enum PreparedMeshKind {
    Cube,
    Plane,
    Landscape(GpuMesh),
}

struct PreparedDraw {
    _model_buffer: wgpu::Buffer,
    model_bind_group: wgpu::BindGroup,

    _material_uniform_buffer: wgpu::Buffer,
    _base_texture: Arc<Texture2D>,
    _normal_texture: Arc<Texture2D>,
    _orm_texture: Arc<Texture2D>,
    _emissive_texture: Arc<Texture2D>,
    material_bind_group: wgpu::BindGroup,

    mesh: PreparedMeshKind,
}

struct MaterialTextures {
    base: Arc<Texture2D>,
    normal: Arc<Texture2D>,
    orm: Arc<Texture2D>,
    emissive: Arc<Texture2D>,
    has_normal: bool,
    has_orm: bool,
    has_emissive: bool,
}

struct PreviewRenderTarget {
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
    depth: DepthTexture,
    size: PhysicalSize<u32>,
}

impl PreviewRenderTarget {
    fn new(device: &wgpu::Device, size: PhysicalSize<u32>) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Iron Engine Material Preview Texture"),
            size: wgpu::Extent3d {
                width: size.width.max(1),
                height: size.height.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });

        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let depth = DepthTexture::new(device, size, "Iron Engine Material Preview Depth");

        Self {
            _texture: texture,
            view,
            depth,
            size,
        }
    }
}

pub struct Renderer {
    window: Arc<Window>,

    instance: wgpu::Instance,
    surface: wgpu::Surface<'static>,

    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,

    config: wgpu::SurfaceConfiguration,
    size: PhysicalSize<u32>,
    clear_color: wgpu::Color,

    scene_pipeline: wgpu::RenderPipeline,
    preview_pipeline: wgpu::RenderPipeline,

    camera_buffer: wgpu::Buffer,
    camera_bind_group: wgpu::BindGroup,

    model_bind_group_layout: wgpu::BindGroupLayout,

    light_buffer: wgpu::Buffer,
    light_bind_group: wgpu::BindGroup,

    material_bind_group_layout: wgpu::BindGroupLayout,

    default_texture: Arc<Texture2D>,

    texture_cache: HashMap<PathBuf, Arc<Texture2D>>,
    failed_texture_paths: HashSet<PathBuf>,
    assets_root: PathBuf,

    cube_mesh: GpuMesh,
    plane_mesh: GpuMesh,
    depth_texture: DepthTexture,

    preview_target: PreviewRenderTarget,
    material_preview_texture_id: Option<TextureId>,

    editor_camera: EditorCamera,
    egui_renderer: EguiRenderer,
}

impl Renderer {
    pub async fn new(window: Arc<Window>, clear_color: [f64; 4]) -> Result<Self> {
        let size = window.inner_size();

        let instance = wgpu::Instance::default();

        let surface = instance
            .create_surface(Arc::clone(&window))
            .context("Failed to create wgpu surface")?;

        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: false,
                compatible_surface: Some(&surface),
            })
            .await
            .context("Failed to find a compatible GPU adapter")?;

        let adapter_info = adapter.get_info();
        info!(
            "Using GPU adapter: {} ({:?})",
            adapter_info.name, adapter_info.backend
        );

        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("Iron Engine Device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),
                experimental_features: wgpu::ExperimentalFeatures::disabled(),
                memory_hints: Default::default(),
                trace: wgpu::Trace::Off,
            })
            .await
            .context("Failed to create wgpu device and queue")?;

        let config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .context("Surface is not supported by the selected adapter")?;

        surface.configure(&device, &config);

        let editor_camera = EditorCamera::default();
        let camera_uniform =
            CameraUniform::from_editor_camera(&editor_camera, size.width.max(1), size.height.max(1));

        let camera_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Iron Engine Camera Uniform Buffer"),
            contents: bytemuck::bytes_of(&camera_uniform),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let camera_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("Iron Engine Camera Bind Group Layout"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                }],
            });

        let camera_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Iron Engine Camera Bind Group"),
            layout: &camera_bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: camera_buffer.as_entire_binding(),
            }],
        });

        let model_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("Iron Engine Model Bind Group Layout"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                }],
            });

        let light_uniform = LightUniform::default();

        let light_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Iron Engine Light Uniform Buffer"),
            contents: bytemuck::bytes_of(&light_uniform),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let light_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("Iron Engine Light Bind Group Layout"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                }],
            });

        let light_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Iron Engine Light Bind Group"),
            layout: &light_bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: light_buffer.as_entire_binding(),
            }],
        });

        let material_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("Iron Engine Material Bind Group Layout"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            multisampled: false,
                            view_dimension: wgpu::TextureViewDimension::D2,
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 2,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            multisampled: false,
                            view_dimension: wgpu::TextureViewDimension::D2,
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 3,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 4,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            multisampled: false,
                            view_dimension: wgpu::TextureViewDimension::D2,
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 5,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 6,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            multisampled: false,
                            view_dimension: wgpu::TextureViewDimension::D2,
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 7,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 8,
                        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: None,
                        },
                        count: None,
                    },
                ],
            });

        let default_texture = Arc::new(
            Texture2D::checkerboard(
                &device,
                &queue,
                64,
                [190, 190, 190, 255],
                [70, 70, 70, 255],
                "Iron Engine Default Checker Texture",
            )
            .context("Failed to create default checker texture")?,
        );

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Iron Engine Basic Mesh Shader"),
            source: wgpu::ShaderSource::Wgsl(
                include_str!("../../../assets/shaders/basic_mesh.wgsl").into(),
            ),
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Iron Engine Scene Pipeline Layout"),
            bind_group_layouts: &[
                Some(&camera_bind_group_layout),
                Some(&model_bind_group_layout),
                Some(&light_bind_group_layout),
                Some(&material_bind_group_layout),
            ],
            immediate_size: 0,
        });

        let scene_pipeline = create_mesh_pipeline(
            &device,
            &shader,
            &pipeline_layout,
            config.format,
            "Iron Engine Scene Pipeline",
        );

        let preview_pipeline = create_mesh_pipeline(
            &device,
            &shader,
            &pipeline_layout,
            wgpu::TextureFormat::Rgba8Unorm,
            "Iron Engine Material Preview Pipeline",
        );

        let cube_mesh = GpuMesh::from_mesh(&device, &Mesh::cube(1.0), "Iron Engine Cube Mesh");
        let plane_mesh = GpuMesh::from_mesh(&device, &Mesh::plane(1.0), "Iron Engine Plane Mesh");

        let depth_texture = DepthTexture::new(&device, size, "Iron Engine Main Depth Texture");
        let preview_target = PreviewRenderTarget::new(&device, PhysicalSize::new(512, 512));

        let mut egui_renderer =
            EguiRenderer::new(&device, config.format, RendererOptions::default());

        let material_preview_texture_id = Some(egui_renderer.register_native_texture(
            &device,
            &preview_target.view,
            wgpu::FilterMode::Linear,
        ));

        Ok(Self {
            window,
            instance,
            surface,
            adapter,
            device,
            queue,
            config,
            size,
            clear_color: color_from_array(clear_color),
            scene_pipeline,
            preview_pipeline,
            camera_buffer,
            camera_bind_group,
            model_bind_group_layout,
            light_buffer,
            light_bind_group,
            material_bind_group_layout,
            default_texture,
            texture_cache: HashMap::new(),
            failed_texture_paths: HashSet::new(),
            assets_root: PathBuf::from("assets"),
            cube_mesh,
            plane_mesh,
            depth_texture,
            preview_target,
            material_preview_texture_id,
            editor_camera,
            egui_renderer,
        })
    }

    pub fn resize(&mut self, new_size: PhysicalSize<u32>) {
        if new_size.width == 0 || new_size.height == 0 {
            return;
        }

        self.size = new_size;
        self.reconfigure();
    }

    pub fn editor_camera(&self) -> EditorCamera {
        self.editor_camera
    }

    pub fn focus_editor_camera(&mut self, target: Vec3, radius: f32) {
        self.editor_camera.focus_on(target, radius);
    }

    pub fn update_editor_camera(
        &mut self,
        input: &InputState,
        delta_seconds: f32,
        capture_active: bool,
    ) {
        self.editor_camera
            .update_from_input(input, delta_seconds, capture_active);
    }

    pub fn surface_format(&self) -> wgpu::TextureFormat {
        self.config.format
    }

    pub fn size(&self) -> PhysicalSize<u32> {
        self.size
    }

    pub fn material_preview_texture_id(&self) -> Option<TextureId> {
        self.material_preview_texture_id
    }

    pub fn update_material_preview(
        &mut self,
        material_path: Option<&Path>,
    ) -> Result<Option<TextureId>> {
        let Some(material_path) = material_path else {
            return Ok(None);
        };

        let resolved_material = self.resolve_material_from_asset_path(material_path)?;
        let material_textures = self.load_material_textures(&resolved_material);

        let material_uniform = MaterialUniform::from_resolved(
            &resolved_material,
            material_textures.has_normal,
            material_textures.has_orm,
            material_textures.has_emissive,
        );

        let material_uniform_buffer =
            self.device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("Iron Engine Preview Material Uniform Buffer"),
                    contents: bytemuck::bytes_of(&material_uniform),
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                });

        let material_bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Iron Engine Preview Material Bind Group"),
            layout: &self.material_bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(material_textures.base.view()),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(material_textures.base.sampler()),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(material_textures.normal.view()),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(material_textures.normal.sampler()),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(material_textures.orm.view()),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::Sampler(material_textures.orm.sampler()),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::TextureView(material_textures.emissive.view()),
                },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: wgpu::BindingResource::Sampler(material_textures.emissive.sampler()),
                },
                wgpu::BindGroupEntry {
                    binding: 8,
                    resource: material_uniform_buffer.as_entire_binding(),
                },
            ],
        });

        let preview_camera_position = Vec3::new(2.1, 1.6, 2.1);
        let preview_view = Mat4::look_at_rh(preview_camera_position, Vec3::ZERO, Vec3::Y);
        let preview_proj = Mat4::perspective_rh_gl(
            45.0f32.to_radians(),
            self.preview_target.size.width as f32 / self.preview_target.size.height as f32,
            0.01,
            100.0,
        );

        let preview_camera_uniform = CameraUniform {
            view_projection: (preview_proj * preview_view).to_cols_array_2d(),
            camera_position: [
                preview_camera_position.x,
                preview_camera_position.y,
                preview_camera_position.z,
                1.0,
            ],
        };

        self.queue.write_buffer(
            &self.camera_buffer,
            0,
            bytemuck::bytes_of(&preview_camera_uniform),
        );

        let preview_light = LightUniform::default();
        self.queue
            .write_buffer(&self.light_buffer, 0, bytemuck::bytes_of(&preview_light));

        let preview_model_matrix = match resolved_material.domain {
            MaterialDomain::Landscape => {
                Mat4::from_rotation_x((-90.0f32).to_radians()) * Mat4::from_scale(Vec3::splat(1.6))
            }
            MaterialDomain::Surface => {
                Mat4::from_rotation_y(35.0f32.to_radians())
                    * Mat4::from_rotation_x((-20.0f32).to_radians())
                    * Mat4::from_scale(Vec3::splat(1.2))
            }
        };

        let preview_model_uniform = ModelUniform::from_matrix(preview_model_matrix);

        let preview_model_buffer =
            self.device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("Iron Engine Preview Model Buffer"),
                    contents: bytemuck::bytes_of(&preview_model_uniform),
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                });

        let preview_model_bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Iron Engine Preview Model Bind Group"),
            layout: &self.model_bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: preview_model_buffer.as_entire_binding(),
            }],
        });

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Iron Engine Material Preview Encoder"),
            });

        {
            let color_attachments = [Some(wgpu::RenderPassColorAttachment {
                view: &self.preview_target.view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: 0.08,
                        g: 0.09,
                        b: 0.11,
                        a: 1.0,
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })];

            let depth_stencil_attachment = wgpu::RenderPassDepthStencilAttachment {
                view: self.preview_target.depth.view(),
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            };

            let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Iron Engine Material Preview Pass"),
                color_attachments: &color_attachments,
                depth_stencil_attachment: Some(depth_stencil_attachment),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });

            render_pass.set_pipeline(&self.preview_pipeline);
            render_pass.set_bind_group(0, &self.camera_bind_group, &[]);
            render_pass.set_bind_group(1, &preview_model_bind_group, &[]);
            render_pass.set_bind_group(2, &self.light_bind_group, &[]);
            render_pass.set_bind_group(3, &material_bind_group, &[]);

            match resolved_material.domain {
                MaterialDomain::Landscape => {
                    render_pass.set_vertex_buffer(0, self.plane_mesh.vertex_buffer.slice(..));
                    render_pass.set_index_buffer(
                        self.plane_mesh.index_buffer.slice(..),
                        wgpu::IndexFormat::Uint32,
                    );
                    render_pass.draw_indexed(0..self.plane_mesh.index_count, 0, 0..1);
                }
                MaterialDomain::Surface => {
                    render_pass.set_vertex_buffer(0, self.cube_mesh.vertex_buffer.slice(..));
                    render_pass.set_index_buffer(
                        self.cube_mesh.index_buffer.slice(..),
                        wgpu::IndexFormat::Uint32,
                    );
                    render_pass.draw_indexed(0..self.cube_mesh.index_count, 0, 0..1);
                }
            }
        }

        self.queue.submit([encoder.finish()]);

        if let Some(texture_id) = self.material_preview_texture_id {
            self.egui_renderer.update_egui_texture_from_wgpu_texture(
                &self.device,
                &self.preview_target.view,
                wgpu::FilterMode::Linear,
                texture_id,
            );
        }

        Ok(self.material_preview_texture_id)
    }

    pub fn render(&mut self, scene: &Scene, egui_frame: Option<EguiFrame>) -> Result<()> {
        let viewport_rect = egui_frame.as_ref().and_then(|frame| frame.viewport_rect);

        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) => frame,

            wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                debug!("Surface texture is suboptimal; rendering this frame");
                frame
            }

            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                return Ok(());
            }

            wgpu::CurrentSurfaceTexture::Outdated => {
                self.reconfigure();
                return Ok(());
            }

            wgpu::CurrentSurfaceTexture::Lost => {
                self.recreate_surface()?;
                return Ok(());
            }

            wgpu::CurrentSurfaceTexture::Validation => {
                bail!("wgpu surface validation error");
            }
        };

        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Iron Engine Main Command Encoder"),
            });

        self.render_scene_pass(scene, viewport_rect, &view, &mut encoder)?;

        let mut command_buffers = Vec::new();

        if let Some(egui_frame) = egui_frame {
            command_buffers = self.render_egui_pass(egui_frame, &view, &mut encoder);
        }

        self.window.pre_present_notify();

        command_buffers.push(encoder.finish());
        self.queue.submit(command_buffers);

        frame.present();

        Ok(())
    }

    fn render_scene_pass(
        &mut self,
        scene: &Scene,
        viewport_rect: Option<ViewportRect>,
        view: &wgpu::TextureView,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<()> {
        let render_width = viewport_rect
            .map(|rect| rect.width)
            .unwrap_or(self.size.width)
            .max(1);

        let render_height = viewport_rect
            .map(|rect| rect.height)
            .unwrap_or(self.size.height)
            .max(1);

        let camera_uniform =
            CameraUniform::from_editor_camera(&self.editor_camera, render_width, render_height);

        self.queue
            .write_buffer(&self.camera_buffer, 0, bytemuck::bytes_of(&camera_uniform));

        let light_uniform = LightUniform::from_scene(scene);
        self.queue
            .write_buffer(&self.light_buffer, 0, bytemuck::bytes_of(&light_uniform));

        let mut prepared_draws = Vec::new();

        for (entity, mesh_renderer) in scene.mesh_renderers() {
            let Some(transform) = scene.transform(entity) else {
                continue;
            };

            let model_matrix = match mesh_renderer.primitive {
                MeshPrimitive::Cube { size } => {
                    transform.matrix() * Mat4::from_scale(Vec3::splat(size.max(0.01)))
                }
                MeshPrimitive::Plane { size } => {
                    transform.matrix() * Mat4::from_scale(Vec3::splat(size.max(0.01)))
                }
            };

            let model_uniform = ModelUniform::from_matrix(model_matrix);

            let model_buffer = self
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("Iron Engine Model Uniform Buffer"),
                    contents: bytemuck::bytes_of(&model_uniform),
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                });

            let model_bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Iron Engine Model Bind Group"),
                layout: &self.model_bind_group_layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: model_buffer.as_entire_binding(),
                }],
            });

            let resolved_material = self
                .resolve_entity_material(scene, entity)?
                .unwrap_or_else(default_resolved_material);

            let material_textures = self.load_material_textures(&resolved_material);

            let material_uniform = MaterialUniform::from_resolved(
                &resolved_material,
                material_textures.has_normal,
                material_textures.has_orm,
                material_textures.has_emissive,
            );

            let material_uniform_buffer =
                self.device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("Iron Engine Material Uniform Buffer"),
                        contents: bytemuck::bytes_of(&material_uniform),
                        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    });

            let material_bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Iron Engine Material Bind Group"),
                layout: &self.material_bind_group_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(material_textures.base.view()),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(material_textures.base.sampler()),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(
                            material_textures.normal.view(),
                        ),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::Sampler(
                            material_textures.normal.sampler(),
                        ),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: wgpu::BindingResource::TextureView(material_textures.orm.view()),
                    },
                    wgpu::BindGroupEntry {
                        binding: 5,
                        resource: wgpu::BindingResource::Sampler(material_textures.orm.sampler()),
                    },
                    wgpu::BindGroupEntry {
                        binding: 6,
                        resource: wgpu::BindingResource::TextureView(
                            material_textures.emissive.view(),
                        ),
                    },
                    wgpu::BindGroupEntry {
                        binding: 7,
                        resource: wgpu::BindingResource::Sampler(
                            material_textures.emissive.sampler(),
                        ),
                    },
                    wgpu::BindGroupEntry {
                        binding: 8,
                        resource: material_uniform_buffer.as_entire_binding(),
                    },
                ],
            });

            let mesh = match mesh_renderer.primitive {
                MeshPrimitive::Cube { .. } => PreparedMeshKind::Cube,
                MeshPrimitive::Plane { .. } => PreparedMeshKind::Plane,
            };

            prepared_draws.push(PreparedDraw {
                _model_buffer: model_buffer,
                model_bind_group,
                _material_uniform_buffer: material_uniform_buffer,
                _base_texture: material_textures.base,
                _normal_texture: material_textures.normal,
                _orm_texture: material_textures.orm,
                _emissive_texture: material_textures.emissive,
                material_bind_group,
                mesh,
            });
        }

        for (entity, landscape) in scene.landscapes() {
            let Some(transform) = scene.transform(entity) else {
                continue;
            };

            let model_uniform = ModelUniform::from_matrix(transform.matrix());

            let model_buffer = self
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("Iron Engine Landscape Model Uniform Buffer"),
                    contents: bytemuck::bytes_of(&model_uniform),
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                });

            let model_bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Iron Engine Landscape Model Bind Group"),
                layout: &self.model_bind_group_layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: model_buffer.as_entire_binding(),
                }],
            });

            let resolved_material = self
                .resolve_entity_material(scene, entity)?
                .unwrap_or_else(default_resolved_material);

            let material_textures = self.load_material_textures(&resolved_material);

            let material_uniform = MaterialUniform::from_resolved(
                &resolved_material,
                material_textures.has_normal,
                material_textures.has_orm,
                material_textures.has_emissive,
            );

            let material_uniform_buffer =
                self.device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("Iron Engine Landscape Material Uniform Buffer"),
                        contents: bytemuck::bytes_of(&material_uniform),
                        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    });

            let material_bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Iron Engine Landscape Material Bind Group"),
                layout: &self.material_bind_group_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(material_textures.base.view()),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(material_textures.base.sampler()),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(
                            material_textures.normal.view(),
                        ),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::Sampler(
                            material_textures.normal.sampler(),
                        ),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: wgpu::BindingResource::TextureView(material_textures.orm.view()),
                    },
                    wgpu::BindGroupEntry {
                        binding: 5,
                        resource: wgpu::BindingResource::Sampler(material_textures.orm.sampler()),
                    },
                    wgpu::BindGroupEntry {
                        binding: 6,
                        resource: wgpu::BindingResource::TextureView(
                            material_textures.emissive.view(),
                        ),
                    },
                    wgpu::BindGroupEntry {
                        binding: 7,
                        resource: wgpu::BindingResource::Sampler(
                            material_textures.emissive.sampler(),
                        ),
                    },
                    wgpu::BindGroupEntry {
                        binding: 8,
                        resource: material_uniform_buffer.as_entire_binding(),
                    },
                ],
            });

            let landscape_mesh = GpuMesh::from_mesh(
                &self.device,
                &Mesh::landscape(landscape),
                "Iron Engine Landscape Mesh",
            );

            prepared_draws.push(PreparedDraw {
                _model_buffer: model_buffer,
                model_bind_group,
                _material_uniform_buffer: material_uniform_buffer,
                _base_texture: material_textures.base,
                _normal_texture: material_textures.normal,
                _orm_texture: material_textures.orm,
                _emissive_texture: material_textures.emissive,
                material_bind_group,
                mesh: PreparedMeshKind::Landscape(landscape_mesh),
            });
        }

        let color_attachments = [Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(self.clear_color),
                store: wgpu::StoreOp::Store,
            },
        })];

        let depth_stencil_attachment = wgpu::RenderPassDepthStencilAttachment {
            view: self.depth_texture.view(),
            depth_ops: Some(wgpu::Operations {
                load: wgpu::LoadOp::Clear(1.0),
                store: wgpu::StoreOp::Store,
            }),
            stencil_ops: None,
        };

        let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Iron Engine Scene Render Pass"),
            color_attachments: &color_attachments,
            depth_stencil_attachment: Some(depth_stencil_attachment),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });

        render_pass.set_pipeline(&self.scene_pipeline);
        render_pass.set_bind_group(0, &self.camera_bind_group, &[]);
        render_pass.set_bind_group(2, &self.light_bind_group, &[]);

        for draw in &prepared_draws {
            render_pass.set_bind_group(1, &draw.model_bind_group, &[]);
            render_pass.set_bind_group(3, &draw.material_bind_group, &[]);

            match &draw.mesh {
                PreparedMeshKind::Cube => {
                    render_pass.set_vertex_buffer(0, self.cube_mesh.vertex_buffer.slice(..));
                    render_pass.set_index_buffer(
                        self.cube_mesh.index_buffer.slice(..),
                        wgpu::IndexFormat::Uint32,
                    );
                    render_pass.draw_indexed(0..self.cube_mesh.index_count, 0, 0..1);
                }

                PreparedMeshKind::Plane => {
                    render_pass.set_vertex_buffer(0, self.plane_mesh.vertex_buffer.slice(..));
                    render_pass.set_index_buffer(
                        self.plane_mesh.index_buffer.slice(..),
                        wgpu::IndexFormat::Uint32,
                    );
                    render_pass.draw_indexed(0..self.plane_mesh.index_count, 0, 0..1);
                }

                PreparedMeshKind::Landscape(mesh) => {
                    render_pass.set_vertex_buffer(0, mesh.vertex_buffer.slice(..));
                    render_pass.set_index_buffer(
                        mesh.index_buffer.slice(..),
                        wgpu::IndexFormat::Uint32,
                    );
                    render_pass.draw_indexed(0..mesh.index_count, 0, 0..1);
                }
            }
        }

        Ok(())
    }

    fn render_egui_pass(
        &mut self,
        egui_frame: EguiFrame,
        view: &wgpu::TextureView,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Vec<wgpu::CommandBuffer> {
        for (texture_id, image_delta) in &egui_frame.textures_delta.set {
            self.egui_renderer
                .update_texture(&self.device, &self.queue, *texture_id, image_delta);
        }

        let screen_descriptor = ScreenDescriptor {
            size_in_pixels: [self.size.width.max(1), self.size.height.max(1)],
            pixels_per_point: egui_frame.pixels_per_point,
        };

        let command_buffers = self.egui_renderer.update_buffers(
            &self.device,
            &self.queue,
            encoder,
            &egui_frame.paint_jobs,
            &screen_descriptor,
        );

        {
            let color_attachments = [Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })];

            let render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Iron Engine egui Render Pass"),
                color_attachments: &color_attachments,
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });

            let mut render_pass = render_pass.forget_lifetime();

            self.egui_renderer
                .render(&mut render_pass, &egui_frame.paint_jobs, &screen_descriptor);
        }

        for texture_id in &egui_frame.textures_delta.free {
            self.egui_renderer.free_texture(texture_id);
        }

        command_buffers
    }

    fn load_material_textures(&mut self, material: &ResolvedMaterial) -> MaterialTextures {
        let base = self.load_texture_for_material(
            &material.material_asset_path,
            material.base_color_texture.as_deref(),
            "base_color",
        );

        let (normal, has_normal) = self.load_optional_texture_for_material(
            &material.material_asset_path,
            material.normal_texture.as_deref(),
            "normal",
        );

        let (orm, has_orm) = self.load_optional_texture_for_material(
            &material.material_asset_path,
            material.orm_texture.as_deref(),
            "orm",
        );

        let (emissive, has_emissive) = self.load_optional_texture_for_material(
            &material.material_asset_path,
            material.emissive_texture.as_deref(),
            "emissive",
        );

        MaterialTextures {
            base,
            normal,
            orm,
            emissive,
            has_normal,
            has_orm,
            has_emissive,
        }
    }

    fn load_texture_for_material(
        &mut self,
        base_file: &Path,
        raw_path: Option<&str>,
        semantic: &str,
    ) -> Arc<Texture2D> {
        let Some(raw_path) = raw_path else {
            return Arc::clone(&self.default_texture);
        };

        let Some(path) = self.resolve_path_relative_to_file(base_file, raw_path) else {
            return Arc::clone(&self.default_texture);
        };

        if self.failed_texture_paths.contains(&path) {
            return Arc::clone(&self.default_texture);
        }

        match self.load_texture_cached(&path) {
            Ok(texture) => texture,
            Err(error) => {
                self.failed_texture_paths.insert(path.clone());

                warn!(
                    "Texture yüklenemedi, default texture kullanılacak [{}]: {} | {:#}",
                    semantic,
                    path.display(),
                    error
                );

                Arc::clone(&self.default_texture)
            }
        }
    }

    fn load_optional_texture_for_material(
        &mut self,
        base_file: &Path,
        raw_path: Option<&str>,
        semantic: &str,
    ) -> (Arc<Texture2D>, bool) {
        let Some(raw_path) = raw_path else {
            return (Arc::clone(&self.default_texture), false);
        };

        let Some(path) = self.resolve_path_relative_to_file(base_file, raw_path) else {
            return (Arc::clone(&self.default_texture), false);
        };

        if self.failed_texture_paths.contains(&path) {
            return (Arc::clone(&self.default_texture), false);
        }

        match self.load_texture_cached(&path) {
            Ok(texture) => (texture, true),
            Err(error) => {
                self.failed_texture_paths.insert(path.clone());

                warn!(
                    "Texture yüklenemedi, ilgili slot devre dışı bırakılacak [{}]: {} | {:#}",
                    semantic,
                    path.display(),
                    error
                );

                (Arc::clone(&self.default_texture), false)
            }
        }
    }

    fn resolve_entity_material(
        &self,
        scene: &Scene,
        entity: Entity,
    ) -> Result<Option<ResolvedMaterial>> {
        if let Some(mesh_renderer) = scene.mesh_renderer(entity) {
            if let Some(material_path) = mesh_renderer.material_asset_path.as_ref() {
                let material_path = self
                    .resolve_asset_reference_path(material_path)
                    .context("Failed to resolve mesh material path")?;

                return self.resolve_material_from_asset_path(&material_path).map(Some);
            }
        }

        if let Some(landscape) = scene.landscape(entity) {
            if let Some(material_path) = landscape.material_asset_path.as_ref() {
                let material_path = self
                    .resolve_asset_reference_path(material_path)
                    .context("Failed to resolve landscape material path")?;

                return self.resolve_material_from_asset_path(&material_path).map(Some);
            }
        }

        Ok(None)
    }

    fn resolve_material_from_asset_path(&self, material_path: &Path) -> Result<ResolvedMaterial> {
        if is_material_file(material_path) {
            let material = MaterialAsset::load_from_path(material_path)?;
            return Ok(ResolvedMaterial::from_material(material_path, &material).clamped());
        }

        if is_material_instance_file(material_path) {
            let instance = MaterialInstanceAsset::load_from_path(material_path)?;
            let parent_path = self
                .resolve_path_relative_to_file(material_path, &instance.parent_material)
                .context("Failed to resolve parent material path")?;

            let parent_material = MaterialAsset::load_from_path(&parent_path)?;
            let resolved = ResolvedMaterial::from_material(&parent_path, &parent_material)
                .apply_instance(&instance)
                .clamped();

            return Ok(resolved);
        }

        bail!(
            "Unsupported material file type: {}",
            material_path.display()
        )
    }

    fn resolve_asset_reference_path(&self, raw_path: &str) -> Option<PathBuf> {
        let path = PathBuf::from(raw_path);

        if path.is_absolute() {
            return Some(path);
        }

        if path.exists() {
            return Some(path);
        }

        if path.starts_with(&self.assets_root) {
            return Some(path);
        }

        Some(self.assets_root.join(path))
    }

    fn resolve_path_relative_to_file(&self, base_file: &Path, raw_path: &str) -> Option<PathBuf> {
        let raw = PathBuf::from(raw_path);

        if raw.is_absolute() {
            return Some(raw);
        }

        if raw.exists() {
            return Some(raw);
        }

        if raw.starts_with(&self.assets_root) {
            return Some(raw);
        }

        if let Some(parent) = base_file.parent() {
            let candidate = parent.join(&raw);
            if candidate.exists() {
                return Some(candidate);
            }
        }

        Some(self.assets_root.join(raw))
    }

    fn load_texture_cached(&mut self, texture_path: &Path) -> Result<Arc<Texture2D>> {
        if let Some(texture) = self.texture_cache.get(texture_path) {
            return Ok(Arc::clone(texture));
        }

        let texture = Arc::new(Texture2D::from_path(
            &self.device,
            &self.queue,
            texture_path,
            "Iron Engine Material Texture",
        )?);

        self.texture_cache
            .insert(texture_path.to_path_buf(), Arc::clone(&texture));

        Ok(texture)
    }

    fn reconfigure(&mut self) {
        if self.size.width == 0 || self.size.height == 0 {
            return;
        }

        self.config.width = self.size.width;
        self.config.height = self.size.height;

        self.surface.configure(&self.device, &self.config);

        self.depth_texture =
            DepthTexture::new(&self.device, self.size, "Iron Engine Main Depth Texture");

        let camera_uniform = CameraUniform::from_editor_camera(
            &self.editor_camera,
            self.size.width.max(1),
            self.size.height.max(1),
        );

        self.queue
            .write_buffer(&self.camera_buffer, 0, bytemuck::bytes_of(&camera_uniform));
    }

    fn recreate_surface(&mut self) -> Result<()> {
        self.surface = self
            .instance
            .create_surface(Arc::clone(&self.window))
            .context("Failed to recreate lost wgpu surface")?;

        if !self.adapter.is_surface_supported(&self.surface) {
            bail!("Current GPU adapter no longer supports recreated surface");
        }

        self.reconfigure();
        Ok(())
    }
}

fn default_resolved_material() -> ResolvedMaterial {
    ResolvedMaterial {
        material_asset_path: PathBuf::new(),
        domain: MaterialDomain::Surface,
        shading_model: ShadingModel::Lit,
        two_sided: false,
        base_color_texture: None,
        normal_texture: None,
        orm_texture: None,
        emissive_texture: None,
        base_color_tint: ColorParam::WHITE,
        emissive_color: ColorParam::BLACK,
        roughness: 0.5,
        metallic: 0.0,
        normal_strength: 1.0,
        uv_scale: Vec2Param::ONE,
    }
}

fn color_from_array(color: [f64; 4]) -> wgpu::Color {
    wgpu::Color {
        r: color[0],
        g: color[1],
        b: color[2],
        a: color[3],
    }
}

fn create_mesh_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    pipeline_layout: &wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
    label: &str,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(pipeline_layout),

        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[Vertex::layout()],
        },

        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: Some(wgpu::Face::Back),
            unclipped_depth: false,
            polygon_mode: wgpu::PolygonMode::Fill,
            conservative: false,
        },

        depth_stencil: Some(wgpu::DepthStencilState {
            format: DepthTexture::FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Less),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),

        multisample: wgpu::MultisampleState::default(),

        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::REPLACE),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),

        multiview_mask: None,
        cache: None,
    })
}
