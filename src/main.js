/* Fluffy — фронтенд без фреймворков. Tauri API доступен через withGlobalTauri. */

const invoke = window.__TAURI__ && window.__TAURI__.core ? window.__TAURI__.core.invoke : null;
const listen = window.__TAURI__ && window.__TAURI__.event ? window.__TAURI__.event.listen : null;

const byId = (id) => document.getElementById(id);

const LOADER_LABELS = {
  vanilla: "Vanilla",
  fabric: "Fabric",
  quilt: "Quilt",
  forge: "Forge",
  neoforge: "NeoForge",
};

const LOADER_DEFAULTS = {
  vanilla: "",
  fabric: "0.16.9",
  quilt: "0.27.1",
  forge: "52.0.28",
  neoforge: "21.1.66",
};

const MODDED = ["fabric", "quilt", "forge", "neoforge"];

/** Набор тем оформления. Каждая тема задаёт акцентный цвет и базу (тёмная/светлая). */
const THEMES = [
  { id: "mono", name: "Чёрно-белая (тёмная)", accent: "#e9eff6", accentDark: "#b0b8c4", mode: "dark" },
  { id: "graphite", name: "Графит", accent: "#9aa0a6", accentDark: "#6b7280", mode: "dark" },
  { id: "slate", name: "Сланец", accent: "#7d8da1", accentDark: "#5b6b7f", mode: "dark" },
  { id: "purple", name: "Фиолетовая", accent: "#a855f7", accentDark: "#7c3aed", mode: "dark" },
  { id: "indigo", name: "Индиго", accent: "#6366f1", accentDark: "#4f46e5", mode: "dark" },
  { id: "blue", name: "Синяя", accent: "#3b82f6", accentDark: "#2563eb", mode: "dark" },
  { id: "sky", name: "Небесная", accent: "#0ea5e9", accentDark: "#0284c7", mode: "dark" },
  { id: "aquamarine", name: "Аквамарин", accent: "#2dd4bf", accentDark: "#14b8a6", mode: "dark" },
  { id: "teal", name: "Бирюзовая", accent: "#14b8a6", accentDark: "#0d9488", mode: "dark" },
  { id: "green", name: "Зелёная", accent: "#22c55e", accentDark: "#16a34a", mode: "dark" },
  { id: "lime", name: "Лайм", accent: "#84cc16", accentDark: "#65a30d", mode: "dark" },
  { id: "yellow", name: "Жёлтая", accent: "#eab308", accentDark: "#ca8a04", mode: "dark" },
  { id: "amber", name: "Янтарная", accent: "#f59e0b", accentDark: "#d97706", mode: "dark" },
  { id: "orange", name: "Оранжевая", accent: "#f97316", accentDark: "#ea580c", mode: "dark" },
  { id: "red", name: "Красная", accent: "#ef4444", accentDark: "#dc2626", mode: "dark" },
  { id: "rose", name: "Розовая", accent: "#f43f5e", accentDark: "#e11d48", mode: "dark" },
  { id: "pink", name: "Неон-розовая", accent: "#ec4899", accentDark: "#db2777", mode: "dark" },
  { id: "blackwhite", name: "Чисто чёрно-белая", accent: "#ffffff", accentDark: "#cccccc", mode: "dark" },
  { id: "light", name: "Светлая (синяя)", accent: "#2563eb", accentDark: "#1d4ed8", mode: "light" },
  { id: "snow", name: "Снежная", accent: "#111827", accentDark: "#374151", mode: "light" },
  { id: "custom", name: "Своя палитра", accent: "#a855f7", accentDark: "#7c3aed", mode: "dark" },
];

function hexToRgb(hex) {
  const value = String(hex || "").trim().replace("#", "");
  if (!/^[0-9a-fA-F]{6}$/.test(value)) return "233, 239, 246";
  const r = parseInt(value.slice(0, 2), 16);
  const g = parseInt(value.slice(2, 4), 16);
  const b = parseInt(value.slice(4, 6), 16);
  return r + ", " + g + ", " + b;
}

function darkenHex(hex) {
  const value = String(hex || "").trim().replace("#", "");
  if (!/^[0-9a-fA-F]{6}$/.test(value)) return hex;
  const scale = 0.75;
  const r = Math.round(parseInt(value.slice(0, 2), 16) * scale);
  const g = Math.round(parseInt(value.slice(2, 4), 16) * scale);
  const b = Math.round(parseInt(value.slice(4, 6), 16) * scale);
  return "#" + [r, g, b].map((n) => n.toString(16).padStart(2, "0")).join("");
}

const state = {
  boot: null,
  view: "instances",
  modsInstance: null,
  hits: [],
  installed: [],
  updates: [],
  java: [],
  versions: {},
  expanded: new Set(),
  searching: false,
  progress: null,
  /* Сборка, к которой относится прогресс скачивания. */
  progressFor: null,
  log: [],
  editingId: null,
  /* Вкладка рабочей области активной сборки. */
  tab: "mods",
  tabInstance: null,
  loadedFor: null,
  panelMods: [],
  modFilter: "",
  mcVersions: [],
  mcSnapshots: false,
  mcFilter: "",
  /* Версии загрузчика на пару «версия Minecraft|загрузчик». */
  loaderVersions: {},
  loaderVersionsKey: "",
  catalog: { query: "", sort: "downloads", hits: [], offset: 0, loading: false, more: false, error: null },
  catalogProvider: "modrinth",
  modsContentType: "mod",
  modsMcVersion: "1.21.1",
  modsLoader: "fabric",
  shots: [],
  shotsLoading: false,
  pcSpecs: null,
  shotsError: null,
  instLog: [],
  instLogLoading: false,
  instLogError: null,
  openShot: null,
};

/* --------------------------------- Утилиты -------------------------------- */

function esc(value) {
  return String(value == null ? "" : value).replace(/[&<>"']/g, (ch) => {
    if (ch === "&") return "&amp;";
    if (ch === "<") return "&lt;";
    if (ch === ">") return "&gt;";
    if (ch === '"') return "&quot;";
    return "&#39;";
  });
}

function fmt(value) {
  const n = Number(value) || 0;
  if (n >= 1e6) return (n / 1e6).toFixed(1) + "M";
  if (n >= 1e3) return (n / 1e3).toFixed(1) + "K";
  return String(n);
}

function loaderLabel(loader) {
  return LOADER_LABELS[loader] || loader || "";
}

function initial(text) {
  const t = String(text || "F").trim();
  return esc(t.charAt(0).toUpperCase() || "F");
}

function instanceById(id) {
  const list = (state.boot && state.boot.instances) || [];
  return list.find((item) => item.id === id) || null;
}

function activeInstance() {
  const list = (state.boot && state.boot.instances) || [];
  const id = state.boot && state.boot.settings ? state.boot.settings.last_instance : null;
  return instanceById(id) || list[0] || null;
}

function isRunning(id) {
  return Boolean(state.boot && state.boot.running && state.boot.running[id]);
}

function toast(message, kind) {
  const box = byId("toasts");
  if (!box) return;
  const item = document.createElement("div");
  item.className = "toast" + (kind ? " " + kind : "");
  item.textContent = String(message);
  box.appendChild(item);
  setTimeout(() => item.remove(), 4200);
}

