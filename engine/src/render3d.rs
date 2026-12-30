//! Draws lit 3D meshes with a depth buffer. Objects that share a mesh are drawn instanced.

use std::{collections::HashMap, ops::Range, path::Path};

use bytemuck::{Pod, Zeroable};
use glam::{
    camera::rh::{proj::directx::perspective, view::look_at_mat4},
    Mat4, Vec2, Vec3,
};
use wgpu::util::DeviceExt;

use crate::MeshData;

const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MeshId(usize);

/// A camera that orbits a target point.
#[derive(Clone, Copy, Debug)]
pub struct Camera3d {
    pub target: Vec3,
    pub distance: f32,
    /// Radians around the vertical axis.
    pub yaw: f32,
    /// Radians above the horizon.
    pub pitch: f32,
}

impl Default for Camera3d {
    fn default() -> Self {
        Self { target: Vec3::ZERO, distance: 8.0, yaw: 0.6, pitch: 0.5 }
    }
}

impl Camera3d {
    pub fn eye(&self) -> Vec3 {
        // Stop short of straight up, where "up" is undefined.
        let pitch = self.pitch.clamp(-1.5, 1.5);
        let direction = Vec3::new(self.yaw.sin() * pitch.cos(), pitch.sin(), self.yaw.cos() * pitch.cos());
        self.target + direction * self.distance
    }

    /// The ray from the eye through a window position (pixels, +Y down).
    pub fn ray(&self, screen: Vec2, viewport: Vec2) -> (Vec3, Vec3) {
        let ndc = screen / viewport * Vec2::new(2.0, -2.0) + Vec2::new(-1.0, 1.0);
        let inverse = self.view_projection(viewport.x / viewport.y).inverse();
        let far = inverse.project_point3(ndc.extend(1.0));
        (self.eye(), (far - self.eye()).normalize())
    }

    pub fn view_projection(&self, aspect: f32) -> Mat4 {
        perspective(60f32.to_radians(), aspect, 0.1, 500.0) * look_at_mat4(self.eye(), self.target, Vec3::Y)
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Instance {
    model: [f32; 16],
    color: [f32; 4],
}

/// Collects one frame's 3D objects.
#[derive(Default)]
pub struct Scene3d {
    pub camera: Camera3d,
    objects: Vec<(MeshId, Instance)>,
}

impl Scene3d {
    pub fn draw(&mut self, mesh: MeshId, model: Mat4, color: [f32; 4]) {
        self.objects.push((mesh, Instance { model: model.to_cols_array(), color }));
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.objects.is_empty()
    }

    pub(crate) fn clear(&mut self) {
        self.objects.clear();
    }
}

/// Smallest box around a mesh, in its own space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub min: Vec3,
    pub max: Vec3,
}

impl Bounds {
    fn of(data: &MeshData) -> Self {
        let empty = Self { min: Vec3::MAX, max: Vec3::MIN };
        data.vertices.iter().fold(empty, |b, v| {
            let p = Vec3::from(v.position);
            Self { min: b.min.min(p), max: b.max.max(p) }
        })
    }

    /// Distance along the ray to this box placed by `model`, if the ray hits it.
    pub fn hit(&self, model: Mat4, origin: Vec3, direction: Vec3) -> Option<f32> {
        // A zero scale has no inverse.
        if model.determinant() == 0.0 {
            return None;
        }
        // Test in the mesh's own space, where the box is axis aligned.
        let inverse = model.inverse();
        let origin = inverse.transform_point3(origin);
        let step = inverse.transform_vector3(direction).recip();
        let a = (self.min - origin) * step;
        let b = (self.max - origin) * step;
        let near = a.min(b).max_element().max(0.0);
        let far = a.max(b).min_element();
        (near <= far).then_some(near)
    }
}

struct GpuMesh {
    bounds: Bounds,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    parts: Vec<(std::ops::Range<u32>, wgpu::BindGroup)>,
}

/// Meshes on the GPU.
pub struct Meshes {
    device: wgpu::Device,
    queue: wgpu::Queue,
    texture_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    meshes: Vec<GpuMesh>,
    /// Meshes loaded by name; `None` marks one that failed.
    by_name: HashMap<String, Option<MeshId>>,
}

impl Meshes {
    pub(crate) fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("mesh"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self {
            device: device.clone(),
            queue: queue.clone(),
            texture_layout: texture_layout(device),
            sampler,
            meshes: Vec::new(),
            by_name: HashMap::new(),
        }
    }

