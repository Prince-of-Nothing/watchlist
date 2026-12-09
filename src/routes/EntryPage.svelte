<script lang="ts">
  import {
    ArrowLeft,
    Calendar,
    Check,
    Clock,
    ExternalLink,
    Heart,
    Image,
    Link2,
    Minus,
    Pencil,
    Plus,
    Tag,
    Trash2,
    X,
  } from "@lucide/svelte";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { onMount } from "svelte";
  import type { Entry, EntryDraft, Status } from "../lib/types";
  import { KIND_PRESETS, STATUSES, STATUS_LABELS } from "../lib/types";
  import {
    entrySubtitle,
    formatDate,
    kindLabel,
    parseTags,
    progressLabel,
    progressPercent,
    relativeTime,
    statusTone,
  } from "../lib/format";
  import { store } from "../lib/state.svelte";
  import { api } from "../lib/api";
  import CoverImage from "../lib/components/CoverImage.svelte";
  import CoverEditor from "../lib/components/CoverEditor.svelte";
  import Modal from "../lib/components/Modal.svelte";
  import Stars from "../lib/components/Stars.svelte";

  let { id }: { id: string } = $props();

  const isNew = $derived(id === "new");
  const entry = $derived(store.entry(id));
  let editing = $state(id === "new");
  let confirmDelete = $state(false);
  let coverEditor = $state(false);
  let saving = $state(false);

  function defaults() {
    return {
      title: "",
      kind: "other",
      category: "Uncategorized",
      tags: "",
      status: "planned" as Status,
      rating: null as number | null | undefined,
      progressCurrent: null as number | null | undefined,
      progressTotal: null as number | null | undefined,
      favorite: false,
      source: "",
      notes: "",
    };
  }

  let form = $state(defaults());
  let formError = $state<string | null>(null);

  const progress = $derived(entry ? progressLabel(entry) : null);
  const percent = $derived(entry ? progressPercent(entry) : null);
  const kindOptions = $derived([...new Set([...KIND_PRESETS, entry?.kind ?? "other"])]);

  onMount(() => {
    if (entry) loadForm(entry);
  });

  function loadForm(value: Entry) {
    form = {
      title: value.title,
      kind: value.kind,
      category: value.category,
      tags: value.tags.join(", "),
      status: value.status,
      rating: value.rating,
      progressCurrent: value.progressCurrent,
      progressTotal: value.progressTotal,
      favorite: value.favorite,
      source: value.source ?? "",
      notes: value.notes,
    };
    formError = null;
  }

  async function save() {
    const title = form.title.trim();
    if (!title) {
      formError = "A title is required.";
      return;
    }
    const rating =
      form.rating == null || Number.isNaN(Number(form.rating))
        ? null
        : Math.min(10, Math.max(1, Math.round(Number(form.rating))));
    const progressCurrent =
      form.progressCurrent == null || Number.isNaN(Number(form.progressCurrent))
        ? null
        : Math.max(0, Math.round(Number(form.progressCurrent)));
    const progressTotal =
      form.progressTotal == null || Number.isNaN(Number(form.progressTotal))
        ? null
        : Math.max(0, Math.round(Number(form.progressTotal)));
    saving = true;
    formError = null;
    try {
      if (isNew) {
        const draft: EntryDraft = {
          title,
          kind: form.kind.trim() || "other",
          category: form.category.trim() || "Uncategorized",
          tags: parseTags(form.tags),
          status: form.status,
          rating,
          progressCurrent,
          progressTotal,
          favorite: form.favorite,
          source: form.source.trim() || null,
          notes: form.notes,
        };
        const created = await store.createEntry(draft);
        store.navigate(`/entry/${created.id}`);
      } else if (entry) {
        const updated: Entry = {
          ...entry,
          title,
          kind: form.kind.trim() || "other",
          category: form.category.trim() || "Uncategorized",
          tags: parseTags(form.tags),
          status: form.status,
          rating,
          progressCurrent,
          progressTotal,
          favorite: form.favorite,
          source: form.source.trim() || null,
          notes: form.notes,
        };
        await store.saveEntry(updated);
        loadForm(updated);
        editing = false;
        store.showToast("Entry saved.", "success");
      }
    } catch (error) {
      formError = String(error);
    } finally {
      saving = false;
    }
  }

  async function quickUpdate(patch: Parameters<typeof store.quickUpdate>[1]) {
    if (!entry) return;
    try {
      await store.quickUpdate(entry.id, patch);
    } catch (error) {
      store.showToast(String(error), "error");
    }
  }

  async function stepProgress(delta: number) {
    if (!entry) return;
    const current = entry.progressCurrent ?? 0;
    let next = Math.max(0, current + delta);
    if (entry.progressTotal != null) next = Math.min(entry.progressTotal, next);
    await quickUpdate({ progressCurrent: next });
  }

  async function toggleFavorite() {
    if (!entry) return;
    await quickUpdate({ favorite: !entry.favorite });
  }

  async function remove() {
    if (!entry) return;
    if (store.settings?.confirmDelete && !confirmDelete) {
      confirmDelete = true;
      return;
    }
    try {
      await store.deleteEntry(entry.id);
      store.navigate("/");
    } catch (error) {
      store.showToast(String(error), "error");
    }
  }

  async function openExternal(url: string | null) {
    if (!url) return;
    try {
      await openUrl(url);
    } catch (error) {
      store.showToast(String(error), "error");
    }
  }

  function cancelEdit() {
    if (isNew) {
      store.navigate("/");
      return;
    }
    if (entry) loadForm(entry);
    editing = false;
  }
