$ErrorActionPreference = "Stop"
Write-Host "==> Preparando y abriendo AmoraLauncher..." -ForegroundColor Green

if (Get-Command pnpm -ErrorAction SilentlyContinue) {
    pnpm install
    pnpm tauri dev
} elseif (Get-Command npm -ErrorAction SilentlyContinue) {
    npm install
    npx tauri dev
} else {
    Write-Error "Instala Node.js (https://nodejs.org) y Rust (https://rustup.rs) antes de ejecutar AmoraLauncher."
}