/* Открывает ссылку в системном браузере: окно Tauri не открывает новые вкладки. */
function openExternal(url) {
  const value = String(url || "");
  if (!/^https?:\/\//i.test(value)) return;
  if (invoke) {
    invoke("open_url", { url: value }).catch(() => { /* ignore */ });
  } else {
    window.open(value, "_blank", "noopener,noreferrer");
  }
}

function showMsCode(payload) {
  const box = byId("ms-code-box");
  if (!box) return;
  const code = (payload && payload.code) || "";
  const url = (payload && payload.url) || "https://microsoft.com/link";
  box.hidden = false;
  box.innerHTML =
    'Откройте <a href="' + esc(url) + '" target="_blank" rel="noopener noreferrer">' + esc(url) + '</a> и введите код: <strong>' + esc(code) + '</strong>';
  openExternal(url);
}

function instanceSub(inst) {
  const loader = loaderLabel(inst.loader) + (inst.loader_version ? " " + inst.loader_version : "");
  return "Minecraft " + inst.mc_version + " • " + loader;
}

/* -------------------------------- Внешний вид ----------------------------- */

function applyThemeSettings() {
  if (!state.boot) return;
  const settings = state.boot.settings;
  const themeId = settings.theme || "mono";
  const normalized = themeId === "dark" ? "mono" : themeId === "light" ? "light" : themeId;
  const theme = THEMES.find((item) => item.id === normalized) || THEMES[0];
  const mode =
    themeId === "custom" ? settings.custom_mode || "dark" : theme.mode;
  const accent =
    themeId === "custom"
      ? settings.accent_color || "#a855f7"
      : theme.accent;
  const accentDark =
    themeId === "custom" ? darkenHex(accent) : theme.accentDark;

  document.body.dataset.theme = mode === "light" ? "light" : "dark";
  document.documentElement.style.setProperty("--accent", accent);
  document.documentElement.style.setProperty("--accent-dark", accentDark);
  document.documentElement.style.setProperty("--accent-rgb", hexToRgb(accent));
}

/* Прозрачность панелей поверх своего фона: 0 — плотно, 100 — почти чистый фон.
 * На 100 % оставляем лёгкую (5 %) подложку, иначе подписи теряются на фото. */
function applyTransparency(value) {
  const transparency = Math.max(0, Math.min(100, Number(value) || 0));
  const alpha = Math.max(0.05, (100 - transparency) / 100);
  document.documentElement.style.setProperty("--ui-alpha", String(alpha));
  document.documentElement.style.setProperty(
    "--ui-blur",
    transparency ? Math.min(28, 6 + transparency * 0.3).toFixed(1) + "px" : "0px"
  );
  document.body.classList.toggle("ui-ghost", transparency >= 80);
  return transparency;
}

/* Затемнение текста отдельно от панелей: 0 — как в теме, 100 — чёрный.
 * Нужно для светлого фото, где белый шрифт плохо видно. */
function applyTextDarken(value) {
  const darken = Math.max(0, Math.min(100, Number(value) || 0));
  document.documentElement.style.setProperty("--text-darken", String(darken));
  document.documentElement.style.setProperty("--text-mix", (100 - darken) + "%");
  return darken;
}

/* Память в мегабайтах → «4 ГБ» или «1.5 ГБ». */
function memoryLabel(mb) {
  const gb = (Number(mb) || 0) / 1024;
  return (Number.isInteger(gb) ? String(gb) : gb.toFixed(1)) + " ГБ";
}

/* Версии загрузчика грузим сами и подставляем самую новую: сборка
 * создаётся в один клик. Если сеть недоступна — остаётся ввод вручную. */
async function loadLoaderVersions() {
  const mcInput = byId("f-mc");
  const loaderSelect = byId("f-loader");
  const versionInput = byId("f-loader-version");
  const listBox = byId("f-loader-versions");
  if (!mcInput || !loaderSelect || !versionInput || !listBox) return;

  const loader = loaderSelect.value;
  const mc = mcInput.value.trim();
  listBox.innerHTML = "";
  if (state.editingId || loader === "vanilla" || !mc) return;

  const key = mc + "|" + loader;
  state.loaderVersionsKey = key;
  let list = state.loaderVersions[key];
  if (!list) {
    try {
      const fetched = await invoke("list_loader_versions", { mcVersion: mc, loader });
      list = Array.isArray(fetched) ? fetched : [];
    } catch (error) {
      list = [];
    }
    if (state.loaderVersionsKey !== key) return;
    state.loaderVersions[key] = list;
  }
  if (state.loaderVersionsKey !== key) return;

  listBox.innerHTML = list.map((version) => `<option value="${esc(version)}"></option>`).join("");
  const auto = versionInput.dataset.auto || "";
  if (list.length && (!versionInput.value.trim() || versionInput.value.trim() === auto)) {
    versionInput.value = list[0];
    versionInput.dataset.auto = list[0];
  } else if (!list.length && !versionInput.value.trim()) {
    versionInput.value = LOADER_DEFAULTS[loader] || "";
  }
}

function applyAppearance() {
  if (!state.boot) return;
  const settings = state.boot.settings;
  applyThemeSettings();

  const image = settings.background || "";
  let cssUrl;
  if (image) {
    cssUrl = 'url("' + image.replace(/"/g, "%22") + '")';
  } else {
    const light = document.body.dataset.theme === "light";
    cssUrl = light
      ? 'linear-gradient(135deg, #eef2f7 0%, #dde6ef 100%)'
      : 'linear-gradient(135deg, #1a1f2e 0%, #0b0f13 100%)';
  }
  document.documentElement.style.setProperty("--bg-image", cssUrl);
  document.documentElement.style.setProperty(
    "--bg-dim",
    String(Math.max(0, Math.min(90, Number(settings.background_dim) || 0)) / 100)
  );
  applyTransparency(settings.ui_transparency);
  applyTextDarken(settings.text_darken);
  document.body.classList.toggle("has-bg", true);
}

function paintProgress() {
  const wrap = byId("progress-wrap");
  if (!wrap) return;
  const p = state.progress;
  /* Прогресс показываем только в рабочей области своей сборки, иначе
   * скачивание одной сборки висело бы на всех. */
  const active = activeInstance();
  const owned = !state.progressFor || (active && active.id === state.progressFor);
  if (!p || !owned) {
    wrap.hidden = true;
    return;
  }
  wrap.hidden = false;
  wrap.classList.toggle("error", p.stage === "error");
  const total = Number(p.total) || 0;
  const current = Number(p.current) || 0;
  let text = p.text || "";
  if (total > 0) {
    text += " — " + fmtSize(current) + " / " + fmtSize(total);
    if (p.stage === "install" && state.progressSpeed > 0) {
      text += " · " + fmtSize(state.progressSpeed) + "/с";
    }
  }
  byId("progress-text").textContent = text;
  const percent =
    total > 0 ? Math.max(0, Math.min(100, Number(p.percent) || 0)) : p.stage === "running" ? 100 : 0;
  byId("progress-percent").textContent =
    total > 0 ? (percent < 1 ? percent.toFixed(2) : Math.round(percent)) + "%" : "";
  byId("progress-bar").style.width = percent + "%";
}

function paintLog() {
  const pre = byId("game-log");
  if (!pre) return;
  pre.textContent = state.log.join("\n");
  pre.scrollTop = pre.scrollHeight;
}

/* --------------------------------- События -------------------------------- */

function handleProgress(payload) {
  /* Скорость считаем по приросту байтов между событиями прогресса. */
  const now = Date.now();
  const prev = state.progressPrev;
  const current = Number(payload.current) || 0;
  if (payload.stage === "install" && prev && prev.stage === "install") {
    const secs = (now - prev.at) / 1000;
    if (secs >= 0.4) {
      const delta = current - prev.current;
      if (delta >= 0) {
        const speed = delta / secs;
        state.progressSpeed = speed > 0 ? speed : state.progressSpeed;
      }
      state.progressPrev = { stage: payload.stage, current, at: now };
    }
  } else {
    state.progressPrev = { stage: payload.stage, current, at: now };
    state.progressSpeed = 0;
  }
  state.progress = payload;
  paintProgress();
  if (["running", "exited", "error"].includes(payload.stage)) {
    refreshRunning();
  }
}

function handleLog(payload) {
  const prefix = payload.stream === "stderr" ? "! " : "  ";
  state.log.push(prefix + String(payload.line || ""));
  if (state.log.length > 300) state.log.splice(0, state.log.length - 300);
  paintLog();
}

async function refreshRunning() {
  try {
    const boot = await invoke("get_bootstrap");
    state.boot.running = boot.running;
    renderSidebar();
    renderInstances();
  } catch (error) {
    /* не мешаем работе */
  }
}

/* --------------------------------- Рендер --------------------------------- */

function renderSidebar() {
  const list = (state.boot && state.boot.instances) || [];
  const active = activeInstance();

  byId("instance-list").innerHTML = list.length
    ? list
        .map(
          (inst) => `
      <button class="side-item${active && inst.id === active.id ? " active" : ""}"
              data-action="select" data-id="${esc(inst.id)}" title="${esc(inst.name)}">
        <span class="side-avatar">${inst.icon_url ? `<img src="${esc(inst.icon_url)}" alt="" loading="lazy">` : initial(inst.name)}</span>
        <span class="side-meta">
          <span class="side-name">${esc(inst.name)}</span>
          <span class="side-sub">${esc(loaderLabel(inst.loader))} • ${esc(inst.mc_version)}</span>
        </span>
        ${isRunning(inst.id) ? '<span class="dot"></span>' : ""}
      </button>`
        )
        .join("")
    : '<p class="hint" style="padding:0 8px">Пока пусто</p>';

  const account = (state.boot && state.boot.accounts || []).find(
    (a) => state.boot.active_account && a.uuid === state.boot.active_account
  );
  byId("account-chip").textContent = account ? account.username : "Гость";
}

/* --------------------------- Рабочая область сборки ---------------------- */

const CATALOG_PAGE = 24;

const convertFileSrc =
  window.__TAURI__ && window.__TAURI__.core && window.__TAURI__.core.convertFileSrc
    ? window.__TAURI__.core.convertFileSrc
    : (path) => path;

function fmtSize(bytes) {
  const n = Number(bytes) || 0;
  if (n >= 1024 * 1024 * 1024) return (n / (1024 * 1024 * 1024)).toFixed(2) + " ГБ";
  if (n >= 1024 * 1024) return (n / (1024 * 1024)).toFixed(1) + " МБ";
  if (n >= 1024) return Math.round(n / 1024) + " КБ";
  return n + " Б";
}

/** Вкладка сборки. При смене сборки данные сбрасываются, у модовых сборок
 *  по умолчанию открыты моды — их видно сразу. */
function tabFor(inst) {
  const modded = MODDED.includes(inst.loader);
  if (state.tabInstance !== inst.id) {
    state.tabInstance = inst.id;
    state.tab = modded ? "mods" : "overview";
    state.panelMods = [];
    state.modFilter = "";
    state.catalog = { query: "", sort: "downloads", hits: [], offset: 0, loading: false, more: false, error: null };
    state.shots = [];
    state.shotsError = null;
    state.instLog = [];
    state.instLogError = null;
  }
  if (!modded && (state.tab === "mods" || state.tab === "browse")) state.tab = "overview";
  return state.tab;
}

function workspaceHtml(inst) {
  const running = isRunning(inst.id);
  const modded = MODDED.includes(inst.loader);
  const tab = tabFor(inst);
  const tag = (text) => '<span class="tag">' + esc(text) + "</span>";

  const tabs = [["overview", "Обзор"]];
  if (modded) tabs.push(["mods", "Моды"], ["browse", "Каталог"]);
  tabs.push(["screenshots", "Скриншоты"], ["logs", "Логи"], ["pc", "ПК"]);
  const tabBar = tabs
    .map(([id, label]) => {
      const count = id === "mods" ? state.panelMods.length : 0;
      return `<button class="inst-tab${tab === id ? " active" : ""}" type="button" role="tab"
        aria-selected="${tab === id}" data-action="instance-tab" data-tab="${id}">
        ${esc(label)}${count ? `<span class="tab-count">${count}</span>` : ""}</button>`;
    })
    .join("");

  return `
    <div class="hero card instance-workspace">
      <div class="hero-top">
        <div>
          <div class="eyebrow">Активная сборка</div>
          <h2>${esc(inst.name)}</h2>
          <p class="muted">${esc(instanceSub(inst))}</p>
          <div class="hero-tags">
            ${tag(inst.memory_mb + " МБ")}
            ${tag(loaderLabel(inst.loader))}
            ${inst.mrpack_url ? tag("модпак") : ""}
            ${inst.java_path ? tag("своя Java") : tag("Java: Temurin")}
          </div>
        </div>
        <div class="hero-actions">
          ${
            running
              ? '<button class="danger-btn" data-action="stop" data-id="' + esc(inst.id) + '">Остановить</button>'
              : '<button class="play-btn" data-action="play" data-id="' + esc(inst.id) + '">Играть</button>'
          }
          <button class="icon-btn" data-action="edit" data-id="${esc(inst.id)}" title="Настройки сборки">✎</button>
          <button class="icon-btn" data-action="delete" data-id="${esc(inst.id)}" title="Удалить сборку">🗑</button>
        </div>
      </div>
      <div id="progress-wrap" class="progress-wrap" hidden>
        <div class="progress-head"><span id="progress-text"></span><span id="progress-percent"></span></div>
        <div class="progress-track"><div id="progress-bar" class="progress-bar"></div></div>
      </div>
      <nav class="inst-tabs" role="tablist">${tabBar}</nav>
      <div id="instance-panel" class="instance-panel">${panelHtml(inst)}</div>
      <details class="console">
        <summary>Консоль игры</summary>
        <pre id="game-log"></pre>
      </details>
    </div>`;
}

function panelHtml(inst) {
  switch (tabFor(inst)) {
    case "mods":
      return modsPanelHtml(inst);
    case "browse":
      return catalogPanelHtml(inst);
    case "screenshots":
      return screenshotsPanelHtml(inst);
    case "logs":
      return logsPanelHtml(inst);
    case "pc":
      return pcPanelHtml(inst);
    default:
      return overviewPanelHtml(inst);
  }
}

function folderTile(inst, kind, label) {
  return `<button class="tile-btn" type="button" data-action="open-folder" data-folder="${kind}" data-id="${esc(inst.id)}">${esc(label)}</button>`;
}

function overviewPanelHtml(inst) {
  const modded = MODDED.includes(inst.loader);
  const mods = state.panelMods;
  const size = mods.reduce((sum, mod) => sum + (Number(mod.size_bytes) || 0), 0);
  return `
    <div class="ws-stats">
      <div class="ws-stat"><span>Версия</span><strong>${esc(inst.mc_version)}</strong></div>
      <div class="ws-stat"><span>Загрузчик</span><strong>${esc(loaderLabel(inst.loader))}${inst.loader_version ? " " + esc(inst.loader_version) : ""}</strong></div>
      <div class="ws-stat"><span>Память</span><strong>${inst.memory_mb} МБ</strong></div>
      ${modded ? `<div class="ws-stat"><span>Моды</span><strong>${mods.length}${mods.length ? " • " + fmtSize(size) : ""}</strong></div>` : ""}
      ${inst.last_played ? `<div class="ws-stat"><span>Последний запуск</span><strong>${new Date(inst.last_played * 1000).toLocaleString()}</strong></div>` : ""}
      ${inst.playtime_seconds ? `<div class="ws-stat"><span>Время в игре</span><strong>${Math.floor(inst.playtime_seconds / 3600)} ч ${Math.floor((inst.playtime_seconds % 3600) / 60)} мин</strong></div>` : ""}
    </div>
    <div class="row" style="margin-bottom:10px">
      ${inst.last_server ? `<button class="primary-btn small" type="button" data-action="quick-server" data-id="${esc(inst.id)}">Зайти на ${esc(inst.last_server)}</button>` : ""}
      ${inst.last_world ? `<button class="ghost-btn small" type="button" data-action="quick-world" data-id="${esc(inst.id)}">Продолжить мир «${esc(inst.last_world)}»</button>` : ""}
      <button class="ghost-btn small" type="button" data-action="repair-instance" data-id="${esc(inst.id)}">Починить сборку</button>
      <button class="ghost-btn small" type="button" data-action="backup-worlds" data-id="${esc(inst.id)}">Бэкап миров</button>
      <button class="ghost-btn small" type="button" data-action="explain-crash" data-id="${esc(inst.id)}">Что случилось?</button>
      <button class="ghost-btn small" type="button" data-action="optimize-instance" data-id="${esc(inst.id)}">Оптимизация (beta)</button>
    </div>
    <div class="tiles">
      ${folderTile(inst, "game", "Папка игры")}
      ${modded ? folderTile(inst, "mods", "Папка модов") : ""}
      ${folderTile(inst, "screenshots", "Скриншоты")}
      ${folderTile(inst, "logs", "Логи")}
      ${folderTile(inst, "crash", "Краш-репорты")}
    </div>
    ${inst.mrpack_url ? `<p class="hint break">Модпак: ${esc(inst.mrpack_url)}</p>` : ""}`;
}

function pcPanelHtml(inst) {
  const s = state.pcSpecs;
  let specsHtml;
  if (!s) {
    specsHtml = '<p class="muted">Загрузка характеристик…</p>';
    loadPcSpecs();
  } else if (s.error) {
    specsHtml = '<p class="panel-error">' + esc(s.error) + '</p>';
  } else {
    specsHtml = `
      <div class="ws-stats">
        <div class="ws-stat"><span>Процессор (ядра)</span><strong>${s.cpu_cores}</strong></div>
        <div class="ws-stat"><span>ОЗУ всего</span><strong>${s.total_ram_mb} МБ</strong></div>
        <div class="ws-stat"><span>ОЗУ свободно</span><strong>${s.available_ram_mb} МБ</strong></div>
        <div class="ws-stat"><span>Видеокарта</span><strong>${esc(s.gpu_name || "не определена")}</strong></div>
      </div>`;
  }
  return `
    ${specsHtml}
    <div class="row" style="margin-top:12px;gap:8px">
      <button class="primary-btn small" type="button" data-action="optimize-instance" data-id="${esc(inst.id)}">Оптимизация (beta)</button>
    </div>
    <p class="hint">Подберёт память для Java и флаги Aikar под этот ПК.</p>
    <p class="hint">Текущие: ${inst.memory_mb} МБ, Aikar ${inst.aikar_flags ? "вкл" : "выкл"}.</p>`;
}

async function loadPcSpecs() {
  if (state.pcSpecs) return;
  try {
    state.pcSpecs = await invoke("get_pc_specs");
  } catch (e) {
    state.pcSpecs = { error: String(e) };
  }
  const inst = activeInstance();
  if (inst && tabFor(inst) === "pc") {
    const panel = byId("instance-panel");
    if (panel) panel.innerHTML = pcPanelHtml(inst);
  }
}

async function optimizeInstance(id) {
  try {
    const msg = await invoke("optimize_instance", { id });
    toast(msg);
    await refresh();
  } catch (e) {
    toast(String(e), "error");
  }
}

/* Своё меню по правому клику на сборке — вместо меню браузера. */
function showCtxMenu(x, y, inst) {
  const menu = byId("ctx-menu");
  if (!menu) return;
  const id = esc(inst.id);
  menu.innerHTML =
    '<button type="button" role="menuitem" data-action="select" data-id="' + id + '">Открыть</button>' +
    '<button type="button" role="menuitem" data-action="optimize-instance" data-id="' + id + '">Оптимизация (beta)</button>' +
    '<button type="button" role="menuitem" data-action="edit" data-id="' + id + '">Настройки сборки</button>' +
    '<hr />' +
    '<button type="button" role="menuitem" class="danger" data-action="delete" data-id="' + id + '">Удалить сборку</button>';
  menu.hidden = false;
  const rect = menu.getBoundingClientRect();
  const left = Math.max(8, Math.min(x, window.innerWidth - rect.width - 8));
  const top = Math.max(8, Math.min(y, window.innerHeight - rect.height - 8));
  menu.style.left = left + "px";
  menu.style.top = top + "px";
}

function hideCtxMenu() {
  const menu = byId("ctx-menu");
  if (menu && !menu.hidden) {
    menu.hidden = true;
    menu.innerHTML = "";
  }
}

function modRowHtml(mod, inst, hasUpdate) {
  const disabled = String(mod.filename).endsWith(".disabled");
  const tracked = Boolean(mod.project_id);
  const sub = tracked ? esc(mod.version_number || "Modrinth") : "файл в mods";
  return `
    <div class="mod-row${disabled ? " mod-row--off" : ""}">
      <span class="mod-dot${disabled ? " off" : ""}"></span>
      <div class="mod-main">
        <div class="list-title">${esc(mod.title)}${hasUpdate ? ' <span class="badge warn">обновление</span>' : ""}</div>
        <div class="list-sub">${sub} • ${esc(mod.filename)} • ${fmtSize(mod.size_bytes)}</div>
      </div>
      <div class="row mod-actions">
        ${hasUpdate && tracked ? `<button class="ghost-btn small" type="button" data-action="update-mod-here" data-id="${esc(mod.project_id)}">Обновить</button>` : ""}
        <button class="ghost-btn small" type="button" data-action="toggle-mod" data-file="${esc(mod.filename)}"
                data-enabled="${disabled ? "1" : "0"}" data-instance="${esc(inst.id)}">${disabled ? "Включить" : "Отключить"}</button>
        <button class="ghost-btn small danger-text" type="button" data-action="remove-mod-file"
                data-file="${esc(mod.filename)}" data-instance="${esc(inst.id)}">Удалить</button>
      </div>
    </div>`;
}

function visibleMods() {
  const query = state.modFilter.trim().toLowerCase();
  if (!query) return state.panelMods;
  return state.panelMods.filter((mod) =>
    (mod.title + " " + mod.filename).toLowerCase().includes(query)
  );
}

function modsPanelHtml(inst) {
  const mods = state.panelMods;
  const visible = visibleMods();
  const size = mods.reduce((sum, mod) => sum + (Number(mod.size_bytes) || 0), 0);
  const count = mods.length ? `${visible.length} из ${mods.length} • ${fmtSize(size)}` : "пусто";
  return `
    <div class="panel-toolbar">
      <input id="inst-mod-filter" class="input compact" type="search" autocomplete="off"
             placeholder="Поиск мода" value="${esc(state.modFilter)}">
      <span class="panel-count">${count}</span>
      <span class="spacer"></span>
      <button class="ghost-btn small" type="button" data-action="open-folder" data-folder="mods" data-id="${esc(inst.id)}">Папка модов</button>
      <button class="ghost-btn small" type="button" data-action="check-updates-here" data-id="${esc(inst.id)}">Проверить обновления</button>
      <button class="primary-btn small" type="button" data-action="instance-tab" data-tab="browse">Открыть каталог (Modrinth / CurseForge)</button>
    </div>
    <div id="inst-mod-rows" class="mod-rows">${modRowsHtml(inst)}</div>`;
}

function modRowsHtml(inst) {
  const visible = visibleMods();
  const updates = new Set(
    state.updates.filter((item) => item.update_available).map((item) => item.project_id)
  );
  if (!visible.length) {
    return state.modFilter.trim()
      ? `<div class="panel-empty">Ничего не найдено по запросу «${esc(state.modFilter)}».</div>`
      : '<div class="panel-empty">В сборке пока нет модов. Откройте каталог Modrinth — он уже отфильтрован по версии Minecraft и загрузчику.</div>';
  }
  return visible.map((mod) => modRowHtml(mod, inst, updates.has(mod.project_id))).join("");
}

function renderModRows() {
  const inst = activeInstance();
  const box = byId("inst-mod-rows");
  if (!inst || !box) return;
  box.innerHTML = modRowsHtml(inst);
}

function sortOption(value, label) {
  const selected = state.catalog.sort === value ? " selected" : "";
  return `<option value="${value}"${selected}>${esc(label)}</option>`;
}

function catalogCardHtml(hit, installed) {
  return `
    <article class="catalog-card">
      <div class="catalog-head">
        ${
          hit.icon_url
            ? `<img class="mod-icon" src="${esc(hit.icon_url)}" alt="" loading="lazy">`
            : `<div class="mod-icon">${initial(hit.title)}</div>`
        }
        <div class="catalog-name">
          <div class="mod-title">${esc(hit.title)}</div>
          <div class="mod-author">${esc(hit.author || hit.slug)} • ${fmt(hit.downloads)} загрузок</div>
        </div>
      </div>
      <p class="mod-desc">${esc(hit.description || "")}</p>
      <div class="catalog-foot">
        ${
          installed
            ? '<span class="badge">установлен</span>'
            : `<button class="primary-btn small" type="button" data-action="install-here" data-id="${esc(hit.project_id)}">Установить</button>`
        }
      </div>
    </article>`;
}

function catalogPanelHtml(inst) {
  const catalog = state.catalog;
  const installed = new Set(state.panelMods.map((mod) => mod.project_id).filter(Boolean));
  let body;
  if (catalog.loading && !catalog.hits.length) {
    body = '<div class="panel-empty">Загружаю каталог Modrinth…</div>';
  } else if (catalog.error) {
    body = `<div class="panel-error">${esc(catalog.error)}</div>`;
  } else if (!catalog.hits.length) {
    body = '<div class="panel-empty">Ничего не найдено. Попробуйте другой запрос или сортировку.</div>';
  } else {
    body = `<div class="catalog-grid">${catalog.hits
      .map((hit) => catalogCardHtml(hit, installed.has(hit.project_id)))
      .join("")}</div>`;
  }
  const more =
    catalog.more && !catalog.loading
      ? '<div class="panel-more"><button class="ghost-btn" type="button" data-action="catalog-more">Показать ещё</button></div>'
      : "";
    return `
    <div class="panel-toolbar">
      <input id="catalog-query" class="input compact" type="search" autocomplete="off"
             placeholder="Sodium, Iris, JEI…" value="${esc(catalog.query)}">
      <select id="catalog-sort" class="select compact" aria-label="Сортировка">
        ${sortOption("downloads", "По загрузкам")}
        ${sortOption("follows", "По подпискам")}
        ${sortOption("newest", "Сначала новые")}
        ${sortOption("updated", "Недавно обновлённые")}
        ${sortOption("relevance", "По релевантности")}
      </select>
      <button class="primary-btn small" type="button" data-action="catalog-search">Найти</button>
    </div>
    <p class="hint">Только моды для Minecraft ${esc(inst.mc_version)} и ${esc(loaderLabel(inst.loader))}.</p>
    ${body}
    ${more}`;
}

function screenshotsPanelHtml(inst) {
  if (state.shotsLoading) return '<div class="panel-empty">Загружаю скриншоты…</div>';
  if (state.shotsError) return `<div class="panel-error">${esc(state.shotsError)}</div>`;
  const shots = state.shots;
  const grid = shots.length
    ? `<div class="shot-grid">${shots
        .map(
          (shot) => `
          <button class="shot" type="button" data-action="view-shot"
                  data-file="${esc(shot.filename)}" data-path="${esc(shot.path)}">
            <img src="${esc(convertFileSrc(shot.path))}" alt="${esc(shot.filename)}" loading="lazy">
            <span class="shot-caption">${esc(shot.filename)}</span>
          </button>`
        )
        .join("")}</div>`
    : '<div class="panel-empty">Скриншотов пока нет. Нажмите F2 в игре — они появятся здесь.</div>';
  return `
    <div class="panel-toolbar">
      <span class="panel-count">${shots.length ? "Скриншотов: " + shots.length : "пусто"}</span>
      <span class="spacer"></span>
      <button class="ghost-btn small" type="button" data-action="refresh-shots" data-id="${esc(inst.id)}">Обновить</button>
      <button class="ghost-btn small" type="button" data-action="open-folder" data-folder="screenshots" data-id="${esc(inst.id)}">Открыть папку</button>
    </div>
    ${grid}`;
}

function logsPanelHtml(inst) {
  if (state.instLogLoading) return '<div class="panel-empty">Читаю logs/latest.log…</div>';
  if (state.instLogError) return `<div class="panel-error">${esc(state.instLogError)}</div>`;
  const lines = state.instLog;
  const body = lines.length
    ? esc(lines.join("\n"))
    : "Файл появится после первого запуска этой сборки.";
  return `
    <div class="panel-toolbar">
      <span class="panel-count">${lines.length ? "Строк: " + lines.length : "лог пуст"}</span>
      <span class="spacer"></span>
      <button class="ghost-btn small" type="button" data-action="refresh-log" data-id="${esc(inst.id)}">Обновить</button>
      <button class="ghost-btn small" type="button" data-action="copy-log"${lines.length ? "" : " disabled"}>Копировать</button>
      <button class="ghost-btn small" type="button" data-action="open-folder" data-folder="logs" data-id="${esc(inst.id)}">Открыть папку</button>
    </div>
    <pre class="game-log-panel">${body}</pre>`;
}

/** Обновляет счётчик модов на вкладке без перерисовки всей карточки. */
function updateTabBadge() {
  const tab = document.querySelector('.inst-tab[data-tab="mods"]');
  if (!tab) return;
  let badge = tab.querySelector(".tab-count");
  const count = state.panelMods.length;
  if (!count) {
    if (badge) badge.remove();
    return;
  }
  if (!badge) {
    badge = document.createElement("span");
    badge.className = "tab-count";
    tab.appendChild(badge);
  }
  badge.textContent = String(count);
}

/** Перерисовывает только панель вкладки, не трогая консоль и прогресс. */
function refreshActiveWorkspace() {
  const inst = activeInstance();
  const box = byId("instance-panel");
  if (!inst || !box) return;
  box.innerHTML = panelHtml(inst);
  updateTabBadge();
}

async function loadActiveMods() {
  const inst = activeInstance();
  if (!inst || !MODDED.includes(inst.loader)) return;
  try {
    const list = await invoke("list_installed_mods", { instanceId: inst.id });
    const current = activeInstance();
    if (!current || current.id !== inst.id) return;
    state.panelMods = list;
  } catch (error) {
    state.panelMods = [];
    toast("Не удалось прочитать моды: " + String(error), "error");
  }
  refreshActiveWorkspace();
}

async function loadCatalog(reset) {
  const inst = activeInstance();
  if (!inst || !MODDED.includes(inst.loader)) return;
  const catalog = state.catalog;
  if (reset) {
    catalog.hits = [];
    catalog.offset = 0;
    catalog.more = false;
  }
  catalog.loading = true;
  catalog.error = null;
  refreshActiveWorkspace();
  try {
    const hits =
      state.catalogProvider === "curseforge"
        ? await invoke("search_curseforge_mods", {
            mcVersion: inst.mc_version,
            loader: inst.loader,
            query: catalog.query,
            offset: catalog.offset,
            limit: CATALOG_PAGE,
            contentType: "mod",
          })
        : await invoke("search_mods", {
            mcVersion: inst.mc_version,
            loader: inst.loader,
            query: catalog.query,
            offset: catalog.offset,
            limit: CATALOG_PAGE,
            sort: catalog.sort,
          });
    const current = activeInstance();
    if (!current || current.id !== inst.id) return;
    catalog.hits = reset ? hits : catalog.hits.concat(hits);
    catalog.offset += hits.length;
    catalog.more = hits.length === CATALOG_PAGE;
  } catch (error) {
    catalog.error = String(error);
  } finally {
    catalog.loading = false;
    if (tabFor(inst) === "browse") refreshActiveWorkspace();
  }
}

async function loadShots(inst) {
  state.shotsLoading = true;
  state.shotsError = null;
  refreshActiveWorkspace();
  try {
    const shots = await invoke("list_screenshots", { instanceId: inst.id });
    const current = activeInstance();
    if (!current || current.id !== inst.id) return;
    state.shots = shots;
  } catch (error) {
    state.shots = [];
    state.shotsError = String(error);
  } finally {
    state.shotsLoading = false;
    if (tabFor(inst) === "screenshots") refreshActiveWorkspace();
  }
}

async function loadInstLog(inst) {
  state.instLogLoading = true;
  state.instLogError = null;
  refreshActiveWorkspace();
  try {
    const lines = await invoke("read_game_log", { instanceId: inst.id });
    const current = activeInstance();
    if (!current || current.id !== inst.id) return;
    state.instLog = lines;
  } catch (error) {
    state.instLog = [];
    state.instLogError = String(error);
  } finally {
    state.instLogLoading = false;
    if (tabFor(inst) === "logs") refreshActiveWorkspace();
  }
}

function cardHtml(inst) {
  return `
    <article class="card instance-card" data-action="select" data-id="${esc(inst.id)}">
      <div class="card-title">${esc(inst.name)}</div>
      <div class="card-sub">${esc(instanceSub(inst))}</div>
      <div class="card-foot">
        <span>${isRunning(inst.id) ? "Запущена" : inst.memory_mb + " МБ"}</span>
        <span>${esc(loaderLabel(inst.loader))}</span>
      </div>
    </article>`;
}

function renderInstances() {
  const list = (state.boot && state.boot.instances) || [];
  const active = activeInstance();

  byId("instances-empty").hidden = list.length > 0;
  byId("active-instance").innerHTML = active ? workspaceHtml(active) : "";
  byId("instance-grid").innerHTML = list
    .filter((inst) => !active || inst.id !== active.id)
    .sort((a, b) => (b.last_played || 0) - (a.last_played || 0))
    .map(cardHtml)
    .join("");

  const account = (state.boot && state.boot.accounts || []).find(
    (a) => state.boot.active_account && a.uuid === state.boot.active_account
  );
  byId("greeting").textContent = account ? "Привет, " + account.username + "!" : "Привет!";
  byId("greeting-sub").textContent = active
    ? "Fluffy готов запустить «" + active.name + "»."
    : "Fluffy готов собрать вашу игру.";

  paintProgress();
  paintLog();
  if (active) {
    // Список модов грузим только при смене сборки.
    if (state.loadedFor !== active.id) {
      state.loadedFor = active.id;
      if (MODDED.includes(active.loader)) loadActiveMods();
    }
    const tab = tabFor(active);
    if (tab === "browse" && !state.catalog.hits.length && !state.catalog.loading) loadCatalog(true);
    if (tab === "screenshots" && !state.shots.length && !state.shotsLoading) loadShots(active);
    if (tab === "logs" && !state.instLog.length && !state.instLogLoading) loadInstLog(active);
  }
}

function renderModsInstanceOptions() {
  const select = byId("mods-instance");
  const list = (state.boot && state.boot.instances) || [];
  select.innerHTML = list.map((inst) => `<option value="${esc(inst.id)}">${esc(inst.name)}</option>`).join("");
  const current = state.modsInstance || (activeInstance() && activeInstance().id) || "";
  if (Array.from(select.options).some((option) => option.value === current)) {
    select.value = current;
  }
}

function versionListHtml(hit) {
  if (!state.expanded.has(hit.project_id)) return "";
  const data = state.versions[hit.project_id];
  if (data === "loading" || data === undefined) {
    return '<div class="version-list"><p class="hint">Загружаю версии…</p></div>';
  }
  if (!Array.isArray(data) || data.length === 0) {
    return '<div class="version-list"><p class="hint">Нет совместимых версий для этой сборки.</p></div>';
  }
  return (
    '<div class="version-list">' +
    data
      .slice(0, 8)
      .map(
        (ver) => `
        <div class="version-row">
          <span>${esc(ver.version_number)} <span class="muted">${esc(ver.filename)}</span></span>
          <button class="ghost-btn" data-action="install-version"
                  data-id="${esc(hit.project_id)}" data-version="${esc(ver.id)}">Поставить</button>
        </div>`
      )
      .join("") +
    "</div>"
  );
}

function syncModsProviderButtons() {
  const provider = state.catalogProvider || "modrinth";
  document.querySelectorAll('[data-action="set-mods-provider"]').forEach((btn) => {
    btn.classList.toggle("active", btn.dataset.provider === provider);
  });
}

function syncModsContentTypeButtons() {
  const type = state.modsContentType || "mod";
  document.querySelectorAll('[data-action="set-mods-content-type"]').forEach((btn) => {
    btn.classList.toggle("active", btn.dataset.type === type);
  });
}

function renderModResults() {
  const box = byId("mod-results");
  if (!box) return;
  if (state.searching) {
    const prov = state.catalogProvider === "curseforge" ? "CurseForge" : "Modrinth";
    box.innerHTML = `<div class="card" style="grid-column:1/-1"><p class="hint">Ищу моды в ${prov}…</p></div>`;
    return;
  }
  if (!state.hits.length) {
    box.innerHTML =
      '<div class="card" style="grid-column:1/-1"><p class="hint">Выберите сборку и введите запрос. Показанные моды совместимы с версией и загрузчиком сборки.</p></div>';
    return;
  }
  box.innerHTML = state.hits
    .map(
      (hit) => `
      <article class="card mod-card">
        <div class="mod-head">
          ${
            hit.icon_url
              ? `<img class="mod-icon" src="${esc(hit.icon_url)}" alt="">`
              : `<div class="mod-icon">${initial(hit.title)}</div>`
          }
          <div>
            <div class="mod-title">${esc(hit.title)}</div>
            <div class="mod-author">${esc(hit.author || hit.slug)}</div>
          </div>
        </div>
        <p class="mod-desc">${esc(hit.description || "")}</p>
        <div class="mod-foot">
          <span>${fmt(hit.downloads)} загрузок</span>
          <div class="row">
            <button class="ghost-btn" data-action="versions" data-id="${esc(hit.project_id)}">Версии</button>
            <button class="primary-btn" data-action="install" data-id="${esc(hit.project_id)}">Установить</button>
          </div>
        </div>
        ${versionListHtml(hit)}
      </article>`
    )
    .join("");
}

function renderInstalled() {
  const box = byId("installed-mods");
  if (!state.installed.length) {
    box.innerHTML = '<p class="hint">В этой сборке пока нет модов, установленных через Fluffy.</p>';
    return;
  }
  box.innerHTML = state.installed
    .map((mod) => {
      const update = state.updates.find((item) => item.project_id === mod.project_id);
      const badge = update && update.update_available ? '<span class="badge warn">обновление</span>' : "";
      const error = update && update.error ? " • " + esc(update.error) : "";
      const tracked = Boolean(mod.project_id);
      const sub = (tracked ? esc(mod.version_number) : "файл в mods") + " • " + esc(mod.filename) + error;
      return `
        <div class="list-row">
          <div class="list-main">
            <div class="list-title">${esc(mod.title)} ${badge}</div>
            <div class="list-sub">${sub}</div>
          </div>
          <div class="row">
            ${
              update && update.update_available && tracked
                ? `<button class="ghost-btn" data-action="update-mod" data-id="${esc(mod.project_id)}">Обновить</button>`
                : ""
            }
            ${
              tracked
                ? `<button class="ghost-btn" data-action="uninstall" data-id="${esc(mod.project_id)}" data-instance="${esc(state.modsInstance)}">Удалить</button>`
                : `<button class="ghost-btn" data-action="remove-mod-file" data-instance="${esc(state.modsInstance)}" data-file="${esc(mod.filename)}">Удалить файл</button>`
            }
          </div>
        </div>`;
    })
    .join("");
}

function renderJavaList() {
  const box = byId("java-list");
  if (!state.java.length) {
    box.innerHTML = '<p class="hint">Java не найдена. Fluffy скачает Temurin JRE при первом запуске.</p>';
    return;
  }
  box.innerHTML = state.java
    .map(
      (java) => `
      <div class="list-row">
        <div class="list-main">
          <div class="list-title">Java ${esc(java.version)}</div>
          <div class="list-sub">${esc(java.path)}</div>
        </div>
        <button class="ghost-btn" data-action="use-java" data-path="${esc(java.path)}">Использовать</button>
      </div>`
    )
    .join("");
}

function renderJavaInstanceOptions() {
  const select = byId("java-instance");
  if (!select) return;
  const current = select.value || (activeInstance() && activeInstance().id) || "";
  const list = (state.boot && state.boot.instances) || [];
  select.innerHTML = list.map((inst) => `<option value="${esc(inst.id)}">${esc(inst.name)}</option>`).join("");
  if (Array.from(select.options).some((option) => option.value === current)) {
    select.value = current;
  }
}

function syncSettingsForm() {
  if (!state.boot) return;
  const settings = state.boot.settings;
  const themeSelect = byId("set-theme");
  themeSelect.innerHTML = THEMES.map(
    (theme) => `<option value="${esc(theme.id)}">${esc(theme.name)}</option>`
  ).join("");
  const normalizedTheme =
    settings.theme === "dark" ? "mono" : settings.theme === "light" ? "light" : settings.theme;
  themeSelect.value = THEMES.some((t) => t.id === normalizedTheme)
    ? normalizedTheme
    : "mono";
  const customBlock = byId("custom-theme-block");
  if (customBlock) customBlock.hidden = themeSelect.value !== "custom";
  const accentInput = byId("set-accent-color");
  if (accentInput) accentInput.value = settings.accent_color || "#a855f7";
  const customMode = byId("set-custom-mode");
  if (customMode) customMode.value = settings.custom_mode || "dark";
  /* Своё фото хранится как data:image/…base64 — в поле это выглядит мусором.
   * Показываем заглушку, а сохранённый фон не теряем. */
  const bgInput = byId("set-bg");
  const storedBg = settings.background || "";
  const storedFile = storedBg.startsWith("data:");
  bgInput.value = storedFile ? "" : storedBg;
  bgInput.placeholder = storedFile
    ? "Файл загружен с компьютера (фото или GIF)"
    : "https://…/background.jpg или .gif";
  bgInput.dataset.stored = storedFile ? "1" : "";
  byId("set-bg-dim").value = settings.background_dim;
  byId("bg-dim-value").textContent = String(settings.background_dim);
  const transparency = applyTransparency(settings.ui_transparency);
  byId("set-ui-opacity").value = transparency;
  byId("ui-opacity-value").textContent = String(transparency);
  const textDarken = applyTextDarken(settings.text_darken);
  byId("set-text-darken").value = textDarken;
  byId("text-darken-value").textContent = String(textDarken);
  byId("set-auto-update").checked = Boolean(settings.auto_update_mods);
  const autostartCb = byId("set-autostart");
  if (autostartCb) autostartCb.checked = Boolean(settings.autostart);
  const updInput = byId("set-update-endpoint");
  if (updInput) updInput.value = settings.update_endpoint || "";
  const autoCheckCb = byId("set-auto-check-updates");
  if (autoCheckCb) autoCheckCb.checked = Boolean(settings.auto_check_updates);
  const discordEnabledCb = byId("set-discord-enabled");
  if (discordEnabledCb) discordEnabledCb.checked = Boolean(settings.discord_rpc_enabled);
  const discordClientIdInput = byId("set-discord-client-id");
  if (discordClientIdInput) discordClientIdInput.value = settings.discord_client_id || "";
  const msClientIdInput = byId("set-ms-client-id");
  if (msClientIdInput) msClientIdInput.value = settings.microsoft_client_id || "";
  const cfKeyInput = byId("set-cf-key");
  if (cfKeyInput) cfKeyInput.value = settings.curseforge_api_key || "";

  byId("accounts-list").innerHTML = (state.boot.accounts || [])
    .map((account) => {
      const active = state.boot.active_account === account.uuid;
      return `
        <div class="list-row">
          <div class="list-main">
            <div class="list-title">${esc(account.username)} ${active ? '<span class="badge">активен</span>' : ""}</div>
            <div class="list-sub">${esc(account.kind)} • ${esc(account.uuid)}</div>
          </div>
          <div class="row">
            ${active ? "" : `<button class="ghost-btn" data-action="select-account" data-id="${esc(account.uuid)}">Выбрать</button>`}
            <button class="ghost-btn" data-action="remove-account" data-id="${esc(account.uuid)}">Удалить</button>
          </div>
        </div>`;
    })
    .join("") || '<p class="hint">Аккаунтов пока нет.</p>';

  byId("about-version").textContent = "v" + state.boot.version;
  byId("about-data").textContent = state.boot.data_dir;
  byId("about-ua").textContent = state.boot.user_agent;
  byId("footer-version").textContent = state.boot.version;

  renderJavaInstanceOptions();
  const selected = instanceById(byId("java-instance").value);
  byId("java-path").value = selected && selected.java_path ? selected.java_path : "";
}

/* --------------------------------- Данные --------------------------------- */

async function refresh() {
  state.boot = await invoke("get_bootstrap");
  const list = state.boot.instances || [];
  if (!state.modsInstance || !list.some((inst) => inst.id === state.modsInstance)) {
    state.modsInstance = (activeInstance() && activeInstance().id) || (list[0] && list[0].id) || null;
  }
  applyAppearance();
  renderSidebar();
  renderInstances();
  renderModsInstanceOptions();
  syncSettingsForm();
}

async function loadInstalled() {
  const inst = instanceById(state.modsInstance);
  if (!inst) {
    state.installed = [];
    renderInstalled();
    return;
  }
  try {
    state.installed = await invoke("list_installed_mods", { instanceId: inst.id });
  } catch (error) {
    state.installed = [];
    toast(String(error), "error");
  }
  renderInstalled();
  if (activeInstance()) loadActiveMods();
}

async function searchMods() {
  const query = byId("mod-search").value.trim();
  const contentType = state.modsContentType || "mod";
  state.searching = true;
  renderModResults();
  try {
    if (state.catalogProvider === "curseforge") {
      state.hits = await invoke("search_curseforge_mods", {
        mcVersion: state.modsMcVersion,
        loader: state.modsLoader,
        query,
        offset: 0,
        limit: 24,
        contentType,
      });
    } else {
      state.hits = await invoke("search_mods", {
        mcVersion: state.modsMcVersion,
        loader: state.modsLoader,
        query,
        offset: 0,
        limit: 24,
        projectType: contentType,
      });
    }
  } catch (error) {
    state.hits = [];
    toast(String(error), "error");
  } finally {
    state.searching = false;
    renderModResults();
  }
}

const COMMON_MC_VERSIONS = ["26.2", "1.21.1", "1.20.6", "1.20.4", "1.20.1", "1.19.4", "1.19.2", "1.18.2", "1.17.1", "1.16.5", "1.12.2"];

function syncModsMcVersionSelect() {
  const select = byId("mods-mc-version");
  if (!select) return;
  const list = state.mcVersions.length
    ? state.mcVersions.filter((v) => !isSnapshotKind(v.kind)).map((v) => v.id)
    : COMMON_MC_VERSIONS;
  select.innerHTML = list
    .map((v) => `<option value="${esc(v)}">${esc(v)}</option>`)
    .join("");
  const current = state.modsMcVersion || select.value;
  if (list.includes(current)) {
    select.value = current;
  } else if (list.length) {
    state.modsMcVersion = list[0];
    select.value = state.modsMcVersion;
  }
}

function syncModsLoaderSelect() {
  const select = byId("mods-loader");
  if (!select) return;
  if (Array.from(select.options).some((o) => o.value === state.modsLoader)) {
    select.value = state.modsLoader;
  }
}

async function ensureModsInstance(mcVersion, loader) {
  const mv = mcVersion || state.modsMcVersion || "1.21.1";
  const ld = loader || state.modsLoader || "fabric";
  const list = (state.boot && state.boot.instances) || [];
  const found = list.find((i) => i.mc_version === mv && i.loader === ld);
  if (found) {
    state.modsInstance = found.id;
    return found;
  }
  // Fetch loader version.
  let loaderVersion = "";
  try {
    const versions = await invoke("list_loader_versions", { mcVersion: mv, loader: ld });
    if (Array.isArray(versions) && versions.length) loaderVersion = versions[0];
  } catch (error) {
    /* fallback */
  }
  if (!loaderVersion) {
    loaderVersion = { fabric: "0.16.9", quilt: "0.27.1", forge: "52.0.28", neoforge: "21.1.66" }[ld] || "";
  }
  try {
    await invoke("create_instance", {
      req: {
        name: "Моя сборка " + mv,
        mc_version: mv,
        loader: ld,
        loader_version: loaderVersion,
        memory_mb: 4096,
        aikar_flags: true,
        java_path: null,
      },
    });
    await refresh();
    const created = (state.boot && state.boot.instances || []).slice(-1)[0];
    if (created) {
      state.modsInstance = created.id;
      return created;
    }
  } catch (error) {
    toast(String(error), "error");
  }
  return null;
}

async function createModpackInstance(mcVersion, loader, name, iconUrl) {
  const mv = mcVersion || state.modsMcVersion || "1.21.1";
  const ld = loader || state.modsLoader || "fabric";
  let loaderVersion = "";
  try {
    const versions = await invoke("list_loader_versions", { mcVersion: mv, loader: ld });
    if (Array.isArray(versions) && versions.length) loaderVersion = versions[0];
  } catch (error) {
    /* fallback */
  }
  if (!loaderVersion) {
    loaderVersion = { fabric: "0.16.9", quilt: "0.27.1", forge: "52.0.28", neoforge: "21.1.66" }[ld] || "";
  }
  try {
    const created = await invoke("create_instance", {
      req: {
        name: name || "Моя сборка " + mv,
        mc_version: mv,
        loader: ld,
        loader_version: loaderVersion,
        memory_mb: 4096,
        aikar_flags: true,
        java_path: null,
        icon_url: iconUrl || null,
      },
    });
    await refresh();
    state.modsInstance = created.id;
    return created;
  } catch (error) {
    toast(String(error), "error");
    return null;
  }
}

async function loadModsView() {
  syncModsProviderButtons();
  syncModsContentTypeButtons();
  syncModsMcVersionSelect();
  syncModsLoaderSelect();
  // Не создаём сборку автоматически при переключении версий — только ищем уже существующую.
  let inst = (state.boot && state.boot.instances || []).find(
    (i) => i.mc_version === state.modsMcVersion && i.loader === state.modsLoader
  );
  if (!inst) inst = instanceById(state.modsInstance);
  if (inst && (inst.mc_version !== state.modsMcVersion || inst.loader !== state.modsLoader)) inst = null;
  state.modsInstance = inst ? inst.id : null;
  renderModsInstanceOptions();
  const hint = byId("mods-hint");
  if (!inst) {
    hint.textContent = "Создайте сборку, чтобы ставить моды.";
  } else if (!MODDED.includes(inst.loader)) {
    hint.textContent =
      "Vanilla не поддерживает моды. Создайте сборку с Fabric, Quilt, Forge или NeoForge.";
  } else {
    const typeLabel = { mod: "моды", modpack: "сборки", resourcepack: "текстурпаки", datapack: "датапаки" }[state.modsContentType || "mod"] || "моды";
    hint.textContent = "Minecraft " + state.modsMcVersion + " • " + loaderLabel(state.modsLoader) + ". Ищем: " + typeLabel + ".";
  }
  await loadInstalled();
  if (!state.hits.length) await searchMods();
}

async function saveSettings(patch) {
  if (!state.boot) return;
  const next = Object.assign({}, state.boot.settings, patch);
  try {
    state.boot.settings = await invoke("save_settings", { settings: next });
    applyAppearance();
    syncSettingsForm();
  } catch (error) {
    toast(String(error), "error");
  }
}

/* ------------------------------- Действия --------------------------------- */

async function repairInstance(id) {
  const inst = instanceById(id) || activeInstance();
  if (!inst) return;
  state.progressFor = inst.id;
  state.progress = { stage: "install", text: "Проверяю файлы…", percent: 0, current: 0, total: 0 };
  paintProgress();
  try {
    await invoke("repair_instance", { id: inst.id });
    toast("Сборка проверена: недостающие файлы скачаны.");
    await loadActiveMods();
    refreshActiveWorkspace();
  } catch (error) {
    state.progress = { stage: "error", text: String(error), percent: 0, current: 0, total: 0 };
    paintProgress();
    toast(String(error), "error");
  } finally {
    state.progressFor = null;
  }
}

async function explainCrash(id) {
  const inst = instanceById(id) || activeInstance();
  if (!inst) return;
  try {
    const hints = await invoke("explain_crash", { instanceId: inst.id });
    const box = byId("crash-hints");
    if (box) {
      box.innerHTML = hints.length
        ? hints
            .map(
              (hint) => `
            <div class="list-row">
              <div class="list-main">
                <div class="list-title">${esc(hint.title)}</div>
                <div class="list-sub break">${esc(hint.detail)}</div>
              </div>
            </div>`
            )
            .join("")
        : '<div class="panel-empty">Причин не нашёл.</div>';
    }
    const dialog = byId("crash-dialog");
    if (dialog && !dialog.open) dialog.showModal();
  } catch (error) {
    toast(String(error), "error");
  }
}

async function installJava() {
  const select = byId("java-instance");
  const inst = (select && select.value && instanceById(select.value)) || activeInstance();
  if (!inst) {
    toast("Сначала создайте сборку.", "warn");
    return;
  }
  state.progressFor = inst.id;
  state.progress = { stage: "install", text: "Скачиваю Java…", percent: 0, current: 0, total: 0 };
  paintProgress();
  try {
    const message = await invoke("install_java", { instanceId: inst.id });
    toast(message);
    await detectJava();
  } catch (error) {
    state.progress = { stage: "error", text: String(error), percent: 0, current: 0, total: 0 };
    paintProgress();
    toast(String(error), "error");
  } finally {
    state.progressFor = null;
  }
}

async function playInstance(id, target) {
  if (!state.boot.active_account) {
    toast("Сначала добавьте аккаунт в настройках.", "error");
    showView("settings");
    return;
  }
  state.progressFor = id;
  state.progress = { stage: "start", text: "Подготовка…", percent: 0, current: 0, total: 0 };
  paintProgress();
  try {
    const pid = await invoke("launch_instance", { id, target: target || null });
    state.boot.running[id] = pid;
    toast("Minecraft запускается.");
    renderSidebar();
    renderInstances();
  } catch (error) {
    state.progress = { stage: "error", text: String(error), percent: 0, current: 0, total: 0 };
    paintProgress();
    toast(String(error), "error");
    refreshRunning();
  }
}

async function stopInstance(id) {
  try {
    await invoke("stop_instance", { id });
    delete state.boot.running[id];
    toast("Игра остановлена.");
    renderSidebar();
    renderInstances();
  } catch (error) {
    toast(String(error), "error");
  }
}

async function deleteInstance(id) {
  const inst = instanceById(id);
  if (!inst) return;
  if (!window.confirm("Удалить сборку «" + inst.name + "»? Папка сборки тоже будет удалена.")) {
    return;
  }
  try {
    await invoke("delete_instance", { id });
    toast("Сборка удалена.");
    await refresh();
  } catch (error) {
    toast(String(error), "error");
  }
}

async function installMod(projectId, versionId) {
  const contentType = state.modsContentType || "mod";
  const isModpack = contentType === "modpack";
  const hit = (state.hits || []).find((h) => h.project_id === projectId);
  const modpackTitle = hit && hit.title ? hit.title : "Сборка " + (state.modsMcVersion || "1.21.1");
  const modpackIcon = hit && hit.icon_url ? hit.icon_url : null;
  let inst = instanceById(state.modsInstance);
  if (isModpack) {
    // Сборка создаётся автоматически при установке из каталога:
    // имя и аватар берутся из карточки модпака.
    inst = await createModpackInstance(state.modsMcVersion, state.modsLoader, modpackTitle, modpackIcon);
  }
  if (!inst) {
    toast("Сначала создайте сборку с выбранной версией и загрузчиком.", "warn");
    return;
  }
  if (inst.mc_version !== state.modsMcVersion || inst.loader !== state.modsLoader) {
    toast("Сначала создайте сборку с выбранной версией и загрузчиком.", "warn");
    return;
  }
  state.modsInstance = inst.id;
  if (isModpack) {
    state.progressFor = inst.id;
    state.progress = { stage: "install", text: "Установка сборки…", percent: 0, current: 0, total: 0 };
    paintProgress();
  }
  try {
    if (state.catalogProvider === "curseforge") {
      await invoke("install_curseforge_content", {
        instanceId: inst.id,
        modId: Number(projectId),
        contentType,
        versionId: versionId || null,
      });
    } else {
      await invoke("install_modrinth_content", {
        instanceId: inst.id,
        projectId,
        contentType,
        versionId: versionId || null,
      });
    }
    toast("Установлено: " + (isModpack ? modpackTitle : (hit && hit.title ? hit.title : "мод")) + ".");
    if (isModpack) {
      await refresh();
    } else {
      await loadInstalled();
    }
  } catch (error) {
    toast(String(error), "error");
    if (isModpack) {
      state.progress = { stage: "error", text: String(error), percent: 0, current: 0, total: 0 };
      paintProgress();
    }
  } finally {
    if (isModpack) state.progressFor = null;
  }
}

async function uninstallMod(projectId, instanceId) {
  const inst = instanceById(instanceId || state.modsInstance);
  if (!inst) return;
  try {
    await invoke("uninstall_mod", { instanceId: inst.id, projectId });
    toast("Мод удалён.");
    state.updates = state.updates.filter((item) => item.project_id !== projectId);
    await loadInstalled();
  } catch (error) {
    toast(String(error), "error");
  }
}

/** Удаление jar, у которого нет записи в fluffy-mods.json. */
async function removeModFile(instanceId, filename) {
  const inst = instanceById(instanceId || state.modsInstance);
  if (!inst || !filename) return;
  try {
    await invoke("remove_mod_file", { instanceId: inst.id, filename });
    toast("Мод удалён.");
    await loadInstalled();
  } catch (error) {
    toast(String(error), "error");
  }
}

/** Включает или отключает мод в активной сборке переименованием файла. */
async function toggleMod(instanceId, filename, enable) {
  const inst = instanceById(instanceId) || activeInstance();
  if (!inst || !filename) return;
  try {
    await invoke("set_mod_enabled", {
      instanceId: inst.id,
      filename,
      enabled: Boolean(enable),
    });
    toast(enable ? "Мод включён." : "Мод отключён.");
    await loadActiveMods();
  } catch (error) {
    toast(String(error), "error");
  }
}

/** Установка мода из каталога в активную сборку. */
async function installModHere(projectId) {
  const inst = activeInstance();
  if (!inst) return;
  try {
    if (state.catalogProvider === "curseforge") {
      await invoke("install_curseforge_mod", { instanceId: inst.id, modId: Number(projectId) });
    } else {
      await invoke("install_mod", { instanceId: inst.id, projectId, versionId: null });
    }
    toast("Мод установлен.");
    await loadActiveMods();
    refreshActiveWorkspace();
  } catch (error) {
    toast(String(error), "error");
  }
}

/** Ставит последнюю версию мода, уже установленного в активной сборке. */
async function updateModHere(projectId) {
  const inst = activeInstance();
  if (!inst) return;
  try {
    await invoke("install_mod", { instanceId: inst.id, projectId, versionId: null });
    toast("Мод обновлён.");
    await loadActiveMods();
    refreshActiveWorkspace();
  } catch (error) {
    toast(String(error), "error");
  }
}

async function checkUpdatesHere() {
  const inst = activeInstance();
  if (!inst) return;
  toast("Проверяю обновления…");
  try {
    state.updates = await invoke("check_mod_updates", { instanceId: inst.id });
    const available = state.updates.filter((item) => item.update_available).length;
    toast(available ? "Доступно обновлений: " + available : "Все моды актуальны.");
    refreshActiveWorkspace();
  } catch (error) {
    toast(String(error), "error");
  }
}

function openShotDialog(path, filename) {
  const dialog = byId("shot-dialog");
  if (!dialog || !path) return;
  state.openShot = filename || null;
  byId("shot-image").src = convertFileSrc(path);
  byId("shot-name").textContent = filename || "";
  dialog.showModal();
}

async function deleteShot(filename) {
  const inst = activeInstance();
  if (!inst || !filename) return;
  try {
    await invoke("delete_screenshot", { instanceId: inst.id, filename });
    const dialog = byId("shot-dialog");
    if (dialog && dialog.open) dialog.close();
    toast("Скриншот удалён.");
    await loadShots(inst);
  } catch (error) {
    toast(String(error), "error");
  }
}

async function copyInstLog() {
  const text = state.instLog.join("\n");
  if (!text) return;
  try {
    await navigator.clipboard.writeText(text);
    toast("Лог скопирован.");
  } catch (error) {
    toast("Не удалось скопировать: " + String(error), "error");
  }
}

async function checkUpdates() {
  const inst = instanceById(state.modsInstance);
  if (!inst) return;
  const button = byId("btn-check-updates");
  button.disabled = true;
  try {
    state.updates = await invoke("check_mod_updates", { instanceId: inst.id });
    renderInstalled();
    const count = state.updates.filter((item) => item.update_available).length;
    const applied = state.updates.filter((item) => item.applied).length;
    if (applied > 0) toast("Обновлено модов: " + applied);
    else if (count > 0) toast("Доступно обновлений: " + count, "warn");
    else toast("Все моды актуальны.");
  } catch (error) {
    toast(String(error), "error");
  } finally {
    button.disabled = false;
  }
}

async function toggleVersions(projectId) {
  if (state.expanded.has(projectId)) {
    state.expanded.delete(projectId);
    renderModResults();
    return;
  }
  const inst = instanceById(state.modsInstance);
  if (!inst) return;
  state.expanded.add(projectId);
  if (!state.versions[projectId]) {
    state.versions[projectId] = "loading";
    renderModResults();
    try {
      const contentType = state.modsContentType || "mod";
      if (state.catalogProvider === "curseforge") {
        state.versions[projectId] = await invoke("list_curseforge_versions", {
          instanceId: inst.id,
          modId: Number(projectId),
          contentType,
        });
      } else {
        state.versions[projectId] = await invoke("list_mod_versions", {
          instanceId: inst.id,
          projectId,
          applyLoader: (contentType === "mod" || contentType === "modpack"),
        });
      }
    } catch (error) {
      delete state.versions[projectId];
      state.expanded.delete(projectId);
      toast(String(error), "error");
    }
  }
  renderModResults();
  return;
}

async function importMrpack() {
  const inst = instanceById(state.modsInstance);
  if (!inst) {
    toast("Сначала выберите сборку.", "warn");
    return;
  }
  const url = byId("mrpack-url").value.trim();
  if (!url) {
    toast("Вставьте ссылку на .mrpack.", "warn");
    return;
  }
  const button = byId("btn-import-mrpack");
  button.disabled = true;
  state.progressFor = inst.id;
  state.progress = { stage: "install", text: "Установка модпака…", percent: 0, current: 0, total: 0 };
  paintProgress();
  try {
    await invoke("install_modpack", { instanceId: inst.id, url });
    byId("mrpack-url").value = "";
    toast("Модпак установлен.");
    await refresh();
  } catch (error) {
    toast(String(error), "error");
  } finally {
    button.disabled = false;
  }
}

async function detectJava() {
  const button = byId("btn-detect-java");
  button.disabled = true;
  try {
    state.java = await invoke("detect_java");
    renderJavaList();
    if (!state.java.length) {
      toast("Java не найдена — Fluffy скачает Temurin сама.", "warn");
    } else {
      toast("Найдено Java: " + state.java.length);
    }
  } catch (error) {
    toast(String(error), "error");
  } finally {
    button.disabled = false;
  }
}

async function saveInstanceJava() {
  const id = byId("java-instance").value;
  if (!id) {
    toast("Сначала создайте сборку.", "warn");
    return;
  }
  const value = byId("java-path").value.trim();
  try {
    await invoke("set_instance_java", { id, javaPath: value || null });
    toast("Java для сборки сохранена.");
    await refresh();
  } catch (error) {
    toast(String(error), "error");
  }
}

/* Загрузка полного списка версий Minecraft с серверов Mojang. */
async function loadMinecraftVersions() {
  if (!invoke) return;
  try {
    const versions = await invoke("list_minecraft_versions");
    if (!Array.isArray(versions) || !versions.length) return;
    state.mcVersions = versions.map((v) => ({
      id: String(v.id || v),
      kind: String(v.kind || "release"),
    }));
    renderMcVersions();
    syncModsMcVersionSelect();
  } catch (error) {
    /* Оставляем статический список как запасной. */
  }
}

/** Рисует каталог версий Minecraft в диалоге сборки. */
function isSnapshotKind(kind) {
  return kind === "snapshot" || kind === "old_beta" || kind === "old_alpha";
}

function renderMcVersions() {
  const box = byId("mc-version-list");
  if (!box) return;
  const selected = byId("f-mc") ? byId("f-mc").value.trim() : "";
  const filter = state.mcFilter.trim().toLowerCase();
  const showSnapshots = state.mcSnapshots;
  let items = state.mcVersions.length
    ? state.mcVersions
    : [];
  if (!showSnapshots) {
    items = items.filter((v) => !isSnapshotKind(v.kind));
  }
  if (filter) {
    items = items.filter((v) => v.id.toLowerCase().includes(filter));
  }
  if (!items.length) {
    box.innerHTML = '<div class="panel-empty" style="grid-column:1/-1">Нет версий.</div>';
    return;
  }
  box.innerHTML = items
    .map(
      (v) =>
        `<button type="button" class="mc-version-btn${v.id === selected ? " active" : ""}${isSnapshotKind(v.kind) ? " snapshot" : ""}"
                data-action="pick-mc-version" data-version="${esc(v.id)}">${esc(v.id)}</button>`
    )
    .join("");
  const btn = byId("mc-snapshots");
  if (btn) btn.textContent = showSnapshots ? "Скрыть снапшоты" : "Снапшоты";
}

/* -------------------------------- Диалог ---------------------------------- */

function openInstanceDialog(inst) {
  state.editingId = inst ? inst.id : null;
  byId("instance-dialog-title").textContent = inst ? "Настройки сборки" : "Новая сборка";
  byId("f-name").value = inst ? inst.name : "";
  byId("f-mc").value = inst ? inst.mc_version : "1.21.1";
  state.mcFilter = "";
  state.mcSnapshots = false;
  const mcFilter = byId("mc-filter");
  if (mcFilter) mcFilter.value = "";
  byId("f-loader").value = inst ? inst.loader : "fabric";
  // Для новой сборки версию загрузчика подставит loadLoaderVersions().
  byId("f-loader-version").value = inst ? inst.loader_version : "";
  byId("f-loader-version").dataset.auto = "";
  const memory = inst ? inst.memory_mb : 4096;
  byId("f-memory").value = String(memory);
  byId("f-memory-label").textContent = memoryLabel(memory);
  byId("f-aikar").checked = inst ? Boolean(inst.aikar_flags) : true;
  byId("f-java").value = inst && inst.java_path ? inst.java_path : "";
  byId("f-mc").disabled = Boolean(inst);
  byId("f-loader").disabled = Boolean(inst);
  byId("f-loader-version").disabled = Boolean(inst) || byId("f-loader").value === "vanilla";
  byId("btn-submit-instance").textContent = inst ? "Сохранить" : "Создать";
  renderMcVersions();
  if (!state.mcVersions.length) {
    loadMinecraftVersions().then(() => renderMcVersions());
  }
  byId("instance-dialog").showModal();
  loadLoaderVersions();
}

async function submitInstance(event) {
  event.preventDefault();
  const name = byId("f-name").value.trim();
  const memory = Number(byId("f-memory").value) || 4096;
  const javaPath = byId("f-java").value.trim();

  if (state.editingId) {
    try {
      await invoke("update_instance", {
        req: {
          id: state.editingId,
          name,
          memory_mb: memory,
          aikar_flags: byId("f-aikar").checked,
          java_path: javaPath || null,
        },
      });
      byId("instance-dialog").close();
      toast("Сборка сохранена.");
      await refresh();
    } catch (error) {
      toast(String(error), "error");
    }
    return;
  }

  const loader = byId("f-loader").value;
  const payload = {
    name,
    mc_version: byId("f-mc").value.trim(),
    loader,
    loader_version: loader === "vanilla" ? "" : byId("f-loader-version").value.trim(),
    memory_mb: memory,
    aikar_flags: byId("f-aikar").checked,
    java_path: javaPath || null,
  };

  try {
    await invoke("create_instance", { req: payload });
    byId("instance-dialog").close();
    toast("Сборка создана.");
    await refresh();
    showView("instances");
  } catch (error) {
    toast(String(error), "error");
  }
}

/* --------------------------------- Навигация ------------------------------ */

function showView(view) {
  state.view = view;
  document.querySelectorAll(".view").forEach((section) => {
    section.hidden = section.id !== "view-" + view;
  });
  document.querySelectorAll("[data-view]").forEach((button) => {
    button.classList.toggle("active", button.dataset.view === view);
  });
  if (view === "mods") loadModsView();
  if (view === "settings") syncSettingsForm();
}

/* ---------------------------------- Старт --------------------------------- */

function bindUi() {
  document.querySelectorAll("[data-view]").forEach((button) => {
    button.addEventListener("click", () => showView(button.dataset.view));
  });

  /* Все ссылки http(s) открываем в браузере, а не внутри окна Fluffy. */
  document.addEventListener("click", (event) => {
    const link = event.target && event.target.closest ? event.target.closest("a[href]") : null;
    if (!link) return;
    const href = link.getAttribute("href") || "";
    if (!/^https?:\/\//i.test(href)) return;
    event.preventDefault();
    openExternal(href);
  });

  const openDiscord = byId("btn-open-discord");
  if (openDiscord) {
    openDiscord.addEventListener("click", () => openExternal("https://discord.gg/KY776V9HWg"));
  }

  /* Правый клик: вместо меню браузера — своё меню сборки в стиле Fluffy.
   * В полях ввода оставляем обычное меню, чтобы работали копирование и вставка. */
  document.addEventListener("contextmenu", (event) => {
    const el = event.target && event.target.closest ? event.target.closest(".instance-card, .side-item") : null;
    const editable = event.target && event.target.closest ? event.target.closest("input, textarea, [contenteditable='true']") : null;
    if (!el && editable) return;
    event.preventDefault();
    if (!el) {
      hideCtxMenu();
      return;
    }
    const inst = instanceById(el.dataset.id);
    if (!inst) {
      hideCtxMenu();
      return;
    }
    showCtxMenu(event.clientX, event.clientY, inst);
  });

  document.addEventListener("pointerdown", (event) => {
    const menu = byId("ctx-menu");
    if (menu && !menu.hidden && !menu.contains(event.target)) hideCtxMenu();
  });

  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape") hideCtxMenu();
  });

  window.addEventListener("blur", hideCtxMenu);

  ["btn-new-instance", "btn-new-instance-2", "btn-first-instance"].forEach((id) => {
    const button = byId(id);
    if (button) button.addEventListener("click", () => openInstanceDialog(null));
  });

  byId("instance-form").addEventListener("submit", submitInstance);
  byId("btn-cancel-instance").addEventListener("click", () => byId("instance-dialog").close());

  const mcSnapshotsBtn = byId("mc-snapshots");
  if (mcSnapshotsBtn) {
    mcSnapshotsBtn.addEventListener("click", () => {
      state.mcSnapshots = !state.mcSnapshots;
      renderMcVersions();
    });
  }
  const mcFilterInput = byId("mc-filter");
  if (mcFilterInput) {
    mcFilterInput.addEventListener("input", () => {
      state.mcFilter = mcFilterInput.value;
      renderMcVersions();
    });
  }

  byId("f-loader").addEventListener("change", () => {
    const loader = byId("f-loader").value;
    const input = byId("f-loader-version");
    if (state.editingId) return;
    if (loader === "vanilla") {
      input.value = "";
      input.disabled = true;
    } else {
      input.disabled = false;
      if (!input.value) input.value = LOADER_DEFAULTS[loader] || "";
    }
    input.dataset.auto = "";
    loadLoaderVersions();
  });

  byId("f-memory").addEventListener("input", (event) => {
    byId("f-memory-label").textContent = memoryLabel(event.target.value);
  });

  byId("mods-instance").addEventListener("change", async (event) => {
    state.modsInstance = event.target.value;
    state.hits = [];
    state.installed = [];
    state.updates = [];
    state.expanded.clear();
    state.versions = {};
    await loadModsView();
  });

  const modsMcSelect = byId("mods-mc-version");
  if (modsMcSelect) {
    modsMcSelect.addEventListener("change", async (event) => {
      state.modsMcVersion = event.target.value;
      state.hits = [];
      state.expanded.clear();
      state.versions = {};
      await loadModsView();
    });
  }
  const modsLoaderSelect = byId("mods-loader");
  if (modsLoaderSelect) {
    modsLoaderSelect.addEventListener("change", async (event) => {
      state.modsLoader = event.target.value;
      state.hits = [];
      state.expanded.clear();
      state.versions = {};
      await loadModsView();
    });
  }

  byId("btn-search").addEventListener("click", searchMods);
  byId("mod-search").addEventListener("keydown", (event) => {
    if (event.key === "Enter") searchMods();
  });
  let debounce = null;
  byId("mod-search").addEventListener("input", () => {
    clearTimeout(debounce);
    debounce = setTimeout(() => {
      if (byId("mod-search").value.trim().length !== 1) searchMods();
    }, 420);
  });

  byId("btn-check-updates").addEventListener("click", checkUpdates);
  byId("btn-import-mrpack").addEventListener("click", importMrpack);

  const btnCheckMc = byId("btn-check-mc");
  if (btnCheckMc) {
    btnCheckMc.addEventListener("click", async () => {
      try {
        const v = await invoke("latest_mc_version");
        byId("mc-latest").textContent = "Последняя release-версия Minecraft: " + v;
      } catch (e) {
        toast(String(e), "error");
      }
    });
  }

  byId("btn-theme").addEventListener("click", async () => {
    const current = state.boot.settings.theme;
    const next = current === "light" ? "mono" : "light";
    await saveSettings({ theme: next });
  });

  byId("btn-add-account").addEventListener("click", async () => {
    const username = byId("account-name").value.trim();
    if (!username) {
      toast("Введите ник.", "warn");
      return;
    }
    try {
      await invoke("add_offline_account", { username });
      byId("account-name").value = "";
      await refresh();
      toast("Аккаунт добавлен.");
    } catch (error) {
      toast(String(error), "error");
    }
  });

  byId("account-name").addEventListener("keydown", (event) => {
    if (event.key === "Enter") byId("btn-add-account").click();
  });

  byId("btn-microsoft").addEventListener("click", async () => {
    const box = byId("ms-code-box");
    if (box) { box.hidden = true; box.innerHTML = ""; }
    try {
      toast("Запрос кода для входа Microsoft…");
      await invoke("microsoft_login");
      if (box) { box.hidden = true; box.innerHTML = ""; }
      await refresh();
      toast("Вход Microsoft выполнен.");
    } catch (error) {
      if (box) { box.hidden = true; box.innerHTML = ""; }
      toast(String(error), "error");
    }
  });

  byId("set-theme").addEventListener("change", async (event) => {
    const value = event.target.value;
    const customBlock = byId("custom-theme-block");
    if (customBlock) customBlock.hidden = value !== "custom";
    await saveSettings({ theme: value });
  });

  const accentInput = byId("set-accent-color");
  if (accentInput) {
    accentInput.addEventListener("change", async (event) => {
      await saveSettings({ accent_color: event.target.value });
    });
  }
  const customMode = byId("set-custom-mode");
  if (customMode) {
    customMode.addEventListener("change", async (event) => {
      await saveSettings({ custom_mode: event.target.value });
    });
  }
  const bgFile = byId("set-bg-file");
  if (bgFile) {
    bgFile.addEventListener("change", async (event) => {
      const file = event.target.files && event.target.files[0];
      if (!file) return;
      if (file.size > 12 * 1024 * 1024) {
        toast("Файл больше 12 МБ — фон не сохранён.", "error");
        return;
      }
      const reader = new FileReader();
      reader.onload = async () => {
        const dataUrl = String(reader.result || "");
        byId("set-bg").value = dataUrl;
        await saveSettings({ background: dataUrl });
        toast("Фон установлен.");
      };
      reader.readAsDataURL(file);
    });
  }

  byId("set-bg-dim").addEventListener("input", (event) => {
    const value = Number(event.target.value) || 0;
    byId("bg-dim-value").textContent = String(value);
    document.documentElement.style.setProperty("--bg-dim", String(value / 100));
  });

  byId("set-ui-opacity").addEventListener("input", (event) => {
    const value = applyTransparency(event.target.value);
    byId("ui-opacity-value").textContent = String(value);
  });
  byId("set-ui-opacity").addEventListener("change", async (event) => {
    const value = applyTransparency(event.target.value);
    await saveSettings({ ui_transparency: value });
  });

  // Текст: во время движения ползунка — только предпросмотр, после отпускания — сохранение.
  byId("set-text-darken").addEventListener("input", (event) => {
    const value = applyTextDarken(event.target.value);
    byId("text-darken-value").textContent = String(value);
  });
  byId("set-text-darken").addEventListener("change", async (event) => {
    const value = applyTextDarken(event.target.value);
    await saveSettings({ text_darken: value });
  });

  byId("btn-save-bg").addEventListener("click", async () => {
    const typed = byId("set-bg").value.trim();
    const keepStored = !typed && byId("set-bg").dataset.stored === "1";
    await saveSettings({
      background: keepStored ? state.boot.settings.background : typed || null,
      background_dim: Number(byId("set-bg-dim").value) || 0,
      ui_transparency: Number(byId("set-ui-opacity").value) || 0,
    });
    toast("Фон сохранён.");
  });

  // Быстрый пресет: фон виден сильно, интерфейс — лёгкое стекло.
  byId("btn-bg-bright").addEventListener("click", () => {
    byId("set-bg-dim").value = "10";
    byId("bg-dim-value").textContent = "10";
    const value = applyTransparency(65);
    byId("set-ui-opacity").value = String(value);
    byId("ui-opacity-value").textContent = String(value);
    document.documentElement.style.setProperty("--bg-dim", "0.1");
    byId("btn-save-bg").click();
  });

  byId("btn-clear-bg").addEventListener("click", async () => {
    byId("set-bg").value = "";
    await saveSettings({ background: null });
    toast("Фон убран.");
  });

  byId("set-auto-update").addEventListener("change", async (event) => {
    await saveSettings({ auto_update_mods: event.target.checked });
  });
  const btnExport = byId("btn-export-settings");
  if (btnExport) {
    btnExport.addEventListener("click", async () => {
      try {
        const path = await invoke("export_settings");
        toast("Настройки экспортированы: " + path);
      } catch (e) {
        toast(String(e), "error");
      }
    });
  }

  const autostartCb = byId("set-autostart");
  if (autostartCb) {
    autostartCb.addEventListener("change", async (event) => {
      try {
        await invoke("set_autostart", { enabled: event.target.checked });
        await saveSettings({ autostart: event.target.checked });
      } catch (e) {
        toast(String(e), "error");
        autostartCb.checked = !event.target.checked;
      }
    });
  }
  const cfKey = byId("set-cf-key");
  if (cfKey) {
    cfKey.addEventListener("change", async (event) => {
      await saveSettings({ curseforge_api_key: event.target.value.trim() || null });
    });
  }
  const updEndpoint = byId("set-update-endpoint");
  if (updEndpoint) {
    updEndpoint.addEventListener("change", async (event) => {
      await saveSettings({ update_endpoint: event.target.value.trim() || null });
    });
  }
  const autoCheckCb = byId("set-auto-check-updates");
  if (autoCheckCb) {
    autoCheckCb.addEventListener("change", async (event) => {
      await saveSettings({ auto_check_updates: event.target.checked });
    });
  }
  const discordEnabledCb = byId("set-discord-enabled");
  if (discordEnabledCb) {
    discordEnabledCb.addEventListener("change", async (event) => {
      await saveSettings({ discord_rpc_enabled: event.target.checked, discord_rpc_chosen: true });
      try {
        const status = await invoke("discord_sync");
        const el = byId("discord-status");
        if (el) el.textContent = status;
      } catch (e) {
        const el = byId("discord-status");
        if (el) el.textContent = String(e);
      }
    });
  }
  const discordClientIdInput = byId("set-discord-client-id");
  if (discordClientIdInput) {
    discordClientIdInput.addEventListener("change", async (event) => {
      await saveSettings({ discord_client_id: event.target.value.trim() || null });
    });
  }
  const msClientIdInput = byId("set-ms-client-id");
  if (msClientIdInput) {
    msClientIdInput.addEventListener("change", async (event) => {
      await saveSettings({ microsoft_client_id: event.target.value.trim() || null });
    });
  }
  const btnDiscordConnect = byId("btn-discord-connect");
  if (btnDiscordConnect) {
    btnDiscordConnect.addEventListener("click", async () => {
      const el = byId("discord-status");
      if (el) el.textContent = "Подключаю…";
      try {
        const status = await invoke("discord_sync");
        if (el) el.textContent = status;
      } catch (e) {
        if (el) el.textContent = String(e);
      }
    });
  }
  const btnDiscordDisconnect = byId("btn-discord-disconnect");
  if (btnDiscordDisconnect) {
    btnDiscordDisconnect.addEventListener("click", async () => {
      try {
        await invoke("discord_disconnect");
        const el = byId("discord-status");
        if (el) el.textContent = "Отключено.";
      } catch (e) {
        toast(String(e), "error");
      }
    });
  }
  const btnCheckUpdate = byId("btn-check-update");
  if (btnCheckUpdate) {
    btnCheckUpdate.addEventListener("click", async () => {
      const status = byId("update-status");
      if (status) status.textContent = "Проверяю…";
      try {
        const endpoint = (byId("set-update-endpoint")?.value || "").trim() || null;
        const info = await invoke("check_update", { endpoint });
        if (!info) {
          if (status) status.textContent = "Обновлений нет.";
          const btn = byId("btn-install-update");
          if (btn) btn.hidden = true;
          hideUpdateBanner();
          return;
        }
        if (status) status.textContent = `Доступна версия ${info.version} (текущая ${info.current_version}).`;
        const btn = byId("btn-install-update");
        if (btn) btn.hidden = false;
        showUpdateBanner(info);
      } catch (e) {
        if (status) status.textContent = String(e);
        const btn = byId("btn-install-update");
        if (btn) btn.hidden = true;
      }
    });
  }
  const btnInstallUpdate = byId("btn-install-update");
  if (btnInstallUpdate) {
    btnInstallUpdate.addEventListener("click", () => installPendingUpdate(btnInstallUpdate));
  }
  const btnBannerInstall = byId("btn-update-install");
  if (btnBannerInstall) {
    btnBannerInstall.addEventListener("click", () => installPendingUpdate(btnBannerInstall));
  }
  const btnBannerLater = byId("btn-update-later");
  if (btnBannerLater) {
    btnBannerLater.addEventListener("click", hideUpdateBanner);
  }

  byId("btn-detect-java").addEventListener("click", detectJava);
  const btnInstallJava = byId("btn-install-java");
  if (btnInstallJava) btnInstallJava.addEventListener("click", installJava);
  byId("btn-save-java").addEventListener("click", saveInstanceJava);

  byId("java-instance").addEventListener("change", () => {
    const inst = instanceById(byId("java-instance").value);
    byId("java-path").value = inst && inst.java_path ? inst.java_path : "";
  });

  // Поиск по установленным модам: перерисовываем только строки, чтобы
  // не терять фокус и курсор в поле ввода.
  document.addEventListener("input", (event) => {
    const target = event.target;
    if (target && target.id === "inst-mod-filter") {
      state.modFilter = target.value;
      renderModRows();
    }
  });

  document.addEventListener("keydown", (event) => {
    const target = event.target;
    if (target && target.id === "catalog-query" && event.key === "Enter") {
      state.catalog.query = target.value.trim();
      loadCatalog(true);
    }
  });

  document.addEventListener("change", (event) => {
    const target = event.target;
    if (target && target.id === "catalog-sort") {
      state.catalog.sort = target.value;
      loadCatalog(true);
    }
  });

  document.addEventListener("click", (event) => {
    const target = event.target.closest("[data-action]");
    if (!target) return;
    hideCtxMenu();
    const action = target.dataset.action;
    const id = target.dataset.id;

    if (action === "play") playInstance(id);
    if (action === "stop") stopInstance(id);
    if (action === "delete") deleteInstance(id);
    if (action === "edit") openInstanceDialog(instanceById(id));
    if (action === "pick-mc-version") {
      const input = byId("f-mc");
      if (input) input.value = target.dataset.version || "";
      renderMcVersions();
      loadLoaderVersions();
    }
    if (action === "select") {
      state.boot.settings.last_instance = id;
      // Страница «Моды» следует за выбранной сборкой.
      state.modsInstance = id;
      // Выбор сборки открывает её рабочую область, а не старую вкладку.
      showView("instances");
      renderSidebar();
      renderInstances();
      renderModsInstanceOptions();
      invoke("select_instance", { id }).catch((error) => toast(String(error), "error"));
    }
    if (action === "install") installMod(id, null);
    if (action === "versions") toggleVersions(id);
    if (action === "install-version") installMod(id, target.dataset.version);
    if (action === "uninstall") uninstallMod(id, target.dataset.instance);
    if (action === "remove-mod-file") removeModFile(target.dataset.instance, target.dataset.file);
    if (action === "update-mod") installMod(id, null);
    if (action === "open-mods") {
      state.modsInstance = id;
      state.hits = [];
      state.updates = [];
      state.expanded.clear();
      state.versions = {};
      showView("mods");
    }
    if (action === "instance-tab") {
      const inst = activeInstance();
      if (!inst) return;
      state.tabInstance = inst.id;
      state.tab = target.dataset.tab;
      renderInstances();
      const tab = tabFor(inst);
      if (tab === "browse" && !state.catalog.loading) loadCatalog(true);
      if (tab === "screenshots" && !state.shotsLoading) loadShots(inst);
      if (tab === "logs" && !state.instLogLoading) loadInstLog(inst);
    }
    if (action === "open-folder") {
      const inst = instanceById(id) || activeInstance();
      if (!inst) return;
      invoke("open_instance_folder", { instanceId: inst.id, folder: target.dataset.folder || "game" }).catch(
        (error) => toast(String(error), "error")
      );
    }
    if (action === "backup-worlds") {
      const inst = instanceById(id) || activeInstance();
      if (!inst) return;
      invoke("backup_worlds", { instanceId: inst.id })
        .then((path) => toast("Бэкап создан: " + path))
        .catch((error) => toast(String(error), "error"));
    }
    if (action === "toggle-mod") {
      toggleMod(target.dataset.instance, target.dataset.file, target.dataset.enabled === "1");
    }
    if (action === "check-updates-here") checkUpdatesHere();
    if (action === "update-mod-here") updateModHere(id);
    if (action === "install-here") installModHere(id);
    if (action === "set-catalog-provider") {
      const provider = target.dataset.provider || "modrinth";
      if (state.catalogProvider !== provider) {
        state.catalogProvider = provider;
        state.catalog = { query: "", sort: "downloads", hits: [], offset: 0, loading: false, more: false, error: null };
        const inst = activeInstance();
        if (inst) loadCatalog(true);
        else refreshActiveWorkspace();
      }
    }
    if (action === "set-mods-provider") {
      const provider = target.dataset.provider || "modrinth";
      if (state.catalogProvider !== provider) {
        state.catalogProvider = provider;
        state.hits = [];
        state.expanded.clear();
        state.versions = {};
        syncModsProviderButtons();
        searchMods();
      } else {
        syncModsProviderButtons();
      }
    }
    if (action === "set-mods-content-type") {
      const type = target.dataset.type || "mod";
      if (state.modsContentType !== type) {
        state.modsContentType = type;
        state.hits = [];
        state.expanded.clear();
        state.versions = {};
        syncModsContentTypeButtons();
        searchMods();
      } else {
        syncModsContentTypeButtons();
      }
    }
    if (action === "repair-instance") repairInstance(id);
    if (action === "optimize-instance") optimizeInstance(id);
    if (action === "quick-server") playInstance(id, "server");
    if (action === "quick-world") playInstance(id, "world");
    if (action === "explain-crash") explainCrash(id);
    if (action === "close-crash") {
      const dialog = byId("crash-dialog");
      if (dialog && dialog.open) dialog.close();
    }
    if (action === "catalog-search") {
      const input = byId("catalog-query");
      state.catalog.query = input ? input.value.trim() : "";
      loadCatalog(true);
    }
    if (action === "catalog-more") {
      if (!state.catalog.loading) loadCatalog(false);
    }
    if (action === "view-shot") openShotDialog(target.dataset.path, target.dataset.file);
    if (action === "close-shot") {
      const dialog = byId("shot-dialog");
      if (dialog && dialog.open) dialog.close();
    }
    if (action === "delete-shot") deleteShot(state.openShot);
    if (action === "refresh-shots") {
      const inst = activeInstance();
      if (inst) loadShots(inst);
    }
    if (action === "refresh-log") {
      const inst = activeInstance();
      if (inst) loadInstLog(inst);
    }
    if (action === "copy-log") copyInstLog();
    if (action === "use-java") {
      byId("java-path").value = target.dataset.path || "";
      syncSettingsForm();
      byId("java-path").value = target.dataset.path || "";
      toast("Нажмите «Сохранить Java».");
    }
    if (action === "select-account") {
      invoke("set_active_account", { uuid: id })
        .then(refresh)
        .catch((error) => toast(String(error), "error"));
    }
    if (action === "remove-account") {
      invoke("remove_account", { uuid: id })
        .then(refresh)
        .catch((error) => toast(String(error), "error"));
    }
  });
}

