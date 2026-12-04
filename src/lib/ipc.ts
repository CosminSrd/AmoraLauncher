import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  Account,
  BackupResult,
  CrashReport,
  DeviceCodePrompt,
  JavaRuntime,
  LauncherProfile,
  LauncherSettings,
  LaunchPreview,
  LaunchProgressEvent,
  LocalSkinSummary,
  LogEvent,
  McVersionEntry,
  Modloader,
  ModrinthMod,
  ModrinthProjectType,
  PersistedState,
  ScreenshotEntry,
  SystemTelemetry,
  UpdateInfo,
  WorldEntry,
} from "./types";

const STORAGE_KEY = "amora_launcher_preview_state_v1";

export function isTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

const DEFAULT_STATE: PersistedState = {
  activeProfileId: "opt-1.21.4",
  profiles: [
    {
      id: "opt-1.21.4",
      name: "1.21.4 · Ultra Optimizado",
      mcVersion: "1.21.4",
      loader: "fabric",
      loaderVersion: null,
      optimization: "turbo",
      bundlePerfMods: true,
      installedMods: [
        "sodium",
        "lithium",
        "ferrite-core",
        "immediatelyfast",
        "entityculling",
      ],
      installedShaders: [],
      installedResourcepacks: [],
      lastPlayed: "Listo para jugar",
    },
    {
      id: "mods-1.20.1",
      name: "1.20.1 · Modpack Ligero",
      mcVersion: "1.20.1",
      loader: "neoforge",
      loaderVersion: null,
      optimization: "balanced",
      bundlePerfMods: true,
      installedMods: ["ferrite-core", "entityculling"],
      installedShaders: [],
      installedResourcepacks: [],
      lastPlayed: null,
    },
    {
      id: "pvp-1.8.9",
      name: "1.8.9 · PvP Low-RAM",
      mcVersion: "1.8.9",
      loader: "vanilla",
      loaderVersion: null,
      optimization: "low_resource",
      bundlePerfMods: false,
      installedMods: [],
      installedShaders: [],
      installedResourcepacks: [],
      lastPlayed: null,
    },
  ],
  activeAccount: {
    id: "offline-amoraplayer",
    username: "AmoraPlayer",
    uuid: "61998a1c-09c9-3d85-8f30-7a1d88bc120e",
    kind: "offline",
    accessToken: null,
  },
  settings: {
    allocatedRamMb: 4096,
    jvmPreset: "auto_optimized",
    customJvmArgs: "",
    selectedJavaPath: null,
    hideOnLaunch: true,
    discordRpc: true,
    closeOnLaunch: false,
    showSnapshots: false,
    concurrentDownloads: 8,
  },
};

const CORE_PERF_SLUGS = new Set([
  "sodium",
  "lithium",
  "ferrite-core",
  "entityculling",
  "immediatelyfast",
  "modernfix",
]);

