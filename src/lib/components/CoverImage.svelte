<script lang="ts">
  import { coverUrl } from "../format";
  import KindGlyph from "./KindGlyph.svelte";

  let {
    cover,
    base,
    title,
    kind = "other",
    thumb = true,
  }: {
    cover: string | null;
    base: string;
    title: string;
    kind?: string;
    thumb?: boolean;
  } = $props();

  let failed = $state(false);
  const url = $derived(coverUrl(base, cover, thumb));
  const initials = $derived(
    title
      .split(/\s+/)
      .filter(Boolean)
      .slice(0, 2)
      .map((word) => word[0]?.toUpperCase())
      .join(""),
  );

  $effect(() => {
    url;
    failed = false;
  });
</script>

<div class="cover-image" data-kind={kind}>
  {#if url && !failed}
    <img src={url} alt={`Cover for ${title}`} loading="lazy" onerror={() => (failed = true)} />
  {:else}
    <div class="fallback" aria-hidden="true">
      <KindGlyph {kind} size={28} />
      <span>{initials || "W"}</span>
    </div>
  {/if}
</div>

<style>
  .cover-image {
    position: relative;
    width: 100%;
    height: 100%;
    background: var(--surface-2);
    overflow: hidden;
  }

  img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .fallback {
    width: 100%;
    height: 100%;
    display: grid;
    place-items: center;
    align-content: center;
    gap: 8px;
    color: var(--muted);
    background:
      linear-gradient(145deg, transparent 0 55%, color-mix(in srgb, var(--accent) 8%, transparent) 55% 100%),
      repeating-linear-gradient(90deg, transparent 0 17px, color-mix(in srgb, var(--ink) 4%, transparent) 17px 18px),
      var(--surface-2);
  }

  .fallback span {
    font-family: var(--font-display);
    font-size: 22px;
    color: var(--ink-soft);
  }
</style>