/* -------------------------- Моды мышкой (.jar) ---------------------------- */

function dropOverlay(show) {
  let box = byId("drop-overlay");
  if (!box) {
    box = document.createElement("div");
    box.id = "drop-overlay";
    box.className = "drop-overlay";
    box.innerHTML =
      '<div class="drop-card"><div class="drop-title">Отпустите .jar</div>' +
      '<div class="drop-sub">Файлы попадут в папку mods активной сборки.</div></div>';
    document.body.appendChild(box);
  }
  box.classList.toggle("visible", Boolean(show));
}

async function importDroppedFiles(paths) {
  const inst = activeInstance();
  if (!inst) {
    toast("Сначала создайте сборку.", "warn");
    return;
  }
  if (!MODDED.includes(inst.loader)) {
    toast("Моды ставятся только в сборку с загрузчиком (Fabric, Forge…).", "warn");
    return;
  }
  try {
    const names = await invoke("import_mod_files", {
      instanceId: inst.id,
      paths: (paths || []).map(String),
    });
    toast("Добавлено модов: " + names.length + " → " + inst.name);
    await loadActiveMods();
    refreshActiveWorkspace();
  } catch (error) {
    toast(String(error), "error");
  }
}

/** Перетаскивание файлов окно → папка mods. Работает через Tauri drag-drop. */
async function setupDragDrop() {
  const api = window.__TAURI__ && window.__TAURI__.webview;
  if (!api || !api.getCurrentWebview) return;
  const webview = api.getCurrentWebview();
  if (!webview || !webview.onDragDropEvent) return;
  await webview.onDragDropEvent((event) => {
    const payload = (event && event.payload) || {};
    if (payload.type === "enter" || payload.type === "over") {
      dropOverlay(true);
    } else if (payload.type === "drop") {
      dropOverlay(false);
      importDroppedFiles(payload.paths || []);
    } else {
      dropOverlay(false);
    }
  });
}

