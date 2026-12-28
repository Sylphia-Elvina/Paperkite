# 项目进度与后续计划 (Progress)

> **当前版本**：`v1.4.0`（Windows + Android 双端闭环已上线，云端 GitHub Actions 自动构建发布）  
> **最后更新**：2026-12-28

## 已落地核心能力（架构与细节见 `design.md` / `interfaces.md`）

- **作品与目录**：多书书架、分卷/无卷章节树、自动编号与重编号、一体化章节/分卷新建、四类列表双端对称批量选择与排序模式。
- **写作与排版**：CodeMirror 6 纯文本引擎（三主题与霞鹜文楷、词库高亮、正文隐私模式、独立覆盖层占位）；章节/大纲/笔记独立配置纯视觉首行缩进与三档段落空行，支持单篇及目录级批量一键排版（改写前自动系统快照兜底）。
- **工作台与双端适配**：Windows 无边框多书多文档标签工作台；Android 三级页面栈、共享左抽屉、统一手势防误触快捷标点栏、可调高底部工具抽屉、软键盘底栏避让及四项独立原生插件；全站表单浮层、滑条、设定色标与**行为型统一弹窗外壳 `AppModalShell`（覆盖全部 16 个独立弹窗与 4 处内联弹窗，统一全局模态栈、Tab 焦点环、Esc 顶层裁决、执行锁禁关与焦点回弹，附 `modalA11yGuard` 防漏静态守卫，并补齐 `AppSelect`/`AppContextMenu` 键盘导航）** 全部收口；`public/theme-init.js` 消除深色模式冷启动闪白。
- **检索、导入导出与更新**：全库/书内多命中查找与批量单次写盘替换、全站统一流式导入导出（TXT 原子建书回滚 / MD / `.zip` 便携书包流式 `ZipWriter` 与双端原生路径直读告别 Base64 放大 + 全链路资源硬上限与失败原子回滚）、应用内更新（锁定官方仓库路径、逐跳 HTTPS 重定向校验、完整 SemVer 2.0.0 预发布号比对与强制 `SHA256SUMS.txt` 校验）。
- **大书性能与双端体验**：目录/内容/检索/快照命令全量 `async + spawn_blocking` 离主线程、同步流式哈希与保守 `(size, mtime)` 缓存、`read_chapter_with_meta` 消除重复解析 `book.json`、前端 `chaptersByVolumeMap` 缓存与 `content-visibility: auto` 长列表懒渲染、长章节流同步、Myers 精确步数预算、手势/IME/返回栈（释放 Android 13–15 Predictive Back）/系统栏明暗图标与横屏挖孔安全区全套加固。
- **同步与防丢稿**：统一自动保存控制器（含 `isSuspended` 挂起态）与 `registerAutoSaveController` 全五类编辑器全局刷盘注册表、统一轻量全屏操作锁定遮罩与弹窗执行期禁关、跨文档撤销隔离、启动降级索引自救、WebDAV 清单乐观并发增量同步与防 TOCTOU（云端目录必填非空、不可变 `blobs/<sha256>` + 宽限期手动清理历史对象与过期删除墓碑 + 整目录手动清空联动重置基线与关闭同步、轻量 `count_conflicts` 状态计数、有界响应下载、**云端拉取前内存暂存预览确认 + 超限轻量清单退化 + 紧凑 `+N/-M` 列表与嵌套返回栈详情 Diff + 另存可读 `.zip` / 取消切回仅手动同步**）、全三方合并、分层 Diff 冲突合并与降级警示、无环并发写锁（`Weak` 自动回收 `book_locks`）与两阶段事务原子存盘（Unix 父目录 `sync_all` + Windows `rename` 杀软瞬时占用短重试 + 启动后台 1h TTL 孤儿 `.tmp`/暂存清扫）、全文档双配额压缩快照（防 gzip 炸弹）、可配天数回收站（全载荷防误删、删章与恢复联动 `daily-stats.json`）、Android Keystore `v2:` GCM AAD 无损升级事务容灾与脱敏防膨胀滑动去重日志。
- **安全边界与发版工程**：精确生产 CSP / `devCsp`、跨端/桌面 `capabilities` 最小权限拆分、`targets: ["nsis"]` 收敛与 NSIS `/D=` 既有安装路径锁定、Markdown 严格标签白名单（禁 `<img>` 与非 HTTPS 链接）与外链统一系统浏览器拦截、Android SAF 导出受控目录白名单与异常清理、GitHub Actions 全量 40 位 commit SHA 与 Rust/NDK/Build-Tools 锁版本、Android 编译与签名物理隔离、发版前自动执行 4 个 Android 插件纯 JVM JUnit 单测及自动生成 `SHA256SUMS.txt`。
- **代码架构**：前后端核心大模块（Rust 单一 Cargo Workspace + `clippy --workspace --lib -D warnings` 零警告、Vite 8 Rolldown 分包与霞鹜文楷按需懒加载、前端配置边界校验与 `Invalid Date` 防护、四类侧栏与统一拖拽状态机）均已完成职责拆分与单测护航（含 `scopedCssGuard` 与 `modalA11yGuard` 静态守卫）。

---

## 后续计划

> 记录接下来想做的新功能、优化项或技术债，随时增删调整。

- **UI 组件进一步统一候选清单（按需排期）**：
  - 弹窗内部卡片容器、头部标题栏（`.modal-card` / `.modal-head` / 关闭按钮）与表单底栏操作区视觉骨架抽离；
  - 列表空态、加载态与内联错误提示条的通用展示组件收口；
  - 设置页通用分组卡片行（开关行 / 选项行 / 维护操作行）统一样式组件；
  - 移动端三个手势弹层（`MobileBottomSheet`、`MobileEntityPreviewSheet`、`MobileLeftDrawer`）的遮罩手势与焦点管理进一步收敛。
- **百万字极端压测待评估项（原 `O-02 / O-03 / O-05`）**：Web Worker Diff、超长列表虚拟滚动留待真实百万字压力反馈后按需评估。

