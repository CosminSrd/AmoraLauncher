<script lang="ts">
  import type {
    Account,
    LaunchProgressEvent,
    NavTab,
    SystemTelemetry,
    UpdateInfo,
  } from "../types";

  interface Props {
    activeTab: NavTab;
    account: Account;
    telemetry: SystemTelemetry | null;
    logCount: number;
    updateInfo: UpdateInfo | null;
    updateProgress: LaunchProgressEvent;
    onSelectTab: (tab: NavTab) => void;
    onOpenAccount: () => void;
    onInstallUpdate: () => void;
  }

  let {
    activeTab,
    account,
    telemetry,
    logCount,
    updateInfo,
    updateProgress,
    onSelectTab,
    onOpenAccount,
    onInstallUpdate,
  }: Props = $props();

  const navItems: Array<{ id: NavTab; label: string; hint: string }> = [
    { id: "play", label: "Jugar", hint: "Instancias y versiones" },
    { id: "mods", label: "Mods", hint: "Modrinth, shaders y texturas" },
    { id: "skins", label: "Skins", hint: "Buscar y equipar skins y capas" },
    { id: "gallery", label: "Mundos", hint: "Backups .zip y screenshots" },
    { id: "settings", label: "Recursos", hint: "Java, RAM, Discord y updates" },
    { id: "console", label: "Consola", hint: "Logs JVM en vivo" },
  ];

  let avatarFailed = $state(false);

  $effect(() => {
    void account.username;
    avatarFailed = false;
  });

  function avatarInitials(name: string): string {
    return name.slice(0, 2).toUpperCase();
  }

  let skinHeadUrl = $derived(
    `https://mc-heads.net/avatar/${encodeURIComponent(account.username)}/64`,
  );
</script>

