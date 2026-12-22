//! Controlador de estado (`AppState`) e interfaz de mostrador en `egui`.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use eframe::egui::{self, Color32, Key, RichText, Sense, Stroke, Vec2};
use glam::Vec3;

use crate::db::CatalogDb;
use crate::demo_assets::ensure_demo_seed;
use crate::domain::{format_price, parse_price_input, DrawerConfig, Part, PartDraft, SlideAxis};
use crate::gltf_loader::{load_glb_file, LoadedScene};
use crate::picking::{drawer_slide_offset, pick_node, OrbitCamera, Ray};
use crate::renderer3d::{build_placeholder_part_scene, GlViewport, ViewportRenderParams};
use crate::search::{search_parts, MatchTier, SearchHit};
use crate::storage::{validate_glb_bytes, DataDir};

const ANIM_DURATION_SECS: f32 = 0.35;

/// Formulario temporal para crear o editar un repuesto sin tocar SQLite hasta guardar.
#[derive(Debug, Clone)]
pub struct PartForm {
    pub editing_id: Option<i64>,
    pub name: String,
    pub brand_ref: String,
    pub price_text: String,
    pub original_moto: String,
    pub compatible_motos_text: String,
    pub drawer_node: Option<String>,
    pub existing_model_rel_path: Option<String>,
    pub pending_glb_path: Option<std::path::PathBuf>,
    pub clear_model: bool,
    pub picking_drawer_in_3d: bool,
    pub error: Option<String>,
}

impl PartForm {
    pub fn new_empty(default_drawer: Option<String>) -> Self {
        Self {
            editing_id: None,
            name: String::new(),
            brand_ref: String::new(),
            price_text: String::new(),
            original_moto: String::new(),
            compatible_motos_text: String::new(),
            drawer_node: default_drawer,
            existing_model_rel_path: None,
            pending_glb_path: None,
            clear_model: false,
            picking_drawer_in_3d: false,
            error: None,
        }
    }

    pub fn from_part(part: &Part) -> Self {
        Self {
            editing_id: Some(part.id),
            name: part.name.clone(),
            brand_ref: part.brand_ref.clone(),
            price_text: part.price.to_string(),
            original_moto: part.original_moto.clone(),
            compatible_motos_text: part.compatible_motos.join(", "),
            drawer_node: part.drawer_node.clone(),
            existing_model_rel_path: part.model_rel_path.clone(),
            pending_glb_path: None,
            clear_model: false,
            picking_drawer_in_3d: false,
            error: None,
        }
    }
}

/// Estado puro de negocio, búsqueda y animación (desacoplado de OpenGL para pruebas sin ventana).
pub struct AppState {
    pub data_dir: DataDir,
    pub db: CatalogDb,
    pub parts: Vec<Part>,
    pub drawers: Vec<DrawerConfig>,
    pub search_query: String,
    pub search_hits: Vec<SearchHit>,
    pub selected_part_id: Option<i64>,

    pub editing_quick_price: bool,
    pub quick_price_buffer: String,
    pub quick_price_error: Option<String>,
    pub pending_delete_for: Option<i64>,

    pub status_banner: Option<(String, bool)>,

    pub shop_scene: Option<Arc<LoadedScene>>,
    pub shop_generation: u64,
    pub part_scene: Arc<LoadedScene>,
    pub part_generation: u64,
    pub part_has_custom_model: bool,

    pub shop_camera: OrbitCamera,
    pub part_camera: OrbitCamera,

    anim_active: bool,
    anim_elapsed: f32,
    anim_start_target: Vec3,
    anim_start_distance: f32,
    anim_goal_target: Vec3,
    anim_goal_distance: f32,
    pub slide_progress: f32,
}

impl AppState {
    /// Arranca la aplicación en `root_dir`, siembra los datos de demostración si está vacío
    /// y carga en memoria la maqueta del local y el catálogo.
    pub fn boot(root_dir: &Path) -> Result<Self, String> {
        let data_dir = DataDir::init(root_dir).map_err(|e| e.to_string())?;
        let db = CatalogDb::open(&data_dir.db_path()).map_err(|e| e.to_string())?;
        let _ = ensure_demo_seed(&data_dir, &db).map_err(|e| e.to_string())?;

        let placeholder = Arc::new(build_placeholder_part_scene());
        let mut part_camera = OrbitCamera {
            yaw: 0.55,
            pitch: 0.35,
            distance: 2.2,
            target: Vec3::ZERO,
            fov_y_rad: 42f32.to_radians(),
        };
        part_camera.frame_aabb(placeholder.bounds);

        let mut state = Self {
            data_dir,
            db,
            parts: Vec::new(),
            drawers: Vec::new(),
            search_query: String::new(),
            search_hits: Vec::new(),
            selected_part_id: None,
            editing_quick_price: false,
            quick_price_buffer: String::new(),
            quick_price_error: None,
            pending_delete_for: None,
            status_banner: None,
            shop_scene: None,
            shop_generation: 0,
            part_scene: placeholder,
            part_generation: 1,
            part_has_custom_model: false,
            shop_camera: OrbitCamera::default(),
            part_camera,
            anim_active: false,
            anim_elapsed: 0.0,
            anim_start_target: Vec3::ZERO,
            anim_start_distance: 4.5,
            anim_goal_target: Vec3::ZERO,
            anim_goal_distance: 4.5,
            slide_progress: 0.0,
        };

        if let Err(err) = state.reload_shop_scene_from_disk() {
            state.status_banner = Some((err, true));
        }
        state.reload_catalog(true)?;
        Ok(state)
    }

    pub fn reload_shop_scene_from_disk(&mut self) -> Result<(), String> {
        let path = self.data_dir.shop_glb_path();
        if !path.exists() {
            return Ok(());
        }
        match load_glb_file(&path) {
            Ok(scene) => {
                let names = scene.node_names();
                let _ = self.db.sync_drawers_from_nodes(&names);
                self.shop_camera = OrbitCamera {
                    yaw: 0.42,
                    pitch: 0.32,
                    distance: 5.0,
                    target: scene.bounds.center(),
                    fov_y_rad: 42f32.to_radians(),
                };
                self.shop_camera.frame_aabb(scene.bounds);
                self.shop_scene = Some(Arc::new(scene));
                self.shop_generation = self.shop_generation.wrapping_add(1);
                Ok(())
            }
            Err(err) => {
                let msg = format!("Error cargando maqueta del local: {err}");
                self.status_banner = Some((msg.clone(), true));
                Err(msg)
            }
        }
    }

