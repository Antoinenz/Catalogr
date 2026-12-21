const $ = (h) => { const t = document.createElement("template"); t.innerHTML = h.trim(); return t.content.firstChild; };
const at = (slot) => LIB.items.find((i) => i.slot === slot);
const src = (i) => (window.PICS || {})[i.pic] || `cards/${i.pic}.png`;

function shape(kind, w) {
  const m = { SD: [18, 24, "polygon(0 0,80% 0,100% 15%,100% 100%,0 100%)"], microSD: [15, 20, "polygon(0 0,72% 0,72% 26%,100% 38%,100% 100%,0 100%)"], "USB stick": [11, 24, ""], "Hard drive": [18, 25, ""], Adapter: [18, 24, "polygon(0 0,80% 0,100% 15%,100% 100%,0 100%)"] }[kind];
  const k = (w || m[0]) / m[0];
  if (kind === "USB stick") return `<svg width="${m[0] * k}" height="${m[1] * k}" viewBox="0 0 11 24"><rect x="2.5" y=".5" width="6" height="7" fill="var(--bg)" stroke="var(--thumb-line)"/><rect x=".5" y="7.5" width="10" height="16" rx="2" fill="var(--thumb)" stroke="var(--thumb-line)"/></svg>`;
  if (kind === "Hard drive") return `<svg width="${m[0] * k}" height="${m[1] * k}" viewBox="0 0 18 25"><rect x=".5" y=".5" width="17" height="24" rx="2" fill="var(--thumb)" stroke="var(--thumb-line)"/><rect x="3.5" y="4.5" width="11" height="9" fill="none" stroke="var(--thumb-line)"/></svg>`;
  return `<svg width="${m[0] * k}" height="${m[1] * k}" viewBox="0 0 18 24">${kind === "microSD" ? '<path d="M1.5.5h10v5l1.2 1.2v1.6l3.8 1.7v13.5h-15z"' : '<path d="M1.5.5h11.7l3.8 3.8v19.2h-15.5z"'} fill="var(--thumb)" stroke="var(--thumb-line)"/></svg>`;
}
const full = (i) => i.kind === "SD" || i.kind === "microSD" ? `${i.name} ${i.size}` : i.name;
const picture = (i, h) => i.pic ? `<img src="${src(i)}" alt="" style="height:${i.kind === "microSD" ? h * .82 : h}px;display:block">` : shape(i.kind, h * (i.kind === "Hard drive" ? .72 : .75));

function sidebar(on) {
  const s = LIB.sidebar, nav = (t, n, k) => `<div class="nav ${k === on ? "on" : ""}"><span>${t}</span><small>${n}</small></div>`;
  return `<nav class="sidebar"><div class="lights"><i></i><i></i><i></i></div>
    ${nav("Drives", LIB.items.filter((i) => i.kind !== "Adapter").length, "drives")}${nav("Files", "", "files")}${nav("History", "", "history")}
    <div class="group" style="margin-top:16px">Kept in</div>${s.cases.map((c, n) => nav(c, n ? LIB.items.filter((i) => !i.slot).length : LIB.items.filter((i) => i.slot && i.kind !== "Adapter").length, "case" + n)).join("")}
    <div class="group" style="margin-top:16px">Plugged in</div>${s.plugged.map((c, n) => nav(c[0], c[1], "plug" + n)).join("")}</nav>`;
}

