<script lang="ts">
  import { Check, Heart, Star } from "@lucide/svelte";
  import type { Entry } from "../types";
  import { progressLabel, progressPercent, statusTone } from "../format";
  import { store } from "../state.svelte";
  import CoverImage from "./CoverImage.svelte";

  let { entry, onfavorite }: { entry: Entry; onfavorite: (entry: Entry) => void } =
    $props();

  const percent = $derived(progressPercent(entry));
  const progress = $derived(progressLabel(entry));

  function open() {
    if (store.bulkMode) {
      store.toggleSelected(entry.id);
      return;
    }
    store.navigate(`/entry/${entry.id}`);
  }
</script>

<article class="card" class:selected={store.isSelected(entry.id)}>
  {#if store.bulkMode}
    <button
      type="button"
      class="select"
      class:on={store.isSelected(entry.id)}
      aria-pressed={store.isSelected(entry.id)}
      aria-label={`${store.isSelected(entry.id) ? "Deselect" : "Select"} ${entry.title}`}
      onclick={() => store.toggleSelected(entry.id)}
    >
      {#if store.isSelected(entry.id)}<Check size={14} />{/if}
    </button>
  {/if}
  <button type="button" class="cover-button" onclick={open} aria-label={`Open ${entry.title}`}>
    <CoverImage
      cover={entry.cover}
      base={store.coverBase}
      title={entry.title}
      kind={entry.kind}
    />
    <span class="status {statusTone(entry.status)}">{entry.status.replace("_", " ")}</span>
    {#if entry.rating != null}
      <span class="rating"><Star size={11} fill="currentColor" /> {entry.rating}</span>
    {/if}
  </button>

  <button
    type="button"
    class="favorite"
    class:on={entry.favorite}
    aria-label={entry.favorite ? "Remove from favourites" : "Add to favourites"}
    onclick={() => onfavorite(entry)}
  >
    <Heart size={15} fill={entry.favorite ? "currentColor" : "none"} />
  </button>

  <button type="button" class="meta" onclick={open}>
    <span class="title" title={entry.title}>{entry.title}</span>
    <span class="sub">{entry.kind} · {entry.category}</span>
    {#if progress}
      <span class="progress-row">
        <span class="bar"><span style={`width:${percent ?? 0}%`}></span></span>
        <span>{progress}</span>
      </span>
    {/if}
  </button>
</article>

<style>
  .card {
    position: relative;
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .select {
    position: absolute;
    top: 8px;
    left: 8px;
    z-index: 3;
    display: grid;
    place-items: center;
    width: 25px;
    height: 25px;
    border: 1px solid var(--line-strong);
    border-radius: 50%;
    background: color-mix(in srgb, var(--surface) 88%, transparent);
    color: var(--accent-ink);
    cursor: pointer;
    backdrop-filter: blur(6px);
  }

  .select.on {
    background: var(--accent);
    border-color: var(--accent);
  }

  .card.selected .cover-button {
    border-color: var(--accent);
    box-shadow: 0 0 0 2px var(--accent-soft);
  }

  .cover-button {
    position: relative;
    display: block;
    aspect-ratio: 2 / 3;
    width: 100%;
    padding: 0;
    border: 1px solid var(--line-strong);
    border-radius: 10px;
    overflow: hidden;
    background: var(--surface-2);
    box-shadow: 0 7px 18px rgba(50, 34, 22, 0.08);
    cursor: pointer;
    transition: transform 180ms ease, box-shadow 180ms ease;
  }

  .card:hover .cover-button {
    transform: translateY(-3px);
    box-shadow: 0 14px 30px rgba(50, 34, 22, 0.16);
  }

  .status {
    position: absolute;
    left: 8px;
    bottom: 8px;
    padding: 3px 7px;
    border-radius: 6px;
    background: color-mix(in srgb, var(--surface) 90%, transparent);
    color: var(--ink-soft);
    font-size: 9px;
    font-weight: 700;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    backdrop-filter: blur(6px);
  }

  .status.tone-in_progress { color: var(--sage); }
  .status.tone-planned { color: var(--accent); }
  .status.tone-on_hold { color: var(--gold); }
  .status.tone-completed { color: var(--sage); }
  .status.tone-dropped { color: var(--muted); }

  .rating {
    position: absolute;
    right: 8px;
    bottom: 8px;
    display: inline-flex;
    align-items: center;
    gap: 3px;
    padding: 3px 6px;
    border-radius: 6px;
    background: color-mix(in srgb, var(--surface) 90%, transparent);
    color: var(--gold);
    font-size: 10px;
    font-weight: 700;
    backdrop-filter: blur(6px);
  }

  .favorite {
    position: absolute;
    top: 8px;
    right: 8px;
    z-index: 2;
    display: grid;
    place-items: center;
    width: 29px;
    height: 29px;
    border: 0;
    border-radius: 50%;
    background: color-mix(in srgb, var(--surface) 82%, transparent);
    color: var(--muted);
    box-shadow: 0 2px 8px rgba(20, 14, 10, 0.12);
    opacity: 0;
    transform: scale(0.92);
    transition: opacity 150ms ease, transform 150ms ease, color 150ms ease;
    cursor: pointer;
  }

  .card:hover .favorite,
  .favorite.on {
    opacity: 1;
    transform: scale(1);
  }

  .favorite.on {
    color: var(--accent);
  }

  .favorite:hover {
    background: var(--surface);
  }

  .meta {
    display: grid;
    gap: 2px;
    padding: 8px 2px 0;
    border: 0;
    background: none;
    text-align: left;
    color: inherit;
    cursor: pointer;
  }

  .title {
    font-size: 13px;
    font-weight: 600;
    line-height: 1.3;
    overflow: hidden;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    -webkit-box-orient: vertical;
  }

  .sub {
    font-size: 10.5px;
    color: var(--muted);
    text-transform: capitalize;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .progress-row {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 9.5px;
    color: var(--faint);
    font-variant-numeric: tabular-nums;
  }

  .bar {
    flex: 1;
    height: 3px;
    border-radius: 999px;
    background: var(--line);
    overflow: hidden;
  }

  .bar span {
    display: block;
    height: 100%;
    background: var(--sage);
  }

  @media (max-width: 820px) {
    .favorite {
      opacity: 1;
      transform: none;
    }

    .title {
      font-size: 12px;
    }
  }
</style>
