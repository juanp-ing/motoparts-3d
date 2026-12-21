//! Generador de archivos glTF 2.0 binarios (`.glb`) de demostración.
//!
//! Permite probar MotoParts 3D desde el primer arranque con una maqueta sencilla
//! del local (6 cajones `cajon_*`) y 3 repuestos 3D antes de importar los modelos
//! definitivos hechos en Blender.

use crate::db::CatalogDb;
use crate::domain::PartDraft;
use crate::storage::{DataDir, StorageError};

/// Tipos de piezas 3D de demostración incluidas en el primer arranque.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DemoPartKind {
    BrakePads,
    SparkPlug,
    SprocketKit,
}

/// Construye en memoria una maqueta `.glb` válida con mostrador, 2 estantes y 6 cajones.
pub fn build_demo_shop_glb() -> Vec<u8> {
    let mut b = GlbBuilder::new();

    // Piso y mostrador de atención
    b.add_box(
        "piso_local",
        [0.0, -0.05, 0.25],
        [4.6, 0.1, 3.2],
        [0.22, 0.24, 0.27, 1.0],
    );
    b.add_box(
        "mostrador_atencion",
        [0.0, 0.45, 1.15],
        [2.6, 0.9, 0.55],
        [0.32, 0.36, 0.42, 1.0],
    );

    // Estructura del Estante 1 (izquierda, 4 cajones)
    b.add_box(
        "estante_1_estructura",
        [-0.95, 1.05, -0.65],
        [1.75, 2.1, 0.58],
        [0.26, 0.30, 0.36, 1.0],
    );
    b.add_box(
        "cajon_estante1_a1",
        [-1.35, 1.48, -0.58],
        [0.72, 0.52, 0.52],
        [0.78, 0.56, 0.28, 1.0],
    );
    b.add_box(
        "cajon_estante1_a2",
        [-0.55, 1.48, -0.58],
        [0.72, 0.52, 0.52],
        [0.38, 0.58, 0.78, 1.0],
    );
    b.add_box(
        "cajon_estante1_b1",
        [-1.35, 0.78, -0.58],
        [0.72, 0.52, 0.52],
        [0.44, 0.66, 0.46, 1.0],
    );
    b.add_box(
        "cajon_estante1_b2",
        [-0.55, 0.78, -0.58],
        [0.72, 0.52, 0.52],
        [0.72, 0.42, 0.42, 1.0],
    );

    // Estructura del Estante 2 (derecha, 2 cajones grandes)
    b.add_box(
        "estante_2_estructura",
        [1.05, 1.05, -0.65],
        [1.45, 2.1, 0.58],
        [0.26, 0.30, 0.36, 1.0],
    );
    b.add_box(
        "cajon_estante2_a1",
        [1.05, 1.42, -0.58],
        [1.15, 0.62, 0.52],
        [0.64, 0.52, 0.76, 1.0],
    );
    b.add_box(
        "cajon_estante2_b1",
        [1.05, 0.68, -0.58],
        [1.15, 0.62, 0.52],
        [0.34, 0.65, 0.66, 1.0],
    );

    b.finish()
}

