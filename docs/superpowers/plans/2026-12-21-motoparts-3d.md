# MotoParts 3D (Fase 1) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Construir la aplicación nativa de escritorio en Rust (`motoparts-3d`) para buscar repuestos de motos en milisegundos, consultar y editar precios al vuelo, priorizar compatibilidad de motocicletas y visualizar en 3D (`.glb` de Blender) tanto la pieza como el cajón exacto dentro de la maqueta del local.

**Architecture:** Aplicación monolítica modular en Rust con interfaz reactiva `eframe`/`egui` sobre OpenGL 3.3 (`glow`). Los modelos `.glb` se parsean en CPU (`gltf` + `image` + `glam`) con raycasting y cámara orbital desacoplados de la GPU para pruebas deterministas, mientras que los dos visores 3D renderizan bajo demanda en Framebuffers OpenGL (`FBO`) para mantener ~0 % de CPU/GPU en reposo. El catálogo persiste localmente en SQLite (`rusqlite` `bundled`) dentro de una carpeta portable `data/` con rutas relativas.

**Tech Stack:** Rust (stable, edition 2021), `eframe` / `egui` (`glow` backend), `glow`, `gltf`, `glam`, `image` (`png`, `jpeg`), `rusqlite` (`bundled`), `rfd`, `thiserror`, `tempfile` (dev).

**Spec:** `docs/superpowers/specs/2026-12-21-buscador-repuestos-3d-design.md`

## Global Constraints

- **Destino y recursos:** Windows 10/11 (64 bits, `x86_64`) con gráficos integrados OpenGL 3.3+, objetivo < 60 MB de RAM en uso normal y ~0 % de CPU/GPU en reposo (sin bucle continuo a 60 FPS).
- **Cero tecnologías web:** prohibido introducir servidores HTTP, Electron, Tauri o WebView; ejecutable `.exe` nativo con `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` y SQLite estático (`rusqlite` con feature `bundled`).
- **Portabilidad de `data/`:** todos los `.glb` importados se copian dentro de `data/modelos/...` y SQLite solo almacena rutas relativas con separador `/` compatibles entre Windows y Linux; el `.glb` de la pieza es opcional al registrar un repuesto.
- **Código didáctico:** módulos pequeños, responsabilidades claras y comentarios breves en español explicando decisiones clave de Rust (propiedad, errores tipados, FBO OpenGL).
- **Flujo Git, PRs y Autoría estricta:** `main` está protegida por Ruleset en GitHub (prohibido push directo; requiere Pull Request y check `rust-check` en verde). Todo commit y descripción de PR debe llevar **exclusivamente** la autoría de **Juan Pablo Puentes Candanoza (`@juanp-ing`)** — prohibido incluir `Co-Authored-By:` o menciones/firmas de herramientas externas.

## Review Focus

1. **Reemplazo de `local.glb` donde un cajón antiguo desapareció o cambió de nombre en Blender:** los repuestos asignados a ese cajón no deben perderse ni fallar por clave foránea; deben conservar su `drawer_node` y marcar `is_present == false` para mostrar el aviso `"⚠ Cajón pendiente de reasignar"`. *(Cubierto en Task 3)*
2. **Importación de un archivo `.glb` corrupto, truncado o de otro formato renombrado (`.obj`/`.blend`):** el programa no debe hacer `panic!` ni sobrescribir el `local.glb` válido anterior; debe rechazar el archivo con error tipado conservando los activos previos. *(Cubierto en Task 4 y Task 5)*
3. **Búsqueda con guiones, espacios, mayúsculas o tildes mezcladas en códigos y motos (`"pf 102"` / `"PF102"` vs `"PF-102"`, `"bujia"` vs `"Bujía"`):** el motor de búsqueda debe encontrar el repuesto sin exigir puntuación ni acentos exactos. *(Cubierto en Task 2)*
4. **Edición rápida de precio con separadores de miles, símbolo `$` o valores inválidos (`"$ 28.000"`, `"28,000"`, `""`, `"-500"`):** los formatos numéricos con separadores deben convertirse a entero (`28000`) y las entradas vacías o negativas deben rechazarse sin modificar el precio actual. *(Cubierto en Task 1)*
5. **Modelos `.glb` de Blender exportados sin normales, con nodos vacíos o cajas envolventes degeneradas:** el cargador debe calcular normales planas de respaldo, ignorar nodos sin malla y la cámara debe auto-encuadrar sin dividir por cero ni producir `NaN`. *(Cubierto en Task 5 y Task 6)*

---

## Mapa de Archivos

