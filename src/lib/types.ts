export type Modloader = "fabric" | "vanilla" | "neoforge" | "forge";

export type OptimizationPreset = "turbo" | "balanced" | "low_resource";

export type ModrinthProjectType = "mod" | "shader" | "resourcepack";

export type NavTab = "play" | "mods" | "skins" | "gallery" | "settings" | "console";

export interface LauncherProfile {
  id: string;
  name: string;
  mcVersion: string;
  loader: Modloader;
  loaderVersion: string | null;
  optimization: OptimizationPreset;
  bundlePerfMods: boolean;
  installedMods: string[];
  installedShaders: string[];
  installedResourcepacks: string[];
  quickPlayServer?: string | null;
  lastPlayed: string | null;
}

export interface Account {
  id: string;
  username: string;
  uuid: string;
  kind: "offline" | "microsoft" | "yggdrasil";
  accessToken: string | null;
  refreshToken?: string | null;
  expiresAt?: number | null;
  msClientId?: string | null;
  yggdrasilUrl?: string | null;
  clientToken?: string | null;
}

export interface LocalSkinSummary {
  hasSkin: boolean;
  hasCape: boolean;
  skinModel: "classic" | "slim";
  skinDataUrl: string | null;
  capeDataUrl: string | null;
}

export interface DeviceCodePrompt {
  userCode: string;
  deviceCode: string;
  verificationUri: string;
  expiresIn: number;
  interval: number;
  message: string;
  configured: boolean;
  clientId: string;
}

export interface JavaRuntime {
  path: string;
  version: string;
  major: number;
  vendor: string;
  is64bit: boolean;
}

export interface SystemTelemetry {
  totalRamMb: number;
  availableRamMb: number;
  recommendedRamMb: number;
  launcherRamMb: number;
  cpuCores: number;
  osName: string;
  arch: string;
}

export interface LauncherSettings {
  allocatedRamMb: number;
  jvmPreset: "auto_optimized" | "zgc" | "aikar_g1gc" | "low_ram";
  customJvmArgs: string;
  selectedJavaPath: string | null;
  hideOnLaunch: boolean;
  discordRpc: boolean;
  closeOnLaunch: boolean;
  showSnapshots: boolean;
  concurrentDownloads: number;
  accentTheme?: "emerald" | "amethyst" | "amber" | "cyan" | "ruby";
}

export interface PersistedState {
  activeProfileId: string;
  profiles: LauncherProfile[];
  activeAccount: Account;
  settings: LauncherSettings;
}

export interface McVersionEntry {
  id: string;
  versionType: string;
  releaseTime: string;
  recommendedJava: number;
}

export interface ModrinthMod {
  projectId: string;
  slug: string;
  title: string;
  description: string;
  downloads: number;
  iconUrl: string | null;
  categories: string[];
  author: string;
  recommendedCore: boolean;
  projectType?: string;
}

export interface LogEvent {
  timestamp: string;
  level: "INFO" | "WARN" | "CMD" | "SUCCESS" | string;
  source: string;
  message: string;
}

export interface LaunchProgressEvent {
  stage: string;
  percent: number;
  active: boolean;
}

export interface LaunchPreview {
  executable: string;
  jvmArgs: string[];
  gameArgs: string[];
  instanceDir: string;
  requiredJavaMajor: number;
}

export interface UpdateInfo {
  currentVersion: string;
  latestVersion: string;
  updateAvailable: boolean;
  releaseNotes: string;
  releaseUrl: string;
  portableUrl: string | null;
  portableSha256: string | null;
  setupUrl: string | null;
  setupSha256: string | null;
}

export interface CrashReport {
  title: string;
  summary: string;
  suggestion: string;
  exitCode: number;
  suspectLine: string | null;
  reportFile: string | null;
}

export interface WorldEntry {
  name: string;
  sizeMb: number;
  lastModified: string;
  backupCount: number;
}

export interface BackupResult {
  fileName: string;
  fullPath: string;
  sizeMb: number;
}

export interface ScreenshotEntry {
  fileName: string;
  fullPath: string;
  sizeKb: number;
  takenAt: string;
  dataUrl: string;
}
