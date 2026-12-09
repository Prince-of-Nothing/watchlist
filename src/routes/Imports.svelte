<script lang="ts">
  import {
    BookOpen,
    Check,
    ChevronRight,
    FileJson,
    FileText,
    Film,
    FolderOpen,
    Tv,
    Upload,
    X,
  } from "@lucide/svelte";
  import type {
    ImportPreview,
    ImportReport,
    ImportSource,
    Status,
  } from "../lib/types";
  import { STATUS_LABELS } from "../lib/types";
  import { store } from "../lib/state.svelte";
  import { api } from "../lib/api";

  interface SourceOption {
    id: ImportSource;
    label: string;
    blurb: string;
    mode: "username" | "file" | "folder";
    accept?: string;
    hint: string;
    icon: typeof Tv;
  }

  const sources: SourceOption[] = [
    {
      id: "anilist",
      label: "AniList",
      blurb: "Anime and manga from a public profile",
      mode: "username",
      hint: "Enter the AniList username whose lists you want to bring over.",
      icon: Tv,
    },
    {
      id: "mal_xml",
      label: "MyAnimeList",
      blurb: "The XML export from MAL",
      mode: "file",
      accept: ".xml,application/xml,text/xml",
      hint: "Upload the XML file from MAL → Profile → Export/Import.",
      icon: FileText,
    },
    {
      id: "kitsu",
      label: "Kitsu",
      blurb: "Anime and manga from a public profile",
      mode: "username",
      hint: "Enter the Kitsu username whose library you want to import.",
      icon: Tv,
    },
    {
      id: "letterboxd_csv",
      label: "Letterboxd",
      blurb: "Watched, watchlist and ratings CSV",
      mode: "file",
      accept: ".csv,text/csv",
      hint: "Upload watched.csv, watchlist.csv or ratings.csv. The filename decides watched vs planned.",
      icon: Film,
    },
    {
      id: "netflix_csv",
      label: "Netflix",
      blurb: "Viewing activity CSV from Account → Viewing activity",
      mode: "file",
      accept: ".csv,text/csv",
      hint: "Upload the Viewing activity CSV from Netflix. Titles with ': Season ' are detected as series; all rows are watched.",
      icon: Film,
    },
    {
      id: "goodreads_csv",
      label: "Goodreads",
      blurb: "The Goodreads library export",
      mode: "file",
      accept: ".csv,text/csv",
      hint: "Upload the CSV from Goodreads → My Books → Import and export.",
      icon: BookOpen,
    },
    {
      id: "storygraph_csv",
      label: "StoryGraph",
      blurb: "The StoryGraph library export",
      mode: "file",
      accept: ".csv,text/csv",
      hint: "Upload the StoryGraph CSV export. Read statuses and star ratings map automatically.",
      icon: BookOpen,
    },
    {
      id: "trakt_csv",
      label: "Trakt",
      blurb: "Watched history or a list CSV",
      mode: "file",
      accept: ".csv,text/csv",
      hint: "Upload a Trakt CSV export. Watched rows become completed, list rows stay planned, and episode rows collapse to one show.",
      icon: Film,
    },
    {
      id: "imdb_csv",
      label: "IMDb",
      blurb: "Ratings or watchlist CSV",
      mode: "file",
      accept: ".csv,text/csv",
      hint: "Upload the CSV from IMDb → Your ratings or Watchlist. A Your Rating column means watched.",
      icon: Film,
    },
    {
      id: "generic_csv",
      label: "Any CSV",
      blurb: "Auto-mapped title, status, rating, tags…",
      mode: "file",
      accept: ".csv,text/csv",
      hint: "Needs a title or name column. Optional columns are matched by common names.",
      icon: FileText,
    },
    {
      id: "generic_json",
      label: "JSON list",
      blurb: "An array or an items/entries list",
      mode: "file",
      accept: ".json,application/json",
      hint: "A JSON array, or an object with an items, entries, list or data array.",
      icon: FileJson,
    },
    {
      id: "old_vault",
      label: "Old Watchlist vault",
      blurb: "Bring the Markdown vault over",
      mode: "folder",
      hint: "Choose the old vault folder. Entries and local covers are copied into this library.",
      icon: FolderOpen,
    },
  ];

  let selectedSource = $state<SourceOption>(sources[0]);
  let username = $state("");
  let fileText = $state("");
  let fileName = $state("");
  let oldVaultFiles = $state<{ name: string; content: string }[]>([]);
  let folderPath = $state("");
  let preview = $state<ImportPreview | null>(null);
  let selected = $state<Set<number>>(new Set());
  let includeDuplicates = $state(false);
  let loading = $state(false);
  let error = $state<string | null>(null);
  let result = $state<ImportReport | null>(null);
  let dragOver = $state(false);

  const isDesktop = $derived(store.snapshot?.platform !== "android");
  const selectedCount = $derived(selected.size);
  const allSelected = $derived(
    preview ? preview.rows.length > 0 && selected.size === preview.rows.length : false,
  );

  function reset(clearSource = false) {
    preview = null;
    selected = new Set();
    result = null;
    error = null;
    fileText = "";
    fileName = "";
    oldVaultFiles = [];
    folderPath = "";
    if (clearSource) {
      username = "";
      includeDuplicates = false;
    }
  }

  function pickSource(source: SourceOption) {
    if (selectedSource.id === source.id) return;
    selectedSource = source;
    reset(true);
  }

  async function readFile(file: File) {
    fileName = file.name;
    fileText = await file.text();
    preview = null;
    selected = new Set();
    result = null;
    error = null;
  }

  async function onFile(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (file) await readFile(file);
    input.value = "";
  }

  async function onDrop(event: DragEvent) {
    event.preventDefault();
    dragOver = false;
    const file = event.dataTransfer?.files?.[0];
    if (file) await readFile(file);
  }

  async function chooseOldFolder() {
    try {
      const { open } = await import("@tauri-apps/plugin-dialog");
      const chosen = await open({ directory: true, multiple: false });
      if (typeof chosen === "string") {
        folderPath = chosen;
        preview = null;
        result = null;
        error = null;
      }
    } catch (cause) {
      error = String(cause);
    }
  }

  async function readOldVaultFiles(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const files = Array.from(input.files ?? []);
    if (!files.length) return;
    loading = true;
    error = null;
    try {
      oldVaultFiles = await Promise.all(
        files.map(async (file) => ({ name: file.name, content: await file.text() })),
      );
      preview = await store.previewOldVault(oldVaultFiles);
      selected = new Set(preview.rows.flatMap((row, index) => (row.duplicate ? [] : [index])));
    } catch (cause) {
      error = String(cause);
    } finally {
      loading = false;
      input.value = "";
    }
  }

  async function runPreview() {
    loading = true;
    error = null;
    result = null;
    try {
      if (selectedSource.id === "old_vault") {
        if (isDesktop) {
          if (!folderPath) throw new Error("Choose the old vault folder first.");
          preview = await store.previewImport("old_vault", folderPath, null);
        } else {
          if (!oldVaultFiles.length) throw new Error("Choose the old entry files first.");
          preview = await store.previewOldVault(oldVaultFiles);
        }
      } else if (selectedSource.mode === "username") {
        if (!username.trim()) throw new Error("Enter a username first.");
        preview = await store.previewImport(selectedSource.id, username.trim(), null);
      } else {
        if (!fileText) throw new Error("Choose a file first.");
        preview = await store.previewImport(selectedSource.id, fileText, fileName);
      }
      selected = new Set(preview.rows.flatMap((row, index) => (row.duplicate ? [] : [index])));
      includeDuplicates = false;
    } catch (cause) {
      error = String(cause);
      preview = null;
    } finally {
      loading = false;
    }
  }

  function toggle(index: number) {
    const next = new Set(selected);
    if (next.has(index)) next.delete(index);
    else next.add(index);
    selected = next;
  }

  function selectAll() {
    if (!preview) return;
    if (allSelected) {
      selected = new Set();
    } else {
      selected = new Set(preview.rows.map((_, index) => index));
    }
  }

  function toggleDuplicates() {
    includeDuplicates = !includeDuplicates;
    if (!preview) return;
    if (includeDuplicates) {
      selected = new Set(preview.rows.map((_, index) => index));
    } else {
      selected = new Set(preview.rows.flatMap((row, index) => (row.duplicate ? [] : [index])));
    }
  }

  async function apply() {
    if (!preview || !selectedCount) return;
    loading = true;
    error = null;
    try {
      const rows = [...selected]
        .sort((a, b) => a - b)
        .map((index) => preview!.rows[index].row);
      result = await store.applyImport(rows, includeDuplicates);
      selected = new Set();
    } catch (cause) {
      error = String(cause);
    } finally {
      loading = false;
    }
  }

  function statusLabel(status: Status) {
    return STATUS_LABELS[status];
  }
