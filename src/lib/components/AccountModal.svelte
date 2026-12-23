<script lang="ts">
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { untrack } from "svelte";
  import {
    cancelMicrosoftLogin,
    completeMicrosoftLogin,
    deterministicBrowserUuid,
    isTauri,
    setOfflineAccount,
    startMicrosoftLogin,
  } from "../ipc";
  import type { Account, DeviceCodePrompt } from "../types";

  interface Props {
    account: Account;
    accounts: Account[];
    onClose: () => void;
    onAccountChanged: (account: Account) => void;
    onSwitchAccount: (accountId: string) => void;
    onRemoveAccount: (accountId: string) => void;
  }

  let {
    account,
    accounts,
    onClose,
    onAccountChanged,
    onSwitchAccount,
    onRemoveAccount,
  }: Props = $props();

  let mode = $state<"offline" | "microsoft">(
    untrack(() => (account.kind === "microsoft" ? "microsoft" : "offline")),
  );
  let nickInput = $state(untrack(() => account.username));
  let clientIdInput = $state(untrack(() => account.msClientId ?? ""));
  let errorMsg = $state("");
  let saving = $state(false);
  let polling = $state(false);
  let devicePrompt = $state<DeviceCodePrompt | null>(null);
  let copiedCode = $state(false);
  let avatarFailed = $state(false);

  let previewUuid = $derived.by(() => {
    const trimmed = nickInput.trim();
    if (!trimmed || trimmed === account.username) return account.uuid;
    return deterministicBrowserUuid(trimmed);
  });

  $effect(() => {
    void nickInput;
    avatarFailed = false;
  });

  async function handleCancelPolling() {
    if (polling) {
      await cancelMicrosoftLogin().catch(() => {});
      polling = false;
    }
    devicePrompt = null;
  }

  async function handleClose() {
    if (polling) {
      await cancelMicrosoftLogin().catch(() => {});
      polling = false;
    }
    onClose();
  }

  async function handleSaveOffline(e: SubmitEvent) {
    e.preventDefault();
    errorMsg = "";
    saving = true;
    try {
      const updated = await setOfflineAccount(nickInput);
      onAccountChanged(updated);
      onClose();
    } catch (err) {
      errorMsg = err instanceof Error ? err.message : String(err);
    } finally {
      saving = false;
    }
  }

  async function handleRequestMsCode() {
    errorMsg = "";
    saving = true;
    try {
      const prompt = await startMicrosoftLogin(clientIdInput);
      devicePrompt = prompt;

      if (prompt.configured && prompt.deviceCode && prompt.clientId) {
        polling = true;
        try {
          const msaAccount = await completeMicrosoftLogin(
            prompt.clientId,
            prompt.deviceCode,
            prompt.interval,
            prompt.expiresIn,
          );
          onAccountChanged(msaAccount);
          onClose();
        } catch (pollErr) {
          errorMsg = pollErr instanceof Error ? pollErr.message : String(pollErr);
        } finally {
          polling = false;
        }
      }
    } catch (err) {
      errorMsg = err instanceof Error ? err.message : String(err);
    } finally {
      saving = false;
    }
  }

  async function copyUserCode() {
    if (!devicePrompt?.userCode) return;
    try {
      await navigator.clipboard.writeText(devicePrompt.userCode);
      copiedCode = true;
      setTimeout(() => (copiedCode = false), 1800);
    } catch {
      errorMsg = "No se pudo copiar el código al portapapeles.";
    }
  }

  async function openVerificationUrl(e: MouseEvent) {
    if (!devicePrompt?.verificationUri) return;
    if (isTauri()) {
      e.preventDefault();
      try {
        await openUrl(devicePrompt.verificationUri);
      } catch {
        window.open(devicePrompt.verificationUri, "_blank", "noopener,noreferrer");
      }
    }
  }

  function handleKeyDown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      void handleClose();
    }
  }
</script>

<svelte:window onkeydown={handleKeyDown} />

<div
  class="backdrop"
  role="presentation"
  onclick={(e) => {
    if (e.target === e.currentTarget && !polling) void handleClose();
  }}
