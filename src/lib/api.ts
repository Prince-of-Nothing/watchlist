import { invoke } from "@tauri-apps/api/core";
import type {
  CoverCandidate,
  CoverSearchResult,
  DeleteResult,
  Device,
  Entry,
  EntryDraft,
  ImportPreview,
  ImportReport,
  ImportRow,
  ImportSource,
  PairingSession,
  PeerView,
  QuickPatch,
  Settings,
  Snapshot,
  SyncLogEntry,
  SyncReport,
  SyncStatus,
  TrashEntry,
  VaultInspection,
} from "./types";

export const api = {
  snapshot: () => invoke<Snapshot>("get_snapshot"),
  reload: () => invoke<Snapshot>("reload_library"),
  createEntry: (draft: EntryDraft) => invoke<Entry>("create_entry", { draft }),
  saveEntry: (entry: Entry) => invoke<Entry>("save_entry", { entry }),
  deleteEntry: (id: string) => invoke<DeleteResult>("delete_entry", { id }),
  restoreEntry: (content: string) => invoke<Snapshot>("restore_entry", { content }),
  listTrash: () => invoke<TrashEntry[]>("list_trash"),
  restoreTrashed: (id: string) => invoke<Snapshot>("restore_trashed", { id }),
  purgeTrashed: (id: string) => invoke<TrashEntry[]>("purge_trashed", { id }),
  emptyTrash: () => invoke<TrashEntry[]>("empty_trash"),
  quickUpdate: (id: string, patch: QuickPatch) =>
    invoke<Entry>("quick_update", { id, patch }),
  bulkUpdate: (ids: string[], patch: QuickPatch) =>
    invoke<Snapshot>("bulk_update", { ids, patch }),
  bulkDelete: (ids: string[]) => invoke<Snapshot>("bulk_delete", { ids }),

  searchCovers: (query: string, kind: string) =>
    invoke<CoverSearchResult>("search_covers", { query, kind }),
  setCoverCandidate: (id: string, candidate: CoverCandidate) =>
    invoke<Entry>("set_cover_candidate", { id, candidate }),
  setCoverUrl: (id: string, url: string) =>
    invoke<Entry>("set_cover_url", { id, url }),
  setCoverBase64: (id: string, data: string) =>
    invoke<Entry>("set_cover_base64", { id, data }),
  removeCover: (id: string) => invoke<Entry>("remove_cover", { id }),
  fetchMissingCovers: () =>
    invoke<{ checked: number; found: number; errors: string[] }>(
      "fetch_missing_covers",
    ),

  previewImport: (source: ImportSource, input: string, fileName?: string | null) =>
    invoke<ImportPreview>("preview_import", {
      source,
      input,
      file_name: fileName ?? null,
    }),
  previewOldVaultFiles: (files: { name: string; content: string }[]) =>
    invoke<ImportPreview>("preview_old_vault_files", { files }),
  applyImport: (rows: ImportRow[], includeDuplicates: boolean) =>
    invoke<ImportReport>("apply_import", {
      rows,
      include_duplicates: includeDuplicates,
    }),

  exportLibrary: (format: "csv" | "json" | "markdown") =>
    invoke<string>("export_library", { format }),

  getSettings: () => invoke<Settings>("get_settings"),
  saveSettings: (settings: Settings) =>
    invoke<Settings>("save_settings", { settings }),
  updateDeviceName: (name: string) =>
    invoke<Device>("update_device_name", { name }),
  inspectVault: (path: string) =>
    invoke<VaultInspection>("inspect_vault", { path }),
  chooseVault: (path: string) => invoke<Snapshot>("choose_vault", { path }),
  conflicts: () => invoke<Snapshot["conflicts"]>("list_conflicts"),
  restoreConflict: (name: string) => invoke<Snapshot>("restore_conflict", { name }),
  deleteConflict: (name: string) => invoke<Snapshot>("delete_conflict", { name }),

  startPairing: () => invoke<PairingSession>("start_pairing"),
  stopPairing: () => invoke<void>("stop_pairing"),
  listPeers: () => invoke<PeerView[]>("list_peers"),
  listDiscovered: () =>
    invoke<{ id: string; name: string; addr: string; lastSeen: string }[]>(
      "list_discovered_peers",
    ),
  pairPeer: (addr: string, code: string) =>
    invoke<PeerView>("pair_peer", { addr, code }),
  forgetPeer: (id: string) => invoke<void>("forget_peer", { id }),
  syncPeer: (id: string) => invoke<SyncReport>("sync_peer", { id }),
  syncAll: () => invoke<SyncReport[]>("sync_all"),
  syncLog: () => invoke<SyncLogEntry[]>("list_sync_log"),
  syncStatus: () => invoke<SyncStatus>("get_sync_status"),
};
