# 变更与决策记录 (Changelog)

> 按时间倒序记录现行版本的重要功能实现、架构调整、接口演进与废弃原因。  
> **历史归档**：[v1.1.0 ~ v1.3.5（2026-12-21 ~ 2026-12-28）](archive/changelog-v1.1-v1.3.md) · [项目启动至 v1.0.1（2026-12-20 ~ 2026-12-21）](archive/changelog-v1.0.md)

---

## 2026-12-29 — 未发布变更（WebDAV 多级设置页、云端清空修复、预览页重构与细节收口）

### 缺陷修复
- **修复 WebDAV「清空云端数据」在坚果云报 403**（`src-tauri/src/sync/webdav.rs`）：保留云端同步根目录壳子（兼容坚果云对顶层同步目录的 `DELETE` 限制），通过 `PROPFIND Depth: 1` 动态枚举并清空全部子项且固定将 `sync-manifest.json` 排最后删除；根层直接子项及子目录整删被拒（`403/405/409/423`）触发的递归兜底均在删除该层前校验 300 项数量上限与 12 层深度上限以防误清与限流；补齐严格路径前缀守卫与本地 `TcpListener` 回归单测。
- **修复 `.zip` 书包导入与快照恢复后封面需重启才显示**（`src/stores/workspace.ts`, `src/components/transfer/TransferDialog.vue`, `src/stores/modalLauncher.ts`, `src/stores/workspace.test.ts`）：导入 `.zip` 与快照恢复刷新工作区后立即同步调用 `ws.refreshBookCovers()`；为 `refreshBookCovers` 增加并发 `coverRefreshSeq` 守卫并在 `deleteBook` 成功后同步作废在飞刷新与清理封面缓存。
- **修复移动端/窄视口报错条与 Toast 挤压变窄**（`src/App.vue`, `src-tauri/src/sync/{engine,preview}.rs`）：消除 `.error-banner` 与移动端 `.toast-banner` 的 `left: 50%; transform: translateX(-50%)` 窄条挤压，改为左右对称撑开并补齐长文换行；统一 `engine.rs` 与 `preview.rs` 的云端为空护栏引导文案。
- **包 D 审查 3 处轻量收口**（`TransferPathGuard.kt`, `TransferPathGuardTest.kt`, `src-tauri/src/storage/mod.rs`, `src-tauri/src/transfer/staging.rs`, `src/utils/dateFormat.ts`, `TrashModal.vue`, `SettingsAboutPage.vue`）：修正文件名截断后可能残留尾点号并补 JUnit 单测；`copy_staged_to_destination` 复用 Unix 父目录 `sync_parent_dir`；将全站剩余两处裸 `new Date(...)` 收口至 `dateFormat.ts`（新增 `formatDateYmd`）。

### 新增与优化
- **WebDAV 设置迁为原生多级设置页并新增「查询云端占用」**（`src-tauri/src/sync/mod.rs`, `commands/sync.rs`, `lib.rs`, `src/api/tauri.ts`, `src/types/models.ts`, `src/stores/sync.ts`, `src/stores/ui/useSidebarViewState.ts`, `src/components/lobby/SettingsMePanel.vue`, `src/components/lobby/settings/SettingsSync{Page,ServerPage,PolicyPage,MaintenancePage}.vue`）：
  - 新增只读 IPC `get_remote_storage_usage`（IPC 总数增至 96），恒定 2 次请求统计云端总占用、当前有效占用、历史旧对象及超 24 小时可清理体积。
  - 按「我的 → 设置」既有导航体系拆分为「WebDAV 云同步」总页 + 3 个平行子页（服务器与账号配置、同步策略设置、同步维护与数据清理），策略页复用 `AppSelect` 与脏态驱动保存，维护页高危动作接入全屏操作锁，加载期锁定返回按钮与 Android 返回栈。
- **云端变更预览确认页重构、同步完成提示统一与桌面端右上角同步按钮**（`src-tauri/src/sync/{engine,preview}.rs`, `src/composables/useSyncPreviewModal.ts`, `src/components/SyncPreviewModal.vue`, `src/utils/syncStatusTooltip.ts`, `src/components/shell/{DesktopTopBar,DesktopStatusBar}.vue`, `src/App.vue`）：
  - 预览列表新增单行横向滚动分类选项卡（`全部 / 章节 / 设定 / 大纲 / 笔记 / 其他`，0 项分类隐藏），各页内展示当前分类统计胶囊，`merge` 在 UI 统一归并展示为 `修改` 且详情页去除冗余三路合并提示条。
  - 详情页「仅看变动行」上下保留 1 段上下文并支持点击折叠条局部展开；「查看全文」改为无红绿标记的纯净通读（删除项展示本机待删全文并附轻提示）。
  - 同步完成提示统一为方向汇总（`同步完成：拉取 N、推送 M`，仅显非零项）；电脑端右上角新增带状态色、旋转动画与冲突/待确认圆点的同步按钮。