    pub fn reload_catalog(&mut self, reselect: bool) -> Result<(), String> {
        self.drawers = self.db.list_drawers().map_err(|e| e.to_string())?;
        self.parts = self.db.list_parts().map_err(|e| e.to_string())?;
        self.recompute_search(reselect);
        Ok(())
    }

    pub fn set_search_query(&mut self, query: &str) {
        if self.search_query != query {
            self.search_query = query.to_string();
            self.recompute_search(true);
        }
    }

    fn recompute_search(&mut self, auto_select_first: bool) {
        self.search_hits = search_parts(&self.parts, &self.search_query);
        let current_still_visible = self
            .selected_part_id
            .is_some_and(|id| self.search_hits.iter().any(|h| h.part_id == id));

        if auto_select_first || !current_still_visible {
            let next_id = self.search_hits.first().map(|h| h.part_id);
            self.select_part(next_id);
        }
    }

    pub fn select_part(&mut self, part_id: Option<i64>) {
        if self.selected_part_id == part_id {
            return;
        }
        self.selected_part_id = part_id;
        self.editing_quick_price = false;
        self.quick_price_error = None;
        self.pending_delete_for = None;
        self.reload_selected_part_model();
        self.trigger_drawer_highlight();
    }

    pub fn move_selection(&mut self, delta: isize) {
        if self.search_hits.is_empty() {
            return;
        }
        let current_idx = self
            .selected_part_id
            .and_then(|id| self.search_hits.iter().position(|h| h.part_id == id))
            .unwrap_or(0) as isize;
        let max_idx = (self.search_hits.len() - 1) as isize;
        let next_idx = (current_idx + delta).clamp(0, max_idx) as usize;
        let next_id = self.search_hits[next_idx].part_id;
        self.select_part(Some(next_id));
    }

    pub fn selected_part(&self) -> Option<&Part> {
        let id = self.selected_part_id?;
        self.parts.iter().find(|p| p.id == id)
    }

    pub fn drawer_by_node(&self, node_name: &str) -> Option<&DrawerConfig> {
        self.drawers.iter().find(|d| d.node_name == node_name)
    }

    pub fn reload_selected_part_model(&mut self) {
        let rel_path = self.selected_part().and_then(|p| p.model_rel_path.clone());

        if let Some(rel) = rel_path {
            let full = self.data_dir.resolve_rel_path(&rel);
            match load_glb_file(&full) {
                Ok(scene) => {
                    self.part_camera.frame_aabb(scene.bounds);
                    self.part_scene = Arc::new(scene);
                    self.part_generation = self.part_generation.wrapping_add(1);
                    self.part_has_custom_model = true;
                    return;
                }
                Err(err) => {
                    self.status_banner = Some((
                        format!("No se pudo cargar el modelo 3D del repuesto: {err}"),
                        true,
                    ));
                }
            }
        }

        let placeholder = build_placeholder_part_scene();
        self.part_camera.frame_aabb(placeholder.bounds);
        self.part_scene = Arc::new(placeholder);
        self.part_generation = self.part_generation.wrapping_add(1);
        self.part_has_custom_model = false;
    }

    pub fn arm_delete_selected(&mut self) {
        self.pending_delete_for = self.selected_part_id;
    }

    pub fn is_delete_armed_for_selected(&self) -> bool {
        self.selected_part_id.is_some() && self.pending_delete_for == self.selected_part_id
    }

    pub fn disarm_delete(&mut self) {
        self.pending_delete_for = None;
    }

    pub fn begin_quick_price_edit(&mut self) {
        if let Some(part) = self.selected_part() {
            self.quick_price_buffer = part.price.to_string();
            self.quick_price_error = None;
            self.editing_quick_price = true;
        }
    }

    pub fn commit_quick_price_edit(&mut self) -> Result<(), String> {
        let part_id = self
            .selected_part_id
            .ok_or_else(|| "No hay ningún repuesto seleccionado".to_string())?;
        let new_price = parse_price_input(&self.quick_price_buffer).map_err(|e| {
            let msg = e.to_string();
            self.quick_price_error = Some(msg.clone());
            msg
        })?;
        self.db
            .update_part_price(part_id, new_price)
            .map_err(|e| e.to_string())?;
        if let Some(part) = self.parts.iter_mut().find(|p| p.id == part_id) {
            part.price = new_price;
        }
        self.editing_quick_price = false;
        self.quick_price_error = None;
        self.status_banner = Some((
            format!("Precio actualizado a {}", format_price(new_price)),
            false,
        ));
        Ok(())
    }

    /// Inicia la transición suave (~350 ms) que enfoca la cámara y desliza el cajón activo.
    pub fn trigger_drawer_highlight(&mut self) {
        let target = self
            .selected_part()
            .and_then(|p| p.drawer_node.as_deref())
            .map(ToString::to_string);
        self.trigger_drawer_highlight_for(target.as_deref());
    }

    /// Inicia la transición suave (~350 ms) enfocando el cajón indicado (o el del repuesto activo).
    pub fn trigger_drawer_highlight_for(&mut self, target_node: Option<&str>) {
        self.anim_elapsed = 0.0;
        self.slide_progress = 0.0;
        self.anim_start_target = self.shop_camera.target;
        self.anim_start_distance = self.shop_camera.distance;

        let mut goal_target = self.shop_camera.target;
        let mut goal_dist = self.shop_camera.distance;

        if let (Some(shop), Some(node_name)) = (self.shop_scene.as_ref(), target_node) {
            if let Some(bounds) = shop.node_bounds(node_name) {
                let (t, d) = self.shop_camera.focus_drawer_target(bounds, shop.bounds);
                goal_target = t;
                goal_dist = d;
            }
        }

        self.anim_goal_target = goal_target;
        self.anim_goal_distance = goal_dist;
        self.anim_active = true;
    }

