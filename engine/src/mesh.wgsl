struct Camera {
    view_projection: mat4x4f,
}
@group(0) @binding(0) var<uniform> camera: Camera;
@group(1) @binding(0) var base_texture: texture_2d<f32>;
@group(1) @binding(1) var base_sampler: sampler;

struct In {
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    // Per object: the four columns of its model matrix, then its colour.
    @location(2) m0: vec4f,
    @location(3) m1: vec4f,
    @location(4) m2: vec4f,
    @location(5) m3: vec4f,
    @location(6) color: vec4f,
    @location(7) uv: vec2f,
    @location(8) material: vec4f,
}

struct Out {
    @builtin(position) position: vec4f,
    @location(0) normal: vec3f,
    @location(1) color: vec4f,
    @location(2) uv: vec2f,
}

@vertex
fn vs(in: In) -> Out {
    let model = mat4x4f(in.m0, in.m1, in.m2, in.m3);
    // Cofactor matrix: keeps normals correct when the scale is not uniform.
    let normals = mat3x3f(
        cross(in.m1.xyz, in.m2.xyz),
        cross(in.m2.xyz, in.m0.xyz),
        cross(in.m0.xyz, in.m1.xyz),
    );
    return Out(
        camera.view_projection * model * vec4f(in.position, 1.0),
        normals * in.normal,
        in.color * in.material,
        in.uv,
    );
}

@fragment
fn fs(in: Out) -> @location(0) vec4f {
    let to_light = normalize(vec3f(0.4, 0.8, 0.5));
    let diffuse = max(dot(normalize(in.normal), to_light), 0.0);
    let color = in.color * textureSample(base_texture, base_sampler, in.uv);
    return vec4f(color.rgb * (0.15 + 0.85 * diffuse), color.a);
}