- `Cargo.toml` / `rustfmt.toml` — dependencias exactas, perfil `release` optimizado y formato estándar.
- `src/lib.rs` — reexporta los módulos del dominio y motores para pruebas unitarias e integración.
- `src/domain.rs` — tipos centrales (`SlideAxis`, `DrawerConfig`, `Part`, `PartDraft`, `DomainError`), validación y formato/parseo de precios.
- `src/search.rs` — normalización de texto sin tildes/guiones y ranking en dos niveles (`OriginalMoto` vs `CompatibleMoto`).
- `src/db.rs` — capa SQLite (`CatalogDb`), esquema, CRUD de repuestos, cambio rápido de precio y sincronización resiliente de cajones desde `local.glb`.
- `src/storage.rs` — gestor de la carpeta portable `data/` y validación/copia segura de archivos `.glb`.
- `src/demo_assets.rs` — constructor binario de `.glb` válidos de demostración (maqueta del puesto con 6 cajones `cajon_*` y 3 piezas 3D) y semilla inicial en primer arranque.
- `src/gltf_loader.rs` — cargador `.glb` puro en CPU con jerarquía de transformaciones, texturas embebidas, normales de respaldo y `AABB`.
- `src/picking.rs` — cámara orbital (`OrbitCamera`), desplazamiento de apertura de cajón y raycasting 3D clic→nodo.
- `src/renderer3d.rs` — renderizador OpenGL 3.3 (`glow`) bajo demanda sobre FBO con resaltado de cajón y pieza placeholder.
- `src/app.rs` — estado e interfaz `egui` (buscador con atajos de teclado, ficha con edición rápida de precio, doble visor 3D, formulario de repuesto y configurador de local 3D).
- `src/main.rs` — arranque nativo de `eframe` sin consola en Windows release.
- `scripts/package-windows.sh` — script reproducible para compilar y empaquetar `motoparts-3d.exe` (`x86_64-pc-windows-gnu`).

---

### Task 1: Toolchain, Esqueleto del Crate y Modelo de Dominio

**Files:**
- Create: `Cargo.toml`
- Create: `rustfmt.toml`
- Create: `src/lib.rs`
- Create: `src/domain.rs`
- Create: `src/main.rs`

**Interfaces:**
- Consumes: none
- Produces (`crate::domain`):
  - `SlideAxis` (`PosX`, `NegX`, `PosY`, `NegY`, `PosZ`, `NegZ`, `None`) with `as_str(&self) -> &'static str`, `parse(s: &str) -> Result<Self, DomainError>`, `unit_vec(self) -> glam::Vec3`
  - `DrawerConfig { pub node_name: String, pub display_label: String, pub slide_axis: SlideAxis, pub is_enabled: bool, pub is_present: bool }`
  - `Part { pub id: i64, pub name: String, pub brand_ref: String, pub price: i64, pub original_moto: String, pub compatible_motos: Vec<String>, pub drawer_node: Option<String>, pub model_rel_path: Option<String> }`
  - `PartDraft { pub name: String, pub brand_ref: String, pub price: i64, pub original_moto: String, pub compatible_motos: Vec<String>, pub drawer_node: Option<String>, pub model_rel_path: Option<String> }` with `validate(self) -> Result<PartDraft, DomainError>`
  - `format_price(price: i64) -> String` (`28000` -> `"$ 28.000"`)
  - `parse_price_input(raw: &str) -> Result<i64, DomainError>`

- [ ] **Step 1: Verificar/instalar toolchain Rust estable en espacio de usuario**

Run: `command -v cargo || (curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain stable --component rustfmt,clippy)`
Expected: `cargo --version` y `rustc --version` responden con Rust stable.

- [ ] **Step 2: Crear `Cargo.toml`, `rustfmt.toml`, `src/lib.rs`, `src/main.rs` mínimo y escribir tests fallidos en `src/domain.rs`**

Dependencias en `Cargo.toml`: `eframe = "0.31"`, `glow = "0.16"` (o la reexportada `eframe::glow`), `gltf = "1.4"`, `glam = "0.29"`, `image = { version = "0.25", default-features = false, features = ["png", "jpeg"] }`, `rusqlite = { version = "0.32", features = ["bundled"] }`, `rfd = "0.15"`, `thiserror = "2.0"`, y `[dev-dependencies] tempfile = "3.14"`.

