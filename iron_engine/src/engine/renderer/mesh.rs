use std::mem;

use wgpu::util::DeviceExt;

use crate::engine::scene::LandscapeComponent;

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
}

impl Vertex {
    pub fn new(position: [f32; 3], normal: [f32; 3], uv: [f32; 2]) -> Self {
        Self {
            position,
            normal,
            uv,
        }
    }

    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        const ATTRIBUTES: [wgpu::VertexAttribute; 3] = [
            wgpu::VertexAttribute {
                offset: 0,
                shader_location: 0,
                format: wgpu::VertexFormat::Float32x3,
            },
            wgpu::VertexAttribute {
                offset: mem::size_of::<[f32; 3]>() as u64,
                shader_location: 1,
                format: wgpu::VertexFormat::Float32x3,
            },
            wgpu::VertexAttribute {
                offset: mem::size_of::<[f32; 6]>() as u64,
                shader_location: 2,
                format: wgpu::VertexFormat::Float32x2,
            },
        ];

        wgpu::VertexBufferLayout {
            array_stride: mem::size_of::<Vertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &ATTRIBUTES,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

impl Mesh {
    pub fn cube(size: f32) -> Self {
        let h = size * 0.5;

        let vertices = vec![
            // +X
            Vertex::new([h, -h, -h], [1.0, 0.0, 0.0], [0.0, 1.0]),
            Vertex::new([h, -h, h], [1.0, 0.0, 0.0], [1.0, 1.0]),
            Vertex::new([h, h, h], [1.0, 0.0, 0.0], [1.0, 0.0]),
            Vertex::new([h, h, -h], [1.0, 0.0, 0.0], [0.0, 0.0]),
            // -X
            Vertex::new([-h, -h, h], [-1.0, 0.0, 0.0], [0.0, 1.0]),
            Vertex::new([-h, -h, -h], [-1.0, 0.0, 0.0], [1.0, 1.0]),
            Vertex::new([-h, h, -h], [-1.0, 0.0, 0.0], [1.0, 0.0]),
            Vertex::new([-h, h, h], [-1.0, 0.0, 0.0], [0.0, 0.0]),
            // +Y
            Vertex::new([-h, h, -h], [0.0, 1.0, 0.0], [0.0, 1.0]),
            Vertex::new([h, h, -h], [0.0, 1.0, 0.0], [1.0, 1.0]),
            Vertex::new([h, h, h], [0.0, 1.0, 0.0], [1.0, 0.0]),
            Vertex::new([-h, h, h], [0.0, 1.0, 0.0], [0.0, 0.0]),
            // -Y
            Vertex::new([-h, -h, h], [0.0, -1.0, 0.0], [0.0, 1.0]),
            Vertex::new([h, -h, h], [0.0, -1.0, 0.0], [1.0, 1.0]),
            Vertex::new([h, -h, -h], [0.0, -1.0, 0.0], [1.0, 0.0]),
            Vertex::new([-h, -h, -h], [0.0, -1.0, 0.0], [0.0, 0.0]),
            // +Z
            Vertex::new([-h, -h, h], [0.0, 0.0, 1.0], [0.0, 1.0]),
            Vertex::new([-h, h, h], [0.0, 0.0, 1.0], [0.0, 0.0]),
            Vertex::new([h, h, h], [0.0, 0.0, 1.0], [1.0, 0.0]),
            Vertex::new([h, -h, h], [0.0, 0.0, 1.0], [1.0, 1.0]),
            // -Z
            Vertex::new([h, -h, -h], [0.0, 0.0, -1.0], [0.0, 1.0]),
            Vertex::new([h, h, -h], [0.0, 0.0, -1.0], [0.0, 0.0]),
            Vertex::new([-h, h, -h], [0.0, 0.0, -1.0], [1.0, 0.0]),
            Vertex::new([-h, -h, -h], [0.0, 0.0, -1.0], [1.0, 1.0]),
        ];

        let indices = vec![
            0, 2, 1, 0, 3, 2,       // +X
            4, 6, 5, 4, 7, 6,       // -X
            8, 10, 9, 8, 11, 10,    // +Y
            12, 14, 13, 12, 15, 14, // -Y
            16, 18, 17, 16, 19, 18, // +Z
            20, 22, 21, 20, 23, 22, // -Z
        ];

        Self { vertices, indices }
    }

    pub fn plane(size: f32) -> Self {
        let h = size * 0.5;

        let vertices = vec![
            Vertex::new([-h, 0.0, -h], [0.0, 1.0, 0.0], [0.0, 1.0]),
            Vertex::new([h, 0.0, -h], [0.0, 1.0, 0.0], [1.0, 1.0]),
            Vertex::new([-h, 0.0, h], [0.0, 1.0, 0.0], [0.0, 0.0]),
            Vertex::new([h, 0.0, h], [0.0, 1.0, 0.0], [1.0, 0.0]),
        ];

        let indices = vec![0, 2, 1, 1, 2, 3];

        Self { vertices, indices }
    }

    pub fn landscape(landscape: &LandscapeComponent) -> Self {
        let resolution_x = landscape.resolution_x.max(2);
        let resolution_z = landscape.resolution_z.max(2);

        let mut vertices = Vec::with_capacity((resolution_x * resolution_z) as usize);
        let mut indices =
            Vec::with_capacity(((resolution_x - 1) * (resolution_z - 1) * 6) as usize);

        for z in 0..resolution_z {
            for x in 0..resolution_x {
                let position = landscape.world_position_of(x, z);
                let normal = landscape_vertex_normal(landscape, x, z);

                let u = if resolution_x <= 1 {
                    0.0
                } else {
                    x as f32 / (resolution_x - 1) as f32
                };

                let v = if resolution_z <= 1 {
                    0.0
                } else {
                    z as f32 / (resolution_z - 1) as f32
                };

                vertices.push(Vertex::new(
                    [position.x, position.y, position.z],
                    [normal.x, normal.y, normal.z],
                    [u, 1.0 - v],
                ));
            }
        }

        for z in 0..(resolution_z - 1) {
            for x in 0..(resolution_x - 1) {
                let i0 = z * resolution_x + x;
                let i1 = z * resolution_x + (x + 1);
                let i2 = (z + 1) * resolution_x + x;
                let i3 = (z + 1) * resolution_x + (x + 1);

                indices.push(i0);
                indices.push(i2);
                indices.push(i1);

                indices.push(i1);
                indices.push(i2);
                indices.push(i3);
            }
        }

        Self { vertices, indices }
    }
}

#[derive(Debug)]
pub struct GpuMesh {
    pub vertex_buffer: wgpu::Buffer,
    pub index_buffer: wgpu::Buffer,
    pub index_count: u32,
}

impl GpuMesh {
    pub fn from_mesh(device: &wgpu::Device, mesh: &Mesh, label: &str) -> Self {
        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(&format!("{label} Vertex Buffer")),
            contents: bytemuck::cast_slice(&mesh.vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });

        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(&format!("{label} Index Buffer")),
            contents: bytemuck::cast_slice(&mesh.indices),
            usage: wgpu::BufferUsages::INDEX,
        });

        Self {
            vertex_buffer,
            index_buffer,
            index_count: mesh.indices.len() as u32,
        }
    }
}

fn landscape_vertex_normal(landscape: &LandscapeComponent, x: u32, z: u32) -> glam::Vec3 {
    let left_x = x.saturating_sub(1);
    let right_x = (x + 1).min(landscape.resolution_x.saturating_sub(1));
    let down_z = z.saturating_sub(1);
    let up_z = (z + 1).min(landscape.resolution_z.saturating_sub(1));

    let left = landscape.world_position_of(left_x, z);
    let right = landscape.world_position_of(right_x, z);
    let down = landscape.world_position_of(x, down_z);
    let up = landscape.world_position_of(x, up_z);

    let tangent_x = right - left;
    let tangent_z = up - down;

    let normal = tangent_z.cross(tangent_x);

    if normal.length_squared() <= f32::EPSILON {
        glam::Vec3::Y
    } else {
        normal.normalize()
    }
}