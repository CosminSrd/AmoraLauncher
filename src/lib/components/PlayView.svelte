<script lang="ts">
  import { exportMrpack, importMrpack, importVanillaMinecraft } from "../ipc";
  import type {
    CrashReport,
    LauncherProfile,
    LaunchPreview,
    LaunchProgressEvent,
    McVersionEntry,
    Modloader,
    OptimizationPreset,
    PersistedState,
  } from "../types";

  interface Props {
    profiles: LauncherProfile[];
    activeProfile: LauncherProfile;
    versions: McVersionEntry[];
    allocatedRamMb: number;
    launchPreview: LaunchPreview | null;
    progress: LaunchProgressEvent;
    crashReport: CrashReport | null;
    onSelectProfile: (id: string) => void;
    onSaveProfile: (profile: LauncherProfile, setActive: boolean) => void;
    onStateReplaced?: (next: PersistedState) => void;
    onLaunch: () => void;
    onOpenMods: () => void;
    onOpenConsole: () => void;
    onDismissCrash: () => void;
  }

  let {
    profiles,
    activeProfile,
    versions,
    allocatedRamMb,
    launchPreview,
    progress,
    crashReport,
    onSelectProfile,
    onSaveProfile,
    onStateReplaced,
    onLaunch,
    onOpenMods,
    onOpenConsole,
    onDismissCrash,
  }: Props = $props();

  let showCreator = $state(false);
  let draftName = $state("");
  let draftVersion = $state("1.21.4");
  let draftLoader = $state<Modloader>("fabric");
  let draftOpt = $state<OptimizationPreset>("turbo");
  let toolBusy = $state(false);
  let toolMessage = $state<string | null>(null);
  let mrpackInputEl: HTMLInputElement | null = $state(null);

  let versionOptions = $derived.by(() => {
    const hasActive = versions.some((v) => v.id === activeProfile.mcVersion);
    if (hasActive) return versions;
    return [
      ...versions,
      {
        id: activeProfile.mcVersion,
        versionType: "release",
        releaseTime: "",
        recommendedJava: launchPreview?.requiredJavaMajor ?? 21,
      },
    ];
  });

  const loaderLabels: Record<Modloader, string> = {
    fabric: "Fabric",
    vanilla: "Vanilla",
    neoforge: "NeoForge",
    forge: "Forge",
  };

  const optLabels: Record<OptimizationPreset, string> = {
    turbo: "Turbo ZGC",
    balanced: "Equilibrado",
    low_resource: "Low-RAM",
  };

  function handleQuickVersionChange(newVersion: string) {
    onSaveProfile(
      {
        ...activeProfile,
        mcVersion: newVersion,
        name: `${newVersion} · ${loaderLabels[activeProfile.loader]} Optimizado`,
      },
      true,
    );
  }

  function handleQuickLoaderChange(newLoader: Modloader) {
    onSaveProfile(
      {
        ...activeProfile,
        loader: newLoader,
        bundlePerfMods: newLoader !== "vanilla",
        name: `${activeProfile.mcVersion} · ${loaderLabels[newLoader]} Optimizado`,
      },
      true,
    );
  }

  function handleQuickPlayChange(rawValue: string) {
    const trimmed = rawValue.trim();
    const nextVal = trimmed.length > 0 ? trimmed : null;
    if ((activeProfile.quickPlayServer ?? null) === nextVal) return;
    onSaveProfile(
      {
        ...activeProfile,
        quickPlayServer: nextVal,
      },
      true,
    );
  }

  async function handleMrpackSelected(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = "";
    if (!file) return;
    toolBusy = true;
    toolMessage = `Importando ${file.name}...`;
    try {
      const buf = await file.arrayBuffer();
      const bytes = new Uint8Array(buf);
      let bin = "";
      for (let i = 0; i < bytes.length; i += 0x8000) {
        bin += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
      }
      const b64 = btoa(bin);
      const nextState = await importMrpack(b64);
      onStateReplaced?.(nextState);
      toolMessage = `Modpack ${file.name} importado y activado correctamente.`;
    } catch (err) {
      toolMessage = `Error importando .mrpack: ${String(err)}`;
    } finally {
      toolBusy = false;
    }
  }

  async function handleExportMrpack() {
    toolBusy = true;
    toolMessage = "Exportando perfil a .mrpack...";
    try {
      const outPath = await exportMrpack(activeProfile.id);
      toolMessage = `Exportado en: ${outPath}`;
    } catch (err) {
      toolMessage = `Error exportando .mrpack: ${String(err)}`;
    } finally {
      toolBusy = false;
    }
  }

  async function handleImportVanilla() {
    toolBusy = true;
    toolMessage = "Importando mundos y capturas desde .minecraft...";
    try {
      const summary = await importVanillaMinecraft(activeProfile.id);
      toolMessage = summary;
    } catch (err) {
      toolMessage = `No se pudo importar desde .minecraft: ${String(err)}`;
    } finally {
      toolBusy = false;
    }
  }

  function handleCreateProfile(e: SubmitEvent) {
    e.preventDefault();
    const cleanName =
      draftName.trim() || `${draftVersion} · ${loaderLabels[draftLoader]} Optimizado`;
    const newProfile: LauncherProfile = {
      id: `prof-${Date.now().toString(36)}`,
      name: cleanName,
      mcVersion: draftVersion,
      loader: draftLoader,
      loaderVersion: null,
      optimization: draftOpt,
      bundlePerfMods: draftLoader !== "vanilla",
      installedMods:
        draftLoader !== "vanilla"
          ? ["sodium", "lithium", "ferrite-core", "entityculling"]
          : [],
      installedShaders: [],
      installedResourcepacks: [],
      lastPlayed: "Recién creado",
      quickPlayServer: null,
    };
    onSaveProfile(newProfile, true);
    draftName = "";
    showCreator = false;
  }
