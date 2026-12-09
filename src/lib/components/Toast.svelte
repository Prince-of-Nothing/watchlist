<script lang="ts">
  import { AlertTriangle, Check, Info, X } from "@lucide/svelte";
  import { store } from "../state.svelte";

  const toast = $derived(store.toast);

  async function runAction() {
    const action = toast?.action;
    store.toast = null;
    await action?.run();
  }
</script>

{#if toast}
  <div class="toast" data-type={toast.type} role="status" aria-live="polite">
    <span class="icon">
      {#if toast.type === "success"}
        <Check size={15} />
      {:else if toast.type === "error"}
        <AlertTriangle size={15} />
      {:else}
        <Info size={15} />
      {/if}
    </span>
    <span class="message">{toast.message}</span>
    {#if toast.action}
      <button type="button" class="action" onclick={runAction}>{toast.action.label}</button>
    {/if}
    <button type="button" class="close" onclick={() => (store.toast = null)} aria-label="Dismiss">
      <X size={14} />
    </button>
  </div>
{/if}

<style>
  .toast {
    position: fixed;
    left: 50%;
    bottom: calc(24px + var(--safe-bottom));
    transform: translateX(-50%);
    z-index: 120;
    display: flex;
    align-items: center;
    gap: 10px;
    max-width: min(620px, calc(100vw - 32px));
    padding: 10px 12px 10px 10px;
    border-radius: 12px;
    background: var(--surface);
    color: var(--ink);
    border: 1px solid var(--line-strong);
    box-shadow: var(--shadow);
    font-size: 13px;
    animation: toast-in 180ms ease;
  }

  .icon {
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    border-radius: 50%;
    background: var(--surface-2);
    color: var(--muted);
    flex: none;
  }

  .toast[data-type="success"] .icon {
    color: var(--sage);
    background: var(--sage-soft);
  }

  .toast[data-type="error"] .icon {
    color: var(--danger);
    background: var(--accent-soft);
  }

  .message {
    flex: 1;
    line-height: 1.35;
    word-break: break-word;
  }

  .action {
    flex: none;
    border: 0;
    background: none;
    color: var(--accent);
    font: inherit;
    font-weight: 600;
    cursor: pointer;
    padding: 4px 2px;
  }

  .action:hover {
    text-decoration: underline;
  }

  .close {
    flex: none;
    border: 0;
    background: none;
    color: var(--faint);
    cursor: pointer;
    display: grid;
    place-items: center;
  }

  @keyframes toast-in {
    from { opacity: 0; transform: translate(-50%, 8px); }
  }

  @media (max-width: 820px) {
    .toast {
      bottom: calc(78px + var(--safe-bottom));
    }
  }
</style>
