<script lang="ts">
  import { onMount } from "svelte";
  import {
    clearLocalSkin,
    getLocalSkin,
    importCapeByUrl,
    importSkinByUrl,
    importSkinByUsername,
    saveLocalSkin,
    setLocalSkinModel,
  } from "../ipc";
  import type { Account, LocalSkinSummary } from "../types";

  interface Props {
    account: Account;
  }

  let { account }: Props = $props();

  type SkinTab = "skin" | "capes" | "webs";
  let activeTab = $state<SkinTab>("skin");

  let localSkin = $state<LocalSkinSummary>({
    hasSkin: false,
    hasCape: false,
    skinModel: "classic",
    skinDataUrl: null,
    capeDataUrl: null,
  });

  let searchNick = $state("");
  let previewNick = $state("");
  let capeUrlInput = $state("");
  let busy = $state(false);
  let toast = $state("");
  let errorMsg = $state("");

  const FEATURED_SKINS = [
    { nick: "Notch", tag: "Clásico" },
    { nick: "jeb_", tag: "Mojang" },
    { nick: "Technoblade", tag: "Leyenda" },
    { nick: "Dream", tag: "PvP" },
    { nick: "ElRichMC", tag: "Hispano" },
    { nick: "Vegetta777", tag: "Hispano" },
    { nick: "Grian", tag: "Builder" },
    { nick: "MumboJumbo", tag: "Redstone" },
  ];

  interface PresetCape {
    id: string;
    name: string;
    bg: string;
    border: string;
    accent: string;
    pattern: "diamond" | "creeper" | "stripes" | "crown" | "star" | "wave";
  }

  const PRESET_CAPES: PresetCape[] = [
    { id: "emerald", name: "Esmeralda Amora", bg: "#064e3b", border: "#10b981", accent: "#6ee7b7", pattern: "diamond" },
    { id: "obsidian", name: "Obsidiana y Oro", bg: "#18181b", border: "#f59e0b", accent: "#fde68a", pattern: "crown" },
    { id: "creeper", name: "Creeper Retro", bg: "#14532d", border: "#22c55e", accent: "#052e16", pattern: "creeper" },
    { id: "amethyst", name: "Amatista Nebulosa", bg: "#2e1065", border: "#a855f7", accent: "#e9d5ff", pattern: "star" },
    { id: "nether", name: "Fuego del Nether", bg: "#450a0a", border: "#ef4444", accent: "#fb923c", pattern: "stripes" },
    { id: "frost", name: "Hielo Polar", bg: "#0c4a6e", border: "#38bdf8", accent: "#e0f2fe", pattern: "wave" },
  ];

  const EXTERNAL_SITES = [
    {
      name: "NameMC",
      badge: "Enlace directo",
      desc: "Copia cualquier URL de /skin/... o /cape/... y pégala directamente en AmoraLauncher.",
      url: "https://es.namemc.com/minecraft-skins",
    },
    {
      name: "The Skindex",
      badge: "Catálogo enorme",
      desc: "Millones de skins creadas por la comunidad listas para descargar en PNG.",
      url: "https://www.minecraftskins.com/",
    },
    {
      name: "NovaSkin",
      badge: "Editor 3D",
      desc: "Edita tu propia skin pixel a pixel en 3D y súbela aquí en 1 clic.",
      url: "https://minecraft.novaskin.me/",
    },
    {
      name: "MinecraftCapes",
      badge: "Capas 64×32",
      desc: "Galería de capas comunitarias compatibles con el formato estándar de Minecraft.",
      url: "https://minecraftcapes.net/gallery",
    },
  ];

  onMount(async () => {
    try {
      localSkin = await getLocalSkin();
    } catch {
      // ignore in browser preview
    }
  });

  function showToast(msg: string) {
    toast = msg;
    errorMsg = "";
    setTimeout(() => (toast = ""), 3200);
  }

  function readFileAsDataUrl(file: File): Promise<string> {
    return new Promise((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(String(reader.result ?? ""));
      reader.onerror = () => reject(new Error("No se pudo leer el archivo PNG."));
      reader.readAsDataURL(file);
    });
  }

  async function handleUpload(kind: "skin" | "cape", files: FileList | null) {
    const file = files?.[0];
    if (!file) return;
    busy = true;
    errorMsg = "";
    try {
      const dataUrl = await readFileAsDataUrl(file);
      localSkin = await saveLocalSkin(kind, dataUrl, localSkin.skinModel);
      showToast(kind === "skin" ? "Skin PNG equipada." : "Capa PNG equipada.");
    } catch (e) {
      errorMsg = e instanceof Error ? e.message : String(e);
    } finally {
      busy = false;
    }
  }

  async function handleEquipPlayerSkin(nickOrUrl: string) {
    const clean = nickOrUrl.trim();
    if (!clean) return;
    busy = true;
    errorMsg = "";
    try {
      if (clean.startsWith("https://")) {
        localSkin = await importSkinByUrl(clean);
        showToast("Skin importada desde enlace y equipada.");
      } else {
        localSkin = await importSkinByUsername(clean);
        showToast(`Skin de '${clean}' equipada. ¡Lista para jugar!`);
      }
    } catch (e) {
      errorMsg = e instanceof Error ? e.message : String(e);
    } finally {
      busy = false;
    }
  }

  function handleSearchSubmit(e: SubmitEvent) {
    e.preventDefault();
    const clean = searchNick.trim();
    if (clean.startsWith("https://")) {
      void handleEquipPlayerSkin(clean);
    } else if (clean.length >= 3) {
      previewNick = clean;
    }
  }

  function renderCapeDataUrl(cape: PresetCape): string {
    const canvas = document.createElement("canvas");
    canvas.width = 64;
    canvas.height = 32;
    const ctx = canvas.getContext("2d");
    if (!ctx) return "";

    ctx.fillStyle = cape.bg;
    ctx.fillRect(0, 0, 22, 17);

    ctx.fillStyle = cape.border;
    ctx.fillRect(1, 1, 10, 1);
    ctx.fillRect(1, 16, 10, 1);
    ctx.fillRect(1, 1, 1, 16);
    ctx.fillRect(10, 1, 1, 16);

    ctx.fillStyle = cape.accent;
    if (cape.pattern === "diamond") {
      ctx.fillRect(5, 5, 2, 1);
      ctx.fillRect(4, 6, 4, 1);
      ctx.fillRect(3, 7, 6, 2);
      ctx.fillRect(4, 9, 4, 1);
      ctx.fillRect(5, 10, 2, 1);
    } else if (cape.pattern === "creeper") {
      ctx.fillRect(3, 5, 2, 2);
      ctx.fillRect(7, 5, 2, 2);
      ctx.fillRect(5, 7, 2, 2);
      ctx.fillRect(4, 8, 4, 3);
      ctx.fillRect(4, 11, 1, 2);
      ctx.fillRect(7, 11, 1, 2);
    } else if (cape.pattern === "crown") {
      ctx.fillRect(3, 6, 1, 4);
      ctx.fillRect(5, 5, 2, 5);
      ctx.fillRect(8, 6, 1, 4);
      ctx.fillRect(3, 9, 6, 2);
    } else if (cape.pattern === "star") {
      ctx.fillRect(5, 4, 2, 8);
      ctx.fillRect(3, 7, 6, 2);
      ctx.fillRect(4, 6, 4, 4);
    } else if (cape.pattern === "stripes") {
      ctx.fillRect(3, 4, 6, 2);
      ctx.fillRect(3, 8, 6, 2);
      ctx.fillRect(3, 12, 6, 2);
    } else {
      ctx.fillRect(3, 6, 3, 2);
      ctx.fillRect(5, 8, 4, 2);
      ctx.fillRect(3, 10, 4, 2);
    }

    return canvas.toDataURL("image/png");
  }

  async function handleEquipPresetCape(cape: PresetCape) {
    busy = true;
    errorMsg = "";
    try {
      const dataUrl = renderCapeDataUrl(cape);
      localSkin = await saveLocalSkin("cape", dataUrl);
      showToast(`Capa '${cape.name}' equipada.`);
    } catch (e) {
      errorMsg = e instanceof Error ? e.message : String(e);
    } finally {
      busy = false;
    }
  }

  async function handleImportCapeUrl(e: SubmitEvent) {
    e.preventDefault();
    if (!capeUrlInput.trim()) return;
    busy = true;
    errorMsg = "";
    try {
      localSkin = await importCapeByUrl(capeUrlInput.trim());
      capeUrlInput = "";
      showToast("Capa importada y equipada correctamente.");
    } catch (err) {
      errorMsg = err instanceof Error ? err.message : String(err);
    } finally {
      busy = false;
    }
  }

  async function handleModel(model: "classic" | "slim") {
    localSkin = await setLocalSkinModel(model);
    showToast(`Modelo cambiado a ${model === "slim" ? "Alex (Slim)" : "Steve (Clásico)"}.`);
  }

  async function handleClear(kind: "skin" | "cape") {
    localSkin = await clearLocalSkin(kind);
    showToast(kind === "skin" ? "Skin quitada." : "Capa quitada.");
  }
