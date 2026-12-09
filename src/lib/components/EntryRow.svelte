<script lang="ts">
  import { Check, Heart, Star } from "@lucide/svelte";
  import type { Entry } from "../types";
  import { progressLabel, relativeTime, statusTone } from "../format";
  import { store } from "../state.svelte";
  import CoverImage from "./CoverImage.svelte";

  let { entry, onfavorite }: { entry: Entry; onfavorite: (entry: Entry) => void } =
    $props();

  const progress = $derived(progressLabel(entry));

  function open() {
    if (store.bulkMode) {
      store.toggleSelected(entry.id);
      return;
    }
    store.navigate(`/entry/${entry.id}`);
  }
</script>

<article class="row" class:selected={store.isSelected(entry.id)}>
  {#if store.bulkMode}
    <button
      type="button"
      class="select"
      class:on={store.isSelected(entry.id)}
      aria-pressed={store.isSelected(entry.id)}
      aria-label={`${store.isSelected(entry.id) ? "Deselect" : "Select"} ${entry.title}`}
      onclick={() => store.toggleSelected(entry.id)}
    >
      {#if store.isSelected(entry.id)}<Check size={15} />{/if}
    </button>
  {/if}
  <button type="button" class="main" onclick={open}>
    <span class="thumb">
      <CoverImage
        cover={entry.cover}
        base={store.coverBase}
        title={entry.title}
        kind={entry.kind}
      />
    </span>
    <span class="details">
      <span class="title-line">
        <span class="title">{entry.title}</span>
        <span class="badge {statusTone(entry.status)}">{entry.status.replace("_", " ")}</span>
      </span>
      <span class="sub">{entry.kind} · {entry.category}</span>
      {#if entry.tags.length}
        <span class="tags">
          {#each entry.tags.slice(0, 4) as tag}
            <span>{tag}</span>
          {/each}
        </span>
      {/if}
    </span>
    <span class="numbers">
      {#if entry.rating != null}
        <span class="rating"><Star size={12} fill="currentColor" /> {entry.rating}</span>
      {:else}
        <span class="rating empty">—</span>
      {/if}
      {#if progress}<span class="progress">{progress}</span>{/if}
      <span class="updated">{relativeTime(entry.updated)}</span>
    </span>
  </button>
  <button
    type="button"
    class="favorite"
    class:on={entry.favorite}
    onclick={() => onfavorite(entry)}
    aria-label={entry.favorite ? "Remove from favourites" : "Add to favourites"}
  >
    <Heart size={16} fill={entry.favorite ? "currentColor" : "none"} />
  </button>
</article>

<style>
  .row {
    display: flex;
    align-items: stretch;
    gap: 4px;
    border: 1px solid var(--line);
    border-radius: 13px;
    background: var(--surface);
    overflow: hidden;
  }

  .row:hover {
    border-color: var(--line-strong);
  }

  .row.selected {
    border-color: var(--accent);
    box-shadow: 0 0 0 2px var(--accent-soft);
  }

  .select {
    display: grid;
    place-items: center;
    width: 38px;
    flex: none;
    border: 0;
    border-right: 1px solid var(--line);
    background: transparent;
    color: var(--accent-ink);
    cursor: pointer;
  }

  .select.on {
    background: var(--accent);
  }

  .main {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 9px 12px 9px 9px;
    border: 0;
    background: none;
    text-align: left;
    color: inherit;
    cursor: pointer;
    min-width: 0;
  }

  .thumb {
    width: 52px;
    height: 78px;
    flex: none;
    border-radius: 7px;
    overflow: hidden;
    border: 1px solid var(--line);
  }

  .details {
    display: grid;
    gap: 3px;
    flex: 1;
    min-width: 0;
  }

  .title-line {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  .title {
    font-family: var(--font-display);
    font-size: 17px;
    color: var(--ink);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .badge {
    flex: none;
    padding: 2px 7px;
    border-radius: 5px;
    background: var(--surface-2);
    color: var(--muted);
    font-size: 9px;
    font-weight: 700;
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }

  .badge.tone-in_progress { color: var(--sage); background: var(--sage-soft); }
  .badge.tone-planned { color: var(--accent); background: var(--accent-soft); }
  .badge.tone-on_hold { color: var(--gold); background: var(--gold-soft); }
  .badge.tone-completed { color: var(--sage); background: var(--sage-soft); }
  .badge.tone-dropped { color: var(--muted); }

  .sub {
    color: var(--muted);
    font-size: 12px;
    text-transform: capitalize;
  }

  .tags {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }

  .tags span {
    padding: 1px 6px;
    border-radius: 4px;
    background: var(--surface-2);
    color: var(--faint);
    font-size: 10px;
  }

  .numbers {
    display: grid;
    justify-items: end;
    gap: 3px;
    min-width: 84px;
    font-size: 11px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }

  .rating {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    color: var(--gold);
    font-weight: 600;
  }

  .rating.empty {
    color: var(--faint);
  }

  .updated {
    font-size: 10px;
    color: var(--faint);
  }

  .favorite {
    display: grid;
    place-items: center;
    width: 42px;
    border: 0;
    border-left: 1px solid var(--line);
    background: transparent;
    color: var(--faint);
    cursor: pointer;
    flex: none;
  }

  .favorite.on {
    color: var(--accent);
  }

  .favorite:hover {
    background: var(--surface-2);
  }

  @media (max-width: 640px) {
    .main {
      gap: 10px;
      padding: 8px;
    }

    .thumb {
      width: 44px;
      height: 66px;
    }

    .title {
      font-size: 15px;
    }

    .tags,
    .numbers {
      display: none;
    }
  }
</style>
