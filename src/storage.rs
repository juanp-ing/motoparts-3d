//! Gestor portable de la carpeta `data/` y validación segura de archivos `.glb`.
//!
//! Todos los modelos importados desde Blender se copian dentro de `data/modelos/`
//! con escritura atómica (archivo temporal + `rename`) para que un `.glb` corrupto
//! nunca sobrescriba una maqueta válida existente.

use std::path::{Path, PathBuf};

use crate::db::DbError;
use thiserror::Error;

/// Errores de lectura, validación o copia de activos locales.
#[derive(Debug, Error)]
pub enum StorageError {
    #[error("Error de entrada/salida: {0}")]
    Io(#[from] std::io::Error),
    #[error("Archivo .glb inválido: {0}")]
    InvalidGlb(String),
    #[error("Error de base de datos: {0}")]
    Db(#[from] DbError),
}

/// Administra las rutas relativas portables bajo `<raiz>/data/`.
#[derive(Debug, Clone)]
pub struct DataDir {
    data_root: PathBuf,
}

impl DataDir {
    /// Inicializa la estructura `data/modelos/local` y `data/modelos/piezas`.
    pub fn init(root_dir: &Path) -> Result<Self, StorageError> {
        let data_root = root_dir.join("data");
        std::fs::create_dir_all(data_root.join("modelos").join("local"))?;
        std::fs::create_dir_all(data_root.join("modelos").join("piezas"))?;
        Ok(Self { data_root })
    }

    pub fn data_root(&self) -> &Path {
        &self.data_root
    }

    pub fn db_path(&self) -> PathBuf {
        self.data_root.join("catalogo.db")
    }

    pub fn shop_glb_path(&self) -> PathBuf {
        self.data_root
            .join("modelos")
            .join("local")
            .join("local.glb")
    }

    /// Valida y copia la maqueta del local a `data/modelos/local/local.glb` de forma atómica.
    pub fn import_shop_glb(&self, src: &Path) -> Result<PathBuf, StorageError> {
        let bytes = std::fs::read(src)?;
        self.write_shop_glb_bytes(&bytes)
    }

    /// Valida y escribe bytes de la maqueta del local en `data/modelos/local/local.glb`.
    pub fn write_shop_glb_bytes(&self, bytes: &[u8]) -> Result<PathBuf, StorageError> {
        validate_glb_bytes(bytes)?;
        let dest = self.shop_glb_path();
        write_file_atomic(&dest, bytes)?;
        Ok(dest)
    }

    /// Valida y copia el `.glb` de un repuesto devolviendo su ruta relativa con `/`.
    pub fn import_part_glb(
        &self,
        part_id: i64,
        part_name: &str,
        src: &Path,
    ) -> Result<String, StorageError> {
        let bytes = std::fs::read(src)?;
        self.write_part_glb_bytes(part_id, part_name, &bytes)
    }

    /// Valida y escribe bytes de un repuesto devolviendo su ruta relativa con `/`.
    pub fn write_part_glb_bytes(
        &self,
        part_id: i64,
        part_name: &str,
        bytes: &[u8],
    ) -> Result<String, StorageError> {
        validate_glb_bytes(bytes)?;
        let slug = make_slug(part_name);
        let rel = format!("modelos/piezas/{part_id}_{slug}.glb");
        let dest = self.resolve_rel_path(&rel);
        write_file_atomic(&dest, bytes)?;
        Ok(rel)
    }

    /// Convierte una ruta relativa almacenada en SQLite en ruta absoluta local.
    pub fn resolve_rel_path(&self, rel: &str) -> PathBuf {
        let mut path = self.data_root.clone();
        for segment in rel.split(['/', '\\']) {
            if !segment.is_empty() && segment != "." && segment != ".." {
                path.push(segment);
            }
        }
        path
    }
}

/// Valida encabezado binario glTF 2.0 y que la estructura JSON del `.glb` sea legible.
pub fn validate_glb_bytes(bytes: &[u8]) -> Result<(), StorageError> {
    if bytes.len() < 20 {
        return Err(StorageError::InvalidGlb(
            "El archivo es demasiado pequeño para ser un .glb válido".into(),
        ));
    }

    if &bytes[0..4] != b"glTF" {
        return Err(StorageError::InvalidGlb(
            "Encabezado mágico inválido (se esperaba glTF 2.0 binario)".into(),
        ));
    }

    let version = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    if version != 2 {
        return Err(StorageError::InvalidGlb(format!(
            "Versión glTF no soportada: {version} (se requiere glTF 2.0)"
        )));
    }

    let total_len = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
    if total_len != bytes.len() {
        return Err(StorageError::InvalidGlb(format!(
            "Longitud declarada ({total_len} bytes) distinta al tamaño real ({} bytes)",
            bytes.len()
        )));
    }

    // Validamos carga completa (buffers, imágenes embebidas y presencia de geometría)
    // para no sobrescribir nunca un archivo válido con un .glb vacío o corrupto.
    crate::gltf_loader::load_glb_bytes(bytes)
        .map_err(|err| StorageError::InvalidGlb(err.to_string()))?;

    Ok(())
}

fn write_file_atomic(dest: &Path, bytes: &[u8]) -> Result<(), StorageError> {
    let parent = dest.parent().ok_or_else(|| {
        StorageError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "Ruta destino sin directorio padre",
        ))
    })?;
    std::fs::create_dir_all(parent)?;

