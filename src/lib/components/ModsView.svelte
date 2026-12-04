<script lang="ts">
  import { openInstanceSubfolder, searchMods, updateInstalledMods } from "../ipc";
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

  type SubView = "installed" | "explore";
  type CategoryChip = { id: string; label: string; query: string };

  let projectType = $state<ModrinthProjectType>("mod");
  let subView = $state<SubView>("installed");
  let activeCategory = $state<string>("all");
  let query = $state("");
  let items = $state<ModrinthMod[]>([]);
  let loading = $state(false);
  let updatingMods = $state(false);
  let updateMsg = $state("");

  const CORE_STACK = [
    "sodium",
    "lithium",
    "ferrite-core",
    "immediatelyfast",
    "entityculling",
  ];

  const CATEGORY_CHIPS: Record<ModrinthProjectType, CategoryChip[]> = {
    mod: [
      { id: "all", label: "Populares", query: "" },
      { id: "fps", label: "FPS / Rendimiento", query: "optimization" },
      { id: "utility", label: "Utilidad / HUD", query: "minimap" },
      { id: "visual", label: "Visual", query: "iris" },
      { id: "world", label: "Mundo y Mobs", query: "biomes" },
    ],
    shader: [
      { id: "all", label: "Populares", query: "" },
      { id: "fast", label: "Ligeros / FPS", query: "fast" },
      { id: "vanilla", label: "Estilo Vanilla", query: "vanilla" },
      { id: "realistic", label: "Realistas", query: "complementary" },
    ],
    resourcepack: [
      { id: "all", label: "Populares", query: "" },
      { id: "pvp", label: "PvP / FPS", query: "pvp" },
      { id: "vanilla", label: "Vanilla+", query: "fresh" },
      { id: "faithful", label: "HD / Faithful", query: "faithful" },
    ],
  };

  let installedSlugs = $derived.by(() => {
    if (projectType === "shader") return profile.installedShaders ?? [];
    if (projectType === "resourcepack") return profile.installedResourcepacks ?? [];
    return profile.installedMods;
  });

  let missingCoreCount = $derived(
    CORE_STACK.filter((slug) => !profile.installedMods.includes(slug)).length,
  );

  async function runSearch(overrideQuery?: string) {
    loading = true;
    try {
      const q = overrideQuery !== undefined ? overrideQuery : query;
      items = await searchMods(q, profile.mcVersion, profile.loader, projectType);
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    void profile.mcVersion;
    void profile.loader;
    void projectType;
    activeCategory = "all";
    runSearch("");
  });

  function selectCategory(chip: CategoryChip) {
    activeCategory = chip.id;
    query = chip.query;
    runSearch(chip.query);
  }

  function isInstalled(slug: string): boolean {
    return installedSlugs.includes(slug);
  }

  function toggleItem(slug: string) {
    if (projectType === "shader") {
      const current = profile.installedShaders ?? [];
      const exists = current.includes(slug);
      const nextShaders = exists
        ? current.filter((s) => s !== slug)
        : [...current, slug];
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

  function openFolder() {
    const folder =
      projectType === "shader"
        ? "shaderpacks"
        : projectType === "resourcepack"
          ? "resourcepacks"
          : "mods";
    void openInstanceSubfolder(profile.id, folder);
  }

  async function handleUpdateMods() {
    updatingMods = true;
    updateMsg = "";
    try {
      const updated = await updateInstalledMods(profile.id);
      updateMsg =
        updated.length > 0
          ? `Actualizados ${updated.length} mods: ${updated.slice(0, 3).join(", ")}${updated.length > 3 ? "..." : ""}`
          : "Todos tus mods ya están en la última versión compatible.";
      setTimeout(() => (updateMsg = ""), 4500);
    } catch (e) {
      updateMsg = e instanceof Error ? e.message : String(e);
    } finally {
      updatingMods = false;
    }
  }

  function formatDownloads(num: number): string {
    if (num >= 1_000_000) return `${(num / 1_000_000).toFixed(1)}M`;
    if (num >= 1_000) return `${(num / 1_000).toFixed(0)}K`;
    return String(num);
  }

  function prettySlug(slug: string): string {
    return slug
      .split("-")
      .map((w) => (w ? w[0].toUpperCase() + w.slice(1) : ""))
      .join(" ");
  }
</script>

<section class="mods-screen">
  <header class="view-header">
    <div class="title-row">
      <div>
        <div class="heading-line">
          <h1>Mods, Shaders y Texturas</h1>
          <span class="instance-pill mono">
            {profile.mcVersion} · {profile.loader.toUpperCase()}
          </span>
        </div>
        <p class="view-sub">
          Gestiona lo que llevas instalado o explora Modrinth sin salir del launcher.
        </p>
      </div>

      <div class="type-switch" role="tablist" aria-label="Tipo de contenido">
        <button
          id="tab-modrinth-mod"
          type="button"
          class="type-btn"
          class:active={projectType === "mod"}
          onclick={() => (projectType = "mod")}
        >
          Mods <span class="count mono">{profile.installedMods.length}</span>
        </button>
        <button
          id="tab-modrinth-shader"
          type="button"
          class="type-btn"
          class:active={projectType === "shader"}
          onclick={() => (projectType = "shader")}
        >
          Shaders <span class="count mono">{(profile.installedShaders ?? []).length}</span>
        </button>
        <button
          id="tab-modrinth-rp"
          type="button"
          class="type-btn"
          class:active={projectType === "resourcepack"}
          onclick={() => (projectType = "resourcepack")}
        >
          Texturas <span class="count mono">{(profile.installedResourcepacks ?? []).length}</span>
        </button>
      </div>
    </div>

    <div class="subnav-row">
      <div class="subtabs" role="tablist">
        <button
          type="button"
          class="subtab"
          class:active={subView === "installed"}
          onclick={() => (subView = "installed")}
        >
          Instalados ({installedSlugs.length})
        </button>
        <button
          type="button"
          class="subtab"
          class:active={subView === "explore"}
          onclick={() => (subView = "explore")}
        >
          Explorar Modrinth
        </button>
      </div>

      <div class="quick-actions">
        {#if projectType === "mod" && profile.installedMods.length > 0}
          <button
            type="button"
            class="btn-secondary compact-btn"
            disabled={updatingMods}
            onclick={handleUpdateMods}
          >
            {updatingMods ? "Comprobando..." : "Actualizar Mods"}
          </button>
        {/if}
        {#if projectType === "mod" && missingCoreCount > 0}
          <button
            id="btn-apply-perf-pack"
            type="button"
            class="btn-emerald-soft"
            onclick={applyOptimizationPack}
          >
            + Pack FPS ({missingCoreCount})
          </button>
        {/if}
        <button type="button" class="btn-secondary compact-btn" onclick={openFolder}>
          Abrir carpeta
        </button>
      </div>
    </div>
    {#if updateMsg}
      <div class="info-strip surface-card">{updateMsg}</div>
    {/if}
  </header>

  {#if subView === "installed"}
    <div class="installed-area">
      {#if projectType === "shader"}
        <div class="info-strip surface-card">
          <span class="badge badge-amber">Auto-Iris</span>
          <span>Al añadir un shader en Fabric o NeoForge, Amora activa Iris Shaders automáticamente.</span>
        </div>
      {/if}

      {#if installedSlugs.length === 0}
        <div class="empty-card surface-card">
          <strong>
            No tienes {projectType === "shader" ? "shaders" : projectType === "resourcepack" ? "resource packs" : "mods"} activos en esta instancia
          </strong>
          <p class="view-sub">
            Explora el catálogo de Modrinth o activa el Pack FPS Base en 1 clic.
          </p>
          <div class="empty-actions">
            <button type="button" class="btn-primary" onclick={() => (subView = "explore")}>
              Explorar Modrinth
            </button>
            {#if projectType === "mod"}
              <button type="button" class="btn-secondary" onclick={applyOptimizationPack}>
                Activar Pack FPS Base
              </button>
            {/if}
          </div>
        </div>
      {:else}
        <div class="installed-grid">
          {#each installedSlugs as slug (slug)}
            {@const matched = items.find((m) => m.slug === slug)}
            <article class="installed-card surface-card">
              <div class="mod-icon-wrap">
                {#if matched?.iconUrl}
                  <img src={matched.iconUrl} alt={matched.title} class="mod-icon" />
                {:else}
                  <div class="mod-fallback mono">{slug.slice(0, 2).toUpperCase()}</div>
                {/if}
              </div>

              <div class="installed-meta">
                <div class="mod-title-line">
                  <h3>{matched?.title ?? prettySlug(slug)}</h3>
                  {#if CORE_STACK.includes(slug)}
                    <span class="badge badge-emerald">FPS</span>
                  {/if}
                </div>
                <span class="slug-sub mono">{slug}</span>
              </div>

              <button
                type="button"
                class="btn-remove"
                onclick={() => toggleItem(slug)}
              >
                Quitar
              </button>
            </article>
          {/each}
        </div>
      {/if}
    </div>
  {:else}
    <div class="explore-toolbar">
      <form
        class="search-bar"
        onsubmit={(e) => {
          e.preventDefault();
          activeCategory = "custom";
          runSearch();
        }}
      >
        <input
          id="modrinth-search-input"
          class="input-field"
          type="search"
          placeholder={projectType === "shader"
            ? "Buscar shaders (Complementary, BSL, MakeUp, Solas)..."
            : projectType === "resourcepack"
              ? "Buscar texturas (Fresh Animations, Faithful, Bare Bones)..."
              : "Buscar mods en Modrinth (Sodium, Iris, Zoomify, JEI...)"}
          bind:value={query}
        />
        <button id="btn-modrinth-search" type="submit" class="btn-secondary" disabled={loading}>
          {loading ? "Buscando..." : "Buscar"}
        </button>
      </form>

      <div class="chips-row">
        {#each CATEGORY_CHIPS[projectType] as chip (chip.id)}
          <button
            type="button"
            class="cat-chip"
            class:active={activeCategory === chip.id}
            onclick={() => selectCategory(chip)}
          >
            {chip.label}
          </button>
        {/each}
      </div>
    </div>

    <div class="mods-list">
      {#each items as mod (mod.projectId)}
        {@const installed = isInstalled(mod.slug)}
        <article class="mod-row surface-card" class:row-active={installed}>
          <div class="mod-icon-wrap">
            {#if mod.iconUrl}
              <img src={mod.iconUrl} alt={mod.title} class="mod-icon" loading="lazy" />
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
            <span class="downloads mono">{formatDownloads(mod.downloads)}</span>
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
    </div>
  {/if}
</section>

<style>
  .mods-screen {
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 24px 28px;
    overflow: hidden;
  }

  .view-header {
    display: flex;
    flex-direction: column;
    gap: 12px;
    flex-shrink: 0;
  }

  .title-row {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 14px;
    flex-wrap: wrap;
  }

  .heading-line {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }

  .title-row h1 {
    font-size: 1.38rem;
    font-weight: 800;
    letter-spacing: -0.02em;
  }

  .instance-pill {
    font-size: 0.72rem;
    padding: 3px 9px;
    border-radius: 999px;
    background: var(--accent-emerald-soft);
    color: var(--accent-emerald);
    border: 1px solid hsla(152, 68%, 45%, 0.28);
  }

  .view-sub {
    color: var(--text-secondary);
    font-size: 0.84rem;
    margin-top: 2px;
  }

  .type-switch {
    display: flex;
    gap: 4px;
    padding: 4px;
    background: var(--bg-surface);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
  }

  .type-btn {
    height: 32px;
    padding: 0 12px;
    border-radius: 6px;
    font-size: 0.8rem;
    font-weight: 600;
    color: var(--text-secondary);
    display: inline-flex;
    align-items: center;
    gap: 6px;
    transition: background-color 140ms ease, color 140ms ease;
  }

  .type-btn:hover {
    color: var(--text-primary);
  }

  .type-btn.active {
    background: var(--bg-elevated);
    color: var(--text-primary);
    box-shadow: var(--bevel-top);
  }

  .count {
    font-size: 0.72rem;
    opacity: 0.78;
  }

  .subnav-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
    border-bottom: 1px solid var(--border-subtle);
    padding-bottom: 10px;
  }

  .subtabs {
    display: flex;
    gap: 8px;
  }

  .subtab {
    padding: 7px 14px;
    border-radius: 8px;
    font-size: 0.84rem;
    font-weight: 600;
    color: var(--text-secondary);
    background: transparent;
    border: 1px solid transparent;
    transition: background-color 140ms ease, color 140ms ease, border-color 140ms ease;
  }

  .subtab:hover {
    color: var(--text-primary);
    background: rgba(255, 255, 255, 0.03);
  }

  .subtab.active {
    background: var(--accent-emerald-soft);
    color: hsl(152, 70%, 62%);
    border-color: hsla(152, 68%, 45%, 0.3);
  }

  .quick-actions {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .btn-emerald-soft {
    height: 32px;
    padding: 0 12px;
    border-radius: var(--radius-sm);
    background: var(--accent-emerald-soft);
    border: 1px solid hsla(152, 68%, 45%, 0.35);
    color: hsl(152, 70%, 65%);
    font-size: 0.78rem;
    font-weight: 600;
  }

  .btn-emerald-soft:hover {
    background: hsla(152, 68%, 45%, 0.24);
  }

  .compact-btn {
    height: 32px;
    font-size: 0.78rem;
    padding: 0 12px;
  }

  .installed-area {
    flex: 1;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding-right: 4px;
  }

  .info-strip {
    padding: 10px 14px;
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 0.82rem;
    color: var(--text-secondary);
  }

  .empty-card {
    padding: 36px 24px;
    text-align: center;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
  }

  .empty-actions {
    display: flex;
    gap: 10px;
    margin-top: 6px;
  }

  .installed-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(290px, 1fr));
    gap: 10px;
  }

  .installed-card {
    padding: 12px 14px;
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .installed-meta {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .slug-sub {
    font-size: 0.73rem;
    color: var(--text-muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .btn-remove {
    height: 30px;
    padding: 0 11px;
    border-radius: 7px;
    font-size: 0.76rem;
    font-weight: 600;
    color: #fca5a5;
    background: rgba(239, 68, 68, 0.1);
    border: 1px solid rgba(239, 68, 68, 0.25);
  }

  .btn-remove:hover {
    background: rgba(239, 68, 68, 0.2);
  }

  .explore-toolbar {
    display: flex;
    flex-direction: column;
    gap: 10px;
    flex-shrink: 0;
  }

  .search-bar {
    display: flex;
    gap: 10px;
  }

  .search-bar .input-field {
    flex: 1;
  }

  .chips-row {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }

  .cat-chip {
    padding: 5px 12px;
    border-radius: 999px;
    font-size: 0.76rem;
    font-weight: 600;
    color: var(--text-secondary);
    background: var(--bg-surface);
    border: 1px solid var(--border-subtle);
    transition: all 140ms ease;
  }

  .cat-chip:hover {
    color: var(--text-primary);
    border-color: var(--border-strong);
  }

  .cat-chip.active {
    background: var(--accent-emerald-soft);
    color: hsl(152, 70%, 65%);
    border-color: hsla(152, 68%, 45%, 0.35);
  }

  .mods-list {
    flex: 1;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding-right: 4px;
  }

  .mod-row {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 12px 15px;
    transition: border-color 140ms ease;
  }

  .mod-row.row-active {
    border-color: hsla(152, 68%, 45%, 0.35);
  }

  .mod-icon-wrap {
    width: 42px;
    height: 42px;
    flex-shrink: 0;
  }

  .mod-icon,
  .mod-fallback {
    width: 42px;
    height: 42px;
    border-radius: 9px;
    object-fit: cover;
    border: 1px solid var(--border-subtle);
  }

  .mod-fallback {
    display: grid;
    place-items: center;
    background: var(--bg-elevated);
    font-size: 0.8rem;
    font-weight: 700;
    color: var(--text-secondary);
  }

  .mod-main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .mod-title-line {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .mod-title-line h3 {
    font-size: 0.92rem;
    font-weight: 700;
  }

  .mod-author {
    font-size: 0.76rem;
    color: var(--text-muted);
  }

  .mod-desc {
    font-size: 0.8rem;
    color: var(--text-secondary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .mod-actions {
    display: flex;
    align-items: center;
    gap: 12px;
    flex-shrink: 0;
  }

  .downloads {
    font-size: 0.74rem;
    color: var(--text-muted);
  }

  .btn-installed {
    height: 32px;
    padding: 0 12px;
    border-radius: var(--radius-sm);
    background: var(--accent-emerald-soft);
    border: 1px solid hsla(152, 68%, 45%, 0.35);
    color: hsl(152, 70%, 65%);
    font-size: 0.8rem;
    font-weight: 600;
  }

  .btn-installed:hover {
    background: hsla(0, 72%, 55%, 0.16);
    border-color: hsla(0, 72%, 55%, 0.4);
    color: hsl(0, 82%, 75%);
  }
</style>
