(() => {
  const root = document.documentElement;
  if (!root || location.protocol !== "https:" || globalThis.deepSeekTitlebarInstalled) return;

  const handler = window.webkit?.messageHandlers?.titlebarAppearance;
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = 1;
  const pixel = canvas.getContext("2d", { willReadFrequently: true });
  if (!handler || !pixel) return;
  globalThis.deepSeekTitlebarInstalled = true;

  const systemDark = matchMedia("(prefers-color-scheme: dark)");
  const dialogs = 'dialog, [role="dialog"], [role="alertdialog"], [aria-modal="true"]';
  let lastSent;
  let lastPage;
  let sidebar;
  let scheduled = false;

  function dimming(style) {
    pixel.clearRect(0, 0, 1, 1);
    pixel.fillStyle = "transparent";
    pixel.fillStyle = style.backgroundColor;
    pixel.fillRect(0, 0, 1, 1);
    const [r, g, b, alpha] = pixel.getImageData(0, 0, 1, 1).data;
    return Math.max(r, g, b) <= 24 ? (alpha / 255) * Number(style.opacity) : 0;
  }

  function backdrop(y) {
    if (CSS.supports("selector(dialog:modal)")) {
      const dialog = document.querySelector("dialog:modal");
      if (dialog) return { opacity: dimming(getComputedStyle(dialog, "::backdrop")), native: true };
    }
    for (const element of document.elementsFromPoint(innerWidth / 2, y)) {
      if (element === root || element === document.body) continue;
      const { left, top, right, bottom } = element.getBoundingClientRect();
      if (left > 1 || top > 1 || right < innerWidth - 1 || bottom < innerHeight - 1) continue;
      const style = getComputedStyle(element);
      if (style.position !== "fixed" && style.position !== "absolute") continue;
      const opacity = dimming(style);
      if (opacity > 0 && opacity < 1) return { opacity, element };
    }
    return { opacity: 0 };
  }

  function samplePage(y, mask) {
    const body = document.body;
    const rootStyle = getComputedStyle(root);
    const bodyStyle = body && getComputedStyle(body);
    const schemes = [bodyStyle?.colorScheme, rootStyle.colorScheme]
      .find(value => value && value !== "normal")?.split(/\s+/) ?? [];
    const dark = schemes.includes("dark") && (!schemes.includes("light") || systemDark.matches);
    const base = [dark ? "#000" : "#fff", rootStyle.backgroundColor, bodyStyle?.backgroundColor];
    const cache = new Map();
    const styles = new Map();

    function sample(x) {
      const colors = [...base];
      let surface;
      for (const element of document.elementsFromPoint(x, y).reverse()) {
        if (element === root || element === body || (mask.element && mask.element === element)) continue;
        if (mask.opacity && element.closest(dialogs)) continue;
        if (!styles.has(element)) {
          const rect = element.getBoundingClientRect();
          const style = rect.height >= innerHeight * 0.75 && rect.width >= 16 && getComputedStyle(element);
          styles.set(element, style && style.opacity !== "0" ? style.backgroundColor : "");
        }
        const color = styles.get(element);
        if (color && color !== "rgba(0, 0, 0, 0)" && color !== "transparent") {
          colors.push(color);
          surface = element;
        }
      }
      const key = colors.join("/");
      if (!cache.has(key)) {
        for (const color of colors) {
          if (!color) continue;
          pixel.fillStyle = color;
          pixel.fillRect(0, 0, 1, 1);
        }
        cache.set(key, Array.from(pixel.getImageData(0, 0, 1, 1).data.slice(0, 3)));
      }
      return { rgb: cache.get(key), surface };
    }

    // WebKit reserves space above this viewport. Sample the two surfaces at its visible top.
    const start = Math.min(8, innerWidth / 4);
    const end = innerWidth - start;
    const left = sample(start);
    const right = sample(end);
    const isLeft = candidate => candidate.rgb.every((value, index) => value === left.rgb[index]);
    if (isLeft(right)) return { colors: [...right.rgb, ...right.rgb, 0], sidebar: left.surface };

    // The sidebar can resize or collapse. Find where its paint ends in viewport coordinates.
    let lo = start;
    let hi = end;
    while (hi - lo > 0.75) {
      const middle = (lo + hi) / 2;
      if (isLeft(sample(middle))) lo = middle;
      else hi = middle;
    }
    return { colors: [...left.rgb, ...right.rgb, hi / innerWidth], sidebar: left.surface };
  }

  function update() {
    scheduled = false;
    if (innerWidth < 2 || innerHeight < 2) return;
    const y = 1;
    const mask = backdrop(y);
    // Native dialogs can make the underlying layout unavailable to hit testing.
    const page = mask.native && lastPage ? lastPage : samplePage(y, mask);
    lastPage = page;
    if (sidebar !== page.sidebar) {
      if (sidebar) sizes.unobserve(sidebar);
      sidebar = page.sidebar;
      if (sidebar) sizes.observe(sidebar);
    }
    const appearance = [...page.colors, mask.opacity];
    const key = appearance.join(",");
    if (key !== lastSent) {
      lastSent = key;
      handler.postMessage(appearance);
    }
  }

  function schedule() {
    if (scheduled) return;
    scheduled = true;
    requestAnimationFrame(update);
  }

  const sizes = new ResizeObserver(schedule);
  sizes.observe(root);
  new MutationObserver(schedule).observe(root, {
    subtree: true,
    childList: true,
    attributes: true,
    attributeFilter: ["class", "style", "data-theme", "data-ds-theme", "data-color-scheme", "data-state", "open", "hidden", "aria-hidden", "aria-modal"],
  });
  for (const event of ["load", "resize", "transitionend", "animationend"]) {
    addEventListener(event, schedule, true);
  }
  addEventListener("pageshow", () => {
    lastSent = undefined;
    schedule();
  });
  systemDark.addEventListener("change", schedule);
  schedule();
})();
