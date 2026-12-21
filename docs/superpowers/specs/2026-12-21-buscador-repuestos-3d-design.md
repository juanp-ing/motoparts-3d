# Diseño: Buscador 3D de Repuestos de Motos (Fase 1)

**Fecha:** 2026-12-21  
**Estado:** Aprobado  
**Licencia:** Propietaria / Todos los derechos reservados (repositorio público de portafolio)

---

## 1. Propósito y Contexto (El "Por Qué")

El software está destinado a un local comercial familiar de venta de repuestos de motos. Actualmente el control se lleva a mano y de memoria, por lo que el principal cuello de botella al atender a un cliente en el mostrador es **encontrar rápido en qué cajón está guardada la pieza, confirmar visualmente qué pieza es y saber su precio exacto**.

Además, un mismo repuesto suele servirle a varios modelos de motocicleta: tiene una **moto original/principal** para la que fue fabricado y una lista de **otras motos compatibles**.

El equipo donde correrá el programa en el local es un **computador Windows de bajos recursos**, donde entornos pesados (como aplicaciones grandes en Python, navegadores embebidos o motores de videojuegos exigentes) penalizan la memoria y la fluidez. Por otro lado, el desarrollador del proyecto está iniciando en Rust, por lo que la base de código debe ser clara, modular, idiomática y bien documentada en español.

---

## 2. Tamaño del Trabajo

**Proyecto nuevo (Fase 1 — MVP de Escritorio).**  
Se enfoca exclusivamente en el módulo de **búsqueda ultrarrápida, precios, compatibilidad de motos y visualización 3D tanto del repuesto como del cajón exacto dentro de la maqueta del local**.

---

## 3. Objetivos, No-Objetivos y Anti-Objetivos

### Objetivos (Fase 1)
1. **Búsqueda instantánea en mostrador (< 5 ms):** buscar por nombre de pieza, marca/referencia o modelo de moto escribiendo fragmentos con o sin tildes/mayúsculas.
2. **Prioridad por compatibilidad:** mostrar primero los repuestos cuya **moto original** coincida con la búsqueda (`★ Moto original`) y debajo aquellos a los que también les sirve (`○ También compatible`).
3. **Precios claros y editables al vuelo:** visualizar el precio en tamaño grande en la ficha del repuesto y permitir **actualizar el precio en un clic** cuando cambien las listas del proveedor.
4. **Visor 3D del repuesto (`.glb` de Blender):** inspeccionar la pieza seleccionada con rotación orbital y zoom mediante el mouse.
5. **Visor 3D de la maqueta exacta del local (`.glb` de Blender):** cargar el modelo 3D del puesto y, al seleccionar un repuesto, enfocar la cámara hacia el mueble correspondiente, **iluminar el cajón exacto en alto contraste y deslizarlo ligeramente hacia afuera** para identificarlo de un vistazo.
6. **Asignación intuitiva de cajones:** permitir elegir el cajón de un repuesto haciendo **clic directo sobre el cajón en la maqueta 3D** (o seleccionándolo desde una lista desplegable).
7. **Distribución portable para Windows:** entregar un ejecutable `.exe` nativo que guarde todo en una carpeta local `data/` junto al binario (fácil de respaldar copiando la carpeta a una memoria USB).
8. **Datos y modelos `.glb` de demostración incluidos:** si la app arranca por primera vez sin maqueta cargada, generar automáticamente una maqueta `.glb` de ejemplo (con estantes y cajones) y repuestos 3D de muestra para que el sistema se pueda probar de inmediato mientras se modelan los activos definitivos en Blender.

### No-Objetivos (Fuera de alcance en Fase 1)
- **Control de stock/existencias y registro de ventas:** el negocio aún no tiene conteo físico de inventario definido; se abordará en una Fase 2 una vez consolidado el catálogo y las ubicaciones.
- **Facturación electrónica, contabilidad, compras o sincronización en la nube.**
- **Modelado o edición de mallas 3D dentro del programa:** el modelado se realiza externamente en Blender.

### Anti-Objetivos (Qué evitar aunque técnicamente "funcione")
- **Cero aplicaciones web o navegadores embebidos** (nada de servidor web, Electron ni WebView/Tauri).
- **No exigir tarjetas gráficas modernas (Vulkan / DirectX 12)** ni mantener un bucle continuo a 60 FPS consumiendo CPU/GPU cuando la ventana está quieta esperando al siguiente cliente.
- **No obligar a tener el modelo `.glb` de la pieza listo para poder registrar un repuesto:** si entra mercancía nueva al local, se debe poder guardar de inmediato con su nombre, motos, precio y cajón (mostrando una pieza 3D genérica temporal hasta que se cargue su `.glb` definitivo).
- **No usar licencias de código abierto:** todo el código y entregables son privados/propietarios.

---

