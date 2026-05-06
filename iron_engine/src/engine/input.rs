use std::collections::HashSet;

use winit::{
    event::{DeviceEvent, ElementState, MouseButton, WindowEvent},
    keyboard::{KeyCode, PhysicalKey},
};

#[derive(Debug, Default, Clone)]
pub struct InputState {
    pressed_keys: HashSet<KeyCode>,
    just_pressed_keys: HashSet<KeyCode>,
    just_released_keys: HashSet<KeyCode>,

    pressed_mouse_buttons: HashSet<MouseButton>,
    just_pressed_mouse_buttons: HashSet<MouseButton>,
    just_released_mouse_buttons: HashSet<MouseButton>,

    cursor_position: Option<(f64, f64)>,

    cursor_mouse_delta: (f64, f64),
    raw_mouse_delta: (f64, f64),
}

impl InputState {
    pub fn handle_window_event(&mut self, event: &WindowEvent) {
        match event {
            WindowEvent::KeyboardInput { event, .. } => {
                let PhysicalKey::Code(key_code) = event.physical_key else {
                    return;
                };

                match event.state {
                    ElementState::Pressed => {
                        if self.pressed_keys.insert(key_code) {
                            self.just_pressed_keys.insert(key_code);
                        }
                    }
                    ElementState::Released => {
                        if self.pressed_keys.remove(&key_code) {
                            self.just_released_keys.insert(key_code);
                        }
                    }
                }
            }

            WindowEvent::MouseInput { state, button, .. } => match state {
                ElementState::Pressed => {
                    if self.pressed_mouse_buttons.insert(*button) {
                        self.just_pressed_mouse_buttons.insert(*button);
                    }
                }
                ElementState::Released => {
                    if self.pressed_mouse_buttons.remove(button) {
                        self.just_released_mouse_buttons.insert(*button);
                    }
                }
            },

            WindowEvent::CursorMoved { position, .. } => {
                let new_position = (position.x, position.y);

                if let Some(previous_position) = self.cursor_position {
                    self.cursor_mouse_delta.0 += new_position.0 - previous_position.0;
                    self.cursor_mouse_delta.1 += new_position.1 - previous_position.1;
                }

                self.cursor_position = Some(new_position);
            }

            _ => {}
        }
    }

    pub fn handle_device_event(&mut self, event: &DeviceEvent) {
        if let DeviceEvent::MouseMotion { delta } = event {
            self.raw_mouse_delta.0 += delta.0;
            self.raw_mouse_delta.1 += delta.1;
        }
    }

    pub fn end_frame(&mut self) {
        self.just_pressed_keys.clear();
        self.just_released_keys.clear();
        self.just_pressed_mouse_buttons.clear();
        self.just_released_mouse_buttons.clear();

        self.cursor_mouse_delta = (0.0, 0.0);
        self.raw_mouse_delta = (0.0, 0.0);
    }

    pub fn is_key_down(&self, key: KeyCode) -> bool {
        self.pressed_keys.contains(&key)
    }

    pub fn was_key_pressed(&self, key: KeyCode) -> bool {
        self.just_pressed_keys.contains(&key)
    }

    pub fn was_key_released(&self, key: KeyCode) -> bool {
        self.just_released_keys.contains(&key)
    }

    pub fn is_mouse_button_down(&self, button: MouseButton) -> bool {
        self.pressed_mouse_buttons.contains(&button)
    }

    pub fn was_mouse_button_pressed(&self, button: MouseButton) -> bool {
        self.just_pressed_mouse_buttons.contains(&button)
    }

    pub fn was_mouse_button_released(&self, button: MouseButton) -> bool {
        self.just_released_mouse_buttons.contains(&button)
    }

    pub fn cursor_position(&self) -> Option<(f64, f64)> {
        self.cursor_position
    }

    pub fn mouse_delta(&self) -> (f64, f64) {
        if self.raw_mouse_delta.0 != 0.0 || self.raw_mouse_delta.1 != 0.0 {
            self.raw_mouse_delta
        } else {
            self.cursor_mouse_delta
        }
    }
}