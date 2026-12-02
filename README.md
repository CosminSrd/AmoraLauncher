# AmoraLauncher

Launcher de **Minecraft Java Edition** ultraligero, rápido y minimalista construido con **Tauri v2 (Rust)** y **Svelte 5**.

Diseñado desde cero para consumir el mínimo absoluto de memoria RAM y CPU (~25–35 MB en reposo, ejecutable de ~5 MB sin empaquetar Chromium/Electron) y ofrecer siempre el máximo rendimiento de FPS en cualquier versión del juego.

---

## Características principales

- **Descargador paralelo real en Rust (`downloader.rs` + `minecraft.rs`)**:
  - Resuelve el manifiesto oficial de **Mojang**, descarga en paralelo `client.jar`, librerías filtradas por sistema operativo, índice y objetos de `assets` con verificación **SHA-1** y escrituras atómicas `.part`.
  - Integración directa con **Fabric Meta v2**: deduplicación inteligente de coordenadas Maven (`group:artifact:classifier`) y carga automática de `KnotClient`.
  - Auto-instalación de mods `.jar` y dependencias requeridas (como *Fabric API*) directamente desde **Modrinth API v2** en `instances/<id>/mods/`.
  - Auto-provisión de **Java portable (Eclipse Temurin JRE)** desde Adoptium API v3 cuando el equipo no tiene instalada la versión de Java requerida.
- **Motor inteligente de optimización JVM**:
  - Activa automáticamente **Generational ZGC** (`-XX:+UseZGC -XX:+ZGenerational`) en Java 21+ para eliminar tirones de recolector de basura (<1 ms).
  - Aplica flags afinados **Aikar's G1GC** en versiones clásicas (Java 8 / Java 17) o **Modo Low-RAM** con deduplicación de strings para equipos de 4–8 GB.
- **Cuentas Offline + Microsoft / Xbox Oficial**:
  - **Modo Offline (Nick libre)**: Generación exacta del UUID estándar de Minecraft (`RFC 4122 v3 MD5 OfflinePlayer:<nick>`).
  - **Microsoft / Xbox Live**: Flujo seguro **OAuth 2.0 Device Code** (`AMORA_MS_CLIENT_ID`).

---

## Cómo descargarlo y ejecutarlo en tu PC

### En Windows (PowerShell)

```powershell
git clone https://github.com/CosminSrd/AmoraLauncher.git
cd AmoraLauncher
.\run.ps1
```

### En Linux / macOS

```bash
git clone https://github.com/CosminSrd/AmoraLauncher.git
cd AmoraLauncher
./run.sh
```

*(Requiere tener instalados [Node.js](https://nodejs.org/) y [Rust](https://rustup.rs/). También puedes compilar instaladores nativos `.exe` / `.msi` / `.dmg` / `.AppImage` directamente desde la pestaña **Actions → Build Installers** en GitHub).*

---

## Estructura del proyecto

```text
AmoraLauncher/
├── src/                        # Frontend Svelte 5 + TypeScript (Vanilla CSS Design System)
│   ├── app.css                 # Tokens de diseño, tipografía y componentes base
│   ├── lib/
│   │   ├── ipc.ts              # Puente dual Tauri v2 IPC + modo vista previa
│   │   ├── types.ts            # Contratos de tipos compartidos con Rust
│   │   └── components/         # SidebarRail, PlayView, ModsView, SettingsView, ConsoleView, AccountModal
│   └── routes/
│       └── +page.svelte        # Estado principal con Svelte 5 Runes ($state, $derived)
├── src-tauri/                  # Backend nativo en Rust (Tauri v2)
│   ├── src/
│   │   ├── downloader.rs       # Pool paralelo HTTP con caché SHA-1, nativos ZIP y JRE Adoptium
│   │   ├── minecraft.rs        # Resolución completa Mojang + Fabric Meta + Modrinth + Classpath
│   │   ├── launcher.rs         # Orquestación asíncrona del proceso JVM y streaming de logs
│   │   ├── auth.rs             # UUID v3 OfflinePlayer + OAuth 2.0 Device Code Microsoft
│   │   ├── system.rs           # Telemetría RAM/CPU, escáner Java y generador de flags GC
│   │   ├── versions.rs         # Clientes de búsqueda Mojang y Modrinth API v2
│   │   ├── models.rs           # Estructuras serializables Serde
│   │   └── lib.rs              # Comandos IPC de Tauri
│   └── tauri.conf.json         # Configuración de ventana e iconos multiplataforma
├── run.ps1 / run.sh            # Scripts de arranque directo en 1 comando
└── .github/workflows/          # CI (ci.yml) + Compilación de instaladores (release.yml)
```
