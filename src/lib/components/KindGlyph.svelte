<script lang="ts">
  import {
    BookMarked,
    BookOpen,
    Film,
    Gamepad2,
    GraduationCap,
    Library,
    Music,
    Podcast,
    Sparkles,
    Tv,
  } from "@lucide/svelte";

  let { kind = "other", size = 24 }: { kind?: string; size?: number } = $props();

  const icons: Record<string, typeof Library> = {
    film: Film,
    movie: Film,
    series: Tv,
    tv: Tv,
    anime: Tv,
    manga: BookMarked,
    book: BookOpen,
    game: Gamepad2,
    music: Music,
    podcast: Podcast,
    course: GraduationCap,
    other: Sparkles,
  };

  const Icon = $derived(icons[kind?.toLowerCase()] ?? Library);
</script>

<Icon {size} strokeWidth={1.5} />
