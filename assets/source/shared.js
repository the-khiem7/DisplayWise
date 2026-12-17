// Theme switch for rendered illustrations: ?theme=dark selects the dark tokens in the stylesheet.
document.documentElement.dataset.theme = new URLSearchParams(location.search).get("theme") === "dark" ? "dark" : "light";

// The DisplayWise mark as one sprite, so it follows the theme tokens: <svg><use href="#mark"/></svg>.
// Drawing: a display bezel, a placed tile with one cut corner on its left half, the cursor ring on its right half, a stand.
document.addEventListener("DOMContentLoaded", () => {
  const sprite = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  sprite.setAttribute("width", "0");
  sprite.setAttribute("height", "0");
  sprite.style.position = "absolute";
  sprite.innerHTML = `<symbol id="mark" viewBox="0 0 64 64">
    <rect x="4" y="8" width="56" height="40" fill="none" stroke="var(--ink)" stroke-width="5"/>
    <polygon points="10,14 30,14 30,36 24,42 10,42" fill="var(--tile)"/>
    <circle cx="43" cy="28" r="7" fill="none" stroke="var(--ring)" stroke-width="4"/>
    <circle cx="43" cy="28" r="2" fill="var(--ring)"/>
    <rect x="24" y="52" width="16" height="4" fill="var(--ink)"/>
  </symbol>`;
  document.body.prepend(sprite);
});

// Helpers shared by the source pages. Each returns an SVG string.
const DW = {
  // A display: bezel, screen, faint 3x3 hit grid. (x, y) top left, size w x h, optional stand.
  display(x, y, w, h, o = {}) {
    const g = o.grid === false ? "" :
      `<path class="gridl" d="M${x + w / 3} ${y}V${y + h}M${x + 2 * w / 3} ${y}V${y + h}M${x} ${y + h / 3}H${x + w}M${x} ${y + 2 * h / 3}H${x + w}"/>`;
    const stand = o.stand === false ? "" :
      `<rect class="stand" x="${x + w / 2 - 28}" y="${y + h + 3}" width="56" height="7"/><rect class="stand" x="${x + w / 2 - 6}" y="${y + h}" width="12" height="4"/>`;
    return `<rect class="bez" x="${x}" y="${y}" width="${w}" height="${h}"/>${g}${stand}`;
  },
  // A tile with the cut corner (bottom right). cls: tile | tile-ghost
  tile(x, y, w, h, cls = "tile", cut = 12) {
    return `<polygon class="${cls}" points="${x},${y} ${x + w},${y} ${x + w},${y + h - cut} ${x + w - cut},${y + h} ${x},${y + h}"/>`;
  },
  tileOutline(x, y, w, h, cut = 12) {
    return `<polygon class="tile-line" points="${x},${y} ${x + w},${y} ${x + w},${y + h - cut} ${x + w - cut},${y + h} ${x},${y + h}"/>`;
  },
  cursor(x, y, s = 1) {
    return `<path class="cur" transform="translate(${x} ${y}) scale(${s})" d="M0 0 L0 26 L7 20 L12 31 L17 29 L12 18 L21 18 Z"/>`;
  },
  arrow(x1, y1, x2, y2) {
    const a = Math.atan2(y2 - y1, x2 - x1), s = 11;
    const p = (da, r) => `${x2 - r * Math.cos(a + da)},${y2 - r * Math.sin(a + da)}`;
    return `<path class="arrow" d="M${x1} ${y1}L${x2 - 6 * Math.cos(a)} ${y2 - 6 * Math.sin(a)}"/>` +
      `<polygon class="arrowhead" points="${x2},${y2} ${p(0.45, s + 3)} ${p(-0.45, s + 3)}"/>`;
  },
  text(x, y, s, cls = "lbl", anchor = "start") {
    return `<text class="${cls}" x="${x}" y="${y}" text-anchor="${anchor}">${s}</text>`;
  },
  svg(w, h, inner) {
    return `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}">${inner}</svg>`;
  },
};
