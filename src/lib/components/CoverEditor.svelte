<script lang="ts">
  import { Image, Link, Search, Trash2, Upload, X } from "@lucide/svelte";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { onMount } from "svelte";
  import type { CoverCandidate, Entry } from "../types";
  import { coverUrl } from "../format";
  import { store } from "../state.svelte";
  import { api } from "../api";
  import Modal from "./Modal.svelte";

  let { entry, onclose }: { entry: Entry; onclose: () => void } = $props();

  let tab = $state<"search" | "link" | "upload">("search");
  let query = $state("");
  let candidates = $state<CoverCandidate[]>([]);
  let issues = $state<string[]>([]);
  let provider = $state("all");
  let searching = $state(false);
  let saving = $state<string | null>(null);
  let linkUrl = $state("");
  let error = $state<string | null>(null);
  let uploadName = $state("");

  const current = $derived(coverUrl(store.coverBase, entry.cover, false));
  const providers = $derived(["all", ...new Set(candidates.map((candidate) => candidate.provider))]);
  const visible = $derived(
    provider === "all"
      ? candidates
      : candidates.filter((candidate) => candidate.provider === provider),
  );

  onMount(() => {
    query = entry.title;
    void runSearch();
  });

  async function runSearch() {
    if (!query.trim()) return;
    searching = true;
    error = null;
    try {
      const result = await api.searchCovers(query.trim(), entry.kind);
      candidates = result.candidates;
      issues = result.issues;
      provider = "all";
    } catch (cause) {
      error = String(cause);
    } finally {
      searching = false;
    }
  }

  async function useCandidate(candidate: CoverCandidate) {
    saving = candidate.imageUrl;
    error = null;
    try {
      await store.setCoverCandidate(entry.id, candidate);
      onclose();
    } catch (cause) {
      error = String(cause);
    } finally {
      saving = null;
    }
  }

  async function useLink() {
    if (!linkUrl.trim()) {
      error = "Paste an image URL first.";
      return;
    }
    saving = "link";
    error = null;
    try {
      await store.setCoverUrl(entry.id, linkUrl.trim());
      onclose();
    } catch (cause) {
      error = String(cause);
    } finally {
      saving = null;
    }
  }

  async function upload(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) return;
    uploadName = file.name;
    saving = "upload";
    error = null;
    try {
      const data = await new Promise<string>((resolve, reject) => {
        const reader = new FileReader();
        reader.onload = () => resolve(String(reader.result));
        reader.onerror = () => reject(reader.error);
        reader.readAsDataURL(file);
      });
      await store.setCoverBase64(entry.id, data);
      onclose();
    } catch (cause) {
      error = String(cause);
    } finally {
      saving = null;
      input.value = "";
    }
  }

  async function remove() {
    saving = "remove";
    await store.removeCover(entry.id);
    saving = null;
    onclose();
  }
</script>

