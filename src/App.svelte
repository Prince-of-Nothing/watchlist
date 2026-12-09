<script lang="ts">
  import { onMount } from "svelte";
  import { AlertTriangle, RefreshCw } from "@lucide/svelte";
  import { store } from "./lib/state.svelte";
  import Sidebar from "./lib/components/Sidebar.svelte";
  import BottomNav from "./lib/components/BottomNav.svelte";
  import Toast from "./lib/components/Toast.svelte";
  import Library from "./routes/Library.svelte";
  import EntryPage from "./routes/EntryPage.svelte";
  import Imports from "./routes/Imports.svelte";
  import Devices from "./routes/Devices.svelte";
  import Settings from "./routes/Settings.svelte";

  onMount(() => {
    void store.init();
    return () => store.dispose();
  });

  function onKeydown(event: KeyboardEvent) {
    const target = event.target as HTMLElement | null;
    if (
      target?.matches("input, textarea, select, [contenteditable='true']") ||
      event.metaKey ||
      event.ctrlKey ||
      event.altKey
    ) {
      return;
    }
    if (event.key === "/") {
      const input = document.querySelector<HTMLInputElement>("input[type='search']");
      if (input) {
        event.preventDefault();
        input.focus();
      }
    }
    if (event.key.toLowerCase() === "n") {
      event.preventDefault();
      store.navigate("/entry/new");
    }
  }
</script>

<svelte:window onkeydown={onKeydown} />
<svelte:head>
  <title>Watchlist</title>
</svelte:head>

{#if store.loading}
  <div class="splash">
    <div class="splash-mark">W</div>
    <p class="serif">Watchlist</p>
    <span class="spinner"></span>
    <small>Opening the vault…</small>
  </div>
{:else if store.fatal}
  <div class="fatal">
    <AlertTriangle size={30} />
    <h1 class="serif">The vault did not open</h1>
    <p>{store.fatal}</p>
    <button type="button" onclick={() => window.location.reload()}>
      <RefreshCw size={15} /> Try again
    </button>
  </div>
{:else if store.snapshot}
  <div class="app-shell">
    <Sidebar />
    <main class="app-main">
      {#key store.route}
        {#if store.route.name === "library"}
          <Library />
        {:else if store.route.name === "entry"}
          <EntryPage id={store.route.id} />
        {:else if store.route.name === "imports"}
          <Imports />
        {:else if store.route.name === "devices"}
          <Devices />
        {:else if store.route.name === "settings"}
          <Settings />
        {/if}
      {/key}
    </main>
    <BottomNav />
  </div>
  <Toast />
  {#if store.coverProgress}
    <div class="cover-float" role="status" aria-live="polite">
      <div>
        <strong>Finding covers</strong>
        <span>{store.coverProgress.done}/{store.coverProgress.total} · {store.coverProgress.title}</span>
      </div>
      <span class="bar">
        <span
          style={`width:${(store.coverProgress.done / Math.max(1, store.coverProgress.total)) * 100}%`}
        ></span>
      </span>
    </div>
  {/if}
{:else}
  <div class="fatal">
    <h1 class="serif">Nothing to open</h1>
    <p>The library snapshot is empty. Reload the app.</p>
    <button type="button" onclick={() => window.location.reload()}>
      <RefreshCw size={15} /> Reload
    </button>
  </div>
{/if}

<style>
  .app-shell {
    display: grid;
    grid-template-columns: 248px minmax(0, 1fr);
    min-height: 100vh;
  }

  .app-main {
    width: 100%;
    max-width: 1440px;
    padding: 30px clamp(20px, 4.4vw, 64px) 60px;
    min-width: 0;
  }

  .splash,
  .fatal {
    min-height: 100vh;
    display: grid;
    place-content: center;
    justify-items: center;
    gap: 12px;
    padding: 30px;
    text-align: center;
  }

  .splash-mark {
    display: grid;
    place-items: center;
    width: 58px;
    height: 66px;
    border-radius: 5px 13px 13px 5px;
    background: var(--accent);
    color: var(--accent-ink);
    font-family: var(--font-display);
    font-size: 30px;
    font-weight: 600;
    box-shadow: inset 4px 0 0 rgba(255, 255, 255, 0.22), 0 18px 40px rgba(70, 38, 20, 0.18);
  }

  .splash p {
    margin: 0;
    font-size: 26px;
    font-weight: 500;
    letter-spacing: -0.03em;
  }

  .splash small {
    color: var(--muted);
    font-size: 11px;
  }

  .spinner {
    width: 18px;
    height: 18px;
    margin-top: 3px;
    border: 2px solid var(--line-strong);
    border-top-color: var(--accent);
    border-radius: 50%;
    animation: spin 850ms linear infinite;
  }

  @keyframes spin {
    to { transform: rotate(360deg); }
  }

  .fatal {
    color: var(--muted);
  }

  .fatal :global(svg) {
    color: var(--accent);
  }

  .fatal h1 {
    margin: 0;
    color: var(--ink);
    font-size: 36px;
    font-weight: 500;
  }

  .fatal p {
    max-width: 520px;
    margin: 0;
    font-size: 13px;
    line-height: 1.5;
    word-break: break-word;
  }

  .fatal button {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 9px 15px;
    border: 0;
    border-radius: 8px;
    background: var(--accent);
    color: var(--accent-ink);
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
  }

  .cover-float {
    position: fixed;
    right: 20px;
    bottom: 20px;
    z-index: 110;
    display: grid;
    gap: 7px;
    width: min(320px, calc(100vw - 40px));
    padding: 11px 13px;
    border: 1px solid var(--line-strong);
    border-radius: 10px;
    background: var(--surface);
    box-shadow: var(--shadow);
    color: var(--muted);
    font-size: 11px;
  }

  .cover-float div {
    display: grid;
    gap: 1px;
  }

  .cover-float strong {
    color: var(--ink);
    font-size: 11px;
  }

  .cover-float .bar {
    height: 3px;
    border-radius: 999px;
    background: var(--line);
    overflow: hidden;
  }

  .cover-float .bar span {
    display: block;
    height: 100%;
    background: var(--sage);
    transition: width 180ms ease;
  }

  @media (max-width: 960px) {
    .app-shell {
      grid-template-columns: 220px minmax(0, 1fr);
    }
  }

  @media (max-width: 820px) {
    .app-shell {
      display: block;
    }

    .app-main {
      padding: 22px 16px calc(96px + var(--safe-bottom));
    }

    .cover-float {
      right: 14px;
      bottom: calc(84px + var(--safe-bottom));
      left: 14px;
      width: auto;
    }
  }
</style>