const FALLBACK_MODS: ModrinthMod[] = [
  {
    projectId: "AANobbMI",
    slug: "sodium",
    title: "Sodium",
    description:
      "Motor de renderizado moderno para Minecraft que duplica o triplica los FPS reduciendo micro-cortes.",
    downloads: 48500000,
    iconUrl: "https://cdn.modrinth.com/data/AANobbMI/295862f4724dc3f78df3447ad6072b2dcd3ef0c9_96.webp",
    categories: ["optimization", "fabric", "neoforge"],
    author: "jellysquid3",
    recommendedCore: true,
  },
  {
    projectId: "gvQqBUqZ",
    slug: "lithium",
    title: "Lithium",
    description:
      "Optimización profunda de físicas, IA de mobs y ticks de mundo sin alterar ninguna mecánica vanilla.",
    downloads: 36200000,
    iconUrl: "https://cdn.modrinth.com/data/gvQqBUqZ/icon.png",
    categories: ["optimization", "fabric", "neoforge"],
    author: "jellysquid3",
    recommendedCore: true,
  },
  {
    projectId: "uXXizFIs",
    slug: "ferrite-core",
    title: "FerriteCore",
    description:
      "Reduce drásticamente el consumo de RAM de modelos de bloques y estados (~45% menos memoria).",
    downloads: 41900000,
    iconUrl: "https://cdn.modrinth.com/data/uXXizFIs/ece5690f74506c1330362835b7e86262a9d16337.png",
    categories: ["optimization", "fabric", "forge", "neoforge"],
    author: "malte0811",
    recommendedCore: true,
  },
  {
    projectId: "5ZwdcRci",
    slug: "immediatelyfast",
    title: "ImmediatelyFast",
    description:
      "Acelera todo el renderizado inmediato del cliente: entidades, HUD, mapas, textos y partículas.",
    downloads: 22400000,
    iconUrl: "https://cdn.modrinth.com/data/5ZwdcRci/a2b9d0c6d3f12789a0a30f8527545a471f721627_96.webp",
    categories: ["optimization", "fabric", "neoforge"],
    author: "RK_01",
    recommendedCore: true,
  },
  {
    projectId: "NNAgCjsB",
    slug: "entityculling",
    title: "EntityCulling",
    description:
      "Raytracing asíncrono para saltar el renderizado de entidades y bloques ocultos tras paredes.",
    downloads: 31800000,
    iconUrl: "https://cdn.modrinth.com/data/NNAgCjsB/icon.png",
    categories: ["optimization", "fabric", "forge", "neoforge"],
    author: "tr7zw",
    recommendedCore: true,
  },
  {
    projectId: "YL57xq9U",
    slug: "iris",
    title: "Iris Shaders",
    description:
      "Soporte moderno y ligero de shaders integrado directamente con el pipeline de Sodium.",
    downloads: 38100000,
    iconUrl: "https://cdn.modrinth.com/data/YL57xq9U/dc558eece920db435f9823ce86de0c4cde89800b_96.webp",
    categories: ["shaders", "optimization", "fabric", "neoforge"],
    author: "coderbot",
    recommendedCore: false,
  },
];

type LogCallback = (ev: LogEvent) => void;
type ProgressCallback = (ev: LaunchProgressEvent) => void;
const browserLogListeners = new Set<LogCallback>();
const browserProgressListeners = new Set<ProgressCallback>();

function loadBrowserState(): PersistedState {
  if (typeof localStorage === "undefined") return structuredClone(DEFAULT_STATE);
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return structuredClone(DEFAULT_STATE);
    return JSON.parse(raw) as PersistedState;
  } catch {
    return structuredClone(DEFAULT_STATE);
  }
}

function saveBrowserState(state: PersistedState): void {
  if (typeof localStorage === "undefined") return;
  localStorage.setItem(STORAGE_KEY, JSON.stringify(state));
}

function requiredJavaForVersion(mcVersion: string): number {
  const clean = mcVersion.split("-")[0];
  const parts = clean.split(".").map((n) => Number.parseInt(n, 10));
  if (parts[0] >= 21) return 21;
  if (parts[0] === 1) {
    const minor = parts[1] ?? 21;
    const patch = parts[2] ?? 0;
    if (minor > 20 || (minor === 20 && patch >= 5)) return 21;
    if (minor >= 17) return 17;
    return 8;
  }
  return 21;
}

function deterministicBrowserUuid(username: string): string {
  let h1 = 0x811c9dc5;
  let h2 = 0x01000193;
  const input = `OfflinePlayer:${username}`;
  for (let i = 0; i < input.length; i++) {
    const ch = input.charCodeAt(i);
    h1 = Math.imul(h1 ^ ch, 0x01000193) >>> 0;
    h2 = Math.imul(h2 ^ (ch + i), 0x85ebca6b) >>> 0;
  }
  const p1 = h1.toString(16).padStart(8, "0");
  const p2 = ((h2 >>> 16) & 0xffff).toString(16).padStart(4, "0");
  const p3 = (0x3000 | (h2 & 0x0fff)).toString(16).padStart(4, "0");
  const p4 = (0x8000 | ((h1 >>> 16) & 0x3fff)).toString(16).padStart(4, "0");
  const p5 = `${(h1 ^ h2).toString(16).padStart(8, "0")}${p2}`.slice(0, 12);
  return `${p1}-${p2}-${p3}-${p4}-${p5}`;
}

