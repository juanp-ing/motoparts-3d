//! Cargador de escenas glTF 2.0 binarias (`.glb`) en CPU.
//!
//! Mantener la lectura de mallas, transformaciones jerárquicas, texturas y cajas
//! envolventes (`AABB`) desacoplada de OpenGL permite probar todo el pipeline de
//! activos de Blender sin necesidad de abrir una ventana gráfica.

use std::collections::HashMap;
use std::path::Path;

use glam::{Mat3, Mat4, Vec3};
use gltf::image::{Data as GltfImageData, Format as GltfImageFormat};
use gltf::mesh::Mode;
use thiserror::Error;

/// Errores al parsear o validar una escena 3D `.glb`.
#[derive(Debug, Error)]
pub enum GltfError {
    #[error("No se pudo leer el archivo .glb: {0}")]
    Io(#[from] std::io::Error),
    #[error("Error de formato glTF: {0}")]
    Parse(#[from] gltf::Error),
    #[error("La escena .glb no contiene mallas trianguladas renderizables")]
    EmptyScene,
}

/// Caja envolvente alineada a los ejes (*Axis-Aligned Bounding Box*).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aabb {
    pub min: Vec3,
    pub max: Vec3,
}

impl Aabb {
    pub fn empty() -> Self {
        Self {
            min: Vec3::splat(f32::INFINITY),
            max: Vec3::splat(f32::NEG_INFINITY),
        }
    }

    pub fn is_valid(&self) -> bool {
        self.min.x.is_finite()
            && self.min.y.is_finite()
            && self.min.z.is_finite()
            && self.max.x.is_finite()
            && self.max.y.is_finite()
            && self.max.z.is_finite()
            && self.min.x <= self.max.x
            && self.min.y <= self.max.y
            && self.min.z <= self.max.z
    }

    pub fn expand_point(&mut self, p: Vec3) {
        self.min = self.min.min(p);
        self.max = self.max.max(p);
    }

    pub fn center(&self) -> Vec3 {
        if self.is_valid() {
            (self.min + self.max) * 0.5
        } else {
            Vec3::ZERO
        }
    }

    pub fn size(&self) -> Vec3 {
        if self.is_valid() {
            (self.max - self.min).max(Vec3::ZERO)
        } else {
            Vec3::ZERO
        }
    }

    pub fn radius(&self) -> f32 {
        self.size().length() * 0.5
    }

    pub fn union(self, other: Self) -> Self {
        match (self.is_valid(), other.is_valid()) {
            (true, true) => Self {
                min: self.min.min(other.min),
                max: self.max.max(other.max),
            },
            (true, false) => self,
            (false, true) => other,
            (false, false) => Self::empty(),
        }
    }

    pub fn translated(self, offset: Vec3) -> Self {
        if self.is_valid() {
            Self {
                min: self.min + offset,
                max: self.max + offset,
            }
        } else {
            self
        }
    }
}

/// Vértice listo para subir a un VBO de OpenGL 3.3.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vertex3D {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

/// Textura embebida decodificada a RGBA8.
#[derive(Debug, Clone)]
pub struct RgbaTexture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// Geometría combinada en espacio de mundo correspondiente a un nodo del `.glb`.
#[derive(Debug, Clone)]
pub struct SceneNodeMesh {
    pub node_name: String,
    pub vertices: Vec<Vertex3D>,
    pub indices: Vec<u32>,
    pub base_color: [f32; 4],
    pub texture_index: Option<usize>,
    pub world_aabb: Aabb,
}

/// Escena 3D completa cargada en CPU.
#[derive(Debug, Clone)]
pub struct LoadedScene {
    pub nodes: Vec<SceneNodeMesh>,
    pub textures: Vec<RgbaTexture>,
    pub bounds: Aabb,
}

impl LoadedScene {
    /// Nombres únicos de nodos presentes en la escena preservando su orden de aparición.
    pub fn node_names(&self) -> Vec<String> {
        let mut seen = std::collections::HashSet::new();
        let mut names = Vec::new();
        for node in &self.nodes {
            if seen.insert(node.node_name.as_str()) {
                names.push(node.node_name.clone());
            }
        }
        names
    }

