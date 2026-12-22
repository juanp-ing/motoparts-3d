//! Visores 3D ligeros sobre OpenGL 3.3 (`eframe::glow`) con caché en Framebuffer (`FBO`).
//!
//! Cada visor mantiene su propio FBO fuera de pantalla (`RGBA8` + profundidad 24 bits)
//! y únicamente redibuja la geometría cuando cambia la escena, el tamaño, la cámara o
//! la animación de apertura del cajón. En reposo no repite *draw calls* ni gasta GPU.

use std::collections::HashMap;
use std::num::NonZeroU32;
use std::sync::{Arc, Mutex};

use eframe::egui;
use eframe::egui_glow;
use eframe::glow::{self, HasContext};
use glam::{Mat4, Vec3};

use crate::gltf_loader::{Aabb, LoadedScene, SceneNodeMesh, Vertex3D};

const VERTEX_SHADER_SRC: &str = r#"#version 330 core
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec3 a_normal;
layout(location = 2) in vec2 a_uv;
layout(location = 3) in vec4 a_color;

uniform mat4 u_view_proj;
uniform vec3 u_model_offset;

out vec3 v_normal;
out vec2 v_uv;
out vec4 v_color;
out vec3 v_world_pos;

void main() {
    vec3 world = a_pos + u_model_offset;
    v_world_pos = world;
    v_normal = a_normal;
    v_uv = a_uv;
    v_color = a_color;
    gl_Position = u_view_proj * vec4(world, 1.0);
}
"#;

const FRAGMENT_SHADER_SRC: &str = r#"#version 330 core
in vec3 v_normal;
in vec2 v_uv;
in vec4 v_color;
in vec3 v_world_pos;

uniform sampler2D u_tex;
uniform int u_has_tex;
uniform float u_highlight;
uniform vec3 u_highlight_color;
uniform int u_dimmed;
uniform vec3 u_eye_pos;

out vec4 frag_color;

void main() {
    vec3 n = dot(v_normal, v_normal) > 1e-8 ? normalize(v_normal) : vec3(0.0, 1.0, 0.0);
    if (!gl_FrontFacing) {
        n = -n;
    }

    vec4 base = v_color;
    if (u_has_tex == 1) {
        base *= texture(u_tex, v_uv);
    }

    // Iluminación de estudio relativa a la cámara para leer etiquetas frente y reverso por igual.
    vec3 view_dir = normalize(u_eye_pos - v_world_pos);
    vec3 world_up = abs(view_dir.y) > 0.92 ? vec3(0.0, 0.0, 1.0) : vec3(0.0, 1.0, 0.0);
    vec3 cam_right = normalize(cross(world_up, view_dir));
    vec3 cam_up = normalize(cross(view_dir, cam_right));

    vec3 key_dir = normalize(view_dir * 0.72 + cam_right * 0.42 + cam_up * 0.55);
    vec3 fill_dir = normalize(view_dir * 0.62 - cam_right * 0.68 + cam_up * 0.25);
    vec3 rim_dir = normalize(-view_dir * 0.65 + cam_up * 0.76);

    float key = max(dot(n, key_dir), 0.0) * 0.56;
    float fill = max(dot(n, fill_dir), 0.0) * 0.28;
    float rim = max(dot(n, rim_dir), 0.0) * 0.16;
    float ambient = 0.34;

    vec3 half_vec = normalize(key_dir + view_dir);
    float spec = pow(max(dot(n, half_vec), 0.0), 28.0) * 0.14;

    vec3 lit = base.rgb * (ambient + key + fill + rim) + vec3(spec);

    if (u_dimmed == 1) {
        lit *= 0.82;
    }
    if (u_highlight > 0.001) {
        lit = mix(lit, u_highlight_color, 0.58 * u_highlight) + u_highlight_color * (0.28 * u_highlight);
    }

    frag_color = vec4(clamp(lit, 0.0, 1.0), base.a);
}
"#;

/// Parámetros de dibujo enviados al visor en cada fotograma.
#[derive(Debug, Clone, PartialEq)]
pub struct ViewportRenderParams {
    pub scene_generation: u64,
    pub view_proj: Mat4,
    pub eye_pos: Vec3,
    pub highlighted_node: Option<String>,
    pub highlight_color: [f32; 3],
    pub highlight_strength: f32,
    pub node_offsets: Vec<(String, Vec3)>,
    pub clear_color: [f32; 4],
    pub dim_non_highlighted: bool,
}