    let file_name = dest
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("asset.glb");
    let tmp_path = parent.join(format!(".{file_name}.tmp"));

    if let Err(err) = std::fs::write(&tmp_path, bytes) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err.into());
    }

    if let Err(err) = std::fs::rename(&tmp_path, dest) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err.into());
    }

    Ok(())
}

fn make_slug(name: &str) -> String {
    let normalized = crate::search::normalize_text(name);
    let slug = normalized.replace(' ', "_");
    let trimmed: String = slug.chars().take(40).collect();
    if trimmed.is_empty() {
        "pieza".into()
    } else {
        trimmed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_non_glb_file_without_overwriting_existing_shop_model() {
        let tmp = tempfile::tempdir().unwrap();
        let data = DataDir::init(tmp.path()).unwrap();
        let valid_src = tmp.path().join("valid.glb");
        std::fs::write(&valid_src, crate::demo_assets::build_demo_shop_glb()).unwrap();
        data.import_shop_glb(&valid_src).unwrap();
        let original_bytes = std::fs::read(data.shop_glb_path()).unwrap();

        let corrupt_src = tmp.path().join("renamed_obj.glb");
        std::fs::write(&corrupt_src, b"v 0.0 1.0 2.0\nf 1 2 3\n").unwrap();
        assert!(data.import_shop_glb(&corrupt_src).is_err());
        assert_eq!(std::fs::read(data.shop_glb_path()).unwrap(), original_bytes);
    }

    #[test]
    fn rejects_truncated_glb_header() {
        let mut bytes = crate::demo_assets::build_demo_shop_glb();
        bytes.truncate(bytes.len() - 8);
        assert!(validate_glb_bytes(&bytes).is_err());
    }

    #[test]
    fn rejects_empty_scene_glb_without_overwriting_existing_shop_model() {
        let tmp = tempfile::tempdir().unwrap();
        let data = DataDir::init(tmp.path()).unwrap();
        let valid_src = tmp.path().join("valid.glb");
        std::fs::write(&valid_src, crate::demo_assets::build_demo_shop_glb()).unwrap();
        data.import_shop_glb(&valid_src).unwrap();
        let original_bytes = std::fs::read(data.shop_glb_path()).unwrap();

        // GLB 2.0 sintácticamente válido pero sin mallas (solo un nodo Empty/cámara).
        let mut json =
            br#"{"asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],"nodes":[{"name":"camara"}]}"#
                .to_vec();
        while !json.len().is_multiple_of(4) {
            json.push(b' ');
        }
        let total = 12 + 8 + json.len();
        let mut empty_glb = Vec::with_capacity(total);
        empty_glb.extend_from_slice(b"glTF");
        empty_glb.extend_from_slice(&2u32.to_le_bytes());
        empty_glb.extend_from_slice(&(total as u32).to_le_bytes());
        empty_glb.extend_from_slice(&(json.len() as u32).to_le_bytes());
        empty_glb.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
        empty_glb.extend_from_slice(&json);

        let empty_src = tmp.path().join("empty_scene.glb");
        std::fs::write(&empty_src, &empty_glb).unwrap();
        assert!(data.import_shop_glb(&empty_src).is_err());
        assert_eq!(std::fs::read(data.shop_glb_path()).unwrap(), original_bytes);
    }

    #[test]
    fn import_part_glb_returns_forward_slash_relative_path() {
        let tmp = tempfile::tempdir().unwrap();
        let data = DataDir::init(tmp.path()).unwrap();
        let src = tmp.path().join("pieza.glb");
        std::fs::write(
            &src,
            crate::demo_assets::build_demo_part_glb(crate::demo_assets::DemoPartKind::BrakePads),
        )
        .unwrap();

        let rel = data
            .import_part_glb(7, "Pastillas Freno / Del.", &src)
            .unwrap();
        assert!(rel.starts_with("modelos/piezas/7_"));
        assert!(rel.ends_with(".glb"));
        assert!(!rel.contains('\\'));
        assert!(data.resolve_rel_path(&rel).exists());
    }
}
