//! Cámara orbital 3D, cálculo de apertura de cajón y selección por raycasting.
//!
//! Toda la matemática vive en CPU con `glam` para que podamos probar encuadres
//! degenerados y clics sobre cajones sin depender de una tarjeta gráfica.

use std::collections::HashMap;

use glam::{Mat4, Vec2, Vec3};

use crate::domain::SlideAxis;
use crate::gltf_loader::{Aabb, LoadedScene};

/// Rayo en espacio de mundo usado para detectar clics sobre nodos 3D.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ray {
    pub origin: Vec3,
    pub dir: Vec3,
}

/// Cámara orbital alrededor de un punto objetivo (`target`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OrbitCamera {
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub target: Vec3,
    pub fov_y_rad: f32,
}

impl Default for OrbitCamera {
    fn default() -> Self {
        Self {
            yaw: 0.45,
            pitch: 0.35,
            distance: 4.0,
            target: Vec3::ZERO,
            fov_y_rad: 45f32.to_radians(),
        }
    }
}

impl OrbitCamera {
    /// Ajusta `target` y `distance` para encuadrar completamente cualquier caja envolvente.
    pub fn frame_aabb(&mut self, bounds: Aabb) {
        let safe_radius = bounds.radius().max(0.25);
        let half_fov = (self.fov_y_rad * 0.5).clamp(0.1, 1.2);
        self.target = bounds.center();
        self.distance = (safe_radius / half_fov.sin()) * 1.15;
        self.pitch = self.pitch.clamp(-1.45, 1.45);
    }

    /// Calcula el punto objetivo y distancia ideal para enfocar un cajón sin perder contexto del mueble.
    pub fn focus_drawer_target(&self, drawer_bounds: Aabb, scene_bounds: Aabb) -> (Vec3, f32) {
        let drawer_radius = drawer_bounds.radius().max(0.25);
        let scene_radius = scene_bounds.radius().max(drawer_radius);
        let ideal_dist = (drawer_radius * 4.5).clamp(1.2, (scene_radius * 1.65).max(2.0));
        (drawer_bounds.center(), ideal_dist)
    }

    /// Posición de la cámara en coordenadas de mundo a partir de yaw/pitch/distance.
    pub fn eye_position(&self) -> Vec3 {
        let clamped_pitch = self.pitch.clamp(-1.45, 1.45);
        let clamped_dist = self.distance.clamp(0.2, 500.0);
        let cos_pitch = clamped_pitch.cos();
        let offset = Vec3::new(
            self.yaw.sin() * cos_pitch,
            clamped_pitch.sin(),
            self.yaw.cos() * cos_pitch,
        ) * clamped_dist;
        self.target + offset
    }

    /// Matriz combinada Vista × Proyección en perspectiva.
    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        let safe_aspect = aspect.max(0.05);
        let eye = self.eye_position();
        let view = Mat4::look_at_rh(eye, self.target, Vec3::Y);
        let near = (self.distance * 0.01).clamp(0.02, 0.5);
        let far = (self.distance * 40.0).max(100.0);
        let proj = Mat4::perspective_rh_gl(self.fov_y_rad.clamp(0.2, 2.0), safe_aspect, near, far);
        proj * view
    }

    /// Proyecta un punto de pantalla en píxeles (origen arriba-izquierda) hacia un rayo 3D.
    pub fn screen_ray(&self, cursor_px: Vec2, viewport_size: Vec2) -> Ray {
        let w = viewport_size.x.max(1.0);
        let h = viewport_size.y.max(1.0);
        let ndc_x = (2.0 * cursor_px.x / w) - 1.0;
        let ndc_y = 1.0 - (2.0 * cursor_px.y / h);

        let inv_vp = self.view_proj(w / h).inverse();
        let near_h = inv_vp * glam::Vec4::new(ndc_x, ndc_y, -1.0, 1.0);
        let far_h = inv_vp * glam::Vec4::new(ndc_x, ndc_y, 1.0, 1.0);

        let near = if near_h.w.abs() > 1e-6 {
            near_h.truncate() / near_h.w
        } else {
            self.eye_position()
        };
        let far = if far_h.w.abs() > 1e-6 {
            far_h.truncate() / far_h.w
        } else {
            self.target
        };

        let dir = (far - near).normalize_or_zero();
        Ray {
            origin: self.eye_position(),
            dir: if dir.length_squared() > 1e-6 {
                dir
            } else {
                Vec3::NEG_Z
            },
        }
    }
}

/// Calcula el desplazamiento de apertura parcial (35 % del tamaño en el eje configurado).
pub fn drawer_slide_offset(bounds: Aabb, axis: SlideAxis, progress: f32) -> Vec3 {
    let p = progress.clamp(0.0, 1.0);
    if axis == SlideAxis::None || p <= 0.0 {
        return Vec3::ZERO;
    }
    let size = bounds.size();
    let unit = axis.unit_vec();
    let extent = size.dot(unit.abs());
    unit * (extent * 0.35 * p)
}

