import { invoke } from "@tauri-apps/api/core";
import type {
  AuthorProfileView,
  BookMeta,
  BookOutlineMeta,
  BookStatus,
  BookSummary,
  ChapterContent,
  ChapterMeta,
  ClearRemoteSyncResult,
  ConflictItem,
  ConflictResolutionChoice,
  CustomFontInfo,
  DailyStatsLog,
  EntityAppearance,
  EntityCard,
  ExportFormat,
  ExportOptions,
  ExportOutput,
  ExportPendingSyncZipResult,
  ExportSaveResult,
  ExportScope,
  ImportBatchResult,
  ImportBookBundleOptions,
  ImportBookBundlePreview,
  ImportChapterPreview,
  ImportConflictStrategy,
  ImportEntityPreview,
  ImportNotePreview,
  ImportOutlinePreview,
  ImportTxtAsNewBookResult,
  LogInfo,
  LogLevel,
  NoteItem,
  NoteScope,
  OutlineDocument,
  OutlineScope,
  PendingSyncItemDetail,
  PickCustomFontCandidateResult,
  PickImportFileView,
  PruneRemoteBlobsReport,
  RemoteStorageUsage,
  ReplaceReport,
  SaveChapterResult,
  SaveEntityInput,
  SaveNoteInput,
  SaveSyncConfigInput,
  SearchMatch,
  SearchScope,
  SnapshotConfig,
  SnapshotMeta,
  SnapshotRecord,
  SnapshotTargetKind,
  StartupStatus,
  SyncConfigView,
  SyncConnectionTestResult,
  SyncPrepareOutcome,
  SyncReport,
  SyncStatusSnapshot,
  TestSyncConnectionInput,
  TrashConfig,
  TrashItem,
  UpdateCheckResult,
  VolumeMeta,
  WorkspaceIndex,
  WorkspaceSearchMatch,
  WorkspaceStatsOverview,
} from "@/types/models";

