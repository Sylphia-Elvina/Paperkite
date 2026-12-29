# 项目进度与后续计划 (Progress)

> **当前版本**：`v1.5.0`（双端 UI 三层形态规范、设置页升级、本机自定义字体与 WebDAV 多级设置/占用查询已正式发布，架构与契约见 `design.md` / `interfaces.md`，变更详情见 `changelog.md`）  
> **最后更新**：2026-12-29

## 后续计划

- **Vue 组件交互测试补强**（基于 `@vue/test-utils` + 按文件启用 `happy-dom`）：优先为高交互价值组件补齐真实挂载单测，替代静态字符串检查——

  - 书籍编辑流（`BookEditModal` 异步回填脏标记、`BookshelfPanel`）；
  - 全库/书内查找与替换（`GlobalSearchModal`、`BookSearchSidebar` IME 守卫、防重入与重搜失败中止）；
  - 核心跨上下文工具页（`SnapshotModal`、`SyncPreviewModal`、`ConflictMergeModal`、`TransferDialog` 二级返回与未保存草稿确认）；
  - 移动端三手势弹层（`MobileLeftDrawer`、`MobileBottomSheet`、`MobileEntityPreviewSheet` 嵌套 `dialogStack` 与焦点回弹保护）。

  