## 4. Restricciones

- **Sistema operativo objetivo:** Windows 10/11 (64 bits, `x86_64`) en hardware de bajos recursos (gráficos integrados con soporte OpenGL 3.3+, objetivo de memoria RAM < 60 MB en operación normal y ~0 % de CPU en reposo).
- **Lenguaje:** Rust (edición 2021/2024 estable), código legible y comentado en español en los puntos clave de arquitectura.
- **Entorno de desarrollo y compilación:** desarrollo y pruebas automatizadas en Linux, con soporte de **compilación cruzada a Windows (`x86_64-pc-windows-gnu`)** para producir el `.exe` autocontenido (incluyendo SQLite compilado estáticamente mediante la feature `bundled` de `rusqlite` para no depender de DLLs externas).
- **Formato 3D:** archivos binarios estándar **glTF 2.0 (`.glb`)** exportados directamente desde Blender (`File -> Export -> glTF 2.0 (.glb)`).

---

## 5. Enfoques Considerados y Elección

### Opción 1 (Elegida): `eframe` / `egui` (backend `glow` OpenGL 3.3) + `gltf` + `glam` + `rusqlite`
- **Descripción:** `egui` renderiza la interfaz nativa en modo reactivo (solo redibuja cuando hay interacción o una animación corta). Dos visores 3D ligeros sobre OpenGL 3.3 (`glow`) cargan y dibujan los `.glb` de la pieza y del local en texturas/framebuffers dedicados. `rusqlite` almacena el catálogo en un archivo SQLite local.
- **Ventajas:** consumo mínimo de RAM (~30–50 MB), consumo casi nulo en reposo, `.exe` liviano (~10–15 MB), altísima compatibilidad con PCs antiguos gracias a OpenGL 3.3 y código Rust sencillo de aprender y mantener.
- **Compromiso aceptado:** sombreado 3D limpio estilo visor técnico/CAD (color base, texturas base, luz direccional/ambiental y resaltado brillante del cajón) en lugar de efectos fotorrealistas pesados.

### Opción 2 (Descartada): Motor `Bevy` + `bevy_egui` + `rusqlite`
- **Motivo de descarte:** requiere Vulkan o DirectX 12 (incompatible con muchos PCs antiguos de bajos recursos), mayor huella de RAM/GPU, binarios de 50–80 MB, compilación lenta y mayor complejidad conceptual (ECS) para iniciarse en Rust.

### Opción 3 (Descartada): `iced` + texturas offscreen `wgpu` + `rusqlite`
- **Motivo de descarte:** añade complejidad innecesaria en el puente de texturas GPU, cámara orbital y detección de clics 3D sin mejorar el consumo frente a `egui` + `glow`.

---

## 6. Especificación Funcional y Técnica

### 6.1 Distribución de la Ventana Principal (Decidido con el cliente)

```text
+-----------------------------------------------------------------------------------+
| [ Buscar: "pastilla boxer"                        ]     [+ Nuevo] [Local 3D]      |
+-----------------------------+-----------------------------------------------------+
| RESULTADOS                  | PASTILLAS DE FRENO DELANTERAS          $ 28.000 [✎] |
|                             | Ref: Cassarella PF-102  |  Original: Boxer CT 100   |
| ★ Moto original             | También sirve a: Platino 100, Discover 100          |
| > Pastillas freno del. $28k | [Editar repuesto]  [Eliminar]                       |
|   Kit de arrastre      $65k +------------------------+----------------------------+
|                             |   PIEZA EN 3D (.glb)   |  MAQUETA DEL LOCAL (.glb)  |
| ○ También compatible        |                        |   +---------+  +-------+   |
|   Pastillas eco gen.   $18k |      [ Modelo 3D ]     |   |[ ][■][ ]|  |[ ][ ] |   |
|                             |     (rotar / zoom)     |   |[ ][ ][ ]|  +-------+   |
|                             |     [Centrar vista]    |   +---------+              |
|                             |                        |  Cajón: Estante 1 - B2     |
+-----------------------------+------------------------+----------------------------+
```

- **Atajo de mostrador *(Decisión del constructor)*:** al abrir la app (o pulsar `Ctrl+F` / `Esc`), el cursor va directo a la caja de búsqueda y selecciona automáticamente el primer resultado para ver precio, pieza y cajón sin siquiera usar el mouse; las flechas `↑`/`↓` recorren los resultados.
- **Edición rápida de precio (`[✎]`):** al hacer clic sobre `[✎]` junto al precio, el valor se convierte en un campo numérico en línea; `Enter` o `[Guardar]` actualiza el precio al instante en SQLite.

### 6.2 Flujo Blender ↔ Aplicación (`.glb`)