function caseView(layer, selected) {
  const half = (side) => `<div class="half ${side === "R" ? "gasket" : ""}"><div class="foam">${[1, 2, 3].flatMap((r) => ["a", "b"].map((c) => cell(`${side}${r}${c}`))).join("")}</div></div>`;
  const cell = (slot) => {
    const sd = at(slot), under = [at(slot + ".1"), at(slot + ".2")];
    const here = under.map((u) => u && !u.out);
    const recess = (u, n) => `<div class="recess ${n ? "b" : "a"}">${u && !u.out
      ? `<button class="pick ${selected === u.id ? "on" : ""}" data-id="${u.id}" aria-label="${full(u)}, ${u.what}">${u.pic ? `<img src="${src(u)}" alt="">` : `<span class="micro">${u.size}</span>`}</button>`
      : `<div class="gap"></div>`}</div>`;
    let inside, cap;
    if (layer === "cards") {
      inside = sd ? `<button class="pick ${selected === sd.id ? "on" : ""}" data-id="${sd.id}" aria-label="${full(sd)}, ${sd.what}"><div class="hole"><img src="${src(sd)}" alt=""></div></button>` : `<div class="hole">${under.map(recess).join("")}</div>`;
      cap = sd ? sd.what : "";
    } else {
      inside = `<div class="hole"></div>${under.map(recess).join("")}`;
      cap = under.filter((u) => u && !u.out).map((u) => u.what).join("<br>");
    }
    const pips = layer === "cards" && here.some(Boolean) ? `<div class="pips" title="microSD cards underneath">${here.map((h) => `<i class="${h ? "full" : ""}"></i>`).join("")}</div>` : "";
    return `<div class="slot"><div class="spot">${inside}</div><div class="cap"><span>${cap}</span>${pips}</div></div>`;
  };
  return `<div class="case">${half("L")}${half("R")}</div>`;
}

const PLACE = (s) => s ? `${LIB.caseName}, ${s[0] === "L" ? "left" : "right"} side, row ${s[1]}${s.includes(".") ? ", underneath" : ""}` : "";
function details(i) {
  const facts = i.facts || [i.size && ["Size", i.size], ["Type", i.kind === "SD" ? "SD card" : i.kind === "microSD" ? "microSD card" : i.kind], i.fs && ["Format", i.fs], i.id_text && ["Volume ID", `<span class="mono">${i.id_text}</span>`], ["Kept in", PLACE(i.slot)], i.out && ["Now in", i.out]].filter(Boolean);
  const checked = i.events || i.count;
  return `<div class="head"><div class="pic">${picture(i, 76)}</div><div><h2>${full(i)}</h2><p class="${i.bad ? "warn" : ""}">${i.what || "<span class=dim>No description</span>"}</p>${i.pic || i.kind === "Adapter" ? "" : `<button class="link">Add a picture</button>`}</div></div>
    <dl class="facts">${facts.map(([k, v]) => `<dt>${k}</dt><dd>${v}</dd>`).join("")}</dl>
    ${i.folders ? `<section><h2>${i.count || "On the card"}</h2><div class="folders">${i.folders.map(([a, b]) => `<span>${a}</span><span class="dim r">${b}</span>`).join("")}</div></section>` : ""}
    ${i.events ? `<section><h2>History</h2><ul class="events">${i.events.map(([d, t]) => `<li><span class="dim">${d}</span><span>${t}</span></li>`).join("")}</ul></section>`
      : i.kind === "Adapter" ? "" : `<section><h2>History</h2>${i.note ? `<ul class="events"><li><span class="dim">${i.note[0]}</span><span>${i.note[1]}</span></li></ul>` : `<p class="dim">${i.bad ? "Can't be checked: it doesn't mount." : i.checked ? `Last checked: ${i.checked}.` : "Not checked yet. Plug it in to record its ID and list its files."}</p>`}</section>`}`;
}

function table(selected) {
  const kinds = [["Hard drive", "Hard drives"], ["USB stick", "USB sticks"], ["SD", "SD cards"], ["microSD", "microSD cards"]];
  return `<div class="table"><div class="tr h"><span></span><span>Name</span><span>What's on it</span><span class="r">Size</span><span>Checked</span></div>` +
    kinds.map(([k, t]) => `<div class="tr g">${t}</div>` + LIB.items.filter((i) => i.kind === k).map((i) =>
      `<div class="tr ${selected === i.id ? "on" : ""}"><span class="thumb">${i.pic ? `<img class="${i.kind === "microSD" ? "land" : ""}" src="${src(i)}" alt="">` : shape(k)}</span><span>${i.name}</span><span class="${i.bad ? "warn" : i.what === "Empty" ? "dim" : ""}">${i.what || ""}</span><span class="r">${i.size || ""}</span><span class="dim">${i.checked || (i.size && !i.bad ? "Never" : "")}</span></div>`).join("")).join("") + `</div>`;
}

