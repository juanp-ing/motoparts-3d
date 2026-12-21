# Guía de Flujo de Trabajo y Contribución

Este documento define las reglas de ingeniería, control de calidad y gestión de Pull Requests del repositorio **MotoParts 3D**.

---

## 1. Protección de la Rama Principal (`main`)

- La rama `main` se mantiene siempre compilable y con todas las pruebas en verde.
- **No se permiten *pushes* directos ni *force-push* sobre `main`.**
- Todo cambio debe integrarse mediante un **Pull Request (PR)** desde una rama de trabajo y aprobar las verificaciones automáticas de CI (`rust-check`).

---

## 2. Convención de Ramas

Utiliza nombres descriptivos en minúsculas separados por guiones con uno de los siguientes prefijos:

- `feat/<descripcion>` — nuevas funcionalidades (ej. `feat/search-engine`, `feat/opengl-viewport`).
- `fix/<descripcion>` — corrección de errores (ej. `fix/glb-missing-normals`).
- `docs/<descripcion>` — documentación, especificaciones o planes.
- `refactor/<descripcion>` — mejoras estructurales sin cambio de comportamiento.
- `chore/<descripcion>` — configuración de compilación, CI o mantenimiento.

---

## 3. Estándar de Commits y Autoría

Se utiliza **Conventional Commits** en español o inglés técnico consistente:

```text
<tipo>(<alcance opcional>): <resumen conciso en imperativo>
```

Ejemplos:
- `feat(db): implementar sincronizacion de cajones desde nodos glTF`
- `fix(search): normalizar guiones y tildes en codigos de referencia`
- `docs(plan): agregar plan de implementacion de Fase 1`

### Regla de firma y autoría
- Todos los commits y Pull Requests llevan únicamente la autoría y firma del titular del proyecto: **Juan Pablo Puentes Candanoza (`@juanp-ing`)**.
- No incluir *trailers* de terceros ni pies de firma externos en mensajes de commit o descripciones de PR.

---

## 4. Requisitos Antes de Abrir un Pull Request

Cuando el proyecto contiene código Rust (`Cargo.toml`), verifica localmente antes de subir la rama:

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --all-targets
```

---

## 5. Reglas de Pull Requests

1. Completar la plantilla `.github/PULL_REQUEST_TEMPLATE.md` con contexto claro, cambios clave y evidencia de pruebas ejecutadas.
2. Mantener PRs enfocados y fáciles de revisar (idealmente una unidad funcional o módulo por PR).
3. Resolver cualquier comentario o hilo abierto antes de hacer *Squash & Merge* o *Merge*.
4. Las ramas fusionadas se eliminan automáticamente tras integrarse en `main`.