export interface AppInfo {
  name: string;
  version: string;
  platform: string;
  schemaVersion: number;
  rustBackendReady: boolean;
  workspacePath: string;
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export async function getAppInfo(): Promise<AppInfo> {
  if (!isTauriRuntime()) {
    return {
      name: "Paperkite",
      version: __APP_VERSION__,
      platform: "web-preview",
      schemaVersion: 1,
      rustBackendReady: false,
      workspacePath: "",
    };
  }
  return invoke<AppInfo>("get_app_info");
}

export const api = {
  getStartupStatus: () => invoke<StartupStatus>("get_startup_status"),
  rebuildWorkspaceIndex: () => invoke<WorkspaceIndex>("rebuild_workspace_index"),
  getWorkspace: () => invoke<WorkspaceIndex>("get_workspace"),
  createBook: (title: string, author?: string, summary?: string) =>
    invoke<BookMeta>("create_book", { title, author, summary }),
  updateBook: (params: {
    bookId: string;
    title?: string;
    author?: string;
    summary?: string;
    status?: BookStatus;
    entityTagOrder?: string[];
    noteTagOrder?: string[];
    extensions?: Record<string, unknown>;
  }) => invoke<BookMeta>("update_book", params),
  deleteBook: (bookId: string) => invoke<TrashItem>("delete_book", { bookId }),

  getBookTree: (bookId: string) => invoke<BookMeta>("get_book_tree", { bookId }),
  createVolume: (bookId: string, title: string) =>
    invoke<VolumeMeta>("create_volume", { bookId, title }),
  updateVolume: (params: {
    bookId: string;
    volumeId: string;
    title?: string;
    collapsed?: boolean;
  }) => invoke<VolumeMeta>("update_volume", params),
  deleteVolume: (bookId: string, volumeId: string, deleteChapters: boolean) =>
    invoke<BookMeta>("delete_volume", { bookId, volumeId, deleteChapters }),

  createChapter: (
    bookId: string,
    volumeId: string | null,
    title: string,
    initialContent?: string,
  ) => invoke<ChapterMeta>("create_chapter", { bookId, volumeId, title, initialContent }),
  updateChapterMeta: (params: {
    bookId: string;
    chapterId: string;
    title?: string;
    volumeId?: string | null;
  }) => invoke<ChapterMeta>("update_chapter_meta", params),
  reorderCatalog: (params: {
    bookId: string;
    volumes: Array<{ id: string; order: number }>;
    chapters: Array<{ id: string; volumeId: string | null; order: number }>;
  }) => invoke<BookMeta>("reorder_catalog", params),
  deleteChapter: (bookId: string, chapterId: string) =>
    invoke<TrashItem>("delete_chapter", { bookId, chapterId }),
  readChapter: (bookId: string, chapterId: string) =>
    invoke<ChapterContent>("read_chapter", { bookId, chapterId }),
  saveChapter: (bookId: string, chapterId: string, content: string, activeSecondsDelta = 0) =>
    invoke<SaveChapterResult>("save_chapter", {
      bookId,
      chapterId,
      content,
      activeSecondsDelta,
    }),
  getDailyStats: (bookId: string) => invoke<DailyStatsLog>("get_daily_stats", { bookId }),

  readOutline: (bookId: string, scope: OutlineScope) =>
    invoke<OutlineDocument>("read_outline", { bookId, scope }),
  saveOutline: (bookId: string, scope: OutlineScope, content: string) =>
    invoke<OutlineDocument>("save_outline", { bookId, scope, content }),
  createBookOutline: (bookId: string, title: string) =>
    invoke<BookOutlineMeta>("create_book_outline", { bookId, title }),
  updateBookOutline: (bookId: string, outlineId: string, title: string) =>
    invoke<BookOutlineMeta>("update_book_outline", { bookId, outlineId, title }),
  deleteBookOutline: (bookId: string, outlineId: string) =>
    invoke<BookMeta>("delete_book_outline", { bookId, outlineId }),
  reorderBookOutlines: (bookId: string, outlineIds: string[]) =>
    invoke<BookOutlineMeta[]>("reorder_book_outlines", { bookId, outlineIds }),

  listEntities: (bookId: string) => invoke<EntityCard[]>("list_entities", { bookId }),
  saveEntity: (bookId: string, input: SaveEntityInput) =>
    invoke<EntityCard>("save_entity", { bookId, input }),
  reorderEntities: (bookId: string, orderedIds: string[]) =>
    invoke<EntityCard[]>("reorder_entities", { bookId, orderedIds }),
  deleteEntity: (bookId: string, entityId: string) =>
    invoke<TrashItem>("delete_entity", { bookId, entityId }),
  findEntityAppearances: (bookId: string, entityId: string) =>
    invoke<EntityAppearance[]>("find_entity_appearances", { bookId, entityId }),

  listNotes: (scope: NoteScope, bookId?: string | null) =>
    invoke<NoteItem[]>("list_notes", { scope, bookId: bookId ?? null }),
  saveNote: (input: SaveNoteInput) => invoke<NoteItem>("save_note", { input }),
  reorderNotes: (scope: NoteScope, bookId: string | null, orderedIds: string[]) =>
    invoke<NoteItem[]>("reorder_notes", { scope, bookId, orderedIds }),
  deleteNote: (scope: NoteScope, bookId: string | null, noteId: string) =>
    invoke<TrashItem>("delete_note", { scope, bookId, noteId }),

  listSnapshots: (
    bookId: string,
    targetId: string,
    targetKind: SnapshotTargetKind = "chapter",
  ) =>
    invoke<SnapshotMeta[]>("list_snapshots", {
      bookId,
      chapterId: targetKind === "chapter" ? targetId : null,
      targetKind,
      targetId,
    }),
  readSnapshot: (
    bookId: string,
    targetId: string,
    snapshotId: string,
    targetKind: SnapshotTargetKind = "chapter",
  ) =>
    invoke<SnapshotRecord>("read_snapshot", {
      bookId,
      chapterId: targetKind === "chapter" ? targetId : null,
      targetKind,
      targetId,
      snapshotId,
    }),
  createManualSnapshot: (
    bookId: string,
    targetId: string,
    targetKind: SnapshotTargetKind = "chapter",
  ) =>
    invoke<boolean>("create_manual_snapshot", {
      bookId,
      chapterId: targetKind === "chapter" ? targetId : null,
      targetKind,
      targetId,
    }),
  createSystemSnapshot: (
    bookId: string,
    targetId: string,
    reason: string,
    targetKind: SnapshotTargetKind = "chapter",
  ) =>
    invoke<boolean>("create_system_snapshot", {
      bookId,
      chapterId: targetKind === "chapter" ? targetId : null,
      targetKind,
      targetId,
      reason,
    }),
  restoreSnapshot: (
    bookId: string,
    targetId: string,
    snapshotId: string,
    targetKind: SnapshotTargetKind = "chapter",
  ) =>
    invoke<string>("restore_snapshot", {
      bookId,
      chapterId: targetKind === "chapter" ? targetId : null,
      targetKind,
      targetId,
      snapshotId,
    }),
  deleteSnapshot: (
    bookId: string,
    targetId: string,
    snapshotId: string,
    targetKind: SnapshotTargetKind = "chapter",
  ) =>
    invoke<boolean>("delete_snapshot", {
      bookId,
      chapterId: targetKind === "chapter" ? targetId : null,
      targetKind,
      targetId,
      snapshotId,
    }),
  getSnapshotConfig: () => invoke<SnapshotConfig>("get_snapshot_config"),
  setSnapshotConfig: (autoIntervalMins: number) =>
    invoke<SnapshotConfig>("set_snapshot_config", { autoIntervalMins }),

  listTrash: () => invoke<TrashItem[]>("list_trash"),
  restoreTrashItem: (trashId: string) => invoke<TrashItem>("restore_trash_item", { trashId }),
  purgeTrashItem: (trashId: string) => invoke<void>("purge_trash_item", { trashId }),
  emptyTrash: () => invoke<void>("empty_trash"),
  getTrashConfig: () => invoke<TrashConfig>("get_trash_config"),
  setTrashConfig: (autoPurgeDays: number) =>
    invoke<TrashConfig>("set_trash_config", { autoPurgeDays }),

  searchBook: (params: {
    bookId: string;
    query: string;
    scope: SearchScope;
    caseSensitive: boolean;
  }) => invoke<SearchMatch[]>("search_book", params),
  replaceInBook: (params: {
    bookId: string;
    query: string;
    replacement: string;
    scope: SearchScope;
    caseSensitive: boolean;
    targetIds?: string[] | null;
  }) => invoke<ReplaceReport>("replace_in_book", params),

  previewImportTxt: (rawText: string, pattern?: string | null) =>
    invoke<ImportChapterPreview[]>("preview_import_txt", { rawText, pattern: pattern ?? null }),
  executeImportTxt: (params: {
    bookId: string;
    volumeId: string | null;
    rawText: string;
    pattern?: string | null;
    fallbackTitle?: string | null;
  }) => invoke<ChapterMeta[]>("execute_import_txt", params),
  importTxtAsNewBook: (params: {
    title: string;
    author: string;
    summary: string;
    rawText: string;
    pattern?: string | null;
    fallbackTitle?: string | null;
  }) => invoke<ImportTxtAsNewBookResult>("import_txt_as_new_book", params),
  exportBook: (params: {
    bookId: string;
    scope: ExportScope;
    format: ExportFormat;
    options?: ExportOptions;
  }) => invoke<ExportOutput>("export_book", params),
  exportAndSave: (params: {
    bookId: string;
    scope: ExportScope;
    format: ExportFormat;
    options?: ExportOptions;
  }) => invoke<ExportSaveResult>("export_and_save", params),
  pickImportFile: (kind: "bundle" | "text") =>
    invoke<PickImportFileView>("pick_import_file", { kind }),
  previewImportBookBundle: (zipBase64: string) =>
    invoke<ImportBookBundlePreview>("preview_import_book_bundle", { zipBase64 }),
  executeImportBookBundle: (params: {
    zipBase64: string;
    options?: ImportBookBundleOptions;
  }) => invoke<BookMeta>("execute_import_book_bundle", params),
  previewImportBookBundlePath: (path: string) =>
    invoke<ImportBookBundlePreview>("preview_import_book_bundle_path", { path }),
  executeImportBookBundlePath: (params: {
    path: string;
    options?: ImportBookBundleOptions;
  }) => invoke<BookMeta>("execute_import_book_bundle_path", params),
  discardStagedImportFile: (path: string) =>
    invoke<void>("discard_staged_import_file", { path }),
  previewImportEntities: (params: {
    bookId: string;
    rawText: string;
    filename?: string | null;
  }) => invoke<ImportEntityPreview[]>("preview_import_entities", params),
  executeImportEntities: (params: {
    bookId: string;
    rawText: string;
    filename?: string | null;
    strategy?: ImportConflictStrategy;
  }) => invoke<ImportBatchResult>("execute_import_entities", params),
  previewImportOutlines: (params: {
    bookId: string;
    rawText: string;
    filename?: string | null;
  }) => invoke<ImportOutlinePreview[]>("preview_import_outlines", params),
  executeImportOutlines: (params: {
    bookId: string;
    rawText: string;
    filename?: string | null;
    strategy?: ImportConflictStrategy;
  }) => invoke<ImportBatchResult>("execute_import_outlines", params),
  previewImportNotes: (params: {
    bookId: string;
    rawText: string;
    filename?: string | null;
  }) => invoke<ImportNotePreview[]>("preview_import_notes", params),
  executeImportNotes: (params: {
    bookId: string;
    rawText: string;
    filename?: string | null;
    strategy?: ImportConflictStrategy;
  }) => invoke<ImportBatchResult>("execute_import_notes", params),

  getSyncConfig: () => invoke<SyncConfigView>("get_sync_config"),
  saveSyncConfig: (input: SaveSyncConfigInput) =>
    invoke<SyncConfigView>("save_sync_config", { input }),
  testSyncConnection: (input?: TestSyncConnectionInput | null) =>
    invoke<SyncConnectionTestResult>("test_sync_connection", { input: input ?? null }),
  triggerSync: (force = false) => invoke<SyncReport>("trigger_sync", { force }),
  prepareSyncPlan: (force = false, skipPullIfPending = false) =>
    invoke<SyncPrepareOutcome>("prepare_sync_plan", { force, skipPullIfPending }),
  getPendingSyncItemDetail: (planId: string, relPath: string) =>
    invoke<PendingSyncItemDetail>("get_pending_sync_item_detail", { planId, relPath }),
  commitSyncPlan: (planId: string) => invoke<SyncReport>("commit_sync_plan", { planId }),
  exportPendingSyncZip: (planId: string) =>
    invoke<ExportPendingSyncZipResult>("export_pending_sync_zip", { planId }),
  cancelSyncPlan: (planId?: string | null, disableAutoSync = true) =>
    invoke<SyncConfigView>("cancel_sync_plan", {
      planId: planId ?? null,
      disableAutoSync,
    }),
  getSyncStatus: () => invoke<SyncStatusSnapshot>("get_sync_status"),
  listConflicts: (bookId?: string | null) =>
    invoke<ConflictItem[]>("list_conflicts", { bookId: bookId ?? null }),
  resolveConflict: (conflictId: string, choice: ConflictResolutionChoice) =>
    invoke<void>("resolve_conflict", { conflictId, choice }),
  discardConflict: (conflictId: string) =>
    invoke<void>("discard_conflict", { conflictId }),
  resetSyncBaseline: () => invoke<void>("reset_sync_baseline"),
  pruneRemoteBlobs: (graceHours?: number | null) =>
    invoke<PruneRemoteBlobsReport>("prune_remote_blobs", { graceHours: graceHours ?? null }),
  clearRemoteSyncData: () => invoke<ClearRemoteSyncResult>("clear_remote_sync_data"),
  getRemoteStorageUsage: (graceHours?: number | null) =>
    invoke<RemoteStorageUsage>("get_remote_storage_usage", { graceHours: graceHours ?? null }),

  getAuthorProfile: () => invoke<AuthorProfileView>("get_author_profile"),
  saveAuthorProfile: (params: {
    nickname: string;
    bio: string;
    avatarDataUrl?: string | null;
    clearAvatar?: boolean;
  }) => invoke<AuthorProfileView>("save_author_profile", params),
  setBookCover: (params: {
    bookId: string;
    coverDataUrl?: string | null;
    clearCover?: boolean;
  }) => invoke<BookSummary>("set_book_cover", params),
  readAssetDataUrl: (relPath: string) =>
    invoke<string | null>("read_asset_data_url", { relPath }),
  reorderBooks: (bookIds: string[]) => invoke<WorkspaceIndex>("reorder_books", { bookIds }),
  searchWorkspace: (params: { query: string; scope: SearchScope; caseSensitive: boolean }) =>
    invoke<WorkspaceSearchMatch[]>("search_workspace", params),
  getWorkspaceStats: () => invoke<WorkspaceStatsOverview>("get_workspace_stats"),
  openWorkspaceFolder: () => invoke<void>("open_workspace_folder"),
  checkAppUpdate: () => invoke<UpdateCheckResult>("check_app_update"),
  downloadAndInstallUpdate: (downloadUrl: string, assetName?: string | null) =>
    invoke<void>("download_and_install_update", {
      downloadUrl,
      assetName: assetName ?? null,
    }),
  openExternalUrl: (url: string) => invoke<void>("open_external_url", { url }),
  writeClientLog: (
    level: LogLevel,
    source: string,
    message: string,
    detail?: string | null,
  ) => invoke<void>("write_client_log", { level, source, message, detail: detail ?? null }),
  getLogInfo: () => invoke<LogInfo>("get_log_info"),
  clearLogs: () => invoke<LogInfo>("clear_logs"),
  openLogsFolder: () => invoke<void>("open_logs_folder"),
  getCustomFontInfo: () => invoke<CustomFontInfo | null>("get_custom_font_info"),
  pickCustomFontCandidate: () =>
    invoke<PickCustomFontCandidateResult>("pick_custom_font_candidate"),
  readCustomFontBytes: (token?: string) =>
    invoke<ArrayBuffer>("read_custom_font_bytes", token ? { token } : undefined),
  commitCustomFontImport: (token: string) =>
    invoke<CustomFontInfo>("commit_custom_font_import", { token }),
  discardCustomFontImport: (token?: string) =>
    invoke<void>("discard_custom_font_import", token ? { token } : undefined),
  clearCustomFont: () => invoke<void>("clear_custom_font"),
};