</script>

<section class="play-screen">
  {#if crashReport}
    <div class="crash-banner surface-card" role="alert">
      <div class="crash-head">
        <div>
          <span class="crash-tag">Analizador de Crashes · Código {crashReport.exitCode}</span>
          <h3>{crashReport.title}</h3>
        </div>
        <div class="crash-actions">
          <button type="button" class="btn-secondary" onclick={onOpenConsole}>
            Ver Consola
          </button>
          <button type="button" class="btn-secondary" onclick={onDismissCrash}>
            Cerrar
          </button>
        </div>
      </div>
      <p class="crash-summary">{crashReport.summary}</p>
      <p class="crash-tip"><strong>Solución recomendada:</strong> {crashReport.suggestion}</p>
      {#if crashReport.suspectLine}
        <code class="crash-line mono">{crashReport.suspectLine}</code>
      {/if}
    </div>
  {/if}
  <!-- Hero Showcase -->
  <div class="hero-card">
    <img
      src="/assets/hero-banner.webp"
      alt="Paisaje nocturno de Minecraft en AmoraLauncher"
      class="hero-bg"
    />
    <div class="hero-vignette"></div>

    <div class="hero-content">
      <div class="hero-meta-row">
        <span class="badge badge-emerald">
          {optLabels[activeProfile.optimization]}
        </span>
        <span class="badge mono">
          Java {launchPreview?.requiredJavaMajor ?? 21} · {(allocatedRamMb / 1024).toFixed(1)} GB RAM
        </span>
        {#if activeProfile.installedMods.length > 0}
          <button type="button" class="badge mod-pill" onclick={onOpenMods}>
            {activeProfile.installedMods.length} mods optimizados →
          </button>
        {/if}
      </div>

      <h1>Juega ligero, siempre al máximo de FPS</h1>
      <p class="hero-lead">
        Elige cualquier versión de Minecraft y Amora ajustará automáticamente el recolector de memoria JVM y el stack ligero de rendimiento sin consumir recursos en segundo plano.
      </p>
    </div>
  </div>

  <!-- Profiles Strip -->
  <div class="profiles-section">
    <div class="section-header">
      <h2>Tus Instancias Optimizadas</h2>
      <div class="section-actions">
        <input
          bind:this={mrpackInputEl}
          type="file"
          accept=".mrpack,application/zip"
          class="sr-only"
          onchange={handleMrpackSelected}
        />
        <button
          type="button"
          class="btn-secondary btn-compact"
          disabled={toolBusy}
          onclick={() => mrpackInputEl?.click()}
          title="Importar un modpack .mrpack de Modrinth"
        >
          Importar .mrpack
        </button>
        <button
          type="button"
          class="btn-secondary btn-compact"
          disabled={toolBusy}
          onclick={handleExportMrpack}
          title="Exportar el perfil activo como .mrpack"
        >
          Exportar .mrpack
        </button>
        <button
          type="button"
          class="btn-secondary btn-compact"
          disabled={toolBusy}
          onclick={handleImportVanilla}
          title="Copiar mundos y capturas desde tu .minecraft oficial"
        >
          Importar .minecraft
        </button>
        <button
          id="btn-new-profile"
          type="button"
          class="btn-secondary btn-compact"
          onclick={() => (showCreator = !showCreator)}
        >
          {showCreator ? "Cancelar" : "+ Nueva Instancia"}
        </button>
      </div>
    </div>

    {#if toolMessage}
      <div class="tool-notice surface-card">
        <span>{toolMessage}</span>
        <button type="button" class="btn-secondary btn-compact" onclick={() => (toolMessage = null)}>
          OK
        </button>
      </div>
    {/if}

    {#if showCreator}
      <form class="creator-card surface-card" onsubmit={handleCreateProfile}>
        <div class="creator-grid">
          <div>
            <label class="field-label" for="new-prof-name">Nombre del perfil</label>
            <input
              id="new-prof-name"
              class="input-field"
              type="text"
              placeholder="Ej: Survival 1.21.4 Amigos"
              bind:value={draftName}
            />
          </div>

          <div>
            <label class="field-label" for="new-prof-version">Versión Minecraft</label>
            <select id="new-prof-version" class="select-field mono" bind:value={draftVersion}>
              {#each versions as v (v.id)}
                <option value={v.id}>{v.id} (Java {v.recommendedJava})</option>
              {/each}
            </select>
          </div>

          <div>
            <label class="field-label" for="new-prof-loader">Modloader</label>
            <select id="new-prof-loader" class="select-field" bind:value={draftLoader}>
              <option value="fabric">Fabric (Recomendado FPS)</option>
              <option value="neoforge">NeoForge</option>
              <option value="forge">Forge</option>
              <option value="vanilla">Vanilla Puro</option>
            </select>
          </div>

          <div>
            <label class="field-label" for="new-prof-opt">Perfil de Recursos</label>
            <select id="new-prof-opt" class="select-field" bind:value={draftOpt}>
              <option value="turbo">Turbo ZGC (Máximos FPS)</option>
              <option value="balanced">Equilibrado</option>
              <option value="low_resource">Low-RAM (PCs 4–8 GB)</option>
            </select>
          </div>
        </div>

        <div class="creator-actions">
          <span class="creator-note">
            {#if draftLoader !== "vanilla"}
              Incluye automáticamente Sodium, Lithium, FerriteCore y EntityCulling.
            {:else}
              Ejecución limpia con flags JVM optimizados.
            {/if}
          </span>
          <button id="btn-create-profile-submit" type="submit" class="btn-primary btn-sm">
            Crear Perfil
          </button>
        </div>
      </form>
    {/if}

    <div class="profile-grid">
      {#each profiles as prof (prof.id)}
        {@const isSelected = prof.id === activeProfile.id}
        <button
          id="profile-card-{prof.id}"
          type="button"
          class="profile-card surface-card"
          class:active={isSelected}
          onclick={() => onSelectProfile(prof.id)}
        >
          <div class="prof-top">
            <span class="prof-version mono">{prof.mcVersion}</span>
            <span class="badge" class:badge-emerald={prof.optimization === "turbo"}>
              {loaderLabels[prof.loader]}
            </span>
          </div>
          <strong class="prof-title">{prof.name}</strong>
          <div class="prof-foot">
            <span>{optLabels[prof.optimization]}</span>
            <span>·</span>
            <span>
              {prof.installedMods.length > 0
                ? `${prof.installedMods.length} mods activos`
                : "Sin mods externos"}
            </span>
          </div>
        </button>
      {/each}
    </div>
  </div>

  <!-- Bottom Action Launch Bar -->
  <footer class="launch-dock surface-card">
    {#if progress.active}
      <div class="progress-track" aria-hidden="true">
        <div class="progress-fill" style="width: {progress.percent}%"></div>
      </div>
    {/if}

    <div class="dock-selectors">
      <div class="dock-field">
        <label for="quick-version-select">Versión activa</label>
        <select
          id="quick-version-select"
          class="select-field mono"
          value={activeProfile.mcVersion}
          onchange={(e) =>
            handleQuickVersionChange((e.currentTarget as HTMLSelectElement).value)}
        >
          {#each versionOptions as v (v.id)}
            <option value={v.id}>{v.id}</option>
          {/each}
        </select>
      </div>

      <div class="dock-field">
        <label for="quick-loader-select">Modloader</label>
        <select
          id="quick-loader-select"
          class="select-field"
          value={activeProfile.loader}
          onchange={(e) =>
            handleQuickLoaderChange((e.currentTarget as HTMLSelectElement).value as Modloader)}
        >
          <option value="fabric">Fabric (Optimizado)</option>
          <option value="vanilla">Vanilla</option>
          <option value="neoforge">NeoForge</option>
          <option value="forge">Forge</option>
        </select>
      </div>

      <div class="dock-field dock-quickplay">
        <label for="quick-play-ip">Servidor rápido (opcional)</label>
        <input
          id="quick-play-ip"
          type="text"
          class="input-field mono"
          placeholder="ej. play.mi-server.gg"
          value={activeProfile.quickPlayServer ?? ""}
          onchange={(e) =>
            handleQuickPlayChange((e.currentTarget as HTMLInputElement).value)}
        />
      </div>
    </div>

    <div class="dock-status">
      {#if progress.active}
        <span class="stage-text">{progress.stage}</span>
        <span class="stage-pct mono">{progress.percent}%</span>
      {:else}
        <span class="ready-title">{activeProfile.name}</span>
        <span class="ready-sub mono">
          {launchPreview?.jvmArgs.slice(0, 2).join(" ") ?? `-Xmx${allocatedRamMb}M`} · Listo
        </span>
      {/if}
    </div>

    <button
      id="btn-launch-minecraft"
      type="button"
      class="btn-primary launch-cta"
      disabled={progress.active}
      onclick={onLaunch}
    >
      <svg width="18" height="18" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
        <polygon points="6 3 20 12 6 21 6 3"></polygon>
      </svg>
      <span>{progress.active ? "LANZANDO..." : "JUGAR"}</span>
    </button>
  </footer>
</section>

<style>
  .play-screen {
    height: 100%;
    padding: 20px 24px;
    display: flex;
    flex-direction: column;
    gap: 18px;
    overflow-y: auto;
  }

  .crash-banner {
    padding: 14px 18px;
    background: hsla(4, 52%, 14%, 0.55);
    border-color: hsla(4, 76%, 58%, 0.35);
    display: flex;
    flex-direction: column;
    gap: 7px;
    flex-shrink: 0;
  }

  .crash-head {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 12px;
  }

  .crash-tag {
    font-size: 0.72rem;
    font-weight: 700;
    color: hsl(4, 85%, 70%);
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }

  .crash-banner h3 {
    font-size: 0.98rem;
    font-weight: 700;
    color: var(--text-primary);
    margin-top: 2px;
  }

  .crash-actions {
    display: flex;
    gap: 8px;
    flex-shrink: 0;
  }

  .crash-summary,
  .crash-tip {
    font-size: 0.83rem;
    color: var(--text-secondary);
  }

  .crash-line {
    padding: 8px 10px;
    border-radius: var(--radius-sm);
    background: var(--bg-canvas);
    border: 1px solid var(--border-subtle);
    font-size: 0.75rem;
    color: hsl(4, 80%, 74%);
    word-break: break-word;
  }

  .hero-card {
    position: relative;
    min-height: 238px;
    border-radius: var(--radius-lg);
    overflow: hidden;
    border: 1px solid var(--border-strong);
    box-shadow: var(--shadow-panel);
    display: flex;
    align-items: flex-end;
    padding: 26px 28px;
    flex-shrink: 0;
  }

  .hero-bg {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    object-position: center 42%;
    z-index: 0;
    transition: transform 6s ease;
  }

  .hero-card:hover .hero-bg {
    transform: scale(1.02);
  }

  .hero-vignette {
    position: absolute;
    inset: 0;
    z-index: 1;
    background: linear-gradient(
      95deg,
      hsla(158, 16%, 5%, 0.94) 0%,
      hsla(158, 14%, 6%, 0.78) 48%,
      hsla(158, 12%, 6%, 0.25) 100%
    );
  }

  .hero-content {
    position: relative;
    z-index: 2;
    max-width: 560px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .hero-meta-row {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: center;
  }

  .mod-pill {
    cursor: pointer;
    transition: border-color 140ms ease, color 140ms ease;
  }

  .mod-pill:hover {
    border-color: var(--accent-primary);
    color: var(--text-primary);
  }

  h1 {
    font-size: 1.72rem;
    font-weight: 700;
    line-height: 1.15;
    letter-spacing: -0.03em;
    color: hsl(150, 20%, 97%);
  }

  .hero-lead {
    font-size: 0.88rem;
    color: hsl(152, 10%, 76%);
    line-height: 1.55;
  }

  .profiles-section {
    display: flex;
    flex-direction: column;
    gap: 12px;
    flex: 1;
  }

  .section-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }

  h2 {
    font-size: 0.96rem;
    font-weight: 700;
    color: var(--text-secondary);
    letter-spacing: -0.01em;
  }

  .creator-card {
    padding: 16px;
    display: flex;
    flex-direction: column;
    gap: 14px;
    background: var(--bg-elevated);
  }

  .creator-grid {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 10px;
  }

  .field-label {
    display: block;
    font-size: 0.75rem;
    font-weight: 600;
    color: var(--text-secondary);
    margin-bottom: 5px;
  }

  .creator-actions {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
  }

  .creator-note {
    font-size: 0.78rem;
    color: var(--text-secondary);
  }

  .btn-sm {
    height: 36px;
    padding: 0 18px;
    font-size: 0.85rem;
  }

  .profile-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 12px;
  }

  .profile-card {
    padding: 14px 16px;
    text-align: left;
    display: flex;
    flex-direction: column;
    gap: 8px;
    transition: transform 140ms var(--ease-snappy), border-color 140ms ease, background-color 140ms ease;
  }

  .profile-card:hover {
    transform: translateY(-2px);
    background: var(--bg-elevated);
    border-color: var(--border-strong);
  }

  .profile-card.active {
    background: var(--bg-elevated);
    border-color: hsla(152, 56%, 46%, 0.5);
    box-shadow: inset 0 1px 0 hsla(152, 60%, 70%, 0.12);
  }

  .prof-top {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }

  .prof-version {
    font-size: 0.82rem;
    font-weight: 600;
    color: hsl(152, 60%, 62%);
  }

  .prof-title {
    font-size: 0.94rem;
    font-weight: 700;
    color: var(--text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .prof-foot {
    display: flex;
    gap: 6px;
    font-size: 0.76rem;
    color: var(--text-muted);
  }

  .launch-dock {
    position: relative;
    margin-top: auto;
    padding: 14px 18px;
    background: var(--bg-surface);
    border-color: var(--border-strong);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 18px;
    overflow: hidden;
    flex-shrink: 0;
  }

  .progress-track {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    height: 3px;
    background: hsla(150, 10%, 50%, 0.15);
  }

  .progress-fill {
    height: 100%;
    background: var(--accent-primary);
    transition: width 220ms ease;
  }

  .dock-selectors {
    display: flex;
    gap: 10px;
  }

  .dock-field {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 148px;
  }

  .dock-field label {
    font-size: 0.7rem;
    font-weight: 600;
    color: var(--text-muted);
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }

  .dock-status {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .ready-title,
  .stage-text {
    font-size: 0.88rem;
    font-weight: 600;
    color: var(--text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .ready-sub,
  .stage-pct {
    font-size: 0.75rem;
    color: var(--text-muted);
  }

  .launch-cta {
    min-width: 164px;
    height: 48px;
    font-size: 0.96rem;
    letter-spacing: 0.03em;
  }

  @media (max-width: 960px) {
    .creator-grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }

    .profile-grid {
      grid-template-columns: 1fr 1fr;
    }

    .dock-status {
      display: none;
    }
  }

  @media (max-width: 680px) {
    .profile-grid {
      grid-template-columns: 1fr;
    }

    .launch-dock {
      flex-direction: column;
      align-items: stretch;
    }

    .dock-selectors {
      width: 100%;
    }

    .dock-field {
      flex: 1;
    }
  }

  .section-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .btn-compact {
    padding: 6px 11px;
    font-size: 0.78rem;
  }

  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip: rect(0, 0, 0, 0);
    white-space: nowrap;
    border: 0;
  }

  .tool-notice {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 10px 14px;
    font-size: 0.82rem;
    color: var(--text-primary);
    border-color: var(--accent-border);
  }

  .dock-quickplay {
    min-width: 175px;
  }
</style>