impl Default for ViewportRenderParams {
    fn default() -> Self {
        Self {
            scene_generation: 0,
            view_proj: Mat4::IDENTITY,
            eye_pos: Vec3::new(0.0, 1.0, 3.0),
            highlighted_node: None,
            highlight_color: [1.0, 0.72, 0.15],
            highlight_strength: 0.0,
            node_offsets: Vec::new(),
            clear_color: [0.11, 0.13, 0.16, 1.0],
            dim_non_highlighted: false,
        }
    }
}

struct GpuMesh {
    node_name: String,
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    ebo: glow::Buffer,
    index_count: i32,
    texture_index: Option<usize>,
}

struct CachedFbo {
    fbo: glow::Framebuffer,
    color_tex: glow::Texture,
    depth_rb: glow::Renderbuffer,
    width: i32,
    height: i32,
}

struct GlResources {
    program: glow::Program,
    u_view_proj: Option<glow::UniformLocation>,
    u_model_offset: Option<glow::UniformLocation>,
    u_tex: Option<glow::UniformLocation>,
    u_has_tex: Option<glow::UniformLocation>,
    u_highlight: Option<glow::UniformLocation>,
    u_highlight_color: Option<glow::UniformLocation>,
    u_dimmed: Option<glow::UniformLocation>,
    u_eye_pos: Option<glow::UniformLocation>,
    meshes: Vec<GpuMesh>,
    textures: Vec<glow::Texture>,
    fbo: Option<CachedFbo>,
    uploaded_generation: Option<u64>,
    last_params: Option<ViewportRenderParams>,
}

/// Estado compartido entre la interfaz `egui` y el callback OpenGL de `eframe::egui_glow`.
pub struct GlViewport {
    pending_scene: Option<(u64, Arc<LoadedScene>)>,
    current_params: ViewportRenderParams,
    gpu: Option<GlResources>,
}

impl Default for GlViewport {
    fn default() -> Self {
        Self::new()
    }
}

impl GlViewport {
    pub fn new() -> Self {
        Self {
            pending_scene: None,
            current_params: ViewportRenderParams::default(),
            gpu: None,
        }
    }

    /// Programa la subida a GPU de una nueva escena (la memoria CPU ya fue parseada por `gltf_loader`).
    pub fn set_scene(&mut self, generation: u64, scene: Arc<LoadedScene>) {
        self.pending_scene = Some((generation, scene));
    }

    /// Crea un handle listo para pasar a `egui::Painter::add` vía `egui_glow::CallbackFn`.
    pub fn paint_callback(
        viewport: Arc<Mutex<GlViewport>>,
        rect: egui::Rect,
        params: ViewportRenderParams,
    ) -> egui::PaintCallback {
        if let Ok(mut vp) = viewport.lock() {
            vp.current_params = params;
        }
        egui::PaintCallback {
            rect,
            callback: Arc::new(egui_glow::CallbackFn::new(move |info, painter| {
                if let Ok(mut vp) = viewport.lock() {
                    vp.paint(painter.gl(), &info);
                }
            })),
        }
    }

