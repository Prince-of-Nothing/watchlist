<script lang="ts">
  import {
    ArrowUpDown,
    Check,
    Grid3X3,
    Image,
    List,
    Plus,
    RefreshCw,
    Search,
    SlidersHorizontal,
    Sparkles,
    Tag,
    Trash2,
    Upload,
    X,
  } from "@lucide/svelte";
  import type { Entry, Status } from "../lib/types";
  import { KIND_PRESETS, STATUSES, STATUS_LABELS } from "../lib/types";
  import { plural, relativeTime } from "../lib/format";
  import { store } from "../lib/state.svelte";
  import EntryCard from "../lib/components/EntryCard.svelte";
  import EntryRow from "../lib/components/EntryRow.svelte";

  let showIssues = $state(false);

  const statusCounts = $derived({
    planned: store.stats.planned,
    in_progress: store.stats.inProgress,
    on_hold: store.stats.onHold,
    completed: store.stats.completed,
    dropped: store.stats.dropped,
  } as Record<Status, number>);

  const kindOptions = $derived(
    [...new Set([...KIND_PRESETS, ...store.kindOptions])].filter(
      (kind) => kind === "all" || store.entries.some((entry) => entry.kind === kind),
    ),
  );

  async function toggleFavorite(entry: Entry) {
    try {
      await store.quickUpdate(entry.id, { favorite: !entry.favorite });
    } catch (error) {
      store.showToast(String(error), "error");
    }
  }

  function setStatus(status: Status | "all") {
    store.statusFilter = status;
  }

  async function findCovers() {
    if (!store.entries.length) {
      store.showToast("Add an entry first.", "info");
      return;
    }
    await store.fetchMissingCovers();
  }

  async function reload() {
    try {
      await store.refresh();
      store.showToast("Vault reloaded from disk.", "success");
    } catch (error) {
      store.showToast(String(error), "error");
    }
  }

  function setBulkStatus(value: string) {
    if (!value) return;
    void store.bulkUpdate({ status: value as Status });
  }

  function setBulkRating(value: string) {
    if (value === "clear") {
      void store.bulkUpdate({ clearRating: true });
    } else if (value) {
      void store.bulkUpdate({ rating: Number(value) });
    }
  }

  function confirmBulkDelete() {
    if (!store.selectedIds.length) return;
    if (!window.confirm(`Move ${store.selectedIds.length} entries to the trash?`)) return;
    void store.bulkDelete();
  }
</script>

<svelte:head><title>Library — Watchlist</title></svelte:head>