Tests en `src/domain.rs`:
```rust
#[test]
fn formats_cop_integer_prices_with_dot_thousands() {
    assert_eq!(format_price(0), "$ 0");
    assert_eq!(format_price(850), "$ 850");
    assert_eq!(format_price(28_000), "$ 28.000");
    assert_eq!(format_price(1_250_000), "$ 1.250.000");
}

#[test]
fn parses_quick_price_inputs_with_currency_and_separators() {
    assert_eq!(parse_price_input("28000").unwrap(), 28_000);
    assert_eq!(parse_price_input("$ 28.000").unwrap(), 28_000);
    assert_eq!(parse_price_input("28,000").unwrap(), 28_000);
    assert!(parse_price_input("").is_err());
    assert!(parse_price_input("-500").is_err());
    assert!(parse_price_input("28abc").is_err());
}

#[test]
fn part_draft_validation_trims_deduplicates_and_removes_original_moto_from_compatibles() {
    let draft = PartDraft {
        name: "  Pastillas freno del. ".into(),
        brand_ref: " PF-102 ".into(),
        price: 28_000,
        original_moto: "Boxer CT 100".into(),
        compatible_motos: vec![
            "Platino 100".into(),
            "boxer ct 100".into(),
            " platino 100 ".into(),
            "".into(),
        ],
        drawer_node: Some("cajon_a1".into()),
        model_rel_path: None,
    };
    let clean = draft.validate().unwrap();
    assert_eq!(clean.name, "Pastillas freno del.");
    assert_eq!(clean.compatible_motos, vec!["Platino 100"]);
}
```

- [ ] **Step 3: Ejecutar `cargo test --lib domain` para confirmar que falla**

Run: `cargo test --lib domain`
Expected: FAIL (funciones stub / no implementadas).

- [ ] **Step 4: Implementar `src/domain.rs`**

Implementar `SlideAxis`, `DrawerConfig`, `Part`, `PartDraft::validate` (rechaza nombre vacío, `original_moto` vacía o `price < 0`), `format_price` y `parse_price_input` (ignora prefijo `$`, espacios, `.` y `,`, rechaza signo `-` o cualquier otro carácter no numérico).

- [ ] **Step 5: Verificar pruebas y lints**

Run: `cargo test --lib domain && cargo clippy --all-targets -- -D warnings`
Expected: PASS con 0 advertencias.

- [ ] **Step 6: Commit**

```bash
git checkout -b feat/core-domain-and-catalog
git add Cargo.toml Cargo.lock rustfmt.toml src/lib.rs src/main.rs src/domain.rs
git commit -m "feat(domain): definir tipos base, validacion de repuestos y formato de precios"
```

---

### Task 2: Motor de Búsqueda Instantánea y Priorización por Moto

**Files:**
- Create: `src/search.rs`
- Modify: `src/lib.rs`

**Interfaces:**
- Consumes: `crate::domain::Part`
- Produces (`crate::search`):
  - `MatchTier` (`OriginalMoto`, `CompatibleMoto`)
  - `SearchHit { pub part_id: i64, pub tier: MatchTier }`
  - `normalize_text(input: &str) -> String`
  - `search_parts(parts: &[Part], query: &str) -> Vec<SearchHit>`

- [ ] **Step 1: Escribir tests fallidos en `src/search.rs`**

```rust
#[test]
fn prioritizes_original_moto_above_compatible_moto() {
    let parts = vec![
        sample_part(1, "Pastillas freno", "PF-102", "Boxer CT 100", &["Platino 100", "Discover 100"]),
        sample_part(2, "Pastillas freno", "PF-210", "Platino 100", &["Boxer CT 100"]),
    ];
    let hits = search_parts(&parts, "pastilla platino");
    assert_eq!(
        hits,
        vec![
            SearchHit { part_id: 2, tier: MatchTier::OriginalMoto },
            SearchHit { part_id: 1, tier: MatchTier::CompatibleMoto },
        ]
    );
}

#[test]
fn matches_ignoring_accents_case_and_reference_hyphens() {
    let parts = vec![
        sample_part(10, "Bujía Iridium", "NGK-CR8EIX", "Pulsar NS 200", &["Dominar 250"]),
    ];
    assert_eq!(search_parts(&parts, "bujia pulsar")[0].part_id, 10);
    assert_eq!(search_parts(&parts, "ngk cr8eix")[0].part_id, 10);
    assert_eq!(search_parts(&parts, "ngkcr8eix")[0].part_id, 10);
}

#[test]
fn empty_query_returns_all_parts_alphabetically_as_original_tier() {
    let parts = vec![
        sample_part(1, "Kit de arrastre", "", "NKD 125", &[]),
        sample_part(2, "Bujía estándar", "", "Boxer CT 100", &[]),
    ];
    let hits = search_parts(&parts, "   ");
    assert_eq!(hits.iter().map(|h| h.part_id).collect::<Vec<_>>(), vec![2, 1]);
}
```

