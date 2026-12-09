<script lang="ts">
  import {
    Download,
    Library,
    Moon,
    Settings,
    Smartphone,
    Sun,
    Wifi,
    WifiOff,
  } from "@lucide/svelte";
  import { store } from "../state.svelte";

  const route = $derived(store.route);
  const snapshot = $derived(store.snapshot);
  const dark = $derived(
    snapshot?.settings.theme === "dark" ||
      (snapshot?.settings.theme === "system" &&
        typeof window !== "undefined" &&
        window.matchMedia("(prefers-color-scheme: dark)").matches),
  );

  async function toggleTheme() {
    await store.setTheme(dark ? "light" : "dark");
  }
</script>

<aside class="sidebar">
  <a class="brand" href="#/" aria-label="Watchlist home">
    <span class="mark">W</span>
    <span class="brand-text">
      <span class="name serif">Watchlist</span>
      <span class="sub">a private shelf</span>
    </span>
  </a>

  <nav aria-label="Main navigation">
    <a class="nav-item" class:active={route.name === "library"} href="#/">
      <Library size={18} strokeWidth={1.7} />
      <span>Library</span>
      {#if store.stats.total}<span class="count">{store.stats.total}</span>{/if}
    </a>
    <a class="nav-item" class:active={route.name === "imports"} href="#/imports">
      <Download size={18} strokeWidth={1.7} />
      <span>Imports</span>
    </a>
    <a class="nav-item" class:active={route.name === "devices"} href="#/devices">
      <Smartphone size={18} strokeWidth={1.7} />
      <span>Devices</span>
      {#if snapshot?.peers.length}<span class="count">{snapshot.peers.length}</span>{/if}
    </a>
    <a class="nav-item" class:active={route.name === "settings"} href="#/settings">
      <Settings size={18} strokeWidth={1.7} />
      <span>Settings</span>
    </a>
  </nav>

  <div class="rail-stats">
    <div class="stat">
      <span class="value">{store.stats.total}</span>
      <span class="label">entries</span>
    </div>
    <div class="stat">
      <span class="value">{store.stats.inProgress}</span>
      <span class="label">active</span>
    </div>
    <div class="stat">
      <span class="value">
        {store.stats.averageRating == null ? "—" : store.stats.averageRating.toFixed(1)}
      </span>
      <span class="label">avg</span>
    </div>
  </div>

  <div class="sidebar-foot">
    <a class="sync-state" href="#/devices">
      {#if snapshot?.syncError}
        <WifiOff size={14} />
        <span>Sync issue</span>
      {:else if snapshot?.peers.length}
        <Wifi size={14} />
        <span>{snapshot.peers.length} device{snapshot.peers.length === 1 ? "" : "s"}</span>
      {:else}
        <WifiOff size={14} />
        <span>Not paired</span>
      {/if}
    </a>
    <div class="device-row">
      <span class="device-dot"></span>
      <span class="device-name">{snapshot?.device.name ?? "This device"}</span>
      <button type="button" class="theme-toggle" onclick={toggleTheme} aria-label="Toggle theme">
        {#if dark}<Sun size={15} />{:else}<Moon size={15} />{/if}
      </button>
    </div>
  </div>
</aside>

<style>
  .sidebar {
    position: sticky;
    top: 0;
    height: 100vh;
    display: flex;
    flex-direction: column;
    gap: 28px;
    padding: 26px 18px 18px;
    background: linear-gradient(180deg, var(--surface-2), var(--bg) 75%);
    border-right: 1px solid var(--line);
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 0 8px;
    color: inherit;
    text-decoration: none;
  }

  .mark {
    display: grid;
    place-items: center;
    width: 42px;
    height: 48px;
    flex: none;
    border-radius: 4px 10px 10px 4px;
    background: var(--accent);
    color: var(--accent-ink);
    font-family: var(--font-display);
    font-size: 24px;
    font-weight: 600;
    box-shadow: inset 3px 0 0 rgba(255, 255, 255, 0.22);
  }

  .brand-text {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }

  .name {
    font-size: 21px;
    font-weight: 600;
    letter-spacing: -0.02em;
  }

  .sub {
    color: var(--muted);
    font-size: 10px;
    letter-spacing: 0.1em;
    text-transform: uppercase;
  }

  nav {
    display: grid;
    gap: 3px;
  }

  .nav-item {
    display: flex;
    align-items: center;
    gap: 11px;
    padding: 10px 11px;
    border-radius: 10px;
    color: var(--ink-soft);
    font-size: 14px;
    font-weight: 500;
    text-decoration: none;
  }

  .nav-item:hover {
    background: var(--surface-2);
  }

  .nav-item.active {
    background: var(--accent-soft);
    color: var(--accent);
  }

  .count {
    margin-left: auto;
    font-size: 11px;
    font-variant-numeric: tabular-nums;
    color: var(--faint);
  }

  .nav-item.active .count {
    color: var(--accent);
  }

  .rail-stats {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 8px;
    padding: 14px 10px;
    border-top: 1px solid var(--line);
    border-bottom: 1px solid var(--line);
  }

  .stat {
    display: grid;
    gap: 1px;
  }

  .stat .value {
    font-family: var(--font-display);
    font-size: 21px;
    line-height: 1;
    color: var(--ink);
  }

  .stat .label {
    color: var(--muted);
    font-size: 10px;
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }

  .sidebar-foot {
    margin-top: auto;
    display: grid;
    gap: 10px;
  }

  .sync-state {
    display: flex;
    align-items: center;
    gap: 7px;
    color: var(--muted);
    font-size: 12px;
    text-decoration: none;
  }

  .sync-state:hover {
    color: var(--ink);
  }

  .device-row {
    display: flex;
    align-items: center;
    gap: 8px;
    padding-top: 10px;
    border-top: 1px solid var(--line);
  }

  .device-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--sage);
    flex: none;
  }

  .device-name {
    font-size: 12px;
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .theme-toggle {
    margin-left: auto;
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border: 1px solid var(--line);
    border-radius: 50%;
    background: transparent;
    color: var(--muted);
    cursor: pointer;
  }

  .theme-toggle:hover {
    color: var(--ink);
    background: var(--surface-2);
  }

  @media (max-width: 960px) {
    .sidebar {
      width: 220px;
      padding-inline: 14px;
    }
  }

  @media (max-width: 820px) {
    .sidebar {
      display: none;
    }
  }
</style>