1. **Convención en Blender para el local (`local.glb`):**
   - El local completo se exporta como un único `.glb`.
   - Cada cajón o compartimento debe ser un **objeto/nodo individual con nombre único** en el Outliner de Blender (recomendado: prefijo `cajon_`, por ejemplo `cajon_estante1_B2` o `cajon_vitrina_01`).
   - **Configuración flexible dentro de la app *(Decisión del constructor)*:**
     - Al cargar `local.glb`, la app marca automáticamente como cajones habilitados todos los nodos cuyo nombre comience por `cajon_` (sin importar mayúsculas/minúsculas).
     - En el botón `[Local 3D]`, el usuario también puede hacer **clic sobre cualquier objeto** de la maqueta para habilitarlo/deshabilitarlo como cajón válido, asignarle un **nombre legible** (ej. `"Estante 1 - Cajón B2"`) y ajustar hacia qué dirección se desliza al abrirse (`+X`, `-X`, `+Y`, `-Y`, `+Z`, `-Z` o `Sin deslizar`, con `+Z` local como valor inicial editable).
   - **Actualización futura de `local.glb` *(Decisión del constructor)*:** los repuestos se vinculan al `node_name` del objeto de Blender. Si más adelante se edita el local en Blender agregando un mueble nuevo y se vuelve a cargar `local.glb` conservando los nombres de los cajones existentes, todos los repuestos mantienen su ubicación intacta. Si un nodo usado desaparece, el repuesto no se borra y muestra un aviso `"⚠ Cajón pendiente de reasignar"`.

2. **Modelos 3D de repuestos (`pieza.glb`):**
   - Cada repuesto puede importar un archivo `.glb` exportado desde Blender.
   - La app auto-encuadra la cámara del visor de pieza usando la caja envolvente (`AABB`) del modelo para que piezas pequeñas (una bujía) y grandes (un escape o guardabarros) se vean siempre centradas y a escala cómoda sin importar las unidades de exportación.
   - Si el repuesto aún no tiene `.glb` asignado, el visor muestra una pieza geométrica placeholder limpia con la leyenda `"Sin modelo 3D cargado"` y botón `[Cargar .glb]`.

3. **Qué características de `.glb` se soportan en el motor ligero *(Decisión del constructor)*:**
   - Jerarquía completa de nodos y transformaciones (`translation`, `rotation`, `scale` / matrices) de glTF 2.0.
   - Mallas trianguladas con posiciones, normales (calculando normales planas automáticamente si el archivo no las trae), coordenadas UV (`TEXCOORD_0`), color de material (`baseColorFactor`), colores por vértice (`COLOR_0`) y textura de color base embebida (`baseColorTexture` PNG/JPG).
   - No se requieren luces exportadas desde Blender, cámaras de Blender ni animaciones complejas: el motor aplica iluminación técnica uniforme de tres puntos para garantizar buena legibilidad en cualquier modelo.

### 6.3 Estructura de Archivos Portables (`data/`) *(Decisión del constructor)*

```text
<carpeta-del-programa>/
├── repuestos-motos.exe
└── data/
    ├── catalogo.db                # Base de datos SQLite
    └── modelos/
        ├── local/
        │   └── local.glb          # Copia gestionada de la maqueta activa
        └── piezas/
            └── <id>_<slug>.glb    # Copia gestionada de cada repuesto importado
```

- Al importar cualquier `.glb` mediante el diálogo nativo de archivos (`rfd`), el programa **copia** el archivo dentro de `data/modelos/...` y almacena únicamente la **ruta relativa** en SQLite. Esto garantiza que copiar toda la carpeta del programa a una USB o a otro computador Windows funcione sin romper rutas.

### 6.4 Esquema de Datos en SQLite (`rusqlite`) *(Decisión del constructor)*

```sql
CREATE TABLE IF NOT EXISTS app_meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS shop_drawers (
    node_name     TEXT PRIMARY KEY,          -- Nombre exacto del nodo en local.glb
    display_label TEXT NOT NULL,             -- Etiqueta visible, ej. "Estante 1 - B2"
    slide_axis    TEXT NOT NULL DEFAULT '+Z',-- '+X','-X','+Y','-Y','+Z','-Z','NONE'
    is_enabled    INTEGER NOT NULL DEFAULT 1 -- 1 = seleccionable como cajón, 0 = oculto/estructura
);

CREATE TABLE IF NOT EXISTS parts (
    id             INTEGER PRIMARY KEY AUTOINCREMENT,
    name           TEXT NOT NULL,            -- Nombre de la pieza
    brand_ref      TEXT NOT NULL DEFAULT '', -- Marca o código/referencia (opcional)
    price          INTEGER NOT NULL,         -- Precio entero en moneda local (ej. 28000 -> $ 28.000)
    original_moto  TEXT NOT NULL,            -- Moto original / principal
    drawer_node    TEXT REFERENCES shop_drawers(node_name)
                       ON UPDATE CASCADE ON DELETE SET NULL,
    model_rel_path TEXT,                     -- Ruta relativa dentro de data/, NULL si aún no tiene .glb
    created_at     TEXT NOT NULL,
    updated_at     TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS part_compatible_motos (
    id        INTEGER PRIMARY KEY AUTOINCREMENT,
    part_id   INTEGER NOT NULL REFERENCES parts(id) ON DELETE CASCADE,
    moto_name TEXT NOT NULL,
    position  INTEGER NOT NULL DEFAULT 0
);
```

