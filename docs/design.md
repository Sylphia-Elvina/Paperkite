# 纸鸢 (Paperkite) 需求与架构设计总纲

本文档为「纸鸢 (Paperkite)」的现行架构与核心设计规范，聚焦产品边界、分层架构、本地存储布局、关键引擎协议与双端交互准则。具体字段 Schema 与 Tauri IPC 契约见 [interfaces.md](interfaces.md)。

---

## 1. 产品定位与核心原则

| 维度 | 设计决策 |
| :--- | :--- |
| **产品形态** | 面向长篇小说创作的离线优先工作台（书卷章目录、三级大纲、标签分组设定集、独立笔记、字数统计、历史快照与回收站） |
| **目标平台** | Windows + Android 双端功能对等，按 `< 768px` 断点拆分为独立视图树并共享 Pinia Store |
| **分发边界** | 零中心化账号与自建服务，采用自带存储（BYOS）；代码、用户数据与敏感凭证严格隔离 |
| **正文模型** | 极致纯文本（无侵入格式标记）+ 视口动态词库高亮装饰层；大纲/设定/笔记支持结构化字段与 Markdown |
| **数据边界** | 设定、大纲、笔记均严格收敛在单书维度，不做全局笔记与书籍分组 |
| **同步与安全** | 内置全自动增量 WebDAV 同步（防 429 限流）；原子存盘 + 自动快照 + 软删除回收站 + 冲突永不静默覆盖 |
| **视觉与体验** | 极简纯白 / 护眼暖纸 / 深灰暗黑三套平等主题（CSS Design Tokens），支持离线霞鹜文楷字体、真实全角缩进与段间空行 |

### 核心工程不变量
1. **离线优先与文件可读**：本地明文 `.txt` + JSON 为主数据源，脱离软件亦可直接打开抢救；同步仅后台异步执行，不阻塞写作。
2. **原子存盘**：所有落盘均经「同目录 `.tmp` → `sync_all()` → 原子 `rename`」，防止异常退出损坏稿件。
3. **版本化与面向接口扩展**：持久化 JSON 统一带 `schemaVersion` 与 `extensions` 透传；`SyncProvider`、`Exporter`、`Importer` 与 `EditorExtensionRegistry` 均面向接口设计。
4. **凭证与日志隔离**：WebDAV 密码仅存系统凭证库（Windows Credential Manager / Android Keystore），运行日志独立存放于 `<appDataDir>/logs/`，均不进入工作区或上传云端。

---

## 2. 四层技术架构

```mermaid
flowchart TD
    subgraph UI["第 1 层：前端界面层 (Vue 3 + TypeScript + Pinia)"]
        A1["桌面多栏多标签工作台 / 移动端三级流转与双抽屉"]
        A2["三级大纲 / 设定集 / 笔记 / 查找替换 / 冲突 Diff / 全局浮层 (Dialog, ContextMenu, Tooltip)"]
    end

    subgraph Editor["第 2 层：独立写作引擎 (CodeMirror 6 纯 TS)"]
        B1["中文纯文本排版 (全角缩进 / 段间空行 / 一键排版 / IME 保护)"]
        B2["Aho-Corasick 词库匹配 + 视口局部高亮装饰层"]
    end

    subgraph Bridge["第 3 层：Tauri v2 跨端外壳与原生插件"]
        C1["Windows WebView2 (无边框窗口) / Android System WebView"]
        C2["类型安全 IPC + Android Keystore / Nav / IME / Transfer (SAF) 本地插件"]
    end

    subgraph Core["第 4 层：Rust 本地核心后端 (src-tauri)"]
        D1["WorkspaceStore & 原子存盘 / 自动快照 / 回收站 / 防膨胀轮转日志"]
        D2["全文检索替换 / Importer & Exporter / 应用更新器"]
        D3["SyncProvider (WebDAV 清单增量同步 / 三路合并 / 退避重试)"]
    end

    UI <--> Editor
    UI <--> Bridge
    Bridge <--> Core
    Core <--> FS["本地工作区目录 (纯文本 + JSON)"]
    Core <--> Cloud["外部 WebDAV 云端 (坚果云 / NAS / Nextcloud)"]
```

---

## 3. 本地存储布局与防丢稿机制

### 3.1 目录结构

