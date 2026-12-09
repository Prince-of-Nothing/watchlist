<script lang="ts">
  import {
    Check,
    ExternalLink,
    FolderOpen,
    Image,
    Monitor,
    Moon,
    Palette,
    RefreshCw,
    ShieldCheck,
    Smartphone,
    Sun,
    Trash2,
  } from "@lucide/svelte";
  import { getVersion } from "@tauri-apps/api/app";
  import { openPath } from "@tauri-apps/plugin-opener";
  import { onMount } from "svelte";
  import { relativeTime } from "../lib/format";
  import type { Settings, SortKey, TrashEntry } from "../lib/types";
  import { store } from "../lib/state.svelte";
  import { api } from "../lib/api";

  let appVersion = $state("0.1.0");
  let nameDraft = $state("");
  let nameBusy = $state(false);
  let vaultBusy = $state(false);
  let exporting = $state<string | null>(null);
  let openingFolder = $state(false);
  let trash = $state<TrashEntry[]>([]);
  let trashBusy = $state<string | null>(null);

  const settings = $derived(store.snapshot?.settings);
  const isDesktop = $derived(store.snapshot?.platform !== "android");

  onMount(() => {
    nameDraft = store.snapshot?.device.name ?? "";
    void getVersion().then((version) => (appVersion = version)).catch(() => {});
    void loadTrash();
  });

  async function loadTrash() {
    try {
      trash = await api.listTrash();
    } catch (error) {
      store.showToast(String(error), "error");
    }
  }

  async function setRetention(days: number) {
    await patch({ trashRetentionDays: days });
    await loadTrash();
  }

  async function restoreTrash(entry: TrashEntry) {
    trashBusy = entry.id;
    try {
      await api.restoreTrashed(entry.id);
      await store.refresh();
      await loadTrash();
      store.showToast(`Restored ${entry.title}.`, "success");
    } catch (error) {
      store.showToast(String(error), "error");
    } finally {
      trashBusy = null;
    }
  }

  async function purgeTrash(entry: TrashEntry) {
    if (!window.confirm(`Delete "${entry.title}" forever? This cannot be undone.`)) return;
    trashBusy = entry.id;
    try {
      trash = await api.purgeTrashed(entry.id);
      store.showToast("Removed from trash.", "success");
    } catch (error) {
      store.showToast(String(error), "error");
    } finally {
      trashBusy = null;
    }
  }

  async function clearTrash() {
    if (!window.confirm("Empty the trash? This cannot be undone.")) return;
    trashBusy = "all";
    try {
      trash = await api.emptyTrash();
      store.showToast("Trash emptied.", "success");
    } catch (error) {
      store.showToast(String(error), "error");
    } finally {
      trashBusy = null;
    }
  }

  async function saveDeviceName() {
    if (!nameDraft.trim() || nameDraft.trim() === store.snapshot?.device.name) return;
    nameBusy = true;
    await store.setDeviceName(nameDraft.trim());
    nameBusy = false;
  }

  async function chooseVault() {
    if (!isDesktop) return;
    vaultBusy = true;
    try {
      const { open } = await import("@tauri-apps/plugin-dialog");
      const selected = await open({ directory: true, multiple: false });
      if (typeof selected !== "string") return;
      const inspection = await api.inspectVault(selected);
      if (inspection.exists === false) {
        store.showToast("That folder does not exist.", "error");
        return;
      }
      if (inspection.formatVersion != null && inspection.formatVersion > (store.snapshot?.vaultVersion ?? 1)) {
        store.showToast("That vault was made by a newer version of Watchlist.", "error");
        return;
      }
      if (!inspection.hasMarker && !inspection.isEmpty) {
        const ok = window.confirm(
          `This folder is not a Watchlist vault.\n\n${selected}\n\nOpening it will add Watchlist files alongside whatever is already there. The current vault will not be moved or deleted. Continue?`,
        );
        if (!ok) return;
      }
      await store.chooseVault(selected);
    } catch (error) {
      store.showToast(String(error), "error");
    } finally {
      vaultBusy = false;
    }
  }

  async function openVaultFolder() {
    if (!isDesktop || !store.snapshot?.vaultPath) return;
    openingFolder = true;
    try {
      await openPath(store.snapshot.vaultPath);
    } catch (error) {
      store.showToast(String(error), "error");
    } finally {
      openingFolder = false;
    }
  }

  async function exportAs(format: "csv" | "json" | "markdown") {
    exporting = format;
    await store.exportLibrary(format);
    exporting = null;
  }

  async function reload() {
    try {
      await store.refresh();
      store.showToast("Vault reloaded from disk.", "success");
    } catch (error) {
      store.showToast(String(error), "error");
    }
  }

  async function findCovers() {
    await store.fetchMissingCovers();
  }

  function patch(patch: Partial<Settings>) {
    void store.patchSettings(patch);
  }