- **Formato de precio *(Decisión del constructor)*:** almacenado como entero de 64 bits (`i64`) en unidades enteras (ej. `28000` mostrado como `$ 28.000`), evitando errores de redondeo decimal y simplificando la digitación rápida en mostrador.

### 6.5 Lógica de Búsqueda y Priorización *(Decidido con el cliente + detalle técnico del constructor)*

- **Normalización:** tanto la consulta como los campos indexados en memoria/SQLite se normalizan a minúsculas y sin tildes (`"Bujía"` -> `"bujia"`, `"PF-102"` -> `"pf-102"` / `"pf102"`). Dado el volumen acotado del local (cientos a pocos miles de referencias), filtrar en memoria en Rust sobre la caché sincronizada con SQLite toma **menos de 0.5 ms** y permite búsqueda por subcadenas exactas e instantáneas en cada tecla.
- **Coincidencia multi-palabra:** si el usuario escribe `"pastilla boxer"`, cada palabra debe aparecer en al menos uno de los campos del repuesto (`name`, `brand_ref`, `original_moto` o alguna de `compatible_motos`). Si la caja de búsqueda está vacía, se listan todos los repuestos ordenados alfabéticamente.
- **Clasificación en dos grupos visibles:**
  1. **`★ Moto original` (Prioridad 1):**
     - Repuestos donde al menos uno de los términos buscados coincide con `original_moto`, **o** búsquedas donde ningún término coincidió exclusivamente por moto compatible (ej. buscar solo `"bujia"` o `"PF-102"` muestra las coincidencias directas por pieza/código en la lista principal destacando su moto original).
  2. **`○ También compatible` (Prioridad 2):**
     - Repuestos que coinciden con la búsqueda gracias a que uno o más términos empataron en `part_compatible_motos` (y no en `original_moto`). Ejemplo: al buscar `"platino"` o `"pastilla platino"`, primero salen las pastillas cuya moto original es *Platino*, y debajo las de *Boxer CT 100* que tienen a *Platino 100* como moto compatible.

### 6.6 Renderizado 3D, Resaltado de Cajón y Rendimiento *(Decisión del constructor)*

- **Renderizado bajo demanda (0 % en reposo):** cada visor 3D dibuja sobre su propio Framebuffer OpenGL (`FBO` con textura de color + buffer de profundidad) expuesto a `egui`. El FBO **solo se vuelve a renderizar** cuando:
  - cambia el repuesto seleccionado o el tamaño del panel,
  - el usuario rota/hace zoom/pan con el mouse sobre ese visor, o
  - corre la transición suave de enfoque y apertura del cajón (~350 ms, tras la cual `egui` vuelve a reposo total).
- **Resaltado del cajón activo en `local.glb`:**
  - El nodo del cajón asignado se renderiza con un tinte/emisión de alto contraste (ámbar/verde brillante) y se traslada un **35 % de la dimensión de su caja envolvente** a lo largo de su `slide_axis` configurado.
  - La cámara orbital del local interpola suavemente su punto de interés (`target`) hacia el centro del cajón resaltado a una distancia que permite ver tanto el cajón como el mueble donde se ubica.
- **Selección por clic en 3D (Raycasting):**
  - Al hacer clic sobre el visor de la maqueta (en modo elegir cajón de un repuesto o configurar cajones del local), se proyecta un rayo desde el cursor hacia la escena 3D, probando primero intersección rápida contra la `AABB` de cada nodo y luego contra sus triángulos para elegir con precisión el cajón más cercano a la cámara.

---

## 7. Qué Queda a Criterio del Constructor

- Organización interna de módulos en Rust (`main.rs`, `domain.rs`, `db.rs`, `gltf_loader.rs`, `renderer3d.rs`, `demo_assets.rs`, `app.rs`) priorizando claridad didáctica y pruebas unitarias en lógica de negocio/búsqueda/glTF.
- Paleta exacta de colores oscuros/claros de alto contraste en `egui` legible en monitores económicos de mostrador.
- Versiones exactas compatibles entre `eframe`, `glow`, `gltf`, `glam`, `image`, `rfd` y `rusqlite` (`bundled`).
- Script/configuración de compilación cruzada a Windows `.exe` (`x86_64-pc-windows-gnu`) y empaquetado de carpeta lista para copiar al PC del local.
