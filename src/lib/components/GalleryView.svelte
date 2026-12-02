<script lang="ts">
  import {
    backupInstanceWorld,
    listInstanceScreenshots,
    listInstanceWorlds,
    openInstanceSubfolder,
  } from "../ipc";
  import type {
    LauncherProfile,
    ScreenshotEntry,
    WorldEntry,
  } from "../types";

  interface Props {
    profile: LauncherProfile;
  }

  let { profile }: Props = $props();

  let section = $state<"worlds" | "screenshots">("worlds");
  let worlds = $state<WorldEntry[]>([]);
  let screenshots = $state<ScreenshotEntry[]>([]);
  let shotLimit = $state(12);
  let loading = $state(false);
  let backingUpWorld = $state<string | null>(null);
  let toast = $state("");
  let lightbox = $state<ScreenshotEntry | null>(null);
  let copiedFile = $state<string | null>(null);

  async function refreshAll() {
    loading = true;
    try {
      const [w, s] = await Promise.all([
        listInstanceWorlds(profile.id),
        listInstanceScreenshots(profile.id, shotLimit),
      ]);
      worlds = w;
      screenshots = s;
    } finally {
      loading = false;
    }
  }

  async function loadMoreShots() {
    shotLimit += 12;
    screenshots = await listInstanceScreenshots(profile.id, shotLimit);
  }

  $effect(() => {
    void profile.id;
    shotLimit = 12;
    refreshAll();
  });

  async function handleBackupWorld(worldName: string) {
    backingUpWorld = worldName;
    toast = "";
    try {
      const res = await backupInstanceWorld(profile.id, worldName);
      toast = `Backup creado: ${res.fileName} (${res.sizeMb} MB)`;
      worlds = await listInstanceWorlds(profile.id);
    } catch (err) {
      toast = err instanceof Error ? err.message : String(err);
    } finally {
      backingUpWorld = null;
    }
  }

  async function copyScreenshot(shot: ScreenshotEntry) {
    try {
      const res = await fetch(shot.dataUrl);
      const blob = await res.blob();
      await navigator.clipboard.write([new ClipboardItem({ [blob.type]: blob })]);
      copiedFile = shot.fileName;
      setTimeout(() => {
        if (copiedFile === shot.fileName) copiedFile = null;
      }, 1800);
    } catch {
      toast = "No se pudo copiar la imagen al portapapeles.";
    }
  }
</script>

