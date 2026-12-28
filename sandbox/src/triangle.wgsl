struct Out {
    @builtin(position) position: vec4f,
    @location(0) color: vec3f,
}

@vertex
fn vs(@builtin(vertex_index) index: u32) -> Out {
    var positions = array<vec2f, 3>(vec2f(-0.6, -0.5), vec2f(0.6, -0.5), vec2f(0.0, 0.6));
    var colors = array<vec3f, 3>(vec3f(1.0, 0.08, 0.01), vec3f(1.0, 0.45, 0.01), vec3f(0.8, 0.01, 0.03));
    return Out(vec4f(positions[index], 0.0, 1.0), colors[index]);
}

@fragment
fn fs(input: Out) -> @location(0) vec4f {
    return vec4f(input.color, 1.0);
}