const outLine = () => { const o = LIB.items.filter((i) => i.out); return o.length ? `<p class="out dim">Not in the case: ${o.map((i) => `${full(i)} (${i.out})`).join(", ")}</p>` : ""; };

const SCREENS = {
  case: (layer, sel) => `<div class="window">${sidebar("case0")}<div class="main"><div class="toolbar"><h1>${LIB.caseName}</h1><div class="seg"><button aria-pressed="${layer === "cards"}">Cards</button><button aria-pressed="${layer !== "cards"}">Underneath</button></div><div class="search">Search</div></div>${caseView(layer, sel)}${outLine()}</div><aside class="details">${details(LIB.items.find((i) => i.id === sel))}</aside></div>`,
  drives: () => `<div class="window">${sidebar("drives")}<div class="main"><div class="toolbar"><h1>Drives</h1><div class="search">Search</div><button class="btn">Add drive</button></div>${table(LIB.main.id)}</div><aside class="details">${details({ ...LIB.items.find((i) => i.id === LIB.main.id), ...LIB.main })}</aside></div>`,
  fresh: () => `<div class="window two">${sidebar("plug2")}<div class="main"><div class="toolbar"><h1>Plugged in: ${LIB.fresh.title}</h1></div><div class="check fresh"><div><img src="${src(LIB.fresh)}" alt="" width="104"><button class="link">Change picture…</button></div><div>
    <h2>This drive isn't in your library yet</h2><p class="dim">The model came from the drive itself, and the picture is the one saved for that model.</p>
    <div class="form"><label>Name</label><span class="input focus"><i></i></span><span></span><span class="names">${LIB.names.slice(0, 4).map((n) => `<button class="link">${n}</button>`).join("")}<span class="dim">saved names</span></span><label>What's on it</label><span class="input dim">Optional</span><label>Kept in</label><span class="input pop">Desk drawer</span></div>
    <dl class="facts">${LIB.fresh.facts.map(([k, v]) => `<dt>${k}</dt><dd>${v}</dd>`).join("")}</dl>
    <div class="actions"><button class="btn go">Add drive</button><button class="btn">It's one I already have…</button></div>
    </div></div></div></div>`,
  check: () => `<div class="window two">${sidebar("plug1")}<div class="main"><div class="toolbar"><h1>Plugged in: 64 GB card</h1></div><div class="check"><div>${shape("microSD", 92)}</div><div>
    <h2>This looks like Extreme 64 GB, formatted since you last checked it</h2><p class="dim">Its volume ID is new, so Catalogr can't be sure. The card reader doesn't pass on a serial number.</p>
    <table class="why"><tr><th></th><th>Extreme 64 GB, 3 October</th><th>This card, now</th></tr>
    <tr><td class="dim">Exact size</td><td>63,864,569,856 bytes</td><td>63,864,569,856 bytes</td></tr>
    <tr><td class="dim">Volume ID</td><td class="mono">9C33-6BBD</td><td class="mono">6B28-DDED</td></tr>
    <tr><td class="dim">Format</td><td>FAT32, named PIBOOT</td><td>exFAT, named UNTITLED</td></tr>
    <tr><td class="dim">Files</td><td>1,204 files, 18.2 GB</td><td>Empty</td></tr></table>
    <p>Its history will say: formatted between 3 October and 21 December, FAT32 to exFAT. The list of the 1,204 files that were on it is kept.</p>
    <div class="actions"><button class="btn go">It's Extreme 64 GB</button><button class="btn">It's another drive…</button><button class="btn">Add as new</button></div>
    </div></div></div></div>`,
};
