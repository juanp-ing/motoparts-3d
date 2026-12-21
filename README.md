# MotoParts 3D

Aplicación nativa de escritorio en **Rust** para búsqueda instantánea de repuestos de motocicletas, consulta de compatibilidad entre modelos, control de precios en mostrador y localización espacial exacta de cajones mediante **modelos 3D (`.glb`) exportados desde Blender**.

Diseñada específicamente para operar con fluidez y consumo mínimo de recursos en computadores Windows modestos sin conexión a internet.

---

## Características Principales (Fase 1)

- **Búsqueda en tiempo real (< 5 ms):** filtrado instantáneo por nombre de pieza, marca/referencia o motocicleta, tolerante a mayúsculas, tildes y guiones.
- **Priorización por compatibilidad mecánica:** separa visualmente las coincidencias por **moto original/principal** frente a **motos compatibles secundarias**.
- **Gestión ágil de precios:** visualización destacada en mostrador con edición rápida en línea en un clic.
- **Doble visor 3D interactivo (OpenGL 3.3):**
  - **Visor de pieza (`.glb`):** rotación orbital y zoom con auto-encuadre automático por caja envolvente (`AABB`).
  - **Maqueta del local (`.glb`):** enfoque automático del mueble, resaltado de alto contraste y apertura parcial del cajón exacto, más selección de ubicación por clic directo en 3D (*raycasting*).
- **Eficiencia extrema en reposo:** arquitectura reactiva con `egui` + `glow` y renderizado bajo demanda en framebuffers dedicados (~0 % de CPU/GPU cuando no hay interacción).
- **100 % local y portable:** ejecutable nativo `.exe` junto a su directorio `data/` (base de datos SQLite embebida y activos `.glb` gestionados con rutas relativas).

---

## Stack Tecnológico

| Capa | Tecnología |
|------|------------|
| Lenguaje | Rust (edición 2021) |
| Interfaz nativa | `eframe` / `egui` |
| Motor gráfico 3D | OpenGL 3.3 vía `glow` + matemáticas `glam` |
| Carga de activos 3D | glTF 2.0 binario (`.glb`) vía `gltf` + `image` |
| Persistencia | SQLite embebido (`rusqlite` con feature `bundled`) |
| Diálogos nativos | `rfd` |

---

## Estructura del Repositorio

```text
motoparts-3d/
├── .github/                  # Flujos de CI, plantillas de PR/Issues y CODEOWNERS
├── docs/
│   └── superpowers/
│       ├── specs/            # Especificaciones técnicas aprobadas
│       └── plans/            # Planes de implementación por tareas
├── src/                      # Código fuente en Rust (módulos desacoplados)
├── CONTRIBUTING.md           # Flujo de trabajo, ramas, commits y reglas de PR
├── SECURITY.md               # Política de seguridad y manejo local de datos
└── LICENSE                   # Licencia propietaria (Todos los derechos reservados)
```

---

## Flujo de Desarrollo

Consulta [CONTRIBUTING.md](CONTRIBUTING.md) para conocer las convenciones de ramas, estándares de calidad (`cargo fmt`, `cargo clippy`, `cargo test`) y requisitos de Pull Request hacia `main`.

---

## Autor y Licencia

Desarrollado por **Juan Pablo Puentes Candanoza** ([@juanp-ing](https://github.com/juanp-ing)).

Este repositorio se publica con fines de portafolio técnico. El código fuente, diseño y binarios están protegidos bajo licencia propietaria (**Todos los derechos reservados**). Consulta el archivo [LICENSE](LICENSE) para más detalles.