    fn paint(&mut self, gl: &glow::Context, info: &egui::PaintCallbackInfo) {
        let vp = info.viewport_in_pixels();
        let clip = info.clip_rect_in_pixels();
        if vp.width_px <= 1 || vp.height_px <= 1 || clip.width_px <= 0 || clip.height_px <= 0 {
            return;
        }

        unsafe {
            // Guardar estado OpenGL de egui para restaurarlo intacto al terminar.
            let prev_draw_fbo = gl.get_parameter_i32(glow::DRAW_FRAMEBUFFER_BINDING);
            let prev_read_fbo = gl.get_parameter_i32(glow::READ_FRAMEBUFFER_BINDING);
            let mut prev_viewport = [0i32; 4];
            gl.get_parameter_i32_slice(glow::VIEWPORT, &mut prev_viewport);
            let mut prev_scissor = [0i32; 4];
            gl.get_parameter_i32_slice(glow::SCISSOR_BOX, &mut prev_scissor);
            let prev_depth = gl.is_enabled(glow::DEPTH_TEST);
            let prev_cull = gl.is_enabled(glow::CULL_FACE);
            let prev_blend = gl.is_enabled(glow::BLEND);
            let prev_scissor_test = gl.is_enabled(glow::SCISSOR_TEST);

            if self.gpu.is_none() {
                match init_gl_resources(gl) {
                    Ok(res) => self.gpu = Some(res),
                    Err(_) => return,
                }
            }

            let Some(gpu) = self.gpu.as_mut() else {
                return;
            };

            let mut needs_redraw = false;

            if let Some((generation, scene)) = self.pending_scene.take() {
                if gpu.uploaded_generation != Some(generation) {
                    upload_scene(gl, gpu, &scene);
                    gpu.uploaded_generation = Some(generation);
                    needs_redraw = true;
                }
            }

            let fbo_resized = gpu
                .fbo
                .as_ref()
                .map(|f| f.width != vp.width_px || f.height != vp.height_px)
                .unwrap_or(true);
            if fbo_resized {
                recreate_fbo(gl, gpu, vp.width_px, vp.height_px);
                needs_redraw = true;
            }

            if gpu.last_params.as_ref() != Some(&self.current_params) {
                needs_redraw = true;
            }

            if needs_redraw {
                if let Some(fbo) = gpu.fbo.as_ref() {
                    render_scene_to_fbo(gl, gpu, fbo, &self.current_params);
                    gpu.last_params = Some(self.current_params.clone());
                }
            }

            // Blit del FBO cacheado hacia el framebuffer de pantalla (0 draw calls 3D en reposo).
            if let Some(fbo) = gpu.fbo.as_ref() {
                let target_draw =
                    NonZeroU32::new(prev_draw_fbo as u32).map(glow::NativeFramebuffer);
                gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(fbo.fbo));
                gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, target_draw);
                gl.enable(glow::SCISSOR_TEST);
                gl.scissor(
                    clip.left_px,
                    clip.from_bottom_px,
                    clip.width_px,
                    clip.height_px,
                );
                gl.blit_framebuffer(
                    0,
                    0,
                    fbo.width,
                    fbo.height,
                    vp.left_px,
                    vp.from_bottom_px,
                    vp.left_px + vp.width_px,
                    vp.from_bottom_px + vp.height_px,
                    glow::COLOR_BUFFER_BIT,
                    glow::NEAREST,
                );
            }

            // Restaurar estado de OpenGL esperado por egui.
            let prev_draw = NonZeroU32::new(prev_draw_fbo as u32).map(glow::NativeFramebuffer);
            let prev_read = NonZeroU32::new(prev_read_fbo as u32).map(glow::NativeFramebuffer);
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, prev_draw);
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, prev_read);
            gl.viewport(
                prev_viewport[0],
                prev_viewport[1],
                prev_viewport[2],
                prev_viewport[3],
            );
            gl.scissor(
                prev_scissor[0],
                prev_scissor[1],
                prev_scissor[2],
                prev_scissor[3],
            );
            set_cap(gl, glow::DEPTH_TEST, prev_depth);
            set_cap(gl, glow::CULL_FACE, prev_cull);
            set_cap(gl, glow::BLEND, prev_blend);
            set_cap(gl, glow::SCISSOR_TEST, prev_scissor_test);
        }
    }

    /// Libera los recursos OpenGL explícitamente cuando la ventana se cierra.
    pub fn destroy(&mut self, gl: &glow::Context) {
        if let Some(gpu) = self.gpu.take() {
            unsafe {
                clear_scene_buffers(gl, &gpu.meshes, &gpu.textures);
                if let Some(fbo) = gpu.fbo {
                    gl.delete_framebuffer(fbo.fbo);
                    gl.delete_texture(fbo.color_tex);
                    gl.delete_renderbuffer(fbo.depth_rb);
                }
                gl.delete_program(gpu.program);
            }
        }
    }
}

