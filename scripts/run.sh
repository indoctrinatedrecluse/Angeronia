#!/usr/bin/env bash
# Launches Angeronia (Tauri v2 + SolidJS) in development mode for local testing.
# Compatible with Cygwin, Git Bash / MSYS2, Linux, and macOS.
set -euo pipefail

SCRIPT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
REPO_ROOT="$(cd -- "$SCRIPT_DIR/.." && pwd)"

cd "$REPO_ROOT"

if ! command -v cargo >/dev/null 2>&1; then
  echo "[Angeronia] Error: cargo not found on PATH. Install Rust from https://rustup.rs/." >&2
  exit 1
fi

if command -v npm >/dev/null 2>&1; then
  NPM_CMD="npm"
elif command -v npm.cmd >/dev/null 2>&1; then
  NPM_CMD="npm.cmd"
else
  echo "[Angeronia] Error: npm not found on PATH. Install Node.js from https://nodejs.org/." >&2
  exit 1
fi

if [ ! -d "$REPO_ROOT/node_modules" ]; then
  echo "[Angeronia] Installing frontend dependencies..."
  "$NPM_CMD" install
fi

echo "[Angeronia] Igniting The Forge ($NPM_CMD run tauri dev)..."
if [ "$#" -gt 0 ]; then
  exec "$NPM_CMD" run tauri dev -- "$@"
else
  exec "$NPM_CMD" run tauri dev
fi