/// Construye en memoria un modelo `.glb` válido para un repuesto de muestra.
pub fn build_demo_part_glb(kind: DemoPartKind) -> Vec<u8> {
    let mut b = GlbBuilder::new();
    match kind {
        DemoPartKind::BrakePads => {
            // Dos pastillas de freno metálicas con material de fricción oscuro
            b.add_box(
                "placa_izq",
                [-0.26, 0.0, 0.0],
                [0.42, 0.52, 0.06],
                [0.72, 0.75, 0.78, 1.0],
            );
            b.add_box(
                "friccion_izq",
                [-0.26, 0.02, 0.06],
                [0.34, 0.38, 0.07],
                [0.20, 0.21, 0.24, 1.0],
            );
            b.add_box(
                "placa_der",
                [0.26, 0.0, 0.0],
                [0.42, 0.52, 0.06],
                [0.72, 0.75, 0.78, 1.0],
            );
            b.add_box(
                "friccion_der",
                [0.26, 0.02, 0.06],
                [0.34, 0.38, 0.07],
                [0.20, 0.21, 0.24, 1.0],
            );
        }
        DemoPartKind::SparkPlug => {
            // Bujía estilizada: terminal, aislante cerámico, hexágono y rosca
            b.add_box(
                "terminal",
                [0.0, 0.56, 0.0],
                [0.10, 0.14, 0.10],
                [0.82, 0.68, 0.30, 1.0],
            );
            b.add_box(
                "aislante",
                [0.0, 0.24, 0.0],
                [0.18, 0.50, 0.18],
                [0.92, 0.93, 0.95, 1.0],
            );
            b.add_box(
                "hexagono",
                [0.0, -0.09, 0.0],
                [0.30, 0.16, 0.30],
                [0.62, 0.65, 0.70, 1.0],
            );
            b.add_box(
                "rosca",
                [0.0, -0.34, 0.0],
                [0.16, 0.34, 0.16],
                [0.42, 0.45, 0.49, 1.0],
            );
        }
        DemoPartKind::SprocketKit => {
            // Catalina (aro + rayos) y piñón delantero
            b.add_box(
                "catalina_base",
                [-0.18, 0.0, 0.0],
                [0.72, 0.72, 0.08],
                [0.54, 0.58, 0.63, 1.0],
            );
            b.add_box(
                "catalina_centro",
                [-0.18, 0.0, 0.01],
                [0.30, 0.30, 0.10],
                [0.24, 0.26, 0.30, 1.0],
            );
            b.add_box(
                "pinon_ataque",
                [0.48, -0.10, 0.02],
                [0.32, 0.32, 0.09],
                [0.76, 0.58, 0.28, 1.0],
            );
            b.add_box(
                "cadena_bloque",
                [0.16, -0.38, 0.02],
                [0.68, 0.12, 0.10],
                [0.28, 0.30, 0.34, 1.0],
            );
        }
    }
    b.finish()
}