<Modal title={`Cover for ${entry.title}`} onclose={onclose} wide>
  <div class="cover-editor">
    <aside class="current">
      <div class="preview">
        {#if current}
          <img src={current} alt={`Current cover for ${entry.title}`} />
        {:else}
          <div class="empty"><Image size={26} /><span>No cover</span></div>
        {/if}
      </div>
      {#if entry.coverSource}
        <button
          type="button"
          class="source"
          onclick={() => entry.coverSource && openUrl(entry.coverSource)}
        >
          Cover source
        </button>
      {/if}
      {#if entry.cover}
        <button type="button" class="remove" onclick={remove} disabled={saving !== null}>
          <Trash2 size={14} /> Remove cover
        </button>
      {/if}
    </aside>

    <section class="picker">
      <div class="tabs" role="tablist">
        <button type="button" class:active={tab === "search"} onclick={() => (tab = "search")}>
          <Search size={15} /> Search
        </button>
        <button type="button" class:active={tab === "link"} onclick={() => (tab = "link")}>
          <Link size={15} /> Link
        </button>
        <button type="button" class:active={tab === "upload"} onclick={() => (tab = "upload")}>
          <Upload size={15} /> Upload
        </button>
      </div>

      {#if error}
        <p class="error">{error}</p>
      {/if}

      {#if tab === "search"}
        <div class="search-line">
          <input
            type="text"
            bind:value={query}
            placeholder={`Search ${entry.kind} covers…`}
            onkeydown={(event) => event.key === "Enter" && runSearch()}
          />
          <button type="button" class="send" onclick={runSearch} disabled={searching}>
            {searching ? "Searching…" : "Search"}
          </button>
        </div>
        {#if providers.length > 2}
          <div class="providers">
            {#each providers as name}
              <button
                type="button"
                class:active={provider === name}
                onclick={() => (provider = name)}
              >
                {name === "all" ? "All" : name}
              </button>
            {/each}
          </div>
        {/if}
        {#if searching}
          <div class="loading"><span class="spinner"></span> Asking cover sources…</div>
        {:else if visible.length === 0}
          <div class="no-results">
            <p>No covers found. Try a shorter title, or use the Link tab.</p>
            {#if issues.length}<p class="issues">{issues.join(" · ")}</p>{/if}
          </div>
        {:else}
          <div class="results">
            {#each visible as candidate (candidate.imageUrl)}
              <article class="candidate">
                <div class="thumb">
                  <img src={candidate.thumbUrl} alt={candidate.title} loading="lazy" />
                </div>
                <div class="candidate-meta">
                  <strong>{candidate.title}</strong>
                  <span>{candidate.provider}{candidate.subtitle ? ` · ${candidate.subtitle}` : ""}</span>
                </div>
                <button
                  type="button"
                  onclick={() => useCandidate(candidate)}
                  disabled={saving !== null}
                >
                  {saving === candidate.imageUrl ? "Saving…" : "Use"}
                </button>
              </article>
            {/each}
          </div>
        {/if}
      {:else if tab === "link"}
        <div class="link-panel">
          <p>
            Paste a direct image URL. The picture is downloaded once and stored inside
            your vault, so it keeps working offline.
          </p>
          <input
            type="url"
            bind:value={linkUrl}
            placeholder="https://example.com/poster.jpg"
            onkeydown={(event) => event.key === "Enter" && useLink()}
          />
          <button type="button" class="send" onclick={useLink} disabled={saving !== null}>
            {saving === "link" ? "Saving…" : "Use this image"}
          </button>
        </div>
      {:else}
        <div class="upload-panel">
          <p>
            Choose a JPEG, PNG, WebP or GIF. It is resized, thumbnailed and stored in
            the vault.
          </p>
          <label class="upload-button">
            <Upload size={17} />
            <span>{uploadName || "Choose an image"}</span>
            <input type="file" accept="image/*" onchange={upload} disabled={saving !== null} />
          </label>
          {#if saving === "upload"}<div class="loading"><span class="spinner"></span> Saving cover…</div>{/if}
        </div>
      {/if}
    </section>
  </div>
</Modal>

<style>
  .cover-editor {
    display: grid;
    grid-template-columns: 220px 1fr;
    gap: 24px;
  }

  .current {
    display: grid;
    gap: 9px;
    align-content: start;
  }

  .preview {
    aspect-ratio: 2 / 3;
    border-radius: 12px;
    overflow: hidden;
    border: 1px solid var(--line-strong);
    background: var(--surface-2);
  }

  .preview img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .empty {
    height: 100%;
    display: grid;
    place-items: center;
    align-content: center;
    gap: 8px;
    color: var(--faint);
    font-size: 12px;
  }

  .source {
    justify-self: start;
    border: 0;
    background: none;
    color: var(--accent);
    font-size: 11px;
    text-decoration: underline;
    cursor: pointer;
  }

  .remove {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 7px 10px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: transparent;
    color: var(--muted);
    font-size: 12px;
    cursor: pointer;
  }

  .remove:hover { color: var(--danger); }

  .picker { min-width: 0; }

  .tabs {
    display: flex;
    gap: 4px;
    margin-bottom: 14px;
    padding-bottom: 10px;
    border-bottom: 1px solid var(--line);
  }

  .tabs button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 7px 11px;
    border: 0;
    border-radius: 7px;
    background: transparent;
    color: var(--muted);
    font-size: 12px;
    cursor: pointer;
  }

  .tabs button.active {
    background: var(--accent-soft);
    color: var(--accent);
  }

  .search-line {
    display: flex;
    gap: 7px;
  }

  input[type="text"],
  input[type="url"] {
    flex: 1;
    min-width: 0;
    height: 38px;
    padding: 0 11px;
    border: 1px solid var(--line-strong);
    border-radius: 8px;
    background: var(--surface);
    color: var(--ink);
    font-size: 13px;
    outline: 0;
  }

  input:focus {
    border-color: var(--accent);
    box-shadow: 0 0 0 3px var(--accent-soft);
  }

  .send {
    padding: 0 15px;
    border: 0;
    border-radius: 8px;
    background: var(--accent);
    color: var(--accent-ink);
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
    white-space: nowrap;
  }

  .send:disabled { opacity: 0.6; cursor: wait; }

  .providers {
    display: flex;
    gap: 5px;
    flex-wrap: wrap;
    margin: 10px 0;
  }

  .providers button {
    padding: 4px 9px;
    border: 1px solid var(--line);
    border-radius: 999px;
    background: transparent;
    color: var(--muted);
    font-size: 10px;
    cursor: pointer;
  }

  .providers button.active {
    border-color: var(--accent);
    color: var(--accent);
    background: var(--accent-soft);
  }

  .loading {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 26px 0;
    color: var(--muted);
    font-size: 12px;
  }

  .spinner {
    width: 15px;
    height: 15px;
    border: 2px solid var(--line-strong);
    border-top-color: var(--accent);
    border-radius: 50%;
    animation: spin 800ms linear infinite;
  }

  @keyframes spin { to { transform: rotate(360deg); } }

  .results {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(130px, 1fr));
    gap: 10px;
    max-height: 54vh;
    overflow: auto;
    padding-right: 4px;
  }

  .candidate {
    display: grid;
    gap: 6px;
    padding: 7px;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--surface-2);
  }

  .thumb {
    aspect-ratio: 2 / 3;
    border-radius: 6px;
    overflow: hidden;
    background: var(--bg-deep);
  }

  .thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .candidate-meta {
    display: grid;
    gap: 1px;
    min-height: 32px;
  }

  .candidate-meta strong {
    font-size: 11px;
    line-height: 1.25;
    overflow: hidden;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
  }

  .candidate-meta span {
    color: var(--faint);
    font-size: 9px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .candidate button {
    padding: 5px;
    border: 1px solid var(--line-strong);
    border-radius: 6px;
    background: var(--surface);
    color: var(--ink-soft);
    font-size: 11px;
    cursor: pointer;
  }

  .candidate button:hover {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--accent-ink);
  }

  .error {
    padding: 8px 10px;
    border-radius: 8px;
    background: var(--accent-soft);
    color: var(--danger);
    font-size: 12px;
  }

  .no-results {
    padding: 24px 0;
    color: var(--muted);
    font-size: 12px;
  }

  .issues { color: var(--faint); font-size: 10px; }

  .link-panel,
  .upload-panel {
    display: grid;
    gap: 11px;
    max-width: 520px;
  }

  .link-panel p,
  .upload-panel p {
    margin: 0;
    color: var(--muted);
    font-size: 12px;
    line-height: 1.5;
  }

  .upload-button {
    display: inline-flex;
    align-items: center;
    gap: 9px;
    padding: 14px;
    border: 1px dashed var(--line-strong);
    border-radius: 10px;
    background: var(--surface-2);
    color: var(--ink-soft);
    font-size: 13px;
    cursor: pointer;
  }

  .upload-button input {
    position: absolute;
    width: 1px;
    height: 1px;
    opacity: 0;
  }

  @media (max-width: 720px) {
    .cover-editor { grid-template-columns: 1fr; }
    .current { grid-template-columns: 100px 1fr; align-items: center; }
    .preview { width: 100px; }
    .remove, .source { justify-self: start; }
    .results { grid-template-columns: repeat(auto-fill, minmax(110px, 1fr)); max-height: 46vh; }
  }
</style>
