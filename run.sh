#!/usr/bin/env bash
set -euo pipefail

echo "==> Iniciando AmoraLauncher..."

if command -v pnpm >/dev/null 2>&1; then
  pnpm install
  pnpm tauri dev
elif command -v npm >/dev/null 2>&1; then
  npm install
  npx tauri dev
else
  echo "Error: Instala Node.js (https://nodejs.org) y Rust (https://rustup.rs) para compilar AmoraLauncher."
  exit 1
fi