/// Genera una escena 3D placeholder técnica para repuestos que aún no tienen `.glb`.
pub fn build_placeholder_part_scene() -> LoadedScene {
    let min = Vec3::new(-0.45, -0.32, -0.30);
    let max = Vec3::new(0.45, 0.32, 0.30);
    let faces: [([f32; 3], [[f32; 3]; 4]); 6] = [
        (
            [0.0, 0.0, 1.0],
            [
                [min.x, min.y, max.z],
                [max.x, min.y, max.z],
                [max.x, max.y, max.z],
                [min.x, max.y, max.z],
            ],
        ),
        (
            [0.0, 0.0, -1.0],
            [
                [max.x, min.y, min.z],
                [min.x, min.y, min.z],
                [min.x, max.y, min.z],
                [max.x, max.y, min.z],
            ],
        ),
        (
            [1.0, 0.0, 0.0],
            [
                [max.x, min.y, max.z],
                [max.x, min.y, min.z],
                [max.x, max.y, min.z],
                [max.x, max.y, max.z],
            ],
        ),
        (
            [-1.0, 0.0, 0.0],
            [
                [min.x, min.y, min.z],
                [min.x, min.y, max.z],
                [min.x, max.y, max.z],
                [min.x, max.y, min.z],
            ],
        ),
        (
            [0.0, 1.0, 0.0],
            [
                [min.x, max.y, max.z],
                [max.x, max.y, max.z],
                [max.x, max.y, min.z],
                [min.x, max.y, min.z],
            ],
        ),
        (
            [0.0, -1.0, 0.0],
            [
                [min.x, min.y, min.z],
                [max.x, min.y, min.z],
                [max.x, min.y, max.z],
                [min.x, min.y, max.z],
            ],
        ),
    ];

    let mut vertices = Vec::with_capacity(24);
    let mut indices = Vec::with_capacity(36);
    for (i, (normal, corners)) in faces.iter().enumerate() {
        for corner in corners {
            vertices.push(Vertex3D {
                position: *corner,
                normal: *normal,
                uv: [0.0, 0.0],
                color: [0.34, 0.40, 0.49, 1.0],
            });
        }
        let b = (i as u32) * 4;
        indices.extend_from_slice(&[b, b + 1, b + 2, b, b + 2, b + 3]);
    }

    let bounds = Aabb { min, max };
    LoadedScene {
        nodes: vec![SceneNodeMesh {
            node_name: "placeholder_pieza".into(),
            vertices,
            indices,
            base_color: [0.34, 0.40, 0.49, 1.0],
            texture_index: None,
            world_aabb: bounds,
        }],
        textures: Vec::new(),
        bounds,
    }
}

unsafe fn set_cap(gl: &glow::Context, cap: u32, enabled: bool) {
    if enabled {
        gl.enable(cap);
    } else {
        gl.disable(cap);
    }
}

unsafe fn init_gl_resources(gl: &glow::Context) -> Result<GlResources, String> {
    let program = gl.create_program()?;
    let vs = compile_shader(gl, glow::VERTEX_SHADER, VERTEX_SHADER_SRC)?;
    let fs = compile_shader(gl, glow::FRAGMENT_SHADER, FRAGMENT_SHADER_SRC)?;
    gl.attach_shader(program, vs);
    gl.attach_shader(program, fs);
    gl.link_program(program);
    gl.delete_shader(vs);
    gl.delete_shader(fs);

    if !gl.get_program_link_status(program) {
        let log = gl.get_program_info_log(program);
        gl.delete_program(program);
        return Err(format!("Error enlazando shader OpenGL: {log}"));
    }

    Ok(GlResources {
        u_view_proj: gl.get_uniform_location(program, "u_view_proj"),
        u_model_offset: gl.get_uniform_location(program, "u_model_offset"),
        u_tex: gl.get_uniform_location(program, "u_tex"),
        u_has_tex: gl.get_uniform_location(program, "u_has_tex"),
        u_highlight: gl.get_uniform_location(program, "u_highlight"),
        u_highlight_color: gl.get_uniform_location(program, "u_highlight_color"),
        u_dimmed: gl.get_uniform_location(program, "u_dimmed"),
        u_eye_pos: gl.get_uniform_location(program, "u_eye_pos"),
        program,
        meshes: Vec::new(),
        textures: Vec::new(),
        fbo: None,
        uploaded_generation: None,
        last_params: None,
    })
}

unsafe fn compile_shader(gl: &glow::Context, kind: u32, src: &str) -> Result<glow::Shader, String> {
    let shader = gl.create_shader(kind)?;
    gl.shader_source(shader, src);
    gl.compile_shader(shader);
    if !gl.get_shader_compile_status(shader) {
        let log = gl.get_shader_info_log(shader);
        gl.delete_shader(shader);
        return Err(format!("Error compilando shader: {log}"));
    }
    Ok(shader)
}

