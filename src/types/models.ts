export type BookStatus = "ongoing" | "completed" | "paused" | "archived";
export type ChapterFormat = "plain" | "markdown";
export type NoteScope = "book";
export type TrashItemKind = "book" | "chapter" | "entity" | "note";
export type SearchScope = "all" | "chapters" | "outlines" | "entities" | "notes";
export type ExportFormat = "txt" | "markdown" | "paperkiteZip";
export type ImportConflictStrategy = "keepBoth" | "overwrite" | "skip";

export interface BookSummary {
  id: string;
  title: string;
  status: BookStatus;
  updatedAt: string;
  order: number;
  totalWords: number;
  coverPath: string | null;
}

export interface WorkspaceIndex {
  schemaVersion: number;
  books: BookSummary[];
  extensions: Record<string, unknown>;
}

export interface AuthorProfileView {
  nickname: string;
  bio: string;
  avatarPath: string | null;
  avatarDataUrl: string | null;
  updatedAt: string;
}

export interface VolumeMeta {
  id: string;
  title: string;
  order: number;
  collapsed: boolean;
}

export interface ChapterMeta {
  id: string;
  volumeId: string | null;
  title: string;
  order: number;
  format: ChapterFormat;
  wordCount: number;
  updatedAt: string;
  hasConflict: boolean;
}

export interface BookOutlineMeta {
  id: string;
  title: string;
  order: number;
  updatedAt: string;
}

export interface BookMeta {
  schemaVersion: number;
  id: string;
  title: string;
  author: string;
  summary: string;
  status: BookStatus;
  createdAt: string;
  updatedAt: string;
  volumes: VolumeMeta[];
  chapters: ChapterMeta[];
  bookOutlines: BookOutlineMeta[];
  entityTagOrder: string[];
  noteTagOrder: string[];
  extensions: Record<string, unknown>;
}

export interface ChapterContent {
  bookId: string;
  chapterId: string;
  content: string;
  wordCount: number;
  updatedAt: string;
}

export interface SaveChapterResult {
  chapter: ChapterMeta;
  totalBookWords: number;
  todayNetWords: number;
  snapshotCreated: boolean;
}

export interface DailyStatsEntry {
  date: string;
  netWords: number;
  totalWords: number;
  activeSeconds: number;
}

export interface DailyStatsLog {
  schemaVersion: number;
  entries: DailyStatsEntry[];
  extensions: Record<string, unknown>;
}

export interface BookStatsSummary {
  bookId: string;
  title: string;
  totalWords: number;
  todayNetWords: number;
  todayActiveSeconds: number;
}

export interface WorkspaceDailyStatsPoint {
  date: string;
  netWords: number;
  activeSeconds: number;
  totalWords: number;
}

export interface WorkspaceStatsOverview {
  todayNetWords: number;
  todayActiveSeconds: number;
  totalWords: number;
  books: BookStatsSummary[];
  dailyEntries: WorkspaceDailyStatsPoint[];
}

export type OutlineScope =
  | { book: { outlineId: string } }
  | { volume: { volumeId: string } }
  | { chapter: { chapterId: string } };

export interface OutlineDocument {
  bookId: string;
  scope: OutlineScope;
  content: string;
}

export interface SummaryField {
  label: string;
  value: string;
}

export interface EntityCard {
  schemaVersion: number;
  id: string;
  name: string;
  icon: string;
  aliases: string[];
  highlightEnabled: boolean;
  colorToken: string;
  summaryFields: SummaryField[];
  detailMarkdown: string;
  tags: string[];
  order?: number | null;
  createdAt: string;
  updatedAt: string;
  extensions: Record<string, unknown>;
}

export interface SaveEntityInput {
  id?: string | null;
  name: string;
  icon: string;
  aliases: string[];
  highlightEnabled: boolean;
  colorToken: string;
  summaryFields: SummaryField[];
  detailMarkdown: string;
  tags: string[];
  extensions?: Record<string, unknown>;
}

