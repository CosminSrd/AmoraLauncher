# AmoraLauncher

Launcher de **Minecraft Java Edition** ultraligero, rápido y minimalista construido con **Tauri v2 (Rust)** y **Svelte 5**.

Diseñado desde cero para consumir el mínimo absoluto de memoria RAM y CPU (~25–35 MB en reposo, ejecutable de ~5 MB sin empaquetar Chromium/Electron) y ofrecer siempre el máximo rendimiento de FPS en cualquier versión del juego.

---

## Características principales

- **Arquitectura sin Chromium (Tauri v2 + Svelte 5)**: Interfaz compilada sin Virtual DOM y motor nativo en Rust (`tokio` + `reqwest` con `rustls`).
- **Selector de versiones siempre optimizado**: Conectado en directo al manifiesto oficial de Mojang (`version_manifest_v2.json`) con perfiles listos para **Fabric**, **NeoForge**, **Forge** y **Vanilla**.
- **Motor inteligente de optimización JVM**:
  - Activa automáticamente **Generational ZGC** (`-XX:+UseZGC -XX:+ZGenerational`) en Java 21+ para eliminar tirones de recolector de basura (<1 ms).
  - Aplica flags afinados **Aikar's G1GC** en versiones clásicas (Java 8 / Java 17) o **Modo Low-RAM** con deduplicación de strings para equipos de 4–8 GB.
- **Gestor de Mods ligero integrado con Modrinth API v2**:
  - Botón **1-Click Pack Base Ultraligero** (*Sodium + Lithium + FerriteCore + ImmediatelyFast + EntityCulling*).
  - Buscador en tiempo real filtrado automáticamente por la versión de Minecraft y el modloader activo.
- **Cuentas Offline + Microsoft / Xbox Oficial**:
  - **Modo Offline (Nick libre)**: Generación exacta del UUID estándar de Minecraft (`RFC 4122 v3 MD5 OfflinePlayer:<nick>`).
  - **Microsoft / Xbox Live**: Flujo seguro **OAuth 2.0 Device Code** (`AMORA_MS_CLIENT_ID`).
- **Escáner automático de Java y Consola en Vivo**: Detecta instalaciones locales de Temurin, OpenJDK o GraalVM, calcula la RAM recomendada según el hardware real (`sysinfo`) y transmite la salida del proceso en directo.

---

## Estructura del proyecto

```text
AmoraLauncher/
├── src/                        # Frontend Svelte 5 + TypeScript (Vanilla CSS Design System)
│   ├── app.css                 # Tokens de diseño, tipografía y componentes base
│   ├── lib/
│   │   ├── ipc.ts              # Puente dual Tauri v2 IPC + modo vista previa web
│   │   ├── types.ts            # Contratos de tipos compartidos con Rust
│   │   └── components/         # SidebarRail, PlayView, ModsView, SettingsView, ConsoleView, AccountModal
│   └── routes/
│       └── +page.svelte        # Estado principal con Svelte 5 Runes ($state, $derived)
├── src-tauri/                  # Backend nativo en Rust (Tauri v2)
│   ├── src/
│   │   ├── auth.rs             # UUID v3 OfflinePlayer + OAuth 2.0 Device Code Microsoft
│   │   ├── system.rs           # Telemetría RAM/CPU, escáner Java y generador de flags GC
│   │   ├── versions.rs         # Clientes Mojang Piston Meta v2 y Modrinth API v2
│   │   ├── launcher.rs         # Persistencia local, preflight asíncrono y eventos en vivo
│   │   ├── models.rs           # Estructuras serializables Serde
│   │   └── lib.rs              # Comandos IPC de Tauri
│   └── tauri.conf.json         # Configuración de ventana e iconos multiplataforma
└── .github/workflows/ci.yml    # Integración continua (Svelte Check + Cargo Test)
```

---

## Desarrollo rápido

### Requisitos previos

- **Node.js 22+** y **pnpm**
- **Rust stable** (`rustup`)
- En Linux (Ubuntu/Debian):
  ```bash
  sudo apt-get install libwebkit2gtk-4.1-dev build-essential libssl-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev
  ```

### Comandos útiles

```bash
# Instalar dependencias JS
pnpm install

# Levantar servidor de desarrollo web (vista previa rápida en http://localhost:1420)
pnpm dev

# Ejecutar la ventana nativa de escritorio con Rust + Tauri v2
pnpm tauri dev

# Verificar tipos de Svelte 5 y tests unitarios de Rust
pnpm check
pnpm rust:test

# Compilar instalador ligero de producción (.msi / .dmg / .AppImage / .deb)
pnpm tauri build
```