function buildBrowserPreview(state: PersistedState, profileId?: string): LaunchPreview {
  const profile =
    state.profiles.find((p) => p.id === (profileId ?? state.activeProfileId)) ??
    state.profiles[0];
  const reqJava = requiredJavaForVersion(profile.mcVersion);
  const ram = state.settings.allocatedRamMb;
  const useZgc =
    state.settings.jvmPreset === "zgc" ||
    (state.settings.jvmPreset === "auto_optimized" &&
      reqJava >= 21 &&
      ram >= 4096 &&
      profile.optimization === "turbo");

  const jvmArgs = [
    `-Xmx${ram}M`,
    `-Xms${profile.optimization === "low_resource" ? Math.max(512, Math.floor(ram / 2)) : ram}M`,
    "-XX:+UnlockExperimentalVMOptions",
    "-XX:+AlwaysPreTouch",
    "-XX:+DisableExplicitGC",
    ...(useZgc
      ? ["-XX:+UseZGC", "-XX:+ZGenerational"]
      : profile.optimization === "low_resource" || state.settings.jvmPreset === "low_ram"
        ? ["-XX:+UseG1GC", "-XX:MaxGCPauseMillis=50", "-XX:+UseStringDeduplication"]
        : [
            "-XX:+UseG1GC",
            "-XX:+ParallelRefProcEnabled",
            "-XX:MaxGCPauseMillis=200",
            "-XX:G1NewSizePercent=30",
            "-XX:G1HeapRegionSize=8M",
          ]),
    ...state.settings.customJvmArgs.split(/\s+/).filter(Boolean),
  ];

  const mainClass =
    profile.loader === "fabric"
      ? "net.fabricmc.loader.impl.launch.knot.KnotClient"
      : profile.loader === "neoforge"
        ? "cpw.mods.bootstraplauncher.BootstrapLauncher"
        : profile.loader === "forge"
          ? "cpw.mods.modlauncher.Launcher"
          : "net.minecraft.client.main.Main";

  return {
    executable:
      state.settings.selectedJavaPath ||
      `/usr/lib/jvm/temurin-${reqJava}-jdk/bin/java`,
    jvmArgs,
    gameArgs: [
      mainClass,
      "--username",
      state.activeAccount.username,
      "--version",
      profile.mcVersion,
      "--gameDir",
      `~/.local/share/amora-launcher/instances/${profile.id}`,
      "--uuid",
      state.activeAccount.uuid,
      "--userType",
      state.activeAccount.kind === "microsoft" ? "msa" : "legacy",
    ],
    instanceDir: `~/.local/share/amora-launcher/instances/${profile.id}`,
    requiredJavaMajor: reqJava,
  };
}

export async function getLauncherState(): Promise<PersistedState> {
  if (isTauri()) return invoke<PersistedState>("get_launcher_state");
  return loadBrowserState();
}

export async function getSystemTelemetry(): Promise<SystemTelemetry> {
  if (isTauri()) return invoke<SystemTelemetry>("get_system_telemetry");
  return {
    totalRamMb: 16384,
    availableRamMb: 11240,
    recommendedRamMb: 4096,
    launcherRamMb: 28,
    cpuCores: typeof navigator !== "undefined" ? navigator.hardwareConcurrency || 8 : 8,
    osName: "Linux / Tauri WebView",
    arch: "x86_64",
  };
}

export async function scanJavaRuntimes(): Promise<JavaRuntime[]> {
  if (isTauri()) return invoke<JavaRuntime[]>("scan_java_runtimes");
  return [
    {
      path: "/usr/lib/jvm/temurin-21-jdk/bin/java",
      version: "21.0.5",
      major: 21,
      vendor: "Eclipse Temurin",
      is64bit: true,
    },
    {
      path: "/usr/lib/jvm/java-17-openjdk-amd64/bin/java",
      version: "17.0.13",
      major: 17,
      vendor: "OpenJDK",
      is64bit: true,
    },
  ];
}

