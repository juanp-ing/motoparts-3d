//! Punto de entrada nativo de MotoParts 3D.
//!
//! En compilación `release` para Windows ocultamos la ventana de consola negra
//! usando el subsistema gráfico nativo (`windows_subsystem = "windows"`).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;

use eframe::egui::Vec2;
use motoparts_3d::app::MotoPartsApp;

fn resolve_app_root() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            return dir.to_path_buf();
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

fn main() -> eframe::Result<()> {
    let root_dir = resolve_app_root();

    let native_options = eframe::NativeOptions {
        renderer: eframe::Renderer::Glow,
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("MotoParts 3D — Buscador de Repuestos")
            .with_inner_size(Vec2::new(1220.0, 740.0))
            .with_min_inner_size(Vec2::new(900.0, 560.0)),
        ..Default::default()
    };

    eframe::run_native(
        "MotoParts 3D",
        native_options,
        Box::new(move |cc| {
            let app = MotoPartsApp::new(cc, &root_dir).map_err(|msg| {
                Box::new(std::io::Error::other(msg)) as Box<dyn std::error::Error + Send + Sync>
            })?;
            Ok(Box::new(app))
        }),
    )
}