- [ ] **Step 2: Ejecutar `cargo test --lib search` para confirmar que falla**

Run: `cargo test --lib search`
Expected: FAIL.

- [ ] **Step 3: Implementar `normalize_text` y `search_parts` en `src/search.rs`**

`normalize_text` pasa a minúsculas, reemplaza diacríticos (`áàäâ->a`, `éèëê->e`, `íìïî->i`, `óòöô->o`, `úùüû->u`, `ñ->n`) y sustituye guiones/puntuación por espacios colapsados; además compara tokens contra una variante compacta sin separadores de `brand_ref` para que `"ngkcr8eix"` encuentre `"NGK-CR8EIX"`. Un repuesto cae en `MatchTier::CompatibleMoto` solo cuando al menos un token del query no aparece en `name`/`brand_ref`/`original_moto` y sí aparece en `compatible_motos`; de lo contrario cae en `MatchTier::OriginalMoto`. Dentro de cada grupo ordena por coincidencia en `name`/`brand_ref` y luego alfabéticamente por `name`.

- [ ] **Step 4: Ejecutar pruebas**

Run: `cargo test --lib search && cargo clippy --all-targets -- -D warnings`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/lib.rs src/search.rs
git commit -m "feat(search): implementar busqueda normalizada y ranking moto original vs compatible"
```

---

### Task 3: Persistencia SQLite y Sincronización Resiliente de Cajones

**Files:**
- Create: `src/db.rs`
- Modify: `src/lib.rs`

**Interfaces:**
- Consumes: `crate::domain::{DrawerConfig, Part, PartDraft, SlideAxis}`
- Produces (`crate::db`):
  - `DbError`
  - `CatalogDb::open(path: &Path) -> Result<Self, DbError>`
  - `CatalogDb::open_in_memory() -> Result<Self, DbError>`
  - `CatalogDb::sync_drawers_from_nodes(&self, glb_nodes: &[String]) -> Result<Vec<DrawerConfig>, DbError>`
  - `CatalogDb::update_drawer_config(&self, config: &DrawerConfig) -> Result<(), DbError>`
  - `CatalogDb::list_drawers(&self) -> Result<Vec<DrawerConfig>, DbError>`
  - `CatalogDb::insert_part(&self, draft: PartDraft) -> Result<Part, DbError>`
  - `CatalogDb::update_part(&self, id: i64, draft: PartDraft) -> Result<Part, DbError>`
  - `CatalogDb::update_part_price(&self, id: i64, new_price: i64) -> Result<(), DbError>`
  - `CatalogDb::delete_part(&self, id: i64) -> Result<(), DbError>`
  - `CatalogDb::list_parts(&self) -> Result<Vec<Part>, DbError>`

- [ ] **Step 1: Escribir tests fallidos en `src/db.rs`**

```rust
#[test]
fn crud_parts_and_quick_price_update_roundtrip() {
    let db = CatalogDb::open_in_memory().unwrap();
    db.sync_drawers_from_nodes(&["cajon_estante1_b2".into(), "pared_fondo".into()]).unwrap();

    let created = db.insert_part(PartDraft {
        name: "Pastillas freno".into(),
        brand_ref: "PF-102".into(),
        price: 28_000,
        original_moto: "Boxer CT 100".into(),
        compatible_motos: vec!["Platino 100".into(), "Discover 100".into()],
        drawer_node: Some("cajon_estante1_b2".into()),
        model_rel_path: None,
    }).unwrap();

    db.update_part_price(created.id, 31_500).unwrap();
    let all = db.list_parts().unwrap();
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].price, 31_500);
    assert_eq!(all[0].compatible_motos, vec!["Platino 100", "Discover 100"]);
}

