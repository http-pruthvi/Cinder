use glam::{camera::rh::proj::directx::orthographic, Mat4, Vec2};

/// A 2D camera. World units are pixels at zoom 1, +Y is up.
#[derive(Clone, Copy, Debug)]
pub struct Camera2d {
    pub position: Vec2,
    pub zoom: f32,
}

impl Default for Camera2d {
    fn default() -> Self {
        Self { position: Vec2::ZERO, zoom: 1.0 }
    }
}

impl Camera2d {
    /// Converts a window position (pixels, +Y down) to world space.
    pub fn screen_to_world(&self, screen: Vec2, viewport: Vec2) -> Vec2 {
        let offset = screen - viewport / 2.0;
        self.position + Vec2::new(offset.x, -offset.y) / self.zoom
    }

    /// The inverse of `screen_to_world`.
    pub fn world_to_screen(&self, world: Vec2, viewport: Vec2) -> Vec2 {
        let offset = (world - self.position) * self.zoom;
        viewport / 2.0 + Vec2::new(offset.x, -offset.y)
    }

    /// Matrix that maps world space to clip space for a viewport of this size.
    pub fn view_projection(&self, viewport: Vec2) -> Mat4 {
        let half = viewport / (2.0 * self.zoom);
        // "directx" means depth 0..1 with +Y up, which is what wgpu expects.
        orthographic(
            self.position.x - half.x,
            self.position.x + half.x,
            self.position.y - half.y,
            self.position.y + half.y,
            -1.0,
            1.0,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{vec2, vec3};

    #[test]
    fn world_to_screen_undoes_screen_to_world() {
        let camera = Camera2d { position: vec2(100.0, 50.0), zoom: 2.0 };
        let viewport = vec2(800.0, 600.0);
        let screen = vec2(10.0, 20.0);
        let back = camera.world_to_screen(camera.screen_to_world(screen, viewport), viewport);
        assert!((back - screen).length() < 1e-4);
    }

    #[test]
    fn camera_position_is_screen_centre_and_zoom_magnifies() {
        let camera = Camera2d { position: vec2(100.0, 50.0), zoom: 2.0 };
        let matrix = camera.view_projection(vec2(800.0, 600.0));
        let centre = matrix.project_point3(vec3(100.0, 50.0, 0.0));
        assert!(centre.truncate().length() < 1e-5);
        // At zoom 2 the right edge is 200 world units from the centre.
        let edge = matrix.project_point3(vec3(300.0, 50.0, 0.0));
        assert!((edge.x - 1.0).abs() < 1e-5);
    }
}