unsafe fn clear_scene_buffers(gl: &glow::Context, meshes: &[GpuMesh], textures: &[glow::Texture]) {
    for mesh in meshes {
        gl.delete_vertex_array(mesh.vao);
        gl.delete_buffer(mesh.vbo);
        gl.delete_buffer(mesh.ebo);
    }
    for &tex in textures {
        gl.delete_texture(tex);
    }
}

unsafe fn upload_scene(gl: &glow::Context, gpu: &mut GlResources, scene: &LoadedScene) {
    clear_scene_buffers(gl, &gpu.meshes, &gpu.textures);
    gpu.meshes.clear();
    gpu.textures.clear();

    for tex in &scene.textures {
        if let Ok(gl_tex) = gl.create_texture() {
            gl.bind_texture(glow::TEXTURE_2D, Some(gl_tex));
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MIN_FILTER,
                glow::LINEAR as i32,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MAG_FILTER,
                glow::LINEAR as i32,
            );
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::REPEAT as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::REPEAT as i32);
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGBA8 as i32,
                tex.width as i32,
                tex.height as i32,
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(Some(&tex.pixels)),
            );
            gl.bind_texture(glow::TEXTURE_2D, None);
            gpu.textures.push(gl_tex);
        }
    }

    let stride = (12 * std::mem::size_of::<f32>()) as i32;

    for node in &scene.nodes {
        let (Ok(vao), Ok(vbo), Ok(ebo)) = (
            gl.create_vertex_array(),
            gl.create_buffer(),
            gl.create_buffer(),
        ) else {
            continue;
        };

        let mut vertex_floats = Vec::with_capacity(node.vertices.len() * 12);
        for v in &node.vertices {
            vertex_floats.extend_from_slice(&v.position);
            vertex_floats.extend_from_slice(&v.normal);
            vertex_floats.extend_from_slice(&v.uv);
            vertex_floats.extend_from_slice(&v.color);
        }

        let vertex_bytes = std::slice::from_raw_parts(
            vertex_floats.as_ptr() as *const u8,
            std::mem::size_of_val(vertex_floats.as_slice()),
        );
        let index_bytes = std::slice::from_raw_parts(
            node.indices.as_ptr() as *const u8,
            std::mem::size_of_val(node.indices.as_slice()),
        );

        gl.bind_vertex_array(Some(vao));
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
        gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, vertex_bytes, glow::STATIC_DRAW);

        gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(ebo));
        gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, index_bytes, glow::STATIC_DRAW);

        // position (vec3)
        gl.enable_vertex_attrib_array(0);
        gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, stride, 0);
        // normal (vec3)
        gl.enable_vertex_attrib_array(1);
        gl.vertex_attrib_pointer_f32(1, 3, glow::FLOAT, false, stride, 12);
        // uv (vec2)
        gl.enable_vertex_attrib_array(2);
        gl.vertex_attrib_pointer_f32(2, 2, glow::FLOAT, false, stride, 24);
        // color (vec4)
        gl.enable_vertex_attrib_array(3);
        gl.vertex_attrib_pointer_f32(3, 4, glow::FLOAT, false, stride, 32);

        gl.bind_vertex_array(None);

        gpu.meshes.push(GpuMesh {
            node_name: node.node_name.clone(),
            vao,
            vbo,
            ebo,
            index_count: node.indices.len() as i32,
            texture_index: node.texture_index,
        });
    }
}

