<script lang="ts">
  import { onMount } from "svelte";
  import AccountModal from "$lib/components/AccountModal.svelte";
  import ConsoleView from "$lib/components/ConsoleView.svelte";
  import ModsView from "$lib/components/ModsView.svelte";
  import PlayView from "$lib/components/PlayView.svelte";
  import SettingsView from "$lib/components/SettingsView.svelte";
  import SidebarRail from "$lib/components/SidebarRail.svelte";
  import {
    cancelLaunch,
    checkForUpdates,
    deleteProfile,
    duplicateProfile,
    getLauncherState,
    getSystemTelemetry,
    installUpdate,
    killGame,
    launchProfile,
    listMcVersions,
    openInstanceDir,
    previewLaunchCommand,
    refreshAccountSession,
    removeAccount,
    saveSettings,
    scanJavaRuntimes,
    selectActiveProfile,
    subscribeLauncherEvents,
    switchAccount,
    upsertProfile,
  } from "$lib/ipc";
  import type {
    Account,
    CrashReport,
    JavaRuntime,
    LauncherProfile,
    LauncherSettings,
    LaunchPreview,
    LaunchProgressEvent,
    LogEvent,
    McVersionEntry,
    NavTab,
    PersistedState,
    SystemTelemetry,
    UpdateInfo,
  } from "$lib/types";

  interface ToastItem {
    id: number;
    kind: "info" | "success" | "error";
    message: string;
  }

  let activeTab = $state<NavTab>("play");
  let showAccountModal = $state(false);
  let bootError = $state<string | null>(null);

  let appState = $state<PersistedState | null>(null);
  let telemetry = $state<SystemTelemetry | null>(null);
  let javaRuntimes = $state<JavaRuntime[]>([]);
  let versions = $state<McVersionEntry[]>([]);
  let launchPreview = $state<LaunchPreview | null>(null);
  let logs = $state<LogEvent[]>([]);
  let crashReport = $state<CrashReport | null>(null);
  let progress = $state<LaunchProgressEvent>({
    stage: "Listo",
    percent: 0,
    active: false,
  });
  let gameRunning = $state(false);

  let updateInfo = $state<UpdateInfo | null>(null);
  let checkingUpdates = $state(false);
  let updateProgress = $state<LaunchProgressEvent>({
    stage: "",
    percent: 0,
    active: false,
  });

  let toasts = $state<ToastItem[]>([]);
  let nextToastId = 1;
  let nextLogId = 1;

  function showToast(kind: ToastItem["kind"], message: string) {
    const id = nextToastId++;
    toasts = [...toasts.slice(-3), { id, kind, message }];
    setTimeout(() => {
      toasts = toasts.filter((t) => t.id !== id);
    }, kind === "error" ? 5000 : 2800);
  }

  function pushLog(level: LogEvent["level"], source: string, message: string) {
    logs = [
      ...logs.slice(-299),
      {
        id: nextLogId++,
        timestamp: new Date().toTimeString().split(" ")[0] + ".000",
        level,
        source,
        message,
      },
    ];
  }

  let activeProfile = $derived.by(() => {
    if (!appState) return null;
    return (
      appState.profiles.find((p) => p.id === appState!.activeProfileId) ??
      appState.profiles[0]
    );
  });

  async function refreshPreview(profileId?: string) {
    try {
      launchPreview = await previewLaunchCommand(profileId);
    } catch (err) {
      pushLog("WARN", "Preview", err instanceof Error ? err.message : String(err));
    }
  }

  async function handleCheckUpdates() {
    checkingUpdates = true;
    try {
      updateInfo = await checkForUpdates();
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      pushLog("WARN", "AutoUpdater", msg);
      showToast("error", msg);
    } finally {
      checkingUpdates = false;
    }
  }

  async function handleInstallUpdate() {
    if (!updateInfo?.updateAvailable) return;
    updateProgress = { stage: "Iniciando actualización...", percent: 5, active: true };
    try {
      await installUpdate(updateInfo);
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      updateProgress = { stage: "", percent: 0, active: false };
      pushLog("ERROR", "AutoUpdater", msg);
      showToast("error", msg);
    }
  }

  async function bootLauncher(): Promise<(() => void) | undefined> {
    bootError = null;
    try {
      const loadedState = await getLauncherState();
      const [sysInfo, runtimes, mcVers] = await Promise.all([
        getSystemTelemetry(),
        scanJavaRuntimes(),
        listMcVersions(loadedState.settings.showSnapshots),
      ]);

      appState = loadedState;
      telemetry = sysInfo;
      javaRuntimes = runtimes;
      versions = mcVers;
      await refreshPreview(loadedState.activeProfileId);

      const cleanup = await subscribeLauncherEvents(
        (logEv) => {
          logs = [...logs.slice(-299), { ...logEv, id: nextLogId++ }];
        },
        (progEv) => {
          progress = progEv;
        },
        (updProg) => {
          updateProgress = updProg;
        },
        (report) => {
          crashReport = report;
          gameRunning = false;
          activeTab = "play";
        },
        (running) => {
          gameRunning = running;
        },
      );

      void handleCheckUpdates();
      refreshAccountSession()
        .then((refreshed) => {
          if (refreshed && appState) {
            appState = { ...appState, activeAccount: refreshed };
          }
        })
        .catch((err) => {
          const msg = err instanceof Error ? err.message : String(err);
          pushLog("WARN", "Auth", msg);
          showToast("error", msg);
        });

      return cleanup;
    } catch (err) {
      bootError = err instanceof Error ? err.message : String(err);
      return undefined;
    }
  }

  onMount(() => {
    let disposed = false;
    let cleanupEvents: (() => void) | undefined;

    bootLauncher().then((cleanup) => {
      if (disposed) {
        cleanup?.();
      } else {
        cleanupEvents = cleanup;
      }
    });

    const telemetryInterval = setInterval(async () => {
      if (document.hidden) return;
      try {
        telemetry = await getSystemTelemetry();
      } catch {
        // Ignore transient telemetry errors
      }
    }, 15000);

    const onKeyDown = (e: KeyboardEvent) => {
      if (e.ctrlKey || e.metaKey) {
        const tabs: Record<string, NavTab> = {
          "1": "play",
          "2": "mods",
          "3": "settings",
          "4": "console",
        };
        if (tabs[e.key]) {
          e.preventDefault();
          activeTab = tabs[e.key];
        }
      }
    };
    window.addEventListener("keydown", onKeyDown);

    return () => {
      disposed = true;
      cleanupEvents?.();
      clearInterval(telemetryInterval);
      window.removeEventListener("keydown", onKeyDown);
    };
  });

  async function handleSelectProfile(profileId: string) {
    try {
      appState = await selectActiveProfile(profileId);
      await refreshPreview(profileId);
    } catch (err) {
      showToast("error", err instanceof Error ? err.message : String(err));
    }
  }

  async function handleUpsertProfile(profile: LauncherProfile, setActive: boolean) {
    try {
      appState = await upsertProfile(profile, setActive);
      await refreshPreview(setActive ? profile.id : appState.activeProfileId);
    } catch (err) {
      showToast("error", err instanceof Error ? err.message : String(err));
    }
  }

  async function handleDeleteProfile(profileId: string) {
    try {
      appState = await deleteProfile(profileId);
      await refreshPreview(appState.activeProfileId);
      showToast("info", "Perfil eliminado");
    } catch (err) {
      showToast("error", err instanceof Error ? err.message : String(err));
    }
  }

  async function handleDuplicateProfile(profileId: string) {
    try {
      appState = await duplicateProfile(profileId);
      await refreshPreview(appState.activeProfileId);
      showToast("success", "Perfil duplicado");
    } catch (err) {
      showToast("error", err instanceof Error ? err.message : String(err));
    }
  }

  async function handleOpenInstanceDir(profileId: string) {
    try {
      const path = await openInstanceDir(profileId);
      showToast("info", `Carpeta abierta: ${path}`);
    } catch (err) {
      showToast("error", err instanceof Error ? err.message : String(err));
    }
  }

  async function handleSaveSettings(next: LauncherSettings) {
    if (!appState) return;
    const prevSnapshots = appState.settings.showSnapshots;
    try {
      const saved = await saveSettings(next);
      appState = { ...appState, settings: saved };
      if (saved.showSnapshots !== prevSnapshots) {
        versions = await listMcVersions(saved.showSnapshots);
      }
      await refreshPreview(appState.activeProfileId);
    } catch (err) {
      showToast("error", err instanceof Error ? err.message : String(err));
    }
  }

  async function handleRescanJava() {
    try {
      javaRuntimes = await scanJavaRuntimes();
      await refreshPreview(appState?.activeProfileId);
      showToast("success", `${javaRuntimes.length} runtime(s) de Java detectados`);
    } catch (err) {
      showToast("error", err instanceof Error ? err.message : String(err));
    }
  }

  async function handleLaunch() {
    if (!activeProfile) return;
    crashReport = null;
    progress = { stage: "Iniciando...", percent: 5, active: true };
    try {
      launchPreview = await launchProfile(activeProfile.id);
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      progress = { stage: "Error", percent: 0, active: false };
      pushLog("ERROR", "AmoraCore", msg);
      showToast("error", msg);
    }
  }

  async function handleCancelLaunch() {
    try {
      await cancelLaunch();
      progress = { stage: "Cancelando...", percent: progress.percent, active: false };
      showToast("info", "Descarga cancelada");
    } catch (err) {
      showToast("error", err instanceof Error ? err.message : String(err));
    }
  }

  async function handleKillGame() {
    try {
      await killGame();
      showToast("info", "Señal de cierre enviada a Minecraft");
    } catch (err) {
      showToast("error", err instanceof Error ? err.message : String(err));
    }
  }

  function handleAccountChanged(updated: Account) {
    if (!appState) return;
    const prevList = appState.accounts?.length ? appState.accounts : [appState.activeAccount];
    const exists = prevList.some((a) => a.id === updated.id);
    const accounts = exists
      ? prevList.map((a) => (a.id === updated.id ? updated : a))
      : [updated, ...prevList];
    appState = { ...appState, activeAccount: updated, accounts };
    showToast("success", `Cuenta activa: ${updated.username}`);
    void refreshPreview(appState.activeProfileId);
  }

  async function handleSwitchAccount(accountId: string) {
    try {
      appState = await switchAccount(accountId);
      showToast("success", `Cambiado a ${appState.activeAccount.username}`);
      void refreshPreview(appState.activeProfileId);
    } catch (err) {
      showToast("error", err instanceof Error ? err.message : String(err));
    }
  }

  async function handleRemoveAccount(accountId: string) {
    try {
      appState = await removeAccount(accountId);
      showToast("info", "Cuenta eliminada");
      void refreshPreview(appState.activeProfileId);
    } catch (err) {
      showToast("error", err instanceof Error ? err.message : String(err));
    }
  }