/// Devuelve el nombre del nodo más cercano intersectado por el rayo que cumpla `allow`.
pub fn pick_node<F: Fn(&str) -> bool>(
    scene: &LoadedScene,
    ray: Ray,
    node_offsets: &HashMap<String, Vec3>,
    allow: F,
) -> Option<String> {
    let mut best_t = f32::INFINITY;
    let mut best_name: Option<String> = None;

    for node in &scene.nodes {
        if !allow(&node.node_name) {
            continue;
        }
        let offset = node_offsets
            .get(&node.node_name)
            .copied()
            .unwrap_or(Vec3::ZERO);
        let shifted_aabb = node.world_aabb.translated(offset);
        let Some(aabb_t) = ray_aabb_distance(ray, shifted_aabb) else {
            continue;
        };
        if aabb_t >= best_t {
            continue;
        }

        for tri in node.indices.as_chunks::<3>().0 {
            let (Some(v0), Some(v1), Some(v2)) = (
                node.vertices.get(tri[0] as usize),
                node.vertices.get(tri[1] as usize),
                node.vertices.get(tri[2] as usize),
            ) else {
                continue;
            };
            let p0 = Vec3::from(v0.position) + offset;
            let p1 = Vec3::from(v1.position) + offset;
            let p2 = Vec3::from(v2.position) + offset;

            if let Some(t) = ray_triangle_distance(ray, p0, p1, p2) {
                if t > 0.0 && t < best_t {
                    best_t = t;
                    best_name = Some(node.node_name.clone());
                }
            }
        }
    }

    best_name
}

/// Intersección rápida rayo-AABB (método *slab*).
fn ray_aabb_distance(ray: Ray, aabb: Aabb) -> Option<f32> {
    if !aabb.is_valid() {
        return None;
    }

    let mut t_min = 0.0f32;
    let mut t_max = f32::INFINITY;

    for axis in 0..3 {
        let origin = ray.origin[axis];
        let dir = ray.dir[axis];
        let min_b = aabb.min[axis];
        let max_b = aabb.max[axis];

        if dir.abs() < 1e-7 {
            if origin < min_b || origin > max_b {
                return None;
            }
        } else {
            let inv = 1.0 / dir;
            let mut t1 = (min_b - origin) * inv;
            let mut t2 = (max_b - origin) * inv;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            t_min = t_min.max(t1);
            t_max = t_max.min(t2);
            if t_min > t_max {
                return None;
            }
        }
    }

    Some(t_min)
}

/// Intersección exacta rayo-triángulo usando el algoritmo Möller–Trumbore.
fn ray_triangle_distance(ray: Ray, v0: Vec3, v1: Vec3, v2: Vec3) -> Option<f32> {
    let eps = 1e-6;
    let e1 = v1 - v0;
    let e2 = v2 - v0;
    let h = ray.dir.cross(e2);
    let a = e1.dot(h);
    if a.abs() < eps {
        return None;
    }
    let f = 1.0 / a;
    let s = ray.origin - v0;
    let u = f * s.dot(h);
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = f * ray.dir.dot(q);
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = f * e2.dot(q);
    if t > eps {
        Some(t)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn framing_degenerate_zero_size_aabb_never_produces_nan() {
        let mut cam = OrbitCamera::default();
        let zero = Aabb {
            min: Vec3::splat(2.0),
            max: Vec3::splat(2.0),
        };
        cam.frame_aabb(zero);
        let m = cam.view_proj(1.5);
        assert!(!m.is_nan());
        assert!(cam.distance >= 0.5);
    }

    #[test]
    fn raycast_picks_targeted_drawer_node_in_demo_shop() {
        let scene =
            crate::gltf_loader::load_glb_bytes(&crate::demo_assets::build_demo_shop_glb()).unwrap();
        let target_drawer = scene
            .nodes
            .iter()
            .find(|n| n.node_name.starts_with("cajon_"))
            .unwrap();

        let cam = OrbitCamera {
            yaw: 0.0,
            pitch: 0.15,
            distance: 3.0,
            target: target_drawer.world_aabb.center(),
            fov_y_rad: 45f32.to_radians(),
        };
        let ray = Ray {
            origin: cam.eye_position(),
            dir: (target_drawer.world_aabb.center() - cam.eye_position()).normalize(),
        };
        let picked = pick_node(&scene, ray, &HashMap::new(), |name| {
            name.starts_with("cajon_")
        });
        assert_eq!(picked.as_deref(), Some(target_drawer.node_name.as_str()));
    }

    #[test]
    fn screen_ray_at_viewport_center_points_toward_camera_target() {
        let cam = OrbitCamera {
            yaw: 0.2,
            pitch: 0.25,
            distance: 4.5,
            target: Vec3::new(0.5, 1.0, -0.5),
            fov_y_rad: 45f32.to_radians(),
        };
        let ray = cam.screen_ray(Vec2::new(400.0, 300.0), Vec2::new(800.0, 600.0));
        let expected = (cam.target - cam.eye_position()).normalize();
        assert!((ray.dir.dot(expected) - 1.0).abs() < 1e-4);
    }

    #[test]
    fn drawer_slide_offset_moves_35_percent_of_axis_extent() {
        let bounds = Aabb {
            min: Vec3::ZERO,
            max: Vec3::new(1.0, 0.5, 2.0),
        };
        let offset = drawer_slide_offset(bounds, SlideAxis::PosZ, 1.0);
        assert!((offset.z - 0.70).abs() < 1e-4);
        let half = drawer_slide_offset(bounds, SlideAxis::PosZ, 0.5);
        assert!((half.z - 0.35).abs() < 1e-4);
        assert_eq!(
            drawer_slide_offset(bounds, SlideAxis::None, 1.0),
            Vec3::ZERO
        );
    }
}