export async function listMcVersions(includeSnapshots: boolean): Promise<McVersionEntry[]> {
  if (isTauri()) {
    return invoke<McVersionEntry[]>("list_mc_versions", { includeSnapshots });
  }
  try {
    const res = await fetch("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json");
    if (res.ok) {
      const data = await res.json();
      return (data.versions as Array<{ id: string; type: string; releaseTime: string }>)
        .filter((v) => includeSnapshots || v.type === "release")
        .slice(0, 50)
        .map((v) => ({
          id: v.id,
          versionType: v.type,
          releaseTime: v.releaseTime,
          recommendedJava: requiredJavaForVersion(v.id),
        }));
    }
  } catch {
    // Use local curated list if network unavailable
  }
  return [
    { id: "1.21.4", versionType: "release", releaseTime: "2024-12-03", recommendedJava: 21 },
    { id: "1.21.1", versionType: "release", releaseTime: "2024-08-08", recommendedJava: 21 },
    { id: "1.20.6", versionType: "release", releaseTime: "2024-04-29", recommendedJava: 21 },
    { id: "1.20.4", versionType: "release", releaseTime: "2023-12-07", recommendedJava: 17 },
    { id: "1.20.1", versionType: "release", releaseTime: "2023-06-12", recommendedJava: 17 },
    { id: "1.19.4", versionType: "release", releaseTime: "2023-03-14", recommendedJava: 17 },
    { id: "1.18.2", versionType: "release", releaseTime: "2022-02-28", recommendedJava: 17 },
    { id: "1.16.5", versionType: "release", releaseTime: "2021-01-15", recommendedJava: 8 },
    { id: "1.12.2", versionType: "release", releaseTime: "2017-09-18", recommendedJava: 8 },
    { id: "1.8.9", versionType: "release", releaseTime: "2015-12-09", recommendedJava: 8 },
  ];
}

export async function searchMods(
  query: string,
  mcVersion: string,
  loader: Modloader,
  projectType: ModrinthProjectType = "mod",
): Promise<ModrinthMod[]> {
  if (isTauri()) {
    return invoke<ModrinthMod[]>("search_mods", {
      query,
      mcVersion,
      loader,
      projectType,
    });
  }
  try {
    const loaderFacet = loader === "vanilla" ? "fabric" : loader;
    const facets =
      projectType === "mod"
        ? JSON.stringify([
            ["project_type:mod"],
            [`versions:${mcVersion}`],
            [`categories:${loaderFacet}`],
          ])
        : JSON.stringify([[`project_type:${projectType}`], [`versions:${mcVersion}`]]);
    const params = new URLSearchParams({
      query: query.trim(),
      facets,
      index: "downloads",
      limit: "16",
    });
    const res = await fetch(`https://api.modrinth.com/v2/search?${params.toString()}`);
    if (res.ok) {
      const json = await res.json();
      if (Array.isArray(json.hits) && json.hits.length > 0) {
        return json.hits.map((h: Record<string, unknown>) => ({
          projectId: String(h.project_id),
          slug: String(h.slug),
          title: String(h.title),
          description: String(h.description),
          downloads: Number(h.downloads ?? 0),
          iconUrl: typeof h.icon_url === "string" ? h.icon_url : null,
          categories: Array.isArray(h.categories) ? (h.categories as string[]) : [],
          author: String(h.author ?? "Modrinth"),
          recommendedCore: projectType === "mod" && CORE_PERF_SLUGS.has(String(h.slug)),
          projectType,
        }));
      }
    }
  } catch {
    // Fallback below
  }
  const q = query.trim().toLowerCase();
  return q
    ? FALLBACK_MODS.filter(
        (m) => m.title.toLowerCase().includes(q) || m.description.toLowerCase().includes(q),
      )
    : FALLBACK_MODS;
}