</script>

<svelte:head><title>Imports — Watchlist</title></svelte:head>

<div class="imports">
  <header class="page-head">
    <div>
      <p class="eyebrow">Bring it over</p>
      <h1 class="serif">Imports</h1>
      <p class="sub">
        Preview everything first. Duplicates are detected by title and kind; nothing
        is written until you press import.
      </p>
    </div>
  </header>

  <section class="source-grid" aria-label="Import sources">
    {#each sources as source}
      {@const SourceIcon = source.icon}
      <button
        type="button"
        class="source-card"
        class:active={selectedSource.id === source.id}
        onclick={() => pickSource(source)}
      >
        <span class="source-icon"><SourceIcon size={20} strokeWidth={1.6} /></span>
        <span class="source-text">
          <strong>{source.label}</strong>
          <span>{source.blurb}</span>
        </span>
        {#if selectedSource.id === source.id}<span class="selected-mark"><Check size={16} /></span>{/if}
      </button>
    {/each}
  </section>

  <section class="panel">
    <div class="panel-head">
      <div>
        <p class="eyebrow">{selectedSource.label}</p>
        <h2 class="serif">{selectedSource.mode === "username" ? "Public profile" : selectedSource.mode === "folder" ? "Old vault" : "Upload a file"}</h2>
      </div>
      <span class="step">Step 1 · source</span>
    </div>

    <p class="hint">{selectedSource.hint}</p>

    {#if selectedSource.mode === "username"}
      <div class="username-row">
        <input
          type="text"
          bind:value={username}
          placeholder={selectedSource.id === "kitsu" ? "Kitsu username" : "AniList username"}
          onkeydown={(event) => event.key === "Enter" && runPreview()}
        />
      </div>
    {:else if selectedSource.mode === "folder"}
      {#if isDesktop}
        <div class="folder-row">
          <button type="button" class="choose" onclick={chooseOldFolder}>
            <FolderOpen size={17} />
            {folderPath ? "Choose another folder" : "Choose vault folder"}
          </button>
          <span class="path">{folderPath || "No folder chosen"}</span>
        </div>
      {:else}
        <label class="file-drop">
          <Upload size={20} />
          <span>{oldVaultFiles.length ? `${oldVaultFiles.length} entry files selected` : "Choose the old entry Markdown files"}</span>
          <small>Android cannot pick a whole folder; select the .md files from the old entries folder. Covers can be re-fetched later.</small>
          <input type="file" accept=".md,text/markdown" multiple onchange={readOldVaultFiles} />
        </label>
      {/if}
    {:else}
      <label
        class="file-drop"
        class:drag={dragOver}
        ondragover={(event) => { event.preventDefault(); dragOver = true; }}
        ondragleave={() => (dragOver = false)}
        ondrop={onDrop}
      >
        <Upload size={20} />
        <span>{fileName || "Drop a file here, or choose one"}</span>
        <small>{selectedSource.accept?.replaceAll(".", "").replaceAll(",", " · ")}</small>
        <input type="file" accept={selectedSource.accept} onchange={onFile} />
      </label>
      {#if fileName}
        <p class="file-picked"><FileText size={13} /> {fileName} · {fileText.length.toLocaleString()} characters</p>
      {/if}
    {/if}

    <div class="panel-actions">
      <button type="button" class="primary" onclick={runPreview} disabled={loading}>
        {loading ? "Reading…" : "Preview import"}
      </button>
      {#if preview || result}
        <button type="button" class="ghost" onclick={() => reset(false)}>Start over</button>
      {/if}
    </div>

    {#if error}<p class="error">{error}</p>{/if}
  </section>

  {#if preview}
    <section class="panel">
      <div class="panel-head">
        <div>
          <p class="eyebrow">Preview</p>
          <h2 class="serif">
            {preview.newCount} new
            {#if preview.duplicateCount}· {preview.duplicateCount} already here{/if}
          </h2>
        </div>
        <span class="step">Step 2 · choose</span>
      </div>

      {#if preview.issues.length}
        <ul class="issues">
          {#each preview.issues as issue}<li>{issue}</li>{/each}
        </ul>
      {/if}

      <div class="select-row">
        <button type="button" class="mini" onclick={selectAll}>
          {allSelected ? "Select none" : "Select all"}
        </button>
        <button type="button" class="mini" class:active={includeDuplicates} onclick={toggleDuplicates}>
          Include duplicates
        </button>
        <span class="selected-count">{selectedCount} selected</span>
      </div>

      <div class="preview-list">
        {#each preview.rows as row, index}
          <label class="preview-row" class:duplicate={row.duplicate}>
            <input type="checkbox" checked={selected.has(index)} onchange={() => toggle(index)} />
            <span class="title">{row.row.title}</span>
            <span class="meta">{row.row.kind}</span>
            <span class="status">{statusLabel(row.row.status)}</span>
            <span class="rating">{row.row.rating == null ? "—" : `${row.row.rating}/10`}</span>
            {#if row.duplicate}<span class="dup">already in library</span>{:else}<span class="new">new</span>{/if}
          </label>
        {/each}
      </div>

      <div class="panel-actions">
        <button type="button" class="primary" onclick={apply} disabled={loading || selectedCount === 0}>
          {loading ? "Importing…" : `Import ${selectedCount} ${selectedCount === 1 ? "entry" : "entries"}`}
        </button>
        <button type="button" class="ghost" onclick={() => (preview = null)}>Cancel</button>
      </div>
    </section>
  {/if}

  {#if result}
    <section class="panel result-panel">
      <div class="result-mark"><Check size={22} /></div>
      <div>
        <p class="eyebrow">Import complete</p>
        <h2 class="serif">{result.created} added{#if result.skipped}, {result.skipped} skipped{/if}</h2>
        {#if result.errors.length}
          <p class="hint">{result.errors.length} cover issue(s): {result.errors.slice(0, 3).join(" · ")}</p>
        {:else}
          <p class="hint">Every selected entry is in the library. Covers were stored when available.</p>
        {/if}
        <div class="panel-actions">
          <button type="button" class="primary" onclick={() => store.navigate("/")}>
            Open library <ChevronRight size={15} />
          </button>
          <button type="button" class="ghost" onclick={() => reset(true)}>
            <X size={14} /> Import another
          </button>
        </div>
      </div>
    </section>
  {/if}

  {#if store.coverProgress}
    <div class="cover-progress">
      <span>Cover {store.coverProgress.done}/{store.coverProgress.total} · {store.coverProgress.title}</span>
      <span class="bar"><span style={`width:${(store.coverProgress.done / Math.max(1, store.coverProgress.total)) * 100}%`}></span></span>
    </div>
  {/if}
</div>

<style>
  .imports { display: grid; gap: 20px; padding-bottom: 40px; }

  .page-head { display: flex; justify-content: space-between; gap: 18px; }
  .eyebrow {
    margin: 0 0 3px;
    color: var(--accent);
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 0.14em;
    text-transform: uppercase;
  }
  h1 { margin: 0; font-size: clamp(34px, 4.6vw, 52px); font-weight: 500; line-height: 1; letter-spacing: -0.04em; }
  .sub { margin: 9px 0 0; max-width: 650px; color: var(--muted); font-size: 13px; line-height: 1.5; }

  .source-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(190px, 1fr));
    gap: 8px;
  }

  .source-card {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 11px;
    border: 1px solid var(--line);
    border-radius: 11px;
    background: var(--surface);
    color: inherit;
    text-align: left;
    cursor: pointer;
    position: relative;
  }

  .source-card:hover { border-color: var(--line-strong); background: var(--surface-2); }
  .source-card.active { border-color: var(--accent); background: var(--accent-soft); }

  .source-icon {
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    flex: none;
    border-radius: 8px;
    background: var(--surface-2);
    color: var(--accent);
  }

  .source-text { display: grid; gap: 1px; min-width: 0; }
  .source-text strong { font-size: 12px; }
  .source-text span { color: var(--muted); font-size: 10px; line-height: 1.3; }

  .selected-mark { position: absolute; top: 8px; right: 8px; display: grid; place-items: center; color: var(--accent); }

  .panel {
    display: grid;
    gap: 14px;
    padding: 18px;
    border: 1px solid var(--line);
    border-radius: 15px;
    background: var(--surface);
  }

  .panel-head { display: flex; align-items: flex-start; justify-content: space-between; gap: 12px; }
  .panel-head h2 { margin: 0; font-size: 26px; font-weight: 500; letter-spacing: -0.03em; }
  .step { color: var(--faint); font-size: 10px; letter-spacing: 0.08em; text-transform: uppercase; white-space: nowrap; }
  .hint { margin: 0; color: var(--muted); font-size: 12px; line-height: 1.5; }

  .username-row input,
  .folder-row {
    width: 100%;
  }

  input[type="text"] {
    height: 42px;
    padding: 0 12px;
    border: 1px solid var(--line-strong);
    border-radius: 8px;
    background: var(--surface-2);
    color: var(--ink);
    font-size: 13px;
    outline: 0;
  }

  input[type="text"]:focus { border-color: var(--accent); box-shadow: 0 0 0 3px var(--accent-soft); }

  .folder-row { display: flex; align-items: center; gap: 12px; flex-wrap: wrap; }
  .choose {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 9px 13px;
    border: 1px solid var(--line-strong);
    border-radius: 8px;
    background: var(--surface-2);
    color: var(--ink-soft);
    font-size: 12px;
    cursor: pointer;
  }
  .path { color: var(--muted); font-size: 11px; word-break: break-all; }

  .file-drop {
    display: grid;
    justify-items: center;
    gap: 6px;
    padding: 26px 16px;
    border: 1px dashed var(--line-strong);
    border-radius: 11px;
    background: var(--surface-2);
    color: var(--ink-soft);
    text-align: center;
    cursor: pointer;
  }
  .file-drop.drag { border-color: var(--accent); background: var(--accent-soft); }
  .file-drop span { font-size: 13px; font-weight: 500; }
  .file-drop small { color: var(--muted); font-size: 10px; max-width: 520px; }
  .file-drop input { position: absolute; width: 1px; height: 1px; opacity: 0; }

  .file-picked { display: flex; align-items: center; gap: 6px; margin: 0; color: var(--muted); font-size: 11px; }

  .panel-actions { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }

  .primary, .ghost, .mini {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    border-radius: 8px;
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
  }
  .primary { padding: 9px 15px; border: 0; background: var(--accent); color: var(--accent-ink); }
  .primary:hover { background: var(--accent-hover); }
  .primary:disabled { opacity: 0.55; cursor: wait; }
  .ghost { padding: 8px 11px; border: 1px solid var(--line-strong); background: transparent; color: var(--ink-soft); }
  .ghost:hover { background: var(--surface-2); }
  .mini { padding: 5px 9px; border: 1px solid var(--line); background: var(--surface-2); color: var(--muted); font-weight: 500; }
  .mini.active { border-color: var(--accent); background: var(--accent-soft); color: var(--accent); }

  .error { margin: 0; padding: 9px 11px; border-radius: 8px; background: var(--accent-soft); color: var(--danger); font-size: 12px; }
  .issues { margin: 0; padding: 10px 12px; border-radius: 8px; background: var(--gold-soft); color: var(--ink-soft); font-size: 11px; list-style: none; display: grid; gap: 4px; }

  .select-row { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .selected-count { margin-left: auto; color: var(--muted); font-size: 11px; }

  .preview-list { display: grid; gap: 4px; max-height: 54vh; overflow: auto; padding-right: 4px; }
  .preview-row {
    display: grid;
    grid-template-columns: 22px minmax(0, 2.2fr) 0.8fr 1fr 0.5fr auto;
    align-items: center;
    gap: 9px;
    padding: 8px 9px;
    border: 1px solid var(--line);
    border-radius: 8px;
    font-size: 12px;
  }
  .preview-row:hover { background: var(--surface-2); }
  .preview-row.duplicate { opacity: 0.72; }
  .preview-row input { accent-color: var(--accent); }
  .preview-row .title { font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .preview-row .meta { color: var(--muted); font-size: 10px; text-transform: capitalize; }
  .preview-row .status { color: var(--muted); font-size: 10px; }
  .preview-row .rating { color: var(--gold); font-size: 11px; font-variant-numeric: tabular-nums; }
  .preview-row .dup, .preview-row .new { justify-self: end; font-size: 9px; text-transform: uppercase; letter-spacing: 0.04em; }
  .preview-row .dup { color: var(--faint); }
  .preview-row .new { color: var(--sage); }

  .result-panel { grid-template-columns: auto 1fr; align-items: start; background: var(--sage-soft); border-color: color-mix(in srgb, var(--sage) 25%, var(--line)); }
  .result-mark { display: grid; place-items: center; width: 42px; height: 42px; border-radius: 50%; background: var(--surface); color: var(--sage); }
  .result-panel h2 { margin: 2px 0 7px; font-size: 28px; }

  .cover-progress {
    position: sticky;
    bottom: 12px;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 13px;
    border: 1px solid var(--line-strong);
    border-radius: 10px;
    background: var(--surface);
    box-shadow: var(--shadow);
    color: var(--muted);
    font-size: 11px;
  }
  .cover-progress .bar { flex: 1; height: 4px; border-radius: 999px; background: var(--line); overflow: hidden; }
  .cover-progress .bar span { display: block; height: 100%; background: var(--sage); transition: width 180ms ease; }

  @media (max-width: 700px) {
    .source-grid { grid-template-columns: 1fr 1fr; }
    .source-text span { display: none; }
    .panel { padding: 14px; }
    .preview-row { grid-template-columns: 20px minmax(0, 1fr) auto; }
    .preview-row .meta, .preview-row .rating { display: none; }
    .preview-row .status { display: none; }
    .result-panel { grid-template-columns: 1fr; }
  }
</style>
