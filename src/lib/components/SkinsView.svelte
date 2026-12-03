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
    { name: "NameMC", desc: "Top skins y capas de jugadores reales", url: "https://es.namemc.com/minecraft-skins" },
    { name: "The Skindex", desc: "Millones de skins comunitarias", url: "https://www.minecraftskins.com/" },
    { name: "NovaSkin", desc: "Editor 3D y buscador de skins", url: "https://minecraft.novaskin.me/" },
    { name: "MinecraftCapes", desc: "Galería de capas 64×32", url: "https://minecraftcapes.net/gallery" },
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
        showToast("Skin importada desde enlace y equipada. ¡Lista para jugar!");
      } else {
        localSkin = await importSkinByUsername(clean);
        showToast(`Skin de '${clean}' descargada y equipada. ¡Lista para jugar!`);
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
    if (clean.length >= 3) {
      previewNick = clean;
    }
  }

  function renderCapeDataUrl(cape: PresetCape): string {
    const canvas = document.createElement("canvas");
    canvas.width = 64;
    canvas.height = 32;
    const ctx = canvas.getContext("2d");
    if (!ctx) return "";

    // Base fill for cape front (x:1..11, y:1..17) and back (x:12..22, y:1..17) + edges
    ctx.fillStyle = cape.bg;
    ctx.fillRect(0, 0, 22, 17);

    // Border on front face (1,1) size 10x16
    ctx.fillStyle = cape.border;
    ctx.fillRect(1, 1, 10, 1);
    ctx.fillRect(1, 16, 10, 1);
    ctx.fillRect(1, 1, 1, 16);
    ctx.fillRect(10, 1, 1, 16);

    // Emblem on front face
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
      showToast("Capa importada desde textures.minecraft.net.");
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

<section class="skins-view">
  <header class="view-head">
    <div>
      <h1>Skins y Capas</h1>
      <p class="sub">
        Busca skins por nombre de jugador, equipa capas en 1 clic o sube tu propio PNG. Se aplican automáticamente al pulsar Jugar.
      </p>
    </div>
    <span class="badge badge-emerald">Activo para {account.username}</span>
  </header>

  {#if toast}
    <div class="toast ok">{toast}</div>
  {/if}
  {#if errorMsg}
    <div class="toast err">{errorMsg}</div>
  {/if}

  <!-- Current Skin & Cape -->
  <div class="surface-card active-panel">
    <div class="active-preview">
      {#if localSkin.skinDataUrl}
        <img src={localSkin.skinDataUrl} alt="Tu skin local" class="tex-preview pixelated" />
      {:else}
        <img
          src={`https://mc-heads.net/body/${encodeURIComponent(account.username)}/110`}
          alt="Skin por defecto"
          class="body-preview"
        />
      {/if}
      {#if localSkin.capeDataUrl}
        <img src={localSkin.capeDataUrl} alt="Tu capa local" class="tex-preview pixelated" />
      {/if}
    </div>

    <div class="active-controls">
      <h2>Tu equipamiento actual</h2>
      <p class="sub">
        Skin: <strong>{localSkin.hasSkin ? "Personalizada" : "Por defecto"}</strong> ({localSkin.skinModel === "slim" ? "Alex" : "Steve"}) ·
        Capa: <strong>{localSkin.hasCape ? "Activa" : "Ninguna"}</strong>
      </p>

      <div class="btn-row">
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
        <button
          type="button"
          class="btn-secondary"
          class:active-opt={localSkin.skinModel === "classic"}
          onclick={() => handleModel("classic")}
        >
          Steve
        </button>
        <button
          type="button"
          class="btn-secondary"
          class:active-opt={localSkin.skinModel === "slim"}
          onclick={() => handleModel("slim")}
        >
          Alex
        </button>
        {#if localSkin.hasSkin}
          <button type="button" class="btn-secondary" onclick={() => handleClear("skin")}>
            Quitar Skin
          </button>
        {/if}
        {#if localSkin.hasCape}
          <button type="button" class="btn-secondary" onclick={() => handleClear("cape")}>
            Quitar Capa
          </button>
        {/if}
      </div>
    </div>
  </div>

  <!-- Search Minecraft player skin -->
  <div class="surface-card section-card">
    <h2>Buscar Skin por nombre de jugador o enlace de NameMC</h2>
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
          src={`https://mc-heads.net/body/${encodeURIComponent(previewNick)}/130`}
          alt={`Skin de ${previewNick}`}
          class="body-preview"
        />
        <div>
          <strong class="mono">{previewNick}</strong>
          <p class="sub">Vista previa oficial de Minecraft Java. Pulsa el botón para descargarla y usarla al instante.</p>
          <button
            type="button"
            class="btn-primary"
            disabled={busy}
            onclick={() => handleEquipPlayerSkin(previewNick)}
          >
            Equipar skin de {previewNick}
          </button>
        </div>
      </div>
    {/if}
  </div>

  <!-- Quick curated skins -->
  <div class="surface-card section-card">
    <h2>Skins populares en 1 clic</h2>
    <div class="skins-grid">
      {#each FEATURED_SKINS as item (item.nick)}
        <div class="skin-tile">
          <img
            src={`https://mc-heads.net/body/${encodeURIComponent(item.nick)}/90`}
            alt={item.nick}
            loading="lazy"
          />
          <strong class="mono">{item.nick}</strong>
          <span class="tag">{item.tag}</span>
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

  <!-- Capes catalog -->
  <div class="surface-card section-card">
    <h2>Capas listas en 1 clic</h2>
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

    <form class="search-row cape-url-form" onsubmit={handleImportCapeUrl}>
      <input
        class="input-field mono"
        placeholder="Pega enlace de NameMC (https://es.namemc.com/cape/...) o cualquier URL PNG directa"
        bind:value={capeUrlInput}
      />
      <button type="submit" class="btn-secondary" disabled={busy || !capeUrlInput.trim()}>
        Importar Capa
      </button>
    </form>
  </div>

  <!-- External skin websites directory -->
  <div class="surface-card section-card">
    <h2>Páginas recomendadas para buscar o crear más Skins y Capas</h2>
    <p class="sub">Descarga el archivo <code>.png</code> desde cualquiera de estas webs y súbelo arriba en 1 clic.</p>
    <div class="links-grid">
      {#each EXTERNAL_SITES as site (site.name)}
        <a class="site-card" href={site.url} target="_blank" rel="noreferrer">
          <strong>{site.name} ↗</strong>
          <span>{site.desc}</span>
        </a>
      {/each}
    </div>
  </div>
</section>

<style>
  .skins-view {
    height: 100%;
    overflow-y: auto;
    padding: 24px 28px 36px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .view-head {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 12px;
    flex-wrap: wrap;
  }

  h1 {
    font-size: 1.4rem;
    font-weight: 800;
  }

  h2 {
    font-size: 1rem;
    font-weight: 700;
  }

  .sub {
    font-size: 0.84rem;
    color: var(--text-secondary);
    margin-top: 2px;
  }

  .toast {
    padding: 10px 14px;
    border-radius: var(--radius-sm);
    font-size: 0.84rem;
    font-weight: 600;
  }

  .toast.ok {
    background: var(--accent-emerald-soft);
    color: hsl(152, 65%, 66%);
  }

  .toast.err {
    background: rgba(239, 68, 68, 0.16);
    color: #fca5a5;
  }

  .active-panel {
    padding: 18px;
    display: flex;
    align-items: center;
    gap: 20px;
    flex-wrap: wrap;
  }

  .active-preview {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .tex-preview {
    width: 84px;
    height: 84px;
    object-fit: contain;
    background: var(--bg-canvas);
    border: 1px solid var(--border-subtle);
    border-radius: 10px;
    padding: 6px;
  }

  .pixelated {
    image-rendering: pixelated;
  }

  .body-preview {
    height: 112px;
    width: auto;
    object-fit: contain;
  }

  .active-controls {
    flex: 1;
    min-width: 240px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .btn-row {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }

  .upload-btn {
    cursor: pointer;
    display: inline-flex;
    align-items: center;
  }

  .active-opt {
    border-color: var(--accent-emerald);
    color: var(--accent-emerald);
  }

  .section-card {
    padding: 18px;
    display: flex;
    flex-direction: column;
    gap: 12px;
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
    padding: 12px;
    background: var(--bg-canvas);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
  }

  .preview-strip > div {
    display: flex;
    flex-direction: column;
    gap: 8px;
    align-items: flex-start;
  }

  .skins-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(128px, 1fr));
    gap: 10px;
  }

  .skin-tile,
  .cape-tile {
    background: var(--bg-canvas);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    padding: 12px 10px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    text-align: center;
  }

  .skin-tile img {
    height: 84px;
    width: auto;
    object-fit: contain;
  }

  .skin-tile strong,
  .cape-tile strong {
    font-size: 0.8rem;
  }

  .tag {
    font-size: 0.7rem;
    color: var(--text-muted);
  }

  .equip-btn {
    width: 100%;
    font-size: 0.76rem;
    padding: 5px 8px;
  }

  .capes-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(145px, 1fr));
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

  .cape-url-form {
    margin-top: 4px;
  }

  .links-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(210px, 1fr));
    gap: 10px;
  }

  .site-card {
    background: var(--bg-canvas);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    padding: 12px 14px;
    text-decoration: none;
    color: var(--text-primary);
    display: flex;
    flex-direction: column;
    gap: 3px;
    transition: border-color 140ms ease;
  }

  .site-card:hover {
    border-color: var(--accent-emerald);
  }

  .site-card strong {
    font-size: 0.88rem;
    color: var(--accent-emerald);
  }

  .site-card span {
    font-size: 0.77rem;
    color: var(--text-secondary);
  }
</style>
