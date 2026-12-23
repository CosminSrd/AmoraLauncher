<script lang="ts">
  import { searchMods } from "../ipc";
  import type {
    LauncherProfile,
    ModrinthMod,
    ModrinthProjectType,
  } from "../types";

  interface Props {
    profile: LauncherProfile;
    onUpdateProfile: (updated: LauncherProfile) => void;
  }

  let { profile, onUpdateProfile }: Props = $props();

  let projectType = $state<ModrinthProjectType>("mod");
  let sortIndex = $state<"downloads" | "relevance" | "updated" | "newest">("downloads");
  let query = $state("");
  let items = $state<ModrinthMod[]>([]);
  let loading = $state(false);
  let loadingMore = $state(false);
  let hasMore = $state(false);
  let offset = $state(0);
  let errorMsg = $state("");
  let onlyInstalled = $state(false);
  let failedIcons = $state<Record<string, boolean>>({});
  let latestRequestId = 0;

  const CORE_STACK = [
    "sodium",
    "lithium",
    "ferrite-core",
    "immediatelyfast",
    "entityculling",
  ];

  async function runSearch(append = false) {
    const reqId = ++latestRequestId;
    const nextOffset = append ? offset : 0;
    if (append) {
      loadingMore = true;
    } else {
      loading = true;
      errorMsg = "";
    }
    try {
      const results = await searchMods(
        query,
        profile.mcVersion,
        profile.loader,
        projectType,
        sortIndex,
        nextOffset,
      );
      if (reqId === latestRequestId) {
        if (append) {
          const seen = new Set(items.map((m) => m.projectId));
          const fresh = results.filter((m) => !seen.has(m.projectId));
          items = [...items, ...fresh];
        } else {
          items = results;
        }
        offset = nextOffset + results.length;
        hasMore = results.length >= 18;
      }
    } catch (err) {
      if (reqId === latestRequestId) {
        errorMsg = err instanceof Error ? err.message : String(err);
        if (!append) items = [];
        hasMore = false;
      }
    } finally {
      if (reqId === latestRequestId) {
        loading = false;
        loadingMore = false;
      }
    }
  }

  $effect(() => {
    void profile.mcVersion;
    void profile.loader;
    void projectType;
    void sortIndex;
    runSearch(false);
  });

  function isInstalled(slug: string): boolean {
    if (projectType === "shader") {
      return (profile.installedShaders ?? []).includes(slug);
    }
    if (projectType === "resourcepack") {
      return (profile.installedResourcepacks ?? []).includes(slug);
    }
    return profile.installedMods.includes(slug);
  }

  let visibleItems = $derived(
    onlyInstalled ? items.filter((m) => isInstalled(m.slug)) : items,
  );

  function toggleItem(slug: string) {
    if (projectType === "shader") {
      const current = profile.installedShaders ?? [];
      const exists = current.includes(slug);
      const nextShaders = exists
        ? current.filter((s) => s !== slug)
        : [...current, slug];
      // Auto-add Iris Shaders when activating a shader on Fabric/NeoForge if not already present
      const nextMods =
        !exists &&
        profile.loader !== "vanilla" &&
        !profile.installedMods.includes("iris")
          ? [...profile.installedMods, "iris"]
          : profile.installedMods;
      onUpdateProfile({
        ...profile,
        installedShaders: nextShaders,
        installedMods: nextMods,
      });
      return;
    }

    if (projectType === "resourcepack") {
      const current = profile.installedResourcepacks ?? [];
      const exists = current.includes(slug);
      const nextPacks = exists
        ? current.filter((p) => p !== slug)
        : [...current, slug];
      onUpdateProfile({
        ...profile,
        installedResourcepacks: nextPacks,
      });
      return;
    }

    const exists = profile.installedMods.includes(slug);
    const nextMods = exists
      ? profile.installedMods.filter((m) => m !== slug)
      : [...profile.installedMods, slug];

    onUpdateProfile({
      ...profile,
      installedMods: nextMods,
    });
  }

  function applyOptimizationPack() {
    const merged = Array.from(new Set([...profile.installedMods, ...CORE_STACK]));
    onUpdateProfile({
      ...profile,
      loader: profile.loader === "vanilla" ? "fabric" : profile.loader,
      bundlePerfMods: true,
      installedMods: merged,
    });
  }

  function formatDownloads(num: number): string {
    if (num >= 1_000_000) return `${(num / 1_000_000).toFixed(1)}M`;
    if (num >= 1_000) return `${(num / 1_000).toFixed(0)}K`;
    return String(num);
  }
</script>

