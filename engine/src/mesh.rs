//! 3D mesh data: built-in shapes and glTF loading.

use std::path::Path;

use bytemuck::{Pod, Zeroable};
use glam::{Mat3, Mat4, Vec3};

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    /// The material's base colour (linear RGBA).
    pub color: [f32; 4],
}

/// RGBA pixels of a texture.
pub struct MeshImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// A run of indices that share one texture.
pub struct MeshPart {
    pub indices: std::ops::Range<u32>,
    /// Position in `MeshData::images`; `None` means untextured.
    pub image: Option<usize>,
}

/// Triangles; three indices make one, anticlockwise seen from outside.
#[derive(Default)]
pub struct MeshData {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    /// Empty means all indices, untextured.
    pub parts: Vec<MeshPart>,
    pub images: Vec<MeshImage>,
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
                let uv = [(a + 1.0) / 2.0, (1.0 - b) / 2.0];
                mesh.vertices.push(Vertex { position: position.into(), normal: n.into(), uv, color: [1.0; 4] });
            }
            mesh.indices.extend([0, 1, 2, 0, 2, 3].map(|i| start + i));
        }
        mesh
    }

    /// Loads all triangle meshes of a `.gltf` or `.glb` file as one mesh.
    /// Reads each material's base colour and base colour texture.
    pub fn load_gltf(path: impl AsRef<Path>) -> Result<Self, String> {
        let (document, buffers, images) = gltf::import(path).map_err(|e| e.to_string())?;
        let mut mesh = Self::default();
        // 16-bit and float images are left white.
        mesh = Self { images: images.into_iter().map(to_rgba).collect(), ..mesh };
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
            let material = primitive.material().pbr_metallic_roughness();
            let color = material.base_color_factor();
            let texture = material.base_color_texture();
            let set = texture.as_ref().map_or(0, |t| t.tex_coord());
            let uvs: Vec<[f32; 2]> = reader.read_tex_coords(set).map(|t| t.into_f32().collect()).unwrap_or_default();
            let image = texture.map(|t| t.texture().source().index());
            let first_index = self.indices.len() as u32;
            let start = self.vertices.len() as u32;
            for (i, (p, n)) in positions.iter().zip(&normals).enumerate() {
                self.vertices.push(Vertex {
                    position: world.transform_point3(Vec3::from(*p)).into(),
                    normal: (normal_matrix * Vec3::from(*n)).normalize_or_zero().into(),
                    uv: uvs.get(i).copied().unwrap_or_default(),
                    color,
                });
            }
            match reader.read_indices() {
                Some(indices) => self.indices.extend(indices.into_u32().map(|i| start + i)),
                None => self.indices.extend(start..self.vertices.len() as u32),
            }
            // A mirrored node turns triangles inside out; restore anticlockwise order.
            if world.determinant() < 0.0 {
                for triangle in self.indices[first_index as usize..].as_chunks_mut::<3>().0 {
                    triangle.swap(1, 2);
                }
            }
            self.parts.push(MeshPart { indices: first_index..self.indices.len() as u32, image });
        }
        for child in node.children() {
            self.add_node(&child, world, buffers)?;
        }
        Ok(())
    }
}

fn to_rgba(data: gltf::image::Data) -> MeshImage {
    use gltf::image::Format;
    let (width, height) = (data.width, data.height);
    let p = data.pixels;
    let rgba = match data.format {
        Format::R8G8B8A8 => p,
        Format::R8G8B8 => p.chunks(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        // Grey, and grey with alpha.
        Format::R8 => p.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        Format::R8G8 => p.chunks(2).flat_map(|c| [c[0], c[0], c[0], c[1]]).collect(),
        _ => vec![255; width as usize * height as usize * 4],
    };
    MeshImage { width, height, rgba }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gltf_texture_and_uvs_are_loaded() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../editor/assets/crate.gltf");
        let mesh = MeshData::load_gltf(path).unwrap();
        assert_eq!(mesh.parts.len(), 1);
        assert_eq!(mesh.parts[0].image, Some(0));
        let image = &mesh.images[0];
        assert_eq!(image.rgba.len(), (image.width * image.height * 4) as usize);
        assert!(mesh.vertices.iter().any(|v| v.uv == [1.0, 1.0]));
    }

    #[test]
    fn a_mirrored_gltf_node_still_faces_outwards() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../editor/assets/crate.gltf");
        let source = std::fs::read_to_string(path).unwrap();
        // The same crate with x flipped, and without the texture so it can live elsewhere.
        let mirrored = source
            .replace("\"translation\"", "\"scale\": [-1, 1, 1], \"translation\"")
            .replace("\"baseColorTexture\": {\"index\": 0}", "")
            .replace("\"textures\": [{\"source\": 0}], \"images\": [{\"uri\": \"crate.png\"}], ", "");
        assert!(mirrored.contains("\"scale\"") && !mirrored.contains("crate.png"));
        let file = std::env::temp_dir().join(format!("cinder-mirrored-{}.gltf", std::process::id()));
        std::fs::write(&file, mirrored).unwrap();
        let mesh = MeshData::load_gltf(&file);
        std::fs::remove_file(&file).unwrap();
        let mesh = mesh.unwrap();
        for tri in mesh.indices.chunks(3) {
            let [a, b, c] = [0, 1, 2].map(|i| Vec3::from(mesh.vertices[tri[i] as usize].position));
            let normal = Vec3::from(mesh.vertices[tri[0] as usize].normal);
            assert!((b - a).cross(c - a).normalize().dot(normal) > 0.99);
        }
    }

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
