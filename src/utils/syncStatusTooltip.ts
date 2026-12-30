import type { SyncUiState } from "@/stores/sync";

export interface SyncTooltipParams {
  uiState: SyncUiState;
  lastError: string | null;
  isConfigured: boolean;
  pendingPullCount: number;
  conflictCount: number;
}

export function getSyncStatusTooltip(params: SyncTooltipParams): string {
  if (params.uiState === "syncing") {
    return "正在执行 WebDAV 增量同步…";
  }
  if (params.uiState === "pending_pull") {
    return `检测到 ${params.pendingPullCount} 项云端更新待确认，点击预览差异后再决定是否写入本机`;
  }
  if (params.uiState === "conflict") {
    return `存在 ${params.conflictCount} 处未解决同步冲突（同步已暂停），点击查看本地与云端差异并二选一`;
  }
  if (params.lastError) {
    return `WebDAV 提示：${params.lastError}（点击重试或前往「我的 → WebDAV 云同步」排查）`;
  }
  if (params.isConfigured) {
    return "点击立即触发增量同步（前往「我的 → WebDAV 云同步」修改配置）";
  }
  return "点击配置 WebDAV 云同步";
}