```text
<AppDataRoot>/
├── logs/                               # 独立运行日志（不参与同步；1 MiB × 4 硬上限 4 MiB）
│   └── paperkite.log*
└── workspace/
    ├── workspace.json                  # 全局书籍索引与排序
    ├── profile.json                    # 本地作者名片
    ├── assets/avatar.*                 # 作者头像（纳入同步）
    ├── books/<bookId>/
    │   ├── book.json                   # 书目元数据、卷章目录树、多总纲索引、标签排序与单书编号覆盖
    │   ├── cover.*                     # 书籍封面（可选，纳入同步）
    │   ├── outlines/                   # book_<id>.md / vol_<id>.md / chap_<id>.md
    │   ├── chapters/
    │   │   ├── <chapterId>.txt         # 极致纯文本正文（UTF-8, LF）
    │   │   └── <chapterId>.conflict.<tag>.<ts>.txt  # 同步冲突副本
    │   ├── entities/<entityId>.json    # 图标 + 色标 + 标签分组设定卡
    │   ├── notes/<noteId>.json         # 本书独立笔记
    │   └── stats/daily-stats.json      # 每日字数与活跃时长流水
    ├── trash/<trashId>/                # 软删除回收站（不参与同步，按保留天数自动清理）
    └── .paperkite/                     # 仅本机运行态（不参与同步）
        ├── device.json                 # 本机唯一设备标识
        ├── sync-config.json            # WebDAV 非敏感连接参数
        ├── sync-state.json             # 上次同步基线 manifest 与退避状态
        ├── trash-config.json           # 回收站自动清理时长配置（默认 30 天）
        ├── export-prefs.json           # 桌面端上次导出目录偏好（仅本机）
        └── snapshots/<bookId>/           # 本地全文档历史快照（手动 20 + 自动/系统 30 独立配额）
            ├── <chapterId>/{index.json, <snapId>.json.gz}
            ├── outlines/<scopeKey>/{index.json, <snapId>.json.gz}
            └── notes/<noteId>/{index.json, <snapId>.json.gz}
```

### 3.2 快照、回收站与运行日志
- **全文档自动增量快照与透明压缩**：支持章节、大纲（总纲/卷纲/章纲）与本书笔记统一快照；距上次快照 ≥ 5 分钟且有改动、单次净变动 ≥ 300 字、或执行同步覆写/批量替换/快照恢复前自动留档。单文档拆分 `index.json` 元信息索引消除保存全量读盘开销，新快照正文采用纯 Rust `flate2` gzip 压缩（`.json.gz`，透明兼容旧版 `.json`）；手动留档（每篇 20 份）与自动/系统备份（每篇 30 份）独立配额滚动淘汰，支持「全部 / 手动留档 / 自动备份」筛选、单条手动删除与回收站彻底清理时联动清除孤儿快照。
- **软删除回收站**：删除书籍/章节/设定/笔记均先入回收站；支持配置 7 / 15 / 30 / 90 天或永不自动清理（默认 30 天），启动与打开回收站时自动清理超期项。
- **防膨胀运行日志**：自动捕获 Rust Panic、IPC 失败与前端未捕获异常；采用单文件 `1 MiB` × 最多 4 份滚动轮转、单条超长 UTF-8 安全截断与 10 秒重复错误合并抑制。

---

## 4. 关键引擎协议

### 4.1 词库高亮与悬浮卡（CodeMirror 6）
- **词库编译**：收集当前书 `highlightEnabled === true` 的设定名与别名（均按行分隔编辑，以灰底微圆角矩形独立展示，悬浮卡与移动端底部预览命中别名时对应矩形高亮半透明蓝底），经 Aho-Corasick 自动机编译，重叠匹配按**最长词优先 + 最左优先**消歧。
- **视口局部扫描**：`ViewPlugin` 仅扫描 `view.visibleRanges` 加上下 500 字符缓冲；中文 IME 组合态期间暂停刷新，开启「纯净模式」或「隐私模式」即卸载装饰层。
- **正文隐私模式**：独立 CodeMirror 6 扩展（`src/editor/privacyMode.ts`）搭配 CSS 变量，支持「淡色隐身」（独立调节聚焦区与非聚焦区 `0%–100%` 同刻度变淡强度，`100%` 降至 `1%` 混色几乎与背景完全一致）与「景深模糊」（非焦点区高斯模糊）两项独立开关与强度调节，可单独开启或同时叠加；提供「当前行 / 当前+上行 / 当前句 / 当前段」四档焦点范围（非空选区自动并入清晰区，IME 组合态安全保活）。开启后对正文写作画布全保护（正文主体、内嵌「章纲」、页内大标题及顶栏/章节标签标题），并自动屏蔽正文词库高亮、悬浮卡与移动端底部胶囊；双端「常用功能」点击「隐私模式」直接切入复用二级设置子面板实时预览，隐私开关及参数与「纯净模式」均持久化保存（「专注模式」仅会话生效）。
- **正文排版**：支持真实全角空格（`\u3000\u3000`）首行缩进与段间空行（空章聚焦、回车、粘贴、智能退格与可撤销「一键排版」统一联动，导出与一键复制不重复缩进）。