    /// Avanza la transición de cámara/cajón. Devuelve `false` al llegar a reposo (0 % CPU/GPU).
    pub fn advance_animation(&mut self, dt_secs: f32) -> bool {
        if !self.anim_active {
            return false;
        }
        self.anim_elapsed += dt_secs.max(0.0);
        let t = (self.anim_elapsed / ANIM_DURATION_SECS).clamp(0.0, 1.0);
        // Curva ease-out cúbica para una llegada suave en mostrador.
        let eased = 1.0 - (1.0 - t).powi(3);

        self.slide_progress = eased;
        self.shop_camera.target = self.anim_start_target.lerp(self.anim_goal_target, eased);
        self.shop_camera.distance =
            self.anim_start_distance + (self.anim_goal_distance - self.anim_start_distance) * eased;

        if t >= 1.0 {
            self.anim_active = false;
            self.slide_progress = 1.0;
            false
        } else {
            true
        }
    }

    pub fn is_animating(&self) -> bool {
        self.anim_active
    }

    pub fn frame_shop_full(&mut self) {
        self.anim_active = false;
        if let Some(shop) = self.shop_scene.as_ref() {
            self.shop_camera.frame_aabb(shop.bounds);
        }
    }

    pub fn frame_part_full(&mut self) {
        self.part_camera.frame_aabb(self.part_scene.bounds);
    }

    pub fn current_shop_offsets(&self, override_highlight: Option<&str>) -> Vec<(String, Vec3)> {
        let Some(shop) = self.shop_scene.as_ref() else {
            return Vec::new();
        };
        let target_node = override_highlight
            .or_else(|| self.selected_part().and_then(|p| p.drawer_node.as_deref()));
        let Some(node_name) = target_node else {
            return Vec::new();
        };
        let Some(drawer_cfg) = self.drawer_by_node(node_name) else {
            return Vec::new();
        };
        if !drawer_cfg.is_present {
            return Vec::new();
        }
        let Some(bounds) = shop.node_bounds(node_name) else {
            return Vec::new();
        };
        let offset = drawer_slide_offset(bounds, drawer_cfg.slide_axis, self.slide_progress);
        if offset.length_squared() < 1e-8 {
            Vec::new()
        } else {
            vec![(node_name.to_string(), offset)]
        }
    }

    pub fn import_shop_glb_from_path(&mut self, src: &Path) -> Result<(), String> {
        self.data_dir
            .import_shop_glb(src)
            .map_err(|e| e.to_string())?;
        self.reload_shop_scene_from_disk()?;
        self.reload_catalog(false)?;
        self.trigger_drawer_highlight();
        self.status_banner = Some(("Maqueta del local actualizada correctamente".into(), false));
        Ok(())
    }

    pub fn attach_glb_to_selected_part(&mut self, src: &Path) -> Result<(), String> {
        let part = self
            .selected_part()
            .cloned()
            .ok_or_else(|| "Selecciona primero un repuesto".to_string())?;
        let rel = self
            .data_dir
            .import_part_glb(part.id, &part.name, src)
            .map_err(|e| e.to_string())?;
        self.db
            .update_part(
                part.id,
                PartDraft {
                    name: part.name,
                    brand_ref: part.brand_ref,
                    price: part.price,
                    original_moto: part.original_moto,
                    compatible_motos: part.compatible_motos,
                    drawer_node: part.drawer_node,
                    model_rel_path: Some(rel),
                },
            )
            .map_err(|e| e.to_string())?;
        self.reload_catalog(false)?;
        self.reload_selected_part_model();
        self.status_banner = Some(("Modelo 3D del repuesto importado".into(), false));
        Ok(())
    }

    pub fn save_part_form(&mut self, form: &PartForm) -> Result<i64, String> {
        let price = parse_price_input(&form.price_text).map_err(|e| e.to_string())?;

        // Validamos el archivo .glb pendiente ANTES de escribir en SQLite para no dejar
        // registros huérfanos ni crear duplicados si el usuario reintenta guardar.
        let pending_glb_bytes = if let Some(src_glb) = &form.pending_glb_path {
            let bytes = std::fs::read(src_glb)
                .map_err(|e| format!("No se pudo leer el archivo .glb: {e}"))?;
            validate_glb_bytes(&bytes).map_err(|e| e.to_string())?;
            Some(bytes)
        } else {
            None
        };

        let compatibles: Vec<String> = form
            .compatible_motos_text
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let model_rel_path = if form.clear_model {
            None
        } else {
            form.existing_model_rel_path.clone()
        };

        let draft = PartDraft {
            name: form.name.clone(),
            brand_ref: form.brand_ref.clone(),
            price,
            original_moto: form.original_moto.clone(),
            compatible_motos: compatibles,
            drawer_node: form.drawer_node.clone(),
            model_rel_path,
        };

        let saved = match form.editing_id {
            Some(id) => self.db.update_part(id, draft).map_err(|e| e.to_string())?,
            None => self.db.insert_part(draft).map_err(|e| e.to_string())?,
        };

        if let Some(bytes) = pending_glb_bytes {
            let rel = self
                .data_dir
                .write_part_glb_bytes(saved.id, &saved.name, &bytes)
                .map_err(|e| e.to_string())?;
            self.db
                .update_part(
                    saved.id,
                    PartDraft {
                        name: saved.name.clone(),
                        brand_ref: saved.brand_ref.clone(),
                        price: saved.price,
                        original_moto: saved.original_moto.clone(),
                        compatible_motos: saved.compatible_motos.clone(),
                        drawer_node: saved.drawer_node.clone(),
                        model_rel_path: Some(rel),
                    },
                )
                .map_err(|e| e.to_string())?;
        }

        self.reload_catalog(false)?;
        self.selected_part_id = Some(saved.id);
        self.pending_delete_for = None;
        self.reload_selected_part_model();
        self.trigger_drawer_highlight();
        self.status_banner = Some((format!("Repuesto \"{}\" guardado", saved.name), false));
        Ok(saved.id)
    }

    pub fn delete_selected_part(&mut self) -> Result<(), String> {
        let Some(part) = self.selected_part().cloned() else {
            return Ok(());
        };
        self.db.delete_part(part.id).map_err(|e| e.to_string())?;
        self.selected_part_id = None;
        self.pending_delete_for = None;
        self.reload_catalog(true)?;
        self.status_banner = Some((format!("Repuesto \"{}\" eliminado", part.name), false));
        Ok(())
    }
}

