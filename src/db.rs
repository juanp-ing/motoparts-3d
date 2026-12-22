//! Capa de persistencia local en SQLite (`rusqlite` compilado estáticamente).
//!
//! Usamos la característica `bundled` de `rusqlite` para que el `.exe` de Windows
//! no necesite archivos `.dll` externos en el computador del local.

use std::collections::HashMap;
use std::path::Path;

use crate::domain::{DomainError, DrawerConfig, Part, PartDraft, SlideAxis};
use rusqlite::{params, Connection};
use thiserror::Error;

/// Errores de lectura, escritura o validación en la base de datos SQLite.
#[derive(Debug, Error)]
pub enum DbError {
    #[error("Error de SQLite: {0}")]
    Sql(#[from] rusqlite::Error),
    #[error("Error de validación: {0}")]
    Validation(#[from] DomainError),
    #[error("No se encontró el repuesto con id {0}")]
    PartNotFound(i64),
}

/// Repositorio principal del catálogo de repuestos y configuración de cajones.
pub struct CatalogDb {
    conn: Connection,
}

impl CatalogDb {
    /// Abre (o crea) la base de datos SQLite en disco y garantiza el esquema.
    pub fn open(path: &Path) -> Result<Self, DbError> {
        let conn = Connection::open(path)?;
        let db = Self { conn };
        db.init_schema()?;
        Ok(db)
    }

    /// Crea una base de datos en memoria (ideal para pruebas unitarias rápidas).
    pub fn open_in_memory() -> Result<Self, DbError> {
        let conn = Connection::open_in_memory()?;
        let db = Self { conn };
        db.init_schema()?;
        Ok(db)
    }

    fn init_schema(&self) -> Result<(), DbError> {
        self.conn.execute_batch(
            "PRAGMA foreign_keys = ON;

             CREATE TABLE IF NOT EXISTS app_meta (
                 key   TEXT PRIMARY KEY,
                 value TEXT NOT NULL
             );

             CREATE TABLE IF NOT EXISTS shop_drawers (
                 node_name     TEXT PRIMARY KEY,
                 display_label TEXT NOT NULL,
                 slide_axis    TEXT NOT NULL DEFAULT '+Z',
                 is_enabled    INTEGER NOT NULL DEFAULT 1,
                 is_present    INTEGER NOT NULL DEFAULT 1
             );

             CREATE TABLE IF NOT EXISTS parts (
                 id             INTEGER PRIMARY KEY AUTOINCREMENT,
                 name           TEXT NOT NULL,
                 brand_ref      TEXT NOT NULL DEFAULT '',
                 price          INTEGER NOT NULL,
                 original_moto  TEXT NOT NULL,
                 drawer_node    TEXT REFERENCES shop_drawers(node_name)
                                    ON UPDATE CASCADE ON DELETE SET NULL,
                 model_rel_path TEXT,
                 created_at     TEXT NOT NULL,
                 updated_at     TEXT NOT NULL
             );

             CREATE TABLE IF NOT EXISTS part_compatible_motos (
                 id        INTEGER PRIMARY KEY AUTOINCREMENT,
                 part_id   INTEGER NOT NULL REFERENCES parts(id) ON DELETE CASCADE,
                 moto_name TEXT NOT NULL,
                 position  INTEGER NOT NULL DEFAULT 0
             );",
        )?;
        Ok(())
    }

    /// Sincroniza los nodos de `local.glb` sin borrar ni desconectar repuestos si un cajón desapareció.
    pub fn sync_drawers_from_nodes(
        &self,
        glb_nodes: &[String],
    ) -> Result<Vec<DrawerConfig>, DbError> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("UPDATE shop_drawers SET is_present = 0", [])?;

        {
            let mut stmt = tx.prepare(
                "INSERT INTO shop_drawers (node_name, display_label, slide_axis, is_enabled, is_present)
                 VALUES (?1, ?2, '+Z', ?3, 1)
                 ON CONFLICT(node_name) DO UPDATE SET is_present = 1",
            )?;

            for node_name in glb_nodes {
                let is_drawer = node_name.to_ascii_lowercase().starts_with("cajon_");
                let label = default_drawer_label(node_name);
                stmt.execute(params![node_name, label, i32::from(is_drawer)])?;
            }
        }

        tx.commit()?;
        self.list_drawers()
    }

    /// Actualiza la etiqueta legible, el eje de apertura y la habilitación de un nodo/cajón.
    pub fn update_drawer_config(&self, config: &DrawerConfig) -> Result<(), DbError> {
        let label = if config.display_label.trim().is_empty() {
            default_drawer_label(&config.node_name)
        } else {
            config.display_label.trim().to_string()
        };

        self.conn.execute(
            "UPDATE shop_drawers
             SET display_label = ?2, slide_axis = ?3, is_enabled = ?4
             WHERE node_name = ?1",
            params![
                config.node_name,
                label,
                config.slide_axis.as_str(),
                i32::from(config.is_enabled),
            ],
        )?;
        Ok(())
    }

    /// Lista todos los nodos registrados del local ordenados por etiqueta legible.
    pub fn list_drawers(&self) -> Result<Vec<DrawerConfig>, DbError> {
        let mut stmt = self.conn.prepare(
            "SELECT node_name, display_label, slide_axis, is_enabled, is_present
             FROM shop_drawers
             ORDER BY is_enabled DESC, is_present DESC, LOWER(display_label) ASC, node_name ASC",
        )?;

        let rows = stmt.query_map([], |row| {
            let axis_raw: String = row.get(2)?;
            let axis = SlideAxis::parse(&axis_raw).unwrap_or(SlideAxis::PosZ);
            let is_enabled: i32 = row.get(3)?;
            let is_present: i32 = row.get(4)?;
            Ok(DrawerConfig {
                node_name: row.get(0)?,
                display_label: row.get(1)?,
                slide_axis: axis,
                is_enabled: is_enabled != 0,
                is_present: is_present != 0,
            })
        })?;

        let mut drawers = Vec::new();
        for row in rows {
            drawers.push(row?);
        }
        Ok(drawers)
    }

    /// Valida e inserta un nuevo repuesto junto con sus motos compatibles.
    pub fn insert_part(&self, draft: PartDraft) -> Result<Part, DbError> {
        let clean = draft.validate()?;
        let tx = self.conn.unchecked_transaction()?;

        tx.execute(
            "INSERT INTO parts (name, brand_ref, price, original_moto, drawer_node, model_rel_path, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, datetime('now'), datetime('now'))",
            params![
                clean.name,
                clean.brand_ref,
                clean.price,
                clean.original_moto,
                clean.drawer_node,
                clean.model_rel_path,
            ],
        )?;
        let part_id = tx.last_insert_rowid();

        {
            let mut stmt = tx.prepare(
                "INSERT INTO part_compatible_motos (part_id, moto_name, position)
                 VALUES (?1, ?2, ?3)",
            )?;
            for (idx, moto) in clean.compatible_motos.iter().enumerate() {
                stmt.execute(params![part_id, moto, idx as i64])?;
            }
        }

        tx.commit()?;
        Ok(Part {
            id: part_id,
            name: clean.name,
            brand_ref: clean.brand_ref,
            price: clean.price,
            original_moto: clean.original_moto,
            compatible_motos: clean.compatible_motos,
            drawer_node: clean.drawer_node,
            model_rel_path: clean.model_rel_path,
        })
    }

    /// Actualiza todos los campos de un repuesto existente reemplazando su lista de motos compatibles.
    pub fn update_part(&self, id: i64, draft: PartDraft) -> Result<Part, DbError> {
        let clean = draft.validate()?;
        let tx = self.conn.unchecked_transaction()?;

        let changed = tx.execute(
            "UPDATE parts
             SET name = ?2, brand_ref = ?3, price = ?4, original_moto = ?5,
                 drawer_node = ?6, model_rel_path = ?7, updated_at = datetime('now')
             WHERE id = ?1",
            params![
                id,
                clean.name,
                clean.brand_ref,
                clean.price,
                clean.original_moto,
                clean.drawer_node,
                clean.model_rel_path,
            ],
        )?;
        if changed == 0 {
            return Err(DbError::PartNotFound(id));
        }

        tx.execute(
            "DELETE FROM part_compatible_motos WHERE part_id = ?1",
            params![id],
        )?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO part_compatible_motos (part_id, moto_name, position)
                 VALUES (?1, ?2, ?3)",
            )?;
            for (idx, moto) in clean.compatible_motos.iter().enumerate() {
                stmt.execute(params![id, moto, idx as i64])?;
            }
        }