<aside class="rail" aria-label="Navegación principal">
  <div class="brand">
    <img src="/assets/amora-logo.webp" alt="Logo de AmoraLauncher" class="brand-logo" />
    <div class="brand-copy">
      <span class="brand-name">Amora</span>
      <span class="brand-sub mono">v{updateInfo?.currentVersion ?? "0.2.7"} · Rust</span>
    </div>
  </div>

  <nav class="nav-list">
    {#each navItems as item (item.id)}
      <button
        id="nav-{item.id}"
        type="button"
        class="nav-item"
        class:active={activeTab === item.id}
        onclick={() => onSelectTab(item.id)}
        title={item.hint}
      >
        <span class="nav-icon" aria-hidden="true">
          {#if item.id === "play"}
            <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
              <polygon points="6 3 20 12 6 21 6 3"></polygon>
            </svg>
          {:else if item.id === "mods"}
            <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
              <path d="M21 16V8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16z"></path>
              <polyline points="3.27 6.96 12 12.01 20.73 6.96"></polyline>
              <line x1="12" y1="22.08" x2="12" y2="12"></line>
            </svg>
          {:else if item.id === "skins"}
            <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
              <path d="M20 21v-2a4 4 0 0 0-4-4H8a4 4 0 0 0-4 4v2"></path>
              <circle cx="12" cy="7" r="4"></circle>
            </svg>
          {:else if item.id === "gallery"}
            <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
              <rect width="18" height="18" x="3" y="3" rx="2" ry="2"></rect>
              <circle cx="9" cy="9" r="2"></circle>
              <path d="m21 15-3.086-3.086a2 2 0 0 0-2.828 0L6 21"></path>
            </svg>
          {:else if item.id === "settings"}
            <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
              <line x1="4" y1="21" x2="4" y2="14"></line>
              <line x1="4" y1="10" x2="4" y2="3"></line>
              <line x1="12" y1="21" x2="12" y2="12"></line>
              <line x1="12" y1="8" x2="12" y2="3"></line>
              <line x1="20" y1="21" x2="20" y2="16"></line>
              <line x1="20" y1="12" x2="20" y2="3"></line>
              <line x1="1" y1="14" x2="7" y2="14"></line>
              <line x1="9" y1="8" x2="15" y2="8"></line>
              <line x1="17" y1="16" x2="23" y2="16"></line>
            </svg>
          {:else}
            <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
              <polyline points="4 17 10 11 4 5"></polyline>
              <line x1="12" y1="19" x2="20" y2="19"></line>
            </svg>
          {/if}
        </span>
        <span class="nav-label">{item.label}</span>
        {#if item.id === "console" && logCount > 0}
          <span class="log-counter mono">{logCount}</span>
        {/if}
      </button>
    {/each}
  </nav>

  <div class="rail-footer">
    {#if updateInfo?.updateAvailable}
      <div class="update-banner">
        <div class="update-row">
          <span class="update-title">Nueva v{updateInfo.latestVersion}</span>
          {#if updateProgress.active}
            <span class="mono update-pct">{updateProgress.percent}%</span>
          {/if}
        </div>
        {#if updateProgress.active}
          <div class="update-bar-bg">
            <div class="update-bar-fill" style="width: {updateProgress.percent}%"></div>
          </div>
          <span class="update-stage">{updateProgress.stage}</span>
        {:else}
          <button
            id="btn-rail-install-update"
            type="button"
            class="update-cta"
            onclick={onInstallUpdate}
          >
            Actualizar y reiniciar
          </button>
        {/if}
      </div>
    {/if}

    {#if telemetry}
      <div class="footprint-pill" title="Consumo actual del proceso AmoraLauncher">
        <span class="status-dot"></span>
        <span class="mono">{telemetry.launcherRamMb} MB RAM</span>
        <span class="footprint-label">Launcher</span>
      </div>
    {/if}

    <button
      id="btn-account-switcher"
      type="button"
      class="account-card"
      onclick={onOpenAccount}
      title="Cambiar cuenta Offline o Microsoft"
    >
      {#if !avatarFailed}
        <img
          src={skinHeadUrl}
          alt="Skin de {account.username}"
          class="avatar-skin"
          onerror={() => (avatarFailed = true)}
        />
      {:else}
        <div class="avatar-box mono">{avatarInitials(account.username)}</div>
      {/if}
      <div class="account-meta">
        <span class="account-name">{account.username}</span>
        <span class="account-kind">
          {account.kind === "microsoft"
            ? "Microsoft Oficial"
            : account.kind === "yggdrasil"
              ? "AmoraSkins"
              : "Modo Offline"}
        </span>
      </div>
      <svg class="chevron" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
        <path d="m9 18 6-6-6-6" />
      </svg>
    </button>
  </div>
</aside>

<style>
  .rail {
    width: 224px;
    flex-shrink: 0;
    height: 100%;
    background: var(--bg-rail);
    border-right: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    padding: 18px 14px;
    gap: 22px;
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 11px;
    padding: 4px 6px;
  }

  .brand-logo {
    width: 36px;
    height: 36px;
    border-radius: 9px;
    object-fit: cover;
    border: 1px solid var(--border-strong);
  }

  .brand-copy {
    display: flex;
    flex-direction: column;
    line-height: 1.15;
  }

  .brand-name {
    font-weight: 700;
    font-size: 1.02rem;
    letter-spacing: -0.02em;
    color: var(--text-primary);
  }

  .brand-sub {
    font-size: 0.72rem;
    color: var(--text-muted);
  }

  .nav-list {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .nav-item {
    display: flex;
    align-items: center;
    gap: 11px;
    width: 100%;
    height: 40px;
    padding: 0 12px;
    border-radius: var(--radius-sm);
    color: var(--text-secondary);
    font-weight: 500;
    font-size: 0.9rem;
    transition: background-color 140ms ease, color 140ms ease;
  }

  .nav-item:hover {
    background: var(--bg-surface);
    color: var(--text-primary);
  }

  .nav-item.active {
    background: var(--bg-elevated);
    color: var(--text-primary);
    font-weight: 600;
    box-shadow: var(--bevel-top);
    border: 1px solid var(--border-subtle);
  }

  .nav-item.active .nav-icon {
    color: var(--accent-primary);
  }

  .nav-icon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--text-muted);
    transition: color 140ms ease;
  }

  .nav-label {
    flex: 1;
    text-align: left;
  }

  .log-counter {
    font-size: 0.7rem;
    padding: 1px 6px;
    border-radius: 999px;
    background: var(--accent-soft);
    color: hsl(152, 62%, 64%);
  }

  .rail-footer {
    margin-top: auto;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .update-banner {
    padding: 10px 11px;
    border-radius: var(--radius-sm);
    background: var(--accent-soft);
    border: 1px solid hsla(152, 56%, 46%, 0.35);
    display: flex;
    flex-direction: column;
    gap: 7px;
  }

  .update-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }

  .update-title {
    font-size: 0.78rem;
    font-weight: 700;
    color: hsl(152, 65%, 66%);
  }

  .update-pct {
    font-size: 0.72rem;
    color: var(--text-secondary);
  }

  .update-bar-bg {
    height: 4px;
    border-radius: 999px;
    background: hsla(156, 12%, 8%, 0.6);
    overflow: hidden;
  }

  .update-bar-fill {
    height: 100%;
    background: var(--accent-primary);
    transition: width 160ms ease;
  }

  .update-stage {
    font-size: 0.7rem;
    color: var(--text-secondary);
  }

  .update-cta {
    height: 28px;
    border-radius: 6px;
    background: var(--accent-primary);
    color: var(--text-on-accent);
    font-size: 0.76rem;
    font-weight: 700;
    transition: background-color 140ms ease;
  }

  .update-cta:hover {
    background: var(--accent-primary-hover);
  }

  .footprint-pill {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 7px 10px;
    border-radius: var(--radius-sm);
    background: hsla(156, 8%, 11%, 0.7);
    border: 1px solid var(--border-subtle);
    font-size: 0.74rem;
    color: var(--text-secondary);
  }

  .status-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--accent-primary);
  }

  .footprint-label {
    margin-left: auto;
    color: var(--text-muted);
  }

  .account-card {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    padding: 9px 10px;
    border-radius: var(--radius-md);
    background: var(--bg-surface);
    border: 1px solid var(--border-subtle);
    box-shadow: var(--bevel-top);
    text-align: left;
    transition: background-color 140ms ease, border-color 140ms ease;
  }

  .account-card:hover {
    background: var(--bg-elevated);
    border-color: var(--border-strong);
  }

  .avatar-skin {
    width: 32px;
    height: 32px;
    border-radius: 7px;
    border: 1px solid var(--border-strong);
    image-rendering: pixelated;
    object-fit: cover;
    flex-shrink: 0;
    background: var(--bg-canvas);
  }

  .avatar-box {
    width: 32px;
    height: 32px;
    border-radius: 7px;
    background: var(--accent-soft);
    border: 1px solid hsla(152, 56%, 46%, 0.3);
    color: hsl(152, 65%, 66%);
    font-weight: 700;
    font-size: 0.78rem;
    display: grid;
    place-items: center;
    flex-shrink: 0;
  }

  .account-meta {
    display: flex;
    flex-direction: column;
    min-width: 0;
    flex: 1;
  }

  .account-name {
    font-weight: 600;
    font-size: 0.85rem;
    color: var(--text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .account-kind {
    font-size: 0.72rem;
    color: var(--text-muted);
  }

  .chevron {
    color: var(--text-muted);
    flex-shrink: 0;
  }

  @media (max-width: 820px) {
    .rail {
      width: 74px;
      padding: 14px 8px;
      align-items: center;
    }

    .brand-copy,
    .nav-label,
    .log-counter,
    .update-banner,
    .footprint-pill,
    .account-meta,
    .chevron {
      display: none;
    }

    .nav-item,
    .account-card {
      justify-content: center;
      padding: 0;
    }
  }
</style>
