<script lang="ts">
  import { X } from "@lucide/svelte";
  import type { Snippet } from "svelte";

  let {
    title,
    onclose,
    children,
    wide = false,
  }: {
    title: string;
    onclose: () => void;
    children: Snippet;
    wide?: boolean;
  } = $props();
</script>

<svelte:window
  onkeydown={(event) => {
    if (event.key === "Escape") onclose();
  }}
/>

<div class="scrim" role="presentation" onclick={onclose}>
  <section
    class="modal"
    class:wide
    role="dialog"
    aria-modal="true"
    aria-label={title}
    onclick={(event) => event.stopPropagation()}
    onkeydown={(event) => {
      if (event.key === "Escape") onclose();
    }}
  >
    <header>
      <h2 class="serif">{title}</h2>
      <button type="button" class="close" onclick={onclose} aria-label="Close">
        <X size={18} />
      </button>
    </header>
    <div class="body">
      {@render children()}
    </div>
  </section>
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 80;
    background: rgba(20, 14, 10, 0.55);
    backdrop-filter: blur(3px);
    display: grid;
    place-items: center;
    padding: 20px;
    animation: fade 150ms ease;
  }

  .modal {
    width: min(560px, 100%);
    max-height: min(86vh, 900px);
    display: flex;
    flex-direction: column;
    background: var(--surface);
    color: var(--ink);
    border: 1px solid var(--line);
    border-radius: 20px;
    box-shadow: var(--shadow);
    overflow: hidden;
    animation: rise 180ms ease;
  }

  .modal.wide {
    width: min(920px, 100%);
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 18px 20px;
    border-bottom: 1px solid var(--line);
  }

  h2 {
    margin: 0;
    font-size: 22px;
    font-weight: 500;
    letter-spacing: -0.02em;
  }

  .close {
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    border: 1px solid var(--line);
    border-radius: 50%;
    background: var(--surface-2);
    color: var(--muted);
    cursor: pointer;
  }

  .close:hover {
    color: var(--ink);
  }

  .body {
    padding: 20px;
    overflow: auto;
  }

  @keyframes fade {
    from { opacity: 0; }
  }

  @keyframes rise {
    from { opacity: 0; transform: translateY(8px) scale(0.99); }
  }

  @media (max-width: 640px) {
    .scrim {
      padding: 0;
      align-items: end;
    }

    .modal {
      width: 100%;
      max-height: 92vh;
      border-radius: 20px 20px 0 0;
    }

    .body {
      padding: 16px 16px calc(20px + var(--safe-bottom));
    }
  }
</style>