/// Aplicación gráfica principal de `eframe`.
pub struct MotoPartsApp {
    state: AppState,
    part_viewport: Arc<Mutex<GlViewport>>,
    shop_viewport: Arc<Mutex<GlViewport>>,
    part_form: Option<PartForm>,
    show_local_config: bool,
    selected_config_node: Option<String>,
    focus_search_requested: bool,
}

impl MotoPartsApp {
    pub fn new(cc: &eframe::CreationContext<'_>, root_dir: &Path) -> Result<Self, String> {
        let mut style = (*cc.egui_ctx.style()).clone();
        style.spacing.item_spacing = Vec2::new(8.0, 6.0);
        style.visuals = egui::Visuals::dark();
        cc.egui_ctx.set_style(style);

        let state = AppState::boot(root_dir)?;
        let part_viewport = Arc::new(Mutex::new(GlViewport::new()));
        let shop_viewport = Arc::new(Mutex::new(GlViewport::new()));

        let app = Self {
            state,
            part_viewport,
            shop_viewport,
            part_form: None,
            show_local_config: false,
            selected_config_node: None,
            focus_search_requested: true,
        };
        app.sync_viewport_scenes();
        Ok(app)
    }

    fn sync_viewport_scenes(&self) {
        if let Ok(mut vp) = self.part_viewport.lock() {
            vp.set_scene(
                self.state.part_generation,
                Arc::clone(&self.state.part_scene),
            );
        }
        if let Some(shop) = self.state.shop_scene.as_ref() {
            if let Ok(mut vp) = self.shop_viewport.lock() {
                vp.set_scene(self.state.shop_generation, Arc::clone(shop));
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let (ctrl_f, esc, arrow_up, arrow_down) = ctx.input(|i| {
            (
                i.modifiers.ctrl && i.key_pressed(Key::F),
                i.key_pressed(Key::Escape),
                i.key_pressed(Key::ArrowUp),
                i.key_pressed(Key::ArrowDown),
            )
        });

        if ctrl_f {
            self.focus_search_requested = true;
        }
        if esc {
            if self.state.editing_quick_price {
                self.state.editing_quick_price = false;
                self.state.quick_price_error = None;
            } else if self.part_form.is_some() {
                self.part_form = None;
            } else if self.show_local_config {
                self.show_local_config = false;
            } else {
                self.focus_search_requested = true;
            }
        }

        if self.part_form.is_none() && !self.show_local_config && !self.state.editing_quick_price {
            if arrow_down {
                self.state.move_selection(1);
                self.sync_viewport_scenes();
            } else if arrow_up {
                self.state.move_selection(-1);
                self.sync_viewport_scenes();
            }
        }
    }

    fn render_top_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("top_search_bar")
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgb(24, 28, 34))
                    .inner_margin(egui::Margin::symmetric(12, 10)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Buscar:").strong().size(15.0));

                    let mut query = self.state.search_query.clone();
                    let edit = egui::TextEdit::singleline(&mut query)
                        .id_salt("counter_search_box")
                        .hint_text("Pieza, referencia o moto (ej: aceite motul, pulsar)")
                        .desired_width((ui.available_width() - 250.0).max(200.0))
                        .font(egui::FontId::proportional(16.0));
                    let resp = ui.add(edit);

                    if self.focus_search_requested {
                        resp.request_focus();
                        self.focus_search_requested = false;
                    }
                    if resp.changed() {
                        self.state.set_search_query(&query);
                        self.sync_viewport_scenes();
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Local 3D").clicked() {
                            self.show_local_config = !self.show_local_config;
                            self.part_form = None;
                        }
                        if ui.button(RichText::new("+ Nuevo").strong()).clicked() {
                            let default_drawer = self
                                .state
                                .drawers
                                .iter()
                                .find(|d| d.is_enabled && d.is_present)
                                .map(|d| d.node_name.clone());
                            self.part_form = Some(PartForm::new_empty(default_drawer));
                            self.show_local_config = false;
                        }
                    });
                });

                let banner = self.state.status_banner.clone();
                if let Some((msg, is_error)) = banner {
                    let color = if is_error {
                        Color32::from_rgb(248, 113, 113)
                    } else {
                        Color32::from_rgb(74, 222, 128)
                    };
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(msg).color(color).small());
                        if ui.small_button("×").clicked() {
                            self.state.status_banner = None;
                        }
                    });
                }
            });
    }

    fn render_results_sidebar(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("results_sidebar")
            .resizable(true)
            .default_width(290.0)
            .width_range(220.0..=420.0)
            .show(ctx, |ui| {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.heading(RichText::new("RESULTADOS").size(13.0).strong());
                    ui.label(
                        RichText::new(format!("({})", self.state.search_hits.len()))
                            .weak()
                            .small(),
                    );
                });
                ui.separator();

                egui::ScrollArea::vertical().show(ui, |ui| {
                    let original_hits: Vec<i64> = self
                        .state
                        .search_hits
                        .iter()
                        .filter(|h| h.tier == MatchTier::OriginalMoto)
                        .map(|h| h.part_id)
                        .collect();
                    let compatible_hits: Vec<i64> = self
                        .state
                        .search_hits
                        .iter()
                        .filter(|h| h.tier == MatchTier::CompatibleMoto)
                        .map(|h| h.part_id)
                        .collect();

                    if !original_hits.is_empty() {
                        ui.label(
                            RichText::new("★ Moto original")
                                .color(Color32::from_rgb(251, 191, 36))
                                .strong(),
                        );
                        for id in original_hits {
                            self.render_result_row(ui, id);
                        }
                        ui.add_space(8.0);
                    }

                    if !compatible_hits.is_empty() {
                        ui.label(
                            RichText::new("○ También compatible")
                                .color(Color32::from_rgb(148, 163, 184))
                                .strong(),
                        );
                        for id in compatible_hits {
                            self.render_result_row(ui, id);
                        }
                    }

                    if self.state.search_hits.is_empty() {
                        ui.add_space(16.0);
                        ui.label(RichText::new("No hay repuestos que coincidan.").weak());
                    }
                });
            });
    }

    fn render_result_row(&mut self, ui: &mut egui::Ui, part_id: i64) {
        let Some(part) = self.state.parts.iter().find(|p| p.id == part_id).cloned() else {
            return;
        };
        let is_selected = self.state.selected_part_id == Some(part_id);
        let fill = if is_selected {
            Color32::from_rgb(44, 62, 84)
        } else {
            Color32::TRANSPARENT
        };
        let stroke = if is_selected {
            Stroke::new(1.0_f32, Color32::from_rgb(96, 165, 250))
        } else {
            Stroke::NONE
        };

        let frame = egui::Frame::new()
            .fill(fill)
            .stroke(stroke)
            .corner_radius(6.0)
            .inner_margin(egui::Margin::symmetric(8, 6));

        let resp = frame
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(&part.name).strong().size(13.5));
                        let sub = if part.brand_ref.is_empty() {
                            part.original_moto.clone()
                        } else {
                            format!("{} · {}", part.original_moto, part.brand_ref)
                        };
                        ui.label(RichText::new(sub).weak().small());
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format_price(part.price))
                                .color(Color32::from_rgb(110, 231, 183))
                                .strong(),
                        );
                    });
                });
            })
            .response
            .interact(Sense::click());

        if resp.clicked() {
            self.state.select_part(Some(part_id));
            self.sync_viewport_scenes();
        }
    }

    fn render_main_detail(&mut self, ui: &mut egui::Ui) {
        let selected = self.state.selected_part().cloned();

        if let Some(ref part) = selected {
            // Cabecera con precio grande editable al vuelo.
            egui::Frame::new()
                .fill(Color32::from_rgb(28, 33, 40))
                .corner_radius(8.0)
                .inner_margin(egui::Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new(part.name.to_uppercase()).size(19.0).strong());
                            let mut meta = Vec::new();
                            if !part.brand_ref.is_empty() {
                                meta.push(format!("Ref: {}", part.brand_ref));
                            }
                            meta.push(format!("Original: {}", part.original_moto));
                            ui.label(RichText::new(meta.join("  |  ")).size(13.5));

                            if !part.compatible_motos.is_empty() {
                                ui.label(
                                    RichText::new(format!(
                                        "También sirve a: {}",
                                        part.compatible_motos.join(", ")
                                    ))
                                    .color(Color32::from_rgb(186, 230, 253))
                                    .size(13.0),
                                );
                            }
                        });

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if self.state.editing_quick_price {
                                if ui.button("Guardar").clicked() {
                                    let _ = self.state.commit_quick_price_edit();
                                }
                                let resp = ui.add(
                                    egui::TextEdit::singleline(&mut self.state.quick_price_buffer)
                                        .desired_width(120.0)
                                        .font(egui::FontId::proportional(20.0)),
                                );
                                if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                                    let _ = self.state.commit_quick_price_edit();
                                }
                                if let Some(err) = &self.state.quick_price_error {
                                    ui.label(RichText::new(err).color(Color32::LIGHT_RED).small());
                                }
                            } else {
                                if ui
                                    .button(RichText::new("✎").size(16.0))
                                    .on_hover_text("Editar precio rápido")
                                    .clicked()
                                {
                                    self.state.begin_quick_price_edit();
                                }
                                ui.label(
                                    RichText::new(format_price(part.price))
                                        .size(26.0)
                                        .strong()
                                        .color(Color32::from_rgb(74, 222, 128)),
                                );
                            }
                        });
                    });

                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if ui.button("Editar repuesto").clicked() {
                            self.part_form = Some(PartForm::from_part(part));
                            self.show_local_config = false;
                        }
                        if self.state.is_delete_armed_for_selected() {
                            if ui
                                .button(
                                    RichText::new("Confirmar eliminar").color(Color32::LIGHT_RED),
                                )
                                .clicked()
                            {
                                let _ = self.state.delete_selected_part();
                                self.sync_viewport_scenes();
                            }
                            if ui.button("Cancelar").clicked() {
                                self.state.disarm_delete();
                            }
                        } else if ui.button("Eliminar").clicked() {
                            self.state.arm_delete_selected();
                        }
                    });
                });

            ui.add_space(10.0);
        } else {
            egui::Frame::new()
                .fill(Color32::from_rgb(28, 33, 40))
                .corner_radius(8.0)
                .inner_margin(egui::Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(
                            "Sin repuesto seleccionado. La maqueta 3D sigue disponible para configurar o elegir cajones.",
                        )
                        .size(14.0)
                        .weak(),
                    );
                });
            ui.add_space(10.0);
        }

        // Doble visor 3D lado a lado: Pieza a la izquierda, Maqueta del local a la derecha.
        let avail_h = (ui.available_height() - 10.0).max(260.0);
        let col_w = ((ui.available_width() - 12.0) * 0.5).max(200.0);
        let part_drawer = selected.as_ref().and_then(|p| p.drawer_node.as_deref());

        ui.horizontal(|ui| {
            // --- Visor de Pieza 3D ---
            ui.allocate_ui_with_layout(
                Vec2::new(col_w, avail_h),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    if selected.is_some() {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("PIEZA EN 3D (.glb)").strong().small());
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.small_button("Centrar vista").clicked() {
                                        self.state.frame_part_full();
                                    }
                                    if ui.small_button("Cargar .glb").clicked() {
                                        if let Some(file) = rfd::FileDialog::new()
                                            .add_filter("Modelo 3D glTF", &["glb"])
                                            .pick_file()
                                        {
                                            if let Err(err) =
                                                self.state.attach_glb_to_selected_part(&file)
                                            {
                                                self.state.status_banner = Some((err, true));
                                            } else {
                                                self.sync_viewport_scenes();
                                            }
                                        }
                                    }
                                },
                            );
                        });

                        let view_size = Vec2::new(
                            ui.available_width(),
                            (ui.available_height() - 24.0).max(180.0),
                        );
                        let (rect, resp) = ui.allocate_exact_size(view_size, Sense::drag());
                        handle_orbit_drag(&resp, &mut self.state.part_camera, ui);

                        let aspect = rect.width() / rect.height().max(1.0);
                        let params = ViewportRenderParams {
                            scene_generation: self.state.part_generation,
                            view_proj: self.state.part_camera.view_proj(aspect),
                            eye_pos: self.state.part_camera.eye_position(),
                            highlighted_node: None,
                            highlight_strength: 0.0,
                            node_offsets: Vec::new(),
                            clear_color: [0.10, 0.12, 0.15, 1.0],
                            dim_non_highlighted: false,
                            ..ViewportRenderParams::default()
                        };
                        ui.painter().add(GlViewport::paint_callback(
                            Arc::clone(&self.part_viewport),
                            rect,
                            params,
                        ));

                        if !self.state.part_has_custom_model {
                            let msg = "Sin modelo 3D (.glb) cargado — usa \"Cargar .glb\"";
                            ui.painter().text(
                                rect.center_bottom() - Vec2::new(0.0, 20.0),
                                egui::Align2::CENTER_CENTER,
                                msg,
                                egui::FontId::proportional(13.0),
                                Color32::from_rgb(251, 191, 36),
                            );
                        }
                        ui.label(
                            RichText::new("Arrastra para rotar · Rueda para zoom")
                                .weak()
                                .small(),
                        );
                    } else {
                        ui.centered_and_justified(|ui| {
                            ui.label(
                                RichText::new("Selecciona o crea un repuesto con \"+ Nuevo\".")
                                    .size(15.0)
                                    .weak(),
                            );
                        });
                    }
                },
            );

            ui.add_space(12.0);

            // --- Visor de Maqueta del Local 3D (siempre visible para configurar o asignar) ---
            self.render_shop_viewport_column(ui, col_w, avail_h, part_drawer);
        });
    }

    fn render_shop_viewport_column(
        &mut self,
        ui: &mut egui::Ui,
        col_w: f32,
        avail_h: f32,
        part_drawer: Option<&str>,
    ) {
        ui.allocate_ui_with_layout(
            Vec2::new(col_w, avail_h),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                let picking_for_form = self
                    .part_form
                    .as_ref()
                    .is_some_and(|f| f.picking_drawer_in_3d);
                let picking_for_local = self.show_local_config;

                ui.horizontal(|ui| {
                    ui.label(RichText::new("MAQUETA DEL LOCAL (.glb)").strong().small());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Centrar local").clicked() {
                            self.state.frame_shop_full();
                        }
                    });
                });

                let view_size = Vec2::new(
                    ui.available_width(),
                    (ui.available_height() - 24.0).max(180.0),
                );
                let (rect, resp) = ui.allocate_exact_size(view_size, Sense::click_and_drag());
                handle_orbit_drag(&resp, &mut self.state.shop_camera, ui);

                let mut active_highlight: Option<String> = if self.show_local_config {
                    self.selected_config_node.clone()
                } else if let Some(form) = &self.part_form {
                    form.drawer_node.clone()
                } else {
                    part_drawer.map(ToString::to_string)
                };

                let offsets = self.state.current_shop_offsets(active_highlight.as_deref());

                if resp.clicked() && (picking_for_form || picking_for_local) {
                    if let (Some(pos), Some(shop)) =
                        (resp.interact_pointer_pos(), self.state.shop_scene.as_ref())
                    {
                        let local_px = glam::Vec2::new(pos.x - rect.left(), pos.y - rect.top());
                        let vp_size = glam::Vec2::new(rect.width(), rect.height());
                        let ray: Ray = self.state.shop_camera.screen_ray(local_px, vp_size);
                        let offset_map: HashMap<String, Vec3> = offsets.iter().cloned().collect();

                        let picked = if picking_for_local {
                            pick_node(shop, ray, &offset_map, |_| true)
                        } else {
                            pick_node(shop, ray, &offset_map, |node_name| {
                                self.state
                                    .drawer_by_node(node_name)
                                    .is_some_and(|d| d.is_enabled && d.is_present)
                            })
                        };

                        if let Some(node_name) = picked {
                            active_highlight = Some(node_name.clone());
                            if picking_for_local {
                                self.selected_config_node = Some(node_name.clone());
                            } else if let Some(form) = self.part_form.as_mut() {
                                form.drawer_node = Some(node_name.clone());
                                form.picking_drawer_in_3d = false;
                            }
                            self.state.trigger_drawer_highlight_for(Some(&node_name));
                        }
                    }
                }

                let aspect = rect.width() / rect.height().max(1.0);
                let params = ViewportRenderParams {
                    scene_generation: self.state.shop_generation,
                    view_proj: self.state.shop_camera.view_proj(aspect),
                    eye_pos: self.state.shop_camera.eye_position(),
                    highlight_color: [0.98, 0.72, 0.14],
                    highlight_strength: if active_highlight.is_some() { 1.0 } else { 0.0 },
                    dim_non_highlighted: active_highlight.is_some(),
                    highlighted_node: active_highlight.clone(),
                    node_offsets: offsets,
                    clear_color: [0.09, 0.11, 0.14, 1.0],
                };
                ui.painter().add(GlViewport::paint_callback(
                    Arc::clone(&self.shop_viewport),
                    rect,
                    params,
                ));

                // Etiqueta del cajón mostrado (o advertencia si desapareció al reimportar Blender).
                match active_highlight.as_deref() {
                    Some(node) => match self.state.drawer_by_node(node) {
                        Some(cfg) if cfg.is_present => {
                            ui.label(
                                RichText::new(format!(
                                    "Cajón: {} ({})",
                                    cfg.display_label, cfg.node_name
                                ))
                                .color(Color32::from_rgb(251, 191, 36))
                                .strong(),
                            );
                        }
                        _ => {
                            ui.label(
                                RichText::new(format!("⚠ Cajón pendiente de reasignar ({node})"))
                                    .color(Color32::from_rgb(248, 113, 113))
                                    .strong(),
                            );
                        }
                    },
                    None => {
                        ui.label(RichText::new("Sin cajón asignado").weak());
                    }
                }
            },
        );
    }

    fn render_part_form_panel(&mut self, ctx: &egui::Context) {
        let Some(mut form) = self.part_form.take() else {
            return;
        };
        let mut keep_open = true;

        egui::SidePanel::right("part_editor_panel")
            .resizable(false)
            .default_width(320.0)
            .show(ctx, |ui| {
                ui.heading(if form.editing_id.is_some() {
                    "Editar repuesto"
                } else {
                    "Nuevo repuesto"
                });
                ui.separator();

                ui.label("Nombre de la pieza *");
                ui.text_edit_singleline(&mut form.name);

                ui.label("Marca / Referencia (opcional)");
                ui.text_edit_singleline(&mut form.brand_ref);

                ui.label("Precio (COP entero) *");
                ui.text_edit_singleline(&mut form.price_text);

                ui.label("Moto original / principal *");
                ui.text_edit_singleline(&mut form.original_moto);

                ui.label("Otras motos compatibles (separadas por coma)");
                ui.text_edit_multiline(&mut form.compatible_motos_text);

                ui.add_space(6.0);
                ui.label("Cajón en la maqueta 3D");
                let selected_label = form
                    .drawer_node
                    .as_deref()
                    .and_then(|n| self.state.drawer_by_node(n))
                    .map(|d| d.display_label.clone())
                    .or_else(|| form.drawer_node.clone())
                    .unwrap_or_else(|| "Sin asignar".into());

                let prev_drawer = form.drawer_node.clone();
                egui::ComboBox::from_id_salt("drawer_picker_combo")
                    .selected_text(selected_label)
                    .width(ui.available_width())
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut form.drawer_node, None, "Sin asignar");
                        for d in &self.state.drawers {
                            if d.is_enabled && d.is_present {
                                ui.selectable_value(
                                    &mut form.drawer_node,
                                    Some(d.node_name.clone()),
                                    &d.display_label,
                                );
                            }
                        }
                    });
                if form.drawer_node != prev_drawer {
                    self.state
                        .trigger_drawer_highlight_for(form.drawer_node.as_deref());
                }

                let pick_btn_text = if form.picking_drawer_in_3d {
                    "Haz clic en un cajón del local 3D..."
                } else {
                    "Elegir cajón con clic en 3D"
                };
                if ui.button(pick_btn_text).clicked() {
                    form.picking_drawer_in_3d = !form.picking_drawer_in_3d;
                }

                ui.add_space(6.0);
                ui.label("Modelo 3D de la pieza (.glb opcional)");
                if let Some(p) = &form.pending_glb_path {
                    ui.label(
                        RichText::new(format!(
                            "Nuevo archivo: {}",
                            p.file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("pieza.glb")
                        ))
                        .color(Color32::from_rgb(74, 222, 128))
                        .small(),
                    );
                } else if let Some(rel) = &form.existing_model_rel_path {
                    if !form.clear_model {
                        ui.label(RichText::new(format!("Actual: {rel}")).weak().small());
                    }
                }
                ui.horizontal(|ui| {
                    if ui.button("Seleccionar .glb").clicked() {
                        if let Some(file) = rfd::FileDialog::new()
                            .add_filter("Modelo 3D glTF", &["glb"])
                            .pick_file()
                        {
                            form.pending_glb_path = Some(file);
                            form.clear_model = false;
                        }
                    }
                    if (form.existing_model_rel_path.is_some() || form.pending_glb_path.is_some())
                        && ui.button("Quitar").clicked()
                    {
                        form.pending_glb_path = None;
                        form.clear_model = true;
                    }
                });

                if let Some(err) = &form.error {
                    ui.add_space(4.0);
                    ui.label(RichText::new(err).color(Color32::LIGHT_RED).small());
                }

                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if ui.button(RichText::new("Guardar").strong()).clicked() {
                        match self.state.save_part_form(&form) {
                            Ok(_) => {
                                self.sync_viewport_scenes();
                                keep_open = false;
                            }
                            Err(err) => {
                                form.error = Some(err);
                            }
                        }
                    }
                    if ui.button("Cancelar").clicked() {
                        keep_open = false;
                    }
                });
            });

        if keep_open {
            self.part_form = Some(form);
        }
    }

    fn render_local_config_panel(&mut self, ctx: &egui::Context) {
        if !self.show_local_config {
            return;
        }
        let mut keep_open = true;

        egui::SidePanel::right("local_3d_config_panel")
            .resizable(false)
            .default_width(330.0)
            .show(ctx, |ui| {
                ui.heading("Configurar Local 3D");
                ui.label(
                    RichText::new(
                        "Haz clic sobre cualquier objeto en la maqueta 3D para marcarlo como cajón, renombrarlo o elegir su eje de apertura.",
                    )
                    .weak()
                    .small(),
                );
                ui.add_space(6.0);

                if ui.button("Importar nuevo local.glb...").clicked() {
                    if let Some(file) = rfd::FileDialog::new()
                        .add_filter("Maqueta Blender glTF", &["glb"])
                        .pick_file()
                    {
                        if let Err(err) = self.state.import_shop_glb_from_path(&file) {
                            self.state.status_banner = Some((err, true));
                        } else {
                            self.sync_viewport_scenes();
                        }
                    }
                }

                ui.separator();

                if let Some(node_name) = self.selected_config_node.clone() {
                    if let Some(mut cfg) = self.state.drawer_by_node(&node_name).cloned() {
                        ui.label(RichText::new(format!("Nodo: {}", cfg.node_name)).strong());
                        if !cfg.is_present {
                            ui.label(
                                RichText::new("⚠ Este nodo no está en el local.glb actual")
                                    .color(Color32::from_rgb(248, 113, 113))
                                    .small(),
                            );
                        }
                        let mut changed = false;
                        changed |= ui
                            .checkbox(&mut cfg.is_enabled, "Habilitar como cajón seleccionable")
                            .changed();
                        ui.label("Etiqueta visible:");
                        changed |= ui.text_edit_singleline(&mut cfg.display_label).changed();
                        ui.label("Eje de deslizamiento:");
                        egui::ComboBox::from_id_salt("slide_axis_combo")
                            .selected_text(cfg.slide_axis.display_name())
                            .show_ui(ui, |ui| {
                                for axis in SlideAxis::ALL {
                                    if ui
                                        .selectable_value(
                                            &mut cfg.slide_axis,
                                            axis,
                                            axis.display_name(),
                                        )
                                        .changed()
                                    {
                                        changed = true;
                                    }
                                }
                            });
                        if changed {
                            let _ = self.state.db.update_drawer_config(&cfg);
                            self.state.drawers = self.state.db.list_drawers().unwrap_or_default();
                            self.state
                                .trigger_drawer_highlight_for(Some(&cfg.node_name));
                        }
                        ui.separator();
                    }
                }

                egui::ScrollArea::vertical().show(ui, |ui| {
                    for drawer in self.state.drawers.clone() {
                        let is_sel = self.selected_config_node.as_deref() == Some(&drawer.node_name);
                        let badge = if !drawer.is_present {
                            "⚠"
                        } else if drawer.is_enabled {
                            "▣"
                        } else {
                            "·"
                        };
                        let text = format!("{badge} {} ({})", drawer.display_label, drawer.node_name);
                        if ui.selectable_label(is_sel, text).clicked() {
                            self.selected_config_node = Some(drawer.node_name.clone());
                            self.state
                                .trigger_drawer_highlight_for(Some(&drawer.node_name));
                        }
                    }
                });

                if ui.button("Cerrar").clicked() {
                    keep_open = false;
                }
            });

        self.show_local_config = keep_open;
    }
}

