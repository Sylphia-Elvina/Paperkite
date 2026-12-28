(() => {
  try {
    const saved = window.localStorage.getItem("paperkite.ui.theme");
    if (saved === "light" || saved === "paper" || saved === "dark") {
      document.documentElement.dataset.theme = saved;
    }
  } catch {
    // Ignore storage access errors during startup
  }
})();