#[test]
fn reloading_shop_glb_preserves_parts_and_flags_missing_drawers() {
    let db = CatalogDb::open_in_memory().unwrap();
    let drawers = db.sync_drawers_from_nodes(&["cajon_a1".into(), "mesa_mostrador".into()]).unwrap();
    assert!(drawers.iter().find(|d| d.node_name == "cajon_a1").unwrap().is_enabled);
    assert!(!drawers.iter().find(|d| d.node_name == "mesa_mostrador").unwrap().is_enabled);

    let part = db.insert_part(PartDraft {
        name: "Bujía".into(),
        brand_ref: "C7HSA".into(),
        price: 12_000,
        original_moto: "NKD 125".into(),
        compatible_motos: vec![],
        drawer_node: Some("cajon_a1".into()),
        model_rel_path: None,
    }).unwrap();

    // Se importa un nuevo local.glb donde cajon_a1 ya no existe
    let updated_drawers = db.sync_drawers_from_nodes(&["cajon_nuevo_b1".into()]).unwrap();
    let old_drawer = updated_drawers.iter().find(|d| d.node_name == "cajon_a1").unwrap();
    assert!(!old_drawer.is_present);

    let reloaded_part = &db.list_parts().unwrap()[0];
    assert_eq!(reloaded_part.id, part.id);
    assert_eq!(reloaded_part.drawer_node.as_deref(), Some("cajon_a1"));
}
```

- [ ] **Step 2: Ejecutar `cargo test --lib db` para confirmar que falla**

Run: `cargo test --lib db`
Expected: FAIL.

- [ ] **Step 3: Implementar `CatalogDb` en `src/db.rs`**

Activar `PRAGMA foreign_keys = ON;`. Crear las tablas del Spec §6.4 añadiendo `is_present INTEGER NOT NULL DEFAULT 1` en `shop_drawers`. En `sync_drawers_from_nodes`: dentro de una transacción, poner `is_present = 0` en todas las filas de `shop_drawers`, hacer `INSERT ... ON CONFLICT(node_name) DO UPDATE SET is_present = 1` (para nodos nuevos, `is_enabled = 1` si `node_name.to_ascii_lowercase().starts_with("cajon_")`, `display_label` legible derivado del nombre quitando prefijo `cajon_` y reemplazando `_` por espacios). Validar `PartDraft` antes de insertar/actualizar.

- [ ] **Step 4: Ejecutar pruebas**

Run: `cargo test --lib db && cargo clippy --all-targets -- -D warnings`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/lib.rs src/db.rs
git commit -m "feat(db): implementar catalogo SQLite y sincronizacion resiliente de cajones"
```

---

### Task 4: Gestor Portable `data/` y Generador de Modelos `.glb` de Demostración

**Files:**
- Create: `src/storage.rs`
- Create: `src/demo_assets.rs`
- Modify: `src/lib.rs`

**Interfaces:**
- Consumes: `crate::db::CatalogDb`, `crate::domain::PartDraft`
- Produces:
  - `crate::storage::{DataDir, StorageError}`:
    - `DataDir::init(root_dir: &Path) -> Result<Self, StorageError>`
    - `DataDir::db_path(&self) -> PathBuf` (`<root>/data/catalogo.db`)
    - `DataDir::shop_glb_path(&self) -> PathBuf` (`<root>/data/modelos/local/local.glb`)
    - `DataDir::import_shop_glb(&self, src: &Path) -> Result<PathBuf, StorageError>`
    - `DataDir::import_part_glb(&self, part_id: i64, part_name: &str, src: &Path) -> Result<String, StorageError>`
    - `DataDir::resolve_rel_path(&self, rel: &str) -> PathBuf`
  - `crate::demo_assets`:
    - `DemoPartKind` (`BrakePads`, `SparkPlug`, `SprocketKit`)
    - `build_demo_shop_glb() -> Vec<u8>` (maqueta con mostrador, 2 estantes y 6 nodos `cajon_estante1_a1`..`cajon_estante2_b1`)
    - `build_demo_part_glb(kind: DemoPartKind) -> Vec<u8>`
    - `ensure_demo_seed(data_dir: &DataDir, db: &CatalogDb) -> Result<bool, StorageError>`

- [ ] **Step 1: Escribir tests fallidos en `src/storage.rs` y `src/demo_assets.rs`**

```rust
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
fn demo_seed_populates_valid_glb_files_and_initial_parts_once() {
    let tmp = tempfile::tempdir().unwrap();
    let data = DataDir::init(tmp.path()).unwrap();
    let db = crate::db::CatalogDb::open(&data.db_path()).unwrap();

    assert!(ensure_demo_seed(&data, &db).unwrap());
    assert!(!ensure_demo_seed(&data, &db).unwrap()); // idempotente
    assert!(data.shop_glb_path().exists());
    assert!(db.list_parts().unwrap().len() >= 3);
}
```

- [ ] **Step 2: Ejecutar `cargo test --lib storage demo_assets` para confirmar que falla**

Run: `cargo test --lib`
Expected: FAIL.

- [ ] **Step 3: Implementar `src/storage.rs` y `src/demo_assets.rs`**