    fn texture(&self, width: u32, height: u32, rgba: &[u8]) -> wgpu::BindGroup {
        let texture = self.device.create_texture_with_data(
            &self.queue,
            &wgpu::TextureDescriptor {
                label: Some("mesh texture"),
                size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            Default::default(),
            rgba,
        );
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("mesh texture"),
            layout: &self.texture_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&texture.create_view(&Default::default())),
                },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        })
    }

    pub fn add(&mut self, data: &MeshData) -> MeshId {
        let buffer = |contents: &[u8], usage| {
            self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("mesh"), contents, usage })
        };
        let part = |indices, image: Option<usize>| {
            let group = match image.and_then(|i| data.images.get(i)) {
                Some(image) => self.texture(image.width, image.height, &image.rgba),
                None => self.texture(1, 1, &[255; 4]),
            };
            (indices, group)
        };
        let mut parts: Vec<_> = data.parts.iter().map(|p| part(p.indices.clone(), p.image)).collect();
        if parts.is_empty() {
            parts.push(part(0..data.indices.len() as u32, None));
        }
        self.meshes.push(GpuMesh {
            bounds: Bounds::of(data),
            vertices: buffer(bytemuck::cast_slice(&data.vertices), wgpu::BufferUsages::VERTEX),
            indices: buffer(bytemuck::cast_slice(&data.indices), wgpu::BufferUsages::INDEX),
            parts,
        });
        MeshId(self.meshes.len() - 1)
    }

    /// `"cube"` or a glTF file in `asset_dir`, loaded once.
    pub fn named(&mut self, name: &str, asset_dir: &Path) -> Option<MeshId> {
        if let Some(&id) = self.by_name.get(name) {
            return id;
        }
        let data = if name == "cube" {
            Ok(MeshData::cube())
        } else {
            MeshData::load_gltf(asset_dir.join(name))
        };
        let id = match data {
            Ok(data) => Some(self.add(&data)),
            Err(error) => {
                log::warn!("could not load {name}: {error}");
                None
            }
        };
        self.by_name.insert(name.to_owned(), id);
        id
    }

    pub fn bounds(&self, id: MeshId) -> Bounds {
        self.meshes[id.0].bounds
    }
}

fn texture_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("mesh texture"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    })
}

pub(crate) struct Renderer3d {
    pipeline: wgpu::RenderPipeline,
    camera_buffer: wgpu::Buffer,
    camera_group: wgpu::BindGroup,
    instances: wgpu::Buffer,
    capacity: usize,
    depth: Option<(wgpu::TextureView, [u32; 2])>,
}

