# 项目进度与后续计划 (Progress)

> **当前版本**：`v1.4.0`（含未发布变更：综合实施方案包 1–4 及 `fix1` / `fix2` 审查修复已落地，架构与契约见 `design.md` / `interfaces.md`，变更详情见 `changelog.md`）  
> **最后更新**：2026-12-29

## 后续计划

- **发版前双端真机核验**：按包 1–4 与 `fix1` / `fix2` 核验清单实测 Windows 与 Android 体验（自定义字体、三层界面形态、返回栈与手势弹层、触屏 `:hover`、软键盘避让）。
- **Vue 组件交互测试补强**（基于 `@vue/test-utils` + 按文件启用 `happy-dom`）：优先为高交互价值组件补齐真实挂载单测，替代静态字符串检查——
  - 书籍编辑流（`BookEditModal` 异步回填脏标记、`BookshelfPanel`）；
  - 全库/书内查找与替换（`GlobalSearchModal`、`BookSearchSidebar` IME 守卫、防重入与重搜失败中止）；
  - 核心跨上下文工具页（`SnapshotModal`、`SyncPreviewModal`、`ConflictMergeModal`、`TransferDialog` 二级返回与未保存草稿确认）；
  - 移动端三手势弹层（`MobileLeftDrawer`、`MobileBottomSheet`、`MobileEntityPreviewSheet` 嵌套 `dialogStack` 与焦点回弹保护）。
- 其余零散 Bug 与功能灵感持续沉淀至 `docs/issues.md`。