export async function setOfflineAccount(username: string): Promise<Account> {
  if (isTauri()) return invoke<Account>("set_offline_account", { username });
  const trimmed = username.trim();
  if (trimmed.length < 3 || trimmed.length > 16 || !/^[a-zA-Z0-9_]+$/.test(trimmed)) {
    throw new Error("El nick debe tener entre 3 y 16 caracteres (letras, números o _).");
  }
  const account: Account = {
    id: `offline-${trimmed.toLowerCase()}`,
    username: trimmed,
    uuid: deterministicBrowserUuid(trimmed),
    kind: "offline",
    accessToken: null,
  };
  const state = loadBrowserState();
  state.activeAccount = account;
  saveBrowserState(state);
  return account;
}

export async function startMicrosoftLogin(customClientId?: string): Promise<DeviceCodePrompt> {
  if (isTauri()) {
    return invoke<DeviceCodePrompt>("start_microsoft_login", {
      customClientId: customClientId?.trim() || null,
    });
  }
  return {
    userCode: "AMORA-7X9K",
    deviceCode: "",
    verificationUri: "https://www.microsoft.com/link",
    expiresIn: 900,
    interval: 5,
    message:
      "Introduce tu Azure Entra Client ID (app pública con permiso XboxLive.signin) para enlazar tu cuenta oficial.",
    configured: false,
    clientId: customClientId ?? "",
  };
}

export async function completeMicrosoftLogin(
  clientId: string,
  deviceCode: string,
  interval: number,
): Promise<Account> {
  if (isTauri()) {
    return invoke<Account>("complete_microsoft_login", {
      clientId,
      deviceCode,
      interval,
    });
  }
  throw new Error("El login Microsoft real requiere la aplicación de escritorio.");
}

export async function refreshAccountSession(): Promise<Account | null> {
  if (isTauri()) {
    return invoke<Account>("refresh_account_session");
  }
  return null;
}

export async function loginYggdrasil(
  serverUrl: string,
  username: string,
  password: string,
): Promise<Account> {
  if (isTauri()) {
    return invoke<Account>("login_yggdrasil", { serverUrl, username, password });
  }
  throw new Error("El inicio de sesión con AmoraSkins requiere la aplicación de escritorio.");
}

export async function getLocalSkin(): Promise<LocalSkinSummary> {
  if (isTauri()) {
    return invoke<LocalSkinSummary>("get_local_skin");
  }
  return {
    hasSkin: false,
    hasCape: false,
    skinModel: "classic",
    skinDataUrl: null,
    capeDataUrl: null,
  };
}

export async function saveLocalSkin(
  kind: "skin" | "cape",
  pngBase64: string,
  model?: "classic" | "slim",
): Promise<LocalSkinSummary> {
  if (isTauri()) {
    return invoke<LocalSkinSummary>("save_local_skin", {
      kind,
      pngBase64,
      model: model ?? null,
    });
  }
  return {
    hasSkin: kind === "skin",
    hasCape: kind === "cape",
    skinModel: model ?? "classic",
    skinDataUrl: kind === "skin" ? pngBase64 : null,
    capeDataUrl: kind === "cape" ? pngBase64 : null,
  };
}

export async function setLocalSkinModel(model: "classic" | "slim"): Promise<LocalSkinSummary> {
  if (isTauri()) {
    return invoke<LocalSkinSummary>("set_local_skin_model", { model });
  }
  return {
    hasSkin: false,
    hasCape: false,
    skinModel: model,
    skinDataUrl: null,
    capeDataUrl: null,
  };
}

export async function clearLocalSkin(kind: "skin" | "cape"): Promise<LocalSkinSummary> {
  if (isTauri()) {
    return invoke<LocalSkinSummary>("clear_local_skin", { kind });
  }
  return {
    hasSkin: false,
    hasCape: false,
    skinModel: "classic",
    skinDataUrl: null,
    capeDataUrl: null,
  };
}