</script>

<section class="skins-screen">
  <!-- Compact Visual Profile Header -->
  <header class="profile-hero surface-card">
    <div class="hero-visuals">
      <div class="slot-box">
        {#if localSkin.skinDataUrl}
          <img src={localSkin.skinDataUrl} alt="Tu skin activa" class="tex-img pixelated" />
        {:else}
          <img
            src={`https://mc-heads.net/body/${encodeURIComponent(account.username)}/96`}
            alt="Skin por defecto"
            class="body-img"
          />
        {/if}
        <span class="slot-caption">{localSkin.hasSkin ? "Skin activa" : "Por defecto"}</span>
      </div>

      <div class="slot-box">
        {#if localSkin.capeDataUrl}
          <img src={localSkin.capeDataUrl} alt="Tu capa activa" class="tex-img pixelated" />
        {:else}
          <div class="empty-cape">Sin capa</div>
        {/if}
        <span class="slot-caption">{localSkin.hasCape ? "Capa activa" : "Opcional"}</span>
      </div>
    </div>

    <div class="hero-info">
      <div class="hero-title-row">
        <h1>Skins y Capas</h1>
        <span class="badge badge-emerald mono">{account.username}</span>
      </div>
      <p class="sub">
        Todo lo que equipes aquí se aplica automáticamente dentro de Minecraft al pulsar <strong>Jugar</strong>.
      </p>

      <div class="hero-controls">
        <label class="btn-primary upload-btn">
          Subir Skin PNG
          <input
            type="file"
            accept="image/png"
            hidden
            onchange={(e) => handleUpload("skin", (e.currentTarget as HTMLInputElement).files)}
          />
        </label>

        <label class="btn-secondary upload-btn">
          Subir Capa PNG
          <input
            type="file"
            accept="image/png"
            hidden
            onchange={(e) => handleUpload("cape", (e.currentTarget as HTMLInputElement).files)}
          />
        </label>

        <div class="model-toggle" role="group" aria-label="Modelo de brazos">
          <button
            type="button"
            class="model-btn"
            class:active={localSkin.skinModel === "classic"}
            onclick={() => handleModel("classic")}
          >
            Steve
          </button>
          <button
            type="button"
            class="model-btn"
            class:active={localSkin.skinModel === "slim"}
            onclick={() => handleModel("slim")}
          >
            Alex
          </button>
        </div>

        {#if localSkin.hasSkin}
          <button type="button" class="btn-ghost-danger" onclick={() => handleClear("skin")}>
            Quitar Skin
          </button>
        {/if}
        {#if localSkin.hasCape}
          <button type="button" class="btn-ghost-danger" onclick={() => handleClear("cape")}>
            Quitar Capa
          </button>
        {/if}
      </div>
    </div>
  </header>

  {#if toast}
    <div class="toast ok">{toast}</div>
  {/if}
  {#if errorMsg}
    <div class="toast err">{errorMsg}</div>
  {/if}

  <!-- Clean 3-tab Navigation -->
  <div class="tab-bar" role="tablist">
    <button
      type="button"
      class="tab-pill"
      class:active={activeTab === "skin"}
      onclick={() => (activeTab = "skin")}
    >
      Mi Skin
    </button>
    <button
      type="button"
      class="tab-pill"
      class:active={activeTab === "capes"}
      onclick={() => (activeTab = "capes")}
    >
      Capas
    </button>
    <button
      type="button"
      class="tab-pill"
      class:active={activeTab === "webs"}
      onclick={() => (activeTab = "webs")}
    >
      Buscar / Webs
    </button>
  </div>

  <div class="tab-content">
    {#if activeTab === "skin"}
      <div class="surface-card block-card">
        <div class="block-head">
          <h2>Importar Skin por Nick o Enlace de NameMC</h2>
          <span class="hint">Detecta Steve / Alex automáticamente</span>
        </div>
        <form class="search-row" onsubmit={handleSearchSubmit}>
          <input
            class="input-field mono"
            placeholder="Nick (ej. Dream, ElRichMC) o enlace https://es.namemc.com/skin/..."
            bind:value={searchNick}
          />
          <button type="submit" class="btn-secondary">Previsualizar</button>
          <button
            type="button"
            class="btn-primary"
            disabled={busy || searchNick.trim().length < 3}
            onclick={() => handleEquipPlayerSkin(searchNick)}
          >
            {busy ? "Descargando..." : "Equipar Skin"}
          </button>
        </form>

        {#if previewNick}
          <div class="preview-strip">
            <img
              src={`https://mc-heads.net/body/${encodeURIComponent(previewNick)}/118`}
              alt={`Skin de ${previewNick}`}
              class="preview-body"
            />
            <div class="preview-meta">
              <strong class="mono">{previewNick}</strong>
              <p class="sub">Vista previa oficial de Minecraft Java lista para descargar.</p>
              <button
                type="button"
                class="btn-primary"
                disabled={busy}
                onclick={() => handleEquipPlayerSkin(previewNick)}
              >
                Equipar esta skin
              </button>
            </div>
          </div>
        {/if}
      </div>

      <div class="surface-card block-card">
        <div class="block-head">
          <h2>Skins populares en 1 clic</h2>
          <span class="hint">Descarga directa en PNG 64×64</span>
        </div>
        <div class="skins-grid">
          {#each FEATURED_SKINS as item (item.nick)}
            <div class="skin-tile">
              <img
                src={`https://mc-heads.net/body/${encodeURIComponent(item.nick)}/84`}
                alt={item.nick}
                loading="lazy"
              />
              <strong class="mono">{item.nick}</strong>
              <span class="tile-tag">{item.tag}</span>
              <button
                type="button"
                class="btn-secondary equip-btn"
                disabled={busy}
                onclick={() => handleEquipPlayerSkin(item.nick)}
              >
                Equipar
              </button>
            </div>
          {/each}
        </div>
      </div>
    {:else if activeTab === "capes"}
      <div class="surface-card block-card">
        <div class="block-head">
          <h2>Importar Capa desde NameMC o URL PNG</h2>
          <span class="hint">Acepta enlaces https://es.namemc.com/cape/...</span>
        </div>
        <form class="search-row" onsubmit={handleImportCapeUrl}>
          <input
            class="input-field mono"
            placeholder="Ej: https://es.namemc.com/cape/e22327fef7324090"
            bind:value={capeUrlInput}
          />
          <button type="submit" class="btn-primary" disabled={busy || !capeUrlInput.trim()}>
            {busy ? "Importando..." : "Importar Capa"}
          </button>
        </form>
      </div>

      <div class="surface-card block-card">
        <div class="block-head">
          <h2>Colección de Capas Amora</h2>
          <span class="hint">Instantáneas y sin descargas externas</span>
        </div>
        <div class="capes-grid">
          {#each PRESET_CAPES as cape (cape.id)}
            <div class="cape-tile">
              <div
                class="cape-swatch"
                style="background: {cape.bg}; border-color: {cape.border}; color: {cape.accent};"
              >
                <span>★</span>
              </div>
              <strong>{cape.name}</strong>
              <button
                type="button"
                class="btn-secondary equip-btn"
                disabled={busy}
                onclick={() => handleEquipPresetCape(cape)}
              >
                Equipar Capa
              </button>
            </div>
          {/each}
        </div>
      </div>
    {:else}
      <div class="surface-card block-card">
        <div class="block-head">
          <h2>Buscadores y Editores recomendados</h2>
          <span class="hint">1. Busca tu skin o capa → 2. Copia el enlace de NameMC o sube el PNG arriba</span>
        </div>
        <div class="links-grid">
          {#each EXTERNAL_SITES as site (site.name)}
            <a class="site-card" href={site.url} target="_blank" rel="noreferrer">
              <div class="site-top">
                <strong>{site.name} ↗</strong>
                <span class="badge badge-emerald">{site.badge}</span>
              </div>
              <p>{site.desc}</p>
            </a>
          {/each}
        </div>
      </div>
    {/if}
  </div>
</section>

<style>
  .skins-screen {
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 24px 28px;
    overflow: hidden;
  }

  .profile-hero {
    padding: 16px 20px;
    display: flex;
    align-items: center;
    gap: 20px;
    flex-shrink: 0;
    flex-wrap: wrap;
  }

  .hero-visuals {
    display: flex;
    gap: 10px;
  }

  .slot-box {
    width: 86px;
    padding: 8px 6px 6px;
    background: var(--bg-canvas);
    border: 1px solid var(--border-subtle);
    border-radius: 10px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 5px;
  }

  .tex-img {
    width: 66px;
    height: 66px;
    object-fit: contain;
  }

  .body-img {
    height: 66px;
    width: auto;
    object-fit: contain;
  }

  .pixelated {
    image-rendering: pixelated;
  }

  .empty-cape {
    width: 66px;
    height: 66px;
    border-radius: 6px;
    border: 1px dashed var(--border-subtle);
    display: grid;
    place-items: center;
    font-size: 0.7rem;
    color: var(--text-muted);
  }

  .slot-caption {
    font-size: 0.68rem;
    color: var(--text-muted);
  }

  .hero-info {
    flex: 1;
    min-width: 260px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .hero-title-row {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }

  h1 {
    font-size: 1.32rem;
    font-weight: 800;
    letter-spacing: -0.02em;
  }

  h2 {
    font-size: 0.96rem;
    font-weight: 700;
  }

  .sub {
    font-size: 0.82rem;
    color: var(--text-secondary);
  }

  .hero-controls {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    margin-top: 2px;
  }

  .upload-btn {
    cursor: pointer;
    display: inline-flex;
    align-items: center;
  }

  .model-toggle {
    display: inline-flex;
    padding: 3px;
    background: var(--bg-canvas);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    gap: 3px;
  }

  .model-btn {
    height: 28px;
    padding: 0 11px;
    border-radius: 5px;
    font-size: 0.78rem;
    font-weight: 600;
    color: var(--text-secondary);
  }

  .model-btn.active {
    background: var(--accent-emerald-soft);
    color: hsl(152, 70%, 64%);
  }

  .btn-ghost-danger {
    height: 34px;
    padding: 0 11px;
    border-radius: var(--radius-sm);
    font-size: 0.78rem;
    font-weight: 600;
    color: #fca5a5;
    background: rgba(239, 68, 68, 0.1);
    border: 1px solid rgba(239, 68, 68, 0.25);
  }

  .toast {
    padding: 9px 14px;
    border-radius: var(--radius-sm);
    font-size: 0.82rem;
    font-weight: 600;
    flex-shrink: 0;
  }

  .toast.ok {
    background: var(--accent-emerald-soft);
    color: hsl(152, 68%, 65%);
  }

  .toast.err {
    background: rgba(239, 68, 68, 0.16);
    color: #fca5a5;
  }

  .tab-bar {
    display: flex;
    gap: 8px;
    border-bottom: 1px solid var(--border-subtle);
    padding-bottom: 10px;
    flex-shrink: 0;
  }

  .tab-pill {
    padding: 7px 15px;
    border-radius: 8px;
    font-size: 0.84rem;
    font-weight: 600;
    color: var(--text-secondary);
    border: 1px solid transparent;
    transition: all 140ms ease;
  }

  .tab-pill:hover {
    color: var(--text-primary);
    background: rgba(255, 255, 255, 0.03);
  }

  .tab-pill.active {
    background: var(--accent-emerald-soft);
    color: hsl(152, 70%, 64%);
    border-color: hsla(152, 68%, 45%, 0.3);
  }

  .tab-content {
    flex: 1;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding-right: 4px;
  }

  .block-card {
    padding: 16px 18px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .block-head {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: 10px;
    flex-wrap: wrap;
  }

  .hint {
    font-size: 0.76rem;
    color: var(--text-muted);
  }

  .search-row {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }

  .search-row .input-field {
    flex: 1;
    min-width: 220px;
  }

  .preview-strip {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 12px 14px;
    background: var(--bg-canvas);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
  }

  .preview-body {
    height: 106px;
    width: auto;
  }

  .preview-meta {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
  }

  .skins-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(126px, 1fr));
    gap: 10px;
  }

  .skin-tile,
  .cape-tile {
    background: var(--bg-canvas);
    border: 1px solid var(--border-subtle);
    border-radius: 10px;
    padding: 12px 10px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    text-align: center;
    transition: border-color 140ms ease;
  }

  .skin-tile:hover,
  .cape-tile:hover {
    border-color: hsla(152, 68%, 45%, 0.4);
  }

  .skin-tile img {
    height: 82px;
    width: auto;
    object-fit: contain;
  }

  .skin-tile strong,
  .cape-tile strong {
    font-size: 0.8rem;
  }

  .tile-tag {
    font-size: 0.7rem;
    color: var(--text-muted);
  }

  .equip-btn {
    width: 100%;
    height: 30px;
    font-size: 0.76rem;
    padding: 0 8px;
  }

  .capes-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: 10px;
  }

  .cape-swatch {
    width: 48px;
    height: 74px;
    border-radius: 6px;
    border: 2px solid;
    display: grid;
    place-items: center;
    font-size: 1.2rem;
    box-shadow: 0 4px 12px rgba(0, 0, 0, 0.35);
  }

  .links-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(240px, 1fr));
    gap: 12px;
  }

  .site-card {
    background: var(--bg-canvas);
    border: 1px solid var(--border-subtle);
    border-radius: 10px;
    padding: 14px 16px;
    text-decoration: none;
    color: var(--text-primary);
    display: flex;
    flex-direction: column;
    gap: 6px;
    transition: border-color 140ms ease, transform 120ms ease;
  }

  .site-card:hover {
    border-color: var(--accent-emerald);
    transform: translateY(-1px);
  }

  .site-top {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
  }

  .site-top strong {
    font-size: 0.92rem;
    color: hsl(152, 70%, 64%);
  }

  .site-card p {
    font-size: 0.8rem;
    color: var(--text-secondary);
    line-height: 1.45;
  }
</style>
