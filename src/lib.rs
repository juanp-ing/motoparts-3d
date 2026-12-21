//! Biblioteca principal de **MotoParts 3D**.
//!
//! Separamos la lógica del programa en `lib.rs` (y sus módulos) para poder
//! ejecutar pruebas unitarias e integración rápidas sin necesidad de abrir
//! una ventana gráfica. El ejecutable `src/main.rs` solo arranca la interfaz.

pub mod app;
pub mod db;
pub mod demo_assets;
pub mod domain;
pub mod gltf_loader;
pub mod picking;
pub mod renderer3d;
pub mod search;
pub mod storage;