### 4.2 全自动增量 WebDAV 同步协议

```mermaid
sequenceDiagram
    participant App as 本地 Paperkite (Rust Sync)
    participant LocalState as 本地基线 sync-state.json
    participant Cloud as WebDAV 云端 (坚果云/NAS)

    Note over App: 触发：启动 / 停笔防抖 15s(可关) / 切章切书(有改动) / 离开兜底(Win关闭前/Android切后台) / 手动
    App->>Cloud: 1. GET sync-manifest.json (单次请求比对差异)
    Cloud-->>App: 返回远端 Manifest
    App->>LocalState: 2. Local vs Base vs Remote 三路比对

    alt 仅远端有更新
        App->>Cloud: 仅 GET 变更文件并原子写入本地
    else 仅本地有更新
        App->>Cloud: 仅 PUT 变更文件并更新 sync-manifest.json
    else 双端离线修改同一文件
        App->>Cloud: GET 远端版本
        App->>App: 结构化 JSON 执行字段级合并；正文保留较新版并将另一端落盘 .conflict.* 标红待 Diff 合并
    end

    App->>LocalState: 3. 更新本地同步基线
```

- **防限流与合并**：默认停笔防抖 15s、最小同步间隔 60s、手动同步 3s 冷却；支持「自动 / 仅手动」模式与 `429`/`503` 指数退避；`book.json` / `workspace.json` / `daily-stats.json` 执行结构化字段级合并。

---

## 5. 双端界面与交互规范

### 5.1 全局约定
- **无原生浏览弹窗与原生控件割裂**：全站禁用 `window.confirm/alert/prompt`、浏览器默认右键菜单与原生 `<select>`，统一由 `AppConfirmDialog`、`AppContextMenu`、`AppSelect` 与统一导入导出弹窗 `TransferDialog` 承接；桌面端由全局 `AppTooltip` 接管悬停提示（绕开 Windows WebView2 无边框窗口原生 `title` 失灵问题，移动端自动跳过）。
- **导入导出职责边界与双轨格式**：大厅书架负责整书「导入书籍」（自动识别普通 TXT/MD 正则分章建书与 `.zip` 便携书包无损还原）与书籍菜单「导出书籍」（支持 TXT / Markdown / `.zip` 书包及勾选附带设定、大纲、笔记）；书内章节、设定、大纲、笔记四页双端对称负责各自模块全部导入/导出与单项导出（含分卷导出与批量导出），设定采用可读键值对头 + Markdown 正文支持无损导回，大纲/笔记保留结构化头且支持外部普通纯文本兜底导入与「保留两份 / 覆盖同名 / 跳过同名」冲突策略。Windows 通过官方 `tauri-plugin-dialog` 唤起系统「另存为」，Android 通过独立原生插件 `tauri-plugin-paperkite-android-transfer` 调用系统 SAF（`ACTION_CREATE_DOCUMENT`）流式保存。
- **文案与脱敏**：界面文案采用直白功能描述，不写冗余举例；全新安装默认空白书架，默认作者名为「作者」、默认头像为【作】。

