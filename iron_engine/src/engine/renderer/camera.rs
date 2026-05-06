use glam::{Mat4, Vec2, Vec3};
use winit::{
    dpi::PhysicalSize,
    event::MouseButton,
    keyboard::KeyCode,
};

use crate::engine::input::InputState;

#[derive(Debug, Clone, Copy)]
pub struct PerspectiveCamera {
    pub position: Vec3,
    pub target: Vec3,
    pub up: Vec3,

    pub aspect_ratio: f32,
    pub fov_y_radians: f32,
    pub z_near: f32,
    pub z_far: f32,
}

impl PerspectiveCamera {
    pub fn from_viewport_size(size: PhysicalSize<u32>) -> Self {
        Self::from_dimensions(size.width, size.height)
    }

    pub fn from_dimensions(width: u32, height: u32) -> Self {
        let width = width.max(1) as f32;
        let height = height.max(1) as f32;

        Self {
            position: Vec3::new(2.4, 1.8, 4.0),
            target: Vec3::ZERO,
            up: Vec3::Y,
            aspect_ratio: width / height,
            fov_y_radians: 60.0_f32.to_radians(),
            z_near: 0.1,
            z_far: 1000.0,
        }
    }

    pub fn view_matrix(&self) -> Mat4 {
        Mat4::look_at_rh(self.position, self.target, self.up)
    }

    pub fn projection_matrix(&self) -> Mat4 {
        Mat4::perspective_rh(
            self.fov_y_radians,
            self.aspect_ratio,
            self.z_near,
            self.z_far,
        )
    }

    pub fn view_projection_matrix(&self) -> Mat4 {
        self.projection_matrix() * self.view_matrix()
    }
}