unsafe fn recreate_fbo(gl: &glow::Context, gpu: &mut GlResources, width: i32, height: i32) {
    if let Some(old) = gpu.fbo.take() {
        gl.delete_framebuffer(old.fbo);
        gl.delete_texture(old.color_tex);
        gl.delete_renderbuffer(old.depth_rb);
    }

    let (Ok(fbo), Ok(color_tex), Ok(depth_rb)) = (
        gl.create_framebuffer(),
        gl.create_texture(),
        gl.create_renderbuffer(),
    ) else {
        return;
    };

    gl.bind_texture(glow::TEXTURE_2D, Some(color_tex));
    gl.tex_parameter_i32(
        glow::TEXTURE_2D,
        glow::TEXTURE_MIN_FILTER,
        glow::NEAREST as i32,
    );
    gl.tex_parameter_i32(
        glow::TEXTURE_2D,
        glow::TEXTURE_MAG_FILTER,
        glow::NEAREST as i32,
    );
    gl.tex_image_2d(
        glow::TEXTURE_2D,
        0,
        glow::RGBA8 as i32,
        width,
        height,
        0,
        glow::RGBA,
        glow::UNSIGNED_BYTE,
        glow::PixelUnpackData::Slice(None),
    );
    gl.bind_texture(glow::TEXTURE_2D, None);

    gl.bind_renderbuffer(glow::RENDERBUFFER, Some(depth_rb));
    gl.renderbuffer_storage(glow::RENDERBUFFER, glow::DEPTH_COMPONENT24, width, height);
    gl.bind_renderbuffer(glow::RENDERBUFFER, None);

    gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
    gl.framebuffer_texture_2d(
        glow::FRAMEBUFFER,
        glow::COLOR_ATTACHMENT0,
        glow::TEXTURE_2D,
        Some(color_tex),
        0,
    );
    gl.framebuffer_renderbuffer(
        glow::FRAMEBUFFER,
        glow::DEPTH_ATTACHMENT,
        glow::RENDERBUFFER,
        Some(depth_rb),
    );
    gl.bind_framebuffer(glow::FRAMEBUFFER, None);

    gpu.fbo = Some(CachedFbo {
        fbo,
        color_tex,
        depth_rb,
        width,
        height,
    });
}

unsafe fn render_scene_to_fbo(
    gl: &glow::Context,
    gpu: &GlResources,
    fbo: &CachedFbo,
    params: &ViewportRenderParams,
) {
    gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo.fbo));
    gl.viewport(0, 0, fbo.width, fbo.height);
    gl.disable(glow::SCISSOR_TEST);
    gl.enable(glow::DEPTH_TEST);
    gl.disable(glow::CULL_FACE);
    gl.disable(glow::BLEND);

    gl.clear_color(
        params.clear_color[0],
        params.clear_color[1],
        params.clear_color[2],
        params.clear_color[3],
    );
    gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);

    gl.use_program(Some(gpu.program));
    let vp_arr = params.view_proj.to_cols_array();
    gl.uniform_matrix_4_f32_slice(gpu.u_view_proj.as_ref(), false, &vp_arr);
    gl.uniform_3_f32(
        gpu.u_highlight_color.as_ref(),
        params.highlight_color[0],
        params.highlight_color[1],
        params.highlight_color[2],
    );
    gl.uniform_3_f32(
        gpu.u_eye_pos.as_ref(),
        params.eye_pos.x,
        params.eye_pos.y,
        params.eye_pos.z,
    );
    gl.uniform_1_i32(gpu.u_tex.as_ref(), 0);

    let offsets: HashMap<&str, Vec3> = params
        .node_offsets
        .iter()
        .map(|(k, v)| (k.as_str(), *v))
        .collect();

    for mesh in &gpu.meshes {
        let offset = offsets
            .get(mesh.node_name.as_str())
            .copied()
            .unwrap_or(Vec3::ZERO);
        let is_highlighted = params.highlighted_node.as_deref() == Some(mesh.node_name.as_str());

        gl.uniform_3_f32(gpu.u_model_offset.as_ref(), offset.x, offset.y, offset.z);
        gl.uniform_1_f32(
            gpu.u_highlight.as_ref(),
            if is_highlighted {
                params.highlight_strength
            } else {
                0.0
            },
        );
        gl.uniform_1_i32(
            gpu.u_dimmed.as_ref(),
            i32::from(params.dim_non_highlighted && !is_highlighted),
        );

        if let Some(gl_tex) = mesh.texture_index.and_then(|i| gpu.textures.get(i)) {
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(*gl_tex));
            gl.uniform_1_i32(gpu.u_has_tex.as_ref(), 1);
        } else {
            gl.uniform_1_i32(gpu.u_has_tex.as_ref(), 0);
        }

        gl.bind_vertex_array(Some(mesh.vao));
        gl.draw_elements(glow::TRIANGLES, mesh.index_count, glow::UNSIGNED_INT, 0);
    }

    gl.bind_vertex_array(None);
    gl.bind_texture(glow::TEXTURE_2D, None);
    gl.use_program(None);
}