/// Puebla la carpeta `data/` y SQLite con activos de muestra únicamente en el primer arranque.
pub fn ensure_demo_seed(data_dir: &DataDir, db: &CatalogDb) -> Result<bool, StorageError> {
    if db.get_meta("demo_seeded")?.is_some()
        || !db.list_parts()?.is_empty()
        || data_dir.shop_glb_path().exists()
    {
        return Ok(false);
    }

    let shop_bytes = build_demo_shop_glb();
    data_dir.write_shop_glb_bytes(&shop_bytes)?;

    let demo_nodes = vec![
        "piso_local".into(),
        "mostrador_atencion".into(),
        "estante_1_estructura".into(),
        "cajon_estante1_a1".into(),
        "cajon_estante1_a2".into(),
        "cajon_estante1_b1".into(),
        "cajon_estante1_b2".into(),
        "estante_2_estructura".into(),
        "cajon_estante2_a1".into(),
        "cajon_estante2_b1".into(),
    ];
    db.sync_drawers_from_nodes(&demo_nodes)?;

    let pads = db.insert_part(PartDraft {
        name: "Pastillas de freno delanteras".into(),
        brand_ref: "Cassarella PF-102".into(),
        price: 28_000,
        original_moto: "Boxer CT 100".into(),
        compatible_motos: vec!["Platino 100".into(), "Discover 100".into()],
        drawer_node: Some("cajon_estante1_b2".into()),
        model_rel_path: None,
    })?;
    let pads_rel = data_dir.write_part_glb_bytes(
        pads.id,
        &pads.name,
        &build_demo_part_glb(DemoPartKind::BrakePads),
    )?;
    db.update_part(
        pads.id,
        PartDraft {
            name: pads.name,
            brand_ref: pads.brand_ref,
            price: pads.price,
            original_moto: pads.original_moto,
            compatible_motos: pads.compatible_motos,
            drawer_node: pads.drawer_node,
            model_rel_path: Some(pads_rel),
        },
    )?;

    let plug = db.insert_part(PartDraft {
        name: "Bujía estándar".into(),
        brand_ref: "NGK C7HSA".into(),
        price: 12_500,
        original_moto: "AKT NKD 125".into(),
        compatible_motos: vec!["Boxer CT 100".into(), "Eco Deluxe 100".into()],
        drawer_node: Some("cajon_estante1_a1".into()),
        model_rel_path: None,
    })?;
    let plug_rel = data_dir.write_part_glb_bytes(
        plug.id,
        &plug.name,
        &build_demo_part_glb(DemoPartKind::SparkPlug),
    )?;
    db.update_part(
        plug.id,
        PartDraft {
            name: plug.name,
            brand_ref: plug.brand_ref,
            price: plug.price,
            original_moto: plug.original_moto,
            compatible_motos: plug.compatible_motos,
            drawer_node: plug.drawer_node,
            model_rel_path: Some(plug_rel),
        },
    )?;

    let kit = db.insert_part(PartDraft {
        name: "Kit de arrastre reforzado".into(),
        brand_ref: "Riffel 428H".into(),
        price: 68_000,
        original_moto: "Platino 100".into(),
        compatible_motos: vec!["Boxer CT 100".into()],
        drawer_node: Some("cajon_estante2_b1".into()),
        model_rel_path: None,
    })?;
    let kit_rel = data_dir.write_part_glb_bytes(
        kit.id,
        &kit.name,
        &build_demo_part_glb(DemoPartKind::SprocketKit),
    )?;
    db.update_part(
        kit.id,
        PartDraft {
            name: kit.name,
            brand_ref: kit.brand_ref,
            price: kit.price,
            original_moto: kit.original_moto,
            compatible_motos: kit.compatible_motos,
            drawer_node: kit.drawer_node,
            model_rel_path: Some(kit_rel),
        },
    )?;

    // Cuarto repuesto sin modelo 3D aún para demostrar flujo de registro rápido.
    db.insert_part(PartDraft {
        name: "Guaya de acelerador".into(),
        brand_ref: "GA-125".into(),
        price: 15_000,
        original_moto: "Pulsar NS 200".into(),
        compatible_motos: vec!["Pulsar RS 200".into()],
        drawer_node: Some("cajon_estante1_a2".into()),
        model_rel_path: None,
    })?;

    db.set_meta("demo_seeded", "1")?;
    Ok(true)
}

/// Constructor minimalista de archivos glTF 2.0 binarios (`.glb`) alineados a 4 bytes.
struct GlbNodeSpec {
    name: String,
    pos_view: usize,
    norm_view: usize,
    idx_view: usize,
    min: [f32; 3],
    max: [f32; 3],
    color: [f32; 4],
}

struct GlbBufferView {
    offset: usize,
    length: usize,
    target: u32,
}

struct GlbBuilder {
    bin: Vec<u8>,
    views: Vec<GlbBufferView>,
    nodes: Vec<GlbNodeSpec>,
}

impl GlbBuilder {
    fn new() -> Self {
        Self {
            bin: Vec::new(),
            views: Vec::new(),
            nodes: Vec::new(),
        }
    }

    fn push_bytes(&mut self, data: &[u8], target: u32) -> usize {
        while !self.bin.len().is_multiple_of(4) {
            self.bin.push(0);
        }
        let offset = self.bin.len();
        self.bin.extend_from_slice(data);
        let view_idx = self.views.len();
        self.views.push(GlbBufferView {
            offset,
            length: data.len(),
            target,
        });
        view_idx
    }