</script>

{#if bootError}
  <div class="boot-loader">
    <div class="boot-error surface-card">
      <h2 class="mono">Error al iniciar AmoraLauncher</h2>
      <p>{bootError}</p>
      <button type="button" class="btn-primary" onclick={() => void bootLauncher()}>
        Reintentar
      </button>
    </div>
  </div>
{:else if appState && activeProfile}
  <div class="launcher-shell">
    <SidebarRail
      {activeTab}
      account={appState.activeAccount}
      {telemetry}
      logCount={logs.length}
      {updateInfo}
      {updateProgress}
      onSelectTab={(t) => (activeTab = t)}
      onOpenAccount={() => (showAccountModal = true)}
      onInstallUpdate={handleInstallUpdate}
    />

    <main class="workspace">
      {#if activeTab === "play"}
        <PlayView
          profiles={appState.profiles}
          {activeProfile}
          {versions}
          allocatedRamMb={appState.settings.allocatedRamMb}
          {launchPreview}
          {progress}
          {gameRunning}
          {crashReport}
          onSelectProfile={handleSelectProfile}
          onSaveProfile={handleUpsertProfile}
          onDeleteProfile={handleDeleteProfile}
          onDuplicateProfile={handleDuplicateProfile}
          onOpenInstanceDir={handleOpenInstanceDir}
          onLaunch={handleLaunch}
          onCancelLaunch={handleCancelLaunch}
          onKillGame={handleKillGame}
          onOpenMods={() => (activeTab = "mods")}
          onOpenConsole={() => (activeTab = "console")}
          onDismissCrash={() => (crashReport = null)}
        />
      {:else if activeTab === "mods"}
        <ModsView
          profile={activeProfile}
          onUpdateProfile={(updated) => handleUpsertProfile(updated, true)}
        />
      {:else if activeTab === "settings"}
        <SettingsView
          settings={appState.settings}
          {telemetry}
          {javaRuntimes}
          {launchPreview}
          {updateInfo}
          {updateProgress}
          {checkingUpdates}
          onSaveSettings={handleSaveSettings}
          onRescanJava={handleRescanJava}
          onCheckUpdates={handleCheckUpdates}
          onInstallUpdate={handleInstallUpdate}
        />
      {:else}
        <ConsoleView
          {logs}
          {launchPreview}
          onClearLogs={() => (logs = [])}
          onTriggerTestLaunch={handleLaunch}
        />
      {/if}
    </main>

    {#if showAccountModal}
      <AccountModal
        account={appState.activeAccount}
        accounts={appState.accounts?.length ? appState.accounts : [appState.activeAccount]}
        onClose={() => (showAccountModal = false)}
        onAccountChanged={handleAccountChanged}
        onSwitchAccount={handleSwitchAccount}
        onRemoveAccount={handleRemoveAccount}
      />
    {/if}

    {#if toasts.length > 0}
      <div class="toast-stack" role="status" aria-live="polite">
        {#each toasts as t (t.id)}
          <div class="toast toast-{t.kind}">
            <span>{t.message}</span>
          </div>
        {/each}
      </div>
    {/if}
  </div>
{:else}
  <div class="boot-loader">
    <span class="mono">Cargando AmoraLauncher...</span>
  </div>
{/if}

<style>
  .launcher-shell {
    display: flex;
    width: 100vw;
    height: 100vh;
    overflow: hidden;
    background: var(--bg-canvas);
  }

  .workspace {
    flex: 1;
    min-width: 0;
    height: 100%;
    overflow: hidden;
  }

  .boot-loader {
    width: 100vw;
    height: 100vh;
    display: grid;
    place-items: center;
    color: var(--text-muted);
    font-size: 0.85rem;
    padding: 20px;
  }

  .boot-error {
    max-width: 440px;
    padding: 22px;
    display: flex;
    flex-direction: column;
    gap: 12px;
    align-items: flex-start;
  }

  .boot-error h2 {
    font-size: 1rem;
    color: hsl(4, 85%, 72%);
  }

  .boot-error p {
    font-size: 0.84rem;
    color: var(--text-secondary);
  }

  .toast-stack {
    position: fixed;
    right: 20px;
    bottom: 20px;
    z-index: 500;
    display: flex;
    flex-direction: column;
    gap: 8px;
    pointer-events: none;
  }

  .toast {
    padding: 10px 14px;
    border-radius: var(--radius-sm);
    font-size: 0.82rem;
    font-weight: 500;
    background: var(--bg-elevated);
    color: var(--text-primary);
    border: 1px solid var(--border-strong);
    box-shadow: var(--shadow-modal);
    max-width: 340px;
  }

  .toast-success {
    border-color: hsla(152, 56%, 46%, 0.55);
    color: hsl(152, 68%, 74%);
  }

  .toast-error {
    border-color: hsla(4, 78%, 58%, 0.55);
    color: hsl(4, 88%, 78%);
  }
</style>