>
  <div class="modal surface-card" role="dialog" aria-modal="true" aria-labelledby="account-modal-title">
    <header class="modal-header">
      <div class="header-with-skin">
        {#if !avatarFailed}
          <img
            src="https://mc-heads.net/avatar/{encodeURIComponent(nickInput.trim() || account.username)}/64"
            alt="Vista previa de skin"
            class="skin-preview"
            onerror={() => (avatarFailed = true)}
          />
        {:else}
          <div class="skin-preview mono" style="display:grid;place-items:center;font-weight:700;">
            {(nickInput.trim() || account.username).slice(0, 2).toUpperCase()}
          </div>
        {/if}
        <div>
          <h2 id="account-modal-title">Cuenta de Jugador</h2>
          <p class="subtitle">Alterna entre Nick Offline libre o sesión oficial Microsoft / Xbox Live.</p>
        </div>
      </div>
      <button
        id="btn-close-account-modal"
        type="button"
        class="close-btn"
        onclick={() => void handleClose()}
        aria-label="Cerrar"
      >
        ✕
      </button>
    </header>

    {#if accounts.length > 0}
      <div class="saved-accounts">
        <span class="uuid-label">Cuentas guardadas ({accounts.length})</span>
        <div class="saved-accounts-list">
          {#each accounts as acc (acc.id)}
            {@const isCurrent = acc.id === account.id}
            <div class="saved-account-row" class:current={isCurrent}>
              <button
                type="button"
                class="saved-account-btn"
                onclick={() => {
                  if (!isCurrent && !polling) onSwitchAccount(acc.id);
                }}
                disabled={polling}
              >
                <span class="mono" style="font-weight:600;">{acc.username}</span>
                <span class="badge" class:badge-emerald={acc.kind === "microsoft"}>
                  {acc.kind === "microsoft" ? "MSA" : "Offline"}
                </span>
                {#if isCurrent}
                  <span class="uuid-label" style="color:hsl(152,65%,64%);">Activa</span>
                {/if}
              </button>
              {#if accounts.length > 1}
                <button
                  type="button"
                  class="close-btn"
                  style="width:24px;height:24px;font-size:0.72rem;"
                  title="Eliminar cuenta"
                  disabled={polling}
                  onclick={() => onRemoveAccount(acc.id)}
                >
                  ✕
                </button>
              {/if}
            </div>
          {/each}
        </div>
      </div>
    {/if}

    <div class="mode-tabs" role="tablist">
      <button
        id="tab-auth-offline"
        type="button"
        role="tab"
        aria-selected={mode === "offline"}
        class="mode-tab"
        class:active={mode === "offline"}
        onclick={() => {
          mode = "offline";
          errorMsg = "";
        }}
      >
        Modo Offline (Nick libre)
      </button>
      <button
        id="tab-auth-microsoft"
        type="button"
        role="tab"
        aria-selected={mode === "microsoft"}
        class="mode-tab"
        class:active={mode === "microsoft"}
        onclick={() => {
          mode = "microsoft";
          errorMsg = "";
        }}
      >
        Microsoft / Xbox Oficial
      </button>
    </div>

    {#if mode === "offline"}
      <form class="form-body" onsubmit={handleSaveOffline}>
        <label class="field-label" for="offline-nick-input">Nombre en el juego (3–16 caracteres)</label>
        <input
          id="offline-nick-input"
          class="input-field mono"
          type="text"
          maxlength="16"
          placeholder="Ej: AmoraPlayer"
          bind:value={nickInput}
        />

        <div class="uuid-preview">
          <span class="uuid-label">
            {nickInput.trim() === account.username
              ? "UUID Offline guardado (RFC 4122 v3):"
              : "Vista previa de UUID (se genera en Rust al guardar):"}
          </span>
          <code class="mono">{previewUuid}</code>
        </div>

        {#if errorMsg}
          <p class="error-banner">{errorMsg}</p>
        {/if}

        <div class="modal-actions">
          <button type="button" class="btn-secondary" onclick={() => void handleClose()}>Cancelar</button>
          <button id="btn-save-offline-nick" type="submit" class="btn-primary" disabled={saving}>
            {saving ? "Guardando..." : "Guardar Nick"}
          </button>
        </div>
      </form>
    {:else}
      <div class="form-body">
        {#if !devicePrompt}
          <p class="ms-explainer">
            Flujo oficial completo <strong>OAuth 2.0 Device Code → Xbox Live → XSTS → Minecraft Services</strong> con renovación automática silenciosa.
          </p>

          <label class="field-label" for="ms-client-id-input">
            Azure App Client ID (opcional si ya tienes AMORA_MS_CLIENT_ID)
          </label>
          <input
            id="ms-client-id-input"
            class="input-field mono"
            type="text"
            placeholder="xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx"
            bind:value={clientIdInput}
          />

          {#if errorMsg}
            <p class="error-banner">{errorMsg}</p>
          {/if}
          <div class="modal-actions">
            <button type="button" class="btn-secondary" onclick={() => void handleClose()}>Cerrar</button>
            <button
              id="btn-start-ms-oauth"
              type="button"
              class="btn-primary"
              disabled={saving}
              onclick={handleRequestMsCode}
            >
              {saving ? "Conectando..." : "Generar código de vinculación"}
            </button>
          </div>
        {:else}
          <div class="device-code-box">
            <span class="device-label">Introduce este código en {devicePrompt.verificationUri}</span>
            {#if devicePrompt.userCode}
              <div class="code-row">
                <strong class="device-code mono">{devicePrompt.userCode}</strong>
                <button id="btn-copy-ms-code" type="button" class="btn-secondary" onclick={copyUserCode}>
                  {copiedCode ? "Copiado" : "Copiar"}
                </button>
              </div>
            {/if}
            <p class="device-note">{devicePrompt.message}</p>
            {#if polling}
              <span class="badge badge-emerald">Esperando confirmación en Microsoft...</span>
            {/if}
          </div>

          {#if errorMsg}
            <p class="error-banner">{errorMsg}</p>
          {/if}

          <div class="modal-actions">
            <button type="button" class="btn-secondary" onclick={() => void handleCancelPolling()}>
              {polling ? "Cancelar" : "Volver"}
            </button>
            <a
              class="btn-primary link-btn"
              href={devicePrompt.verificationUri}
              target="_blank"
              rel="noreferrer"
              onclick={openVerificationUrl}
            >
              Abrir microsoft.com/link
            </a>
          </div>
        {/if}
      </div>
    {/if}
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 200;
    background: hsla(160, 20%, 3%, 0.72);
    backdrop-filter: blur(6px);
    display: grid;
    place-items: center;
    padding: 20px;
  }

  .modal {
    width: 100%;
    max-width: 470px;
    padding: 22px;
    background: var(--bg-surface);
    box-shadow: var(--shadow-modal);
    display: flex;
    flex-direction: column;
    gap: 18px;
  }

  .modal-header {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 12px;
  }

  .header-with-skin {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .skin-preview {
    width: 42px;
    height: 42px;
    border-radius: 9px;
    border: 1px solid var(--border-strong);
    image-rendering: pixelated;
    background: var(--bg-canvas);
    flex-shrink: 0;
  }

  h2 {
    font-size: 1.12rem;
    font-weight: 700;
    letter-spacing: -0.02em;
  }

  .subtitle {
    font-size: 0.82rem;
    color: var(--text-secondary);
    margin-top: 2px;
  }

  .close-btn {
    width: 30px;
    height: 30px;
    border-radius: var(--radius-sm);
    color: var(--text-muted);
    display: grid;
    place-items: center;
  }

  .close-btn:hover {
    background: var(--bg-elevated);
    color: var(--text-primary);
  }

  .saved-accounts {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .saved-accounts-list {
    display: flex;
    flex-direction: column;
    gap: 5px;
    max-height: 120px;
    overflow-y: auto;
  }

  .saved-account-row {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 4px 8px;
    border-radius: var(--radius-sm);
    background: var(--bg-canvas);
    border: 1px solid var(--border-subtle);
  }

  .saved-account-row.current {
    border-color: hsla(152, 56%, 46%, 0.45);
  }

  .saved-account-btn {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 8px;
    text-align: left;
    font-size: 0.8rem;
  }

  .mode-tabs {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 6px;
    padding: 4px;
    border-radius: var(--radius-sm);
    background: var(--bg-canvas);
    border: 1px solid var(--border-subtle);
  }

  .mode-tab {
    height: 34px;
    border-radius: 6px;
    font-size: 0.82rem;
    font-weight: 600;
    color: var(--text-secondary);
    transition: background-color 140ms ease, color 140ms ease;
  }

  .mode-tab.active {
    background: var(--bg-elevated);
    color: var(--text-primary);
    box-shadow: var(--bevel-top);
  }

  .form-body {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .field-label {
    font-size: 0.8rem;
    font-weight: 600;
    color: var(--text-secondary);
  }

  .uuid-preview {
    padding: 10px 12px;
    border-radius: var(--radius-sm);
    background: var(--bg-canvas);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .uuid-label {
    font-size: 0.72rem;
    color: var(--text-muted);
  }

  .uuid-preview code {
    font-size: 0.78rem;
    color: var(--text-secondary);
  }

  .ms-explainer {
    font-size: 0.84rem;
    color: var(--text-secondary);
    line-height: 1.55;
  }

  .device-code-box {
    padding: 14px;
    border-radius: var(--radius-md);
    background: var(--bg-canvas);
    border: 1px solid var(--border-strong);
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .device-label {
    font-size: 0.76rem;
    color: var(--text-muted);
  }

  .code-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .device-code {
    font-size: 1.35rem;
    letter-spacing: 0.08em;
    color: hsl(152, 65%, 64%);
  }

  .device-note {
    font-size: 0.78rem;
    color: var(--text-secondary);
  }

  .error-banner {
    padding: 9px 12px;
    border-radius: var(--radius-sm);
    background: var(--danger-soft);
    color: hsl(4, 85%, 72%);
    font-size: 0.8rem;
  }

  .modal-actions {
    display: flex;
    justify-content: flex-end;
    gap: 10px;
    margin-top: 6px;
  }

  .link-btn {
    text-decoration: none;
    height: 38px;
    font-size: 0.85rem;
    padding: 0 16px;
  }
</style>