### 变更与废弃原因
- **移除 `src/components/SyncSettingsModal.vue` 悬浮窗**（`App.vue`, `LobbyView.vue`, `SettingsMePanel.vue`, `modalA11yGuard.test.ts`）：原因——原 1,194 行单弹窗承载过多服务器/策略/维护表单，桌面与移动端均过重；迁为原生多级设置页后与现有「设置 / 关于」体验一致且更利于维护。
- **全站「仅手动同步」统一更名为「手动同步」**（`SettingsSyncPolicyPage.vue`, `useSyncPreviewModal.ts`）：原因——与「自动同步」对仗更简洁直白。

---

## 2026-12-28 — v1.4.0：云端拉取预览确认、安全防线、大书性能双端体验与工程收官（包 B/C/D 全闭环）

### 低危工程细节、架构债与测试盲区全量闭环（包 D，8 项）
- **`P2-04` 前端边界校验、日期兜底、行为型统一弹窗外壳与死代码清理**：新建 `dialogStack.ts` 与 `AppModalShell.vue`（全局模态栈、Tab 焦点环、Esc 顶层裁决、执行期禁关与焦点回弹），迁移全站模态弹窗并增设 `modalA11yGuard.test.ts`；补齐 `AppSelect`/`AppContextMenu` 键盘导航、配置数值边界钳位与 `dateFormat.ts` 防 `Invalid Date`；删除零引用 `src/styles/modal.css` 并在删书时回收侧栏状态。
- **`P2-05` 原子写盘加固、启动清扫与 `book_locks` 自动回收**：`atomic_write_bytes` 与导出落盘复用 Windows 杀软瞬时占用短重试 + Unix 父目录 `sync_all()`；启动后台 1h TTL 清扫孤儿 `.tmp`/暂存文件；`book_locks` 改用 `Weak<Mutex<()>>` 自动回收。
- **`P2-06` 轻量冲突计数与手动墓碑清理**：新增 `count_conflicts` 加速状态轮询；`prune_remote_blobs` 联动走 `If-Match` CAS 清理过期删除墓碑（保底留 1 条防触发空清单护栏）。
- **`P2-07` SemVer 2.0.0 与删章/恢复每日统计联动**：更新器严格按 SemVer 2.0.0 比对预发布号；删章、删卷连删章与回收站恢复章节同步刷新 `daily-stats.json`。
- **`P2-08` 安装包、冷启动防闪白、Keystore `v2:` AAD 无损升级与 Capabilities 拆分**：NSIS 锁定既有安装路径；`public/theme-init.js` 消除深色冷启动闪白；Android Keystore 升级 `v2:` 封包与账号键 GCM AAD 并无损迁移 `v1`；收敛 `targets: ["nsis"]` 并拆分跨端/桌面 `capabilities`。
- **`P2-09` / `O-04` / `O-06` 构建收口与 Android 插件单测**：收口单一 Cargo Workspace 并清零 clippy；Vite 8 分包与霞鹜文楷按需加载；4 个 Android 插件抽离纯 JVM helper 并接入发版前 JUnit + Rust workspace 单测门禁。

### 云端同步拉取前预览确认与同步设置 UI 升级（里程碑 2）
- 新增两阶段拉取预览后端（`sync/preview.rs` 与 5 个异步 IPC，IPC 总数增至 95）与 `SyncPreviewModal.vue`：默认拉取前暂存差异供确认，支持确认应用（`SYNC_PLAN_STALE` 过期自动刷新）、另存可读 `.zip` 与取消切回手动同步；写作中途后台同步挂起 `pending_pull` 不打断输入。
- 统一全局 `.pk-switch` 椭圆滑动开关并升级重置基线说明。

### 大书性能与双端体验全量闭环（包 C，9 项）
- Android SAF 导出/导入迁至后台线程 64 KiB 流式读写，Rust 书包导入导出全链路流式化并支持原生路径直读（IPC 总数增至 90）。
- 目录/内容/检索/快照命令全量 `async + spawn_blocking`，同步接入流式哈希与保守 `(size, mtime)` 缓存，前端补齐 `chaptersByVolumeMap`、`content-visibility: auto` 长列表懒渲染与 Myers 步数预算防卡顿。
- 全面加固拖拽状态机、边缘手势、IME 组合态保护、Android Predictive Back 动态返回拦截与三主题系统栏/横屏挖孔适配；补齐 TXT 原子建书回滚、透明图压缩保留通道与浮层防溢出。

### 安全防线全量闭环（包 B，7 项）
- 启用精确生产 CSP / `devCsp`、Markdown 严格标签白名单（禁 `<img>`）与 `https://` 外链系统浏览器统一拦截。
- 更新器锁定本仓路径、逐跳 HTTPS 重定向、私有隔离目录与强制 `SHA256SUMS.txt` 校验；全链路补齐图片/快照/WebDAV/ZIP/TXT 体积与数量上限及导入失败硬回滚。
- 升级日志 32 键滑动去重、硬上限截断与全量脱敏；加固 Android SAF 受控目录白名单；实现 Android 构建与签名物理隔离并锁定全部 Actions SHA 与工具链版本。

### 变更与废弃原因
- **废弃 `remoteBasePath` 为空（直写 WebDAV 根目录）**：防止清理误删网盘根目录，前后端统一校验必填且禁 `.`/`..`。
- **移除外链 `http://` 与 `window.open` 兜底、移除 Windows 无校验直装更新**：统一走 `https://` 系统浏览器与强制 `SHA256SUMS.txt` 校验。
