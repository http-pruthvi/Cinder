use cinder::{wgpu, Frame, Game};

#[derive(Default)]
struct Sandbox {
    pipeline: Option<wgpu::RenderPipeline>,
}

impl Game for Sandbox {
    fn start(&mut self, device: &wgpu::Device, format: wgpu::TextureFormat) {
        let shader = device.create_shader_module(wgpu::include_wgsl!("triangle.wgsl"));
        self.pipeline = Some(device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("triangle"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        }));
    }

    fn render(&mut self, frame: &mut Frame) {
        if let Some(pipeline) = &self.pipeline {
            frame.pass.set_pipeline(pipeline);
            frame.pass.draw(0..3, 0..1);
        }
    }
}

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info,wgpu=warn,naga=warn")).init();
    cinder::run("Cinder Sandbox", Sandbox::default()).expect("event loop failed");
}