export interface EntityAppearance {
  chapterId: string;
  chapterTitle: string;
  volumeId: string | null;
  count: number;
  firstExcerpt: string;
}

export interface NoteItem {
  schemaVersion: number;
  id: string;
  scope: NoteScope;
  bookId: string | null;
  title: string;
  tags: string[];
  order?: number | null;
  content: string;
  createdAt: string;
  updatedAt: string;
  extensions: Record<string, unknown>;
}

export interface SaveNoteInput {
  id?: string | null;
  scope: NoteScope;
  bookId: string | null;
  title: string;
  tags: string[];
  content: string;
  extensions?: Record<string, unknown>;
}

export type SnapshotTargetKind = "chapter" | "outline" | "note" | "entity";

export interface SnapshotConfig {
  schemaVersion: number;
  autoIntervalMins: number;
}

export interface SnapshotMeta {
  id: string;
  bookId: string;
  chapterId: string;
  targetKind?: SnapshotTargetKind;
  targetId?: string;
  createdAt: string;
  wordCount: number;
  reason: string;
  excerpt: string;
}

export interface SnapshotRecord extends SnapshotMeta {
  schemaVersion: number;
  content: string;
}

export interface SnapshotModalRequest {
  targetKind: SnapshotTargetKind;
  bookId: string;
  targetId: string;
  title: string;
  currentContent: string;
  onRestored?: (restoredContent: string) => void | Promise<void>;
}

export interface TrashItem {
  schemaVersion: number;
  id: string;
  kind: TrashItemKind;
  title: string;
  bookId: string | null;
  bookTitle: string | null;
  deletedAt: string;
}

export interface TrashConfig {
  schemaVersion: number;
  autoPurgeDays: number;
}

export interface SearchOccurrence {
  line: number;
  fieldLabel: string | null;
  before: string;
  matched: string;
  after: string;
}

export interface SearchMatch {
  scope: SearchScope;
  targetId: string;
  title: string;
  subtitle: string | null;
  line: number;
  matchCount: number;
  snippet: string;
  occurrences: SearchOccurrence[];
}

export interface WorkspaceSearchMatch {
  bookId: string;
  bookTitle: string;
  scope: SearchScope;
  targetId: string;
  title: string;
  subtitle: string | null;
  line: number;
  matchCount: number;
  snippet: string;
}

export interface ReplaceReport {
  filesUpdated: number;
  totalReplacements: number;
}

export interface ImportChapterPreview {
  title: string;
  wordCount: number;
  excerpt: string;
}

export interface ImportBookBundlePreview {
  title: string;
  author: string;
  summary: string;
  volumeCount: number;
  chapterCount: number;
  totalWords: number;
  entityCount: number;
  outlineCount: number;
  noteCount: number;
  hasCover: boolean;
}

export interface ImportBookBundleOptions {
  titleOverride?: string | null;
  includeEntities?: boolean;
  includeOutlines?: boolean;
  includeNotes?: boolean;
  includeCover?: boolean;
}

export interface ImportEntityPreview {
  name: string;
  aliases: string[];
  tags: string[];
  fieldCount: number;
  wordCount: number;
  hasConflict: boolean;
}

export interface ImportOutlinePreview {
  kind: "book" | "volume" | "chapter" | string;
  title: string;
  targetLabel: string;
  wordCount: number;
  hasConflict: boolean;
  fallbackToBook: boolean;
  note: string | null;
}

export interface ImportNotePreview {
  title: string;
  tags: string[];
  wordCount: number;
  hasConflict: boolean;
}

export interface ImportBatchResult {
  importedCount: number;
  overwrittenCount: number;
  skippedCount: number;
}

export type ExportScope =
  | { chapter: { chapterId: string } }
  | { volume: { volumeId: string } }
  | { chapters: { chapterIds: string[] } }
  | "bookChapters"
  | "book"
  | { entities: { entityIds: string[] | null } }
  | { outlines: { scopes: OutlineScope[] | null } }
  | { notes: { noteIds: string[] | null } };

