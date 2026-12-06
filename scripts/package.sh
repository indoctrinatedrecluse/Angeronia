#!/usr/bin/env bash
# Packages Angeronia release installers (MSI/NSIS/DMG/DEB/AppImage) using Tauri v2
# and the custom Angeronia Imperial crest icons under src-tauri/icons/.
# Compatible with Cygwin, Git Bash / MSYS2, Linux, and macOS.
set -euo pipefail

SCRIPT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
REPO_ROOT="$(cd -- "$SCRIPT_DIR/.." && pwd)"

cd "$REPO_ROOT"

if ! command -v cargo >/dev/null 2>&1; then
  echo "[Angeronia] Error: cargo not found on PATH." >&2
  exit 1
fi

if command -v npm >/dev/null 2>&1; then
  NPM_CMD="npm"
elif command -v npm.cmd >/dev/null 2>&1; then
  NPM_CMD="npm.cmd"
else
  echo "[Angeronia] Error: npm not found on PATH." >&2
  exit 1
fi

if [ ! -d "$REPO_ROOT/node_modules" ]; then
  echo "[Angeronia] Installing frontend dependencies..."
  "$NPM_CMD" install
fi

echo "[Angeronia] Building release installers ($NPM_CMD run tauri build)..."
if [ "$#" -gt 0 ]; then
  "$NPM_CMD" run tauri build -- "$@"
else
  "$NPM_CMD" run tauri build
fi

BUNDLE_DIR="$REPO_ROOT/target/release/bundle"
if [ -d "$BUNDLE_DIR" ]; then
  echo "[Angeronia] Generated release bundles in $BUNDLE_DIR:"
  find "$BUNDLE_DIR" -type f -print
fi
