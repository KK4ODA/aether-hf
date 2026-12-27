// Aether — the panel's colours: dark, or light for a screen in daylight or sunlight.
//
// A plain script, loaded in the head of the panel and of the undocked signal window before
// anything is drawn, so a light panel never opens dark first. The choice is the operator's
// alone (never the operating system's) and is kept in this browser's store, which the panel
// and its undocked window share: one changes, the other follows. Under the desktop shell
// the window's title bar is asked to match.

(() => {
  const KEY = "aether.theme";
  const THEMES = ["dark", "light"];

  function stored() {
    try {
      const value = localStorage.getItem(KEY);
      return THEMES.includes(value) ? value : "dark";
    } catch {
      // a browser that keeps nothing opens dark
      return "dark";
    }
  }

  function titleBar(theme) {
    // the shell's windows open dark; an older shell has no leave to change it, and says so
    // by refusing, which is nothing to report
    try {
      const win = window.__TAURI__?.window?.getCurrentWindow?.();
      win?.setTheme?.(theme)?.catch?.(() => {});
    } catch {
      // a browser, or an older shell
    }
  }

  function apply(theme) {
    if (theme === "light") document.documentElement.dataset.theme = "light";
    else delete document.documentElement.dataset.theme;
    titleBar(theme);
    // the canvases read their colours when they draw; a page that draws on events redraws now
    window.dispatchEvent(new CustomEvent("aether-theme", { detail: theme }));
  }

  /// Change the colours and keep the choice for the next start and the other window.
  function set(theme) {
    if (!THEMES.includes(theme)) theme = "dark";
    try {
      localStorage.setItem(KEY, theme);
    } catch {
      // kept for this page only
    }
    apply(theme);
  }

  window.addEventListener("storage", (event) => {
    if (event.key === KEY) apply(stored());
  });

  window.aetherTheme = {
    get: () => (document.documentElement.dataset.theme === "light" ? "light" : "dark"),
    set,
  };
  apply(stored());
})();

// Aether — the interface size: the whole panel drawn larger or smaller, for a screen whose
// scaling leaves it small (a high-DPI monitor at 100 %, or Linux without GDK_SCALE; issue #73).
//
// Under the desktop shell the size is the webview's zoom, which scales the text, the controls
// and the plots together, as a browser's own zoom does; the shell turns that browser zoom off,
// so this is the only way to it. In a browser tab nothing is set: its own Ctrl + and Ctrl −
// already do it. The choice is kept with the colours, in the store this radio's windows share,
// so the undocked signal and chat windows follow; each radio's windows keep their own.
//
// Sizes the panel keeps for its windows are in the page's pixels, which a zoom of 1.5 makes
// one and a half screen pixels: `placement.js` multiplies by `aetherZoom.get()` when it asks
// the shell for a size, so a window kept at one size opens at it again.

(() => {
  const KEY = "aether.zoom";
  const SIZES = [0.8, 0.9, 1, 1.1, 1.25, 1.5, 1.75, 2];
  let zoom = 1;

  function webview() {
    try {
      return window.__TAURI__?.webview?.getCurrentWebview?.() ?? null;
    } catch {
      return null;
    }
  }

  function stored() {
    try {
      const value = Number(localStorage.getItem(KEY));
      return SIZES.includes(value) ? value : 1;
    } catch {
      return 1;
    }
  }

  function apply(value) {
    const view = webview();
    if (!view?.setZoom) return;
    zoom = value;
    // an older shell has no leave to zoom and refuses: the panel stays at 100 %
    view.setZoom(value).catch?.(() => {
      zoom = 1;
    });
    window.dispatchEvent(new CustomEvent("aether-zoom", { detail: value }));
  }

  /// Draw the panel at `value` (one of `sizes`) and keep the choice.
  function set(value) {
    if (!SIZES.includes(value)) value = 1;
    try {
      localStorage.setItem(KEY, String(value));
    } catch {
      // kept for this page only
    }
    apply(value);
  }

  /// One size up (+1) or down (−1) the list.
  function step(by) {
    const at = SIZES.indexOf(zoom);
    set(SIZES[Math.max(0, Math.min(SIZES.length - 1, (at < 0 ? 2 : at) + by))]);
  }

  window.addEventListener("storage", (event) => {
    if (event.key === KEY) apply(stored());
  });

  // the keys a browser zooms with, which the shell's webview does not answer by itself
  window.addEventListener("keydown", (event) => {
    if (!webview() || !(event.ctrlKey || event.metaKey) || event.altKey) return;
    if (event.key === "=" || event.key === "+") step(1);
    else if (event.key === "-" || event.key === "_") step(-1);
    else if (event.key === "0") set(1);
    else return;
    event.preventDefault();
  });

  window.aetherZoom = {
    /// The zoom in use: 1 in a browser tab, whose own zoom the page cannot read.
    get: () => zoom,
    set,
    step,
    sizes: SIZES,
    /// Whether this page can set it: the desktop shell, not a browser tab.
    available: () => Boolean(webview()?.setZoom),
  };
  apply(stored());
})();
