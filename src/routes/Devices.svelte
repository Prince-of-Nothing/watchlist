<script lang="ts">
  import {
    AlertTriangle,
    Check,
    Clock,
    Link,
    Monitor,
    Plus,
    RefreshCw,
    Smartphone,
    Wifi,
  } from "@lucide/svelte";
  import { onMount } from "svelte";
  import type {
    DiscoveredPeer,
    PairingSession,
    SyncLogEntry,
  } from "../lib/types";
  import { relativeTime } from "../lib/format";
  import { store } from "../lib/state.svelte";
  import Modal from "../lib/components/Modal.svelte";

  let discovered = $state<DiscoveredPeer[]>([]);
  let syncLog = $state<SyncLogEntry[]>([]);
  let scanning = $state(false);
  let deviceName = $state("");
  let nameEditing = $state(false);
  let session = $state<PairingSession | null>(null);
  let pairModal = $state<"show" | "enter" | "manual" | null>(null);
  let pairTarget = $state<DiscoveredPeer | null>(null);
  let code = $state("");
  let manualAddr = $state("");
  let manualCode = $state("");
  let pairError = $state<string | null>(null);
  let pairingBusy = $state(false);
  let syncingId = $state<string | null>(null);
  let syncingAll = $state(false);
  let now = $state(Date.now());
  let pollTimer: ReturnType<typeof setInterval> | undefined;
  let clockTimer: ReturnType<typeof setInterval> | undefined;

  const snapshot = $derived(store.snapshot);
  const peers = $derived(snapshot?.peers ?? []);
  async function restoreConflict(name: string) {
    try {
      await store.restoreConflict(name);
    } catch (error) {
      store.showToast(String(error), "error");
    }
  }

  async function deleteConflict(name: string) {
    if (!window.confirm("Delete this conflict copy forever?")) return;
    try {
      await store.deleteConflict(name);
    } catch (error) {
      store.showToast(String(error), "error");
    }
  }

  const unpaired = $derived(
    discovered.filter((peer) => !peers.some((paired) => paired.id === peer.id)),
  );
  const remaining = $derived(
    session ? Math.max(0, Math.floor((new Date(session.expiresAt).getTime() - now) / 1000)) : 0,
  );

  onMount(() => {
    deviceName = snapshot?.device.name ?? "";
    void scan();
    void loadLog();
    pollTimer = setInterval(() => void scan(), 3500);
    clockTimer = setInterval(() => (now = Date.now()), 1000);
    return () => {
      if (pollTimer) clearInterval(pollTimer);
      if (clockTimer) clearInterval(clockTimer);
    };
  });

  async function scan() {
    scanning = true;
    try {
      discovered = await store.discover();
    } finally {
      scanning = false;
    }
  }

  async function loadLog() {
    syncLog = await store.syncLog();
  }

  async function saveName() {
    if (!deviceName.trim()) return;
    await store.setDeviceName(deviceName.trim());
    nameEditing = false;
  }

  async function openPairing() {
    pairError = null;
    try {
      session = await store.startPairing();
      now = Date.now();
      pairModal = "show";
    } catch (error) {
      store.showToast(String(error), "error");
    }
  }

  async function closePairing() {
    if (pairModal === "show") {
      await store.stopPairing();
    }
    pairModal = null;
    session = null;
    code = "";
    pairError = null;
  }

  function openCodeEntry(peer: DiscoveredPeer) {
    pairTarget = peer;
    code = "";
    pairError = null;
    pairModal = "enter";
  }

  function openManual() {
    pairTarget = null;
    manualAddr = "";
    manualCode = "";
    pairError = null;
    pairModal = "manual";
  }

  async function submitCode() {
    if (!pairTarget) return;
    if (code.trim().length !== 6) {
      pairError = "Enter the six-digit code shown on the other device.";
      return;
    }
    pairingBusy = true;
    pairError = null;
    try {
      await store.pairPeer(pairTarget.addr, code.trim());
      pairModal = null;
      await scan();
    } catch (error) {
      pairError = String(error);
    } finally {
      pairingBusy = false;
    }
  }

  async function submitManual() {
    if (!manualAddr.trim() || manualCode.trim().length !== 6) {
      pairError = "Enter host:port and the six-digit code.";
      return;
    }
    pairingBusy = true;
    pairError = null;
    try {
      await store.pairPeer(manualAddr.trim(), manualCode.trim());
      pairModal = null;
      await scan();
    } catch (error) {
      pairError = String(error);
    } finally {
      pairingBusy = false;
    }
  }

  async function syncPeer(id: string) {
    syncingId = id;
    try {
      await store.syncPeer(id);
      await loadLog();
    } catch {
      // toast already shown
    } finally {
      syncingId = null;
    }
  }

  async function syncAll() {
    syncingAll = true;
    try {
      await store.syncAll();
      await loadLog();
    } catch {
      // toast already shown
    } finally {
      syncingAll = false;
    }
  }

  async function forget(id: string, name: string) {
    if (!window.confirm(`Forget ${name}? The paired token is removed from this device.`)) {
      return;
    }
    await store.forgetPeer(id);
    await loadLog();
  }

  async function copyCode() {
    if (!session) return;
    try {
      await navigator.clipboard.writeText(session.code);
      store.showToast("Pairing code copied.", "success");
    } catch {
      store.showToast("Copy failed; read the code from the screen.", "info");
    }
  }

  function minutes(seconds: number) {
    const value = Math.max(0, seconds);
    return `${Math.floor(value / 60)}:${String(value % 60).padStart(2, "0")}`;
  }
