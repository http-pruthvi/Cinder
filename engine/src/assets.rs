//! Resource manager: loads each texture once and hands out small ids.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextureId(pub(crate) usize);

pub struct Assets {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pub(crate) layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    textures: Vec<wgpu::BindGroup>,
    by_path: HashMap<PathBuf, TextureId>,
    missing: Option<TextureId>,
}

impl Assets {
    pub(crate) fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("texture"),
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
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self {
            device: device.clone(),
            queue: queue.clone(),
            layout,
            sampler,
            textures: Vec::new(),
            by_path: HashMap::new(),
            missing: None,
        }
    }

    /// Loads a PNG. Loading the same path again returns the same id.
    pub fn load_texture(&mut self, path: impl AsRef<Path>) -> Result<TextureId, image::ImageError> {
        let path = path.as_ref();
        if let Some(&id) = self.by_path.get(path) {
            return Ok(id);
        }
        let pixels = image::open(path)?.to_rgba8();
        let id = self.create_texture(pixels.width(), pixels.height(), &pixels);
        self.by_path.insert(path.to_owned(), id);
        Ok(id)
    }

    /// Makes files that failed to load be tried again on next use.
    pub fn retry_missing(&mut self) {
        if let Some(missing) = self.missing {
            self.by_path.retain(|_, id| *id != missing);
        }
    }

    /// Like `load_texture`, but a bad file gives a magenta square (logged once).
    pub fn texture_or_missing(&mut self, path: impl AsRef<Path>) -> TextureId {
        let path = path.as_ref();
        match self.load_texture(path) {
            Ok(id) => id,
            Err(error) => {
                log::warn!("could not load {}: {error}", path.display());
                let id = match self.missing {
                    Some(id) => id,
                    None => self.create_texture(1, 1, &[255, 0, 255, 255]),
                };
                self.missing = Some(id);
                self.by_path.insert(path.to_owned(), id);
                id
            }
        }
    }

    /// Makes a texture from RGBA bytes (4 per pixel, row by row).
    pub fn create_texture(&mut self, width: u32, height: u32, rgba: &[u8]) -> TextureId {
        assert_eq!(rgba.len(), (width * height * 4) as usize, "wrong number of pixel bytes");
        let size = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.queue.write_texture(
            texture.as_image_copy(),
            rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: Some(height),
            },
            size,
        );
        let view = texture.create_view(&Default::default());
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        });
        self.textures.push(bind_group);
        TextureId(self.textures.len() - 1)
    }

    pub(crate) fn bind_group(&self, id: TextureId) -> &wgpu::BindGroup {
        &self.textures[id.0]
    }
}
