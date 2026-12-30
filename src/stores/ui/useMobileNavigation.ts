import { ref, type Ref } from "vue";
import type { BookMeta, EntityCard, NoteItem, OutlineScope } from "@/types/models";
import type { AppSurface, BookLeftTool, BookRightTab } from "./useSidebarViewState";

export type MobileBottomSheetSubpage = "root" | "privacy";
export type MobileBookTab = "book" | "entities" | "outlines" | "notes";
export type MobileBookPage = "hub" | "chapter" | "detail" | "search";
export type NavTransitionDirection = "forward" | "back" | "none";

export type MobileLeftDetail =
  | { kind: "chapter"; chapterId: string }
  | { kind: "entity"; id: string }
  | { kind: "entity-appearances"; id: string; name: string }
  | { kind: "outline"; scope: OutlineScope; scopeKey: string; title: string }
  | { kind: "note"; id: string };

export type MobileBookPageFrame =
  | { page: "chapter"; chapterId: string }
  | { page: "detail"; detail: MobileLeftDetail }
  | { page: "search" };

export interface MobileEntityPreview {
  entityId: string;
  term: string;
}

export interface UseMobileNavigationDeps {
  surface: Ref<AppSurface>;
  bookLeftTool: Ref<BookLeftTool>;
  bookRightTab: Ref<BookRightTab>;
}

const MAX_MOBILE_PAGE_STACK = 20;

function isSameMobileFrame(a: MobileBookPageFrame, b: MobileBookPageFrame): boolean {
  if (a.page !== b.page) return false;
  if (a.page === "search") return true;
  if (a.page === "chapter" && b.page === "chapter") return a.chapterId === b.chapterId;
  if (a.page === "detail" && b.page === "detail") {
    if (a.detail.kind !== b.detail.kind) return false;
    if (a.detail.kind === "outline" && b.detail.kind === "outline") {
      return a.detail.scopeKey === b.detail.scopeKey;
    }
    if (a.detail.kind === "chapter" && b.detail.kind === "chapter") {
      return a.detail.chapterId === b.detail.chapterId;
    }
    if ("id" in a.detail && "id" in b.detail) {
      return a.detail.id === b.detail.id;
    }
  }
  return false;
}

/**
 * Manages mobile viewport breakpoint detection, the mobile book page stack,
 * and mutually exclusive drawer / bottom sheet / entity preview overlays.
 */
