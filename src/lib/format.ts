import type { Entry, Status } from "./types";

export function coverUrl(
  base: string,
  cover: string | null | undefined,
  thumb = false,
): string | null {
  if (!cover) return null;
  const filename = cover.split("/").pop();
  if (!filename) return null;
  const hash = filename.replace(/\.jpg$/i, "").replace(/\.t$/i, "");
  if (!/^[a-f0-9]{64}$/i.test(hash)) return null;
  return `${base}/${hash}${thumb ? "?thumb=1" : ""}`;
}

export function statusTone(status: Status): string {
  return `tone-${status}`;
}

export function progressLabel(entry: Entry): string | null {
  if (entry.progressCurrent == null && entry.progressTotal == null) return null;
  if (entry.progressCurrent != null && entry.progressTotal != null) {
    return `${entry.progressCurrent} / ${entry.progressTotal}`;
  }
  return String(entry.progressCurrent ?? entry.progressTotal);
}

export function progressPercent(entry: Entry): number | null {
  if (entry.progressCurrent == null || entry.progressTotal == null || entry.progressTotal <= 0) {
    return null;
  }
  return Math.min(100, Math.round((entry.progressCurrent / entry.progressTotal) * 100));
}

export function formatDate(value: string | null | undefined): string {
  if (!value) return "Never";
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return "Unknown";
  return new Intl.DateTimeFormat(undefined, {
    year: "numeric",
    month: "short",
    day: "numeric",
  }).format(date);
}

export function relativeTime(value: string | null | undefined): string {
  if (!value) return "Never";
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return "Unknown";
  const seconds = Math.round((date.getTime() - Date.now()) / 1000);
  const abs = Math.abs(seconds);
  const formatter = new Intl.RelativeTimeFormat(undefined, { numeric: "auto" });
  if (abs < 60) return formatter.format(seconds, "second");
  if (abs < 3600) return formatter.format(Math.round(seconds / 60), "minute");
  if (abs < 86400) return formatter.format(Math.round(seconds / 3600), "hour");
  if (abs < 86400 * 30) return formatter.format(Math.round(seconds / 86400), "day");
  return formatDate(value);
}

export function kindLabel(kind: string): string {
  const value = kind.trim();
  if (!value) return "Other";
  return value.charAt(0).toUpperCase() + value.slice(1).toLowerCase();
}

export function ratingText(rating: number | null): string {
  return rating == null ? "—" : `${rating}/10`;
}

export function parseTags(value: string): string[] {
  return value
    .split(/[,;]/)
    .map((tag) => tag.trim())
    .filter(Boolean)
    .filter((tag, index, all) => all.findIndex((other) => other.toLowerCase() === tag.toLowerCase()) === index);
}

export function entrySubtitle(entry: Entry): string {
  return [kindLabel(entry.kind), entry.category].filter(Boolean).join(" · ");
}

export function plural(count: number, one: string, many = `${one}s`): string {
  return `${count} ${count === 1 ? one : many}`;
}