    fn add_box(&mut self, name: &str, center: [f32; 3], size: [f32; 3], color: [f32; 4]) {
        let [cx, cy, cz] = center;
        let [hx, hy, hz] = [size[0] * 0.5, size[1] * 0.5, size[2] * 0.5];

        let faces: [([f32; 3], [[f32; 3]; 4]); 6] = [
            // +Z (frente)
            (
                [0.0, 0.0, 1.0],
                [
                    [cx - hx, cy - hy, cz + hz],
                    [cx + hx, cy - hy, cz + hz],
                    [cx + hx, cy + hy, cz + hz],
                    [cx - hx, cy + hy, cz + hz],
                ],
            ),
            // -Z (atrás)
            (
                [0.0, 0.0, -1.0],
                [
                    [cx + hx, cy - hy, cz - hz],
                    [cx - hx, cy - hy, cz - hz],
                    [cx - hx, cy + hy, cz - hz],
                    [cx + hx, cy + hy, cz - hz],
                ],
            ),
            // +X (derecha)
            (
                [1.0, 0.0, 0.0],
                [
                    [cx + hx, cy - hy, cz + hz],
                    [cx + hx, cy - hy, cz - hz],
                    [cx + hx, cy + hy, cz - hz],
                    [cx + hx, cy + hy, cz + hz],
                ],
            ),
            // -X (izquierda)
            (
                [-1.0, 0.0, 0.0],
                [
                    [cx - hx, cy - hy, cz - hz],
                    [cx - hx, cy - hy, cz + hz],
                    [cx - hx, cy + hy, cz + hz],
                    [cx - hx, cy + hy, cz - hz],
                ],
            ),
            // +Y (arriba)
            (
                [0.0, 1.0, 0.0],
                [
                    [cx - hx, cy + hy, cz + hz],
                    [cx + hx, cy + hy, cz + hz],
                    [cx + hx, cy + hy, cz - hz],
                    [cx - hx, cy + hy, cz - hz],
                ],
            ),
            // -Y (abajo)
            (
                [0.0, -1.0, 0.0],
                [
                    [cx - hx, cy - hy, cz - hz],
                    [cx + hx, cy - hy, cz - hz],
                    [cx + hx, cy - hy, cz + hz],
                    [cx - hx, cy - hy, cz + hz],
                ],
            ),
        ];

        let mut pos_bytes = Vec::with_capacity(24 * 12);
        let mut norm_bytes = Vec::with_capacity(24 * 12);
        let mut idx_bytes = Vec::with_capacity(36 * 2);

        for (face_idx, (normal, corners)) in faces.iter().enumerate() {
            for corner in corners {
                for f in corner {
                    pos_bytes.extend_from_slice(&f.to_le_bytes());
                }
                for n in normal {
                    norm_bytes.extend_from_slice(&n.to_le_bytes());
                }
            }
            let base = (face_idx as u16) * 4;
            for i in [base, base + 1, base + 2, base, base + 2, base + 3] {
                idx_bytes.extend_from_slice(&i.to_le_bytes());
            }
        }

        let pos_view = self.push_bytes(&pos_bytes, 34962);
        let norm_view = self.push_bytes(&norm_bytes, 34962);
        let idx_view = self.push_bytes(&idx_bytes, 34963);

        self.nodes.push(GlbNodeSpec {
            name: name.to_string(),
            pos_view,
            norm_view,
            idx_view,
            min: [cx - hx, cy - hy, cz - hz],
            max: [cx + hx, cy + hy, cz + hz],
            color,
        });
    }