En `storage.rs`, validar encabezado binario glTF 2.0 (`bytes.len() >= 20 && &bytes[0..4] == b"glTF" && u32::from_le_bytes(...) == 2 && total_len == bytes.len()`) y copiar primero a un archivo temporal en el mismo directorio antes de `std::fs::rename` para nunca truncar `local.glb` si algo falla. Devolver siempre rutas relativas con `/` (`"modelos/piezas/1_pastillas_freno.glb"`). En `demo_assets.rs`, empaquetar un chunk JSON glTF 2.0 + chunk `BIN` alineado a 4 bytes con cajas/prismas coloreados que `gltf::import_slice` pueda abrir directamente.

- [ ] **Step 4: Ejecutar pruebas**

Run: `cargo test --lib && cargo clippy --all-targets -- -D warnings`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/lib.rs src/storage.rs src/demo_assets.rs
git commit -m "feat(storage): gestionar carpeta portable data/ y activos .glb de demostracion"
```

---

### Task 5: Cargador `.glb` en CPU (`gltf_loader`)

**Files:**
- Create: `src/gltf_loader.rs`
- Modify: `src/lib.rs`

**Interfaces:**
- Consumes: `gltf`, `glam`, `image`
- Produces (`crate::gltf_loader`):
  - `Aabb { pub min: glam::Vec3, pub max: glam::Vec3 }` with `center(&self) -> glam::Vec3`, `size(&self) -> glam::Vec3`, `radius(&self) -> f32`, `union(self, other: Self) -> Self`
  - `Vertex3D { pub position: [f32; 3], pub normal: [f32; 3], pub uv: [f32; 2], pub color: [f32; 4] }`
  - `RgbaTexture { pub width: u32, pub height: u32, pub pixels: Vec<u8> }`
  - `SceneNodeMesh { pub node_name: String, pub vertices: Vec<Vertex3D>, pub indices: Vec<u32>, pub base_color: [f32; 4], pub texture_index: Option<usize>, pub world_aabb: Aabb }`
  - `LoadedScene { pub nodes: Vec<SceneNodeMesh>, pub textures: Vec<RgbaTexture>, pub bounds: Aabb }` with `node_names(&self) -> Vec<String>`
  - `GltfError`
  - `load_glb_bytes(bytes: &[u8]) -> Result<LoadedScene, GltfError>`
  - `load_glb_file(path: &Path) -> Result<LoadedScene, GltfError>`

- [ ] **Step 1: Escribir tests fallidos en `src/gltf_loader.rs`**

```rust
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
    let n = glam::Vec3::from(scene.nodes[0].vertices[0].normal);
    assert!((n.length() - 1.0).abs() < 1e-3);
}

#[test]
fn corrupt_glb_returns_err_instead_of_panic() {
    assert!(load_glb_bytes(b"glTF\x02\x00\x00\x00\xff\xff\xff\xffcorrupt").is_err());
}
```

- [ ] **Step 2: Ejecutar `cargo test --lib gltf_loader` para confirmar que falla**

Run: `cargo test --lib gltf_loader`
Expected: FAIL.

- [ ] **Step 3: Implementar `src/gltf_loader.rs`**

Usar `gltf::import_slice(bytes)` para leer documento, buffers e imágenes embebidas. Recorrer recursivamente las escenas acumulando `world_transform = parent * Mat4::from_cols_array_2d(&node.transform().matrix())`. Para cada primitiva `Mode::Triangles`: transformar posiciones al espacio de mundo, transformar normales con la matriz normal (`world_transform.inverse().transpose()`, o calcular normal plana por triángulo con `(p1 - p0).cross(p2 - p0).normalize_or_zero()` cuando la primitiva no exportó `NORMAL`), fusionar primitivas de un mismo nodo con nombre estable (`node.name().unwrap_or("nodo_<idx>")`), e ignorar nodos vacíos (cámaras, luces o `Empty` de Blender). Si el archivo no contiene ningún triángulo renderizable, devolver `Err(GltfError::EmptyScene)`.

- [ ] **Step 4: Ejecutar pruebas**

Run: `cargo test --lib gltf_loader && cargo clippy --all-targets -- -D warnings`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/lib.rs src/gltf_loader.rs
git commit -m "feat(gltf): cargar escenas .glb en CPU con jerarquia, texturas y normales de respaldo"
```

---

### Task 6: Cámara Orbital, Deslizamiento de Cajón y Raycasting 3D (`picking`)

**Files:**
- Create: `src/picking.rs`
- Modify: `src/lib.rs`

