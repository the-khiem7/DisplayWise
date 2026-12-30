document.documentElement.dataset.theme = new URLSearchParams(location.search).get("theme") === "dark" ? "dark" : "light";

// The mark: a rounded square with two side-by-side panes, the right one dimmed.
const MARK = `<rect width="64" height="64" rx="16" fill="var(--accent)"/><rect x="13" y="13" width="17" height="38" rx="6" fill="var(--on-accent)"/><rect x="34" y="13" width="17" height="38" rx="6" fill="var(--on-accent)" opacity=".55"/>`;

// The inner shapes of the app's icons, copied from docs/design/icons/<name>.svg.
const ICONS = {
  "show-desktop": `<rect x="3" y="4" width="18" height="13" rx="2"/><path d="M12 17v3.5M8.5 20.5h7"/><path d="M12 7.5v4.75M9.75 10.25 12 12.5l2.25-2.25M8 14.5h8"/>`,
  screenshot: `<path d="M3.5 8V5.5a2 2 0 0 1 2-2H8M16 3.5h2.5a2 2 0 0 1 2 2V8M20.5 16v2.5a2 2 0 0 1-2 2H16M8 20.5H5.5a2 2 0 0 1-2-2V16"/><circle cx="12" cy="12" r="3.25"/>`,
  record: `<circle cx="12" cy="12" r="8.5"/><circle cx="12" cy="12" r="3.25" fill="currentColor" stroke="none"/>`,
  "mic-filled": `<rect x="9" y="3" width="6" height="11" rx="3" fill="currentColor"/><path d="M5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21M9 21h6"/>`,
  "cursor-lock": `<path d="M5 3.5v12.25l3.25-3 2.25 4.9 2-.9-2.25-4.85h4.5Z"/><rect x="14" y="15.25" width="7" height="5.75" rx="1.25"/><path d="M15.75 15.25v-1.5a1.75 1.75 0 0 1 3.5 0v1.5"/>`,
  "mode-pc-only": `<rect x="2.5" y="6" width="8.5" height="7" rx="1.25"/><path d="M6.75 13v3M4.75 17.5h4"/><rect x="4.5" y="8" width="4.5" height="3" rx=".5" fill="currentColor" stroke="none"/><rect x="13" y="6" width="8.5" height="7" rx="1.25" stroke-dasharray="1.5 2"/><path d="M17.25 13v3M15.25 17.5h4" stroke-dasharray="1.5 2"/>`,
  "mode-duplicate": `<rect x="2.5" y="6" width="8.5" height="7" rx="1.25"/><path d="M6.75 13v3M4.75 17.5h4"/><rect x="13" y="6" width="8.5" height="7" rx="1.25"/><path d="M17.25 13v3M15.25 17.5h4"/><rect x="4.5" y="8" width="4.5" height="3" rx=".5" fill="currentColor" stroke="none"/><rect x="15" y="8" width="4.5" height="3" rx=".5" fill="currentColor" stroke="none"/>`,
  "mode-extend": `<rect x="2.5" y="6" width="8.5" height="7" rx="1.25"/><path d="M6.75 13v3M4.75 17.5h4"/><rect x="13" y="6" width="8.5" height="7" rx="1.25"/><path d="M17.25 13v3M15.25 17.5h4"/><rect x="4.5" y="8" width="15" height="3" rx=".5" fill="currentColor" stroke="none"/><path d="M11 9.5h2" stroke-width="3" stroke-linecap="butt"/>`,
  "mode-second-only": `<rect x="2.5" y="6" width="8.5" height="7" rx="1.25" stroke-dasharray="1.5 2"/><path d="M6.75 13v3M4.75 17.5h4" stroke-dasharray="1.5 2"/><rect x="13" y="6" width="8.5" height="7" rx="1.25"/><path d="M17.25 13v3M15.25 17.5h4"/><rect x="15" y="8" width="4.5" height="3" rx=".5" fill="currentColor" stroke="none"/>`,
  "app-group": `<path d="M7 9V5a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2h-2"/><rect x="3" y="9" width="14" height="11" rx="2"/><path d="M3 12.5h14"/>`,
  launch: `<path d="M8 5.5v13l10-6.5Z"/>`,
  settings: `<path d="M20.41 10.21L20.41 13.79L18.15 14.39L18.04 14.66L19.22 16.68L16.68 19.22L14.66 18.04L14.39 18.15L13.79 20.41L10.21 20.41L9.61 18.15L9.34 18.04L7.32 19.22L4.78 16.68L5.96 14.66L5.85 14.39L3.59 13.79L3.59 10.21L5.85 9.61L5.96 9.34L4.78 7.32L7.32 4.78L9.34 5.96L9.61 5.85L10.21 3.59L13.79 3.59L14.39 5.85L14.66 5.96L16.68 4.78L19.22 7.32L18.04 9.34L18.15 9.61Z"/><circle cx="12" cy="12" r="2.75"/>`,
  window: `<rect x="3" y="4.5" width="18" height="15" rx="2"/><path d="M3 8.5h18M6 6.5h.01M8.5 6.5h.01"/>`,
};