export function useMobileNavigation(deps: UseMobileNavigationDeps) {
  // Responsive mobile layout detection (<768px uses phone layout; tablets/landscape keep desktop)
  const isMobileViewport = ref(
    typeof window !== "undefined" ? window.innerWidth < 768 : false,
  );
  if (typeof window !== "undefined" && typeof window.matchMedia === "function") {
    const mq = window.matchMedia("(max-width: 767px)");
    isMobileViewport.value = mq.matches;
    const onChange = (e: MediaQueryListEvent) => {
      isMobileViewport.value = e.matches;
    };
    if (typeof mq.addEventListener === "function") {
      mq.addEventListener("change", onChange);
    } else if (typeof mq.addListener === "function") {
      mq.addListener(onChange);
    }
  }

  // Mobile navigation & book workspace state (page stack backed, hub when stack is empty)
  const navDirection = ref<NavTransitionDirection>("none");
  const mobileBookTab = ref<MobileBookTab>("book");
  const mobileBookPageStack = ref<MobileBookPageFrame[]>([]);
  const mobileBookPage = ref<MobileBookPage>("hub");
  const mobileBookPageDirection = ref<NavTransitionDirection>("none");
  const mobileBookDetail = ref<MobileLeftDetail | null>(null);
  const mobilePageRevision = ref(0);

  // Mobile chapter editor drawer & bottom sheet state
  const mobileLeftDrawerOpen = ref(false);
  const mobileLeftDetail = ref<MobileLeftDetail | null>(null);
  const mobileBottomSheetOpen = ref(false);
  const mobileBottomSheetSubpage = ref<MobileBottomSheetSubpage>("root");
  const mobileBottomSheetHeightVh = ref(54);
  const mobileEntityPreview = ref<MobileEntityPreview | null>(null);
  const mobilePunctuationCustomizeOpen = ref(false);

  function syncMobilePageFromStack() {
    const top = mobileBookPageStack.value[mobileBookPageStack.value.length - 1];
    if (!top) {
      mobileBookPage.value = "hub";
      mobileBookDetail.value = null;
      return;
    }
    mobileBookPage.value = top.page;
    mobileBookDetail.value = top.page === "detail" ? top.detail : null;
  }

  function clearMobileOverlays() {
    mobileLeftDrawerOpen.value = false;
    mobileLeftDetail.value = null;
    mobileBottomSheetOpen.value = false;
    mobileBottomSheetSubpage.value = "root";
    mobileEntityPreview.value = null;
    mobilePunctuationCustomizeOpen.value = false;
  }

  function pushMobilePage(frame: MobileBookPageFrame) {
    clearMobileOverlays();
    const top = mobileBookPageStack.value[mobileBookPageStack.value.length - 1];
    if (top && isSameMobileFrame(top, frame)) {
      if (frame.page === "detail") {
        mobileBookPageStack.value = [
          ...mobileBookPageStack.value.slice(0, -1),
          frame,
        ];
        syncMobilePageFromStack();
      }
      return;
    }
    const next = [...mobileBookPageStack.value, frame];
    mobileBookPageStack.value =
      next.length > MAX_MOBILE_PAGE_STACK ? next.slice(next.length - MAX_MOBILE_PAGE_STACK) : next;
    mobileBookPageDirection.value = "forward";
    mobilePageRevision.value += 1;
    syncMobilePageFromStack();
  }

  function replaceTopMobilePage(frame: MobileBookPageFrame) {
    if (mobileBookPageStack.value.length === 0) {
      mobileBookPageStack.value = [frame];
    } else {
      mobileBookPageStack.value = [...mobileBookPageStack.value.slice(0, -1), frame];
    }
    syncMobilePageFromStack();
  }

  function popMobilePage(): MobileBookPageFrame | null {
    clearMobileOverlays();
    if (mobileBookPageStack.value.length === 0) {
      mobileBookPageDirection.value = "back";
      syncMobilePageFromStack();
      return null;
    }
    const next = mobileBookPageStack.value.slice(0, -1);
    mobileBookPageStack.value = next;
    mobileBookPageDirection.value = "back";
    mobilePageRevision.value += 1;
    syncMobilePageFromStack();
    return next[next.length - 1] ?? null;
  }

  function enterMobileBookHub() {
    clearMobileOverlays();
    mobileBookTab.value = "book";
    mobileBookPageStack.value = [];
    mobileBookPageDirection.value = "none";
    syncMobilePageFromStack();
    navDirection.value = "forward";
    deps.surface.value = "book";
  }

  function leaveMobileBookToLobby() {
    clearMobileOverlays();
    mobileBookPageStack.value = [];
    mobileBookPageDirection.value = "none";
    syncMobilePageFromStack();
    navDirection.value = "back";
    deps.surface.value = "lobby";
  }

  function openMobileChapterPage(
    returnToDetail: MobileLeftDetail | null = null,
    chapterId = "",
  ) {
    clearMobileOverlays();
    if (returnToDetail) {
      const top = mobileBookPageStack.value[mobileBookPageStack.value.length - 1];
      const returnFrame: MobileBookPageFrame = { page: "detail", detail: returnToDetail };
      if (!top || !isSameMobileFrame(top, returnFrame)) {
        mobileBookPageStack.value = [...mobileBookPageStack.value, returnFrame];
      }
      pushMobilePage({ page: "chapter", chapterId });
      return;
    }
    mobileBookPageStack.value = [{ page: "chapter", chapterId }];
    mobileBookPageDirection.value = "forward";
    mobilePageRevision.value += 1;
    syncMobilePageFromStack();
  }

  function openMobileDetailPage(detail: MobileLeftDetail, push = false) {
    if (push || detail.kind === "entity-appearances") {
      pushMobilePage({ page: "detail", detail });
      return;
    }
    clearMobileOverlays();
    mobileBookPageStack.value = [{ page: "detail", detail }];
    mobileBookPageDirection.value = "forward";
    mobilePageRevision.value += 1;
    syncMobilePageFromStack();
  }

  function updateCurrentMobileDetail(detail: MobileLeftDetail) {
    replaceTopMobilePage({ page: "detail", detail });
  }

  function openMobileBookSearchPage() {
    clearMobileOverlays();
    mobileBookPageStack.value = [{ page: "search" }];
    mobileBookPageDirection.value = "forward";
    mobilePageRevision.value += 1;
    syncMobilePageFromStack();
  }

  function backToMobileBookHub() {
    clearMobileOverlays();
    mobileBookPageStack.value = [];
    mobileBookPageDirection.value = "back";
    mobilePageRevision.value += 1;
    syncMobilePageFromStack();
  }

  function backFromMobileChapter(): MobileBookPageFrame | null {
    return popMobilePage();
  }

  function backFromMobileDetail(): MobileBookPageFrame | null {
    return popMobilePage();
  }

  function openMobileLeftDrawer(tool?: BookLeftTool) {
    if (tool) {
      deps.bookLeftTool.value = tool;
    }
    mobileBottomSheetOpen.value = false;
    mobileEntityPreview.value = null;
    mobileLeftDrawerOpen.value = true;
  }

  function closeMobileLeftDrawer() {
    mobileLeftDrawerOpen.value = false;
  }

  function reconcileMobilePagesAfterSync(
    book: BookMeta,
    ents: EntityCard[],
    notes: NoteItem[],
  ): { clearedTop: boolean; clearedDrawerDetail: boolean } {
    const validChapterIds = new Set(book.chapters.map((c) => c.id));
    const validVolumeIds = new Set(book.volumes.map((v) => v.id));
    const validBookOutlineIds = new Set((book.bookOutlines ?? []).map((o) => o.id));
    const validEntityIds = new Set(ents.map((e) => e.id));
    const validNoteIds = new Set(notes.map((n) => n.id));

    const isDetailValid = (detail: MobileLeftDetail): boolean => {
      if (detail.kind === "chapter") return validChapterIds.has(detail.chapterId);
      if (detail.kind === "entity") return detail.id === "new" || validEntityIds.has(detail.id);
      if (detail.kind === "entity-appearances") return validEntityIds.has(detail.id);
      if (detail.kind === "note") return detail.id === "new" || validNoteIds.has(detail.id);
      if ("book" in detail.scope) return validBookOutlineIds.has(detail.scope.book.outlineId);
      if ("volume" in detail.scope) return validVolumeIds.has(detail.scope.volume.volumeId);
      return validChapterIds.has(detail.scope.chapter.chapterId);
    };

    const refreshDetailMeta = (detail: MobileLeftDetail): MobileLeftDetail => {
      if (detail.kind === "entity-appearances") {
        const ent = ents.find((e) => e.id === detail.id);
        return ent && ent.name !== detail.name ? { ...detail, name: ent.name } : detail;
      }
      if (detail.kind === "outline") {
        if ("book" in detail.scope) {
          const outlineId = detail.scope.book.outlineId;
          const bo = (book.bookOutlines ?? []).find((o) => o.id === outlineId);
          const nextTitle = bo ? `总纲 · ${bo.title}` : detail.title;
          return nextTitle === detail.title ? detail : { ...detail, title: nextTitle };
        }
        if ("volume" in detail.scope) {
          const volumeId = detail.scope.volume.volumeId;
          const vol = book.volumes.find((v) => v.id === volumeId);
          const nextTitle = vol ? `卷纲 · ${vol.title}` : detail.title;
          return nextTitle === detail.title ? detail : { ...detail, title: nextTitle };
        }
        const chapterId = detail.scope.chapter.chapterId;
        const ch = book.chapters.find((c) => c.id === chapterId);
        const nextTitle = ch ? `章纲 · ${ch.title}` : detail.title;
        return nextTitle === detail.title ? detail : { ...detail, title: nextTitle };
      }
      return detail;
    };

    const isFrameValid = (frame: MobileBookPageFrame): boolean => {
      if (frame.page === "search") return true;
      if (frame.page === "chapter") return validChapterIds.has(frame.chapterId);
      return isDetailValid(frame.detail);
    };

    if (mobileEntityPreview.value && !validEntityIds.has(mobileEntityPreview.value.entityId)) {
      mobileEntityPreview.value = null;
    }

    let clearedDrawerDetail = false;
    if (mobileLeftDetail.value) {
      if (!isDetailValid(mobileLeftDetail.value)) {
        mobileLeftDetail.value = null;
        clearedDrawerDetail = true;
      } else {
        mobileLeftDetail.value = refreshDetailMeta(mobileLeftDetail.value);
      }
    }

    const stack = mobileBookPageStack.value;
    if (stack.length === 0) {
      return { clearedTop: false, clearedDrawerDetail };
    }

    const top = stack[stack.length - 1];
    if (!isFrameValid(top)) {
      backToMobileBookHub();
      return { clearedTop: true, clearedDrawerDetail };
    }

    const nextStack = stack
      .filter((frame) => isFrameValid(frame))
      .map((frame) =>
        frame.page === "detail"
          ? { page: "detail" as const, detail: refreshDetailMeta(frame.detail) }
          : frame,
      );
    mobileBookPageStack.value = nextStack;
    syncMobilePageFromStack();
    return { clearedTop: false, clearedDrawerDetail };
  }

  function openMobileLeftDetail(detail: MobileLeftDetail) {
    mobileBottomSheetOpen.value = false;
    mobileEntityPreview.value = null;
    if (detail.kind === "chapter") {
      deps.bookLeftTool.value = "catalog";
    } else if (detail.kind === "entity" || detail.kind === "entity-appearances") {
      deps.bookLeftTool.value = "entities";
    } else if (detail.kind === "outline") {
      deps.bookLeftTool.value = "outlines";
    } else if (detail.kind === "note") {
      deps.bookLeftTool.value = "notes";
    }
    mobileLeftDrawerOpen.value = true;
    mobileLeftDetail.value = detail;
  }

  function backFromMobileLeftDetail() {
    if (mobileLeftDetail.value?.kind === "entity-appearances") {
      mobileLeftDetail.value = { kind: "entity", id: mobileLeftDetail.value.id };
      return;
    }
    mobileLeftDetail.value = null;
  }

  function openMobileBottomSheet(tab?: BookRightTab) {
    if (tab) {
      deps.bookRightTab.value = tab;
    }
    mobileBottomSheetSubpage.value = "root";
    mobileLeftDrawerOpen.value = false;
    mobileEntityPreview.value = null;
    mobileBottomSheetOpen.value = true;
  }

  function closeMobileBottomSheet() {
    mobileBottomSheetOpen.value = false;
    mobileBottomSheetSubpage.value = "root";
  }

  function openMobileEntityPreview(payload: MobileEntityPreview) {
    mobileBottomSheetOpen.value = false;
    mobileLeftDrawerOpen.value = false;
    mobileEntityPreview.value = payload;
  }

  function closeMobileEntityPreview() {
    mobileEntityPreview.value = null;
  }

  return {
    isMobileViewport,
    navDirection,
    mobileBookTab,
    mobileBookPageStack,
    mobileBookPage,
    mobileBookPageDirection,
    mobileBookDetail,
    mobilePageRevision,
    mobileLeftDrawerOpen,
    mobileLeftDetail,
    mobileBottomSheetOpen,
    mobileBottomSheetSubpage,
    mobileBottomSheetHeightVh,
    mobileEntityPreview,
    mobilePunctuationCustomizeOpen,
    enterMobileBookHub,
    leaveMobileBookToLobby,
    pushMobilePage,
    replaceTopMobilePage,
    popMobilePage,
    openMobileChapterPage,
    openMobileDetailPage,
    updateCurrentMobileDetail,
    openMobileBookSearchPage,
    backToMobileBookHub,
    backFromMobileChapter,
    backFromMobileDetail,
    openMobileLeftDrawer,
    closeMobileLeftDrawer,
    reconcileMobilePagesAfterSync,
    openMobileLeftDetail,
    backFromMobileLeftDetail,
    openMobileBottomSheet,
    closeMobileBottomSheet,
    openMobileEntityPreview,
    closeMobileEntityPreview,
  };
}
