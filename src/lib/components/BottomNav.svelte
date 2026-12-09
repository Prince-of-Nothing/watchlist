<script lang="ts">
  import { Download, Library, Settings, Smartphone } from "@lucide/svelte";
  import { store } from "../state.svelte";

  const route = $derived(store.route);
</script>

<nav class="bottom-nav" aria-label="Main navigation">
  <a class:active={route.name === "library"} href="#/">
    <Library size={20} strokeWidth={1.7} />
    <span>Library</span>
  </a>
  <a class:active={route.name === "imports"} href="#/imports">
    <Download size={20} strokeWidth={1.7} />
    <span>Imports</span>
  </a>
  <a class:active={route.name === "devices"} href="#/devices">
    <Smartphone size={20} strokeWidth={1.7} />
    <span>Devices</span>
  </a>
  <a class:active={route.name === "settings"} href="#/settings">
    <Settings size={20} strokeWidth={1.7} />
    <span>Settings</span>
  </a>
</nav>

<style>
  .bottom-nav {
    display: none;
  }

  @media (max-width: 820px) {
    .bottom-nav {
      position: fixed;
      left: 0;
      right: 0;
      bottom: 0;
      z-index: 40;
      display: flex;
      justify-content: space-around;
      padding: 8px 10px calc(8px + var(--safe-bottom));
      background: color-mix(in srgb, var(--surface) 94%, transparent);
      border-top: 1px solid var(--line);
      backdrop-filter: blur(16px);
    }

    a {
      display: flex;
      flex-direction: column;
      align-items: center;
      gap: 3px;
      min-width: 62px;
      padding: 5px 10px;
      border-radius: 9px;
      color: var(--muted);
      font-size: 10px;
      font-weight: 500;
      text-decoration: none;
    }

    a.active {
      color: var(--accent);
      background: var(--accent-soft);
    }
  }
</style>
