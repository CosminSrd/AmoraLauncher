<script lang="ts">
  import type { LaunchPreview, LogEvent } from "../types";

  interface Props {
    logs: LogEvent[];
    launchPreview: LaunchPreview | null;
    onClearLogs: () => void;
    onTriggerTestLaunch: () => void;
  }

  let { logs, launchPreview, onClearLogs, onTriggerTestLaunch }: Props = $props();

  let filter = $state<"ALL" | "INFO" | "CMD" | "WARN" | "ERROR">("ALL");
  let searchQuery = $state("");
  let autoScroll = $state(true);
  let copied = $state(false);
  let copiedLogs = $state(false);
  let terminalEl = $state<HTMLDivElement | null>(null);

  let filteredLogs = $derived.by(() => {
    const q = searchQuery.trim().toLowerCase();
    return logs.filter((entry) => {
      const levelMatch =
        filter === "ALL" ||
        entry.level === filter ||
        (filter === "INFO" && entry.level === "SUCCESS");
      if (!levelMatch) return false;
      if (!q) return true;
      return (
        entry.message.toLowerCase().includes(q) ||
        entry.source.toLowerCase().includes(q) ||
        entry.level.toLowerCase().includes(q)
      );
    });
  });

  $effect(() => {
    void filteredLogs.length;
    if (autoScroll && terminalEl) {
      terminalEl.scrollTop = terminalEl.scrollHeight;
    }
  });

  async function copyCommand() {
    if (!launchPreview) return;
    try {
      const full = `${launchPreview.executable} ${launchPreview.jvmArgs.join(" ")} ${launchPreview.gameArgs.join(" ")}`;
      await navigator.clipboard.writeText(full);
      copied = true;
      setTimeout(() => (copied = false), 1800);
    } catch {
      // Clipboard unavailable
    }
  }

  async function copyLogs() {
    if (filteredLogs.length === 0) return;
    try {
      const text = filteredLogs
        .map((e) => `${e.timestamp} [${e.level}] ${e.source}: ${e.message}`)
        .join("\n");
      await navigator.clipboard.writeText(text);
      copiedLogs = true;
      setTimeout(() => (copiedLogs = false), 1800);
    } catch {
      // Clipboard unavailable
    }
  }
</script>

<section class="console-screen">
  <header class="console-header">
    <div>
      <h1>Consola de Diagnóstico en Vivo</h1>
      <p class="view-sub">
        Salida en tiempo real del proceso JVM y preflight del pipeline en Rust.
      </p>
    </div>

    <div class="header-actions">
      <button id="btn-copy-logs" type="button" class="btn-secondary" onclick={copyLogs} disabled={filteredLogs.length === 0}>
        {copiedLogs ? "✓ Logs copiados" : "Copiar logs"}
      </button>
      <button id="btn-copy-jvm-cmd" type="button" class="btn-secondary" onclick={copyCommand}>
        {copied ? "✓ Comando copiado" : "Copiar comando JVM"}
      </button>
      <button id="btn-clear-console" type="button" class="btn-secondary" onclick={onClearLogs}>
        Limpiar
      </button>
      <button id="btn-test-pipeline" type="button" class="btn-primary btn-compact" onclick={onTriggerTestLaunch}>
        Probar Pipeline
      </button>
    </div>
  </header>

  <div class="filter-bar">
    <div class="filter-chips">
      {#each [
        { id: "ALL", label: "Todos" },
        { id: "INFO", label: "Info" },
        { id: "CMD", label: "Flags JVM" },
        { id: "WARN", label: "Avisos" },
        { id: "ERROR", label: "Errores" },
      ] as f (f.id)}
        <button
          id="filter-log-{f.id.toLowerCase()}"
          type="button"
          class="filter-chip"
          class:active={filter === f.id}
          onclick={() => (filter = f.id as "ALL" | "INFO" | "CMD" | "WARN" | "ERROR")}
        >
          {f.label}
        </button>
      {/each}
    </div>

    <div class="filter-tools">
      <input
        id="console-search-input"
        type="search"
        class="input-field console-search"
        placeholder="Filtrar texto..."
        bind:value={searchQuery}
      />
      <label class="autoscroll-toggle">
        <input type="checkbox" bind:checked={autoScroll} />
        <span>Auto-scroll</span>
      </label>
    </div>
  </div>

  <div class="terminal surface-card mono" role="log" aria-live="polite" bind:this={terminalEl}>
    {#if filteredLogs.length === 0}
      <div class="empty-state">
        <p>Sin eventos registrados todavía.</p>
        <span>Pulsa <strong>Jugar</strong> o <strong>Probar Pipeline</strong> para inspeccionar la invocación de Java y los flags GC en tiempo real.</span>
      </div>
    {:else}
      {#each filteredLogs as entry, idx (entry.id ?? idx)}
        <div class="log-line level-{entry.level.toLowerCase()}">
          <span class="ts">{entry.timestamp}</span>
          <span class="lvl">[{entry.level}]</span>
          <span class="src">{entry.source}:</span>
          <span class="msg">{entry.message}</span>
        </div>
      {/each}
    {/if}
  </div>
</section>

<style>
  .console-screen {
    height: 100%;
    padding: 24px 28px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .console-header {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 16px;
    flex-wrap: wrap;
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

  .header-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .btn-compact {
    height: 36px;
    padding: 0 16px;
    font-size: 0.84rem;
  }

  .filter-bar {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    flex-wrap: wrap;
  }

  .filter-chips {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }

  .filter-tools {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .console-search {
    height: 30px;
    width: 190px;
    font-size: 0.78rem;
    padding: 0 10px;
  }

  .autoscroll-toggle {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 0.78rem;
    color: var(--text-secondary);
    cursor: pointer;
    white-space: nowrap;
  }

  .filter-chip {
    height: 30px;
    padding: 0 12px;
    border-radius: 999px;
    font-size: 0.78rem;
    font-weight: 600;
    color: var(--text-secondary);
    background: var(--bg-surface);
    border: 1px solid var(--border-subtle);
  }

  .filter-chip.active {
    background: var(--accent-soft);
    color: hsl(152, 65%, 64%);
    border-color: hsla(152, 56%, 46%, 0.35);
  }

  .terminal {
    flex: 1;
    min-height: 0;
    padding: 14px 16px;
    background: hsl(156, 12%, 5%);
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: 0.79rem;
    line-height: 1.55;
    user-select: text;
  }

  .empty-state {
    margin: auto;
    text-align: center;
    color: var(--text-muted);
    max-width: 420px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-family: var(--font-sans);
  }

  .empty-state p {
    color: var(--text-secondary);
    font-weight: 600;
    font-size: 0.92rem;
  }

  .empty-state span {
    font-size: 0.82rem;
  }

  .log-line {
    display: flex;
    gap: 8px;
    align-items: baseline;
    word-break: break-word;
  }

  .ts {
    color: var(--text-muted);
    flex-shrink: 0;
  }

  .lvl {
    font-weight: 600;
    flex-shrink: 0;
  }

  .src {
    color: hsl(152, 35%, 68%);
    flex-shrink: 0;
  }

  .msg {
    color: var(--text-primary);
  }

  .level-cmd .lvl,
  .level-cmd .msg {
    color: hsl(38, 90%, 68%);
  }

  .level-success .lvl,
  .level-success .msg {
    color: hsl(152, 65%, 62%);
  }

  .level-warn .lvl,
  .level-warn .msg {
    color: hsl(26, 90%, 68%);
  }

  .level-error .lvl,
  .level-error .msg {
    color: hsl(4, 88%, 72%);
  }
</style>