    /// Caja envolvente unida de todos los materiales/primitivas pertenecientes a `node_name`.
    pub fn node_bounds(&self, node_name: &str) -> Option<Aabb> {
        let mut combined = Aabb::empty();
        for node in &self.nodes {
            if node.node_name == node_name {
                combined = combined.union(node.world_aabb);
            }
        }
        if combined.is_valid() {
            Some(combined)
        } else {
            None
        }
    }
}

/// Carga una escena `.glb` desde bytes en memoria.
pub fn load_glb_bytes(bytes: &[u8]) -> Result<LoadedScene, GltfError> {
    let (doc, buffers, images) = gltf::import_slice(bytes)?;
    let textures = images.into_iter().map(convert_gltf_image).collect();

    let mut grouped: HashMap<(String, Option<usize>), SceneNodeMesh> = HashMap::new();
    let mut group_order: Vec<(String, Option<usize>)> = Vec::new();
    let mut bounds = Aabb::empty();

    let default_scene = doc.default_scene().or_else(|| doc.scenes().next());
    if let Some(scene) = default_scene {
        for root in scene.nodes() {
            traverse_node(
                &root,
                Mat4::IDENTITY,
                &buffers,
                &mut grouped,
                &mut group_order,
                &mut bounds,
            );
        }
    }

    let nodes: Vec<SceneNodeMesh> = group_order
        .into_iter()
        .filter_map(|key| grouped.remove(&key))
        .collect();

    if nodes.is_empty() {
        return Err(GltfError::EmptyScene);
    }

    Ok(LoadedScene {
        nodes,
        textures,
        bounds,
    })
}

/// Carga una escena `.glb` desde una ruta en disco.
pub fn load_glb_file(path: &Path) -> Result<LoadedScene, GltfError> {
    let bytes = std::fs::read(path)?;
    load_glb_bytes(&bytes)
}

fn convert_gltf_image(img: GltfImageData) -> RgbaTexture {
    let pixel_count = (img.width as usize).saturating_mul(img.height as usize);
    let mut pixels = Vec::with_capacity(pixel_count.saturating_mul(4));

    match img.format {
        GltfImageFormat::R8G8B8A8 => pixels.extend_from_slice(&img.pixels),
        GltfImageFormat::R8G8B8 => {
            for rgb in img.pixels.as_chunks::<3>().0 {
                pixels.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
            }
        }
        GltfImageFormat::R8 => {
            for &g in &img.pixels {
                pixels.extend_from_slice(&[g, g, g, 255]);
            }
        }
        GltfImageFormat::R8G8 => {
            for rg in img.pixels.as_chunks::<2>().0 {
                pixels.extend_from_slice(&[rg[0], rg[0], rg[0], rg[1]]);
            }
        }
        GltfImageFormat::R16G16B16 => {
            for chunk in img.pixels.as_chunks::<6>().0 {
                pixels.extend_from_slice(&[chunk[1], chunk[3], chunk[5], 255]);
            }
        }
        GltfImageFormat::R16G16B16A16 => {
            for chunk in img.pixels.as_chunks::<8>().0 {
                pixels.extend_from_slice(&[chunk[1], chunk[3], chunk[5], chunk[7]]);
            }
        }
        GltfImageFormat::R16 => {
            for chunk in img.pixels.as_chunks::<2>().0 {
                pixels.extend_from_slice(&[chunk[1], chunk[1], chunk[1], 255]);
            }
        }
        GltfImageFormat::R16G16 => {
            for chunk in img.pixels.as_chunks::<4>().0 {
                pixels.extend_from_slice(&[chunk[1], chunk[1], chunk[1], chunk[3]]);
            }
        }
        GltfImageFormat::R32G32B32FLOAT => {
            for chunk in img.pixels.as_chunks::<12>().0 {
                let r = (f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]])
                    .clamp(0.0, 1.0)
                    * 255.0) as u8;
                let g = (f32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]])
                    .clamp(0.0, 1.0)
                    * 255.0) as u8;
                let b = (f32::from_le_bytes([chunk[8], chunk[9], chunk[10], chunk[11]])
                    .clamp(0.0, 1.0)
                    * 255.0) as u8;
                pixels.extend_from_slice(&[r, g, b, 255]);
            }
        }
        GltfImageFormat::R32G32B32A32FLOAT => {
            for chunk in img.pixels.as_chunks::<16>().0 {
                let r = (f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]])
                    .clamp(0.0, 1.0)
                    * 255.0) as u8;
                let g = (f32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]])
                    .clamp(0.0, 1.0)
                    * 255.0) as u8;
                let b = (f32::from_le_bytes([chunk[8], chunk[9], chunk[10], chunk[11]])
                    .clamp(0.0, 1.0)
                    * 255.0) as u8;
                let a = (f32::from_le_bytes([chunk[12], chunk[13], chunk[14], chunk[15]])
                    .clamp(0.0, 1.0)
                    * 255.0) as u8;
                pixels.extend_from_slice(&[r, g, b, a]);
            }
        }
    }

    RgbaTexture {
        width: img.width,
        height: img.height,
        pixels,
    }
}

