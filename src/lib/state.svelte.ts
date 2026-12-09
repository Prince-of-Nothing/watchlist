import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { api } from "./api";
import type {
  CoverCandidate,
  Entry,
  EntryDraft,
  ImportPreview,
  ImportReport,
  ImportRow,
  ImportSource,
  PairingSession,
  PeerView,
  QuickPatch,
  Route,
  Settings,
  Snapshot,
  SortKey,
  Status,
  SyncLogEntry,
  SyncReport,
} from "./types";

export interface Toast {
  message: string;
  type: "info" | "success" | "error";
  action?: { label: string; run: () => void | Promise<void> };
}

export interface CoverProgress {
  done: number;
  total: number;
  title: string;
  found: boolean;
}

const STATUS_ORDER: Record<Status, number> = {
  in_progress: 0,
  planned: 1,
  on_hold: 2,
  completed: 3,
  dropped: 4,
};

function parseRoute(): Route {
  const hash = window.location.hash.replace(/^#\/?/, "");
  const [head, ...rest] = hash.split("/");
  if (head === "entry") return { name: "entry", id: rest.join("/") || "new" };
  if (head === "imports") return { name: "imports" };
  if (head === "devices") return { name: "devices" };
  if (head === "settings") return { name: "settings" };
  return { name: "library" };
}

function matchesSearch(entry: Entry, query: string): boolean {
  if (!query) return true;
  const haystack = [
    entry.title,
    entry.kind,
    entry.category,
    entry.tags.join(" "),
    entry.notes,
  ]
    .join(" ")
    .toLowerCase();
  return query
    .toLowerCase()
    .split(/\s+/)
    .filter(Boolean)
    .every((term) => haystack.includes(term));
}

class Store {
  snapshot = $state<Snapshot | null>(null);
  loading = $state(true);
  fatal = $state<string | null>(null);
  route = $state<Route>(parseRoute());

  search = $state("");
  statusFilter = $state<Status | "all">("all");
  kindFilter = $state("all");
  categoryFilter = $state("all");
  favoritesOnly = $state(false);
  coverFilter = $state<"all" | "with" | "without">("all");
  sort = $state<SortKey>("updated");
  view = $state<"grid" | "list">("grid");

  toast = $state<Toast | null>(null);
  bulkMode = $state(false);
  selectedIds = $state<string[]>([]);
  coverProgress = $state<CoverProgress | null>(null);
  syncBusy = $state(false);
  importBusy = $state(false);
  lastSyncReports = $state<SyncReport[]>([]);

  private initialized = false;
  private toastTimer: ReturnType<typeof setTimeout> | undefined;
  private refreshTimer: ReturnType<typeof setTimeout> | undefined;
  private unlisten: UnlistenFn[] = [];

  get entries(): Entry[] {
    return this.snapshot?.entries ?? [];
  }

  get settings(): Settings | null {
    return this.snapshot?.settings ?? null;
  }

  get stats() {
    return (
      this.snapshot?.stats ?? {
        total: 0,
        planned: 0,
        inProgress: 0,
        onHold: 0,
        completed: 0,
        dropped: 0,
        favorites: 0,
        rated: 0,
        averageRating: null,
      }
    );
  }

  get filtered(): Entry[] {
    const list = this.entries.filter((entry) => {
      if (!matchesSearch(entry, this.search)) return false;
      if (this.statusFilter !== "all" && entry.status !== this.statusFilter) return false;
      if (this.kindFilter !== "all" && entry.kind !== this.kindFilter) return false;
      if (this.categoryFilter !== "all" && entry.category !== this.categoryFilter) return false;
      if (this.favoritesOnly && !entry.favorite) return false;
      if (this.coverFilter === "with" && !entry.cover) return false;
      if (this.coverFilter === "without" && entry.cover) return false;
      return true;
    });

    return list.sort((left, right) => {
      switch (this.sort) {
        case "title":
          return left.title.localeCompare(right.title);
        case "created":
          return right.created.localeCompare(left.created);
        case "rating":
          return (right.rating ?? -1) - (left.rating ?? -1);
        case "progress": {
          const fraction = (entry: Entry) =>
            entry.progressTotal && entry.progressCurrent != null
              ? entry.progressCurrent / entry.progressTotal
              : -1;
          return fraction(right) - fraction(left);
        }
        case "status":
          return STATUS_ORDER[left.status] - STATUS_ORDER[right.status];
        case "updated":
        default:
          return right.updated.localeCompare(left.updated);
      }
    });
  }

  get kindOptions(): string[] {
    return [...new Set(this.entries.map((entry) => entry.kind))].sort();
  }

  get tagOptions(): string[] {
    return [...new Set(this.entries.flatMap((entry) => entry.tags))].sort((a, b) =>
      a.localeCompare(b),
    );
  }

  get categoryOptions(): string[] {
    return [...new Set(this.entries.map((entry) => entry.category))].sort((a, b) =>
      a.localeCompare(b),
    );
  }

  get filtersActive(): boolean {
    return (
      this.search.trim() !== "" ||
      this.statusFilter !== "all" ||
      this.kindFilter !== "all" ||
      this.categoryFilter !== "all" ||
      this.favoritesOnly ||
      this.coverFilter !== "all"
    );
  }

  get coverBase(): string {
    return this.snapshot?.coverBase ?? "http://cover.localhost";
  }

  get isAndroid(): boolean {
    return this.snapshot?.platform === "android";
  }

  entry(id: string | null | undefined): Entry | null {
    if (!id) return null;
    return this.entries.find((entry) => entry.id === id) ?? null;
  }

  async init() {
    if (this.initialized) return;
    this.initialized = true;
    window.addEventListener("hashchange", () => {
      this.route = parseRoute();
    });
    try {
      await this.refresh(true);
      this.view = this.snapshot?.settings.defaultView ?? "grid";
      this.sort = this.snapshot?.settings.defaultSort ?? "updated";
      this.categoryFilter = this.snapshot?.settings.defaultCategoryFilter ?? "all";
      this.applyTheme();
      this.setupListeners();
    } catch (error) {
      this.fatal = String(error);
    } finally {
      this.loading = false;
    }
  }

  async refresh(first = false): Promise<void> {
    try {
      const snapshot = await api.snapshot();
      this.snapshot = snapshot;
      if (!first) {
        this.applyTheme();
      }
      this.fatal = null;
    } catch (error) {
      if (first) throw error;
      this.showToast(String(error), "error");
    }
  }

  private setupListeners() {
    void listen("library-changed", () => {
      if (this.refreshTimer) clearTimeout(this.refreshTimer);
      this.refreshTimer = setTimeout(() => void this.refresh(), 120);
    }).then((unlisten) => this.unlisten.push(unlisten));

    void listen("cover-progress", (event) => {
      this.coverProgress = event.payload as CoverProgress;
      if (this.coverProgress.done >= this.coverProgress.total) {
        setTimeout(() => {
          this.coverProgress = null;
        }, 1800);
      }
    }).then((unlisten) => this.unlisten.push(unlisten));

    void listen("sync-status", (event) => {
      const payload = event.payload as SyncReport | SyncReport[];
      const reports = Array.isArray(payload) ? payload : [payload];
      this.lastSyncReports = reports;
      this.syncBusy = false;
    }).then((unlisten) => this.unlisten.push(unlisten));

    const media = window.matchMedia("(prefers-color-scheme: dark)");
    media.addEventListener("change", () => {
      if (this.settings?.theme === "system") this.applyTheme();
    });
  }

  dispose() {
    this.unlisten.forEach((unlisten) => unlisten());
    this.unlisten = [];
  }

  applyTheme(settings: Settings | null = this.settings) {
    if (!settings) return;
    const dark =
      settings.theme === "dark" ||
      (settings.theme === "system" &&
        window.matchMedia("(prefers-color-scheme: dark)").matches);
    document.documentElement.dataset.theme = dark ? "dark" : "light";
    document.documentElement.dataset.amoled = String(settings.amoled);
    document.documentElement.dataset.accent = settings.accent;
  }

  navigate(path: string) {
    if (this.bulkMode) {
      this.bulkMode = false;
      this.selectedIds = [];
    }
    window.location.hash = path.startsWith("#") ? path : `#${path}`;
    this.route = parseRoute();
  }

  showToast(
    message: string,
    type: Toast["type"] = "info",
    action?: Toast["action"],
  ) {
    this.toast = { message, type, action };
    if (this.toastTimer) clearTimeout(this.toastTimer);
    this.toastTimer = setTimeout(
      () => {
        this.toast = null;
      },
      action ? 8000 : 4200,
    );
  }

  clearFilters() {
    this.search = "";
    this.statusFilter = "all";
    this.kindFilter = "all";
    this.favoritesOnly = false;
    this.coverFilter = "all";
    this.setCategoryFilter("all");
  }

  async setView(view: "grid" | "list") {
    this.view = view;
    await this.patchSettings({ defaultView: view });
  }

  async setSort(sort: SortKey) {
    this.sort = sort;
    await this.patchSettings({ defaultSort: sort });
  }

  async setCategoryFilter(category: string) {
    this.categoryFilter = category;
    await this.patchSettings({ defaultCategoryFilter: category });
  }

  async patchSettings(patch: Partial<Settings>) {
    if (!this.snapshot) return;
    const settings = { ...this.snapshot.settings, ...patch };
    try {
      const saved = await api.saveSettings(settings);
      this.snapshot.settings = saved;
      this.applyTheme(saved);
    } catch (error) {
      this.showToast(String(error), "error");
    }
  }

  async setTheme(theme: Settings["theme"]) {
    await this.patchSettings({ theme });
  }

  async setAmoled(amoled: boolean) {
    await this.patchSettings({ amoled });
  }

  async setAccent(accent: Settings["accent"]) {
    await this.patchSettings({ accent });
  }

  async setDeviceName(name: string) {
    try {
      const device = await api.updateDeviceName(name);
      if (this.snapshot) this.snapshot.device = device;
      this.showToast("Device name updated.", "success");
    } catch (error) {
      this.showToast(String(error), "error");
    }
  }

  async createEntry(draft: EntryDraft): Promise<Entry> {
    const entry = await api.createEntry(draft);
    await this.refresh();
    return entry;
  }

  async saveEntry(entry: Entry): Promise<Entry> {
    const saved = await api.saveEntry(entry);
    await this.refresh();
    return saved;
  }

  async deleteEntry(id: string) {
    const result = await api.deleteEntry(id);
    this.snapshot = result.snapshot;
    const undo = result.undo;
    this.showToast(
      "Entry deleted. A sync tombstone was written.",
      "success",
      undo
        ? {
            label: "Undo",
            run: async () => {
              try {
                this.snapshot = await api.restoreEntry(undo);
                this.showToast("Entry restored.", "success");
              } catch (error) {
                this.showToast(String(error), "error");
              }
            },
          }
        : undefined,
    );
  }

  async quickUpdate(id: string, patch: QuickPatch) {
    await api.quickUpdate(id, patch);
    await this.refresh();
  }

  toggleBulkMode() {
    this.bulkMode = !this.bulkMode;
    this.selectedIds = [];
  }

  toggleSelected(id: string) {
    this.selectedIds = this.selectedIds.includes(id)
      ? this.selectedIds.filter((value) => value !== id)
      : [...this.selectedIds, id];
  }

  isSelected(id: string) {
    return this.selectedIds.includes(id);
  }

  selectAllVisible() {
    this.selectedIds = this.filtered.map((entry) => entry.id);
  }

  async bulkUpdate(patch: QuickPatch) {
    if (!this.selectedIds.length) return;
    const count = this.selectedIds.length;
    try {
      this.snapshot = await api.bulkUpdate([...this.selectedIds], patch);
      this.bulkMode = false;
      this.selectedIds = [];
      this.showToast(`Updated ${count} ${count === 1 ? "entry" : "entries"}.`, "success");
    } catch (error) {
      this.showToast(String(error), "error");
    }
  }

  async bulkDelete() {
    if (!this.selectedIds.length) return;
    const count = this.selectedIds.length;
    try {
      this.snapshot = await api.bulkDelete([...this.selectedIds]);
      this.bulkMode = false;
      this.selectedIds = [];
      this.showToast(
        `Moved ${count} ${count === 1 ? "entry" : "entries"} to trash.`,
        "success",
      );
    } catch (error) {
      this.showToast(String(error), "error");
    }
  }

  async restoreConflict(name: string) {
    this.snapshot = await api.restoreConflict(name);
    this.showToast("Conflict version restored.", "success");
  }

  async deleteConflict(name: string) {
    this.snapshot = await api.deleteConflict(name);
    this.showToast("Conflict copy deleted.", "success");
  }

  async chooseVault(path: string) {
    const snapshot = await api.chooseVault(path);
    this.snapshot = snapshot;
    this.applyTheme();
    this.navigate("/");
    this.showToast("Vault opened. The previous folder was left untouched.", "success");
  }

  async exportLibrary(format: "csv" | "json" | "markdown") {
    try {
      const path = await api.exportLibrary(format);
      this.showToast(`Exported to ${path}`, "success");
      return path;
    } catch (error) {
      this.showToast(String(error), "error");
      return null;
    }
  }

  async setCoverCandidate(id: string, candidate: CoverCandidate) {
    try {
      await api.setCoverCandidate(id, candidate);
      await this.refresh();
      this.showToast(`Cover saved from ${candidate.provider}.`, "success");
    } catch (error) {
      this.showToast(String(error), "error");
      throw error;
    }
  }

  async setCoverUrl(id: string, url: string) {
    try {
      await api.setCoverUrl(id, url);
      await this.refresh();
      this.showToast("Cover saved from the link.", "success");
    } catch (error) {
      this.showToast(String(error), "error");
      throw error;
    }
  }

  async setCoverBase64(id: string, data: string) {
    try {
      await api.setCoverBase64(id, data);
      await this.refresh();
      this.showToast("Cover uploaded.", "success");
    } catch (error) {
      this.showToast(String(error), "error");
      throw error;
    }
  }

  async removeCover(id: string) {
    try {
      await api.removeCover(id);
      await this.refresh();
      this.showToast("Cover removed.", "success");
    } catch (error) {
      this.showToast(String(error), "error");
    }
  }

  async fetchMissingCovers() {
    try {
      const report = await api.fetchMissingCovers();
      await this.refresh();
      this.showToast(
        `Checked ${report.checked} entries; found ${report.found} covers.`,
        report.errors.length ? "info" : "success",
      );
    } catch (error) {
      this.showToast(String(error), "error");
    }
  }

  async previewImport(
    source: ImportSource,
    input: string,
    fileName?: string | null,
  ): Promise<ImportPreview> {
    return api.previewImport(source, input, fileName);
  }

  async previewOldVault(files: { name: string; content: string }[]) {
    return api.previewOldVaultFiles(files);
  }

  async applyImport(rows: ImportRow[], includeDuplicates: boolean): Promise<ImportReport> {
    this.importBusy = true;
    try {
      const report = await api.applyImport(rows, includeDuplicates);
      await this.refresh();
      const noun = report.created === 1 ? "entry" : "entries";
      if (report.errors.length) {
        this.showToast(
          `Imported ${report.created} ${noun}; ${report.errors.length} cover issue(s).`,
          "info",
        );
      } else {
        this.showToast(`Imported ${report.created} ${noun}.`, "success");
      }
      return report;
    } catch (error) {
      this.showToast(String(error), "error");
      throw error;
    } finally {
      this.importBusy = false;
    }
  }

  async startPairing(): Promise<PairingSession> {
    return api.startPairing();
  }

  async stopPairing() {
    await api.stopPairing();
  }

  async pairPeer(addr: string, code: string): Promise<PeerView> {
    const peer = await api.pairPeer(addr, code);
    await this.refresh();
    this.showToast(`Paired with ${peer.name}.`, "success");
    return peer;
  }

  async forgetPeer(id: string) {
    await api.forgetPeer(id);
    await this.refresh();
    this.showToast("Device forgotten.", "success");
  }

  async syncPeer(id: string): Promise<SyncReport> {
    this.syncBusy = true;
    try {
      const report = await api.syncPeer(id);
      await this.refresh();
      const total = report.pulled + report.pushed + report.deleted;
      this.showToast(
        total
          ? `Synced with ${report.peerName}: ${report.pulled} pulled, ${report.pushed} pushed, ${report.deleted} deleted.`
          : `Already in sync with ${report.peerName}.`,
        report.errors.length ? "info" : "success",
      );
      return report;
    } catch (error) {
      this.showToast(String(error), "error");
      throw error;
    } finally {
      this.syncBusy = false;
    }
  }

  async syncAll(): Promise<SyncReport[]> {
    this.syncBusy = true;
    try {
      const reports = await api.syncAll();
      await this.refresh();
      const total = reports.reduce(
        (sum, report) => sum + report.pulled + report.pushed + report.deleted,
        0,
      );
      this.showToast(
        total ? `Synced ${reports.length} devices.` : "All devices are up to date.",
        "success",
      );
      return reports;
    } catch (error) {
      this.showToast(String(error), "error");
      throw error;
    } finally {
      this.syncBusy = false;
    }
  }

  async discover() {
    try {
      return await api.listDiscovered();
    } catch {
      return [];
    }
  }

  async syncLog(): Promise<SyncLogEntry[]> {
    try {
      return await api.syncLog();
    } catch {
      return [];
    }
  }
}

export const store = new Store();