impl Default for PerspectiveCamera {
    fn default() -> Self {
        Self::from_dimensions(1280, 720)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct EditorRay {
    pub origin: Vec3,
    pub direction: Vec3,
}

#[derive(Debug, Clone, Copy)]
pub struct EditorCamera {
    pub position: Vec3,
    pub yaw_radians: f32,
    pub pitch_radians: f32,

    pub move_speed: f32,
    pub mouse_sensitivity: f32,

    pub fov_y_radians: f32,
    pub z_near: f32,
    pub z_far: f32,
}

impl EditorCamera {
    pub fn new() -> Self {
        Self {
            position: Vec3::new(2.4, 1.8, 4.0),
            yaw_radians: 210.0_f32.to_radians(),
            pitch_radians: -20.0_f32.to_radians(),

            move_speed: 4.0,
            mouse_sensitivity: 0.003,

            fov_y_radians: 60.0_f32.to_radians(),
            z_near: 0.1,
            z_far: 1000.0,
        }
    }

    pub fn update_from_input(
        &mut self,
        input: &InputState,
        delta_seconds: f32,
        camera_control_active: bool,
    ) {
        if !camera_control_active || !input.is_mouse_button_down(MouseButton::Right) {
            return;
        }

        let (mouse_dx, mouse_dy) = input.mouse_delta();

        self.yaw_radians -= mouse_dx as f32 * self.mouse_sensitivity;
        self.pitch_radians -= mouse_dy as f32 * self.mouse_sensitivity;

        let max_pitch = 89.0_f32.to_radians();
        self.pitch_radians = self.pitch_radians.clamp(-max_pitch, max_pitch);

        let forward = self.forward();
        let right = self.right();

        let mut movement = Vec3::ZERO;

        if input.is_key_down(KeyCode::KeyW) {
            movement += forward;
        }

        if input.is_key_down(KeyCode::KeyS) {
            movement -= forward;
        }

        if input.is_key_down(KeyCode::KeyD) {
            movement += right;
        }

        if input.is_key_down(KeyCode::KeyA) {
            movement -= right;
        }

        if input.is_key_down(KeyCode::Space) {
            movement += Vec3::Y;
        }

        if input.is_key_down(KeyCode::ShiftLeft) || input.is_key_down(KeyCode::ShiftRight) {
            movement -= Vec3::Y;
        }

        if movement.length_squared() > 0.0 {
            self.position += movement.normalize() * self.move_speed * delta_seconds;
        }
    }

    pub fn view_matrix(&self) -> Mat4 {
        Mat4::look_to_rh(self.position, self.forward(), Vec3::Y)
    }

    pub fn projection_matrix(&self, width: u32, height: u32) -> Mat4 {
        let width = width.max(1) as f32;
        let height = height.max(1) as f32;

        Mat4::perspective_rh(
            self.fov_y_radians,
            width / height,
            self.z_near,
            self.z_far,
        )
    }

    pub fn view_projection_matrix(&self, width: u32, height: u32) -> Mat4 {
        self.projection_matrix(width, height) * self.view_matrix()
    }

    pub fn forward(&self) -> Vec3 {
        let (sin_yaw, cos_yaw) = self.yaw_radians.sin_cos();
        let (sin_pitch, cos_pitch) = self.pitch_radians.sin_cos();

        Vec3::new(cos_pitch * sin_yaw, sin_pitch, cos_pitch * cos_yaw).normalize()
    }

    pub fn right(&self) -> Vec3 {
        self.forward().cross(Vec3::Y).normalize()
    }

    pub fn look_at(&mut self, target: Vec3) {
        let dir = (target - self.position).normalize_or_zero();
        if dir.length_squared() <= f32::EPSILON {
            return;
        }

        self.pitch_radians = dir.y.asin();
        self.yaw_radians = dir.x.atan2(dir.z);
    }

    pub fn focus_on(&mut self, target: Vec3, radius: f32) {
        let forward = self.forward();
        let distance = (radius * 3.0).max(3.0);

        self.position = target - forward * distance + Vec3::Y * (radius * 0.25);
        self.look_at(target);
    }

    pub fn ray_from_viewport_pixels(
        &self,
        cursor_x: f64,
        cursor_y: f64,
        viewport_x: u32,
        viewport_y: u32,
        viewport_width: u32,
        viewport_height: u32,
    ) -> Option<EditorRay> {
        if viewport_width == 0 || viewport_height == 0 {
            return None;
        }

        let local_x = cursor_x - viewport_x as f64;
        let local_y = cursor_y - viewport_y as f64;

        if local_x < 0.0
            || local_y < 0.0
            || local_x > viewport_width as f64
            || local_y > viewport_height as f64
        {
            return None;
        }

        let ndc_x = (local_x / viewport_width as f64) * 2.0 - 1.0;
        let ndc_y = 1.0 - (local_y / viewport_height as f64) * 2.0;

        let aspect = viewport_width as f32 / viewport_height as f32;
        let tan_half_fov = (self.fov_y_radians * 0.5).tan();

        let ray_dir = (self.right() * (ndc_x as f32 * aspect * tan_half_fov)
            + Vec3::Y * (ndc_y as f32 * tan_half_fov)
            + self.forward())
        .normalize();

        Some(EditorRay {
            origin: self.position,
            direction: ray_dir,
        })
    }

    pub fn project_world_to_viewport_pixels(
        &self,
        world_position: Vec3,
        viewport_x: u32,
        viewport_y: u32,
        viewport_width: u32,
        viewport_height: u32,
    ) -> Option<Vec2> {
        if viewport_width == 0 || viewport_height == 0 {
            return None;
        }

        let clip =
            self.view_projection_matrix(viewport_width, viewport_height) * world_position.extend(1.0);

        if clip.w <= 0.0 {
            return None;
        }

        let ndc = clip.truncate() / clip.w;

        if !ndc.is_finite() {
            return None;
        }

        let x = viewport_x as f32 + (ndc.x * 0.5 + 0.5) * viewport_width as f32;
        let y = viewport_y as f32 + (-ndc.y * 0.5 + 0.5) * viewport_height as f32;

        Some(Vec2::new(x, y))
    }
}

impl Default for EditorCamera {
    fn default() -> Self {
        Self::new()
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct CameraUniform {
    pub view_projection: [[f32; 4]; 4],
    pub camera_position: [f32; 4],
}

impl CameraUniform {
    pub fn from_camera(camera: &PerspectiveCamera) -> Self {
        Self {
            view_projection: camera.view_projection_matrix().to_cols_array_2d(),
            camera_position: [
                camera.position.x,
                camera.position.y,
                camera.position.z,
                1.0,
            ],
        }
    }

    pub fn from_viewport_size(size: PhysicalSize<u32>) -> Self {
        let camera = PerspectiveCamera::from_viewport_size(size);
        Self::from_camera(&camera)
    }

    pub fn from_dimensions(width: u32, height: u32) -> Self {
        let camera = PerspectiveCamera::from_dimensions(width, height);
        Self::from_camera(&camera)
    }

    pub fn from_editor_camera(camera: &EditorCamera, width: u32, height: u32) -> Self {
        Self {
            view_projection: camera.view_projection_matrix(width, height).to_cols_array_2d(),
            camera_position: [
                camera.position.x,
                camera.position.y,
                camera.position.z,
                1.0,
            ],
        }
    }
}