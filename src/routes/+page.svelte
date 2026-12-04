<script lang="ts">
  import { onMount } from "svelte";
  import AccountModal from "$lib/components/AccountModal.svelte";
  import ConsoleView from "$lib/components/ConsoleView.svelte";
  import GalleryView from "$lib/components/GalleryView.svelte";
  import ModsView from "$lib/components/ModsView.svelte";
  import PlayView from "$lib/components/PlayView.svelte";
  import SettingsView from "$lib/components/SettingsView.svelte";
  import SidebarRail from "$lib/components/SidebarRail.svelte";
  import SkinsView from "$lib/components/SkinsView.svelte";
  import {
    checkForUpdates,
    getLauncherState,
    getSystemTelemetry,
    installUpdate,
    launchProfile,
    listMcVersions,
    previewLaunchCommand,
    refreshAccountSession,
    saveSettings,
    scanJavaRuntimes,
    selectActiveProfile,
    subscribeLauncherEvents,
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

  let activeTab = $state<NavTab>("play");
  let showAccountModal = $state(false);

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

  let updateInfo = $state<UpdateInfo | null>(null);
  let checkingUpdates = $state(false);
  let updateProgress = $state<LaunchProgressEvent>({
    stage: "",
    percent: 0,
    active: false,
  });

  let activeProfile = $derived.by(() => {
    if (!appState) return null;
    return (
      appState.profiles.find((p) => p.id === appState!.activeProfileId) ??
      appState.profiles[0]
    );
  });

  $effect(() => {
    if (typeof document !== "undefined" && appState?.settings) {
      document.documentElement.dataset.accent = appState.settings.accentTheme ?? "emerald";
    }
  });

  async function refreshPreview(profileId?: string) {
    launchPreview = await previewLaunchCommand(profileId);
  }

  async function handleCheckUpdates() {
    checkingUpdates = true;
    try {
      updateInfo = await checkForUpdates();
    } catch (err) {
      logs = [
        ...logs,
        {
          timestamp: new Date().toTimeString().split(" ")[0] + ".000",
          level: "WARN",
          source: "AutoUpdater",
          message: err instanceof Error ? err.message : String(err),
        },
      ];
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
      updateProgress = { stage: "", percent: 0, active: false };
      logs = [
        ...logs,
        {
          timestamp: new Date().toTimeString().split(" ")[0] + ".000",
          level: "WARN",
          source: "AutoUpdater",
          message: err instanceof Error ? err.message : String(err),
        },
      ];
      activeTab = "console";
    }
  }

  onMount(() => {
    let cleanupEvents: (() => void) | undefined;

    (async () => {
      const [loadedState, sysInfo, runtimes, mcVers] = await Promise.all([
        getLauncherState(),
        getSystemTelemetry(),
        scanJavaRuntimes(),
        listMcVersions(false),
      ]);

      appState = loadedState;
      telemetry = sysInfo;
      javaRuntimes = runtimes;
      versions = mcVers;
      await refreshPreview(loadedState.activeProfileId);

      cleanupEvents = await subscribeLauncherEvents(
        (logEv) => {
          logs = [...logs.slice(-299), logEv];
        },
        (progEv) => {
          progress = progEv;
        },
        (updProg) => {
          updateProgress = updProg;
        },
        (report) => {
          crashReport = report;
          activeTab = "play";
        },
      );

      // Non-blocking background update check & Microsoft token silent refresh
      void handleCheckUpdates();
      refreshAccountSession()
        .then((refreshed) => {
          if (refreshed && appState) {
            appState = { ...appState, activeAccount: refreshed };
          }
        })
        .catch(() => {});
    })();

    return () => {
      cleanupEvents?.();
    };
  });

  async function handleSelectProfile(profileId: string) {
    appState = await selectActiveProfile(profileId);
    await refreshPreview(profileId);
  }

  async function handleUpsertProfile(profile: LauncherProfile, setActive: boolean) {
    appState = await upsertProfile(profile, setActive);
    await refreshPreview(setActive ? profile.id : appState.activeProfileId);
  }

  async function handleSaveSettings(next: LauncherSettings) {
    if (!appState) return;
    const saved = await saveSettings(next);
    appState = { ...appState, settings: saved };
    await refreshPreview(appState.activeProfileId);
  }

  async function handleRescanJava() {
    javaRuntimes = await scanJavaRuntimes();
    await refreshPreview(appState?.activeProfileId);
  }

  async function handleLaunch() {
    if (!activeProfile) return;
    crashReport = null;
    progress = { stage: "Iniciando...", percent: 5, active: true };
    launchPreview = await launchProfile(activeProfile.id);
  }

  function handleAccountChanged(updated: Account) {
    if (!appState) return;
    appState = { ...appState, activeAccount: updated };
    void refreshPreview(appState.activeProfileId);
  }
</script>

{#if appState && activeProfile}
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
          {crashReport}
          onSelectProfile={handleSelectProfile}
          onSaveProfile={handleUpsertProfile}
          onStateReplaced={(next) => {
            appState = next;
            void refreshPreview(next.activeProfileId);
          }}
          onLaunch={handleLaunch}
          onOpenMods={() => (activeTab = "mods")}
          onOpenConsole={() => (activeTab = "console")}
          onDismissCrash={() => (crashReport = null)}
        />
      {:else if activeTab === "mods"}
        <ModsView
          profile={activeProfile}
          onUpdateProfile={(updated) => handleUpsertProfile(updated, true)}
        />
      {:else if activeTab === "skins"}
        <SkinsView account={appState.activeAccount} />
      {:else if activeTab === "gallery"}
        <GalleryView profile={activeProfile} />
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
        onClose={() => (showAccountModal = false)}
        onAccountChanged={handleAccountChanged}
      />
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
  }
</style>