<section class="gallery-screen">
  <header class="view-header">
    <div class="title-row">
      <div>
        <h1>Mundos y Screenshots</h1>
        <p class="view-sub">
          Instancia activa: <strong>{profile.name}</strong> (<span class="mono">{profile.mcVersion}</span>)
        </p>
      </div>

      <div class="controls-row">
        <div class="type-switch" role="tablist">
          <button
            id="tab-gallery-worlds"
            type="button"
            class="type-btn"
            class:active={section === "worlds"}
            onclick={() => (section = "worlds")}
          >
            Mundos ({worlds.length})
          </button>
          <button
            id="tab-gallery-shots"
            type="button"
            class="type-btn"
            class:active={section === "screenshots"}
            onclick={() => (section = "screenshots")}
          >
            Screenshots ({screenshots.length})
          </button>
        </div>

        <button
          id="btn-open-media-folder"
          type="button"
          class="btn-secondary"
          onclick={() =>
            openInstanceSubfolder(profile.id, section === "worlds" ? "backups" : "screenshots")}
        >
          {section === "worlds" ? "Abrir carpeta Backups" : "Abrir carpeta Screenshots"}
        </button>
      </div>
    </div>

    {#if toast}
      <div class="toast-banner surface-card">
        <span>{toast}</span>
        <button type="button" class="toast-close" onclick={() => (toast = "")}>✕</button>
      </div>
    {/if}
  </header>

  {#if loading}
    <div class="empty-box surface-card">
      <span class="mono">Escaneando instancia...</span>
    </div>
  {:else if section === "worlds"}
    {#if worlds.length === 0}
      <div class="empty-box surface-card">
        <strong>Todavía no hay mundos guardados en esta instancia</strong>
        <p>Crea un mundo dentro de Minecraft y aparecerá aquí listo para hacer backups en .zip en 1 clic.</p>
        <button
          type="button"
          class="btn-secondary"
          onclick={() => openInstanceSubfolder(profile.id, "saves")}
        >
          Abrir carpeta saves/
        </button>
      </div>
    {:else}
      <div class="worlds-list">
        {#each worlds as world (world.name)}
          <article class="world-row surface-card">
            <div class="world-info">
              <div class="world-title-line">
                <h3>{world.name}</h3>
                <span class="badge mono">{world.sizeMb} MB</span>
                {#if world.backupCount > 0}
                  <span class="badge badge-emerald">{world.backupCount} backups</span>
                {/if}
              </div>
              <span class="world-meta">Última modificación: {world.lastModified}</span>
            </div>

            <button
              id="btn-backup-{world.name}"
              type="button"
              class="btn-primary btn-backup"
              disabled={backingUpWorld === world.name}
              onclick={() => handleBackupWorld(world.name)}
            >
              {backingUpWorld === world.name ? "Comprimiendo..." : "Backup .zip"}
            </button>
          </article>
        {/each}
      </div>
    {/if}
  {:else if screenshots.length === 0}
    <div class="empty-box surface-card">
      <strong>Sin capturas de pantalla todavía</strong>
      <p>Pulsa <kbd class="mono">F2</kbd> dentro de Minecraft para guardar capturas y verlas aquí al instante.</p>
    </div>
  {:else}
    <div class="shots-grid">
      {#each screenshots as shot (shot.fileName)}
        <article class="shot-card surface-card">
          <button
            type="button"
            class="shot-thumb-btn"
            onclick={() => (lightbox = shot)}
            title="Ampliar captura"
          >
            <img src={shot.dataUrl} alt={shot.fileName} class="shot-thumb" loading="lazy" />
          </button>
          <div class="shot-foot">
            <div class="shot-meta">
              <span class="shot-name mono">{shot.fileName}</span>
              <span class="shot-date">{shot.takenAt} · {shot.sizeKb} KB</span>
            </div>
            <button
              type="button"
              class="btn-secondary btn-copy-shot"
              onclick={() => copyScreenshot(shot)}
            >
              {copiedFile === shot.fileName ? "✓ Copiada" : "Copiar"}
            </button>
          </div>
        </article>
      {/each}
    </div>
    {#if screenshots.length === shotLimit && shotLimit < 48}
      <div class="load-more-wrap">
        <button type="button" class="btn-secondary" onclick={loadMoreShots}>
          Cargar más capturas
        </button>
      </div>
    {/if}
  {/if}

  {#if lightbox}
    <div
      class="lightbox-backdrop"
      role="presentation"
      onclick={(e) => {
        if (e.target === e.currentTarget) lightbox = null;
      }}
    >
      <div class="lightbox-card surface-card">
        <img src={lightbox.dataUrl} alt={lightbox.fileName} class="lightbox-img" />
        <div class="lightbox-bar">
          <span class="mono">{lightbox.fileName} ({lightbox.takenAt})</span>
          <div class="lightbox-actions">
            <button
              type="button"
              class="btn-secondary"
              onclick={() => lightbox && copyScreenshot(lightbox)}
            >
              {copiedFile === lightbox.fileName ? "✓ Copiada" : "Copiar al portapapeles"}
            </button>
            <button type="button" class="btn-secondary" onclick={() => (lightbox = null)}>
              Cerrar
            </button>
          </div>
        </div>
      </div>
    </div>
  {/if}
</section>

<style>
  .gallery-screen {
    height: 100%;
    overflow-y: auto;
    padding: 24px 28px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .view-header {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .title-row {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 14px;
    flex-wrap: wrap;
  }

  .controls-row {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }

  .type-switch {
    display: inline-flex;
    gap: 4px;
    padding: 4px;
    border-radius: var(--radius-sm);
    background: var(--bg-surface);
    border: 1px solid var(--border-subtle);
  }

  .type-btn {
    height: 32px;
    padding: 0 12px;
    border-radius: 6px;
    font-size: 0.8rem;
    font-weight: 600;
    color: var(--text-secondary);
  }

  .type-btn.active {
    background: var(--bg-elevated);
    color: var(--text-primary);
    box-shadow: var(--bevel-top);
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

  .toast-banner {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 10px 14px;
    background: var(--accent-soft);
    border-color: hsla(152, 56%, 46%, 0.35);
    color: hsl(152, 65%, 68%);
    font-size: 0.83rem;
  }

  .toast-close {
    color: inherit;
    padding: 2px 6px;
  }

  .empty-box {
    padding: 42px 24px;
    text-align: center;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    color: var(--text-secondary);
  }

  .empty-box strong {
    color: var(--text-primary);
    font-size: 0.96rem;
  }

  .empty-box p {
    font-size: 0.83rem;
    max-width: 440px;
  }

  .worlds-list {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .world-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 16px;
    padding: 14px 18px;
  }

  .world-info {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }

  .world-title-line {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .world-row h3 {
    font-size: 0.98rem;
    font-weight: 700;
  }

  .world-meta {
    font-size: 0.78rem;
    color: var(--text-muted);
  }

  .btn-backup {
    height: 36px;
    padding: 0 16px;
    font-size: 0.84rem;
    flex-shrink: 0;
  }

  .shots-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(240px, 1fr));
    gap: 14px;
    padding-bottom: 18px;
  }

  .shot-card {
    overflow: hidden;
    display: flex;
    flex-direction: column;
  }

  .shot-thumb-btn {
    width: 100%;
    aspect-ratio: 16 / 9;
    overflow: hidden;
    background: var(--bg-canvas);
  }

  .shot-thumb {
    width: 100%;
    height: 100%;
    object-fit: cover;
    transition: transform 200ms ease;
  }

  .shot-thumb-btn:hover .shot-thumb {
    transform: scale(1.03);
  }

  .shot-foot {
    padding: 10px 12px;
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
  }

  .shot-meta {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .shot-name {
    font-size: 0.76rem;
    color: var(--text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .shot-date {
    font-size: 0.7rem;
    color: var(--text-muted);
  }

  .btn-copy-shot {
    height: 30px;
    padding: 0 10px;
    font-size: 0.76rem;
    flex-shrink: 0;
  }

  .load-more-wrap {
    display: flex;
    justify-content: center;
    padding-bottom: 12px;
  }

  .lightbox-backdrop {
    position: fixed;
    inset: 0;
    z-index: 220;
    background: hsla(160, 20%, 3%, 0.84);
    backdrop-filter: blur(8px);
    display: grid;
    place-items: center;
    padding: 24px;
  }

  .lightbox-card {
    max-width: 920px;
    width: 100%;
    overflow: hidden;
    background: var(--bg-surface);
  }

  .lightbox-img {
    width: 100%;
    max-height: 74vh;
    object-fit: contain;
    background: #000;
    display: block;
  }

  .lightbox-bar {
    padding: 12px 16px;
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    font-size: 0.8rem;
  }

  .lightbox-actions {
    display: flex;
    gap: 8px;
  }
</style>