const DW = {
  mark(size) { return `<svg width="${size}" height="${size}" viewBox="0 0 64 64" style="display:block;flex:none">${MARK}</svg>`; },
  cursor(l, t, k = 1) {
    return `<svg class="cur" style="left:${l}px;top:${t}px" width="${22 * k}" height="${30 * k}" viewBox="0 0 18 26"><path d="M0 0L0 22L6 17L10 26L14 24L10 15L18 15Z" fill="#14161a" stroke="#fff" stroke-width="1.5" stroke-linejoin="round"/></svg>`;
  },
  // The drag panel inside a scene (800 x 480 units), centred at `cx` with its top at `top`:
  // a display card with one button per display, a 4 unit gap, then the layout row (6 units of padding).
  // `hot` is the lit region 0 to 7 (quarters, left, right, top, bottom).
  panel(cx, top, hot, displays = 1, selected = 0) {
    const cell = ['left:0;top:0;width:50%;height:50%', 'left:50%;top:0;width:50%;height:50%', 'left:0;top:50%;width:50%;height:50%', 'left:50%;top:50%;width:50%;height:50%', 'left:0;top:0;width:50%;height:100%', 'left:50%;top:0;width:50%;height:100%', 'left:0;top:0;width:100%;height:50%', 'left:0;top:50%;width:100%;height:50%'];
    const lines = ['<s style="left:50%;top:0;width:1.5px;height:100%"></s><s style="left:0;top:50%;width:100%;height:1.5px"></s>', '<s style="left:50%;top:0;width:1.5px;height:100%"></s>', '<s style="left:0;top:50%;width:100%;height:1.5px"></s>'];
    const first = [0, 4, 6], count = [4, 2, 2];
    const dw = 14 + 106 * displays + 6 * (displays - 1), dh = 68, lw = 3 * 90 + 2 * 6 + 14, lh = 68;
    const ly = top + dh + 4, lx = cx - lw / 2;
    let html = `<div class="pcard" style="left:${cx - dw / 2}px;top:${top}px;width:${dw}px;height:${dh}px"></div>`;
    for (let i = 0; i < displays; i++) html += `<div class="dbtn${i === selected ? " sel" : ""}" style="left:${cx - dw / 2 + 7 + i * 112}px;top:${top + 7}px"><i></i>${i + 1}</div>`;
    html += `<div class="pcard" style="left:${lx}px;top:${ly}px;width:${lw}px;height:${lh}px"></div>`;
    for (let i = 0; i < 3; i++) {
      const lit = hot != null && hot >= first[i] && hot < first[i] + count[i] ? `<u style="${cell[hot]}"></u>` : "";
      html += `<div class="pbox" style="left:${lx + 7 + i * 96}px;top:${ly + 7}px">${lit}${lines[i]}</div>`;
    }
    return html;
  },
  // The target preview: a light accent fill with an accent edge, inset from the target.
  preview(l, t, w, h) { return `<div class="preview" style="left:${l}px;top:${t}px;width:${w}px;height:${h}px"></div>`; },
  // A display number badge at the lower left of the work area of a scene.
  badge(n, on) { return `<div class="badge${on ? " on" : ""}" style="left:21px;top:335px">${n}</div>`; },  win(l, t, w, h, title, kind) {
    const lines = kind === "code"
      ? [60, 82, 48, 74, 40, 66].map((p) => `<div class="ln" style="width:${p}%"></div>`).join("")
      : kind === "term"
        ? [50, 70, 38, 58].map((p) => `<div class="ln" style="width:${p}%"></div>`).join("")
        : `<div class="ln" style="width:55%"></div><div class="ln" style="width:80%"></div><div class="blk"></div><div class="ln" style="width:65%"></div>`;
    return `<div class="win ${kind || ""}" style="left:${l}px;top:${t}px;width:${w}px;height:${h}px"><div class="bar"><i></i><i></i><i></i><span>${title || ""}</span></div>${lines}</div>`;
  },
  taskbar(w = 800) {
    const icons = [0, 1, 2, 3, 4].map((i) => `<div class="ic" style="left:${w / 2 - 70 + i * 36}px"></div>`).join("");
    return `<div class="tb">${icons}<div class="tray"><b></b><b></b>${DW.mark(20)}</div></div>`;
  },
  // An app icon from docs/design/icons (24 unit grid, 1.5 stroke, currentColor). `size` is "", "sm" or "lg".
  ic(name, size = "") {
    return `<span class="ic ${size}"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</svg></span>`;
  },
  // A desktop at (x, y), scale s. `inner` is the HTML inside it.
  desk(x, y, s, inner, cls = "") {
    return `<div class="scene ${cls}" style="left:${x}px;top:${y}px;transform:scale(${s})">${inner}${DW.taskbar()}</div>`;
  },
  switcher(x, y, s) {
    return DW.desk(x, y, s,
      DW.win(290, 200, 356, 196, "", "app") + DW.preview(12, 12, 376, 410) + DW.panel(466, 196, 4, 1, 0) + DW.badge(1, true) + DW.cursor(446, 300));
  },
};
document.addEventListener("DOMContentLoaded", () => {
  document.querySelectorAll("[data-js]").forEach((el) => { el.outerHTML = new Function("DW", "return " + el.dataset.js)(DW); });
});
