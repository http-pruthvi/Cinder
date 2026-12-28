//! Handles around the selected entity: move along X or Y, rotate and resize.

use cinder::{vec2, Sprite, SpriteBatch, TextureId, Transform, Vec2};

/// Sizes in screen pixels, so handles look the same at any zoom.
const ARROW: f32 = 90.0;
const KNOB: f32 = 14.0;
const ROTATE_GAP: f32 = 40.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Handle {
    MoveX,
    MoveY,
    Rotate,
    Resize,
}

fn positions(t: &Transform, zoom: f32) -> [(Handle, Vec2); 4] {
    let turn = Vec2::from_angle(t.rotation);
    let half = t.size / 2.0;
    [
        (Handle::MoveX, t.position + vec2(ARROW / zoom, 0.0)),
        (Handle::MoveY, t.position + vec2(0.0, ARROW / zoom)),
        (Handle::Rotate, t.position + turn.rotate(vec2(0.0, -half.y - ROTATE_GAP / zoom))),
        (Handle::Resize, t.position + turn.rotate(half)),
    ]
}

/// The handle under `point`, if any.
pub fn hit(t: &Transform, zoom: f32, point: Vec2) -> Option<Handle> {
    positions(t, zoom)
        .into_iter()
        .find(|(_, at)| (point - *at).abs().max_element() <= KNOB / zoom)
        .map(|(handle, _)| handle)
}

/// Applies a drag. `start` is the transform and pointer position when it began.
pub fn drag(handle: Handle, start: (Transform, Vec2), pointer: Vec2) -> Transform {
    let (mut t, from) = start;
    match handle {
        Handle::MoveX => t.position.x += pointer.x - from.x,
        Handle::MoveY => t.position.y += pointer.y - from.y,
        Handle::Rotate => t.rotation += (from - t.position).angle_to(pointer - t.position),
        Handle::Resize => {
            let back = Vec2::from_angle(-t.rotation);
            let change = back.rotate(pointer - from) * 2.0;
            t.size = (t.size + change).max(Vec2::splat(4.0));
        }
    }
    t
}

pub fn draw(batch: &mut SpriteBatch, white: TextureId, t: &Transform, zoom: f32) {
    let px = 1.0 / zoom;
    let mut bar = |centre: Vec2, size: Vec2, color: [f32; 4]| {
        batch.draw(Sprite { color, ..Sprite::new(white, centre, size) });
    };
    let red = [0.8, 0.05, 0.05, 1.0];
    let green = [0.05, 0.6, 0.1, 1.0];
    bar(t.position + vec2(ARROW * px / 2.0, 0.0), vec2(ARROW * px, 3.0 * px), red);
    bar(t.position + vec2(0.0, ARROW * px / 2.0), vec2(3.0 * px, ARROW * px), green);
    for (handle, at) in positions(t, zoom) {
        let color = match handle {
            Handle::MoveX => red,
            Handle::MoveY => green,
            Handle::Rotate => [0.1, 0.3, 0.9, 1.0],
            Handle::Resize => [0.9, 0.7, 0.05, 1.0],
        };
        bar(at, Vec2::splat(KNOB * px), color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square() -> Transform {
        Transform { position: Vec2::ZERO, size: vec2(64.0, 64.0), rotation: 0.0 }
    }

    #[test]
    fn move_handle_changes_one_axis_only() {
        let t = drag(Handle::MoveX, (square(), vec2(90.0, 0.0)), vec2(100.0, 50.0));
        assert_eq!(t.position, vec2(10.0, 0.0));
    }

    #[test]
    fn rotate_follows_the_pointer_angle() {
        let t = drag(Handle::Rotate, (square(), vec2(0.0, -72.0)), vec2(72.0, 0.0));
        assert!((t.rotation - std::f32::consts::FRAC_PI_2).abs() < 1e-5);
    }

    #[test]
    fn resize_grows_from_the_centre_and_stays_positive() {
        let grown = drag(Handle::Resize, (square(), vec2(32.0, 32.0)), vec2(42.0, 37.0));
        assert_eq!(grown.size, vec2(84.0, 74.0));
        let tiny = drag(Handle::Resize, (square(), vec2(32.0, 32.0)), vec2(-500.0, -500.0));
        assert_eq!(tiny.size, vec2(4.0, 4.0));
    }
}