</script>

<svelte:head><title>Devices — Watchlist</title></svelte:head>

<div class="devices">
  <header class="page-head">
    <div>
      <p class="eyebrow">Local network</p>
      <h1 class="serif">Devices</h1>
      <p class="sub">
        Pair two devices on the same Wi-Fi, then sync the Markdown vault directly.
        Nothing is sent to a server.
      </p>
    </div>
    <button type="button" class="primary" onclick={openPairing}>
      <Plus size={16} /> Pair a device
    </button>
  </header>

  {#if snapshot?.syncError}
    <div class="notice warn"><AlertTriangle size={15} /> {snapshot.syncError}</div>
  {/if}

  <section class="device-card">
    <div class="device-icon"><Monitor size={24} strokeWidth={1.5} /></div>
    <div class="device-text">
      <p class="eyebrow">This device</p>
      {#if nameEditing}
        <div class="name-edit">
          <input bind:value={deviceName} onkeydown={(event) => event.key === "Enter" && saveName()} />
          <button type="button" class="mini" onclick={saveName}><Check size={13} /> Save</button>
          <button type="button" class="mini" onclick={() => { nameEditing = false; deviceName = snapshot?.device.name ?? ""; }}>Cancel</button>
        </div>
      {:else}
        <h2 class="serif">{snapshot?.device.name ?? "This device"}</h2>
      {/if}
      <p class="muted">
        Fingerprint <code>{snapshot?.device.id.slice(0, 8)}</code>
        · Sync port <code>{snapshot?.syncPort || "starting"}</code>
      </p>
    </div>
    <div class="device-state">
      {#if snapshot?.syncPort}
        <span class="ready"><Wifi size={13} /> Discoverable</span>
      {:else}
        <span class="waiting"><Clock size={13} /> Starting</span>
      {/if}
      <button type="button" class="link-button" onclick={() => (nameEditing = true)}>Rename</button>
    </div>
  </section>

  <section class="panel">
    <div class="panel-head">
      <div>
        <p class="eyebrow">Nearby</p>
        <h2 class="serif">On this network</h2>
      </div>
      <button type="button" class="icon-btn" onclick={scan} disabled={scanning} aria-label="Scan again">
        <RefreshCw size={16} class={scanning ? "spin" : ""} />
      </button>
    </div>
    <p class="hint">
      The other device must have Watchlist open on the same Wi-Fi. If discovery is
      blocked, add it with its address and pairing code below.
    </p>

    {#if unpaired.length === 0}
      <p class="empty-line">
        {scanning ? "Searching…" : "No unpaired devices seen yet."}
      </p>
    {:else}
      <div class="peer-list">
        {#each unpaired as peer (peer.id)}
          <article class="peer">
            <div class="peer-icon"><Smartphone size={18} /></div>
            <div class="peer-text">
              <strong>{peer.name}</strong>
              <span>{peer.addr}</span>
            </div>
            <button type="button" class="mini primary-mini" onclick={() => openCodeEntry(peer)}>
              <Link size={13} /> Enter code
            </button>
          </article>
        {/each}
      </div>
    {/if}

    <div class="manual-row">
      <button type="button" class="ghost" onclick={openManual}>
        <Plus size={14} /> Add by address
      </button>
      {#if peers.length}
        <button type="button" class="ghost" onclick={syncAll} disabled={syncingAll}>
          <RefreshCw size={14} class={syncingAll ? "spin" : ""} /> Sync all
        </button>
      {/if}
    </div>
  </section>

  <section class="panel">
    <div class="panel-head">
      <div>
        <p class="eyebrow">Paired</p>
        <h2 class="serif">Your devices</h2>
      </div>
      <span class="count">{peers.length}</span>
    </div>

    {#if peers.length === 0}
      <p class="empty-line">
        No paired devices yet. Pairing needs both apps open; the code is valid for two minutes.
      </p>
    {:else}
      <div class="paired-list">
        {#each peers as peer (peer.id)}
          <article class="paired">
            <div class="peer-icon"><Smartphone size={18} /></div>
            <div class="peer-text">
              <strong>{peer.name}</strong>
              <span>{peer.addr ?? "address unknown"} · last sync {relativeTime(peer.lastSync)}</span>
            </div>
            <div class="paired-actions">
              <button type="button" class="mini primary-mini" onclick={() => syncPeer(peer.id)} disabled={syncingId !== null || syncingAll}>
                <RefreshCw size={13} class={syncingId === peer.id ? "spin" : ""} />
                {syncingId === peer.id ? "Syncing…" : "Sync"}
              </button>
              <button type="button" class="mini" onclick={() => forget(peer.id, peer.name)}>Forget</button>
            </div>
          </article>
        {/each}
      </div>
    {/if}
  </section>

  {#if snapshot?.conflicts.length}
    <section class="panel">
      <div class="panel-head">
        <div>
          <p class="eyebrow">Recovery</p>
          <h2 class="serif">Conflicts</h2>
        </div>
        <span class="count">{snapshot.conflicts.length}</span>
      </div>
      <p class="hint">
        When both devices changed the same entry, the version that lost last-writer-wins
        is kept here. Nothing is lost silently.
      </p>
      <div class="conflict-list">
        {#each snapshot.conflicts as conflict}
          <details>
            <summary>
              <span>{conflict.name}</span>
              <span>{relativeTime(conflict.modifiedAt)}</span>
            </summary>
            <pre>{conflict.preview || "The conflict copy is empty."}</pre>
            <div class="conflict-actions">
              <button type="button" class="ghost" onclick={() => restoreConflict(conflict.name)}>
                Restore version
              </button>
              <button
                type="button"
                class="ghost danger"
                onclick={() => deleteConflict(conflict.name)}
              >
                Delete copy
              </button>
            </div>
            <code>{conflict.path}</code>
          </details>
        {/each}
      </div>
    </section>
  {/if}

  <section class="panel">
    <div class="panel-head">
      <div>
        <p class="eyebrow">History</p>
        <h2 class="serif">Recent syncs</h2>
      </div>
      <span class="count">{syncLog.length}</span>
    </div>
    {#if syncLog.length === 0}
      <p class="empty-line">No sync history yet.</p>
    {:else}
      <div class="log-list">
        {#each syncLog.slice(0, 25) as entry}
          <article class="log-entry" class:error={entry.error}>
            <span class="log-time">{relativeTime(entry.at)}</span>
            <strong>{entry.peerName}</strong>
            <span class="log-counts">
              {entry.pulled} in · {entry.pushed} out
              {#if entry.deleted}· {entry.deleted} deleted{/if}
              {#if entry.conflicts}· {entry.conflicts} conflict(s){/if}
            </span>
            {#if entry.error}<span class="log-error">{entry.error}</span>{/if}
          </article>
        {/each}
      </div>
    {/if}
  </section>

  {#if pairModal === "show" && session}
    <Modal title="Pair this device" onclose={closePairing}>
      <div class="pair-show">
        <p class="hint">On the other device, open Devices, choose this device and enter this code.</p>
        <button type="button" class="code" onclick={copyCode} title="Copy code">{session.code}</button>
        <p class="countdown">Expires in {minutes(remaining)}</p>
        <p class="small-note">
          Pairing is one-time. Both devices must be on the same local network and the
          app must stay open.
        </p>
      </div>
    </Modal>
  {:else if pairModal === "enter" && pairTarget}
    <Modal title={`Pair with ${pairTarget.name}`} onclose={closePairing}>
      <div class="pair-enter">
        <p class="hint">Enter the six-digit code shown on <strong>{pairTarget.name}</strong>.</p>
        <input
          type="text"
          inputmode="numeric"
          autocomplete="one-time-code"
          enterkeyhint="done"
          maxlength="6"
          bind:value={code}
          placeholder="000000"
          onkeydown={(event) => event.key === "Enter" && submitCode()}
        />
        {#if pairError}<p class="error">{pairError}</p>{/if}
        <button type="button" class="primary" onclick={submitCode} disabled={pairingBusy}>
          {pairingBusy ? "Pairing…" : "Pair device"}
        </button>
      </div>
    </Modal>
  {:else if pairModal === "manual"}
    <Modal title="Add a device by address" onclose={closePairing}>
      <div class="pair-enter">
        <p class="hint">
          Use this if broadcast discovery is blocked. The other device shows its
          address and code on the Devices page.
        </p>
        <label>
          <span>Address</span>
          <input bind:value={manualAddr} placeholder="192.168.1.20:47830" />
        </label>
        <label>
          <span>Six-digit code</span>
          <input
            type="text"
            inputmode="numeric"
            autocomplete="one-time-code"
            enterkeyhint="done"
            maxlength="6"
            bind:value={manualCode}
            placeholder="000000"
            onkeydown={(event) => event.key === "Enter" && submitManual()}
          />
        </label>
        {#if pairError}<p class="error">{pairError}</p>{/if}
        <button type="button" class="primary" onclick={submitManual} disabled={pairingBusy}>
          {pairingBusy ? "Pairing…" : "Pair device"}
        </button>
      </div>
    </Modal>
  {/if}
</div>

<style>
  .devices { display: grid; gap: 16px; padding-bottom: 40px; }
  .page-head { display: flex; justify-content: space-between; align-items: flex-end; gap: 18px; }
  .eyebrow { margin: 0 0 3px; color: var(--accent); font-size: 10px; font-weight: 700; letter-spacing: 0.14em; text-transform: uppercase; }
  h1 { margin: 0; font-size: clamp(34px, 4.6vw, 52px); font-weight: 500; line-height: 1; letter-spacing: -0.04em; }
  .sub { margin: 9px 0 0; max-width: 620px; color: var(--muted); font-size: 13px; line-height: 1.5; }
  .primary, .ghost, .mini {
    display: inline-flex; align-items: center; gap: 6px; border-radius: 8px;
    font-size: 12px; font-weight: 600; cursor: pointer;
  }
  .primary { padding: 9px 15px; border: 0; background: var(--accent); color: var(--accent-ink); }
  .primary:hover { background: var(--accent-hover); }
  .primary:disabled { opacity: 0.6; cursor: wait; }
  .ghost { padding: 8px 11px; border: 1px solid var(--line-strong); background: transparent; color: var(--ink-soft); }
  .ghost:hover { background: var(--surface-2); }
  .mini { padding: 6px 9px; border: 1px solid var(--line); background: var(--surface-2); color: var(--muted); font-weight: 500; }
  .mini:hover { color: var(--ink); }
  .primary-mini { border-color: transparent; background: var(--accent-soft); color: var(--accent); }
  .icon-btn { display: grid; place-items: center; width: 34px; height: 34px; border: 1px solid var(--line); border-radius: 8px; background: var(--surface-2); color: var(--muted); cursor: pointer; }
  .icon-btn:hover { color: var(--ink); }
  .notice { padding: 10px 13px; border-radius: 10px; font-size: 12px; display: flex; align-items: center; gap: 8px; }
  .notice.warn { background: var(--gold-soft); color: var(--ink-soft); border: 1px solid color-mix(in srgb, var(--gold) 28%, transparent); }
  .device-card { display: flex; align-items: center; gap: 15px; padding: 18px; border: 1px solid var(--line); border-radius: 15px; background: var(--surface); }
  .device-icon { display: grid; place-items: center; width: 50px; height: 50px; border-radius: 12px; background: var(--surface-2); color: var(--accent); flex: none; }
  .device-text { flex: 1; min-width: 0; }
  .device-text h2 { margin: 0 0 2px; font-size: 26px; font-weight: 500; letter-spacing: -0.03em; }
  .device-text .muted { margin: 0; color: var(--muted); font-size: 11px; }
  .device-text code { font-size: 10px; color: var(--faint); }
  .device-state { display: grid; justify-items: end; gap: 6px; }
  .ready, .waiting { display: inline-flex; align-items: center; gap: 5px; padding: 4px 8px; border-radius: 999px; font-size: 10px; font-weight: 600; }
  .ready { background: var(--sage-soft); color: var(--sage); }
  .waiting { background: var(--gold-soft); color: var(--gold); }
  .link-button { border: 0; background: none; color: var(--muted); font-size: 10px; text-decoration: underline; cursor: pointer; }
  .name-edit { display: flex; align-items: center; gap: 6px; }
  .name-edit input { height: 35px; padding: 0 10px; border: 1px solid var(--line-strong); border-radius: 7px; background: var(--surface-2); color: var(--ink); font-size: 13px; outline: 0; }
  .panel { display: grid; gap: 12px; padding: 18px; border: 1px solid var(--line); border-radius: 15px; background: var(--surface); }
  .panel-head { display: flex; align-items: flex-start; justify-content: space-between; gap: 12px; }
  .panel-head h2 { margin: 0; font-size: 26px; font-weight: 500; letter-spacing: -0.03em; }
  .count { color: var(--faint); font-size: 12px; font-variant-numeric: tabular-nums; }
  .hint { margin: 0; color: var(--muted); font-size: 12px; line-height: 1.5; }
  .empty-line { margin: 0; padding: 14px 0; color: var(--faint); font-size: 12px; }
  .peer-list, .paired-list { display: grid; gap: 5px; }
  .peer, .paired { display: flex; align-items: center; gap: 11px; padding: 9px 10px; border: 1px solid var(--line); border-radius: 9px; background: var(--surface-2); }
  .peer-icon { display: grid; place-items: center; width: 32px; height: 32px; border-radius: 8px; background: var(--surface); color: var(--muted); flex: none; }
  .peer-text { flex: 1; display: grid; gap: 1px; min-width: 0; }
  .peer-text strong { font-size: 12px; }
  .peer-text span { color: var(--muted); font-size: 10px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .paired-actions { display: flex; gap: 5px; flex-wrap: wrap; justify-content: flex-end; }
  .manual-row { display: flex; gap: 8px; flex-wrap: wrap; }
  .conflict-list { display: grid; gap: 5px; }
  .conflict-actions { display: flex; gap: 6px; padding: 2px 0 6px; }
  .conflict-actions .danger { color: var(--danger); }
  details { border: 1px solid var(--line); border-radius: 8px; background: var(--surface-2); padding: 8px 10px; }
  summary { display: flex; justify-content: space-between; gap: 10px; cursor: pointer; font-size: 11px; color: var(--ink-soft); }
  summary span:last-child { color: var(--faint); font-size: 10px; }
  pre { margin: 8px 0 4px; padding: 8px; border-radius: 6px; background: var(--bg); color: var(--ink-soft); font-size: 10px; white-space: pre-wrap; max-height: 160px; overflow: auto; }
  details code { color: var(--faint); font-size: 9px; word-break: break-all; }
  .log-list { display: grid; gap: 1px; }
  .log-entry { display: grid; grid-template-columns: 90px 0.7fr 2fr; align-items: baseline; gap: 8px; padding: 6px 2px; border-bottom: 1px solid var(--line); font-size: 11px; }
  .log-entry:last-child { border-bottom: 0; }
  .log-time { color: var(--faint); font-size: 10px; }
  .log-entry strong { font-size: 11px; }
  .log-counts { color: var(--muted); font-size: 10px; }
  .log-error { grid-column: 2 / -1; color: var(--danger); font-size: 10px; }
  .log-entry.error { background: color-mix(in srgb, var(--danger) 6%, transparent); }
  .pair-show, .pair-enter { display: grid; gap: 14px; }
  .code { border: 0; background: var(--surface-2); color: var(--accent); border-radius: 12px; padding: 16px 20px; font-family: var(--font-display); font-size: 46px; letter-spacing: 0.2em; cursor: pointer; }
  .countdown { margin: 0; color: var(--muted); font-size: 12px; text-align: center; }
  .small-note { margin: 0; color: var(--faint); font-size: 11px; line-height: 1.45; }
  .pair-enter label { display: grid; gap: 4px; }
  .pair-enter label span { color: var(--muted); font-size: 10px; text-transform: uppercase; letter-spacing: 0.06em; }
  .pair-enter input { height: 44px; padding: 0 12px; border: 1px solid var(--line-strong); border-radius: 8px; background: var(--surface-2); color: var(--ink); font-size: 20px; letter-spacing: 0.2em; outline: 0; }
  .pair-enter input:focus { border-color: var(--accent); box-shadow: 0 0 0 3px var(--accent-soft); }
  .error { margin: 0; padding: 8px 10px; border-radius: 7px; background: var(--accent-soft); color: var(--danger); font-size: 11px; }
  @media (max-width: 680px) {
    .page-head { align-items: center; }
    .page-head .primary { font-size: 0; gap: 0; padding: 10px; }
    .device-card { align-items: flex-start; }
    .device-state { align-items: flex-end; }
    .log-entry { grid-template-columns: 70px 1fr; }
    .log-counts { grid-column: 2; }
    .paired { flex-wrap: wrap; }
    .paired-actions { width: 100%; justify-content: flex-end; }
  }
</style>