export async function importSkinByUsername(username: string): Promise<LocalSkinSummary> {
  if (isTauri()) {
    return invoke<LocalSkinSummary>("import_skin_by_username", { username });
  }
  throw new Error("La importación directa de skins requiere la aplicación de escritorio.");
}

export async function importSkinByUrl(url: string): Promise<LocalSkinSummary> {
  if (isTauri()) {
    return invoke<LocalSkinSummary>("import_skin_by_url", { url });
  }
  throw new Error("La importación directa de skins requiere la aplicación de escritorio.");
}

export async function importCapeByUrl(url: string): Promise<LocalSkinSummary> {
  if (isTauri()) {
    return invoke<LocalSkinSummary>("import_cape_by_url", { url });
  }
  throw new Error("La importación directa de capas requiere la aplicación de escritorio.");
}

export async function importMrpack(mrpackBase64: string): Promise<PersistedState> {
  if (isTauri()) {
    return invoke<PersistedState>("import_mrpack", { mrpackBase64 });
  }
  throw new Error("La importación de .mrpack requiere la aplicación de escritorio.");
}

export async function exportMrpack(profileId: string): Promise<string> {
  if (isTauri()) {
    return invoke<string>("export_mrpack", { profileId });
  }
  throw new Error("La exportación de .mrpack requiere la aplicación de escritorio.");
}

export async function updateInstalledMods(profileId: string): Promise<string[]> {
  if (isTauri()) {
    return invoke<string[]>("update_installed_mods", { profileId });
  }
  return [];
}

export async function importVanillaMinecraft(profileId: string): Promise<string> {
  if (isTauri()) {
    return invoke<string>("import_vanilla_minecraft", { profileId });
  }
  throw new Error("Importar desde .minecraft requiere la aplicación de escritorio.");
}

export async function saveSettings(settings: LauncherSettings): Promise<LauncherSettings> {
  if (isTauri()) return invoke<LauncherSettings>("save_settings", { settings });
  const state = loadBrowserState();
  state.settings = settings;
  saveBrowserState(state);
  return settings;
}

export async function upsertProfile(
  profile: LauncherProfile,
  setActive: boolean,
): Promise<PersistedState> {
  if (isTauri()) return invoke<PersistedState>("upsert_profile", { profile, setActive });
  const state = loadBrowserState();
  const idx = state.profiles.findIndex((p) => p.id === profile.id);
  if (idx >= 0) state.profiles[idx] = profile;
  else state.profiles.unshift(profile);
  if (setActive) state.activeProfileId = profile.id;
  saveBrowserState(state);
  return state;
}

export async function selectActiveProfile(profileId: string): Promise<PersistedState> {
  if (isTauri()) return invoke<PersistedState>("select_active_profile", { profileId });
  const state = loadBrowserState();
  state.activeProfileId = profileId;
  saveBrowserState(state);
  return state;
}

export async function previewLaunchCommand(profileId?: string): Promise<LaunchPreview> {
  if (isTauri()) return invoke<LaunchPreview>("preview_launch_command", { profileId });
  return buildBrowserPreview(loadBrowserState(), profileId);
}