    fn finish(mut self) -> Vec<u8> {
        while !self.bin.len().is_multiple_of(4) {
            self.bin.push(0);
        }

        let views_json: Vec<String> = self
            .views
            .iter()
            .map(|v| {
                format!(
                    r#"{{"buffer":0,"byteOffset":{},"byteLength":{},"target":{}}}"#,
                    v.offset, v.length, v.target
                )
            })
            .collect();

        let mut accessors_json = Vec::new();
        let mut materials_json = Vec::new();
        let mut meshes_json = Vec::new();
        let mut nodes_json = Vec::new();
        let mut scene_nodes = Vec::new();

        for (i, node) in self.nodes.iter().enumerate() {
            let pos_acc = i * 3;
            let norm_acc = pos_acc + 1;
            let idx_acc = pos_acc + 2;

            accessors_json.push(format!(
                r#"{{"bufferView":{},"componentType":5126,"count":24,"type":"VEC3","min":[{:.5},{:.5},{:.5}],"max":[{:.5},{:.5},{:.5}]}}"#,
                node.pos_view,
                node.min[0], node.min[1], node.min[2],
                node.max[0], node.max[1], node.max[2]
            ));
            accessors_json.push(format!(
                r#"{{"bufferView":{},"componentType":5126,"count":24,"type":"VEC3"}}"#,
                node.norm_view
            ));
            accessors_json.push(format!(
                r#"{{"bufferView":{},"componentType":5123,"count":36,"type":"SCALAR"}}"#,
                node.idx_view
            ));
            materials_json.push(format!(
                r#"{{"name":"mat_{}","pbrMetallicRoughness":{{"baseColorFactor":[{:.4},{:.4},{:.4},{:.4}],"metallicFactor":0.15,"roughnessFactor":0.65}}}}"#,
                node.name, node.color[0], node.color[1], node.color[2], node.color[3]
            ));
            meshes_json.push(format!(
                r#"{{"primitives":[{{"attributes":{{"POSITION":{pos_acc},"NORMAL":{norm_acc}}},"indices":{idx_acc},"material":{i},"mode":4}}]}}"#
            ));
            nodes_json.push(format!(r#"{{"name":"{}","mesh":{i}}}"#, node.name));
            scene_nodes.push(i.to_string());
        }

        let mut json_bytes = format!(
            r#"{{"asset":{{"version":"2.0","generator":"MotoParts 3D"}},"scene":0,"scenes":[{{"nodes":[{}]}}],"nodes":[{}],"meshes":[{}],"materials":[{}],"accessors":[{}],"bufferViews":[{}],"buffers":[{{"byteLength":{}}}]}}"#,
            scene_nodes.join(","),
            nodes_json.join(","),
            meshes_json.join(","),
            materials_json.join(","),
            accessors_json.join(","),
            views_json.join(","),
            self.bin.len()
        )
        .into_bytes();

        // El estándar GLB exige chunks alineados a 4 bytes (JSON con espacios 0x20).
        while !json_bytes.len().is_multiple_of(4) {
            json_bytes.push(b' ');
        }

        let total_len = 12 + 8 + json_bytes.len() + 8 + self.bin.len();
        let mut out = Vec::with_capacity(total_len);
        out.extend_from_slice(b"glTF");
        out.extend_from_slice(&2u32.to_le_bytes());
        out.extend_from_slice(&(total_len as u32).to_le_bytes());

        // Chunk JSON
        out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
        out.extend_from_slice(&json_bytes);

        // Chunk BIN
        out.extend_from_slice(&(self.bin.len() as u32).to_le_bytes());
        out.extend_from_slice(&0x004E_4942u32.to_le_bytes());
        out.extend_from_slice(&self.bin);

        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_seed_populates_valid_glb_files_and_initial_parts_once() {
        let tmp = tempfile::tempdir().unwrap();
        let data = DataDir::init(tmp.path()).unwrap();
        let db = CatalogDb::open(&data.db_path()).unwrap();

        assert!(ensure_demo_seed(&data, &db).unwrap());
        assert!(!ensure_demo_seed(&data, &db).unwrap());
        assert!(data.shop_glb_path().exists());

        let parts = db.list_parts().unwrap();
        assert!(parts.len() >= 3);
        for part in &parts {
            if let Some(rel) = &part.model_rel_path {
                assert!(data.resolve_rel_path(rel).exists());
            }
        }
        let drawers = db.list_drawers().unwrap();
        let enabled_count = drawers.iter().filter(|d| d.is_enabled).count();
        assert_eq!(enabled_count, 6);
    }

    #[test]
    fn demo_glbs_pass_gltf_parser_validation() {
        let shop = build_demo_shop_glb();
        crate::storage::validate_glb_bytes(&shop).unwrap();
        for kind in [
            DemoPartKind::BrakePads,
            DemoPartKind::SparkPlug,
            DemoPartKind::SprocketKit,
        ] {
            let part_bytes = build_demo_part_glb(kind);
            crate::storage::validate_glb_bytes(&part_bytes).unwrap();
        }
    }
}
