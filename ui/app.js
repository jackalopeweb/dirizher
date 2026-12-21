"use strict";
for (const edge of ["n", "s", "w", "e", "nw", "ne", "sw", "se"]) {
  const grip = document.createElement("div");
  grip.className = "grip " + edge;
  grip.onmousedown = (e) => {
    if (e.button === 0) {
      e.preventDefault();
      window.ipc.postMessage("resize:" + edge);
    }
  };
  document.body.append(grip);
}
const caption = document.getElementById("caption");
caption.onmousedown = (e) => {
  if (e.button === 0 && !e.target.closest("button") && !e.target.closest("#caption"))
    window.ipc.postMessage(e.detail === 2 ? "win:max" : "win:drag");
};
caption.onclick = (e) => {
  const action = e.target.closest("[data-win]")?.dataset.win;
  if (action) window.ipc.postMessage("win:" + action);
};
const byId = (id) => document.getElementById(id);
const root = byId("root"),
  dialog = byId("dialog");
const esc = (s) =>
  String(s ?? "").replace(
    /[&<>"']/g,
    (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c],
  );
const send = (action, params = {}) => window.ipc.postMessage(JSON.stringify({ action, ...params }));
let state,
  filter = "all",
  previous = "",
  lastPage = "";
const glyphs = {
  settings:
    "M3 7h3m5 0h10M3 17h10m5 0h3M11 7a2.5 2.5 0 1 1-5 0 2.5 2.5 0 1 1 5 0M18 17a2.5 2.5 0 1 1-5 0 2.5 2.5 0 1 1 5 0",
  update: "M12 3v12m-5-5 5 5 5-5M4 16v3q0 2 2 2h12q2 0 2-2v-3",
  plus: "M12 5v14M5 12h14",
  close: "M6 6l12 12M18 6L6 18",
  arrow: "M4 12h16M14 6l6 6-6 6",
  check: "M5 12l5 5L20 6",
  help: "M22 12a10 10 0 1 1-20 0 10 10 0 0 1 20 0M9 9a3 3 0 0 1 6 0c0 2-3 2-3 5M12 17v.2",
  wifi: "M2 8q10-9 20 0M5.5 12q6.5-6 13 0M9 16q3-3 6 0M12 19h.1",
  grid: "M3 3h7v7H3zM14 3h7v7h-7zM3 14h7v7H3zM14 14h7v7h-7z",
  pc: "M5 4h14q2 0 2 2v9q0 2-2 2H5q-2 0-2-2V6q0-2 2-2M12 17v4M8 21h8",
  offline: "M4 4l16 16M2 8l2-1M8 5q8-2 14 3M5.5 12q2-2 3.5-2M14 10q3 .5 4.5 2M9 16q3-3 6 0M12 19h.1",
  unlock: "M7 10V7a5 5 0 0 1 10-1M5 10h14v11H5zM12 14v3",
  power: "M12 2v10M6 5a9 9 0 1 0 12 0",
  restart: "M20 5v6h-6M20 11a8 8 0 1 0-1 6",
  lock: "M7 10V7a5 5 0 1 1 10 0v3M5 10h14v11H5zM12 14v3",
  unlink:
    "M9 15l6-6M11 5l2-2a5.65 5.65 0 0 1 8 8l-2 2M13 19l-2 2a5.65 5.65 0 0 1-8-8l2-2M3 3l3 3M18 18l3 3",
  network: "M9 2h6v6H9zM3 16h6v6H3zM15 16h6v6h-6zM12 8v4M6 16v-4h12v4",
};
const icon = (name, size = 20) =>
  `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="${glyphs[name]}"/></svg>`;
const brand = `<svg viewBox="0 0 48 48" aria-hidden="true"><rect width="48" height="48" rx="15" fill="#22232a"/><path d="M12 29V19M20 35V13M28 31V17M36 28v-8" stroke="#dad8ff" stroke-width="4" stroke-linecap="round"/><circle cx="36" cy="12" r="4" fill="#ffe780"/></svg>`;
function illustration(connected = false) {
  return `<svg class="art" viewBox="0 0 320 189" aria-hidden="true">
    <g fill="none" stroke="#505171" stroke-width="1.6" stroke-dasharray="4 4"><path d="M43 56v36q0 9 10 9h43M276 115V77q0-9-9-9h-47"/></g>
    <g stroke="#22232a" stroke-width="2.6" stroke-linejoin="round" stroke-linecap="round">
      <g transform="rotate(-12 44 43)"><rect x="14" y="13" width="60" height="60" rx="20" fill="#fff"/><rect x="28" y="29" width="32" height="23" rx="5" fill="#ffe780"/><path d="M44 52v6M37 58h14"/></g>
      <g transform="rotate(12 275 135)"><rect x="246" y="105" width="60" height="60" rx="20" fill="#ffe780"/><rect x="260" y="121" width="32" height="23" rx="5" fill="#fff"/><path d="M276 144v6M269 150h14"/></g>
      <circle cx="43" cy="101" r="5" fill="#ff956e"/><circle cx="276" cy="68" r="5" fill="#fff"/>
      <path d="M147 139l-5 23h36l-5-23z" fill="#fff"/><rect x="124" y="162" width="72" height="9" rx="4.5" fill="#fff"/>
      <rect x="86" y="42" width="148" height="103" rx="18" fill="#1f2027"/>
      <rect x="95" y="50" width="130" height="77" rx="11" fill="${connected ? "#b8f1d3" : "#fff"}"/>
      <path d="M141 83v5M179 83v5" stroke-width="6"/><path d="M150 98q10 12 20 0" fill="none" stroke-width="3.5"/>
      <circle cx="160" cy="136" r="3" fill="#fff" stroke="none"/>
      <circle cx="226" cy="43" r="25" fill="${connected ? "#a1f2c8" : "#ffe780"}"/>
      <g class="wave" fill="none" stroke-width="3">${connected ? '<path d="M215 44l7 7 15-16"/>' : '<path d="M213 39q13-12 26 0M218 45q8-7 16 0M225 51h2"/>'}</g>
      <path d="M96 16v15M89 23h14M55 139v15M48 146h14" fill="none"/>
    </g></svg>`;
}
function short(id) {
  return `${id.slice(0, 4)} ${id.slice(4, 8)}`.toUpperCase();
}
function code(n) {
  return `${esc(n.slice(0, 3))} ${esc(n.slice(3))}`;
}
function clock(seconds) {
  return Math.floor(seconds / 60) + ":" + String(seconds % 60).padStart(2, "0");
}
function status(online) {
  return `<span class="status"><i class="dot ${online ? "on" : ""}"></i>${online ? "В сети" : "Не в сети"}</span>`;
}
function info(s) {
  return `<small>Этот компьютер</small><h3>${esc(s.name)}</h3>
      <p class="id">ID ${short(s.id)}</p><p>${s.addresses.map(esc).join("<br>") || "Нет подключения к сети"}</p>`;
}
function cardMarkup(p, s) {
  return `<article class="card ${p.online ? "online" : ""}">
      <div class="between"><span class="circle">${icon("pc", 23)}</span>${status(p.online)}${quick(p.id)}
      <button class="round" title="Удалить привязку" aria-label="Удалить привязку" data-forget="${p.id}">${icon("unlink", 16)}</button></div>
      <h3><button class="rename" title="Переименовать" data-rename="${p.id}">${esc(p.name)} <span>✎</span></button></h3><p>${p.online ? esc(p.ip) : "ID " + short(p.id)}</p>
      <small>${p.online ? (p.version ? "v" + esc(p.version) : "v0.1 · Обнови вручную") : s.updates.scheduled ? "Проверю версию при подключении" : ""}</small>
      ${p.transfer ? `<p class="transfer">${esc(p.transfer)}</p>` : ""}
      ${p.site ? `<button class="siteChip" data-tasks="${p.id}" data-view="sites">${esc(siteTitle(p.site))}</button>` : ""}${p.remaining?.length ? `<p class="pendingClose">Окно открыто · ${esc(p.remaining.join(", "))}</p>` : ""}
      <button class="task-open" data-tasks="${p.id}">Приложения ${p.tasks ? "· " + p.tasks.length : ""} ${icon("arrow", 16)}</button>${p.online && p.capable ? `<button class="focusBtn ${p.focus ? "active" : ""}" data-attention="${p.focus ? "off" : "on"}" data-peer="${p.id}">${icon("pc", 17)}${p.focus ? (p.showing ? "Снять заставку" : "Снять · отправлено") : p.showing ? "Снимаю…" : "Внимание на экран"}</button>` : ""}</article>`;
}
function listSwitch(id, sites = false, compact = false) {
  const saved = (sites ? state.sites : state.restrictions)[id] || [];
  const active = sites ? policyFor(id).denied : state.enforced[id] || [];
  const all = saved.length > 0 && saved.every((x) => active.includes(x));
  const label = sites ? "Сайты" : "Приложения";
  const pressed = all ? "true" : active.length ? "mixed" : "false";
  const title =
    (all ? "Разрешить" : "Заблокировать") +
    " всё из списка «" +
    label +
    "» · " +
    active.length +
    "/" +
    saved.length;
  return `<button data-list="${sites ? "sites" : "apps"}" data-scope="${id}" data-bulk="${all ? "off" : "on"}" aria-pressed="${pressed}" title="${title}" aria-label="${title}" ${saved.length ? "" : "disabled"}><svg aria-hidden="true" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path class="bow" d="M7 10V7a5 5 0 1 1 10 0v3"/><rect x="4" y="10" width="16" height="12" rx="3"/><path d="M12 15v2"/></svg>${compact ? "" : label}</button>`;
}
function quick(id) {
  return listSwitch(id, false, true);
}
function policyFor(id) {
  return structuredClone(
    state.policies[id] || {
      denied: [],
      programs: [],
      domains: [],
      only_apps: false,
      only_sites: false,
    },
  );
}
function linkHost(raw) {
  const value = raw.trim();
  const u = new URL(value.includes("://") ? value : "https://" + value);
  if (!["https:", "http:"].includes(u.protocol) || u.username || u.password) throw Error();
  const h = u.hostname.replace(/^www\./, "").replace(/\.$/, "");
  if (!h.includes(".") || /^[\d.]+$/.test(h)) throw Error();
  return ["games.yandex.ru", "games.yandex.com", "yandexgames.com"].includes(h) ||
    (["yandex.ru", "ya.ru", "yandex.com", "yandex.kz", "yandex.by"].includes(h) &&
      /^\/games(\/|$)/.test(u.pathname))
    ? "yandex.ru/games"
    : h;
}
function exceptions(policy, apps, sites) {
  return [
    ["programs", "only_apps", "Приложения", apps],
    ["domains", "only_sites", "Сайты", sites],
  ]
    .map(([key, mode, label, items]) => {
      const selected = policy[key];
      return (
        `<div class="taskline"><b>${label}</b><button data-mode="${mode}" class="${policy[mode] ? "marked" : ""}" ${!selected.length ? "disabled" : ""}>${policy[mode] ? "Отключить" : "Только выбранные"}</button></div>` +
        ([...new Set([...selected, ...items])]
          .map(
            (x) =>
              `<div class="taskline"><span>${esc(siteTitle(x))}</span><button data-field="${key}" data-item="${esc(x)}" aria-pressed="${selected.includes(x)}">${selected.includes(x) ? "✓ Выбрано" : "Выбрать"}</button></div>`,
          )
          .join("") || "<p>Список пуст</p>")
      );
    })
    .join("");
}
function seats(layout, items, edit = false) {
  const visible = new Map(items.map((p) => [p.id, p]));
  return `<div class="seats" style="--cols:${layout.cols};--rows:${layout.rows}">${layout.slots
    .map((id, i) => {
      const p = visible.get(id);
      if (p && !edit)
        return `<article class="seat occupied"><button data-desk="${id}"><b>${esc(p.name)}</b>${status(p.online)}</button><div class="quick">${p.online && p.capable ? `<button title="${p.focus ? "Снять заставку" : "Внимание на экран"}" class="${p.focus ? "dark" : ""}" data-peer="${id}" data-attention="${p.focus ? "off" : "on"}">${icon("pc", 17)}</button>` : ""}${quick(id)}</div></article>`;
      return `<button type="button" class="seat ${p ? "occupied" : ""}" ${edit ? `data-slot="${i}"` : p ? `data-desk="${id}"` : "disabled"}>${p ? `${icon("pc", 22)}<b>${esc(p.name)}</b>${edit ? "" : status(p.online)}` : edit ? i + 1 : ""}</button>`;
    })
    .join("")}</div>`;
}
function arrange() {
  let cols = state.layout?.cols || 4,
    rows = state.layout?.rows || Math.max(3, Math.ceil(Object.keys(state.trusted).length / cols));
  const items = Object.entries(state.trusted).map(([id, name]) => ({ id, name }));
  let slots = state.layout?.slots.slice() || items.map((x) => x.id);
  slots.length = cols * rows;
  slots = Array.from(slots, (x) => x || null);
  dialog.className = "arrange";
  dialog.innerHTML = `<div class="between"><h2>Расстановка ПК</h2><button class="round" data-dismiss>×</button></div><div class="row"><label>Столбцы <input id="cols" type="number" min="1" max="12" value="${cols}"></label><label>Ряды <input id="rows" type="number" min="1" max="12" value="${rows}"></label></div><small id="seatHint"></small><div id="seatMap"></div><div class="actions"><button id="resetMap">Обычный вид</button><button class="dark" id="saveMap">Сохранить</button></div>`;
  let source = null;
  const draw = () => {
    source = null;
    byId("seatMap").innerHTML = seats({ cols, rows, slots }, items, true);
  };
  function resize() {
    const c = byId("cols").valueAsNumber,
      r = byId("rows").valueAsNumber;
    const ok =
      Number.isInteger(c) &&
      Number.isInteger(r) &&
      c >= 1 &&
      r >= 1 &&
      c <= 12 &&
      r <= 12 &&
      c * r >= items.length;
    byId("saveMap").disabled = !ok;
    byId("seatHint").textContent = ok
      ? "Перетащи ПК или выбери два места"
      : "Выбери от 1 до 12 рядов и столбцов с местами для всех ПК";
    if (!ok) return;
    const next = Array(c * r).fill(null),
      extra = [];
    slots.forEach((v, i) => {
      if (!v) return;
      const x = i % cols,
        y = Math.floor(i / cols);
      if (x < c && y < r) next[y * c + x] = v;
      else extra.push(v);
    });
    for (const v of extra) next[next.indexOf(null)] = v;
    cols = c;
    rows = r;
    slots = next;
    draw();
  }
  const map = byId("seatMap");
  function move(to) {
    if (source === null) {
      if (slots[to]) {
        source = to;
        map.querySelector(`[data-slot="${to}"]`).classList.add("picked");
      }
      return;
    }
    [slots[source], slots[to]] = [slots[to], slots[source]];
    draw();
  }
  map.onclick = (e) => {
    const el = e.target.closest("[data-slot]");
    if (el) move(+el.dataset.slot);
  };
  map.onpointerdown = (e) => {
    const el = e.target.closest(".occupied");
    if (!el || e.button !== 0) return;
    const from = +el.dataset.slot;
    let drag = false;
    el.setPointerCapture(e.pointerId);
    el.onpointermove = (v) => {
      if (Math.hypot(v.clientX - e.clientX, v.clientY - e.clientY) > 5) drag = true;
      if (drag) {
        el.style.zIndex = 5;
        el.style.pointerEvents = "none";
        el.style.transform = `translate(${v.clientX - e.clientX}px,${v.clientY - e.clientY}px)`;
      }
    };
    el.onpointercancel = () => draw();
    el.onpointerup = (v) => {
      el.onpointermove = null;
      if (!drag) return;
      const to = document.elementFromPoint(v.clientX, v.clientY)?.closest("[data-slot]");
      if (to) {
        source = from;
        move(+to.dataset.slot);
      } else draw();
    };
  };
  byId("cols").oninput = byId("rows").oninput = resize;
  byId("saveMap").onclick = () => {
    send("layout", { cols, rows, slots });
    dialog.close();
  };
  byId("resetMap").onclick = () => {
    send("layout", { cols: 0, rows: 0, slots: [] });
    dialog.close();
  };
  resize();
  dialog.showModal();
}
function choosePower(restart) {
  const pcs = Object.values(state.peers).filter(
    (p) => p.online && state.trusted[p.id] && /^(?:0\.(?:[7-9]|\d{2,})\.|[1-9])/.test(p.version || ""),
  );
  const title = restart ? "Перезагрузить" : "Выключить";
  dialog.className = "power";
  dialog.innerHTML = `<h2>${title} ПК</h2>${pcs.length ? `<label><input id="whole" type="checkbox"> Весь класс в сети · ${pcs.length}</label><section>${pcs.map((p, i) => `<label><input type="checkbox" data-index="${i}"> ${esc(state.trusted[p.id])}</label>`).join("")}</section>` : "<p>Нет подключённых ПК с версией 0.7.0 или новее.</p>"}<div class="actions"><button data-dismiss>Отмена</button><button id="nextPower" class="dark" disabled>Далее</button></div>`;
  dialog.showModal();
  if (!pcs.length) return;
  const checks = [...dialog.querySelectorAll("[data-index]")];
  dialog.onchange = (e) => {
    if (!byId("whole")) return;
    if (e.target === byId("whole")) checks.forEach((c) => (c.checked = e.target.checked));
    byId("whole").checked = checks.every((c) => c.checked);
    byId("nextPower").disabled = !checks.some((c) => c.checked);
  };
  byId("nextPower").onclick = () => {
    const chosen = checks.filter((c) => c.checked).map((c) => pcs[c.dataset.index]);
    const targets = Object.fromEntries(chosen.map((p) => [p.id, p.session]));
    dialog.innerHTML = `<h2>${title} ПК · ${chosen.length}?</h2><p>${chosen.map((p) => esc(state.trusted[p.id])).join(", ")}</p><p>У учеников будет 30 секунд на отмену.</p><div class="actions"><button data-dismiss autofocus>Отмена</button><button id="confirmPower" class="danger">${title}</button></div>`;
    byId("confirmPower").onclick = () => {
      send("power", { targets, restart });
      dialog.close();
    };
  };
}
window.powerWarning = (restart) => {
  window.clearPrivateFields();
  clearTimeout(lockTimer);
  delete dialog.dataset.pc;
  dialog.className = "power";
  dialog.innerHTML = `<h2>${restart ? "Перезагрузка" : "Выключение"} через <span id="secondsLeft">30</span> с</h2><p>Педагог отправил команду. Сохрани свою работу.</p><button class="dark" id="cancelPower">Отменить</button>`;
  if (!dialog.open) dialog.showModal();
  const cancel = () => window.ipc.postMessage("power:cancel");
  byId("cancelPower").onclick = cancel;
  dialog.oncancel = (e) => {
    e.preventDefault();
    cancel();
  };
  requestAnimationFrame(() => {
    if (dialog.open && byId("secondsLeft")) window.ipc.postMessage("power:shown");
  });
};
window.powerTime = (n) => {
  if (byId("secondsLeft")) byId("secondsLeft").textContent = n;
};
window.powerDone = () => {
  dialog.oncancel = null;
  dialog.close();
};
function teacher(s) {
  const peers = Object.values(s.peers);
  const known = Object.entries(s.trusted).map(([id, name]) => ({ id, ...s.peers[id], name }));
  const pending = peers.filter((p) => p.code && s.seconds);
  const count = known.filter((p) => p.online).length;
  const items = known.filter((p) => filter === "all" || (filter === "on" ? p.online : !p.online));
  const ready = known.filter((p) => p.online && p.capable);
  const active = ready.filter((p) => p.focus);
  const controls = ready.length
    ? `<div class="attentionControls">${active.length !== ready.length ? '<button data-attention="on">Внимание на экран</button>' : ""}${active.length ? '<button class="dark" data-attention="off">Снять у всех</button>' : ""}</div>`
    : "";
  const filters = [
    ["all", "grid", "Все ПК", known.length],
    ["on", "wifi", "В сети", count],
    ["off", "offline", "Не в сети", known.length - count],
  ];
  const side = `<aside class="side">
    <div class="count"><h3>В сети</h3><span class="circle">${icon("wifi", 23)}</span><div class="number">${count}<span> / ${known.length}</span></div></div>
    <nav class="filters">${filters.map(([id, g, label, n]) => `<button data-filter="${id}" class="${filter === id ? "current" : ""}" aria-pressed="${filter === id}">${icon(g, 18)}${label}<b>${n}</b></button>`).join("")}</nav>
    <div class="details">${info(s)}</div></aside>`;
  const timer = s.seconds
    ? `<div class="ticker"><div><b>Приём заявок · <span id="time">${clock(s.seconds)}</span></b><small>На ПК ученика выбери ID ${short(s.id)}</small></div><button data-action="close">Завершить</button></div>`
    : "";
  const requests = pending.length
    ? `<div class="requests">${pending
        .map(
          (p) => `<article class="request">
    <div><h3>${esc(p.name)}</h3><p>Сверь код на обоих ПК</p></div><b class="code">${code(p.code)}</b>
    <div class="actions"><button data-reject="${p.id}" data-session="${p.session}" class="round" aria-label="Отклонить">${icon("close")}</button><button class="dark" data-approve="${p.id}" data-session="${p.session}">${icon("check")}Совпадает</button></div>
    </article>`,
        )
        .join("")}</div>`
    : "";
  let content = "";
  if (s.layout) content = seats(s.layout, items);
  else if (items.length) {
    content = `<div class="cards">${items.map((p) => cardMarkup(p, s)).join("")}</div>`;
  } else if (!pending.length) {
    if (known.length)
      content = `<div class="center">${illustration()}<h2>${filter === "on" ? "Никто не в сети" : "Все компьютеры в сети"}</h2><button data-filter="all">Показать все ПК</button></div>`;
    else
      content = `<div class="center">${illustration()}<h2>${s.seconds ? "Жду подключения" : "Подключи первый компьютер"}</h2>
      <p>${s.seconds ? "Запусти «Ученик» на втором ПК и выбери этот компьютер из списка." : "Оба компьютера должны быть в одной локальной сети."}</p>
      ${s.seconds ? "<button data-help>Как подключиться</button>" : `<button class="dark" data-action="open">${icon("plus")}Добавить ПК</button>`}</div>`;
  }
  return `<div class="top">${side}<section class="board"><div class="between"><h1 class="title"><b>Мой</b> класс</h1>
    ${!s.seconds && known.length ? `<button class="dark" data-action="open">${icon("plus")}Добавить ПК</button>` : `<span class="status">${icon("network", 17)}Локальная сеть</span>`}</div><div class="lessonBar">${controls || "<button disabled>Внимание на экран</button>"}${listSwitch("class")}${listSwitch("class", true)}<button data-tasks="class">Приложения</button><button data-arrange>${icon("grid", 16)} Сетка</button><div class="powerPair"><button data-power="off" title="Выключить ПК" aria-label="Выключить ПК">${icon("power", 18)}</button><button data-power="restart" title="Перезагрузить ПК" aria-label="Перезагрузить ПК">${icon("restart", 18)}</button></div></div>${timer}${requests}${content}</section></div>`;
}
function student(s) {
  const id = s.selected;
  const peer = s.peers[id];
  const known = id && s.trusted[id];
  const online = !!peer?.online;
  const offers = Object.values(s.peers);
  let title = "",
    body = "";
  if (online) {
    title = "Подключено";
    body = `<p>Педагог · ${esc(peer.name)}<br>${esc(peer.ip)}</p><span class="status">${icon("lock", 15)}Связь зашифрована</span><small>Педагогу видны имена программ и сайт активной вкладки</small>${s.lesson.apps.length ? `<small>Ограничения · ${esc(s.lesson.apps.join(", "))}</small>` : ""}`;
  } else if (peer?.code) {
    title = "Проверь код";
    body = `<div class="code">${code(peer.code)}</div><p>Если цифры совпадают, подтверди подключение на компьютере педагога.</p>`;
  } else if (id) {
    title = known ? "Восстанавливаю связь" : "Подключаюсь";
    body = `<p>${esc(known || peer?.name)} · ID ${short(id)}</p><p>Повторю поиск автоматически.</p>`;
  } else if (offers.length) {
    title = "Выбери педагога";
    body = `<p>Сверь ID с окном «Мой класс».</p><div class="offers">${offers.map((p) => `<div class="offer"><span class="circle">${icon("pc")}</span><div class="who"><h3>${esc(p.name)}</h3><span class="id">ID ${short(p.id)}</span></div><button class="dark" data-select="${p.id}">Подключиться</button></div>`).join("")}</div>`;
  } else {
    title = "Ищу педагога";
    body = "<p>В окне педагога нажми «Добавить ПК». Компьютер появится здесь автоматически.</p>";
  }
  return `<section class="board"><div class="between"><h1 class="title"><b>Мой</b> ПК</h1>${status(online)}</div>
    <div class="center">${illustration(online)}<h2>${title}</h2>${body}
    ${id && !known ? '<button data-action="cancel">Отменить</button>' : ""}
    ${known ? '<button data-hide class="dark">Свернуть в трей</button>' : ""}</div>
    <div class="foot"><small>${esc(s.name)} · ID ${short(s.id)}</small>
      <div class="actions">${!online && !peer?.code ? "<button data-manual>Ввести IP</button>" : ""}</div></div></section>`;
}
function updatePanel(s) {
  const u = s.updates;
  const disabled = u.busy ? "disabled" : "";
  const online = Object.values(s.peers).filter((p) => p.online);
  const legacy = online.filter((p) => !p.version).length;
  const ready = online.filter((p) => p.version === u.scheduled).length;
  const panel = `<div class="between"><h2>Обновления</h2><button class="round" data-dismiss aria-label="Закрыть">${icon("close")}</button></div>
    <section class="update-box"><div class="between"><h3>Педагог</h3><b>v${esc(s.version)}</b></div>
      <p role="status">${esc(u.info)}</p>
      <div class="row"><button data-job="check" ${disabled}>Проверить обновления</button>
      ${u.can_install ? `<button class="dark" data-job="teacher" ${disabled}>Обновить до ${esc(u.available)}</button>` : ""}</div></section>
    <section class="update-box class-box"><div class="between"><h3>Ученики</h3><span class="status">В сети · ${online.length}</span></div>
      ${u.scheduled ? `<p>Раздаётся v${esc(u.scheduled)}. Эту версию используют ${ready} из ${online.length} ПК в сети.</p>` : ""}
      <p>Программа ученика перезапустится после установки. Отсутствующие ПК получат пакет при подключении.</p>
      ${legacy ? `<p>На ${legacy} ПК стоит v0.1.0. Их нужно обновить вручную.</p>` : ""}
      <div class="row"><button data-job="class" class="dark" ${u.available ? disabled : "disabled"}>Обновить класс${u.available ? " · " + esc(u.available) : ""}</button>
      ${u.scheduled ? `<button data-job="stop" ${disabled}>Остановить раздачу</button>` : ""}</div></section>`;
  if (dialog.innerHTML !== panel) dialog.innerHTML = panel;
}
let welcomeShown = false;
const pinField = (name, label, required = true) =>
  `<label class="pinfield">${label}<input type="password" name="${name}" maxlength="10" inputmode="numeric" pattern="[0-9]{6,10}" ${required ? "required" : ""} autocomplete="off" title="От 6 до 10 цифр" placeholder="6–10 цифр"></label>`;
const credit =
  '<small class="credit">вайбкодер — <a href="https://jackalope-design.ru/">jackalope design</a></small>';
document.addEventListener("click", (e) => {
  if (e.target.closest(".credit a")) {
    e.preventDefault();
    window.ipc.postMessage("credit");
  }
});
let lockTimer;
window.lockSettings = () => {
  clearTimeout(lockTimer);
  window.ipc.postMessage("lock");
  if (dialog.classList.contains("preferences")) {
    window.clearPrivateFields();
    dialog.close();
  }
};
function preferences(mode = "unlock") {
  const teacher = state.role === "teacher",
    first =
      !state.protected && (teacher || state.startup === null || Object.keys(state.trusted).length > 0);
  if ((teacher || (!first && !state.protected)) && mode === "unlock") mode = "save";
  if (first) mode = teacher || state.startup === null ? "save" : "waiting";
  const settings = mode === "save",
    auth = mode === "unlock",
    waiting = mode === "waiting";
  const label = {
    save: "Сохранить",
    unlock: "Открыть",
    disconnect: "Отключиться",
    exit: "Выйти",
    waiting: "Понятно",
  }[mode];
  let content = "";
  if (settings) {
    content = `${first ? `<h2>${teacher ? "PIN педагога" : "Ученик"}</h2>` : tiles(state.role)}
${!teacher ? '<p class="hint">Педагог видит имена программ и сайт активной вкладки. Крестик сворачивает окно в трей.</p>' : ""}
<label class="startup"><input name="startup" type="checkbox" ${state.startup !== false ? "checked" : ""}><span>Запускать при входе в Windows<small>${teacher ? "Открывать окно педагога" : "Показывать только значок в трее"}</small></span></label>
${teacher && !first ? `<button type="button" class="settingsUpdates" data-updates>${icon("update", 18)} Обновления <small>v${esc(state.version)}</small></button>` : ""}
${teacher && !first ? pinField("current", "Текущий PIN", false) : ""}
${teacher ? pinField("new_pin", first ? "Задай PIN" : "Новый PIN · если хочешь сменить", first) + pinField("repeat", "Повтори PIN", first) : ""}
${!teacher && !first ? `<div class="manage">${state.trusted[state.selected] ? '<button type="button" data-disconnect>Отключиться</button>' : ""}<button type="button" data-exit>Выйти из программы</button></div>` : ""}`;
  } else if (auth)
    content = `<div class="gate">${icon("lock", 26)}<h2>Настройки</h2></div>${pinField("current", "PIN педагога")}`;
  else if (waiting)
    content =
      "<p>Этот ПК привязан, но ещё не получил PIN. Укажи IP педагога в главном окне или удали привязку на ПК педагога и подключись снова.</p>";
  else content = mode === "exit" ? "<h2>Выйти из программы?</h2>" : "<h2>Удалить привязку?</h2>";
  dialog.className = "preferences";
  dialog.innerHTML = `<form data-mode="${mode}" autocomplete="off">${content}<p id="prefError" role="alert"></p>
<div class="actions">${!waiting && !(settings && first) ? '<button type="button" class="light" data-dismiss>Отмена</button>' : ""}
<button type="${waiting ? "button" : "submit"}" ${waiting ? "data-dismiss" : ""} class="${settings || auth || waiting ? "dark" : "danger"}">${label}</button></div></form>`;
  if (!dialog.open) dialog.showModal();
  if (settings && !first) {
    const form = dialog.querySelector("form");
    pick(form.querySelector("[aria-pressed=true]"));
    if (teacher)
      form.elements.new_pin.oninput = () => {
        form.elements.current.closest("label").hidden = !form.elements.new_pin.value;
        form.elements.current.disabled = !form.elements.new_pin.value;
        form.elements.current.required = !!form.elements.new_pin.value;
      };
  }
  dialog.querySelector("input[type=password]:enabled")?.focus();
}
function submitPreferences(form) {
  const operation = form.dataset.mode;
  const fields = form.elements;
  const data = { operation };
  if (operation === "unlock") data.current = fields.current.value;
  if (operation === "save") {
    data.startup = fields.startup.checked;
    data.current = fields.current?.value || "";
    if (form.dataset.role && form.dataset.role !== state.role) {
      form.querySelector("[type=submit]").disabled = true;
      return requestRole(form.dataset.role, data.startup, data.current);
    }
    data.new_pin = fields.new_pin?.value || "";
    if (data.new_pin !== (fields.repeat?.value || "")) {
      byId("prefError").textContent = "Коды не совпадают";
      return;
    }
  }
  if (operation === "disconnect") data.id = state.selected;
  if (window.ipc) {
    form.querySelector("button[type=submit]").disabled = true;
    window.ipc.postMessage("prefs:" + JSON.stringify(data));
  }
}
window.clearPrivateFields = () =>
  dialog.querySelectorAll("input[type=password]").forEach((x) => (x.value = ""));
window.preferenceResult = (error) => {
  const field = byId("prefError");
  if (!field) return;
  if (!error) {
    if (dialog.open && dialog.querySelector("[data-mode=unlock]")) {
      window.clearPrivateFields();
      clearTimeout(lockTimer);
      lockTimer = setTimeout(window.lockSettings, 89000);
      return preferences("save");
    }
    dialog.close();
    window.clearPrivateFields();
    return;
  }
  field.textContent = error;
  dialog.querySelector("button[type=submit]").disabled = false;
  const current = dialog.querySelector("input[name=current]");
  if (current) {
    current.value = "";
    current.focus();
  }
};
window.menuAction = () => {
  if (!dialog.open) preferences();
};
dialog.addEventListener("close", () => {
  window.clearPrivateFields();
  clearTimeout(lockTimer);
  window.ipc.postMessage("lock");
  dialog.className = "";
  dialog.onchange = null;
});
dialog.addEventListener("cancel", (e) => {
  if (!state.protected && state.startup === null && dialog.querySelector("[data-mode=save]"))
    e.preventDefault();
});
const recent = new Map();
function updateRecent(old, s) {
  for (const [id, p] of Object.entries(s.peers)) {
    const prev = old?.peers[id]?.tasks;
    if (!p.tasks || !prev) continue;
    for (const exe of p.tasks) if (!prev.includes(exe)) recent.set(id + exe, Date.now() + 20000);
  }
  for (const [k, v] of recent) if (v < Date.now()) recent.delete(k);
}
function siteTitle(site) {
  return site === "yandex.ru/games" ? "Яндекс Игры" : site;
}
function listTasks() {
  const id = dialog.dataset.pc;
  if (!id || !dialog.open) return;
  const group = id === "class";
  const peers = Object.values(state.peers).filter((p) => p.online && (group || p.id === id));
  const peers6 = peers.filter(
    (p) => p.version && Number(p.version.split(".")[0]) * 1000 + Number(p.version.split(".")[1]) >= 6,
  );
  const active = [...new Set(peers.flatMap((p) => p.tasks || []))];
  const sites = [...new Set(peers.map((p) => p.site).filter(Boolean))];
  const tab = dialog.dataset.tab,
    blocked = tab === "saved",
    web = tab === "sites";
  const saved = state.restrictions[id] || [],
    enabled = state.enforced[id] || [],
    bookmarks = state.sites[id] || [];
  const policy = policyFor(id),
    ex = tab === "exceptions";
  byId("linkRow").hidden = !(web || ex);
  byId("linkRow").querySelector("button").textContent = ex ? "В исключения" : "Заблокировать";
  byId("taskSearch").hidden = ex;
  byId("bulk").hidden = !blocked;
  byId("bulkOn").disabled = !saved.length || enabled.length === saved.length;
  byId("bulkOff").disabled = !enabled.length;
  const input = byId("taskSearch");
  input.placeholder = web ? "Поиск по сайтам" : "Поиск по EXE";
  const query = input.value.toLowerCase();
  const entries = (web ? [...new Set([...sites, ...bookmarks])] : blocked ? saved : active).filter(
    (x) => x.includes(query) || (web && siteTitle(x).toLowerCase().includes(query)),
  );
  const fresh = (x) => peers.some((p) => recent.get(p.id + x) > Date.now());
  if (!blocked && !web) entries.sort((a, b) => Number(fresh(b)) - Number(fresh(a)));
  for (const [key, title, n] of [
    ["exceptions", "Исключения", null],
    ["running", "Процессы", active.length],
    ["saved", "Приложения", saved.length],
    ["sites", "Сайты", bookmarks.length],
  ]) {
    byId(key).textContent = n === null ? title : title + " · " + n;
    byId(key).classList.toggle("dark", tab === key);
  }
  byId("taskNote").textContent =
    state.notice ||
    (web
      ? "Заглушка на активной вкладке · Домен и поддомены · С версии 0.8.0"
      : peers6.length < peers.length
        ? "Для применения обнови учеников до 0.6.0"
        : group
          ? "Запрет закроет окна программы у всего класса при подключении."
          : "Запрет закроет окна программы на этом ПК при подключении.");
  if (blocked)
    byId("taskNote").textContent =
      state.notice ||
      "Включено " +
        enabled.length +
        " из " +
        saved.length +
        (group ? " · Для всех подключённых ПК" : " · Общие запреты остаются");
  if (ex)
    byId("taskNote").textContent =
      state.notice ||
      "Другие окна свернутся, сайты закроет заглушка. Запреты имеют приоритет. Нужна версия 0.8.0.";
  const markup = ex
    ? exceptions(policy, [...saved, ...active], [...bookmarks, ...sites])
    : entries
        .map((x) => {
          if (web)
            return `<div class="taskline"><span>${esc(siteTitle(x))} ${sites.includes(x) ? "<em>Открыт</em>" : ""}</span><button data-field="denied" data-item="${esc(x)}" class="${policy.denied.includes(x) ? "marked" : ""}">${policy.denied.includes(x) ? "Разрешить" : "Заблокировать"}</button>${bookmarks.includes(x) ? `<button title="Удалить" data-site="${esc(x)}">×</button>` : ""}</div>`;
          if (/^(chrome|msedge|browser|firefox|opera|brave|vivaldi)\.exe$/.test(x))
            return `<div class="taskline"><span>${esc(x)}</span><button data-tab="sites">Сайты</button></div>`;
          const listed = saved.includes(x),
            inClass = !group && state.enforced.class?.includes(x);
          const pending = peers.some((p) => p.remaining?.includes(x));
          const badge = pending
            ? "Окно открыто"
            : inClass
              ? "Для класса"
              : listed && !enabled.includes(x)
                ? "Сохранено"
                : !blocked && fresh(x)
                  ? "Новая"
                  : "";
          const on = enabled.includes(x);
          const toggle = listed
            ? `<button data-toggle="${esc(x)}" class="${on ? "marked" : ""}">${on ? "Разблокировать" : "Заблокировать"}</button>`
            : `<button data-remember="${esc(x)}">В список</button><button data-exe="${esc(x)}">Запретить</button>`;
          return `<div class="taskline"><span>${esc(x)} ${badge ? `<em>${badge}</em>` : ""}</span><div class="taskActions">${toggle}${blocked ? `<button data-exe="${esc(x)}" title="Удалить из списка" aria-label="Удалить из списка">×</button>` : ""}</div></div>`;
        })
        .join("") ||
      `<p>${web ? "Нет распознанных сайтов" : blocked ? "Список пуст" : peers.length ? "Нет подходящих задач" : "Нет связи"}</p>`;
  if (byId("taskList").innerHTML !== markup) byId("taskList").innerHTML = markup;
}
function showTasks(id, tab = "saved") {
  dialog.className = "tasks";
  dialog.dataset.pc = id;
  dialog.dataset.tab = tab;
  dialog.innerHTML = `<div class="between"><h2>${id === "class" ? "Весь класс" : esc(state.trusted[id])}</h2><button class="round" data-dismiss>${icon("close")}</button></div>
 <div class="row tabs"><button id="saved" data-tab="saved"></button><button id="sites" data-tab="sites"></button><button id="running" data-tab="running"></button><button id="exceptions" data-tab="exceptions"></button></div>
<div class="row" id="linkRow" hidden><input id="linkInput" placeholder="Ссылка или домен"><button data-link>Заблокировать</button></div>
 <input id="taskSearch" placeholder="Поиск по EXE" autocomplete="off">
 <div id="bulk" hidden><button id="bulkOn" data-bulk="on">Заблокировать всё</button><button id="bulkOff" data-bulk="off">Разблокировать всё</button></div>
 <small id="taskNote"></small><section id="taskList"></section>`;
  dialog.showModal();
  byId("taskSearch").oninput = listTasks;
  listTasks();
}
dialog.addEventListener("close", () => {
  delete dialog.dataset.pc;
});
function blockKey(el) {
  return el.classList[0] + (el.closest(".card")?.querySelector(".task-open")?.dataset.tasks || "");
}
function expandBlocks(sizes) {
  const changes = [];
  for (const el of root.querySelectorAll(
    ".lessonBar,.ticker,.requests,.alert,.siteChip,.pendingClose,.card",
  )) {
    const before = sizes.get(blockKey(el)) || 0,
      after = el.getBoundingClientRect().height;
    if (Math.abs(before - after) < 2 || !after || (el.matches(".card") && before)) continue;
    changes.push([el, before, after]);
  }
  for (const [el, before, after] of changes) {
    el.animate(
      [
        {
          height: before + "px",
          opacity: before ? 1 : 0,
          overflow: "clip",
          minHeight: "0",
          ...(!before ? { paddingBlock: "0px", marginBlock: "0px" } : {}),
        },
        { height: after + "px", opacity: 1, overflow: "clip", minHeight: "0" },
      ],
      { duration: 380, easing: "cubic-bezier(.22,.75,.22,1)" },
    );
  }
}
function renderPage(s, force = false) {
  updateRecent(state, s);

  state = s;
  if (dialog.dataset.pc) listTasks();
  const page = JSON.stringify({ ...s, seconds: !!s.seconds });
  if (!force && page === lastPage) {
    if (byId("time")) byId("time").textContent = clock(s.seconds);
    return;
  }
  lastPage = page;
  const isTeacher = s.role === "teacher";
  if (dialog.open && dialog.classList.contains("updates")) updatePanel(s);
  root.className = s.role;
  const markup = `<header><div class="brand">${brand}Дирижёр<span class="badge">${isTeacher ? "Педагог" : "Ученик"}</span></div>
    <div class="row">
    ${isTeacher && s.updates.can_install ? `<button class="update-button available" data-updates aria-label="Обновления">${icon("update", 18)}<span>Доступна ${esc(s.updates.available)}</span></button>` : ""}
    <button class="round" data-settings title="Настройки" aria-label="Настройки">${icon("settings", 22)}</button>
    <button class="round" data-help title="Помощь" aria-label="Помощь">${icon("help", 22)}</button></div></header>
    ${[s.error, s.notice, !isTeacher && s.updates.info]
      .filter(Boolean)
      .map((e) => `<div role="alert" class="alert">${esc(e)}</div>`)
      .join("")}
    ${isTeacher ? teacher(s) : student(s)}`;
  if (previous !== markup) {
    const scroll = root.querySelector(".cards")?.scrollTop || 0;
    const sizes = new Map();
    if (!pending && !reduced())
      for (const el of root.querySelectorAll(
        ".lessonBar,.ticker,.requests,.alert,.siteChip,.pendingClose,.card",
      )) {
        if (el.classList.contains("closing")) continue;
        const key = blockKey(el);
        sizes.set(key, el.getBoundingClientRect().height);
      }
    const outgoing =
      sizes.has("ticker") && !s.seconds ? [...root.querySelectorAll(".ticker,.requests")] : [];
    const locks = new Map(
      [...root.querySelectorAll(".lessonBar [data-list]")].map((b) => [
        b.dataset.list,
        b.getAttribute("aria-pressed"),
      ]),
    );
    root.innerHTML = markup;
    if (!reduced())
      for (const b of root.querySelectorAll(".lessonBar [data-list]")) {
        const from = locks.get(b.dataset.list),
          to = b.getAttribute("aria-pressed");
        if (from && from !== to)
          b.querySelector(".bow").animate(
            [
              { transform: from === "false" ? "rotate(-30deg)" : "rotate(0)" },
              { transform: "translateY(-2px) rotate(-12deg)" },
              { transform: to === "false" ? "rotate(-30deg)" : "rotate(0)" },
            ],
            { duration: 320, easing: "ease-out" },
          );
      }
    if (outgoing.length) {
      const anchor = root.querySelector(".lessonBar");
      const gap = parseFloat(getComputedStyle(anchor.parentElement).rowGap);
      anchor.after(...outgoing);
      for (const block of outgoing) {
        block.inert = true;

        block.className = block.querySelector("#time") ? "ticker closing" : "requests closing";
        block.querySelector("#time")?.removeAttribute("id");
        block.querySelectorAll("button").forEach((b) => (b.disabled = true));
        const h = block.getBoundingClientRect().height;
        block.animate(
          [
            { height: h + "px", opacity: 1, overflow: "clip" },
            {
              height: "0px",
              paddingBlock: "0px",
              marginBottom: -gap + "px",
              opacity: 0,
              overflow: "clip",
            },
          ],
          { duration: 340, easing: "cubic-bezier(.42,0,.2,1)", fill: "forwards" },
        ).onfinish = () => block.remove();
      }
    }
    if (sizes.size) expandBlocks(sizes);
    if (scroll && root.querySelector(".cards")) root.querySelector(".cards").scrollTop = scroll;
    root.querySelector("header").onmousedown = caption.onmousedown;
    root.querySelector("header").append(caption);
    previous = markup;
  }
  if ((s.startup === null || (isTeacher && !s.protected)) && !pending && !welcomeShown) {
    welcomeShown = true;
    preferences();
  }
}
function modal(title, content, button = "", extra = "") {
  dialog.classList.remove("updates");
  dialog.innerHTML = `<form method="dialog"><h2>${title}</h2>${content}<div class="actions"><button value="close" type="button" class="light" data-dismiss>${button ? "Отмена" : "Понятно"}</button>${button ? `<button type="submit" ${extra}>${button}</button>` : ""}</div></form>`;
  dialog.showModal();
}
document.addEventListener("click", (event) => {
  const b = event.target.closest("button");
  if (!b) return;
  if (pending) return;
  const d = b.dataset;
  if ("arrange" in d) return arrange();
  if (d.power) return choosePower(d.power === "restart");
  if (d.desk) {
    const id = d.desk;
    dialog.className = "desk";
    dialog.innerHTML =
      '<button data-dismiss class="round">×</button>' +
      cardMarkup({ id, ...state.peers[id], name: state.trusted[id] }, state);
    dialog.showModal();
    return;
  }
  if (dialog.classList.contains("desk") && !("dismiss" in d)) {
    dialog.className = "";
    if (d.attention) dialog.close();
  }
  if (d.role) return pick(b);
  if (d.attention) send("attention", { on: d.attention === "on", id: d.peer || null });
  if (d.tasks) showTasks(d.tasks, d.view);
  if ("link" in d || d.mode || d.field) {
    const id = dialog.dataset.pc,
      policy = policyFor(id);
    if (d.mode) policy[d.mode] = !policy[d.mode];
    else {
      const key = d.field || (dialog.dataset.tab === "sites" ? "denied" : "domains");
      let x = d.item;
      if (!x) {
        const input = byId("linkInput");
        try {
          x = linkHost(input.value);
        } catch {
          input.setCustomValidity("Проверь ссылку");
          input.reportValidity();
          input.oninput = () => input.setCustomValidity("");
          return;
        }
        input.value = "";
      }
      if (policy[key].includes(x)) {
        if (d.item) policy[key] = policy[key].filter((y) => y !== x);
      } else policy[key].push(x);
      if (!policy.programs.length) policy.only_apps = false;
      if (!policy.domains.length) policy.only_sites = false;
    }
    return send("policy", { id, policy });
  }
  if (d.site) {
    const id = dialog.dataset.pc;
    send("site", { id, host: d.site, add: !state.sites[id]?.includes(d.site) });
  }
  if (d.tab) {
    byId("taskSearch").value = "";
    dialog.dataset.tab = d.tab;
    listTasks();
    enter(byId("taskList"));
  }
  if (d.remember) send("remember", { id: dialog.dataset.pc, exe: d.remember });
  if (d.list === "sites") {
    const id = d.scope,
      policy = policyFor(id);
    policy.denied = d.bulk === "on" ? state.sites[id] : [];
    return send("policy", { id, policy });
  }
  if (d.toggle || d.bulk) {
    const id = d.scope || dialog.dataset.pc;
    send("toggle", {
      id,
      exe: d.toggle || null,
      on: d.bulk ? d.bulk === "on" : !state.enforced[id]?.includes(d.toggle),
    });
  }
  if (d.exe) {
    const id = dialog.dataset.pc;
    send("restrict", { id, exe: d.exe, add: !(state.restrictions[id] || []).includes(d.exe) });
  }
  if ("settings" in d) preferences();
  if ("disconnect" in d) preferences("disconnect");
  if ("exit" in d) preferences("exit");
  if ("hide" in d) window.ipc.postMessage("tray:hide");
  if ("updates" in d) {
    dialog.className = "updates";
    updatePanel(state);
    dialog.showModal();
  }
  if (d.job) window.ipc.postMessage("updates:" + d.job);
  if ("dismiss" in d) dialog.close();
  if (d.action) send(d.action);
  if (d.filter) {
    const origin = root.querySelector(".filters .current").getBoundingClientRect();
    const positions = new Map(
      [...root.querySelectorAll(".rename")].map((el) => [
        el.dataset.rename,
        el.getBoundingClientRect(),
      ]),
    );
    filter = d.filter;
    renderPage(state, true);
    const tab = root.querySelector(".filters .current"),
      dest = tab.getBoundingClientRect();
    tab.style.setProperty("--dx", origin.x + origin.width / 2 - dest.x - dest.width / 2 + "px");
    tab.style.setProperty("--dy", origin.y - dest.y + "px");
    tab.style.setProperty("--sx", origin.width / dest.width);
    enter(root.querySelector(".center"));
    if (!reduced())
      for (const el of root.querySelectorAll(".rename")) {
        const old = positions.get(el.dataset.rename),
          now = el.getBoundingClientRect();
        if (old)
          el.closest(".card").animate(
            [{ transform: `translate(${old.x - now.x}px,${old.y - now.y}px)` }, { transform: "none" }],
            { duration: 420, easing: "cubic-bezier(.2,.8,.2,1)" },
          );
        else enter(el.closest(".card"));
      }
  }
  if (d.select) send("select", { id: d.select });
  if (d.approve || d.reject)
    send("decide", { id: d.approve || d.reject, session: Number(d.session), accept: !!d.approve });
  if (d.rename) {
    modal(
      "Имя компьютера",
      `<input name="alias" autofocus required maxlength="32" value="${esc(state.trusted[d.rename])}">`,
      "Сохранить",
      `class="dark" data-alias="${d.rename}"`,
    );
    dialog.querySelector("input").select();
  }
  if (d.forget) {
    const who = esc(state.trusted[d.forget]);
    modal(
      "Удалить привязку?",
      `<p>Для нового подключения к «${who}» потребуется снова сверить код.</p>`,
      "Отключить",
      `data-confirm="${d.forget}" class="danger"`,
    );
  }
  if ("manual" in d) {
    modal(
      "Адрес педагога",
      `<p>Введи локальный IPv4 с компьютера педагога. Для автоматического поиска оставь поле пустым.</p><input name="ip" aria-label="IPv4" value="${esc(state.manual || "")}" autocomplete="off" placeholder="192.168.1.10" autofocus maxlength="15">`,
      "Найти",
      'class="dark"',
    );
  }
  if ("help" in d) {
    modal(
      "Как подключить ПК",
      `<p>1. На компьютере педагога нажми «Добавить ПК».</p><p>2. В окне ученика выбери педагога по ID. Если поиск не сработал, нажми «Ввести IP».</p><p>3. Сравни шесть цифр. Если они совпадают, нажми «Совпадает» у педагога.</p><p>Для связи нужны одна локальная сеть и доступ через брандмауэр Windows к TCP и UDP 47826.</p><div class="details">${info(state)}</div>${credit}`,
    );
  }
});
dialog.addEventListener("submit", (e) => {
  e.preventDefault();
  if (e.target.dataset.mode) {
    submitPreferences(e.target);
    return;
  }
  const id = e.submitter?.dataset.confirm;
  if (e.submitter?.dataset.alias)
    send("rename", { id: e.submitter.dataset.alias, name: e.target.elements.alias.value.trim() });
  if (id) send("forget", { id });
  else if (e.target.elements.ip) send("address", { ip: e.target.elements.ip.value.trim() });
  dialog.close();
});
let pending = null,
  queued = null;
const reduced = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
glyphs.cap = "M2 9l10-5 10 5-10 5zM5 11v6q7 5 14 0v-6M22 9v8";
function tiles(selected) {
  return `<div class="tiles">${["teacher", "student"].map((role) => `<button type="button" class="tile" data-role="${role}" aria-pressed="${role === selected}"><i>${icon(role === "teacher" ? "pc" : "cap", 32)}</i>${role === "teacher" ? "Педагог" : "Ученик"}<b>${icon("check", 15)}</b></button>`).join("")}</div>`;
}
window.showPicker = () => {
  caption.hidden = true;
  root.className = "picker";
  root.innerHTML = `<header><div class="brand">${brand}Дирижёр</div><button class="round" data-win="close">×</button></header>${tiles()}<small id="pickerError" role="alert"></small>`;
  root.firstChild.onmousedown = caption.onmousedown;
  root.firstChild.onclick = caption.onclick;
};
function requestRole(role, startup, current) {
  pending = role;
  window.ipc.postMessage("choose:" + JSON.stringify({ role, startup, current }));
}
function pick(b) {
  const role = b.dataset.role;
  if (!state) return requestRole(role);
  const form = b.form,
    change = role !== state.role;
  form.dataset.role = role;
  const manage = form.querySelector(".manage");
  if (manage) manage.hidden = change;
  for (const t of form.querySelectorAll(".tile")) t.setAttribute("aria-pressed", t === b);
  for (const el of form.querySelectorAll(".pinfield,.pin-status,.hint")) {
    const input = el.querySelector("input");
    el.hidden = input?.name === "current" ? !change && !form.elements.new_pin?.value : change;
    if (input) input.disabled = el.hidden;
    if (input?.name === "current") input.required = !el.hidden;
  }
  form.querySelector(".startup small").textContent =
    role === "teacher" ? "Открывать окно педагога" : "Показывать только значок в трее";
  form.querySelector("[type=submit]").textContent = change ? "Переключить" : "Сохранить";
  byId("prefError").textContent = "";
  enter(form.querySelector(".startup"));
}
window.roleError = (error) => {
  pending = null;
  if (byId("pickerError")) byId("pickerError").textContent = error;
  else window.preferenceResult(error);
};
function enter(node, delay = 0) {
  if (node && !reduced())
    node.animate(
      [
        { opacity: 0, transform: "scale(.96)" },
        { opacity: 1, transform: "scale(1)" },
      ],
      { duration: 410, delay, easing: "cubic-bezier(.22,1,.36,1)", fill: "backwards" },
    );
}
function clip(node) {
  const r = node.getBoundingClientRect();
  return `inset(${r.top}px ${innerWidth - r.right}px ${innerHeight - r.bottom}px ${r.left}px round ${getComputedStyle(node).borderTopLeftRadius})`;
}
window.roleReady = async (s) => {
  const wash = document.createElement("div");
  wash.className = "wash " + s.role;
  const start = clip(document.querySelector(`[data-role="${s.role}"]`));
  if (dialog.open) dialog.close();
  document.body.append(wash);
  const full = "inset(0px 0px 0px 0px round 0px)";
  const morph = (a, b, d) =>
    wash.animate([{ clipPath: a }, { clipPath: b }], {
      duration: reduced() ? 0 : d,
      easing: "cubic-bezier(.45,0,.15,1)",
      fill: "forwards",
    }).finished;
  await morph(start, full, 320);
  window.ipc.postMessage("role:fit");

  state = undefined;
  filter = "all";
  previous = lastPage = "";
  recent.clear();
  welcomeShown = false;
  caption.hidden = false;
  document.body.scrollTo(0, 0);
  renderPage(queued || s, true);
  const teacher = s.role === "teacher";
  const target = root.querySelector(teacher ? ".count" : ".board");
  root
    .querySelectorAll("header,.filters,.details," + (teacher ? ".board" : ".board > *"))
    .forEach((el, i) => enter(el, 90 + i * 40));
  await morph(full, clip(target), 560);
  wash.remove();
  pending = null;
  renderPage(queued || s, true);
  queued = null;
};
window.paint = (s) => {
  if (!pending) renderPage(s);
  else if (s.role === pending) queued = s;
};
window.ipc.postMessage("ready");
setInterval(() => window.ipc.postMessage("poll"), 400);