**Interfaces:**
- Consumes: `crate::domain::SlideAxis`, `crate::gltf_loader::{Aabb, LoadedScene}`
- Produces (`crate::picking`):
  - `Ray { pub origin: glam::Vec3, pub dir: glam::Vec3 }`
  - `OrbitCamera { pub yaw: f32, pub pitch: f32, pub distance: f32, pub target: glam::Vec3, pub fov_y_rad: f32 }` with:
    - `OrbitCamera::default() -> Self`
    - `frame_aabb(&mut self, bounds: Aabb)`
    - `focus_drawer_target(&self, drawer_bounds: Aabb, scene_bounds: Aabb) -> (glam::Vec3, f32)`
    - `view_proj(&self, aspect: f32) -> glam::Mat4`
    - `eye_position(&self) -> glam::Vec3`
    - `screen_ray(&self, cursor_px: glam::Vec2, viewport_size: glam::Vec2) -> Ray`
  - `drawer_slide_offset(bounds: Aabb, axis: SlideAxis, progress: f32) -> glam::Vec3`
  - `pick_node<F: Fn(&str) -> bool>(scene: &LoadedScene, ray: Ray, node_offsets: &std::collections::HashMap<String, glam::Vec3>, allow: F) -> Option<String>`

- [ ] **Step 1: Escribir tests fallidos en `src/picking.rs`**

```rust
#[test]
fn framing_degenerate_zero_size_aabb_never_produces_nan() {
    let mut cam = OrbitCamera::default();
    let zero = Aabb { min: glam::Vec3::splat(2.0), max: glam::Vec3::splat(2.0) };
    cam.frame_aabb(zero);
    let m = cam.view_proj(1.5);
    assert!(!m.is_nan());
    assert!(cam.distance >= 0.5);
}

#[test]
fn raycast_picks_targeted_drawer_node_in_demo_shop() {
    let scene = crate::gltf_loader::load_glb_bytes(&crate::demo_assets::build_demo_shop_glb()).unwrap();
    let target_drawer = scene.nodes.iter().find(|n| n.node_name.starts_with("cajon_")).unwrap();

    let mut cam = OrbitCamera { yaw: 0.0, pitch: 0.15, distance: 3.0, target: target_drawer.world_aabb.center(), fov_y_rad: 45f32.to_radians() };
    let ray = Ray {
        origin: cam.eye_position(),
        dir: (target_drawer.world_aabb.center() - cam.eye_position()).normalize(),
    };
    let picked = pick_node(&scene, ray, &Default::default(), |name| name.starts_with("cajon_"));
    assert_eq!(picked.as_deref(), Some(target_drawer.node_name.as_str()));
}

#[test]
fn drawer_slide_offset_moves_35_percent_of_axis_extent() {
    let bounds = Aabb { min: glam::Vec3::ZERO, max: glam::Vec3::new(1.0, 0.5, 2.0) };
    let offset = drawer_slide_offset(bounds, SlideAxis::PosZ, 1.0);
    assert!((offset.z - 0.70).abs() < 1e-4);
}
```

- [ ] **Step 2: Ejecutar `cargo test --lib picking` para confirmar que falla**

Run: `cargo test --lib picking`
Expected: FAIL.

- [ ] **Step 3: Implementar `src/picking.rs`**

En `frame_aabb`, usar `let safe_radius = bounds.radius().max(0.25);` para evitar distancias nulas o `NaN`. En `drawer_slide_offset`, desplazar `0.35 * extent_on_axis * progress.clamp(0.0, 1.0) * axis.unit_vec()`. En `pick_node`, aplicar el `offset` del nodo a su `world_aabb` y vértices: descartar rápido con intersección rayo-`AABB` (método *slab*) y confirmar distancia exacta `t > 0.0` con Möller–Trumbore sobre sus triángulos, devolviendo el `node_name` con menor `t`.

- [ ] **Step 4: Ejecutar pruebas**