</script>

<svelte:head><title>Settings — Watchlist</title></svelte:head>

<div class="settings">
  <header class="page-head">
    <div>
      <p class="eyebrow">The quiet controls</p>
      <h1 class="serif">Settings</h1>
      <p class="sub">Appearance, library defaults, local sync and your vault.</p>
    </div>
  </header>

  {#if settings}
    <section class="panel">
      <div class="panel-title">
        <span class="panel-icon"><Palette size={17} /></span>
        <div>
          <h2 class="serif">Appearance</h2>
          <p>Light, dark or follow the system.</p>
        </div>
      </div>

      <div class="setting-row">
        <div class="setting-label">
          <strong>Theme</strong>
          <span>The whole app updates immediately.</span>
        </div>
        <div class="segmented">
          <button type="button" class:active={settings.theme === "system"} onclick={() => store.setTheme("system")}>
            <Monitor size={14} /> System
          </button>
          <button type="button" class:active={settings.theme === "light"} onclick={() => store.setTheme("light")}>
            <Sun size={14} /> Light
          </button>
          <button type="button" class:active={settings.theme === "dark"} onclick={() => store.setTheme("dark")}>
            <Moon size={14} /> Dark
          </button>
        </div>
      </div>

      <div class="setting-row">
        <div class="setting-label">
          <strong>AMOLED black</strong>
          <span>Use true black surfaces in dark mode.</span>
        </div>
        <button
          type="button"
          class="switch"
          class:on={settings.amoled}
          role="switch"
          aria-checked={settings.amoled}
          aria-label="AMOLED black"
          onclick={() => store.setAmoled(!settings.amoled)}
        >
          <span></span>
        </button>
      </div>

      <div class="setting-row">
        <div class="setting-label">
          <strong>Accent</strong>
          <span>A small amount of colour for the shelf.</span>
        </div>
        <div class="accents">
          {#each [["vermilion", "#b4432c"], ["teal", "#2f7069"], ["plum", "#7b456d"], ["gold", "#a87a2f"]] as [key, colour]}
            <button
              type="button"
              class="accent"
              class:active={settings.accent === key}
              style={`--swatch:${colour}`}
              aria-label={`${key} accent`}
              onclick={() => store.setAccent(key as Settings["accent"])}
            >
              {#if settings.accent === key}<Check size={13} />{/if}
            </button>
          {/each}
        </div>
      </div>
    </section>

    <section class="panel">
      <div class="panel-title">
        <span class="panel-icon"><Image size={17} /></span>
        <div>
          <h2 class="serif">Library</h2>
          <p>The defaults the shelf opens with.</p>
        </div>
      </div>

      <div class="setting-row">
        <div class="setting-label">
          <strong>Default view</strong>
          <span>Grid is the cover shelf; list is denser.</span>
        </div>
        <select value={settings.defaultView} onchange={(event) => patch({ defaultView: (event.currentTarget as HTMLSelectElement).value as "grid" | "list" })}>
          <option value="grid">Grid</option>
          <option value="list">List</option>
        </select>
      </div>

      <div class="setting-row">
        <div class="setting-label">
          <strong>Default sort</strong>
          <span>Can still be changed from the library toolbar.</span>
        </div>
        <select value={settings.defaultSort} onchange={(event) => patch({ defaultSort: (event.currentTarget as HTMLSelectElement).value as SortKey })}>
          <option value="updated">Recently updated</option>
          <option value="created">Recently added</option>
          <option value="title">Title</option>
          <option value="rating">Rating</option>
          <option value="progress">Progress</option>
          <option value="status">Status</option>
        </select>
      </div>

      <div class="setting-row">
        <div class="setting-label">
          <strong>Confirm before delete</strong>
          <span>A tombstone is written either way.</span>
        </div>
        <button type="button" class="switch" class:on={settings.confirmDelete} role="switch" aria-checked={settings.confirmDelete} aria-label="Confirm before delete" onclick={() => patch({ confirmDelete: !settings.confirmDelete })}><span></span></button>
      </div>

      <div class="setting-row">
        <div class="setting-label">
          <strong>Find covers automatically</strong>
          <span>For new entries, only when the title match is confident.</span>
        </div>
        <button type="button" class="switch" class:on={settings.autoFetchCovers} role="switch" aria-checked={settings.autoFetchCovers} aria-label="Find covers automatically" onclick={() => patch({ autoFetchCovers: !settings.autoFetchCovers })}><span></span></button>
      </div>

      <div class="setting-row">
        <div class="setting-label">
          <strong>Fetch missing covers</strong>
          <span>Never overwrites a cover you chose.</span>
        </div>
        <button type="button" class="ghost" onclick={findCovers}>
          <RefreshCw size={14} /> Find missing
        </button>
      </div>
      {#if store.coverProgress}
        <div class="inline-progress">
          <span>{store.coverProgress.done}/{store.coverProgress.total} · {store.coverProgress.title}</span>
          <span class="bar"><span style={`width:${(store.coverProgress.done / Math.max(1, store.coverProgress.total)) * 100}%`}></span></span>
        </div>
      {/if}
    </section>

    <section class="panel">
      <div class="panel-title">
        <span class="panel-icon"><Smartphone size={17} /></span>
        <div>
          <h2 class="serif">Sync</h2>
          <p>Direct over the local network, no cloud account.</p>
        </div>
      </div>

      <div class="setting-row">
        <div class="setting-label">
          <strong>This device name</strong>
          <span>Shown to paired devices.</span>
        </div>
        <div class="name-row">
          <input bind:value={nameDraft} onkeydown={(event) => event.key === "Enter" && saveDeviceName()} />
          <button type="button" class="ghost" onclick={saveDeviceName} disabled={nameBusy || nameDraft.trim() === store.snapshot?.device.name}>
            Save
          </button>
        </div>
      </div>

      <div class="setting-row">
        <div class="setting-label">
          <strong>Sync while the app is open</strong>
          <span>Checks paired devices every five minutes.</span>
        </div>
        <button type="button" class="switch" class:on={settings.autoSync} role="switch" aria-checked={settings.autoSync} aria-label="Sync while the app is open" onclick={() => patch({ autoSync: !settings.autoSync })}><span></span></button>
      </div>

      <div class="setting-row">
        <div class="setting-label">
          <strong>Paired devices</strong>
          <span>{store.snapshot?.peers.length ?? 0} paired · {store.snapshot?.syncPort ? `server on ${store.snapshot.syncPort}` : "server starting"}</span>
        </div>
        <button type="button" class="ghost" onclick={() => store.navigate("/devices")}>
          Open devices <ExternalLink size={13} />
        </button>
      </div>

      <p class="footnote">
        Sync uses a six-digit pairing code and a random token. It is plain HTTP on
        your local network, so use it on a network you trust and never forward the
        sync port on a router.
      </p>
    </section>

    <section class="panel">
      <div class="panel-title">
        <span class="panel-icon"><Trash2 size={17} /></span>
        <div>
          <h2 class="serif">Recently deleted</h2>
          <p>Local copies; sync sends only the tombstone.</p>
        </div>
      </div>

      <div class="setting-row">
        <div class="setting-label">
          <strong>Keep deleted copies</strong>
          <span>Older copies are removed at startup and when this changes.</span>
        </div>
        <select
          value={settings.trashRetentionDays}
          onchange={(event) => setRetention(Number((event.currentTarget as HTMLSelectElement).value))}
        >
          <option value={0}>Forever</option>
          <option value={7}>7 days</option>
          <option value={30}>30 days</option>
          <option value={90}>90 days</option>
        </select>
      </div>

      {#if trash.length === 0}
        <p class="footnote">
          The trash is empty. Deleted entries keep a copy here until you empty it.
        </p>
      {:else}
        <div class="trash-list">
          {#each trash as entry (entry.id)}
            <div class="trash-row">
              <div class="trash-meta">
                <strong>{entry.title}</strong>
                <span>Deleted {relativeTime(entry.deletedAt)}</span>
              </div>
              <div class="trash-actions">
                <button
                  type="button"
                  class="ghost"
                  onclick={() => restoreTrash(entry)}
                  disabled={trashBusy !== null}
                >
                  Restore
                </button>
                <button
                  type="button"
                  class="ghost danger"
                  onclick={() => purgeTrash(entry)}
                  disabled={trashBusy !== null}
                >
                  Delete forever
                </button>
              </div>
            </div>
          {/each}
        </div>
        <div class="button-row">
          <button type="button" class="ghost" onclick={clearTrash} disabled={trashBusy !== null}>
            Empty trash ({trash.length})
          </button>
        </div>
      {/if}
      <p class="footnote">
        The trash lives in the vault under <code>.watchlist/trash</code> and is never synced.
        Restoring writes the entry back with a fresh timestamp.
      </p>
    </section>

    <section class="panel">
      <div class="panel-title">
        <span class="panel-icon"><FolderOpen size={17} /></span>
        <div>
          <h2 class="serif">Vault</h2>
          <p>Markdown and covers, in one portable folder.</p>
        </div>
      </div>

      <div class="vault-path">
        <code>{store.snapshot?.vaultPath}</code>
        <span>Format {store.snapshot?.vaultVersion}</span>
      </div>

      {#if store.snapshot?.vaultError}
        <p class="inline-warning">{store.snapshot.vaultError}</p>
      {/if}

      <div class="button-row">
        {#if isDesktop}
          <button type="button" class="ghost" onclick={chooseVault} disabled={vaultBusy}>
            <FolderOpen size={14} /> {vaultBusy ? "Opening…" : "Open another vault"}
          </button>
          <button type="button" class="ghost" onclick={openVaultFolder} disabled={openingFolder}>
            <ExternalLink size={14} /> Show folder
          </button>
        {/if}
        <button type="button" class="ghost" onclick={reload}>
          <RefreshCw size={14} /> Reload from disk
        </button>
      </div>

      <div class="button-row export-row">
        <span class="export-label">Export</span>
        <button type="button" class="ghost" onclick={() => exportAs("csv")} disabled={exporting !== null}>
          {exporting === "csv" ? "Writing…" : "CSV"}
        </button>
        <button type="button" class="ghost" onclick={() => exportAs("json")} disabled={exporting !== null}>
          {exporting === "json" ? "Writing…" : "JSON"}
        </button>
        <button type="button" class="ghost" onclick={() => exportAs("markdown")} disabled={exporting !== null}>
          {exporting === "markdown" ? "Copying…" : "Whole vault"}
        </button>
      </div>
      <p class="footnote">
        Exports go to {isDesktop ? "Documents/Watchlist Exports" : "the app's export folder"}.
        Opening another vault never moves or deletes the old folder.
      </p>
    </section>

    <section class="panel about">
      <div class="panel-title">
        <span class="panel-icon"><ShieldCheck size={17} /></span>
        <div>
          <h2 class="serif">About & privacy</h2>
          <p>Watchlist {appVersion} · vault format {store.snapshot?.vaultVersion}</p>
        </div>
      </div>
      <p>
        The vault is a folder of Markdown files and JPEG covers. You can read,
        copy and back it up without the app. Cover search sends the title you are
        looking for to the provider you choose; nothing else leaves the device.
        Sync only talks to paired devices on the local network. There is no account,
        telemetry or cloud.
      </p>
      <p class="ok-line"><ShieldCheck size={14} /> Your data stays in your folder.</p>
    </section>
  {/if}
</div>

<style>
  .settings { display: grid; gap: 14px; max-width: 900px; padding-bottom: 44px; }
  .page-head { margin-bottom: 4px; }
  .eyebrow { margin: 0 0 3px; color: var(--accent); font-size: 10px; font-weight: 700; letter-spacing: 0.14em; text-transform: uppercase; }
  h1 { margin: 0; font-size: clamp(34px, 4.6vw, 52px); font-weight: 500; line-height: 1; letter-spacing: -0.04em; }
  .sub { margin: 9px 0 0; color: var(--muted); font-size: 13px; }
  .panel { display: grid; gap: 0; padding: 18px; border: 1px solid var(--line); border-radius: 15px; background: var(--surface); }
  .panel-title { display: flex; align-items: flex-start; gap: 11px; margin-bottom: 12px; }
  .panel-icon { display: grid; place-items: center; width: 34px; height: 34px; border-radius: 8px; background: var(--surface-2); color: var(--accent); flex: none; }
  .panel-title h2 { margin: 0 0 2px; font-size: 24px; font-weight: 500; letter-spacing: -0.03em; }
  .panel-title p { margin: 0; color: var(--muted); font-size: 11px; }
  .setting-row { display: flex; align-items: center; justify-content: space-between; gap: 16px; padding: 12px 0; border-top: 1px solid var(--line); }
  .setting-label { display: grid; gap: 2px; min-width: 0; }
  .setting-label strong { font-size: 12px; }
  .setting-label span { color: var(--muted); font-size: 11px; line-height: 1.35; }
  .segmented { display: inline-flex; gap: 3px; padding: 3px; border: 1px solid var(--line); border-radius: 9px; background: var(--surface-2); flex: none; }
  .segmented button { display: inline-flex; align-items: center; gap: 5px; padding: 6px 9px; border: 0; border-radius: 6px; background: transparent; color: var(--muted); font-size: 11px; cursor: pointer; }
  .segmented button.active { background: var(--surface); color: var(--ink); box-shadow: 0 1px 3px rgba(30, 20, 12, 0.08); }
  .switch { width: 38px; height: 22px; padding: 2px; border: 1px solid var(--line-strong); border-radius: 999px; background: var(--surface-2); cursor: pointer; flex: none; }
  .switch span { display: block; width: 16px; height: 16px; border-radius: 50%; background: var(--muted); transition: transform 150ms ease, background 150ms ease; }
  .switch.on { background: var(--accent); border-color: var(--accent); }
  .switch.on span { transform: translateX(16px); background: var(--accent-ink); }
  .accents { display: flex; gap: 7px; }
  .accent { display: grid; place-items: center; width: 28px; height: 28px; border: 2px solid transparent; border-radius: 50%; background: var(--swatch); color: #fff; cursor: pointer; }
  .accent.active { border-color: var(--ink); outline: 2px solid var(--surface); outline-offset: -4px; }
  select { height: 33px; padding: 0 8px; border: 1px solid var(--line); border-radius: 7px; background: var(--surface-2); color: var(--ink-soft); font-size: 12px; }
  .name-row { display: flex; gap: 6px; align-items: center; }
  .name-row input { height: 33px; padding: 0 9px; border: 1px solid var(--line-strong); border-radius: 7px; background: var(--surface-2); color: var(--ink); font-size: 12px; width: 190px; }
  .ghost { display: inline-flex; align-items: center; gap: 6px; border-radius: 8px; font-size: 11px; font-weight: 600; cursor: pointer; }
  .ghost { padding: 7px 10px; border: 1px solid var(--line-strong); background: transparent; color: var(--ink-soft); }
  .ghost:hover { background: var(--surface-2); }
  .ghost:disabled { opacity: 0.55; cursor: wait; }
  .button-row { display: flex; gap: 7px; flex-wrap: wrap; padding: 10px 0 2px; border-top: 1px solid var(--line); }
  .export-row { align-items: center; border-top: 0; padding-top: 4px; }
  .export-label { color: var(--muted); font-size: 10px; text-transform: uppercase; letter-spacing: 0.06em; margin-right: 3px; }
  .vault-path { display: flex; align-items: baseline; justify-content: space-between; gap: 12px; padding: 10px 12px; border-radius: 8px; background: var(--surface-2); }
  .vault-path code { color: var(--ink-soft); font-size: 10.5px; word-break: break-all; }
  .vault-path span { color: var(--faint); font-size: 10px; white-space: nowrap; }
  .footnote { margin: 8px 0 0; color: var(--faint); font-size: 10.5px; line-height: 1.45; }
  .inline-warning { margin: 8px 0 0; padding: 8px 10px; border-radius: 7px; background: var(--gold-soft); color: var(--ink-soft); font-size: 11px; }
  .inline-progress { display: grid; gap: 5px; padding-top: 9px; border-top: 1px solid var(--line); color: var(--muted); font-size: 10px; }
  .inline-progress .bar { height: 3px; border-radius: 999px; background: var(--line); overflow: hidden; }
  .inline-progress .bar span { display: block; height: 100%; background: var(--sage); }
  .about p { margin: 0; color: var(--muted); font-size: 12px; line-height: 1.6; }
  .about .ok-line { display: flex; align-items: center; gap: 5px; color: var(--sage); margin-top: 10px; font-size: 11px; }
  .trash-list { display: grid; gap: 7px; padding: 10px 0 2px; border-top: 1px solid var(--line); }
  .trash-row { display: flex; align-items: center; justify-content: space-between; gap: 12px; padding: 9px 11px; border: 1px solid var(--line); border-radius: 9px; background: var(--surface-2); }
  .trash-meta { display: grid; gap: 2px; min-width: 0; }
  .trash-meta strong { font-size: 12.5px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .trash-meta span { color: var(--faint); font-size: 10.5px; }
  .trash-actions { display: flex; gap: 6px; flex: none; }
  @media (max-width: 700px) {
    .trash-row { align-items: flex-start; flex-direction: column; }
    .trash-actions { width: 100%; }
  }
  @media (max-width: 700px) {
    .setting-row { align-items: flex-start; flex-direction: column; gap: 8px; }
    .segmented { align-self: stretch; }
    .segmented button { flex: 1; justify-content: center; }
    .name-row { width: 100%; }
    .name-row input { flex: 1; width: auto; }
    .vault-path { display: grid; }
    .panel { padding: 14px; }
  }
</style>