        tx.commit()?;
        Ok(Part {
            id,
            name: clean.name,
            brand_ref: clean.brand_ref,
            price: clean.price,
            original_moto: clean.original_moto,
            compatible_motos: clean.compatible_motos,
            drawer_node: clean.drawer_node,
            model_rel_path: clean.model_rel_path,
        })
    }

    /// Actualización ultrarrápida únicamente del precio desde el mostrador.
    pub fn update_part_price(&self, id: i64, new_price: i64) -> Result<(), DbError> {
        if new_price < 0 {
            return Err(DomainError::NegativePrice.into());
        }
        let changed = self.conn.execute(
            "UPDATE parts SET price = ?2, updated_at = datetime('now') WHERE id = ?1",
            params![id, new_price],
        )?;
        if changed == 0 {
            return Err(DbError::PartNotFound(id));
        }
        Ok(())
    }

    /// Elimina un repuesto y, por `ON DELETE CASCADE`, sus filas de motos compatibles.
    pub fn delete_part(&self, id: i64) -> Result<(), DbError> {
        self.conn
            .execute("DELETE FROM parts WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// Lista todos los repuestos del catálogo con sus motos compatibles ordenadas.
    pub fn list_parts(&self) -> Result<Vec<Part>, DbError> {
        let mut compat_map: HashMap<i64, Vec<String>> = HashMap::new();
        {
            let mut stmt = self.conn.prepare(
                "SELECT part_id, moto_name
                 FROM part_compatible_motos
                 ORDER BY part_id ASC, position ASC, id ASC",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
            })?;
            for row in rows {
                let (part_id, moto_name) = row?;
                compat_map.entry(part_id).or_default().push(moto_name);
            }
        }

        let mut stmt = self.conn.prepare(
            "SELECT id, name, brand_ref, price, original_moto, drawer_node, model_rel_path
             FROM parts
             ORDER BY LOWER(name) ASC, id ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            let id: i64 = row.get(0)?;
            Ok(Part {
                id,
                name: row.get(1)?,
                brand_ref: row.get(2)?,
                price: row.get(3)?,
                original_moto: row.get(4)?,
                compatible_motos: Vec::new(),
                drawer_node: row.get(5)?,
                model_rel_path: row.get(6)?,
            })
        })?;

        let mut parts = Vec::new();
        for row in rows {
            let mut part = row?;
            if let Some(motos) = compat_map.remove(&part.id) {
                part.compatible_motos = motos;
            }
            parts.push(part);
        }
        Ok(parts)
    }

    /// Guarda un metadato sencillo clave/valor (ej. bandera de semilla de demostración).
    pub fn set_meta(&self, key: &str, value: &str) -> Result<(), DbError> {
        self.conn.execute(
            "INSERT INTO app_meta (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    /// Lee un metadato opcional clave/valor.
    pub fn get_meta(&self, key: &str) -> Result<Option<String>, DbError> {
        let mut stmt = self
            .conn
            .prepare("SELECT value FROM app_meta WHERE key = ?1")?;
        let mut rows = stmt.query(params![key])?;
        if let Some(row) = rows.next()? {
            Ok(Some(row.get(0)?))
        } else {
            Ok(None)
        }
    }
}

/// Convierte un nombre de nodo de Blender (ej. `cajon_estante1_b2`) en etiqueta legible.
fn default_drawer_label(node_name: &str) -> String {
    let lower = node_name.to_ascii_lowercase();
    let stripped = if lower.starts_with("cajon_") {
        &node_name[6..]
    } else {
        node_name
    };
    let clean = stripped.replace(['_', '-'], " ");
    let mut parts = Vec::new();
    for token in clean.split_whitespace() {
        let mut chars = token.chars();
        if let Some(first) = chars.next() {
            let mut word = first.to_uppercase().collect::<String>();
            word.push_str(chars.as_str());
            parts.push(word);
        }
    }
    if parts.is_empty() {
        node_name.to_string()
    } else {
        parts.join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::SlideAxis;

    #[test]
    fn crud_parts_and_quick_price_update_roundtrip() {
        let db = CatalogDb::open_in_memory().unwrap();
        db.sync_drawers_from_nodes(&["cajon_estante1_b2".into(), "pared_fondo".into()])
            .unwrap();

        let created = db
            .insert_part(PartDraft {
                name: "Pastillas freno".into(),
                brand_ref: "PF-102".into(),
                price: 28_000,
                original_moto: "Boxer CT 100".into(),
                compatible_motos: vec!["Platino 100".into(), "Discover 100".into()],
                drawer_node: Some("cajon_estante1_b2".into()),
                model_rel_path: None,
            })
            .unwrap();

        db.update_part_price(created.id, 31_500).unwrap();
        let all = db.list_parts().unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].price, 31_500);
        assert_eq!(all[0].compatible_motos, vec!["Platino 100", "Discover 100"]);

        let updated = db
            .update_part(
                created.id,
                PartDraft {
                    name: "Pastillas freno del.".into(),
                    brand_ref: "PF-102".into(),
                    price: 32_000,
                    original_moto: "Boxer CT 100".into(),
                    compatible_motos: vec!["Platino 110".into()],
                    drawer_node: Some("cajon_estante1_b2".into()),
                    model_rel_path: Some("modelos/piezas/1_pastillas.glb".into()),
                },
            )
            .unwrap();
        assert_eq!(updated.name, "Pastillas freno del.");
        assert_eq!(updated.compatible_motos, vec!["Platino 110"]);

        db.delete_part(created.id).unwrap();
        assert!(db.list_parts().unwrap().is_empty());
    }

    #[test]
    fn reloading_shop_glb_preserves_parts_and_flags_missing_drawers() {
        let db = CatalogDb::open_in_memory().unwrap();
        let drawers = db
            .sync_drawers_from_nodes(&["cajon_a1".into(), "mesa_mostrador".into()])
            .unwrap();
        assert!(
            drawers
                .iter()
                .find(|d| d.node_name == "cajon_a1")
                .unwrap()
                .is_enabled
        );
        assert!(
            !drawers
                .iter()
                .find(|d| d.node_name == "mesa_mostrador")
                .unwrap()
                .is_enabled
        );

        let part = db
            .insert_part(PartDraft {
                name: "Bujía".into(),
                brand_ref: "C7HSA".into(),
                price: 12_000,
                original_moto: "NKD 125".into(),
                compatible_motos: vec![],
                drawer_node: Some("cajon_a1".into()),
                model_rel_path: None,
            })
            .unwrap();

        // Se importa un nuevo local.glb donde cajon_a1 ya no existe
        let updated_drawers = db
            .sync_drawers_from_nodes(&["cajon_nuevo_b1".into()])
            .unwrap();
        let old_drawer = updated_drawers
            .iter()
            .find(|d| d.node_name == "cajon_a1")
            .unwrap();
        assert!(!old_drawer.is_present);

        let reloaded_part = &db.list_parts().unwrap()[0];
        assert_eq!(reloaded_part.id, part.id);
        assert_eq!(reloaded_part.drawer_node.as_deref(), Some("cajon_a1"));
    }

    #[test]
    fn update_drawer_config_persists_label_axis_and_enabled_flag() {
        let db = CatalogDb::open_in_memory().unwrap();
        db.sync_drawers_from_nodes(&["mesa_mostrador".into()])
            .unwrap();
        db.update_drawer_config(&DrawerConfig {
            node_name: "mesa_mostrador".into(),
            display_label: "Gaveta mostrador".into(),
            slide_axis: SlideAxis::NegX,
            is_enabled: true,
            is_present: true,
        })
        .unwrap();

        // Resincronizar no debe sobrescribir la configuración personalizada del usuario.
        let drawers = db
            .sync_drawers_from_nodes(&["mesa_mostrador".into()])
            .unwrap();
        let d = &drawers[0];
        assert_eq!(d.display_label, "Gaveta mostrador");
        assert_eq!(d.slide_axis, SlideAxis::NegX);
        assert!(d.is_enabled);
        assert!(d.is_present);
    }
}
