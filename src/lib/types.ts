export type Status = "planned" | "in_progress" | "on_hold" | "completed" | "dropped";

export const STATUSES: Status[] = [
  "planned",
  "in_progress",
  "on_hold",
  "completed",
  "dropped",
];

export const STATUS_LABELS: Record<Status, string> = {
  planned: "Planned",
  in_progress: "In progress",
  on_hold: "On hold",
  completed: "Completed",
  dropped: "Dropped",
};

export const KIND_PRESETS = [
  "film",
  "series",
  "anime",
  "manga",
  "book",
  "game",
  "music",
  "podcast",
  "course",
  "other",
];

export interface Entry {
  id: string;
  title: string;
  kind: string;
  category: string;
  tags: string[];
  status: Status;
  rating: number | null;
  progressCurrent: number | null;
  progressTotal: number | null;
  favorite: boolean;
  cover: string | null;
  coverSource: string | null;
  source: string | null;
  notes: string;
  created: string;
  updated: string;
  modifiedBy: string;
}

export interface EntryDraft {
  title: string;
  kind: string;
  category: string;
  tags: string[];
  status: Status;
  rating: number | null;
  progressCurrent: number | null;
  progressTotal: number | null;
  favorite: boolean;
  source: string | null;
  notes: string;
}

export interface Stats {
  total: number;
  planned: number;
  inProgress: number;
  onHold: number;
  completed: number;
  dropped: number;
  favorites: number;
  rated: number;
  averageRating: number | null;
}

export interface VaultIssue {
  path: string;
  message: string;
}

export interface Device {
  id: string;
  name: string;
}

export interface Settings {
  theme: "system" | "light" | "dark";
  amoled: boolean;
  accent: "vermilion" | "teal" | "plum" | "gold";
  defaultView: "grid" | "list";
  defaultSort: SortKey;
  defaultCategoryFilter: string;
  confirmDelete: boolean;
  autoFetchCovers: boolean;
  autoSync: boolean;
  vaultPath: string | null;
  trashRetentionDays: number;
}

export type SortKey = "updated" | "created" | "title" | "rating" | "progress" | "status";

export interface PeerView {
  id: string;
  name: string;
  addr: string | null;
  pairedAt: string;
  lastSync: string | null;
}

export interface ConflictFile {
  name: string;
  path: string;
  modifiedAt: string | null;
  preview: string;
}

export interface Snapshot {
  entries: Entry[];
  issues: VaultIssue[];
  stats: Stats;
  vaultPath: string;
  vaultVersion: number;
  vaultError: string | null;
  device: Device;
  settings: Settings;
  peers: PeerView[];
  conflicts: ConflictFile[];
  coverBase: string;
  syncPort: number;
  syncError: string | null;
  platform: "android" | "windows" | "linux" | "desktop";
}

export interface DeleteResult {
  snapshot: Snapshot;
  undo: string | null;
}

export interface TrashEntry {
  id: string;
  title: string;
  deletedAt: string;
}

export interface CoverCandidate {
  provider: string;
  title: string;
  subtitle: string | null;
  imageUrl: string;
  thumbUrl: string;
  sourceUrl: string | null;
}

export interface CoverSearchResult {
  candidates: CoverCandidate[];
  issues: string[];
}

export type ImportSource =
  | "anilist"
  | "mal_xml"
  | "kitsu"
  | "letterboxd_csv"
  | "goodreads_csv"
  | "storygraph_csv"
  | "trakt_csv"
  | "imdb_csv"
  | "generic_csv"
  | "generic_json"
  | "old_vault"
  | "netflix_csv";

export interface ImportRow {
  sourceKey: string | null;
  title: string;
  kind: string;
  category: string;
  tags: string[];
  status: Status;
  rating: number | null;
  progressCurrent: number | null;
  progressTotal: number | null;
  coverUrl: string | null;
  sourceUrl: string | null;
  notes: string;
  localCover: string | null;
}

export interface PreviewRow {
  row: ImportRow;
  duplicate: boolean;
}

export interface ImportPreview {
  source: ImportSource;
  rows: PreviewRow[];
  newCount: number;
  duplicateCount: number;
  issues: string[];
}

export interface ImportedEntry {
  id: string;
  title: string;
  coverUrl: string | null;
  localCover: string | null;
}

export interface ImportReport {
  created: number;
  skipped: number;
  entries: ImportedEntry[];
  errors: string[];
}

export interface SyncReport {
  peerId: string;
  peerName: string;
  pulled: number;
  pushed: number;
  deleted: number;
  conflicts: number;
  errors: string[];
  startedAt: string;
  finishedAt: string;
}

export interface PairingSession {
  code: string;
  expiresAt: string;
  attempts: number;
}

export interface DiscoveredPeer {
  id: string;
  name: string;
  addr: string;
  lastSeen: string;
}

export interface SyncLogEntry {
  at: string;
  peerId: string;
  peerName: string;
  pulled: number;
  pushed: number;
  deleted: number;
  conflicts: number;
  error: string | null;
}

export interface SyncStatus {
  serverPort: number;
  pairingActive: boolean;
  syncError: string | null;
  device: Device;
}

export interface VaultInspection {
  path: string;
  exists: boolean;
  hasMarker: boolean;
  formatVersion: number | null;
  entryCount: number;
  isEmpty: boolean;
}

export type QuickPatch = {
  status?: Status;
  rating?: number;
  clearRating?: boolean;
  favorite?: boolean;
  progressCurrent?: number;
  progressTotal?: number;
  clearProgress?: boolean;
};

export type Route =
  | { name: "library" }
  | { name: "entry"; id: string }
  | { name: "imports" }
  | { name: "devices" }
  | { name: "settings" };
