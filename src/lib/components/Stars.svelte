<script lang="ts">
  import { Star } from "@lucide/svelte";

  let {
    rating,
    size = 15,
    interactive = false,
    showValue = false,
    onrate,
  }: {
    rating: number | null;
    size?: number;
    interactive?: boolean;
    showValue?: boolean;
    onrate?: (rating: number | null) => void;
  } = $props();

  const value = $derived(rating ?? 0);

  function fill(index: number): number {
    const position = value - index * 2;
    if (position >= 2) return 1;
    if (position >= 1) return 0.5;
    return 0;
  }
</script>

<div class="stars" aria-label={rating ? `${rating} out of 10` : "No rating"}>
  {#each [0, 1, 2, 3, 4] as index}
    <button
      type="button"
      class="star"
      class:interactive
      disabled={!interactive}
      aria-label={`Rate ${(index + 1) * 2} out of 10`}
      onclick={() => interactive && onrate?.((index + 1) * 2)}
    >
      <Star size={size} strokeWidth={1.5} />
      <span class="fill" style={`width:${fill(index) * 100}%`}>
        <Star size={size} strokeWidth={1.5} fill="currentColor" />
      </span>
    </button>
  {/each}
  {#if showValue}
    <span class="value">{rating == null ? "—" : `${rating}/10`}</span>
  {/if}
  {#if interactive && rating != null}
    <button type="button" class="clear" onclick={() => onrate?.(null)} aria-label="Clear rating">×</button>
  {/if}
</div>

<style>
  .stars {
    display: inline-flex;
    align-items: center;
    gap: 1px;
    color: var(--gold);
  }

  .star {
    position: relative;
    display: inline-grid;
    place-items: center;
    width: 18px;
    height: 18px;
    padding: 0;
    border: 0;
    background: none;
    color: var(--faint);
    cursor: default;
  }

  .star.interactive {
    cursor: pointer;
  }

  .star.interactive:hover {
    color: var(--gold);
    transform: translateY(-1px);
  }

  .fill {
    position: absolute;
    inset: 0;
    overflow: hidden;
    color: var(--gold);
    display: inline-flex;
  }

  .value {
    margin-left: 6px;
    color: var(--muted);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }

  .clear {
    margin-left: 2px;
    border: 0;
    background: none;
    color: var(--faint);
    font-size: 15px;
    line-height: 1;
    cursor: pointer;
  }
</style>