Run: `cargo test --lib picking && cargo clippy --all-targets -- -D warnings`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/lib.rs src/picking.rs
git commit -m "feat(picking): agregar camara orbital, apertura de cajon y raycasting 3D"
```

---

### Task 7: Visores OpenGL 3.3 Bajo Demanda, Interfaz `egui` y Empaquetado `.exe`

**Files:**
- Create: `src/renderer3d.rs`
- Create: `src/app.rs`
- Modify: `src/lib.rs`
- Modify: `src/main.rs`
- Create: `scripts/package-windows.sh`

**Interfaces:**
- Consumes: `crate::domain`, `crate::search`, `crate::db`, `crate::storage`, `crate::demo_assets`, `crate::gltf_loader`, `crate::picking`
- Produces:
  - `crate::renderer3d::GlViewport` (gestiona FBO OpenGL 3.3 `glow`, VAO/VBO/EBO de `LoadedScene`, texturas RGBA, malla placeholder cuando no hay `.glb`, sombreado técnico de 3 luces + tinte emisivo en el nodo resaltado, y bandera `dirty` para no re-ejecutar draw calls cuando la escena y la cámara no cambiaron)
  - `crate::app::MotoPartsApp` (`eframe::App` con buscador instantáneo `Ctrl+F`/`Esc` y navegación `↑`/`↓`, lista agrupada `★ Moto original` / `○ También compatible`, edición rápida de precio `[✎]`, doble visor 3D interactivo, modal crear/editar repuesto con clic directo en cajón 3D + selector `.glb` opcional con `rfd`, y panel `[Local 3D]` para importar `local.glb` y configurar etiquetas/ejes de cajones)
  - Binario `motoparts-3d` (`motoparts-3d.exe` en Windows sin ventana de consola en `release`)

- [ ] **Step 1: Escribir tests de estado/controlador sin ventana en `src/app.rs`**

Separar el controlador puro `AppState` dentro de `src/app.rs` (estado del catálogo, búsqueda activa, selección con flechas `↑`/`↓`, edición rápida de precio y transición de enfoque de 350 ms) para probarlo sin contexto gráfico:

```rust
#[test]
fn app_state_auto_selects_first_search_hit_and_quick_edits_price() {
    let tmp = tempfile::tempdir().unwrap();
    let mut state = AppState::boot(tmp.path()).unwrap();
    state.set_search_query("pastilla");
    let first_id = state.selected_part().unwrap().id;

    state.begin_quick_price_edit();
    state.quick_price_buffer = "33.000".into();
    state.commit_quick_price_edit().unwrap();

    assert_eq!(state.selected_part().unwrap().id, first_id);
    assert_eq!(state.selected_part().unwrap().price, 33_000);
}

#[test]
fn drawer_animation_stops_requesting_repaints_after_350ms() {
    let tmp = tempfile::tempdir().unwrap();
    let mut state = AppState::boot(tmp.path()).unwrap();
    state.trigger_drawer_highlight();
    assert!(state.advance_animation(0.10));  // 100 ms: sigue animando
    assert!(!state.advance_animation(0.30)); // 400 ms acumulado: entra en reposo (0% CPU/GPU)
}
```

- [ ] **Step 2: Ejecutar `cargo test --lib app` para confirmar que falla**

Run: `cargo test --lib app`
Expected: FAIL.

- [ ] **Step 3: Implementar `src/renderer3d.rs`, `src/app.rs`, `src/main.rs` y `scripts/package-windows.sh`**

- En `src/renderer3d.rs`: shaders GLSL `#version 330 core` compatibles con OpenGL 3.3 en Windows/Linux. Cada visor mantiene su propio FBO (`RGBA8` + `DEPTH_COMPONENT24`) registrado como textura en `eframe` o dibujado con `egui_glow::CallbackFn` sobre FBO cacheado; solo redibuja el FBO cuando `dirty == true` (cambio de malla, tamaño, cámara o progreso de animación).
- En `src/app.rs`: implementar `AppState` y `eframe::App for MotoPartsApp` respetando el diseño exacto del Spec §6.1 y §6.2; llamar `ctx.request_repaint()` **únicamente** mientras `advance_animation(dt)` devuelva `true`.
- En `src/main.rs`: incluir `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`, resolver la carpeta junto a `std::env::current_exe()` (con respaldo al directorio actual en desarrollo) y lanzar `eframe::run_native` con `Renderer::Glow`.
- En `scripts/package-windows.sh`: verificar `rustup target add x86_64-pc-windows-gnu` y compilar `cargo build --release --target x86_64-pc-windows-gnu`, generando `dist/motoparts-3d-windows/motoparts-3d.exe` + `LEEME.txt`.

- [ ] **Step 4: Ejecutar suite completa de pruebas, formato y lints**

Run: `cargo fmt --all -- --check && cargo clippy --all-targets -- -D warnings && cargo test --all-targets`
Expected: PASS con 0 errores y 0 advertencias.

- [ ] **Step 5: Commit**

```bash
git add src/lib.rs src/renderer3d.rs src/app.rs src/main.rs scripts/package-windows.sh
git commit -m "feat(ui): integrar visores OpenGL 3.3 bajo demanda, interfaz egui y script Windows .exe"
```