export interface ExportOptions {
  indentParagraphs?: boolean;
  blankLineBetweenParagraphs?: boolean;
  includeTitles?: boolean;
  includeEntities?: boolean;
  includeOutlines?: boolean;
  includeNotes?: boolean;
}

export interface ExportOutput {
  suggestedFilename: string;
  content: string;
  chapterCount: number;
  wordCount: number;
}

export interface ExportSaveResult {
  saved: boolean;
  cancelled: boolean;
  savedPath: string | null;
  suggestedFilename: string;
  itemCount: number;
  wordCount: number;
}

export interface PickImportFileView {
  picked: boolean;
  cancelled: boolean;
  path: string | null;
  displayName: string | null;
  sizeBytes: number | null;
  isStaged: boolean;
}

export interface ImportTxtAsNewBookResult {
  book: BookMeta;
  chapters: ChapterMeta[];
}

export interface DeviceInfo {
  schemaVersion: number;
  deviceId: string;
  deviceName: string;
  platform: string;
}

export interface SyncConfigView {
  enabled: boolean;
  provider: string;
  endpoint: string;
  remoteBasePath: string;
  username: string;
  hasPassword: boolean;
  autoSync: boolean;
  syncOnTyping: boolean;
  confirmBeforePull: boolean;
  debounceSecs: number;
  minIntervalSecs: number;
  device: DeviceInfo;
  lastSyncedAt: string | null;
  lastRev: number;
}

export interface SaveSyncConfigInput {
  enabled: boolean;
  endpoint: string;
  remoteBasePath: string;
  username: string;
  password?: string;
  clearPassword?: boolean;
  autoSync: boolean;
  syncOnTyping: boolean;
  confirmBeforePull: boolean;
  debounceSecs: number;
  minIntervalSecs: number;
}

export interface TestSyncConnectionInput {
  endpoint: string;
  remoteBasePath: string;
  username: string;
  password?: string;
}

export interface SyncConnectionTestResult {
  ok: boolean;
  message: string;
}

export interface SyncReport {
  status: "synced" | "conflict" | string;
  downloaded: number;
  uploaded: number;
  deletedLocal: number;
  deletedRemote: number;
  merged: number;
  conflictsCreated: number;
  rev: number;
  syncedAt: string;
  message: string;
}

export interface SyncStatusSnapshot {
  enabled: boolean;
  configured: boolean;
  state: "unconfigured" | "idle" | "synced" | "backoff" | "conflict" | "pending_pull" | string;
  lastSyncedAt: string | null;
  lastRev: number;
  conflictCount: number;
  consecutiveFailures: number;
  nextRetryAfter: string | null;
  hasPendingPull?: boolean;
  pendingPullCount?: number;
}

export type PendingSyncAction = "add" | "modify" | "delete" | "merge" | "conflict";

export type PendingSyncItemKind =
  | "chapter"
  | "outline"
  | "entity"
  | "note"
  | "cover"
  | "avatar"
  | "index"
  | "profile"
  | "stats";

export interface PendingSyncItemSummary {
  relPath: string;
  action: PendingSyncAction;
  kind: PendingSyncItemKind;
  bookId: string | null;
  bookTitle: string | null;
  title: string;
  subtitle: string | null;
  addedLines: number | null;
  deletedLines: number | null;
  summaryText: string | null;
  localSizeBytes: number;
  remoteSizeBytes: number;
  contentCached: boolean;
  isBinary: boolean;
}

export interface PendingSyncSummary {
  planId: string;
  createdAt: string;
  remoteRev: number;
  lightweightMode: boolean;
  degradedReason: string | null;
  totalRemoteBytes: number;
  addCount: number;
  modifyCount: number;
  deleteCount: number;
  mergeCount: number;
  conflictCount: number;
  localUploadCount: number;
  localDeleteRemoteCount: number;
  items: PendingSyncItemSummary[];
}