export async function launchProfile(profileId?: string): Promise<LaunchPreview> {
  if (isTauri()) return invoke<LaunchPreview>("launch_profile", { profileId });
  const state = loadBrowserState();
  const preview = buildBrowserPreview(state, profileId);
  const profile =
    state.profiles.find((p) => p.id === (profileId ?? state.activeProfileId)) ?? state.profiles[0];
  profile.lastPlayed = "Hace un momento";
  saveBrowserState(state);

  const now = () => new Date().toTimeString().split(" ")[0] + ".120";
  const emitLog = (level: string, source: string, message: string) =>
    browserLogListeners.forEach((cb) => cb({ timestamp: now(), level, source, message }));
  const emitProg = (stage: string, percent: number, active: boolean) =>
    browserProgressListeners.forEach((cb) => cb({ stage, percent, active }));

  setTimeout(() => {
    emitProg("Preparando directorio de instancia...", 18, true);
    emitLog("INFO", "AmoraCore", `Iniciando '${profile.name}' (${profile.mcVersion} · ${profile.loader})`);
  }, 60);
  setTimeout(() => {
    emitProg("Optimizando flags GC y memoria JVM...", 48, true);
    emitLog(
      "CMD",
      "JVMOptimizer",
      `${preview.executable} ${preview.jvmArgs.join(" ")} ${preview.gameArgs.join(" ")}`,
    );
  }, 340);
  setTimeout(() => {
    emitProg("Verificando stack ligero Modrinth...", 78, true);
    if (profile.installedMods.length > 0) {
      emitLog(
        "INFO",
        "ModManager",
        `Mods optimizados activos (${profile.installedMods.length}): ${profile.installedMods.join(", ")}`,
      );
    }
  }, 640);
  setTimeout(() => {
    emitLog(
      "SUCCESS",
      "AmoraCore",
      `Pipeline verificado correctamente en ${preview.instanceDir}. Ejecuta 'pnpm tauri dev' en escritorio para lanzar el proceso nativo.`,
    );
    emitProg("Listo", 100, false);
  }, 980);

  return preview;
}

export async function checkForUpdates(): Promise<UpdateInfo> {
  if (isTauri()) return invoke<UpdateInfo>("check_for_updates");
  return {
    currentVersion: "0.2.2",
    latestVersion: "0.2.2",
    updateAvailable: false,
    releaseNotes: "",
    releaseUrl: "https://github.com/CosminSrd/AmoraLauncher/releases",
    portableUrl: null,
    portableSha256: null,
    setupUrl: null,
    setupSha256: null,
  };
}

export async function installUpdate(updateInfo: UpdateInfo): Promise<void> {
  if (isTauri()) {
    await invoke<void>("install_update", { updateInfo });
    return;
  }
  if (typeof window !== "undefined") {
    window.open(updateInfo.releaseUrl, "_blank", "noopener,noreferrer");
  }
}

export async function listInstanceWorlds(profileId: string): Promise<WorldEntry[]> {
  if (isTauri()) return invoke<WorldEntry[]>("list_instance_worlds", { profileId });
  return [];
}

export async function backupInstanceWorld(
  profileId: string,
  worldName: string,
): Promise<BackupResult> {
  if (isTauri()) {
    return invoke<BackupResult>("backup_instance_world", { profileId, worldName });
  }
  throw new Error("Los backups .zip funcionan en la aplicación de escritorio.");
}

export async function listInstanceScreenshots(
  profileId: string,
  limit = 12,
): Promise<ScreenshotEntry[]> {
  if (isTauri()) {
    return invoke<ScreenshotEntry[]>("list_instance_screenshots", { profileId, limit });
  }
  return [];
}

export async function openInstanceSubfolder(
  profileId: string,
  subfolder?: string,
): Promise<void> {
  if (isTauri()) {
    await invoke<void>("open_instance_subfolder", {
      profileId,
      subfolder: subfolder ?? null,
    });
  }
}

export async function subscribeLauncherEvents(
  onLog: LogCallback,
  onProgress: ProgressCallback,
  onUpdateProgress?: ProgressCallback,
  onCrash?: (report: CrashReport) => void,
): Promise<UnlistenFn> {
  if (isTauri()) {
    const unLog = await listen<LogEvent>("amora://log", (e) => onLog(e.payload));
    const unProg = await listen<LaunchProgressEvent>("amora://progress", (e) =>
      onProgress(e.payload),
    );
    const unUpd = onUpdateProgress
      ? await listen<LaunchProgressEvent>("amora://update-progress", (e) =>
          onUpdateProgress(e.payload),
        )
      : () => {};
    const unCrash = onCrash
      ? await listen<CrashReport>("amora://crash", (e) => onCrash(e.payload))
      : () => {};
    return () => {
      unLog();
      unProg();
      unUpd();
      unCrash();
    };
  }
  browserLogListeners.add(onLog);
  browserProgressListeners.add(onProgress);
  return () => {
    browserLogListeners.delete(onLog);
    browserProgressListeners.delete(onProgress);
  };
}