<section class="mods-screen">
  <header class="view-header">
    <div class="title-row">
      <div>
        <h1>Mods, Shaders y Texturas</h1>
        <p class="view-sub">
          Conectado en directo a <strong>Modrinth API v2</strong> para
          <span class="mono">{profile.mcVersion}</span> ({profile.loader.toUpperCase()}).
        </p>
      </div>

      <div class="type-switch" role="tablist">
        <button
          id="tab-modrinth-mod"
          type="button"
          role="tab"
          aria-selected={projectType === "mod"}
          class="type-btn"
          class:active={projectType === "mod"}
          onclick={() => (projectType = "mod")}
        >
          Mods ({profile.installedMods.length})
        </button>
        <button
          id="tab-modrinth-shader"
          type="button"
          role="tab"
          aria-selected={projectType === "shader"}
          class="type-btn"
          class:active={projectType === "shader"}
          onclick={() => (projectType = "shader")}
        >
          Shaders ({(profile.installedShaders ?? []).length})
        </button>
        <button
          id="tab-modrinth-rp"
          type="button"
          role="tab"
          aria-selected={projectType === "resourcepack"}
          class="type-btn"
          class:active={projectType === "resourcepack"}
          onclick={() => (projectType = "resourcepack")}
        >
          Texturas ({(profile.installedResourcepacks ?? []).length})
        </button>
      </div>
    </div>

    {#if projectType === "mod"}
      <div class="pack-banner surface-card">
        <div class="pack-info">
          <span class="badge badge-emerald">1-Click FPS Boost</span>
          <strong>Pack Base Ultraligero</strong>
          <span class="pack-desc">
            {profile.loader === "vanilla"
              ? "Este perfil es Vanilla. Al activar el pack se cambiará a Fabric automáticamente."
              : "Sodium + Lithium + FerriteCore + EntityCulling + ImmediatelyFast"}
          </span>
        </div>
        <button id="btn-apply-perf-pack" type="button" class="btn-secondary" onclick={applyOptimizationPack}>
          Activar todo ({CORE_STACK.length})
        </button>
      </div>
    {:else if projectType === "shader"}
      <div class="pack-banner surface-card">
        <div class="pack-info">
          <span class="badge badge-amber">Auto-Iris</span>
          <strong>Shaders en shaderpacks/</strong>
          <span class="pack-desc">Al activar un shader en Fabric o NeoForge, Amora añade Iris Shaders automáticamente.</span>
        </div>
      </div>
    {/if}
  </header>

  <form
    class="search-bar"
    onsubmit={(e) => {
      e.preventDefault();
      runSearch();
    }}
  >
    <input
      id="modrinth-search-input"
      class="input-field"
      type="search"
      placeholder={projectType === "shader"
        ? "Buscar shaders en Modrinth (ej. Complementary, BSL, MakeUp, Solas)..."
        : projectType === "resourcepack"
          ? "Buscar resource packs en Modrinth (ej. Fresh Animations, Faithful)..."
          : "Buscar mods ligeros en Modrinth (ej. Sodium, Iris, Zoomify, FerriteCore)..."}
      bind:value={query}
    />
    <select
      id="modrinth-sort-select"
      class="select-field"
      style="width:auto;min-width:140px;"
      aria-label="Ordenar resultados"
      bind:value={sortIndex}
    >
      <option value="downloads">Más descargados</option>
      <option value="relevance">Relevancia</option>
      <option value="updated">Actualizados</option>
      <option value="newest">Más recientes</option>
    </select>
    <button
      id="btn-filter-installed"
      type="button"
      class="btn-secondary"
      class:active-filter={onlyInstalled}
      aria-pressed={onlyInstalled}
      onclick={() => (onlyInstalled = !onlyInstalled)}
    >
      {onlyInstalled ? "✓ Solo activos" : "Solo activos"}
    </button>
    <button id="btn-modrinth-search" type="submit" class="btn-secondary" disabled={loading}>
      {loading ? "Buscando..." : "Buscar"}
    </button>
  </form>

  <div class="mods-list">
    {#if errorMsg}
      <div class="surface-card" style="padding:18px;color:hsl(4,85%,72%);font-size:0.86rem;">
        No se pudo consultar Modrinth: {errorMsg}
      </div>
    {:else if loading && visibleItems.length === 0}
      <div class="surface-card" style="padding:22px;color:var(--text-muted);font-size:0.86rem;">
        Cargando catálogo de Modrinth...
      </div>
    {:else if visibleItems.length === 0}
      <div class="surface-card" style="padding:22px;color:var(--text-muted);font-size:0.86rem;">
        {onlyInstalled
          ? "No hay elementos activos que coincidan con esta búsqueda."
          : "No se encontraron resultados para esta búsqueda o versión."}
      </div>
    {:else}
      {#each visibleItems as mod (mod.projectId)}
        {@const installed = isInstalled(mod.slug)}
        <article class="mod-row surface-card">
          <div class="mod-icon-wrap">
            {#if mod.iconUrl && !failedIcons[mod.projectId]}
              <img
                src={mod.iconUrl}
                alt={mod.title}
                class="mod-icon"
                loading="lazy"
                onerror={() => (failedIcons = { ...failedIcons, [mod.projectId]: true })}
              />
            {:else}
              <div class="mod-fallback mono">{mod.title.slice(0, 2).toUpperCase()}</div>
            {/if}
          </div>

          <div class="mod-main">
            <div class="mod-title-line">
              <h3>{mod.title}</h3>
              <span class="mod-author">por {mod.author}</span>
              {#if mod.recommendedCore}
                <span class="badge badge-emerald">Esencial FPS</span>
              {/if}
            </div>
            <p class="mod-desc">{mod.description}</p>
          </div>

          <div class="mod-actions">
            <span class="downloads mono">{formatDownloads(mod.downloads)} descargas</span>
            <button
              id="btn-toggle-mod-{mod.slug}"
              type="button"
              class={installed ? "btn-installed" : "btn-secondary"}
              onclick={() => toggleItem(mod.slug)}
            >
              {installed ? "✓ Activo" : "+ Añadir"}
            </button>
          </div>
        </article>
      {/each}

      {#if hasMore && !onlyInstalled}
        <div style="display:flex;justify-content:center;padding:6px 0;">
          <button
            id="btn-modrinth-load-more"
            type="button"
            class="btn-secondary"
            disabled={loadingMore}
            onclick={() => void runSearch(true)}
          >
            {loadingMore ? "Cargando..." : "Cargar más resultados"}
          </button>
        </div>
      {/if}
    {/if}
  </div>
</section>

<style>
  .mods-screen {
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: 16px;
    padding: 24px 28px;
    overflow-y: auto;
  }

  .view-header {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .title-row {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 16px;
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
    transition: background-color 140ms ease, color 140ms ease;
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

  .pack-banner {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 14px 18px;
    background: var(--bg-surface);
  }

  .pack-info {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
  }

  .pack-desc {
    font-size: 0.82rem;
    color: var(--text-secondary);
  }

  .search-bar {
    display: flex;
    gap: 10px;
  }

  .mods-list {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding-bottom: 16px;
  }

  .mod-row {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 13px 16px;
    transition: border-color 140ms ease, background-color 140ms ease;
  }

  .mod-row:hover {
    border-color: var(--border-strong);
    background: var(--bg-elevated);
  }

  .mod-icon-wrap {
    width: 44px;
    height: 44px;
    flex-shrink: 0;
  }

  .mod-icon,
  .mod-fallback {
    width: 44px;
    height: 44px;
    border-radius: 10px;
    object-fit: cover;
    background: var(--bg-canvas);
    border: 1px solid var(--border-subtle);
  }

  .mod-fallback {
    display: grid;
    place-items: center;
    font-weight: 700;
    font-size: 0.82rem;
    color: var(--accent-primary);
  }

  .mod-main {
    flex: 1;
    min-width: 0;
  }

  .mod-title-line {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  h3 {
    font-size: 0.95rem;
    font-weight: 700;
  }

  .mod-author {
    font-size: 0.76rem;
    color: var(--text-muted);
  }

  .mod-desc {
    font-size: 0.82rem;
    color: var(--text-secondary);
    margin-top: 3px;
    display: -webkit-box;
    line-clamp: 2;
    -webkit-line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .mod-actions {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 6px;
    flex-shrink: 0;
  }

  .downloads {
    font-size: 0.73rem;
    color: var(--text-muted);
  }

  .btn-installed {
    height: 34px;
    padding: 0 14px;
    border-radius: var(--radius-sm);
    background: var(--accent-soft);
    border: 1px solid hsla(152, 56%, 46%, 0.35);
    color: hsl(152, 65%, 66%);
    font-weight: 600;
    font-size: 0.83rem;
  }

  @media (max-width: 720px) {
    .pack-banner,
    .mod-row {
      flex-direction: column;
      align-items: flex-start;
    }

    .mod-actions {
      width: 100%;
      flex-direction: row;
      justify-content: space-between;
      align-items: center;
    }
  }
</style>
