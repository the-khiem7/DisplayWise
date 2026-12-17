document.documentElement.dataset.theme = new URLSearchParams(location.search).get("theme") === "dark" ? "dark" : "light";

// The mark: a rounded square with two side-by-side panes, the right one dimmed.
const MARK = `<rect width="64" height="64" rx="16" fill="var(--accent)"/><rect x="13" y="13" width="17" height="38" rx="6" fill="var(--on-accent)"/><rect x="34" y="13" width="17" height="38" rx="6" fill="var(--on-accent)" opacity=".55"/>`;

const DW = {
  mark(size) { return `<svg width="${size}" height="${size}" viewBox="0 0 64 64" style="display:block;flex:none">${MARK}</svg>`; },
  cursor(l, t, k = 1) {
    return `<svg class="cur" style="left:${l}px;top:${t}px" width="${22 * k}" height="${30 * k}" viewBox="0 0 18 26"><path d="M0 0L0 22L6 17L10 26L14 24L10 15L18 15Z" fill="#14161a" stroke="#fff" stroke-width="1.5" stroke-linejoin="round"/></svg>`;
  },
  // The drag panel inside a scene (800 x 480 units), centred at `cx` with its top at `top`:
  // a display card with one button per display, a stem, then the layout row.
  // `hot` is the lit region 0 to 7 (quarters, left, right, top, bottom).
  panel(cx, top, hot, displays = 1, selected = 0) {
    const cell = ['left:0;top:0;width:50%;height:50%', 'left:50%;top:0;width:50%;height:50%', 'left:0;top:50%;width:50%;height:50%', 'left:50%;top:50%;width:50%;height:50%', 'left:0;top:0;width:50%;height:100%', 'left:50%;top:0;width:50%;height:100%', 'left:0;top:0;width:100%;height:50%', 'left:0;top:50%;width:100%;height:50%'];
    const lines = ['<s style="left:50%;top:0;width:2px;height:100%"></s><s style="left:0;top:50%;width:100%;height:2px"></s>', '<s style="left:50%;top:0;width:2px;height:100%"></s>', '<s style="left:0;top:50%;width:100%;height:2px"></s>'];
    const first = [0, 4, 6], count = [4, 2, 2];
    const dw = 20 + 88 * displays + 10 * (displays - 1), dh = 70, lw = 274, lh = 75;
    const ly = top + dh + 10, lx = cx - lw / 2;
    let html = `<div class="pcard" style="left:${cx - dw / 2}px;top:${top}px;width:${dw}px;height:${dh}px"></div><div class="pstem" style="left:${cx - 2.5}px;top:${top + dh}px"></div>`;
    for (let i = 0; i < displays; i++) html += `<div class="dbtn${i === selected ? " sel" : ""}" style="left:${cx - dw / 2 + 10 + i * 98}px;top:${top + 10}px"><i></i>${i + 1}</div>`;
    html += `<div class="pcard" style="left:${lx}px;top:${ly}px;width:${lw}px;height:${lh}px"></div>`;
    for (let i = 0; i < 3; i++) {
      const lit = hot != null && hot >= first[i] && hot < first[i] + count[i] ? `<u style="${cell[hot]}"></u>` : "";
      html += `<div class="pbox" style="left:${lx + 10 + i * 88}px;top:${ly + 14}px">${lit}${lines[i]}</div>`;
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
      DW.win(290, 200, 356, 196, "", "app") + DW.preview(12, 12, 376, 410) + DW.panel(466, 196, 4, 1, 0) + DW.badge(1, true) + DW.cursor(446, 300));
  },
};
document.addEventListener("DOMContentLoaded", () => {
  document.querySelectorAll("[data-js]").forEach((el) => { el.outerHTML = new Function("DW", "return " + el.dataset.js)(DW); });
});