### 5.2 桌面端布局（`>= 768px`）
- **全局无边框外框**：顶栏左为「首页 + 多书籍标签页（无 `+` 号）」，顶栏右为「全局搜索 / 昼夜切换 / 作者头像 / 窗口控制」；底栏左为同步状态与时间，右为字数与存盘状态。
- **大厅视图**：左固定四项导航（作者名片 / 书籍 / 数据 / 我的）；书架工具栏仅留新建、导入与排序；「我的」采用三级导航承载同步、回收站、设置与关于（含应用内检查与覆盖更新）。
- **书籍工作区**：最左竖向功能条（章节 / 设定 / 大纲 / 笔记 / 查找 + 回收）→ 次左联动面板（章节目录顶栏收敛为新建章节 / 新建分卷 + 三点菜单；四页列表统一提供右键「历史快照 / 单项导出」、顶栏三点菜单「导入 / 导出 / 批量选择 / 调整顺序」及底部批量操作条，并保留鼠标直接拖拽排序）→ 中间统一多文档标签栏（章节、设定、大纲、笔记同级开 Tab）与纯正文区（居中标题 + 可折叠/可图钉置顶吸附的「章纲」卡 + 纯文本画布共用统一纵向滚动流）→ 右侧可折叠三页签栏（通用：2×2 码字数据 + 可自定义常用功能与隐私子面板 / 出场：本章出场设定 / 外观：排版调节）。

### 5.3 Android 移动端布局（`< 768px`）
- **三级流转与页面栈**：大厅（极简顶栏 + 底部三栏导航）→ 独立书籍信息页（顶部信息横卡 + 嵌入式目录树 + 底部四栏导航，不默认自动开首章；顶栏三点菜单按当前 Tab 对称提供各模块导入/导出、批量选择、调整顺序与回收站；四类列表长按行触发批量选择并支持底部批量移卷/改标签/导出/删除/清空，排序进入抓手即时拖动模式且无卷直属顶条保持零高度跳动，点击右侧三点按钮零延迟高亮对应行）→ 全屏写作/详情页（章节正文、大纲、笔记均对齐顶栏返回/标题字数保存态/撤销重做/同步/三点菜单，含历史快照与单项导出，并共享屏内右滑左抽屉、底部快捷标点栏与下抽屉；由 `mobileBookPageStack` 支持从左抽屉二级页「在主编辑页打开」压栈与逐级返回）。
- **移动端专属交互**：屏内非边缘区域（`startX > 36px`）右滑唤出共享 5 页签左抽屉（点击任意条目均以零空白右进右出叠层滑入二级详情页，右上角三点菜单支持「在主编辑页打开」压栈及各文档管理/导出操作）；紧贴软键盘的自定义快捷标点栏（松手触发并检测横向拖动与滚动位移防误触，支持长按拖拽排序，命中高亮词弹出轻量设定胶囊）；底部半屏工具抽屉统一【常用】【出场】【外观】三页签高度，按当前文档类型动态联动常用功能与出场设定，支持顶部选项卡平滑滑块、方向感知切换、拖拽把手在 `34vh–80vh` 区间自由调高及低于下限自动关闭，切入隐私子面板时上方遮罩自动透明化以实时观察正文效果；历史快照采用「列表页 → 右进右出详情子页」两级结构；独立插件 `tauri-plugin-paperkite-android-nav` 拦截系统返回键按层级逐级退出（含批量选择/排序模式、弹窗详情子页、抽屉子面板与页面栈出栈），独立插件 `tauri-plugin-paperkite-android-ime` 在 Android 11+ 通过原生 `WindowInsetsCompat.Type.ime()` 精准收缩 WebView 宿主容器并消费 IME Insets（同步前端 `useAndroidImeState` 防二次偏移与底栏留白，Android 7–10 保留 `SOFT_INPUT_ADJUST_RESIZE` 兼容），独立插件 `tauri-plugin-paperkite-android-transfer` 负责系统 SAF 导出保存。

---

## 6. 预留扩展点（v2+）

| 扩展能力 | 预留底层接口与数据口子 |
| :--- | :--- |
| **无污染正文批注** | 外挂 `annotations/<chapterId>.json` + CodeMirror 6 `EditorExtensionRegistry`，正文 `.txt` 零改动 |
| **码字热力图与趋势图** | 直接消费已持续采集的 `stats/daily-stats.json` |
| **DOCX / EPUB 导出** | 实现后端 `Exporter` trait 并注册格式项 |
| **多同步通道（S3 / R2 / Git）** | 实现后端 `SyncProvider` trait，复用三路清单同步与 Diff 合并引擎 |
| **正文可选轻量 Markdown** | 章节元数据已保留 `format: "plain"` 字段，可按章平滑扩展 |
| **关系图谱 / 时间线** | 设定卡与索引已统一预留 `extensions` 字段 |