impl Renderer3d {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("mesh.wgsl"));
        let camera_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("camera 3d"),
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
            label: Some("camera 3d"),
            size: 64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let camera_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("camera 3d"),
            layout: &camera_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: camera_buffer.as_entire_binding() }],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("mesh"),
            bind_group_layouts: &[Some(&camera_layout), Some(&texture_layout(device))],
            immediate_size: 0,
        });
        let vertex = wgpu::vertex_attr_array![
            0 => Float32x3, 1 => Float32x3, 7 => Float32x2, 8 => Float32x4
        ];
        let instance = wgpu::vertex_attr_array![
            2 => Float32x4, 3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4
        ];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("mesh"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[
                    Some(wgpu::VertexBufferLayout {
                        array_stride: size_of::<crate::Vertex>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &vertex,
                    }),
                    Some(wgpu::VertexBufferLayout {
                        array_stride: size_of::<Instance>() as u64,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &instance,
                    }),
                ],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            primitive: wgpu::PrimitiveState { cull_mode: Some(wgpu::Face::Back), ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let capacity = 256;
        let instances = Self::instance_buffer(device, capacity);
        Self { pipeline, camera_buffer, camera_group, instances, capacity, depth: None }
    }

    fn instance_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("mesh instances"),
            size: (capacity * size_of::<Instance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    /// Clears the screen and draws the 3D scene.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        size: [u32; 2],
        clear: wgpu::Color,
        scene: &Scene3d,
        meshes: &Meshes,
    ) {
        if self.depth.as_ref().is_none_or(|(_, s)| *s != size) {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("depth"),
                size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: DEPTH,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            self.depth = Some((texture.create_view(&Default::default()), size));
        }
        let matrix = scene.camera.view_projection(size[0] as f32 / size[1] as f32);
        queue.write_buffer(&self.camera_buffer, 0, bytemuck::cast_slice(&matrix.to_cols_array()));

        if scene.objects.len() > self.capacity {
            self.capacity = scene.objects.len().next_power_of_two();
            self.instances = Self::instance_buffer(device, self.capacity);
        }
        let (data, batches) = batch(&scene.objects);
        queue.write_buffer(&self.instances, 0, bytemuck::cast_slice(&data));
        let Some((depth, _)) = &self.depth else { return };

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(clear), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.camera_group, &[]);
        pass.set_vertex_buffer(1, self.instances.slice(..));
        for (mesh, instances) in batches {
            let mesh = &meshes.meshes[mesh.0];
            pass.set_vertex_buffer(0, mesh.vertices.slice(..));
            pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
            for (indices, texture) in &mesh.parts {
                pass.set_bind_group(1, texture, &[]);
                pass.draw_indexed(indices.clone(), 0, instances.clone());
            }
        }
    }
}

/// Puts instances of the same mesh next to each other and returns each mesh's run.
/// Everything is opaque and depth tested, so the drawing order does not matter.
fn batch(objects: &[(MeshId, Instance)]) -> (Vec<Instance>, Vec<(MeshId, Range<u32>)>) {
    let mut order: Vec<usize> = (0..objects.len()).collect();
    order.sort_by_key(|&i| objects[i].0 .0);
    let mut batches: Vec<(MeshId, Range<u32>)> = Vec::new();
    let mut data = Vec::with_capacity(objects.len());
    for i in order {
        let (mesh, instance) = objects[i];
        let next = data.len() as u32 + 1;
        match batches.last_mut() {
            Some((last, range)) if *last == mesh => range.end = next,
            _ => batches.push((mesh, next - 1..next)),
        }
        data.push(instance);
    }
    (data, batches)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn objects_sharing_a_mesh_form_one_batch() {
        let object = |mesh, red| (MeshId(mesh), Instance { model: [0.0; 16], color: [red, 0.0, 0.0, 1.0] });
        let (data, batches) = batch(&[object(1, 0.1), object(0, 0.2), object(1, 0.3)]);
        assert_eq!(batches, [(MeshId(0), 0..1), (MeshId(1), 1..3)]);
        assert_eq!(data.iter().map(|i| i.color[0]).collect::<Vec<_>>(), [0.2, 0.1, 0.3]);
    }

    #[test]
    fn a_flattened_object_cannot_be_picked() {
        let cube = Bounds::of(&MeshData::cube());
        let flat = Mat4::from_scale(Vec3::new(1.0, 0.0, 1.0));
        assert!(cube.hit(flat, Vec3::Y * 5.0, Vec3::NEG_Y).is_none());
    }

    #[test]
    fn a_ray_through_the_screen_centre_hits_the_target() {
        let camera = Camera3d::default();
        let viewport = Vec2::new(800.0, 600.0);
        let (origin, direction) = camera.ray(viewport / 2.0, viewport);
        let cube = Bounds::of(&MeshData::cube());
        let distance = cube.hit(Mat4::IDENTITY, origin, direction).expect("missed");
        assert!(distance > 6.0 && distance < camera.distance);
        // A box far to the side is missed.
        assert!(cube.hit(Mat4::from_translation(Vec3::X * 20.0), origin, direction).is_none());
    }
}
