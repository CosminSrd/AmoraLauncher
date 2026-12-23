<script lang="ts">
  import type {
    JavaRuntime,
    LauncherSettings,
    LaunchPreview,
    LaunchProgressEvent,
    SystemTelemetry,
    UpdateInfo,
  } from "../types";

  interface Props {
    settings: LauncherSettings;
    telemetry: SystemTelemetry | null;
    javaRuntimes: JavaRuntime[];
    launchPreview: LaunchPreview | null;
    updateInfo: UpdateInfo | null;
    updateProgress: LaunchProgressEvent;
    checkingUpdates: boolean;
    onSaveSettings: (next: LauncherSettings) => void;
    onRescanJava: () => void;
    onCheckUpdates: () => void;
    onInstallUpdate: () => void;
  }

  let {
    settings,
    telemetry,
    javaRuntimes,
    launchPreview,
    updateInfo,
    updateProgress,
    checkingUpdates,
    onSaveSettings,
    onRescanJava,
    onCheckUpdates,
    onInstallUpdate,
  }: Props = $props();

  let maxSliderRam = $derived(
    telemetry ? Math.min(Math.max(4096, telemetry.totalRamMb - 2048), 24576) : 16384,
  );

  let draftRamMb = $state(4096);
  $effect(() => {
    draftRamMb = settings.allocatedRamMb;
  });

  function updateField<K extends keyof LauncherSettings>(
    key: K,
    value: LauncherSettings[K],
  ) {
    onSaveSettings({
      ...settings,
      [key]: value,
    });
  }

  function formatGb(mb: number): string {
    return `${(mb / 1024).toFixed(1)} GB`;
  }
</script>

