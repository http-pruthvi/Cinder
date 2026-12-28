//! 3D mesh data: built-in shapes and glTF loading.

use std::path::Path;

use bytemuck::{Pod, Zeroable};
use glam::{Mat3, Mat4, Vec3};

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
}

/// Triangles; three indices make one, anticlockwise seen from outside.
#[derive(Default)]
pub struct MeshData {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

impl MeshData {
    /// A cube of side 1 centred on the origin.
    pub fn cube() -> Self {
        let mut mesh = Self::default();
        // For each face: its normal and two edge directions.
        for (n, u, v) in [
            (Vec3::X, Vec3::NEG_Z, Vec3::Y),
            (Vec3::NEG_X, Vec3::Z, Vec3::Y),
            (Vec3::Y, Vec3::X, Vec3::NEG_Z),
            (Vec3::NEG_Y, Vec3::X, Vec3::Z),
            (Vec3::Z, Vec3::X, Vec3::Y),
            (Vec3::NEG_Z, Vec3::NEG_X, Vec3::Y),
        ] {
            let start = mesh.vertices.len() as u32;
            for (a, b) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let position = (n + u * a + v * b) * 0.5;
                mesh.vertices.push(Vertex { position: position.into(), normal: n.into() });
            }
            mesh.indices.extend([0, 1, 2, 0, 2, 3].map(|i| start + i));
        }
        mesh
    }

    /// Loads all triangle meshes of a `.gltf` or `.glb` file as one mesh.
    /// Materials and textures are not read yet.
    pub fn load_gltf(path: impl AsRef<Path>) -> Result<Self, String> {
        let (document, buffers, _images) = gltf::import(path).map_err(|e| e.to_string())?;
        let mut mesh = Self::default();
        let scene = document.default_scene().or_else(|| document.scenes().next());
        for node in scene.ok_or("the file has no scene")?.nodes() {
            mesh.add_node(&node, Mat4::IDENTITY, &buffers)?;
        }
        if mesh.indices.is_empty() {
            return Err("the file has no triangles".to_owned());
        }
        Ok(mesh)
    }

    fn add_node(&mut self, node: &gltf::Node, parent: Mat4, buffers: &[gltf::buffer::Data]) -> Result<(), String> {
        let world = parent * Mat4::from_cols_array_2d(&node.transform().matrix());
        let normal_matrix = Mat3::from_mat4(world).inverse().transpose();
        for primitive in node.mesh().iter().flat_map(|m| m.primitives()) {
            if primitive.mode() != gltf::mesh::Mode::Triangles {
                continue;
            }
            let reader = primitive.reader(|b| buffers.get(b.index()).map(|d| &d.0[..]));
            let positions: Vec<[f32; 3]> = reader.read_positions().ok_or("mesh without positions")?.collect();
            let normals: Vec<[f32; 3]> = reader.read_normals().ok_or("mesh without normals")?.collect();
            let start = self.vertices.len() as u32;
            for (p, n) in positions.iter().zip(&normals) {
                self.vertices.push(Vertex {
                    position: world.transform_point3(Vec3::from(*p)).into(),
                    normal: (normal_matrix * Vec3::from(*n)).normalize_or_zero().into(),
                });
            }
            match reader.read_indices() {
                Some(indices) => self.indices.extend(indices.into_u32().map(|i| start + i)),
                None => self.indices.extend(start..self.vertices.len() as u32),
            }
        }
        for child in node.children() {
            self.add_node(&child, world, buffers)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cube_faces_point_outwards() {
        let cube = MeshData::cube();
        assert_eq!((cube.vertices.len(), cube.indices.len()), (24, 36));
        for tri in cube.indices.chunks(3) {
            let [a, b, c] = [0, 1, 2].map(|i| Vec3::from(cube.vertices[tri[i] as usize].position));
            let facing = (b - a).cross(c - a).normalize();
            assert!(facing.dot(Vec3::from(cube.vertices[tri[0] as usize].normal)) > 0.99);
        }
    }
}