</script>

<svelte:head>
  <title>{entry?.title ?? (isNew ? "New entry" : "Entry")} — Watchlist</title>
</svelte:head>

{#if !isNew && !entry}
  <section class="not-found">
    <p class="eyebrow">Not here</p>
    <h1 class="serif">That entry is gone</h1>
    <p class="muted">It may have been deleted or synced away.</p>
    <a class="primary" href="#/">Back to the library</a>
  </section>
{:else}
  <div class="entry-page">
    <header class="topline">
      <button type="button" class="back" onclick={() => store.navigate("/")}>
        <ArrowLeft size={18} />
        <span>Library</span>
      </button>
      <div class="top-actions">
        {#if !editing && entry}
          <button type="button" class="ghost" onclick={() => (coverEditor = true)}>
            <Image size={16} /> Cover
          </button>
          <button type="button" class="ghost" onclick={() => { loadForm(entry); editing = true; }}>
            <Pencil size={16} /> Edit
          </button>
          <button type="button" class="ghost danger" onclick={remove}>
            <Trash2 size={16} /> Delete
          </button>
        {/if}
      </div>
    </header>

    {#if editing}
      <section class="editor">
        <div class="section-head">
          <p class="eyebrow">{isNew ? "A new thing" : "Refine the details"}</p>
          <h1 class="serif">{isNew ? "Add an entry" : "Edit entry"}</h1>
        </div>

        <div class="form-grid">
          <label class="field wide">
            <span>Title <em>required</em></span>
            <input bind:value={form.title} placeholder="What is it called?" />
          </label>

          <label class="field">
            <span>Kind</span>
            <input bind:value={form.kind} list="kind-options" placeholder="film, book, game…" />
            <datalist id="kind-options">
              {#each kindOptions as kind}<option value={kind}></option>{/each}
            </datalist>
          </label>

          <label class="field">
            <span>Category</span>
            <input bind:value={form.category} placeholder="Science fiction" />
          </label>

          <label class="field wide">
            <span>Tags <small>comma separated</small></span>
            <input bind:value={form.tags} placeholder="cyberpunk, rewatch, favourite" />
          </label>

          <label class="field">
            <span>Status</span>
            <select bind:value={form.status}>
              {#each STATUSES as status}<option value={status}>{STATUS_LABELS[status]}</option>{/each}
            </select>
          </label>

          <label class="field">
            <span>Rating <small>1–10</small></span>
            <input type="number" min="1" max="10" bind:value={form.rating} placeholder="—" />
          </label>

          <div class="field">
            <span>Progress</span>
            <div class="progress-inputs">
              <input type="number" min="0" bind:value={form.progressCurrent} placeholder="current" />
              <span>/</span>
              <input type="number" min="0" bind:value={form.progressTotal} placeholder="total" />
            </div>
          </div>

          <label class="check">
            <input type="checkbox" bind:checked={form.favorite} />
            <span>Favourite</span>
          </label>

          <label class="field wide">
            <span>Source link</span>
            <input bind:value={form.source} placeholder="https://…" />
          </label>

          <label class="field wide">
            <span>Notes</span>
            <textarea bind:value={form.notes} rows="7" placeholder="Thoughts, quotes, where you left off…"></textarea>
          </label>
        </div>

        {#if formError}<p class="form-error">{formError}</p>{/if}

        <div class="form-actions">
          <button type="button" class="ghost" onclick={cancelEdit}>Cancel</button>
          <button type="button" class="primary" onclick={save} disabled={saving}>
            <Check size={16} /> {saving ? "Saving…" : isNew ? "Add to library" : "Save changes"}
          </button>
        </div>

        {#if isNew}
          <p class="form-note">Covers can be added right after the entry is saved.</p>
        {:else}
          <p class="form-note">The cover is changed separately so it never blocks editing the details.</p>
        {/if}
      </section>
    {:else if entry}
      <article class="detail">
        <div class="cover-column">
          <div class="hero-cover">
            <CoverImage
              cover={entry.cover}
              base={store.coverBase}
              title={entry.title}
              kind={entry.kind}
              thumb={false}
            />
          </div>
          <button type="button" class="cover-action" onclick={() => (coverEditor = true)}>
            <Image size={15} />
            {entry.cover ? "Change cover" : "Find a cover"}
          </button>
          {#if entry.coverSource}
            <button type="button" class="source-line" onclick={() => openExternal(entry.coverSource)}>
              Cover source <ExternalLink size={11} />
            </button>
          {/if}
        </div>

        <div class="details">
          <div class="title-block">
            <p class="eyebrow">{entrySubtitle(entry)}</p>
            <h1 class="serif">{entry.title}</h1>
            <div class="status-line">
              <span class="status-badge {statusTone(entry.status)}">{STATUS_LABELS[entry.status]}</span>
              {#if entry.favorite}
                <span class="favorite-mark"><Heart size={13} fill="currentColor" /> Favourite</span>
              {/if}
            </div>
          </div>

          <div class="quick-grid">
            <div class="quick-block">
              <span class="quick-label">Rating</span>
              <Stars
                rating={entry.rating}
                interactive
                showValue
                onrate={(rating) =>
                  rating == null
                    ? quickUpdate({ clearRating: true })
                    : quickUpdate({ rating })}
              />
            </div>

            <div class="quick-block">
              <span class="quick-label">Status</span>
              <select
                value={entry.status}
                onchange={(event) =>
                  quickUpdate({ status: (event.currentTarget as HTMLSelectElement).value as Status })}
              >
                {#each STATUSES as status}<option value={status}>{STATUS_LABELS[status]}</option>{/each}
              </select>
            </div>

            <div class="quick-block progress-block">
              <span class="quick-label">Progress</span>
              <div class="stepper">
                <button type="button" onclick={() => stepProgress(-1)} aria-label="Decrease progress">
                  <Minus size={14} />
                </button>
                <span>{progress ?? "—"}</span>
                <button type="button" onclick={() => stepProgress(1)} aria-label="Increase progress">
                  <Plus size={14} />
                </button>
              </div>
              {#if percent != null}
                <span class="progress-track"><span style={`width:${percent}%`}></span></span>
              {/if}
            </div>

            <button type="button" class="favorite-button" class:on={entry.favorite} onclick={toggleFavorite}>
              <Heart size={17} fill={entry.favorite ? "currentColor" : "none"} />
              {entry.favorite ? "Favourited" : "Favourite"}
            </button>
          </div>

          {#if entry.tags.length}
            <div class="tag-row">
              {#each entry.tags as tag}
                <span class="tag"><Tag size={11} /> {tag}</span>
              {/each}
            </div>
          {/if}

          {#if entry.notes}
            <section class="notes">
              <h2 class="serif">Notes</h2>
              <p>{entry.notes}</p>
            </section>
          {/if}

          {#if entry.source}
            <button type="button" class="source-button" onclick={() => openExternal(entry.source)}>
              <Link2 size={15} />
              <span>Open source</span>
              <ExternalLink size={12} />
            </button>
          {/if}

          <div class="meta-grid">
            <span><Calendar size={13} /> Added {formatDate(entry.created)}</span>
            <span><Clock size={13} /> Updated {relativeTime(entry.updated)}</span>
            <span><span class="kind-dot"></span> {kindLabel(entry.kind)}</span>
          </div>
        </div>
      </article>
    {/if}
  </div>
{/if}

{#if coverEditor && entry}
  <CoverEditor {entry} onclose={() => (coverEditor = false)} />
{/if}

{#if confirmDelete && entry}
  <Modal title="Delete this entry?" onclose={() => (confirmDelete = false)}>
    <div class="confirm-body">
      <p>
        <strong>{entry.title}</strong> will move out of the library. A deletion
        tombstone is written so the next sync removes it from your other devices.
      </p>
      <div class="form-actions">
        <button type="button" class="ghost" onclick={() => (confirmDelete = false)}>Cancel</button>
        <button type="button" class="danger-button" onclick={remove}>Delete entry</button>
      </div>
    </div>
  </Modal>
{/if}

<style>
  .entry-page {
    display: grid;
    gap: 22px;
    padding-bottom: 40px;
  }

  .topline {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .back {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 7px 11px 7px 8px;
    border: 1px solid var(--line);
    border-radius: 999px;
    background: var(--surface);
    color: var(--muted);
    font-size: 12px;
    cursor: pointer;
  }

  .back:hover { color: var(--ink); }

  .top-actions {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .ghost,
  .primary,
  .danger-button,
  .cover-action,
  .source-button,
  .favorite-button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 7px;
    border-radius: 9px;
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
    text-decoration: none;
  }

  .ghost {
    padding: 8px 11px;
    border: 1px solid var(--line-strong);
    background: transparent;
    color: var(--ink-soft);
  }

  .ghost:hover { background: var(--surface-2); }
  .ghost.danger { color: var(--danger); border-color: color-mix(in srgb, var(--danger) 30%, var(--line)); }

  .primary {
    padding: 10px 16px;
    border: 0;
    background: var(--accent);
    color: var(--accent-ink);
  }

  .primary:hover { background: var(--accent-hover); }
  .primary:disabled { opacity: 0.6; cursor: wait; }

  .danger-button {
    padding: 9px 14px;
    border: 0;
    background: var(--danger);
    color: #fff8f5;
  }

  .detail {
    display: grid;
    grid-template-columns: minmax(220px, 300px) 1fr;
    gap: clamp(26px, 4vw, 54px);
    align-items: start;
    animation: enter 220ms ease;
  }

  @keyframes enter { from { opacity: 0; transform: translateY(5px); } }

  .cover-column {
    display: grid;
    gap: 9px;
    position: sticky;
    top: 24px;
  }

  .hero-cover {
    aspect-ratio: 2 / 3;
    border-radius: 14px;
    overflow: hidden;
    border: 1px solid var(--line-strong);
    box-shadow: 0 24px 60px rgba(55, 36, 22, 0.18);
    background: var(--surface-2);
  }

  .cover-action {
    padding: 9px;
    border: 1px solid var(--line-strong);
    background: var(--surface);
    color: var(--ink-soft);
  }

  .cover-action:hover { background: var(--surface-2); }

  .source-line {
    border: 0;
    background: none;
    color: var(--faint);
    font-size: 10px;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    justify-self: start;
  }

  .source-line:hover { color: var(--accent); }

  .details {
    display: grid;
    gap: 22px;
    min-width: 0;
  }

  .eyebrow {
    margin: 0 0 4px;
    color: var(--accent);
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 0.14em;
    text-transform: uppercase;
  }

  h1 {
    margin: 0;
    font-size: clamp(34px, 4.8vw, 58px);
    font-weight: 500;
    line-height: 0.98;
    letter-spacing: -0.045em;
    overflow-wrap: anywhere;
  }

  .status-line {
    display: flex;
    align-items: center;
    gap: 9px;
    margin-top: 11px;
  }

  .status-badge {
    padding: 4px 9px;
    border-radius: 6px;
    background: var(--surface-2);
    color: var(--muted);
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }

  .status-badge.tone-in_progress { color: var(--sage); background: var(--sage-soft); }
  .status-badge.tone-planned { color: var(--accent); background: var(--accent-soft); }
  .status-badge.tone-on_hold { color: var(--gold); background: var(--gold-soft); }
  .status-badge.tone-completed { color: var(--sage); background: var(--sage-soft); }
  .status-badge.tone-dropped { color: var(--muted); }

  .favorite-mark {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--accent);
    font-size: 10px;
    font-weight: 600;
  }

  .quick-grid {
    display: grid;
    grid-template-columns: 1.3fr 1fr 1.1fr auto;
    gap: 12px;
    align-items: end;
    padding: 16px 0;
    border-top: 1px solid var(--line);
    border-bottom: 1px solid var(--line);
  }

  .quick-block { display: grid; gap: 5px; min-width: 0; }

  .quick-label {
    color: var(--muted);
    font-size: 9.5px;
    letter-spacing: 0.07em;
    text-transform: uppercase;
  }

  .quick-block select {
    height: 31px;
    padding: 0 8px;
    border: 1px solid var(--line);
    border-radius: 7px;
    background: var(--surface);
    color: var(--ink-soft);
    font-size: 12px;
  }

  .stepper {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    width: max-content;
    padding: 2px;
    border: 1px solid var(--line);
    border-radius: 7px;
    background: var(--surface);
  }

  .stepper button {
    display: grid;
    place-items: center;
    width: 25px;
    height: 25px;
    border: 0;
    border-radius: 5px;
    background: var(--surface-2);
    color: var(--muted);
    cursor: pointer;
  }

  .stepper button:hover { color: var(--ink); background: var(--accent-soft); }

  .stepper span {
    min-width: 54px;
    text-align: center;
    font-size: 11px;
    font-variant-numeric: tabular-nums;
    color: var(--ink-soft);
  }

  .progress-track {
    display: block;
    height: 3px;
    border-radius: 999px;
    background: var(--line);
    overflow: hidden;
  }

  .progress-track span {
    display: block;
    height: 100%;
    background: var(--sage);
  }

  .favorite-button {
    align-self: end;
    padding: 8px 12px;
    border: 1px solid var(--line-strong);
    background: var(--surface);
    color: var(--muted);
    white-space: nowrap;
  }

  .favorite-button.on {
    color: var(--accent);
    border-color: color-mix(in srgb, var(--accent) 35%, var(--line));
    background: var(--accent-soft);
  }

  .tag-row {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .tag {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 4px 8px;
    border-radius: 999px;
    background: var(--surface-2);
    color: var(--muted);
    font-size: 11px;
  }

  .notes {
    padding-top: 4px;
  }

  .notes h2 {
    margin: 0 0 7px;
    font-size: 22px;
    font-weight: 500;
    letter-spacing: -0.02em;
  }

  .notes p {
    margin: 0;
    color: var(--ink-soft);
    font-size: 14px;
    line-height: 1.65;
    white-space: pre-wrap;
  }

  .source-button {
    justify-self: start;
    padding: 8px 12px;
    border: 1px solid var(--line);
    background: var(--surface);
    color: var(--ink-soft);
  }

  .source-button:hover { color: var(--accent); border-color: var(--accent); }

  .meta-grid {
    display: flex;
    flex-wrap: wrap;
    gap: 14px;
    padding-top: 14px;
    border-top: 1px solid var(--line);
    color: var(--faint);
    font-size: 10.5px;
  }

  .meta-grid span {
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }

  .kind-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--accent);
  }

  /* editor */
  .editor {
    max-width: 820px;
    display: grid;
    gap: 24px;
    animation: enter 220ms ease;
  }

  .section-head h1 {
    font-size: clamp(32px, 4vw, 46px);
  }

  .form-grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 15px;
  }

  .field {
    display: grid;
    gap: 5px;
    min-width: 0;
  }

  .field.wide { grid-column: 1 / -1; }

  .field > span {
    color: var(--muted);
    font-size: 10px;
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }

  .field em {
    color: var(--accent);
    font-style: normal;
  }

  .field small {
    font-weight: 400;
    letter-spacing: 0;
    text-transform: none;
  }

  input,
  select,
  textarea {
    width: 100%;
    padding: 9px 11px;
    border: 1px solid var(--line-strong);
    border-radius: 8px;
    background: var(--surface);
    color: var(--ink);
    font-size: 13px;
    outline: 0;
  }

  input:focus,
  select:focus,
  textarea:focus {
    border-color: var(--accent);
    box-shadow: 0 0 0 3px var(--accent-soft);
  }

  textarea { resize: vertical; line-height: 1.55; }

  .progress-inputs {
    display: flex;
    align-items: center;
    gap: 5px;
  }

  .progress-inputs span { color: var(--faint); }
  .progress-inputs input { width: 50%; }

  .check {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    align-self: end;
    padding: 9px 11px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--surface);
    font-size: 12px;
    cursor: pointer;
  }

  .check input { width: auto; accent-color: var(--accent); }

  .form-error {
    margin: 0;
    padding: 9px 11px;
    border-radius: 8px;
    background: var(--accent-soft);
    color: var(--danger);
    font-size: 12px;
  }

  .form-actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }

  .form-note {
    margin: -10px 0 0;
    color: var(--faint);
    font-size: 11px;
  }

  .confirm-body { display: grid; gap: 18px; }
  .confirm-body p { margin: 0; color: var(--ink-soft); font-size: 13px; line-height: 1.55; }

  .not-found {
    padding: 80px 20px;
    text-align: center;
    display: grid;
    justify-items: center;
    gap: 8px;
  }

  .not-found h1 { font-size: 38px; margin: 0 0 6px; }

  @media (max-width: 900px) {
    .detail { grid-template-columns: minmax(170px, 220px) 1fr; gap: 26px; }
    .quick-grid { grid-template-columns: 1fr 1fr; }
  }

  @media (max-width: 680px) {
    .detail { grid-template-columns: 1fr; gap: 24px; }
    .cover-column { position: static; max-width: 220px; }
    .quick-grid { grid-template-columns: 1fr 1fr; }
    .cover-column .hero-cover { box-shadow: 0 16px 40px rgba(55, 36, 22, 0.16); }
    .form-grid { grid-template-columns: 1fr; }
    .top-actions .ghost { font-size: 0; gap: 0; padding: 8px; }
    .top-actions .ghost :global(svg) { width: 16px; height: 16px; }
  }

  @media (max-width: 460px) {
    .quick-grid { grid-template-columns: 1fr; }
    .favorite-button { justify-self: start; }
  }
</style>