fn traverse_node(
    node: &gltf::Node<'_>,
    parent_transform: Mat4,
    buffers: &[gltf::buffer::Data],
    grouped: &mut HashMap<(String, Option<usize>), SceneNodeMesh>,
    group_order: &mut Vec<(String, Option<usize>)>,
    scene_bounds: &mut Aabb,
) {
    let local = Mat4::from_cols_array_2d(&node.transform().matrix());
    let world = parent_transform * local;

    // Matriz normal correcta incluso con escalados no uniformes desde Blender.
    let normal_mat = {
        let m3 = Mat3::from_mat4(world);
        if m3.determinant().abs() > 1e-8 {
            m3.inverse().transpose()
        } else {
            Mat3::IDENTITY
        }
    };

    if let Some(mesh) = node.mesh() {
        let node_name = node
            .name()
            .filter(|s| !s.trim().is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| format!("nodo_{}", node.index()));

        for primitive in mesh.primitives() {
            if primitive.mode() != Mode::Triangles {
                continue;
            }

            let reader = primitive.reader(|buffer| Some(&buffers[buffer.index()]));
            let Some(positions_iter) = reader.read_positions() else {
                continue;
            };
            let raw_positions: Vec<[f32; 3]> = positions_iter.collect();
            if raw_positions.is_empty() {
                continue;
            }

            let raw_normals: Vec<[f32; 3]> = reader
                .read_normals()
                .map(Iterator::collect)
                .unwrap_or_default();
            let raw_uvs: Vec<[f32; 2]> = reader
                .read_tex_coords(0)
                .map(|t| t.into_f32().collect())
                .unwrap_or_default();
            let raw_colors: Vec<[f32; 4]> = reader
                .read_colors(0)
                .map(|c| c.into_rgba_f32().collect())
                .unwrap_or_default();

            let indices: Vec<u32> = match reader.read_indices() {
                Some(idx) => idx.into_u32().collect(),
                None => (0..raw_positions.len() as u32).collect(),
            };
            if indices.len() < 3 {
                continue;
            }

            let pbr = primitive.material().pbr_metallic_roughness();
            let base_color = pbr.base_color_factor();
            let texture_index = pbr
                .base_color_texture()
                .map(|info| info.texture().source().index());

            let world_positions: Vec<Vec3> = raw_positions
                .iter()
                .map(|p| world.transform_point3(Vec3::from(*p)))
                .collect();

            let mut prim_vertices = Vec::with_capacity(world_positions.len());
            let mut prim_aabb = Aabb::empty();

            for (idx, wp) in world_positions.iter().copied().enumerate() {
                prim_aabb.expand_point(wp);
                let n = raw_normals
                    .get(idx)
                    .map(|raw| (normal_mat * Vec3::from(*raw)).normalize_or_zero())
                    .unwrap_or(Vec3::ZERO);
                let uv = raw_uvs.get(idx).copied().unwrap_or([0.0, 0.0]);
                let vc = raw_colors.get(idx).copied().unwrap_or([1.0, 1.0, 1.0, 1.0]);
                let color = [
                    vc[0] * base_color[0],
                    vc[1] * base_color[1],
                    vc[2] * base_color[2],
                    vc[3] * base_color[3],
                ];
                prim_vertices.push(Vertex3D {
                    position: wp.to_array(),
                    normal: n.to_array(),
                    uv,
                    color,
                });
            }

            // Si la primitiva venía sin normales o algún vértice tiene normal degenerada,
            // calculamos normales planas de respaldo para evitar `NaN` en el shader.
            let missing_normals = raw_normals.len() < raw_positions.len();
            for tri in indices.as_chunks::<3>().0 {
                let i0 = tri[0] as usize;
                let i1 = tri[1] as usize;
                let i2 = tri[2] as usize;
                if let (Some(p0), Some(p1), Some(p2)) = (
                    world_positions.get(i0),
                    world_positions.get(i1),
                    world_positions.get(i2),
                ) {
                    let any_zero = missing_normals
                        || [i0, i1, i2].iter().any(|&vi| {
                            Vec3::from(prim_vertices[vi].normal).length_squared() < 1e-6
                        });
                    if any_zero {
                        let face_n = (*p1 - *p0).cross(*p2 - *p0).normalize_or_zero();
                        let fallback = if face_n.length_squared() > 1e-6 {
                            face_n
                        } else {
                            Vec3::Y
                        };
                        for &vi in &[i0, i1, i2] {
                            if missing_normals
                                || Vec3::from(prim_vertices[vi].normal).length_squared() < 1e-6
                            {
                                prim_vertices[vi].normal = fallback.to_array();
                            }
                        }
                    }
                }
            }

            // Agrupamos por `(node_name, texture_index)` para no mezclar materiales con y sin textura.
            let group_key = (node_name.clone(), texture_index);
            let entry = grouped.entry(group_key.clone()).or_insert_with(|| {
                group_order.push(group_key);
                SceneNodeMesh {
                    node_name: node_name.clone(),
                    vertices: Vec::new(),
                    indices: Vec::new(),
                    base_color,
                    texture_index,
                    world_aabb: Aabb::empty(),
                }
            });

            let vertex_offset = entry.vertices.len() as u32;
            entry.vertices.extend(prim_vertices);
            entry
                .indices
                .extend(indices.into_iter().map(|i| i + vertex_offset));
            entry.world_aabb = entry.world_aabb.union(prim_aabb);
            *scene_bounds = scene_bounds.union(prim_aabb);
        }
    }

    for child in node.children() {
        traverse_node(&child, world, buffers, grouped, group_order, scene_bounds);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_minimal_triangle_glb_without_normals_plus_empty_node() -> Vec<u8> {
        let mut bin = Vec::new();
        let verts: [[f32; 3]; 3] = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        for v in verts {
            for f in v {
                bin.extend_from_slice(&f.to_le_bytes());
            }
        }
        for i in [0u16, 1, 2] {
            bin.extend_from_slice(&i.to_le_bytes());
        }
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }

        let mut json = format!(
            r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0,1]}}],"nodes":[{{"name":"empty_helper"}},{{"name":"tri_sin_normal","mesh":0}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1,"mode":4}}]}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[1,1,0]}},{{"bufferView":1,"componentType":5123,"count":3,"type":"SCALAR"}}],"bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":36,"target":34962}},{{"buffer":0,"byteOffset":36,"byteLength":6,"target":34963}}],"buffers":[{{"byteLength":{}}}]}}"#,
            bin.len()
        )
        .into_bytes();
        while !json.len().is_multiple_of(4) {
            json.push(b' ');
        }

        let total = 12 + 8 + json.len() + 8 + bin.len();
        let mut out = Vec::with_capacity(total);
        out.extend_from_slice(b"glTF");
        out.extend_from_slice(&2u32.to_le_bytes());
        out.extend_from_slice(&(total as u32).to_le_bytes());
        out.extend_from_slice(&(json.len() as u32).to_le_bytes());
        out.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
        out.extend_from_slice(&json);
        out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        out.extend_from_slice(&0x004E_4942u32.to_le_bytes());
        out.extend_from_slice(&bin);
        out
    }

    #[test]
    fn loads_demo_shop_glb_preserving_named_drawer_nodes_and_bounds() {
        let bytes = crate::demo_assets::build_demo_shop_glb();
        let scene = load_glb_bytes(&bytes).unwrap();
        let names = scene.node_names();
        assert!(names.iter().any(|n| n.starts_with("cajon_")));
        assert!(scene.bounds.radius() > 0.1);
    }

    #[test]
    fn computes_fallback_normals_and_skips_empty_nodes_without_panicking() {
        let glb_without_normals = build_minimal_triangle_glb_without_normals_plus_empty_node();
        let scene = load_glb_bytes(&glb_without_normals).unwrap();
        assert_eq!(scene.nodes.len(), 1);
        assert_eq!(scene.nodes[0].node_name, "tri_sin_normal");
        let n = Vec3::from(scene.nodes[0].vertices[0].normal);
        assert!((n.length() - 1.0).abs() < 1e-3);
        assert!((n.z - 1.0).abs() < 1e-3);
    }

    #[test]
    fn corrupt_glb_returns_err_instead_of_panic() {
        assert!(load_glb_bytes(b"glTF\x02\x00\x00\x00\xff\xff\xff\xffcorrupt").is_err());
    }

    #[test]
    fn multi_primitive_node_keeps_textured_and_untextured_materials_separate() {
        let mut bin = Vec::new();
        // Triángulo 0 (sin textura)
        for v in [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
            for f in v {
                bin.extend_from_slice(&f.to_le_bytes());
            }
        }
        // Triángulo 1 (con textura PNG 1x1)
        for v in [[2.0f32, 0.0, 0.0], [3.0, 0.0, 0.0], [2.0, 1.0, 0.0]] {
            for f in v {
                bin.extend_from_slice(&f.to_le_bytes());
            }
        }
        // PNG 1x1 blanco RGBA válido (68 bytes)
        let png_bytes: [u8; 68] = [
            0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1f, 0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0b, 0x49, 0x44, 0x41, 0x54, 0x78,
            0x9c, 0x63, 0xf8, 0x0f, 0x04, 0x00, 0x09, 0xfb, 0x03, 0xfd, 0xfb, 0x5e, 0x6b, 0x2b,
            0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
        ];
        let png_offset = bin.len();
        let png_len = png_bytes.len();
        bin.extend_from_slice(&png_bytes);
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }

        let mut json = format!(
            r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":[{{"name":"cajon_multi","mesh":0}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"material":0,"mode":4}},{{"attributes":{{"POSITION":1}},"material":1,"mode":4}}]}}],"materials":[{{"pbrMetallicRoughness":{{"baseColorFactor":[1,0,0,1]}}}},{{"pbrMetallicRoughness":{{"baseColorTexture":{{"index":0}}}}}}],"textures":[{{"source":0}}],"images":[{{"bufferView":2,"mimeType":"image/png"}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[1,1,0]}},{{"bufferView":1,"componentType":5126,"count":3,"type":"VEC3","min":[2,0,0],"max":[3,1,0]}}],"bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":36,"target":34962}},{{"buffer":0,"byteOffset":36,"byteLength":36,"target":34962}},{{"buffer":0,"byteOffset":{png_offset},"byteLength":{png_len}}}],"buffers":[{{"byteLength":{}}}]}}"#,
            bin.len()
        )
        .into_bytes();
        while !json.len().is_multiple_of(4) {
            json.push(b' ');
        }

        let total = 12 + 8 + json.len() + 8 + bin.len();
        let mut out = Vec::with_capacity(total);
        out.extend_from_slice(b"glTF");
        out.extend_from_slice(&2u32.to_le_bytes());
        out.extend_from_slice(&(total as u32).to_le_bytes());
        out.extend_from_slice(&(json.len() as u32).to_le_bytes());
        out.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
        out.extend_from_slice(&json);
        out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        out.extend_from_slice(&0x004E_4942u32.to_le_bytes());
        out.extend_from_slice(&bin);

        let scene = load_glb_bytes(&out).unwrap();
        assert_eq!(scene.node_names(), vec!["cajon_multi"]);
        let untextured = scene
            .nodes
            .iter()
            .filter(|n| n.texture_index.is_none())
            .count();
        let textured = scene
            .nodes
            .iter()
            .filter(|n| n.texture_index.is_some())
            .count();
        assert_eq!(untextured, 1);
        assert_eq!(textured, 1);
    }
}