<div class="library">
  <header class="page-head">
    <div class="title-block">
      <p class="eyebrow">The shelf</p>
      <h1 class="serif">Library</h1>
      <p class="sub">
        {plural(store.stats.total, "entry", "entries")}
        {#if store.snapshot?.vaultPath}
          · {store.snapshot.vaultPath}
        {/if}
      </p>
    </div>
    <div class="head-actions">
      {#if store.entries.length}
        <button
          type="button"
          class="ghost"
          class:active={store.bulkMode}
          onclick={() => store.toggleBulkMode()}
        >
          <Check size={16} />
          <span>{store.bulkMode ? "Done" : "Select"}</span>
        </button>
      {/if}
      <button type="button" class="ghost" onclick={() => store.navigate("/imports")}>
        <Upload size={16} />
        <span>Import</span>
      </button>
      <a class="primary" href="#/entry/new">
        <Plus size={17} />
        <span>Add entry</span>
      </a>
    </div>
  </header>

  {#if store.snapshot?.vaultError}
    <div class="notice warn">{store.snapshot.vaultError}</div>
  {/if}
  {#if store.snapshot?.syncError}
    <div class="notice warn">{store.snapshot.syncError}</div>
  {/if}

  <section class="stat-strip" aria-label="Library statistics">
    <button
      type="button"
      class="stat-card"
      class:active={store.statusFilter === "all"}
      onclick={() => setStatus("all")}
    >
      <span class="stat-value">{store.stats.total}</span>
      <span class="stat-label">Total</span>
    </button>
    {#each STATUSES as status}
      <button
        type="button"
        class="stat-card {status}"
        class:active={store.statusFilter === status}
        onclick={() => setStatus(status)}
      >
        <span class="stat-value">{statusCounts[status]}</span>
        <span class="stat-label">{STATUS_LABELS[status]}</span>
      </button>
    {/each}
    <button
      type="button"
      class="stat-card"
      class:active={store.favoritesOnly}
      onclick={() => (store.favoritesOnly = !store.favoritesOnly)}
    >
      <span class="stat-value">{store.stats.favorites}</span>
      <span class="stat-label">Favourites</span>
    </button>
    <div class="stat-card average">
      <span class="stat-value">
        {store.stats.averageRating == null ? "—" : store.stats.averageRating.toFixed(1)}
      </span>
      <span class="stat-label">Average</span>
    </div>
  </section>

  <div class="search-row">
    <label class="search">
      <Search size={17} strokeWidth={1.7} />
      <input
        type="search"
        placeholder="Search titles, tags, notes…"
        bind:value={store.search}
        aria-label="Search library"
      />
      {#if store.search}
        <button type="button" class="search-clear" onclick={() => (store.search = "")} aria-label="Clear search">
          <X size={14} />
        </button>
      {/if}
    </label>
    <div class="view-actions">
      <button
        type="button"
        class="icon-btn"
        class:active={store.view === "grid"}
        onclick={() => store.setView("grid")}
        aria-label="Grid view"
        title="Grid view"
      >
        <Grid3X3 size={17} />
      </button>
      <button
        type="button"
        class="icon-btn"
        class:active={store.view === "list"}
        onclick={() => store.setView("list")}
        aria-label="List view"
        title="List view"
      >
        <List size={17} />
      </button>
    </div>
  </div>

  <div class="filter-row">
    <label class="select-wrap">
      <SlidersHorizontal size={14} />
      <select bind:value={store.kindFilter} aria-label="Filter by kind">
        <option value="all">All kinds</option>
        {#each kindOptions as kind}
          <option value={kind}>{kind}</option>
        {/each}
      </select>
    </label>

    {#if store.categoryOptions.length > 1}
      <label class="select-wrap">
        <Tag size={14} />
        <select
          bind:value={store.categoryFilter}
          onchange={() => store.setCategoryFilter(store.categoryFilter)}
          aria-label="Filter by category"
        >
          <option value="all">All categories</option>
          {#each store.categoryOptions as category}
            <option value={category}>{category}</option>
          {/each}
        </select>
      </label>
    {/if}

    <label class="select-wrap">
      <Image size={14} />
      <select bind:value={store.coverFilter} aria-label="Filter by cover">
        <option value="all">Any cover</option>
        <option value="with">With cover</option>
        <option value="without">Without cover</option>
      </select>
    </label>

    <button
      type="button"
      class="chip"
      class:active={store.favoritesOnly}
      onclick={() => (store.favoritesOnly = !store.favoritesOnly)}
    >
      Favourites
    </button>

    {#if store.filtersActive}
      <button type="button" class="clear-filters" onclick={() => store.clearFilters()}>
        Clear filters
      </button>
    {/if}

    <span class="spacer"></span>

    <label class="select-wrap sort">
      <ArrowUpDown size={14} />
      <select bind:value={store.sort} onchange={() => store.setSort(store.sort)} aria-label="Sort">
        <option value="updated">Recently updated</option>
        <option value="created">Recently added</option>
        <option value="title">Title</option>
        <option value="rating">Rating</option>
        <option value="progress">Progress</option>
        <option value="status">Status</option>
      </select>
    </label>

    <button type="button" class="icon-btn" onclick={findCovers} title="Find missing covers" aria-label="Find missing covers">
      <Sparkles size={16} />
    </button>
    <button type="button" class="icon-btn" onclick={reload} title="Reload from disk" aria-label="Reload from disk">
      <RefreshCw size={16} />
    </button>
  </div>

  {#if store.bulkMode}
    <div class="bulk-bar" role="toolbar" aria-label="Bulk actions">
      <strong>{store.selectedIds.length} selected</strong>
      <button
        type="button"
        class="chip"
        onclick={() => store.selectAllVisible()}
        disabled={!store.filtered.length}
      >
        Select all
      </button>
      <button
        type="button"
        class="chip"
        onclick={() => (store.selectedIds = [])}
        disabled={!store.selectedIds.length}
      >
        Clear
      </button>
      <span class="spacer"></span>
      <label class="select-wrap">
        <select
          value=""
          disabled={!store.selectedIds.length}
          onchange={(event) => setBulkStatus((event.currentTarget as HTMLSelectElement).value)}
          aria-label="Set status for selected entries"
        >
          <option value="">Set status…</option>
          {#each STATUSES as status}
            <option value={status}>{STATUS_LABELS[status]}</option>
          {/each}
        </select>
      </label>
      <label class="select-wrap">
        <select
          value=""
          disabled={!store.selectedIds.length}
          onchange={(event) => setBulkRating((event.currentTarget as HTMLSelectElement).value)}
          aria-label="Set rating for selected entries"
        >
          <option value="">Set rating…</option>
          {#each Array(10) as _, index}
            <option value={index + 1}>{index + 1}</option>
          {/each}
          <option value="clear">Clear rating</option>
        </select>
      </label>
      <button
        type="button"
        class="ghost"
        disabled={!store.selectedIds.length}
        onclick={() => store.bulkUpdate({ favorite: true })}
      >
        Favourite
      </button>
      <button
        type="button"
        class="ghost danger"
        disabled={!store.selectedIds.length}
        onclick={confirmBulkDelete}
      >
        <Trash2 size={14} /> Delete
      </button>
    </div>
  {/if}

  {#if store.snapshot?.issues.length}
    <div class="issues">
      <button type="button" class="issues-toggle" onclick={() => (showIssues = !showIssues)}>
        {store.snapshot.issues.length} vault issue{store.snapshot.issues.length === 1 ? "" : "s"}
        <span>{showIssues ? "Hide" : "Show"}</span>
      </button>
      {#if showIssues}
        <ul>
          {#each store.snapshot.issues as issue}
            <li><code>{issue.path}</code><span>{issue.message}</span></li>
          {/each}
        </ul>
      {/if}
    </div>
  {/if}

  {#if store.filtered.length === 0}
    {#if store.entries.length === 0}
      <section class="empty">
        <div class="empty-art" aria-hidden="true">
          <span></span><span></span><span></span>
        </div>
        <p class="eyebrow">An empty shelf</p>
        <h2 class="serif">Start with something you love</h2>
        <p class="muted">
          Add one entry, or bring your list over from AniList, MAL, Letterboxd,
          Goodreads, StoryGraph, a CSV or your old Markdown vault.
        </p>
        <div class="empty-actions">
          <a class="primary" href="#/entry/new"><Plus size={17} /> Add your first entry</a>
          <button type="button" class="ghost" onclick={() => store.navigate("/imports")}>
            <Upload size={16} /> Import a list
          </button>
        </div>
      </section>
    {:else}
      <section class="empty small">
        <h2 class="serif">No entries match</h2>
        <p class="muted">Try a different search or clear the filters.</p>
        <button type="button" class="ghost" onclick={() => store.clearFilters()}>Clear filters</button>
      </section>
    {/if}
  {:else}
    {#if store.view === "grid"}
      <section class="grid" aria-label="Library grid">
        {#each store.filtered as entry (entry.id)}
          <EntryCard {entry} onfavorite={toggleFavorite} />
        {/each}
      </section>
    {:else}
      <section class="rows" aria-label="Library list">
        {#each store.filtered as entry (entry.id)}
          <EntryRow {entry} onfavorite={toggleFavorite} />
        {/each}
      </section>
    {/if}
    <p class="footnote">
      Showing {store.filtered.length} of {store.stats.total}
      · last update {store.filtered[0] ? relativeTime(store.filtered[0].updated) : "—"}
    </p>
  {/if}

  <a class="fab" href="#/entry/new" aria-label="Add entry"><Plus size={22} /></a>
</div>

<style>
  .library {
    display: grid;
    gap: 18px;
    padding-bottom: 30px;
  }

  .page-head {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    gap: 18px;
  }

  .eyebrow {
    margin: 0 0 2px;
    color: var(--accent);
    font-size: 10.5px;
    font-weight: 700;
    letter-spacing: 0.15em;
    text-transform: uppercase;
  }

  h1 {
    margin: 0;
    font-size: clamp(34px, 4.6vw, 52px);
    font-weight: 500;
    line-height: 0.98;
    letter-spacing: -0.04em;
  }

  .sub {
    margin: 8px 0 0;
    color: var(--muted);
    font-size: 12px;
    max-width: 640px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .head-actions {
    display: flex;
    gap: 8px;
    align-items: center;
    flex: none;
  }

  .primary,
  .ghost {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 7px;
    border-radius: 999px;
    font-size: 13px;
    font-weight: 600;
    text-decoration: none;
    cursor: pointer;
    white-space: nowrap;
  }

  .primary {
    padding: 10px 17px;
    border: 0;
    background: var(--accent);
    color: var(--accent-ink);
  }

  .primary:hover { background: var(--accent-hover); }

  .ghost {
    padding: 9px 14px;
    border: 1px solid var(--line-strong);
    background: transparent;
    color: var(--ink-soft);
  }

  .ghost:hover { background: var(--surface-2); }

  .notice {
    padding: 10px 13px;
    border-radius: 10px;
    font-size: 12px;
    line-height: 1.4;
  }

  .notice.warn {
    background: var(--gold-soft);
    color: var(--ink-soft);
    border: 1px solid color-mix(in srgb, var(--gold) 28%, transparent);
  }

  .stat-strip {
    display: grid;
    grid-template-columns: repeat(8, minmax(0, 1fr));
    border-top: 1px solid var(--line);
    border-bottom: 1px solid var(--line);
  }

  .stat-card {
    display: grid;
    gap: 1px;
    padding: 13px 10px;
    border: 0;
    border-right: 1px solid var(--line);
    background: transparent;
    color: inherit;
    text-align: left;
    cursor: pointer;
  }

  .stat-card:last-child { border-right: 0; }
  .stat-card:hover { background: var(--surface-2); }
  .stat-card.active { background: var(--accent-soft); }

  .stat-value {
    font-family: var(--font-display);
    font-size: 24px;
    line-height: 1;
    letter-spacing: -0.02em;
  }

  .stat-label {
    color: var(--muted);
    font-size: 9.5px;
    letter-spacing: 0.05em;
    text-transform: uppercase;
  }

  .stat-card.in_progress .stat-value { color: var(--sage); }
  .stat-card.completed .stat-value { color: var(--sage); }
  .stat-card.planned .stat-value { color: var(--accent); }
  .stat-card.on_hold .stat-value { color: var(--gold); }
  .stat-card.dropped .stat-value { color: var(--muted); }
  .stat-card.average { cursor: default; }

  .search-row {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .search {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 0 12px;
    height: 44px;
    border: 1px solid var(--line-strong);
    border-radius: 12px;
    background: var(--surface);
    color: var(--muted);
  }

  .search:focus-within {
    border-color: var(--accent);
    box-shadow: 0 0 0 3px var(--accent-soft);
  }

  input[type="search"] {
    flex: 1;
    min-width: 0;
    border: 0;
    outline: 0;
    background: transparent;
    color: var(--ink);
    font-size: 14px;
  }

  .search-clear {
    display: grid;
    place-items: center;
    border: 0;
    background: none;
    color: var(--faint);
    cursor: pointer;
  }

  .view-actions {
    display: flex;
    gap: 4px;
    padding: 3px;
    border: 1px solid var(--line);
    border-radius: 11px;
    background: var(--surface-2);
  }

  .icon-btn {
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    border: 1px solid transparent;
    border-radius: 8px;
    background: transparent;
    color: var(--muted);
    cursor: pointer;
  }

  .icon-btn:hover { color: var(--ink); background: var(--surface); }
  .icon-btn.active { background: var(--surface); color: var(--accent); border-color: var(--line); }

  .filter-row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .select-wrap {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 0 9px;
    height: 33px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--surface);
    color: var(--muted);
    font-size: 12px;
  }

  select {
    border: 0;
    outline: 0;
    background: transparent;
    color: var(--ink-soft);
    font-size: 12px;
    max-width: 150px;
    cursor: pointer;
  }

  .chip {
    height: 33px;
    padding: 0 12px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--surface);
    color: var(--muted);
    font-size: 12px;
    cursor: pointer;
  }

  .chip.active {
    border-color: var(--accent);
    background: var(--accent-soft);
    color: var(--accent);
  }

  .clear-filters {
    border: 0;
    background: none;
    color: var(--accent);
    font-size: 11px;
    cursor: pointer;
    text-decoration: underline;
  }

  .spacer { flex: 1; }

  .bulk-bar {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    padding: 9px 11px;
    border: 1px solid var(--line-strong);
    border-radius: 11px;
    background: var(--surface-2);
  }

  .bulk-bar strong { font-size: 12px; }
  .bulk-bar .danger { color: var(--danger); }

  .issues {
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--surface);
    overflow: hidden;
  }

  .issues-toggle {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 9px 12px;
    border: 0;
    background: none;
    color: var(--gold);
    font-size: 12px;
    text-align: left;
    cursor: pointer;
  }

  .issues-toggle span {
    color: var(--muted);
    font-size: 11px;
  }

  .issues ul {
    margin: 0;
    padding: 0 12px 10px;
    list-style: none;
    display: grid;
    gap: 6px;
  }

  .issues li {
    display: grid;
    gap: 1px;
    font-size: 11px;
    color: var(--muted);
  }

  .issues code {
    color: var(--ink-soft);
    font-size: 10px;
    word-break: break-all;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: clamp(14px, 2.1vw, 24px) clamp(12px, 1.7vw, 20px);
  }

  .rows {
    display: grid;
    gap: 7px;
  }

  .footnote {
    margin: 2px 0 0;
    color: var(--faint);
    font-size: 11px;
  }

  .empty {
    display: grid;
    justify-items: center;
    text-align: center;
    padding: clamp(38px, 8vw, 96px) 20px;
    border: 1px dashed var(--line-strong);
    border-radius: 18px;
    background: color-mix(in srgb, var(--surface) 55%, transparent);
  }

  .empty.small { padding: 44px 20px; }

  .empty-art {
    display: flex;
    align-items: flex-end;
    gap: 7px;
    margin-bottom: 22px;
  }

  .empty-art span {
    width: 46px;
    height: 68px;
    border-radius: 3px 6px 6px 3px;
    background: var(--surface);
    border: 1px solid var(--line-strong);
    box-shadow: 4px 5px 0 var(--bg-deep);
  }

  .empty-art span:nth-child(2) {
    height: 84px;
    background: var(--accent-soft);
    border-color: var(--accent);
  }

  .empty-art span:nth-child(1) { transform: rotate(-5deg); }
  .empty-art span:nth-child(3) { transform: rotate(5deg); height: 60px; }

  .empty h2 {
    margin: 4px 0 6px;
    font-size: clamp(24px, 3vw, 32px);
    font-weight: 500;
    letter-spacing: -0.03em;
  }

  .empty p {
    max-width: 440px;
    margin: 0 0 20px;
    font-size: 13px;
    line-height: 1.5;
  }

  .empty-actions {
    display: flex;
    gap: 9px;
    flex-wrap: wrap;
    justify-content: center;
  }

  .fab { display: none; }

  @media (max-width: 1100px) {
    .stat-strip { grid-template-columns: repeat(4, 1fr); }
    .stat-card:nth-child(4) { border-right: 0; }
    .stat-card:nth-child(-n + 4) { border-bottom: 1px solid var(--line); }
  }

  @media (max-width: 820px) {
    .library { padding-bottom: 90px; }
    .page-head { align-items: center; }
    .page-head .sub { max-width: 55vw; }
    .head-actions .ghost { display: none; }
    .stat-strip { grid-template-columns: repeat(4, 1fr); }
    .stat-value { font-size: 21px; }
    .stat-card { padding: 10px 8px; }
    .search-row { position: sticky; top: 0; z-index: 5; background: var(--bg); }
    .filter-row { gap: 6px; }
    .filter-row .icon-btn { width: 31px; height: 31px; }
    .grid { grid-template-columns: repeat(auto-fill, minmax(125px, 1fr)); gap: 16px 11px; }
    .fab {
      position: fixed;
      right: 18px;
      bottom: calc(76px + var(--safe-bottom));
      z-index: 45;
      display: grid;
      place-items: center;
      width: 54px;
      height: 54px;
      border-radius: 50%;
      background: var(--accent);
      color: var(--accent-ink);
      box-shadow: 0 12px 26px rgba(80, 38, 20, 0.28);
      text-decoration: none;
    }
  }

  @media (max-width: 560px) {
    .head-actions .primary span { display: none; }
    .head-actions .primary { padding: 10px; }
    .stat-strip { overflow-x: auto; grid-template-columns: repeat(8, minmax(76px, 1fr)); border-radius: 0; }
    .stat-card { border-bottom: 0 !important; }
    .filter-row .select-wrap:first-child select { max-width: 95px; }
    .sort { display: none; }
    .sub { display: none; }
  }
</style>