/* Баннер новой версии сверху окна: «Установить» и «Позже». */
function showUpdateBanner(info) {
  const banner = byId("update-banner");
  if (!banner) return;
  const text = byId("update-banner-text");
  if (text) text.textContent = `Доступна новая версия Fluffy ${info.version}`;
  banner.hidden = false;
}

function hideUpdateBanner() {
  const banner = byId("update-banner");
  if (banner) banner.hidden = true;
}

async function installPendingUpdate(button) {
  const btn = button || byId("btn-install-update");
  if (btn) btn.disabled = true;
  const status = byId("update-status");
  if (status) status.textContent = "Скачиваю и устанавливаю…";
  try {
    await invoke("install_update");
    toast("Обновление установлено. Fluffy перезапустится.");
  } catch (e) {
    toast(String(e), "error");
    if (status) status.textContent = String(e);
    if (btn) btn.disabled = false;
  }
}

async function init() {
  bindUi();

  if (!invoke) {
    toast("Tauri API недоступен. Запустите Fluffy как приложение.", "error");
    return;
  }

  try {
    await refresh();
  } catch (error) {
    toast("Не удалось загрузить данные Fluffy: " + String(error), "error");
    return;
  }

  /* Автопроверка обновлений лаунчера (если включено). */
  try {
    if (state.boot.settings && state.boot.settings.auto_check_updates) {
      const endpoint = state.boot.settings.update_endpoint || null;
      const info = await invoke("check_update", { endpoint });
      if (info) showUpdateBanner(info);
    }
  } catch (e) {
    /* ignore */
  }
  /* Автоподключение Discord Rich Presence (если включено). */
  try {
    const defaultId = await invoke("discord_default_id").catch(() => null);
    if (defaultId) {
      const label = byId("discord-client-id-label");
      if (label) label.hidden = true;
      const statusEl = byId("discord-status");
      if (statusEl) statusEl.textContent = "ID встроен в лаунчер, вставлять ничего не нужно.";
    }
    if (state.boot.settings && state.boot.settings.discord_rpc_enabled) {
      await invoke("discord_sync");
    }
  } catch (e) {
    /* ignore */
  }
  /* Список версий Minecraft подгружаем в фоне — не блокирует старт. */
  loadMinecraftVersions();
  setupDragDrop();

  if (listen) {
    await listen("fluffy://progress", (event) => handleProgress(event.payload));
    await listen("fluffy://log", (event) => handleLog(event.payload));
    await listen("fluffy://ms-code", (event) => showMsCode(event.payload));
  }

  if (!state.boot.instances.length) {
    openInstanceDialog(null);
  }
}

init();