export interface PendingSyncItemDetail {
  relPath: string;
  action: PendingSyncAction;
  kind: PendingSyncItemKind;
  bookTitle: string | null;
  title: string;
  isBinary: boolean;
  localContent: string;
  remoteContent: string;
  note: string | null;
}

export type SyncPrepareOutcome =
  | { outcome: "completed"; report: SyncReport }
  | { outcome: "pending"; summary: PendingSyncSummary }
  | { outcome: "skippedPendingPull"; changeCount: number; summary: PendingSyncSummary };

export interface ExportPendingSyncZipResult {
  saved: boolean;
  cancelled: boolean;
  savedPath: string | null;
  suggestedFilename: string;
  itemCount: number;
  config: SyncConfigView;
}

export interface PruneRemoteBlobsReport {
  scanned: number;
  referenced: number;
  deleted: number;
  freedBytes: number;
  skippedRecent: number;
  skippedUnknownTime: number;
  failed: number;
  graceHours: number;
  prunedTombstones: number;
}

export interface ClearRemoteSyncResult {
  remotePath: string;
  baselineReset: boolean;
  syncDisabled: boolean;
}

export interface RemoteStorageUsage {
  manifestExists: boolean;
  manifestBytes: number;
  totalBytes: number;
  totalObjects: number;
  activeBytes: number;
  activeObjects: number;
  staleBytes: number;
  staleObjects: number;
  prunableBytes: number;
  prunableObjects: number;
  graceHours: number;
}

export type ConflictKind = "chapter" | "outline" | "entity" | "note" | "other";

export type ConflictResolutionChoice = "local" | "remote";

export interface ConflictItem {
  id: string;
  targetPath: string;
  kind: ConflictKind;
  bookId: string | null;
  bookTitle: string | null;
  chapterId: string | null;
  chapterTitle: string | null;
  itemTitle?: string | null;
  conflictFileName: string;
  createdAt: string;
  currentContent: string;
  conflictContent: string;
  currentWordCount: number;
  conflictWordCount: number;
  targetMissing?: boolean;
  readError?: string | null;
  localError?: string | null;
  remoteError?: string | null;
  canAdoptLocal?: boolean;
  canAdoptRemote?: boolean;
}

export type UpdateCheckStatus = "up_to_date" | "update_available" | "no_release";

export interface UpdateCheckResult {
  currentVersion: string;
  latestVersion: string | null;
  hasUpdate: boolean;
  status: UpdateCheckStatus | string;
  releaseUrl: string;
  downloadUrl: string | null;
  assetName: string | null;
  publishedAt: string | null;
  releaseNotes: string | null;
}

export interface UpdateDownloadProgress {
  downloadedBytes: number;
  totalBytes: number | null;
  percent: number | null;
  stage: "downloading" | "launching" | string;
}

export type LogLevel = "error" | "warn" | "info" | "debug";

export interface LogInfo {
  dirPath: string;
  activeFilePath: string;
  totalBytes: number;
  maxTotalBytes: number;
  fileCount: number;
}

export interface StartupStatus {
  ok: boolean;
  errorCode: string | null;
  errorMessage: string | null;
  canRebuildIndex: boolean;
  workspacePath: string;
}

export type CustomFontFormat = "ttf" | "otf" | "woff2";

export interface CustomFontInfo {
  schemaVersion: number;
  displayName: string;
  fileName: string;
  format: CustomFontFormat;
  sizeBytes: number;
  updatedAt: string;
  extensions?: Record<string, unknown>;
}

export interface PickCustomFontCandidateResult {
  picked: boolean;
  cancelled: boolean;
  token: string | null;
  displayName: string | null;
  format: CustomFontFormat | null;
  sizeBytes: number | null;
}

export interface ImportCustomFontResult {
  imported: boolean;
  cancelled: boolean;
  info: CustomFontInfo | null;
}
