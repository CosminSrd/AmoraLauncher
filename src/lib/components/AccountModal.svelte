<script lang="ts">
  import { onMount, untrack } from "svelte";
  import {
    clearLocalSkin,
    completeMicrosoftLogin,
    getLocalSkin,
    loginYggdrasil,
    saveLocalSkin,
    setLocalSkinModel,
    setOfflineAccount,
    startMicrosoftLogin,
  } from "../ipc";
  import type { Account, DeviceCodePrompt, LocalSkinSummary } from "../types";

  interface Props {
    account: Account;
    onClose: () => void;
    onAccountChanged: (account: Account) => void;
  }

  let { account, onClose, onAccountChanged }: Props = $props();

  let mode = $state<"offline" | "microsoft" | "yggdrasil">(
    untrack(() =>
      account.kind === "microsoft"
        ? "microsoft"
        : account.kind === "yggdrasil"
          ? "yggdrasil"
          : "offline",
    ),
  );
  let nickInput = $state(untrack(() => account.username));
  let clientIdInput = $state(untrack(() => account.msClientId ?? ""));
  let yggUrlInput = $state(
    untrack(() => account.yggdrasilUrl ?? "http://127.0.0.1:8090"),
  );
  let yggUserInput = $state(untrack(() => account.username));
  let yggPassInput = $state("");
  let localSkin = $state<LocalSkinSummary>({
    hasSkin: false,
    hasCape: false,
    skinModel: "classic",
    skinDataUrl: null,
    capeDataUrl: null,
  });
  let skinStatus = $state("");
  let errorMsg = $state("");
  let saving = $state(false);
  let polling = $state(false);
  let devicePrompt = $state<DeviceCodePrompt | null>(null);
  let copiedCode = $state(false);

  onMount(async () => {
    try {
      localSkin = await getLocalSkin();
    } catch {
      // ignore in browser preview
    }
  });

  function readFileAsDataUrl(file: File): Promise<string> {
    return new Promise((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(String(reader.result ?? ""));
      reader.onerror = () => reject(new Error("No se pudo leer el archivo PNG."));
      reader.readAsDataURL(file);
    });
  }

  async function handleLocalTextureUpload(kind: "skin" | "cape", files: FileList | null) {
    const file = files?.[0];
    if (!file) return;
    errorMsg = "";
    skinStatus = "";
    try {
      const dataUrl = await readFileAsDataUrl(file);
      localSkin = await saveLocalSkin(kind, dataUrl, localSkin.skinModel);
      skinStatus =
        kind === "skin"
          ? "Skin guardada. Se aplicará automáticamente al pulsar Jugar."
          : "Capa guardada. Se aplicará automáticamente al pulsar Jugar.";
    } catch (err) {
      errorMsg = err instanceof Error ? err.message : String(err);
    }
  }

  async function handleLocalModel(model: "classic" | "slim") {
    errorMsg = "";
    try {
      localSkin = await setLocalSkinModel(model);
      skinStatus = `Modelo cambiado a ${model === "slim" ? "Alex (Slim)" : "Steve (Clásico)"}.`;
    } catch (err) {
      errorMsg = err instanceof Error ? err.message : String(err);
    }
  }

  async function handleClearTexture(kind: "skin" | "cape") {
    errorMsg = "";
    try {
      localSkin = await clearLocalSkin(kind);
      skinStatus = kind === "skin" ? "Skin personalizada quitada." : "Capa quitada.";
    } catch (err) {
      errorMsg = err instanceof Error ? err.message : String(err);
    }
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

  async function handleLoginYggdrasil(e: SubmitEvent) {
    e.preventDefault();
    errorMsg = "";
    saving = true;
    try {
      const updated = await loginYggdrasil(yggUrlInput, yggUserInput, yggPassInput);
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
    await navigator.clipboard.writeText(devicePrompt.userCode);
    copiedCode = true;
    setTimeout(() => (copiedCode = false), 1800);
  }
</script>

<div
  class="backdrop"
  role="presentation"
  onclick={(e) => {
    if (e.target === e.currentTarget && !polling) onClose();
  }}
>
  <div class="modal surface-card" role="dialog" aria-modal="true" aria-labelledby="account-modal-title">
    <header class="modal-header">
      <div class="header-with-skin">
        <img
          src={localSkin.skinDataUrl && mode === "offline"
            ? localSkin.skinDataUrl
            : `https://mc-heads.net/avatar/${encodeURIComponent(nickInput.trim() || account.username)}/64`}
          alt="Vista previa de skin"
          class="skin-preview"
        />
        <div>
          <h2 id="account-modal-title">Cuenta y Skin</h2>
          <p class="subtitle">Cambia tu nick, sube tu skin/capa local en 1 clic o inicia sesión.</p>
        </div>
      </div>
      <button id="btn-close-account-modal" type="button" class="close-btn" onclick={onClose} aria-label="Cerrar">
        ✕
      </button>
    </header>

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
        Offline + Mi Skin
      </button>
      <button
        id="tab-auth-yggdrasil"
        type="button"
        role="tab"
        aria-selected={mode === "yggdrasil"}
        class="mode-tab"
        class:active={mode === "yggdrasil"}
        onclick={() => {
          mode = "yggdrasil";
          errorMsg = "";
        }}
      >
        Servidor AmoraSkins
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
        Microsoft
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

        <div class="local-skin-card">
          <div class="local-skin-head">
            <span class="field-label">Mi Skin y Capa (integrado, sin cuentas ni servidores)</span>
            {#if localSkin.hasSkin || localSkin.hasCape}
              <span class="badge badge-emerald">Activa al jugar</span>
            {/if}
          </div>

          <div class="local-skin-actions">
            <label class="btn-secondary upload-btn">
              {localSkin.hasSkin ? "Cambiar Skin PNG" : "Subir Skin PNG"}
              <input
                type="file"
                accept="image/png"
                hidden
                onchange={(e) =>
                  handleLocalTextureUpload("skin", (e.currentTarget as HTMLInputElement).files)}
              />
            </label>
            <label class="btn-secondary upload-btn">
              {localSkin.hasCape ? "Cambiar Capa PNG" : "Subir Capa PNG"}
              <input
                type="file"
                accept="image/png"
                hidden
                onchange={(e) =>
                  handleLocalTextureUpload("cape", (e.currentTarget as HTMLInputElement).files)}
              />
            </label>
            <button
              type="button"
              class="btn-secondary"
              class:active-model={localSkin.skinModel === "classic"}
              onclick={() => handleLocalModel("classic")}
            >
              Steve
            </button>
            <button
              type="button"
              class="btn-secondary"
              class:active-model={localSkin.skinModel === "slim"}
              onclick={() => handleLocalModel("slim")}
            >
              Alex
            </button>
            {#if localSkin.hasSkin}
              <button type="button" class="btn-secondary" onclick={() => handleClearTexture("skin")}>
                Quitar Skin
              </button>
            {/if}
            {#if localSkin.hasCape}
              <button type="button" class="btn-secondary" onclick={() => handleClearTexture("cape")}>
                Quitar Capa
              </button>
            {/if}
          </div>

          {#if skinStatus}
            <p class="skin-ok">{skinStatus}</p>
          {/if}
        </div>

        <div class="uuid-preview">
          <span class="uuid-label">UUID Offline estándar (RFC 4122 v3):</span>
          <code class="mono">{account.uuid}</code>
        </div>

        {#if errorMsg}
          <p class="error-banner">{errorMsg}</p>
        {/if}

        <div class="modal-actions">
          <button type="button" class="btn-secondary" onclick={onClose}>Cancelar</button>
          <button id="btn-save-offline-nick" type="submit" class="btn-primary" disabled={saving}>
            {saving ? "Guardando..." : "Guardar Nick"}
          </button>
        </div>
      </form>
    {:else if mode === "yggdrasil"}
      <form class="form-body" onsubmit={handleLoginYggdrasil}>
        <p class="ms-explainer">
          Conecta tu cuenta de <strong>AmoraSkins</strong> (o cualquier servidor Yggdrasil). Al pulsar Jugar, AmoraLauncher descarga e inyecta <code>authlib-injector.jar</code> automáticamente para ver tus skins y capas 3D dentro del juego.
        </p>

        <label class="field-label" for="ygg-url-input">URL del servidor AmoraSkins</label>
        <input
          id="ygg-url-input"
          class="input-field mono"
          type="text"
          required
          placeholder="http://127.0.0.1:8090"
          bind:value={yggUrlInput}
        />

        <label class="field-label" for="ygg-user-input">Usuario</label>
        <input
          id="ygg-user-input"
          class="input-field mono"
          type="text"
          required
          placeholder="Tu nombre en AmoraSkins"
          bind:value={yggUserInput}
        />

        <label class="field-label" for="ygg-pass-input">Contraseña</label>
        <input
          id="ygg-pass-input"
          class="input-field"
          type="password"
          required
          placeholder="••••••••"
          bind:value={yggPassInput}
        />

        {#if errorMsg}
          <p class="error-banner">{errorMsg}</p>
        {/if}

        <div class="modal-actions">
          <button type="button" class="btn-secondary" onclick={onClose}>Cancelar</button>
          <button id="btn-login-yggdrasil" type="submit" class="btn-primary" disabled={saving}>
            {saving ? "Conectando..." : "Iniciar sesión en AmoraSkins"}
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
            <button type="button" class="btn-secondary" onclick={onClose}>Cerrar</button>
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
            <button type="button" class="btn-secondary" onclick={() => (devicePrompt = null)}>
              Volver
            </button>
            <a
              class="btn-primary link-btn"
              href={devicePrompt.verificationUri}
              target="_blank"
              rel="noreferrer"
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

  .local-skin-card {
    padding: 12px;
    border-radius: var(--radius-sm);
    background: var(--bg-canvas);
    border: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .local-skin-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    flex-wrap: wrap;
  }

  .local-skin-actions {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }

  .upload-btn {
    cursor: pointer;
    display: inline-flex;
    align-items: center;
  }

  .active-model {
    border-color: var(--accent-emerald);
    color: var(--accent-emerald);
  }

  .skin-ok {
    font-size: 0.78rem;
    color: var(--accent-emerald);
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
