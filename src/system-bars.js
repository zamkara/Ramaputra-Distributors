(() => {
  if (window.__rpdSystemBars || !window.AndroidSystemBars) return;
  window.__rpdSystemBars = true;

  // [r, g, b, alpha] of a computed color, each channel 0..255 and alpha 0..1; null when it cannot be read.
  function parse(color) {
    if (!color || color === 'transparent') return null;
    const hex = color.match(/^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i);
    if (hex) return [parseInt(hex[1], 16), parseInt(hex[2], 16), parseInt(hex[3], 16), 1];
    const alpha = value => value === undefined ? 1
      : value.endsWith('%') ? Number(value.slice(0, -1)) / 100 : Number(value);
    const matchRgb = color.match(/^rgba?\(\s*([\d.]+)[,\s]+([\d.]+)[,\s]+([\d.]+)(?:[,\s\/]+([\d.]+%?))?\s*\)$/i);
    if (matchRgb) return [...matchRgb.slice(1, 4).map(Number), alpha(matchRgb[4])];
    // Newer Chromium (the WebView included) gives an oklch() token's computed color as color(srgb r g b),
    // each 0..1 and sometimes a hair outside it.
    const srgb = color.match(/^color\(\s*srgb\s+(-?[\d.]+)\s+(-?[\d.]+)\s+(-?[\d.]+)(?:\s*\/\s*([\d.]+%?))?\s*\)$/i);
    if (srgb) return [...srgb.slice(1, 4).map(value => Math.max(0, Math.min(1, Number(value))) * 255), alpha(srgb[4])];
    const oklch = color.match(/^oklch\(\s*([\d.]+)(%?)\s+([\d.]+)(%?)\s+(-?[\d.]+)(?:deg)?(?:\s*\/\s*([\d.]+%?))?\s*\)$/i);
    if (!oklch) return null;
    const L = Number(oklch[1]) / (oklch[2] ? 100 : 1);
    const C = Number(oklch[3]) / (oklch[4] ? 100 : 1);
    const hue = Number(oklch[5]) * Math.PI / 180;
    const a = C * Math.cos(hue);
    const b = C * Math.sin(hue);
    const l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3;
    const m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3;
    const s = (L - 0.0894841775 * a - 1.2914855480 * b) ** 3;
    const linear = [
      4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
      -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
      -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
    ];
    return [...linear.map(value => {
      const gamma = value <= 0.0031308 ? 12.92 * value : 1.055 * value ** (1 / 2.4) - 0.055;
      return Math.max(0, Math.min(1, gamma)) * 255;
    }), alpha(oklch[6])];
  }

  function hex(channels) {
    return '#' + channels.slice(0, 3).map(value => Math.round(value).toString(16).padStart(2, '0')).join('');
  }

  function rgb(color) {
    const channels = parse(color);
    return channels && channels[3] > 0 ? hex(channels) : null;
  }

  function token(name) {
    return rgb(getComputedStyle(document.documentElement).getPropertyValue(name).trim());
  }

  // The color seen at (middle, y): a see-through layer on top, such as a drawer's or dialog's dimming overlay,
  // is blended over what lies under it, as the screen shows it, rather than taken as it is.
  function visibleColor(y, base) {
    const layers = [];
    for (const element of document.elementsFromPoint(innerWidth / 2, y)) {
      const style = getComputedStyle(element);
      if (style.visibility === 'hidden') continue;
      const color = parse(style.backgroundColor);
      if (!color) continue;
      const alpha = color[3] * Number(style.opacity || 1);
      if (alpha <= 0) continue;
      layers.push([color[0], color[1], color[2], Math.min(1, alpha)]);
      if (alpha >= 1) break;
    }
    if (!layers.length) return null;
    let result = layers[layers.length - 1][3] >= 1 ? layers.pop() : parse(base) || [0, 0, 0, 1];
    for (let i = layers.length - 1; i >= 0; i--) {
      const [r, g, b, a] = layers[i];
      result = [r * a + result[0] * (1 - a), g * a + result[1] * (1 - a), b * a + result[2] * (1 - a), 1];
    }
    return hex(result);
  }

  let previous = '';
  let timer;
  function update() {
    clearTimeout(timer);
    timer = setTimeout(() => {
      if (!document.body || innerWidth < 1 || innerHeight < 1) return;
      const base = token('--surface-base');
      if (!base) return;
      const profile = /^\/profile\/?$/.test(location.pathname);
      const auth = /^\/(login|update-password)\/?$/.test(location.pathname);
      const nav = document.querySelector('[data-slot="mobile-nav"]');
      const hasNav = !auth && nav && nav.getBoundingClientRect().height > 0 &&
        getComputedStyle(nav).visibility !== 'hidden';
      // The sign-in pages read the color they show, as any page: on a phone their card fills the screen
      // (--surface-base); wider, the card sits on the page's --surface-gray-1 (dmsx-fe AuthCard, 2026-11-23).
      // The very edge, as the navigation bar reads the other one: a few pixels further down a control can start
      // (the search page's box, 12px from the top) and the bar would take its color.
      const status = profile
        ? token('--surface-gray-1') || base
        : visibleColor(Math.min(1, innerHeight - 1), base) || base;
      const navigation = hasNav
        ? rgb(getComputedStyle(nav).backgroundColor) || token('--surface-elevation-2') || base
        : profile ? token('--surface-gray-1') || base
        : visibleColor(Math.max(0, innerHeight - 2), base) || base;
      const colors = JSON.stringify({ status, navigation });
      if (colors !== previous) {
        previous = colors;
        window.AndroidSystemBars.postMessage(colors);
      }
    }, 80);
  }

  function observe() {
    if (!document.documentElement) {
      addEventListener('DOMContentLoaded', observe, { once: true });
      return;
    }
    new MutationObserver(update).observe(document.documentElement, {
      attributes: true,
      childList: true,
      subtree: true,
      attributeFilter: ['class', 'style', 'data-theme', 'hidden'],
    });
    update();
  }
  addEventListener('load', update);
  addEventListener('pageshow', update);
  addEventListener('resize', update);
  addEventListener('scroll', update, { capture: true, passive: true });
  // A drawer's overlay fades in and out: read the colors again once it has settled.
  addEventListener('animationend', update, true);
  addEventListener('transitionend', update, true);
  matchMedia('(prefers-color-scheme: dark)').addEventListener('change', update);
  observe();

  if (window.AndroidDownload) {
    const blobs = new Map();
    const createUrl = URL.createObjectURL.bind(URL);
    const revokeUrl = URL.revokeObjectURL.bind(URL);
    const anchorClick = HTMLAnchorElement.prototype.click;
    URL.createObjectURL = function (obj) {
      const url = createUrl(obj);
      if (obj instanceof Blob) blobs.set(url, obj);
      return url;
    };
    URL.revokeObjectURL = function (url) {
      setTimeout(() => blobs.delete(url), 5000);
      return revokeUrl(url);
    };
    HTMLAnchorElement.prototype.click = function () {
      const blob = this.href && blobs.get(this.href);
      if (blob && this.hasAttribute('download')) {
        const name = this.getAttribute('download') || 'download';
        const fr = new FileReader();
        fr.onloadend = () => window.AndroidDownload.save(fr.result, name, blob.type || '');
        fr.readAsDataURL(blob);
        return;
      }
      return anchorClick.apply(this, arguments);
    };
  }
})();
