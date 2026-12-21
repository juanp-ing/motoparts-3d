#!/usr/bin/env bash
# Empaqueta MotoParts 3D como ejecutable portátil para Windows 10/11 (x86_64).
set -euo pipefail

export PATH="$HOME/.cargo/bin:$PATH"
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TARGET="x86_64-pc-windows-gnu"
OUT_DIR="$ROOT_DIR/dist/motoparts-3d-windows"

cd "$ROOT_DIR"

if ! command -v x86_64-w64-mingw32-gcc >/dev/null 2>&1; then
  echo "Error: falta x86_64-w64-mingw32-gcc (instálalo con: omarchy pkg add mingw-w64-gcc)" >&2
  exit 1
fi

rustup target add "$TARGET" >/dev/null 2>&1 || true

echo "Compilando MotoParts 3D para Windows ($TARGET, release)..."
cargo build --release --target "$TARGET"

rm -rf "$OUT_DIR"
mkdir -p "$OUT_DIR"

EXE_SRC="$ROOT_DIR/target/$TARGET/release/motoparts-3d.exe"
cp "$EXE_SRC" "$OUT_DIR/motoparts-3d.exe"

# Si el binario enlaza dinámicamente DLLs del runtime MinGW, las empaquetamos junto al .exe.
if command -v x86_64-w64-mingw32-objdump >/dev/null 2>&1; then
  echo "Dependencias DLL detectadas:"
  x86_64-w64-mingw32-objdump -p "$OUT_DIR/motoparts-3d.exe" | grep "DLL Name:" || true
  for dll in libgcc_s_seh-1.dll libstdc++-6.dll libwinpthread-1.dll; do
    if x86_64-w64-mingw32-objdump -p "$OUT_DIR/motoparts-3d.exe" | grep -qi "$dll"; then
      for candidate in \
        "/usr/x86_64-w64-mingw32/bin/$dll" \
        "/usr/lib/gcc/x86_64-w64-mingw32"/*/"$dll"; do
        if [[ -f "$candidate" ]]; then
          cp "$candidate" "$OUT_DIR/$dll"
          echo "  -> Empaquetada DLL: $dll"
          break
        fi
      done
    fi
  done
fi

cat <<'EOF' > "$OUT_DIR/LEEME.txt"
MotoParts 3D — Buscador de Repuestos (Windows 64 bits)
======================================================

1. Copia esta carpeta completa al computador del local (no separes el .exe de las DLLs si las hay).
2. Ejecuta `motoparts-3d.exe`.
3. En el primer arranque se creará automáticamente la carpeta `data/` con:
   - `data/catalogo.db` (base de datos SQLite local)
   - `data/modelos/local/local.glb` (maqueta 3D de demostración)
   - `data/modelos/piezas/` (modelos 3D de cada repuesto)
4. Para hacer copia de seguridad, simplemente copia la carpeta `data/` a una memoria USB.
5. Para cargar tu maqueta hecha en Blender, abre "Local 3D" -> "Importar nuevo local.glb...".
EOF

echo "Paquete listo en: $OUT_DIR"
ls -lh "$OUT_DIR"
