struct Camera {
    view_projection: mat4x4f,
}
@group(0) @binding(0) var<uniform> camera: Camera;
@group(1) @binding(0) var image: texture_2d<f32>;
@group(1) @binding(1) var image_sampler: sampler;

struct Instance {
    @location(0) position: vec2f,
    @location(1) size: vec2f,
    @location(2) rotation: f32,
    @location(3) color: vec4f,
    @location(4) uv: vec4f,
}

struct Out {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
    @location(1) color: vec4f,
}

@vertex
fn vs(@builtin(vertex_index) index: u32, sprite: Instance) -> Out {
    // Two triangles that make a unit square.
    var corners = array<vec2f, 6>(
        vec2f(0.0, 0.0), vec2f(1.0, 0.0), vec2f(1.0, 1.0),
        vec2f(0.0, 0.0), vec2f(1.0, 1.0), vec2f(0.0, 1.0),
    );
    let corner = corners[index];
    let local = (corner - vec2f(0.5)) * sprite.size;
    let c = cos(sprite.rotation);
    let s = sin(sprite.rotation);
    let world = sprite.position + vec2f(c * local.x - s * local.y, s * local.x + c * local.y);
    return Out(
        camera.view_projection * vec4f(world, 0.0, 1.0),
        sprite.uv.xy + vec2f(corner.x, 1.0 - corner.y) * sprite.uv.zw,
        sprite.color,
    );
}

@fragment
fn fs(input: Out) -> @location(0) vec4f {
    return textureSample(image, image_sampler, input.uv) * input.color;
}