impl eframe::App for MotoPartsApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_shortcuts(ctx);

        // Solo pedimos redibujado continuo mientras corre la animación corta (350 ms).
        let dt = ctx.input(|i| i.unstable_dt).min(0.05);
        if self.state.advance_animation(dt) {
            ctx.request_repaint();
        }

        self.render_top_bar(ctx);
        self.render_results_sidebar(ctx);
        self.render_part_form_panel(ctx);
        self.render_local_config_panel(ctx);

        egui::CentralPanel::default().show(ctx, |ui| {
            self.render_main_detail(ui);
        });
    }

    fn on_exit(&mut self, gl: Option<&eframe::glow::Context>) {
        if let Some(gl) = gl {
            if let Ok(mut vp) = self.part_viewport.lock() {
                vp.destroy(gl);
            }
            if let Ok(mut vp) = self.shop_viewport.lock() {
                vp.destroy(gl);
            }
        }
    }
}

fn handle_orbit_drag(resp: &egui::Response, cam: &mut OrbitCamera, ui: &egui::Ui) {
    if resp.dragged_by(egui::PointerButton::Primary) {
        let delta = resp.drag_delta();
        cam.yaw -= delta.x * 0.009;
        cam.pitch = (cam.pitch + delta.y * 0.009).clamp(-1.45, 1.45);
    }
    if resp.dragged_by(egui::PointerButton::Secondary)
        || resp.dragged_by(egui::PointerButton::Middle)
    {
        let delta = resp.drag_delta();
        let eye = cam.eye_position();
        let forward = (cam.target - eye).normalize_or_zero();
        let right = forward.cross(Vec3::Y).normalize_or_zero();
        let up = right.cross(forward).normalize_or_zero();
        let pan_scale = cam.distance * 0.0022;
        cam.target += (-right * delta.x + up * delta.y) * pan_scale;
    }
    if resp.hovered() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll.abs() > 0.01 {
            let factor = (1.0 - scroll * 0.0018).clamp(0.7, 1.4);
            cam.distance = (cam.distance * factor).clamp(0.25, 200.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_state_auto_selects_first_search_hit_and_quick_edits_price() {
        let tmp = tempfile::tempdir().unwrap();
        let mut state = AppState::boot(tmp.path()).unwrap();
        state.set_search_query("motul");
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
        assert!(state.advance_animation(0.10));
        assert!(!state.advance_animation(0.30));
    }

    #[test]
    fn invalid_quick_price_keeps_previous_price_unchanged() {
        let tmp = tempfile::tempdir().unwrap();
        let mut state = AppState::boot(tmp.path()).unwrap();
        let original = state.selected_part().unwrap().price;
        state.begin_quick_price_edit();
        state.quick_price_buffer = "-900".into();
        assert!(state.commit_quick_price_edit().is_err());
        assert_eq!(state.selected_part().unwrap().price, original);
    }

    #[test]
    fn save_part_form_with_invalid_pending_glb_does_not_insert_duplicate_or_mutate_db() {
        let tmp = tempfile::tempdir().unwrap();
        let mut state = AppState::boot(tmp.path()).unwrap();
        let count_before = state.parts.len();

        let bad_glb = tmp.path().join("corrupt.glb");
        std::fs::write(&bad_glb, b"not a glb").unwrap();

        let mut form = PartForm::new_empty(Some("cajon_estante1_a1".into()));
        form.name = "Filtro aire prueba".into();
        form.price_text = "18000".into();
        form.original_moto = "NKD 125".into();
        form.pending_glb_path = Some(bad_glb);

        assert!(state.save_part_form(&form).is_err());
        assert_eq!(state.db.list_parts().unwrap().len(), count_before);
        assert_eq!(state.parts.len(), count_before);
    }

    #[test]
    fn trigger_drawer_highlight_targets_override_node_for_local_config() {
        let tmp = tempfile::tempdir().unwrap();
        let mut state = AppState::boot(tmp.path()).unwrap();
        let shop = state.shop_scene.as_ref().unwrap().clone();
        let target_node = shop
            .nodes
            .iter()
            .find(|n| n.node_name == "cajon_estante2_a1")
            .unwrap();
        let expected_center = target_node.world_aabb.center();

        state.trigger_drawer_highlight_for(Some("cajon_estante2_a1"));
        while state.advance_animation(0.05) {}

        assert!((state.shop_camera.target - expected_center).length() < 1e-3);
    }

    #[test]
    fn switching_selected_part_disarms_pending_delete_confirmation() {
        let tmp = tempfile::tempdir().unwrap();
        let mut state = AppState::boot(tmp.path()).unwrap();
        let first_id = state.selected_part().unwrap().id;
        state.arm_delete_selected();
        assert!(state.is_delete_armed_for_selected());

        let other_id = state
            .db
            .insert_part(PartDraft {
                name: "Repuesto de prueba".into(),
                brand_ref: "TEST-01".into(),
                price: 15_000,
                original_moto: "AKT NKD 125".into(),
                compatible_motos: vec![],
                drawer_node: Some("cajon_estante1_a2".into()),
                model_rel_path: None,
            })
            .unwrap()
            .id;
        state.reload_catalog(false).unwrap();
        assert_ne!(other_id, first_id);
        state.select_part(Some(other_id));
        assert!(!state.is_delete_armed_for_selected());
    }

    #[test]
    fn shop_highlight_and_offsets_work_when_no_part_is_selected() {
        let tmp = tempfile::tempdir().unwrap();
        let mut state = AppState::boot(tmp.path()).unwrap();
        state.set_search_query("zzz_no_match");
        assert!(state.selected_part().is_none());

        state.trigger_drawer_highlight_for(Some("cajon_estante1_a1"));
        while state.advance_animation(0.05) {}

        assert!(!state
            .current_shop_offsets(Some("cajon_estante1_a1"))
            .is_empty());
    }
}
