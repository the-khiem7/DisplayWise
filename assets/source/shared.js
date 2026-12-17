document.documentElement.dataset.theme = new URLSearchParams(location.search).get("theme") === "dark" ? "dark" : "light";

// The mark: a rounded square with two side-by-side panes, the right one dimmed.
const MARK = `<rect width="64" height="64" rx="16" fill="var(--accent)"/><rect x="13" y="13" width="17" height="38" rx="6" fill="var(--on-accent)"/><rect x="34" y="13" width="17" height="38" rx="6" fill="var(--on-accent)" opacity=".55"/>`;

const DW = {
  mark(size) { return `<svg width="${size}" height="${size}" viewBox="0 0 64 64" style="display:block;flex:none">${MARK}</svg>`; },
  cursor(l, t, k = 1) {
    return `<svg class="cur" style="left:${l}px;top:${t}px" width="${22 * k}" height="${30 * k}" viewBox="0 0 18 26"><path d="M0 0L0 22L6 17L10 26L14 24L10 15L18 15Z" fill="#14161a" stroke="#fff" stroke-width="1.5" stroke-linejoin="round"/></svg>`;
  },
  tile(l, t, w, h, hot, tag) { return `<div class="tile${hot ? " hot" : ""}" style="left:${l}px;top:${t}px;width:${w}px;height:${h}px">${tag ? `<div class="tag">${tag}</div>` : ""}</div>`; },
  win(l, t, w, h, title, kind) {
    const lines = kind === "code"
      ? [60, 82, 48, 74, 40, 66].map((p) => `<div class="ln" style="width:${p}%"></div>`).join("")
      : kind === "term"
        ? [50, 70, 38, 58].map((p) => `<div class="ln" style="width:${p}%"></div>`).join("")
        : `<div class="ln" style="width:55%"></div><div class="ln" style="width:80%"></div><div class="blk"></div><div class="ln" style="width:65%"></div>`;
    return `<div class="win ${kind || ""}" style="left:${l}px;top:${t}px;width:${w}px;height:${h}px"><div class="bar"><i></i><i></i><i></i><span>${title || ""}</span></div>${lines}</div>`;
  },
  taskbar() {
    const icons = [0, 1, 2, 3, 4].map((i) => `<div class="ic" style="left:${330 + i * 36}px"></div>`).join("");
    return `<div class="tb">${icons}<div class="tray"><b></b><b></b>${DW.mark(20)}</div></div>`;
  },
  // A desktop at (x, y), scale s. `inner` is the HTML inside it.
  desk(x, y, s, inner, cls = "") {
    return `<div class="scene ${cls}" style="left:${x}px;top:${y}px;transform:scale(${s})">${inner}${DW.taskbar()}</div>`;
  },
  switcher(x, y, s) {
    return DW.desk(x, y, s,
      DW.tile(14, 14, 380, 406, true, "Left half") + DW.tile(406, 14, 380, 197) + DW.tile(406, 223, 380, 197) +
      DW.win(250, 140, 340, 230, "", "app") + DW.cursor(470, 146));
  },
};
document.addEventListener("DOMContentLoaded", () => {
  document.querySelectorAll("[data-js]").forEach((el) => { el.outerHTML = new Function("DW", "return " + el.dataset.js)(DW); });
});
