//! Batched sprite renderer: neighbouring sprites that share a texture
//! are drawn with a single instanced draw call.

use std::ops::Range;

use bytemuck::{Pod, Zeroable};
use glam::Vec2;

use crate::{Assets, Camera2d, TextureId};

#[derive(Clone, Copy, Debug)]
pub struct Sprite {
    pub texture: TextureId,
    /// Centre of the sprite in world units.
    pub position: Vec2,
    pub size: Vec2,
    /// Radians, anticlockwise.
    pub rotation: f32,
    /// Multiplied with the texture, linear RGBA.
    pub color: [f32; 4],
    /// The part of the texture to show: x, y, width, height, each from 0 to 1.
    pub uv: [f32; 4],
}

impl Sprite {
    pub fn new(texture: TextureId, position: Vec2, size: Vec2) -> Self {
        Self { texture, position, size, rotation: 0.0, color: [1.0; 4], uv: [0.0, 0.0, 1.0, 1.0] }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Instance {
    position: [f32; 2],
    size: [f32; 2],
    rotation: f32,
    color: [f32; 4],
    uv: [f32; 4],
}

/// Collects one frame's sprites. Draw order is the order of `draw` calls.
#[derive(Default)]
pub struct SpriteBatch {
    pub camera: Camera2d,
    instances: Vec<Instance>,
    batches: Vec<(TextureId, Range<u32>)>,
}

impl SpriteBatch {
    pub fn draw(&mut self, sprite: Sprite) {
        let index = self.instances.len() as u32;
        self.instances.push(Instance {
            position: sprite.position.into(),
            size: sprite.size.into(),
            rotation: sprite.rotation,
            color: sprite.color,
            uv: sprite.uv,
        });
        match self.batches.last_mut() {
            Some((texture, range)) if *texture == sprite.texture => range.end += 1,
            _ => self.batches.push((sprite.texture, index..index + 1)),
        }
    }

    pub fn sprite_count(&self) -> usize {
        self.instances.len()
    }

    pub fn draw_calls(&self) -> usize {
        self.batches.len()
    }

    pub(crate) fn clear(&mut self) {
        self.instances.clear();
        self.batches.clear();
    }
}

pub(crate) struct SpriteRenderer {
    pipeline: wgpu::RenderPipeline,
    camera_buffer: wgpu::Buffer,
    camera_group: wgpu::BindGroup,
    instances: wgpu::Buffer,
    capacity: usize,
}

impl SpriteRenderer {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat, assets: &Assets) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("sprite.wgsl"));
        let camera_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("camera"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let camera_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("camera"),
            size: 64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let camera_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("camera"),
            layout: &camera_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: camera_buffer.as_entire_binding() }],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sprite"),
            bind_group_layouts: &[Some(&camera_layout), Some(&assets.layout)],
            immediate_size: 0,
        });
        let attributes =
            wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32, 3 => Float32x4, 4 => Float32x4];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sprite"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<Instance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &attributes,
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let capacity = 1024;
        let instances = Self::instance_buffer(device, capacity);
        Self { pipeline, camera_buffer, camera_group, instances, capacity }
    }

    fn instance_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sprite instances"),
            size: (capacity * size_of::<Instance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    /// Uploads this frame's data. Call before starting the render pass.
    pub fn prepare(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, batch: &SpriteBatch, viewport: Vec2) {
        let matrix = batch.camera.view_projection(viewport);
        queue.write_buffer(&self.camera_buffer, 0, bytemuck::cast_slice(&matrix.to_cols_array()));
        if batch.instances.len() > self.capacity {
            self.capacity = batch.instances.len().next_power_of_two();
            self.instances = Self::instance_buffer(device, self.capacity);
        }
        queue.write_buffer(&self.instances, 0, bytemuck::cast_slice(&batch.instances));
    }

    pub fn render(&self, pass: &mut wgpu::RenderPass, batch: &SpriteBatch, assets: &Assets) {
        if batch.instances.is_empty() {
            return;
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.camera_group, &[]);
        pass.set_vertex_buffer(0, self.instances.slice(..));
        for (texture, range) in &batch.batches {
            pass.set_bind_group(1, assets.bind_group(*texture), &[]);
            pass.draw(0..6, range.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbouring_sprites_with_one_texture_share_a_draw_call() {
        let mut batch = SpriteBatch::default();
        for texture in [0, 0, 1, 1, 0] {
            batch.draw(Sprite::new(TextureId(texture), Vec2::ZERO, Vec2::ONE));
        }
        assert_eq!(batch.sprite_count(), 5);
        assert_eq!(batch.draw_calls(), 3);
    }
}