<section class="settings-screen">
  <header>
    <h1>Java y Recursos</h1>
    <p class="view-sub">
      Ajustes esenciales y sin relleno: asigna la memoria justa y deja que el motor elija los mejores flags de recolector de basura.
    </p>
  </header>

  <div class="settings-stack">
    <!-- RAM Allocation Card -->
    <article class="panel surface-card">
      <div class="panel-top">
        <div>
          <h2>Memoria RAM para Minecraft</h2>
          <p class="panel-hint">
            Asignar demasiada RAM provoca tirones de Garbage Collector. Recomendado para tu equipo:
            <strong class="mono">{formatGb(telemetry?.recommendedRamMb ?? 4096)}</strong>.
          </p>
        </div>
        <div class="ram-readout mono">
          {draftRamMb} MB <span>({formatGb(draftRamMb)})</span>
        </div>
      </div>

      <input
        id="ram-allocation-slider"
        type="range"
        class="ram-slider"
        min="1024"
        max={maxSliderRam}
        step="512"
        value={draftRamMb}
        oninput={(e) =>
          (draftRamMb = Number((e.currentTarget as HTMLInputElement).value))}
        onchange={(e) =>
          updateField("allocatedRamMb", Number((e.currentTarget as HTMLInputElement).value))}
      />

      <div class="ram-scale mono">
        <span>1.0 GB (Mínimo)</span>
        <button
          id="btn-apply-recommended-ram"
          type="button"
          class="sweetspot-btn"
          onclick={() => {
            const rec = telemetry?.recommendedRamMb ?? 4096;
            draftRamMb = rec;
            updateField("allocatedRamMb", rec);
          }}
        >
          Aplicar óptimo ({formatGb(telemetry?.recommendedRamMb ?? 4096)})
        </button>
        <span>{formatGb(maxSliderRam)} (Máx seguro)</span>
      </div>
    </article>

    <!-- JVM GC Optimizer -->
    <article class="panel surface-card">
      <div class="panel-top">
        <div>
          <h2>Motor de Optimización JVM</h2>
          <p class="panel-hint">
            Configura automáticamente los argumentos de memoria según tu versión de Java.
          </p>
        </div>
      </div>

      <div class="preset-grid">
        <button
          id="btn-jvm-auto"
          type="button"
          class="preset-option"
          class:selected={settings.jvmPreset === "auto_optimized"}
          onclick={() => updateField("jvmPreset", "auto_optimized")}
        >
          <strong>Auto Inteligente</strong>
          <span>ZGC en Java 21+ Turbo y Aikar G1GC en Java 8/17</span>
        </button>

        <button
          id="btn-jvm-zgc"
          type="button"
          class="preset-option"
          class:selected={settings.jvmPreset === "zgc"}
          onclick={() => updateField("jvmPreset", "zgc")}
        >
          <strong>Generational ZGC</strong>
          <span>Pausas menores a 1ms para Java 21+ / 25 con 4GB+ RAM</span>
        </button>

        <button
          id="btn-jvm-aikar"
          type="button"
          class="preset-option"
          class:selected={settings.jvmPreset === "aikar_g1gc"}
          onclick={() => updateField("jvmPreset", "aikar_g1gc")}
        >
          <strong>Aikar G1GC</strong>
          <span>Clásico y estable para todas las versiones y modpacks</span>
        </button>

        <button
          id="btn-jvm-lowram"
          type="button"
          class="preset-option"
          class:selected={settings.jvmPreset === "low_ram"}
          onclick={() => updateField("jvmPreset", "low_ram")}
        >
          <strong>Modo Low-RAM</strong>
          <span>Deduplicación de strings y heap compacto para PCs modestos</span>
        </button>
      </div>

      <div class="custom-args-row">
        <label class="field-label" for="custom-jvm-args-input">
          Argumentos JVM adicionales (opcional)
        </label>
        <input
          id="custom-jvm-args-input"
          type="text"
          class="input-field mono"
          placeholder="-Dsun.rmi.dgc.server.gcInterval=2147483646"
          value={settings.customJvmArgs}
          onchange={(e) =>
            updateField("customJvmArgs", (e.currentTarget as HTMLInputElement).value)}
        />
      </div>

      {#if launchPreview}
        <div class="flags-preview">
          <span class="flags-title">Flags activos generados:</span>
          <code class="mono">{launchPreview.jvmArgs.join(" ")}</code>
        </div>
      {/if}
    </article>

    <!-- Java Runtime & Minimalism -->
    <article class="panel surface-card">
      <div class="panel-top">
        <div>
          <h2>Runtimes de Java y Ligereza</h2>
          <p class="panel-hint">
            Amora detecta instalaciones locales de OpenJDK, Temurin o GraalVM sin duplicar descargas innecesarias.
          </p>
        </div>
        <button id="btn-rescan-java" type="button" class="btn-secondary" onclick={onRescanJava}>
          Reescanear Java
        </button>
      </div>

      <div class="java-list">
        <button
          id="btn-java-auto"
          type="button"
          class="java-row"
          class:selected={!settings.selectedJavaPath}
          onclick={() => updateField("selectedJavaPath", null)}
        >
          <div>
            <strong>Selección automática por versión</strong>
            <span class="java-path">Elige Java 25 (26.x), Java 21 (1.20.5+), Java 17 (1.17–1.20.4) o Java 8 (1.16.5−)</span>
          </div>
          <span class="badge badge-emerald">Recomendado</span>
        </button>

        {#each javaRuntimes as rt (rt.path)}
          <button
            type="button"
            class="java-row"
            class:selected={settings.selectedJavaPath === rt.path}
            onclick={() => updateField("selectedJavaPath", rt.path)}
          >
            <div>
              <strong>{rt.vendor} · Java {rt.major} ({rt.version})</strong>
              <span class="java-path mono">{rt.path}</span>
            </div>
            <span class="badge">{rt.is64bit ? "64-bit" : "32-bit"}</span>
          </button>
        {/each}
      </div>

      <label class="toggle-row" for="toggle-hide-on-launch">
        <div>
          <strong>Ocultar AmoraLauncher al jugar y reabrirlo al salir</strong>
          <span>Suspende la ventana mientras juegas (0% CPU/GPU) y vuelve a mostrar el launcher automáticamente al cerrar Minecraft.</span>
        </div>
        <input
          id="toggle-hide-on-launch"
          type="checkbox"
          checked={settings.hideOnLaunch}
          onchange={(e) =>
            updateField("hideOnLaunch", (e.currentTarget as HTMLInputElement).checked)}
        />
      </label>

      <label class="toggle-row" for="toggle-close-on-launch">
        <div>
          <strong>Cerrar el launcher al iniciar Minecraft</strong>
          <span>Cierra el proceso por completo para liberar toda la memoria RAM posible.</span>
        </div>
        <input
          id="toggle-close-on-launch"
          type="checkbox"
          checked={settings.closeOnLaunch}
          onchange={(e) =>
            updateField("closeOnLaunch", (e.currentTarget as HTMLInputElement).checked)}
        />
      </label>

      <label class="toggle-row" for="toggle-show-snapshots">
        <div>
          <strong>Mostrar snapshots y versiones experimentales</strong>
          <span>Incluye las últimas snapshots de Mojang en el selector de versiones.</span>
        </div>
        <input
          id="toggle-show-snapshots"
          type="checkbox"
          checked={settings.showSnapshots}
          onchange={(e) =>
            updateField("showSnapshots", (e.currentTarget as HTMLInputElement).checked)}
        />
      </label>

      <div class="toggle-row">
        <div>
          <strong>Descargas paralelas ({settings.concurrentDownloads})</strong>
          <span>Número máximo de archivos descargados simultáneamente (2–24).</span>
        </div>
        <input
          id="input-concurrent-downloads"
          type="range"
          min="2"
          max="24"
          step="2"
          style="width:140px;"
          value={settings.concurrentDownloads}
          onchange={(e) =>
            updateField("concurrentDownloads", Number((e.currentTarget as HTMLInputElement).value))}
        />
      </div>
    </article>

    <!-- Auto-Updater Section -->
    <article class="panel surface-card">
      <div class="panel-top">
        <div>
          <h2>Actualizador Automático</h2>
          <p class="panel-hint">
            Versión instalada: <strong class="mono">v{updateInfo?.currentVersion ?? "0.2.0"}</strong>
            {#if updateInfo?.updateAvailable}
              · <span class="badge badge-emerald">v{updateInfo.latestVersion} disponible</span>
            {:else if updateInfo}
              · <span class="badge">Estás al día</span>
            {/if}
          </p>
        </div>

        <div class="updater-btns">
          <button
            id="btn-check-updates"
            type="button"
            class="btn-secondary"
            disabled={checkingUpdates || updateProgress.active}
            onclick={onCheckUpdates}
          >
            {checkingUpdates ? "Comprobando..." : "Buscar actualizaciones"}
          </button>

          {#if updateInfo?.releaseUrl}
            <a
              class="btn-secondary"
              style="display:inline-flex;align-items:center;text-decoration:none;"
              href={updateInfo.releaseUrl}
              target="_blank"
              rel="noreferrer"
            >
              Ver en GitHub
            </a>
          {/if}

          {#if updateInfo?.updateAvailable}
            <button
              id="btn-settings-install-update"
              type="button"
              class="btn-primary btn-compact-upd"
              disabled={updateProgress.active}
              onclick={onInstallUpdate}
            >
              {updateProgress.active
                ? `${updateProgress.percent}%`
                : `Actualizar a v${updateInfo.latestVersion}`}
            </button>
          {/if}
        </div>
      </div>

      {#if updateInfo?.updateAvailable && updateInfo.releaseNotes}
        <div class="flags-preview">
          <span class="flags-title">Notas de v{updateInfo.latestVersion}:</span>
          <code style="white-space:pre-wrap;font-family:var(--font-sans);">{updateInfo.releaseNotes.slice(0, 600)}</code>
        </div>
      {/if}

      {#if updateProgress.active}
        <div class="flags-preview">
          <span class="flags-title">{updateProgress.stage} ({updateProgress.percent}%)</span>
          <div style="height:6px;border-radius:999px;background:var(--bg-elevated);overflow:hidden;margin-top:6px;">
            <div style="height:100%;width:{updateProgress.percent}%;background:var(--accent-primary);"></div>
          </div>
        </div>
      {/if}
    </article>
  </div>
</section>

<style>
  .settings-screen {
    height: 100%;
    overflow-y: auto;
    padding: 24px 28px;
    display: flex;
    flex-direction: column;
    gap: 18px;
  }

  h1 {
    font-size: 1.45rem;
    font-weight: 700;
    letter-spacing: -0.025em;
  }

  .view-sub {
    font-size: 0.86rem;
    color: var(--text-secondary);
    margin-top: 3px;
  }

  .settings-stack {
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding-bottom: 20px;
  }

  .panel {
    padding: 18px 20px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .panel-top {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 16px;
  }

  h2 {
    font-size: 1rem;
    font-weight: 700;
  }

  .panel-hint {
    font-size: 0.82rem;
    color: var(--text-secondary);
    margin-top: 2px;
  }

  .ram-readout {
    font-size: 1.15rem;
    font-weight: 700;
    color: hsl(152, 62%, 62%);
    white-space: nowrap;
  }

  .ram-readout span {
    font-size: 0.82rem;
    color: var(--text-muted);
    font-weight: 500;
  }

  .ram-slider {
    width: 100%;
    accent-color: var(--accent-primary);
    height: 6px;
    cursor: pointer;
  }

  .ram-scale {
    display: flex;
    justify-content: space-between;
    align-items: center;
    font-size: 0.75rem;
    color: var(--text-muted);
  }

  .sweetspot-btn {
    color: hsl(152, 62%, 62%);
    font-weight: 600;
    font-size: 0.76rem;
    text-decoration: underline;
    text-underline-offset: 3px;
  }

  .preset-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 10px;
  }

  .preset-option {
    text-align: left;
    padding: 12px 14px;
    border-radius: var(--radius-sm);
    background: var(--bg-canvas);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 4px;
    transition: border-color 140ms ease, background-color 140ms ease;
  }

  .preset-option:hover {
    background: var(--bg-elevated);
  }

  .preset-option.selected {
    background: var(--accent-soft);
    border-color: hsla(152, 56%, 46%, 0.4);
  }

  .preset-option strong {
    font-size: 0.86rem;
  }

  .preset-option span {
    font-size: 0.76rem;
    color: var(--text-secondary);
    line-height: 1.35;
  }

  .custom-args-row {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .field-label {
    font-size: 0.78rem;
    font-weight: 600;
    color: var(--text-secondary);
  }

  .flags-preview {
    padding: 10px 12px;
    border-radius: var(--radius-sm);
    background: var(--bg-canvas);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .flags-title {
    font-size: 0.72rem;
    color: var(--text-muted);
  }

  .flags-preview code {
    font-size: 0.76rem;
    color: var(--text-secondary);
    word-break: break-all;
  }

  .java-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .java-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    padding: 11px 14px;
    border-radius: var(--radius-sm);
    background: var(--bg-canvas);
    border: 1px solid var(--border-subtle);
    text-align: left;
  }

  .java-row.selected {
    background: var(--bg-elevated);
    border-color: hsla(152, 56%, 46%, 0.45);
  }

  .java-row div {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .java-row strong {
    font-size: 0.86rem;
  }

  .java-path {
    font-size: 0.75rem;
    color: var(--text-muted);
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .toggle-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 16px;
    padding-top: 8px;
    border-top: 1px solid var(--border-subtle);
    cursor: pointer;
  }

  .toggle-row div {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .toggle-row strong {
    font-size: 0.88rem;
  }

  .toggle-row span {
    font-size: 0.78rem;
    color: var(--text-secondary);
  }

  .toggle-row input {
    width: 18px;
    height: 18px;
    accent-color: var(--accent-primary);
    cursor: pointer;
  }

  .updater-btns {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .btn-compact-upd {
    height: 36px;
    padding: 0 16px;
    font-size: 0.84rem;
  }

  @media (max-width: 760px) {
    .preset-grid {
      grid-template-columns: 1fr;
    }
  }
</style>
