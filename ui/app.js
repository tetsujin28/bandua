// Bandua by Domingo Olmo Martin : interface.
// Fonctionne dans l'app Tauri (window.__TAURI__) ou en mode démo dans un navigateur.
"use strict";

let VERSION = "0.4.1"; // remplacé au démarrage par la version de l'application (tauri.conf.json)
const $ = (id) => document.getElementById(id);
const store = {
  get(k, d) { try { const v = localStorage.getItem("bandua." + k); return v == null ? d : JSON.parse(v); } catch { return d; } },
  set(k, v) { try { localStorage.setItem("bandua." + k, JSON.stringify(v)); } catch {} },
};

// ------------------------------------------------------------------ Langue

let LANG = store.get("lang", null) || ((navigator.language || "fr").slice(0, 2));
if (!I18N[LANG]) LANG = "fr";
const t = (k, vars) => {
  let s = (I18N[LANG] && I18N[LANG][k]) ?? I18N.fr[k] ?? k;
  if (vars) for (const [a, b] of Object.entries(vars)) s = s.split("{" + a + "}").join(b);
  return s;
};
const num = (x) => String(x).replace(".", t("dec"));
const fmtBytes = (b) => {
  if (b == null) return "-";
  const u = t("units"); let i = 0, v = b;
  while (v >= 1000 && i < u.length - 1) { v /= 1000; i++; }
  return num(i ? v.toFixed(v >= 100 ? 0 : v >= 10 ? 1 : 2) : v) + " " + u[i];
};
const fmtTime = (s) => {
  if (!isFinite(s) || s < 0) return "-";
  s = Math.round(s);
  const h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60), r = s % 60;
  return h ? `${h}h${String(m).padStart(2, "0")}` : `${m}:${String(r).padStart(2, "0")}`;
};
const esc = (s) => String(s ?? "").replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]));

// Petit libellé au-dessus du pourcentage (reste juste lors d'un changement de langue)
function ringLabel(key) {
  const el = $("ringLbl");
  el.dataset.i18n = key; el.textContent = t(key);
}

function applyLang() {
  document.documentElement.lang = LANG;
  document.querySelectorAll("[data-i18n]").forEach((el) => (el.textContent = t(el.dataset.i18n)));
  document.querySelectorAll("[data-i18n-ph]").forEach((el) => (el.placeholder = t(el.dataset.i18nPh)));
  document.querySelectorAll("[data-i18n-title]").forEach((el) => (el.title = t(el.dataset.i18nTitle)));
  document.querySelectorAll("#lang button").forEach((b) => b.classList.toggle("on", b.dataset.l === LANG));
}
function setLang(l) {
  LANG = l; store.set("lang", l); applyLang();
  // ré-afficher ce qui dépend de la langue
  renderVersion();
  renderSource(); renderDests(); if (S.info || S.tableClips) rebuildClipStates(); else renderClipsPlaceholder();
  if (!S.running && !S.summary) resetDashboard();
  if (S.summary) finishTexts(S.summary);
  setChip(S.chipCls, S.chipKey);
  refresh();
  if ($("modal").innerHTML) S.modalFn && S.modalFn();
}

// ------------------------------------------------------------------ Backends

function tauriBackend() {
  const { invoke } = window.__TAURI__.core;
  const { listen } = window.__TAURI__.event;
  return {
    demo: false, clockScale: 1,
    pickFolder: (kind) => invoke("pick_folder", { start: store.get(kind === "source" ? "lastSource" : "lastDest", null) }),
    pickMhl: () => invoke("pick_mhl"),
    scan: (path) => invoke("scan_source", { path }),
    disk: (path) => invoke("disk_info", { path }),
    space: (paths, totalBytes, fileCount) => invoke("space_needs", { paths, totalBytes, fileCount }),
    eject: (path) => invoke("eject_volume", { path }),
    start: (job) => invoke("start_offload", { job }),
    cancel: () => invoke("cancel_offload"),
    reverify: (path) => invoke("start_reverify", { path, lang: LANG }),
    open: (path) => invoke("open_path", { path }),
    reveal: (path) => invoke("reveal_path", { path }),
    onEvent: (cb) => listen("offload", (e) => cb(e.payload)),
  };
}

function demoBackend() {
  // Cartes RED simulées : 12 clips segmentés par carte
  const redCard = (path) => {
    const id = (path.match(/A\d{3}/) || ["A003"])[0];
    const files = [], clips = [];
    for (let c = 1; c <= 12; c++) {
      const name = `${id}_C${String(c).padStart(3, "0")}_1106${["AB", "K2", "Q7", "ZX"][c % 4]}`;
      const segs = 1 + (c * 7) % 4, idx = [];
      let bytes = 0;
      for (let s = 1; s <= segs; s++) {
        const size = s < segs ? 4_294_967_296 : 600_000_000 + ((c * 911) % 2900) * 1_000_000;
        idx.push(files.length); files.push({ rel: `${id}_1106AB.RDM/${name}.RDC/${name}_00${s}.R3D`, size }); bytes += size;
      }
      idx.push(files.length); files.push({ rel: `${id}_1106AB.RDM/${name}.RDC/${name}.RMD`, size: 48_000 }); bytes += 48_000;
      clips.push({ name, rel_path: `${id}_1106AB.RDM/${name}.RDC`, is_folder: true, brand: "Red", files: idx, bytes });
    }
    return { card_label: path.split("/").pop(), brand_label: "RED", files, clips,
      total_bytes: files.reduce((a, f) => a + f.size, 0) };
  };
  let handler = () => {}, timer = null, cancelled = false, srcPicks = 0, destPicks = 0;
  const destPool = ["/Volumes/SHUTTLE_01", "/Volumes/RAID_PROD", "/Volumes/BACKUP_LTO"];
  const freeMap = { "/Volumes/SHUTTLE_01": 1_840_000_000_000, "/Volumes/RAID_PROD": 23_600_000_000_000, "/Volumes/BACKUP_LTO": 2_900_000_000_000 };
  const hex = () => Array.from({ length: 16 }, () => "0123456789abcdef"[Math.random() * 16 | 0]).join("");
  const SCALE = 14; // accélération de la démo
  return {
    demo: true, clockScale: SCALE,
    pickFolder: async (kind) => (kind === "source" ? `/Volumes/A00${3 + srcPicks++}_RED` : destPool[destPicks++ % destPool.length]),
    pickMhl: async () => "/Volumes/RAID_PROD/2026-11-05_1802_BLADE_RUNNER_J02_A_A002/2026-11-05_1802_BLADE_RUNNER_J02_A_A002.mhl",
    scan: async (path) => { const c = redCard(path); return { source: path, total_files: c.files.length, ...c }; },
    disk: async (path) => ({ path, free: freeMap[path] ?? 900_000_000_000 }),
    // même marge que le moteur : 64 Mo par copie et 128 Kio par fichier ; en démo, chaque destination est un disque
    space: async (paths, totalBytes, fileCount) => paths.map((p) => ({ paths: [p], need: totalBytes + fileCount * 131072 + 67108864, free: freeMap[p] ?? 900_000_000_000 })),
    eject: () => new Promise((ok) => setTimeout(ok, 700)),
    // Démo : re-vérification d'un dossier RED, avec un fichier abîmé pour montrer l'alerte
    reverify: async () => {
      const info = redCard("/Volumes/RAID_PROD/A002"), files = info.files, total = info.total_bytes;
      cancelled = false;
      handler({ type: "reverify", info: { source: "/Volumes/RAID_PROD/2026-11-05_1802_BLADE_RUNNER_J02_A_A002", total_files: files.length, ...info } });
      handler({ type: "started", total_files: files.length, total_bytes: total, work_bytes: total, folder_name: "2026-11-05_1802_BLADE_RUNNER_J02_A_A002" });
      let i = 0, inFile = 0, done = 0, ok = 0; const errors = [], bad = 9;
      handler({ type: "file", index: 0, rel: files[0].rel, size: files[0].size });
      timer = setInterval(() => {
        let budget = 1_400_000_000 * 0.08 * SCALE;
        while (!cancelled && budget > 0 && i < files.length) {
          const f = files[i], step = Math.min(f.size - inFile, budget);
          inFile += step; done += step; budget -= step;
          if (inFile >= f.size) {
            const good = i !== bad, h = hex();
            if (good) ok++; else { errors.push(f.rel); handler({ type: "log", level: "error", message: `${t("st_error")} ${f.rel} : ${t("demo_hash")}` }); }
            handler({ type: "file_result", index: i, result: { rel: f.rel, size: f.size, source_hash: h, dests: [{ hash: good ? h : hex(), ok: good }], ok: good, error: good ? null : t("demo_hash"), uncached: true } });
            i++; inFile = 0;
            if (i < files.length) handler({ type: "file", index: i, rel: files[i].rel, size: files[i].size });
          }
        }
        handler({ type: "progress", done, total, phase: "verify", file_index: Math.min(i, files.length - 1) });
        if (cancelled || i >= files.length) {
          clearInterval(timer);
          handler({ type: "reverify_finished", report: { checked: i, total_files: files.length, files_ok: ok, missing: 0, mismatched: errors.length,
            errors, extra: [], cancelled, ok: !cancelled && !errors.length, folder: "/Volumes/RAID_PROD/2026-11-05_1802_BLADE_RUNNER_J02_A_A002",
            reports: ["/Volumes/RAID_PROD/2026-11-05_1802_BLADE_RUNNER_J02_A_A002/rapport.pdf"] } });
        }
      }, 80);
    },
    open: async () => log("info", t("demo_open")),
    reveal: async () => log("info", t("demo_reveal")),
    onEvent: (cb) => { handler = cb; },
    cancel: async () => { cancelled = true; },
    start: async (job) => {
      const info = redCard(job.source), files = info.files;
      const n = job.destinations.length + (job.source_reread ? 1 : 0), work = info.total_bytes * (1 + n);
      const now = new Date(), p = (x) => String(x).padStart(2, "0");
      const san = (s) => s.trim().replace(/[^\p{L}\p{N}_-]/gu, "_").replace(/^_+|_+$/g, "");
      const folder = [`${now.getFullYear()}-${p(now.getMonth() + 1)}-${p(now.getDate())}_${p(now.getHours())}${p(now.getMinutes())}`,
        ...[job.project, job.day, job.camera, job.card].map(san).filter(Boolean)].join("_");
      cancelled = false;
      handler({ type: "started", total_files: files.length, total_bytes: info.total_bytes, work_bytes: work, folder_name: folder });
      handler({ type: "log", level: "info", message: t("log_summary", { card: info.card_label, n: files.length, size: fmtBytes(info.total_bytes), brand: "RED", d: job.destinations.length }) });
      // Comme le moteur : toute la carte est copiée, puis les disques et la carte sont relus en parallèle
      let i = 0, inFile = 0, copied = 0, verified = 0, v = 0;
      const t0 = performance.now(), results = [], RATE = 1_050_000_000, total = info.total_bytes, vtotal = total * n;
      handler({ type: "file", index: 0, rel: files[0].rel, size: files[0].size });
      timer = setInterval(() => {
        if (cancelled) {
          clearInterval(timer);
          handler({ type: "log", level: "error", message: t("log_cancelled") });
          handler({ type: "finished", summary: { cancelled: true, files_ok: results.length, files_failed: 0, total_files: files.length, reports: [], dest_dirs: [], avg_mb_s: 0, duration_s: 0 } });
          return;
        }
        let budget = RATE * 0.08 * SCALE;
        while (budget > 0 && i < files.length) {
          const f = files[i], step = Math.min(f.size - inFile, budget);
          inFile += step; copied += step; budget -= step;
          if (inFile >= f.size) { i++; inFile = 0; if (i < files.length) handler({ type: "file", index: i, rel: files[i].rel, size: files[i].size }); }
        }
        if (i >= files.length) {
          verified = Math.min(vtotal, verified + budget * Math.max(1, n));
          while (v < files.length && verified >= files.slice(0, v + 1).reduce((a, f) => a + f.size, 0) * n) {
            const f = files[v], h = hex();
            const r = { rel: f.rel, size: f.size, source_hash: h, dests: job.destinations.map(() => ({ hash: h, ok: true })), ok: true, error: null, uncached: true };
            results.push(r); handler({ type: "file_result", index: v, result: r }); v++;
          }
        }
        handler({ type: "progress", done: copied + verified, total: work, phase: i < files.length ? "copy" : "verify", file_index: Math.min(i, files.length - 1), copied, verified });
        if (v >= files.length) {
          clearInterval(timer);
          const secs = (performance.now() - t0) / 1000 * SCALE;
          handler({ type: "log", level: "ok", message: t("log_done", { n: files.length, s: Math.round(secs), r: Math.round(info.total_bytes / 1e6 / secs) }) });
          handler({ type: "finished", summary: { cancelled: false, files_ok: files.length, files_failed: 0, total_files: files.length,
            folder_name: folder, avg_mb_s: info.total_bytes / 1e6 / secs, duration_s: secs,
            dest_dirs: job.destinations.map((d) => d + "/" + folder),
            reports: job.destinations.map((d) => `${d}/${folder}/${folder}_rapport.pdf`) } });
        }
      }, 80);
    },
  };
}

const api = window.__TAURI__ ? tauriBackend() : demoBackend();
const now = () => performance.now() * api.clockScale / 1000;

// ------------------------------------------------------------------ État

const S = {
  source: null, info: null, dests: [], running: false, summary: null,
  fileToClip: [], clipDone: [], clipState: [], fileSizes: [],
  work: 0, totalBytes: 0, n: 1, completedBytes: 0, curIndex: -1, filesDone: 0, totalFiles: 0,
  t0: 0, samples: [], chipCls: "", chipKey: "ready", srcState: "empty", srcError: "", modalFn: null,
};
const FIELDS = ["project", "day", "camera", "card", "operator", "notes"];

function init() {
  // Version réelle de l'application (Tauri), pour l'affichage dans « À propos »
  Promise.resolve(window.__TAURI__?.app?.getVersion?.())
    .then((v) => { if (v) VERSION = v; S.modalFn?.(); renderVersion(); return checkUpdate(); })
    .catch(() => checkUpdate());
  applyLang();
  if (api.demo) $("chip").insertAdjacentHTML("afterend", '<span class="demo" data-i18n="demo"></span>');
  FIELDS.forEach((f) => {
    const el = $(f);
    if (f !== "card" && f !== "notes") el.value = store.get(f, "");
    el.addEventListener("input", () => { if (f !== "card" && f !== "notes") store.set(f, el.value); updateName(); });
  });
  $("algo").value = store.get("algo", "xxh64");
  $("algo").onchange = () => { store.set("algo", $("algo").value); refresh(); };
  $("reread").checked = store.get("reread", true);
  $("reread").onchange = () => store.set("reread", $("reread").checked);
  $("src").onclick = chooseSource;
  $("addDest").onclick = addDest;
  $("go").onclick = () => (S.running ? cancel() : S.summary && lastOk() ? newOffload() : start());
  // Rapport et dossier du dernier déchargement, ou de la dernière re-vérification
  $("openPdf").onclick = () => { const r = (S.summary || S.rvReport)?.reports?.find((x) => x.endsWith(".pdf")); r && api.open(r); };
  $("reveal").onclick = () => { const d = S.summary?.dest_dirs?.[0] || S.rvReport?.folder; d && api.reveal(d); };
  $("reverifyBtn").onclick = reverify;
  $("aboutBtn").onclick = () => showAbout(false);
  $("settingsBtn").onclick = showSettings;
  $("verBadge").onclick = () => (LATEST ? openReleases() : showAbout(false));
  document.querySelectorAll("#lang button").forEach((b) => (b.onclick = () => setLang(b.dataset.l)));
  api.onEvent(onEvent);
  setInterval(updateName, 15000);
  applyLang();
  renderVersion();
  renderSource(); renderDests(); renderClipsPlaceholder(); resetDashboard(); updateName(); refresh();
  if (!store.get("accepted.v1", false)) showAbout(true);
}

// ------------------------------------------------------------------ Versions

const RELEASES_API = "https://api.github.com/repos/tetsujin28/bandua/releases?per_page=15";
const RELEASES_PAGE = "https://github.com/tetsujin28/bandua/releases";

// "v0.3.0" ou "0.3.0-beta" -> [0, 3, 0] ; null si le texte n'est pas un numéro.
function parseVersion(text) {
  const m = /^v?(\d+)\.(\d+)\.(\d+)/.exec(String(text || "").trim());
  return m ? [Number(m[1]), Number(m[2]), Number(m[3])] : null;
}
// > 0 si a est plus récente que b, < 0 si plus ancienne, 0 si égales.
function compareVersions(a, b) {
  for (let i = 0; i < 3; i++) if (a[i] !== b[i]) return a[i] - b[i];
  return 0;
}

let LATEST = null; // version plus récente trouvée sur GitHub, sinon null

// Interroge GitHub une seule fois. Les pré-versions comptent (les bêtas n'en ont
// pas d'autres), les brouillons non. En cas d'échec (hors ligne, limite GitHub),
// on ne dit rien.
async function checkUpdate() {
  if (!store.get("updateCheck", true)) { LATEST = null; return renderVersion(); }
  try {
    const res = await fetch(RELEASES_API, { headers: { Accept: "application/vnd.github+json" } });
    if (!res.ok) return;
    let best = null;
    for (const r of await res.json()) {
      if (r.draft) continue;
      const v = parseVersion(r.tag_name);
      if (v && (!best || compareVersions(v, best) > 0)) best = v;
    }
    const mine = parseVersion(VERSION);
    LATEST = best && mine && compareVersions(best, mine) > 0 ? best.join(".") : null;
  } catch { LATEST = null; }
  renderVersion();
}

function renderVersion() {
  const b = document.getElementById("verBadge");
  if (!b) return;
  // Fenêtre étroite : seulement le numéro (voir .verbtn .vs dans le CSS).
  b.innerHTML = LATEST
    ? `<span class="va">${esc(t("update_badge", { v: LATEST }))}</span><span class="vs">v${esc(LATEST)}</span>`
    : esc("v" + VERSION);
  b.title = LATEST ? t("update_title") : t("version_title");
  b.classList.toggle("new", !!LATEST);
}

function openReleases() {
  window.__TAURI__ ? window.__TAURI__.core.invoke("open_release_page", { url: RELEASES_PAGE }).catch(() => {})
                   : window.open(RELEASES_PAGE, "_blank");
}

function showSettings() {
  S.modalFn = showSettings;
  const on = store.get("updateCheck", true), snd = store.get("sound", true);
  $("modal").innerHTML = `<div class="modal"><div class="box">
    <h2>${esc(t("settings"))}</h2>
    <h4>${esc(t("sound_title"))}</h4>
    <label class="opt"><input type="checkbox" id="optSound"${snd ? " checked" : ""}><span>${esc(t("sound_opt"))}</span></label>
    <p>${esc(t("sound_sub"))}</p>
    <h4>${esc(t("updates_title"))}</h4>
    <label class="opt"><input type="checkbox" id="optUpdate"${on ? " checked" : ""}><span>${esc(t("update_check"))}</span></label>
    <p>${esc(t("update_check_sub"))}</p>
    <div class="acts"><span></span><button class="sec" id="mclose">${esc(t("close"))}</button></div></div></div>`;
  $("optUpdate").onchange = () => { store.set("updateCheck", $("optUpdate").checked); checkUpdate(); };
  // à l'activation, on fait entendre le son
  $("optSound").onchange = () => { store.set("sound", $("optSound").checked); if ($("optSound").checked) ding(true); };
  $("mclose").onclick = () => { $("modal").innerHTML = ""; S.modalFn = null; };
}

// ------------------------------------------------------------------ À propos / avertissement

const LOGO = (s) => `<svg width="${s}" height="${s}" viewBox="0 0 64 64"><defs><linearGradient id="lg2" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#f0a640"/><stop offset="1" stop-color="#e0663a"/></linearGradient></defs><rect x="2" y="2" width="60" height="60" rx="14" fill="url(#lg2)"/><circle cx="32" cy="32" r="15.5" fill="none" stroke="#111" stroke-width="5"/><path d="M24.5 32.5l5.5 5.5 9.5-11" fill="none" stroke="#111" stroke-width="5" stroke-linecap="round" stroke-linejoin="round"/></svg>`;

function showAbout(firstRun) {
  S.modalFn = () => showAbout(firstRun);
  $("modal").innerHTML = `<div class="modal"><div class="box">
    <h2>${LOGO(42)}<div>${firstRun ? esc(t("welcome")) : "Bandua"}<span class="vtag">v${esc(VERSION)}</span><div class="by">by Domingo Olmo Martin</div></div></h2>
    <p style="margin-top:14px">${esc(t("about_desc"))}</p>
    <p style="color:var(--muted)">${esc(t("about_name"))}</p>
    <h4>${esc(t("disclaimer_title"))}</h4>
    <div class="warn"><p>${esc(t("disclaimer_text"))}</p><p style="margin:0;color:var(--text);font-weight:600">${esc(t("disclaimer_rule"))}</p></div>
    <h4>${esc(t("license_title"))}</h4>
    <p>${esc(t("license_text"))}</p>
    <p class="ver">Bandua ${VERSION} · © 2026 Domingo Olmo Martin · MIT License</p>
    <div class="acts">
      <div class="lang" id="mlang">${["fr", "en", "es"].map((l) => `<button data-l="${l}" class="${l === LANG ? "on" : ""}">${l.toUpperCase()}</button>`).join("")}</div>
      <button class="${firstRun ? "go" : "sec"}" id="mclose">${esc(t(firstRun ? "accept" : "close"))}</button>
    </div></div></div>`;
  $("mlang").querySelectorAll("button").forEach((b) => (b.onclick = () => setLang(b.dataset.l)));
  $("mclose").onclick = () => {
    if (firstRun) store.set("accepted.v1", true);
    $("modal").innerHTML = ""; S.modalFn = null;
  };
}

// ------------------------------------------------------------------ Source / destinations

function renderSource() {
  const el = $("src");
  if (S.srcState === "loading") { el.innerHTML = `<div class="empty">${esc(t("analysing"))}</div>`; return; }
  if (S.srcState === "error") { el.innerHTML = `<div class="empty"><b>${esc(t("read_fail"))}</b>${esc(S.srcError)}</div>`; return; }
  if (!S.info) {
    el.classList.remove("has");
    el.innerHTML = `<div class="empty"><b>${esc(t("pick_card"))}</b>${esc(t("pick_card_sub"))}</div>`;
    return;
  }
  const i = S.info;
  el.classList.add("has");
  el.innerHTML = `
    <div><span class="brand b-${esc(i.brand_label)}">${esc(i.brand_label.toUpperCase())}</span><span class="path">${esc(S.source)}</span></div>
    <div class="stats"><span><b>${fmtBytes(i.total_bytes)}</b></span><span><b>${i.clips.length}</b> ${esc(t("clips_word"))}</span><span><b>${i.total_files}</b> ${esc(t("files_word"))}</span></div>`;
}

async function chooseSource() {
  if (S.running) return;
  const p = await api.pickFolder("source");
  if (!p) return;
  store.set("lastSource", p);
  if (S.summary) resetView();
  if (S.dests.some((d) => d.path === p)) return log("error", t("already_dest"));
  S.source = p; S.info = null; S.rvReport = null; S.srcState = "loading"; renderSource();
  try {
    S.info = await api.scan(p);
    S.srcState = "ok";
    if (!S.running) $("filesDone").textContent = `0/${S.info.total_files}`;
  } catch (e) {
    S.info = null; S.source = null; S.srcState = "error"; S.srcError = String(e);
    renderSource(); refresh();
    return;
  }
  // Pré-remplissage de la carte et de la caméra à partir des noms de clips (A003_C001… / A002C004…)
  const m = S.info.clips[0]?.name.match(/^([A-Z])(\d{3})/);
  if (m) { $("card").value = m[1] + m[2]; if (!$("camera").value) $("camera").value = m[1]; }
  renderSource(); buildClipTable(); renderDests(); updateName(); refresh();
  updateSpace();
}

async function addDest() {
  if (S.running) return;
  const p = await api.pickFolder("dest");
  if (!p) return;
  store.set("lastDest", p);
  if (p === S.source) return log("error", t("same_as_src"));
  if (S.dests.some((d) => d.path === p)) return;
  const d = { path: p, free: null };
  S.dests.push(d);
  renderDests();
  try { d.free = (await api.disk(p)).free; } catch {}
  renderDests(); refresh();
  updateSpace();
}

// Place nécessaire, disque par disque, avec le même calcul qu'au lancement :
// deux destinations sur le même disque demandent deux fois la place de la carte.
async function updateSpace() {
  S.dests.forEach((d) => { d.need = null; d.shared = []; });
  if (!S.info || !S.dests.length) { renderDests(); return refresh(); }
  const paths = S.dests.map((d) => d.path), key = paths.join("\n") + "|" + S.info.total_bytes;
  S.spaceKey = key;
  let groups = [];
  try { groups = await api.space(paths, S.info.total_bytes, S.info.total_files); } catch { return; }
  if (S.spaceKey !== key) return; // les destinations ont changé entre-temps
  for (const g of groups) {
    const idx = g.paths.map((p) => paths.indexOf(p)).filter((k) => k >= 0);
    for (const k of idx) {
      const d = S.dests[k];
      d.need = g.need; if (g.free != null) d.free = g.free;
      d.shared = idx.filter((j) => j !== k).map((j) => j + 1);
    }
  }
  renderDests(); refresh();
}

const destNeed = (d) => d.need ?? S.info?.total_bytes ?? 0;

function renderDests() {
  $("destCount").textContent = S.dests.length ? t("single_read", { n: S.dests.length }) : t("none");
  $("dests").innerHTML = S.dests.map((d, k) => {
    const need = destNeed(d);
    const low = d.free != null && need > d.free;
    const pct = d.free ? Math.min(100, (need / d.free) * 100) : 0;
    const shared = d.shared?.length ? t("same_disk", { n: d.shared.join(", ") }) : "";
    const txt = d.free == null ? t("free_unknown")
      : t("free", { free: fmtBytes(d.free) }) + (need ? t("occupies", { p: num(pct.toFixed(pct < 1 ? 2 : 0)) }) : "") + shared + (low ? t("low_space") : "");
    const done = S.summary?.dest_dirs?.[k];
    return `<div class="dest${done ? " open" : ""}" data-k="${k}"${done ? ` title="${esc(t("open_dest"))}"` : ""}><div class="n">${k + 1}</div><div>
        <div class="path">${esc(d.path)}</div>
        <div class="free ${low ? "low" : ""}"><span style="width:${low ? 100 : pct}%"></span></div>
        <div class="freetxt">${esc(txt)}</div>
      </div><button class="x" data-k="${k}" title="${esc(t("remove"))}">×</button></div>`;
  }).join("");
  $("dests").querySelectorAll(".x").forEach((b) => (b.onclick = (ev) => { ev.stopPropagation(); if (!S.running) { S.dests.splice(+b.dataset.k, 1); renderDests(); refresh(); updateSpace(); } }));
  // Après un déchargement, un clic sur une destination ouvre le dossier copié
  $("dests").querySelectorAll(".dest.open").forEach((el) => (el.onclick = () => api.open(S.summary.dest_dirs[+el.dataset.k])));
}

function folderName() {
  const d = new Date(), p = (x) => String(x).padStart(2, "0");
  const san = (s) => s.trim().replace(/[^\p{L}\p{N}_-]/gu, "_").replace(/^_+|_+$/g, "");
  return [`${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}_${p(d.getHours())}${p(d.getMinutes())}`,
    ...["project", "day", "camera", "card"].map((f) => san($(f).value)).filter(Boolean)].join("_");
}
function updateName() { if (!S.running && !S.summary) $("fname").textContent = folderName(); }

function lastOk() {
  const s = S.summary;
  return !!s && !s.cancelled && s.files_failed === 0 && s.files_ok === s.total_files && s.total_files > 0
    && !(s.source_changes?.length) && !(s.report_errors?.length);
}

function refresh() {
  const need = S.info?.total_bytes ?? 0;
  const lack = S.dests.some((d) => d.free != null && destNeed(d) > d.free);
  const empty = S.info && !S.info.total_files;
  const ready = S.info && !empty && S.dests.length && !lack;
  $("go").disabled = !S.running && !ready && !lastOk();
  if (!S.cancelArmed) $("go").textContent = S.running ? t("cancel") : S.summary ? t(lastOk() ? "new_offload" : "retry") : t("start");
  $("go").classList.toggle("stop", S.running);
  if (S.running) $("footMsg").textContent = S.mode === "reverify" ? t("f_reverifying")
    : S.checking ? t("f_checking", { n: S.existing }) : S.already ? t("f_resuming", { s: S.already, c: S.totalFiles - S.already }) : t("f_running");
  else if (S.rvReport) $("footMsg").textContent = rvMsg(S.rvReport);
  else if (!S.summary)
    $("footMsg").textContent = !S.info ? t("f_pick_src") : empty ? t("f_empty") : !S.dests.length ? t("f_add_dest")
      : lack ? t("f_low") : t("f_ready", { size: fmtBytes(need), n: S.dests.length, algo: $("algo").selectedOptions[0].text.split(" ")[0] });
}

// ------------------------------------------------------------------ Tableau des clips

function renderClipsPlaceholder() { if (!S.info) $("clipsWrap").innerHTML = `<div class="placeholder">${esc(t("clips_here"))}</div>`; }

function buildClipTable(keepStates, clips) {
  const c = clips || (keepStates && S.tableClips) || S.info.clips;
  S.tableClips = c;
  if (!keepStates) {
    S.fileToClip = [];
    c.forEach((cl, k) => cl.files.forEach((fi) => (S.fileToClip[fi] = k)));
    S.clipDone = c.map(() => 0); S.clipState = c.map(() => ["wait", 0]);
  }
  if (!c.length) { $("clipsWrap").innerHTML = `<div class="placeholder">${esc(t("no_clips"))}</div>`; return; }
  $("clipsWrap").innerHTML = `<table><thead><tr><th style="width:40px">#</th><th>${esc(t("th_clip"))}</th><th>${esc(t("th_type"))}</th><th style="text-align:right">${esc(t("th_files"))}</th><th style="text-align:right">${esc(t("th_size"))}</th><th style="width:170px">${esc(t("th_status"))}</th></tr></thead><tbody>
    ${c.map((cl, k) => `<tr id="clip${k}"><td class="mono">${k + 1}</td>
      <td class="name">${esc(cl.name)}<small>${esc(cl.rel_path)}</small></td>
      <td class="mono">${esc(t(cl.is_folder ? "kind_folder" : "kind_file"))}</td>
      <td class="mono" style="text-align:right">${cl.files.length}</td>
      <td class="mono" style="text-align:right">${fmtBytes(cl.bytes)}</td>
      <td id="cs${k}"></td></tr>`).join("")}</tbody></table>`;
  c.forEach((_, k) => setClip(k, ...S.clipState[k]));
  if (!keepStates) $("clipsWrap").scrollTop = 0;
}
function rebuildClipStates() { buildClipTable(true); }

function setClip(k, state, frac = 0, label) {
  if (state === "err" && !label) label = S.clipState[k]?.[2] || "st_error";
  S.clipState[k] = [state, frac, label];
  const el = $("cs" + k); if (!el) return;
  el.innerHTML = state === "ok" ? `<span class="st ok"><span class="dot"></span>${esc(t(label || "st_verified"))}</span>`
    : state === "err" ? `<span class="st err"><span class="dot"></span>${esc(t(label))}</span>`
    : state === "run" ? `<span class="st run"><span class="dot"></span>${Math.round(frac * 100)} %</span><span class="mini"><span style="width:${frac * 100}%"></span></span>`
    : `<span class="st wait"><span class="dot"></span>${esc(t("pending"))}</span>`;
  // en déchargement, seul le clip en cours de copie est surligné
  $("clip" + k).classList.toggle("active", state === "run" && (S.mode === "reverify" || S.activeClip === k));
}

// ------------------------------------------------------------------ Déchargement

function resetDashboard() {
  $("pct").textContent = "0"; $("phase").textContent = t("waiting"); ringLabel("ring_label");
  $("ringArc").style.strokeDashoffset = 414.69; $("ringArc").style.stroke = "var(--accent)";
  ["speed", "eta", "elapsed"].forEach((id) => ($(id).textContent = "-"));
  $("filesDone").textContent = S.info ? `0/${S.info.total_files}` : "-";
  ["barCopy", "barVerify"].forEach((id) => ($(id).style.width = "0"));
  ["pCopy", "pVerify"].forEach((id) => ($(id).textContent = "0 %"));
  $("cur").textContent = t("no_offload");
}

// Remet l'écran à zéro pour la carte suivante (destinations et identification conservées)
function resetView() {
  S.summary = null; S.info = null; S.source = null; S.srcState = "empty"; S.tableClips = null; S.rvReport = null;
  S.dests.forEach((d) => (d.need = null)); S.ejected = false;
  $("banner").innerHTML = "";
  ["openPdf", "reveal"].forEach((b) => $(b).classList.add("hide"));
  $("card").value = ""; $("notes").value = "";
  renderSource(); renderClipsPlaceholder(); resetDashboard();
  setChip("", "ready");
  updateName(); renderDests(); refresh();
}

async function newOffload() {
  log("info", t("new_log"));
  resetView();
  await chooseSource();
}

async function start() {
  if (!S.info || !S.dests.length) return;
  const job = {
    source: S.source, destinations: S.dests.map((d) => d.path), algo: $("algo").value, lang: LANG,
    source_reread: $("reread").checked,
    ...Object.fromEntries(FIELDS.map((f) => [f, $(f).value.trim()])),
  };
  S.summary = null; S.rvReport = null; $("banner").innerHTML = ""; renderDests();
  ["openPdf", "reveal"].forEach((b) => $(b).classList.add("hide"));
  buildClipTable();
  resetDashboard();
  $("log").innerHTML = "";
  S.reread = job.source_reread; S.nDest = job.destinations.length;
  S.running = true; S.checking = false; S.already = 0; refresh(); setChip("run", "chip_copy");
  try { await api.start(job); } catch (e) { S.running = false; refresh(); setChip("err", "chip_error"); log("fatal", String(e)); }
}

// Double clic pour annuler (pas de boîte de dialogue bloquante)
function cancel() {
  if (S.cancelArmed && Date.now() - S.cancelArmed < 3000) { api.cancel(); S.cancelArmed = 0; $("go").textContent = t("cancelling"); return; }
  S.cancelArmed = Date.now();
  $("go").textContent = t("confirm_cancel");
  setTimeout(() => { if (S.cancelArmed && Date.now() - S.cancelArmed >= 2900) { S.cancelArmed = 0; refresh(); } }, 3000);
}

function onEvent(e) {
  switch (e.type) {
    case "reverify":
      S.rvInfo = e.info; buildClipTable(false, e.info.clips);
      break;
    case "reverify_finished": finishReverify(e.report); break;
    case "checking": // complément : les copies déjà présentes sont relues avant la copie
      Object.assign(S, { checking: true, existing: e.total_files, t0: now(), samples: [] });
      $("fname").textContent = e.folder_name; // le dossier d'origine, pas un nouveau
      refresh();
      break;
    case "started":
      if (S.checking) { S.checking = false; $("barVerify").style.width = "0"; $("pVerify").textContent = "0 %"; ringLabel("ring_label"); }
      Object.assign(S, { work: e.work_bytes, totalBytes: e.total_bytes, totalFiles: e.total_files, n: e.work_bytes / e.total_bytes - 1 || 1,
        completedBytes: 0, filesDone: 0, t0: now(), samples: [] });
      S.fileSizes = [];
      // suivi de la copie et des fichiers vérifiés, clip par clip
      Object.assign(S, { activeClip: null, lastCopied: 0, fileStartCopied: 0, clipCopy: (S.tableClips || []).map(() => 0), clipFiles: (S.tableClips || []).map(() => 0), clipSkip: (S.tableClips || []).map(() => 0) });
      if (S.mode === "reverify") S.n = 0; else $("fname").textContent = e.folder_name;
      $("filesDone").textContent = `0/${e.total_files}`;
      // reprise : on dit clairement que seuls les fichiers manquants sont copiés
      S.already = S.mode === "reverify" ? 0 : e.already || 0;
      refresh();
      break;
    case "file": {
      // le fichier précédent est entièrement copié
      const kp = S.fileToClip[S.curIndex];
      if (S.mode !== "reverify" && kp != null && S.curIndex >= 0) {
        S.clipCopy[kp] += S.fileSizes[S.curIndex] || 0;
        if (S.clipState[kp][0] === "run") setClip(kp, "run", Math.min(1, S.clipCopy[kp] / S.tableClips[kp].bytes));
      }
      S.fileStartCopied = S.lastCopied || 0;
      S.curIndex = e.index; S.fileSizes[e.index] = e.size;
      $("cur").innerHTML = `<b>${esc(e.rel.split("/").pop())}</b>  ${esc(e.rel)}`;
      const k = S.fileToClip[e.index];
      if (S.activeClip != null && S.activeClip !== k) $("clip" + S.activeClip)?.classList.remove("active");
      S.activeClip = k;
      if (k != null && S.clipState[k][0] === "wait") setClip(k, "run", S.mode === "reverify" ? 0 : Math.min(1, S.clipCopy[k] / S.tableClips[k].bytes));
      else if (k != null && S.clipState[k][0] === "run") $("clip" + k)?.classList.add("active");
      if (k != null) $("clip" + k)?.scrollIntoView({ block: "nearest", behavior: "smooth" });
      break;
    }
    case "progress": progress(e); break;
    case "file_result": {
      const r = e.result; S.filesDone++;
      S.completedBytes += r.size * (1 + S.n);
      const k = S.fileToClip[e.index];
      if (k != null && S.mode !== "reverify") {
        // les fichiers sont vérifiés en parallèle, pas forcément dans l'ordre
        S.clipFiles[k]++;
        if (r.skipped) { S.clipSkip[k]++; S.clipCopy[k] += r.size; } // déjà bon : compte dans le pourcentage du clip
        // clip entièrement copié lors d'un déchargement précédent : « déjà copié »
        if (!r.ok) setClip(k, "err", 0, "st_error");
        else if (S.clipState[k][0] !== "err" && S.clipFiles[k] >= S.tableClips[k].files.length)
          setClip(k, "ok", 0, S.clipSkip[k] >= S.tableClips[k].files.length ? "st_already" : "st_verified");
      } else if (k != null) {
        if (!r.ok) setClip(k, "err", 0, S.mode === "reverify" ? (r.dests.length ? "st_mismatch" : "st_missing") : "st_error");
        S.clipDone[k] += r.size;
        const cl = S.tableClips[k];
        if (S.clipState[k][0] !== "err") setClip(k, cl.files.every((fi) => fi <= e.index) ? "ok" : "run", S.clipDone[k] / cl.bytes);
      }
      $("filesDone").textContent = `${S.filesDone}/${S.totalFiles}`;
      break;
    }
    case "log": log(e.level, e.message);
      if (e.level === "fatal") { S.running = false; S.mode = null; refresh(); setChip("err", "chip_error"); }
      break;
    case "finished": finish(e.summary); break;
  }
}

function progress(e) {
  if (S.mode === "reverify") return progressReverify(e);
  if (e.phase === "existing") return progressExisting(e);
  const tt = now();
  S.samples.push([tt, e.done]);
  while (S.samples.length > 2 && tt - S.samples[0][0] > 3) S.samples.shift();
  const [t1, d1] = S.samples[0];
  const rate = tt > t1 ? (e.done - d1) / (tt - t1) : 0;
  // Le moteur copie toute la carte, puis relit les disques et la carte en parallèle :
  // la barre orange suit la copie, la bleue la vérification.
  const copied = e.copied || 0, verified = e.verified || 0;
  S.lastCopied = copied;
  // rien à copier (carte déjà complète partout) : tout est déjà fait
  const pc = S.totalBytes ? Math.min(1, copied / S.totalBytes) : 1;
  const pv = S.totalBytes ? (S.n ? Math.min(1, verified / (S.totalBytes * S.n)) : 0) : 1;
  const verifying = e.phase === "verify";
  $("barCopy").style.width = pc * 100 + "%"; $("pCopy").textContent = Math.floor(pc * 100) + " %";
  $("barVerify").style.width = pv * 100 + "%"; $("pVerify").textContent = Math.floor(pv * 100) + " %";
  // Le cercle montre la part de la carte déjà copiée : c'est le même chiffre que la barre orange
  $("pct").textContent = Math.floor(pc * 100);
  $("ringArc").style.strokeDashoffset = 414.69 * (1 - pc);
  // Copie terminée mais vérification en cours : on le dit clairement, la carte ne doit pas être retirée
  if (verifying) {
    ringLabel("ring_verifying"); $("phase").textContent = t("ph_wait");
    $("cur").textContent = t("cur_verifying");
  } else $("phase").textContent = t("ph_copy");
  setChip("run", verifying ? "chip_verify" : "chip_copy");
  if (verifying && S.mode !== "reverify" && S.activeClip != null) { $("clip" + S.activeClip)?.classList.remove("active"); S.activeClip = null; }
  $("speed").innerHTML = rate ? `${Math.round(rate / 1e6)}<small style="font-size:11px;color:var(--muted)"> ${esc(t("mbs"))}</small>` : "-";
  $("eta").textContent = rate ? fmtTime((e.total - e.done) / rate) : "-";
  $("elapsed").textContent = fmtTime(tt - S.t0);
  const k = S.fileToClip[S.curIndex];
  if (!verifying && k != null && S.clipState[k][0] === "run") {
    const size = S.fileSizes[S.curIndex] || 0;
    setClip(k, "run", Math.min(1, (S.clipCopy[k] + Math.min(copied - S.fileStartCopied, size)) / S.tableClips[k].bytes));
  }
}

// Complément d'un dossier : relecture des copies déjà présentes, avant de copier le reste
function progressExisting(e) {
  const tt = now(), pv = e.total ? Math.min(1, e.done / e.total) : 0;
  S.samples.push([tt, e.done]);
  while (S.samples.length > 2 && tt - S.samples[0][0] > 3) S.samples.shift();
  const [t1, d1] = S.samples[0], rate = tt > t1 ? (e.done - d1) / (tt - t1) : 0;
  $("barVerify").style.width = pv * 100 + "%"; $("pVerify").textContent = Math.floor(pv * 100) + " %";
  $("pct").textContent = Math.floor(pv * 100);
  $("ringArc").style.strokeDashoffset = 414.69 * (1 - pv);
  ringLabel("ring_label_rv"); $("phase").textContent = t("ph_source"); $("cur").textContent = t("cur_existing");
  setChip("run", "chip_verify");
  $("speed").innerHTML = rate ? `${Math.round(rate / 1e6)}<small style="font-size:11px;color:var(--muted)"> ${esc(t("mbs"))}</small>` : "-";
  $("eta").textContent = rate ? fmtTime((e.total - e.done) / rate) : "-";
  $("elapsed").textContent = fmtTime(tt - S.t0);
}

// Re-vérification : la copie est déjà faite (barre orange pleine), seule la vérification avance
function progressReverify(e) {
  const tt = now();
  S.samples.push([tt, e.done]);
  while (S.samples.length > 2 && tt - S.samples[0][0] > 3) S.samples.shift();
  const [t1, d1] = S.samples[0];
  const rate = tt > t1 ? (e.done - d1) / (tt - t1) : 0;
  const pv = e.total ? Math.min(1, e.done / e.total) : 0;
  $("barCopy").style.width = "100%"; $("pCopy").textContent = "100 %";
  $("barVerify").style.width = pv * 100 + "%"; $("pVerify").textContent = Math.floor(pv * 100) + " %";
  $("pct").textContent = Math.floor(pv * 100);
  $("ringArc").style.strokeDashoffset = 414.69 * (1 - pv);
  ringLabel("ring_label_rv"); $("phase").textContent = t("ph_source");
  $("speed").innerHTML = rate ? `${Math.round(rate / 1e6)}<small style="font-size:11px;color:var(--muted)"> ${esc(t("mbs"))}</small>` : "-";
  $("eta").textContent = rate ? fmtTime((e.total - e.done) / rate) : "-";
  $("elapsed").textContent = fmtTime(tt - S.t0);
  const k = S.fileToClip[S.curIndex];
  if (k != null && S.clipState[k][0] === "run") {
    const inFile = Math.max(0, e.done - S.completedBytes);
    setClip(k, "run", Math.min(1, (S.clipDone[k] + Math.min(inFile, S.fileSizes[S.curIndex] || 0)) / S.tableClips[k].bytes));
  }
}

function finishTexts(sum) {
  const ok = lastOk();
  $("phase").textContent = t(ok ? "ph_verified" : sum.cancelled ? "ph_cancelled" : "ph_errors");
  ringLabel(ok ? "ring_done" : "ring_label");
  $("cur").innerHTML = ok ? `<b>${esc(sum.folder_name)}</b>  ${esc(t("cur_done"))}` : "";
  $("footMsg").textContent = ok ? t("done_msg", { n: sum.files_ok, d: sum.dest_dirs.length, r: Math.round(sum.avg_mb_s) })
    : sum.cancelled ? t("cancelled_msg") : sum.files_failed ? t("errors_msg", { n: sum.files_failed })
    : sum.source_changes?.length ? t("src_changed_msg") : t("reports_failed_msg");
}

function finish(sum) {
  S.running = false; S.cancelArmed = 0; S.summary = sum; refresh();
  renderDests();
  const ok = lastOk();
  setChip(ok ? "ok" : "err", ok ? "chip_verified" : sum.cancelled ? "chip_cancelled" : "chip_errors");
  $("ringArc").style.stroke = ok ? "var(--ok)" : "var(--err)";
  if (ok) { $("pct").textContent = "100"; $("ringArc").style.strokeDashoffset = 0; }
  finishTexts(sum);
  if (sum.reports?.length) ["openPdf", "reveal"].forEach((b) => $(b).classList.remove("hide"));
  $("banner").innerHTML = `<div class="banner ${ok ? "ok" : "err"}">${esc(t(ok ? "banner_ok" : sum.cancelled ? "banner_cancel" : "banner_err"))}
    <span>${esc(t(ok ? "banner_ok_sub" : "banner_err_sub"))}</span></div>`;
  setTimeout(() => ($("banner").innerHTML = ""), 9000);
  if (store.get("sound", true)) ding(ok);
  if (ok) { S.ejected = false; showDone(); }
}

// Fenêtre verte à la fin d'un déchargement réussi : résumé, éjection de la carte, rapport
function showDone() {
  const sum = S.summary; if (!sum) return;
  S.modalFn = showDone;
  const ej = S.ejected === true, busy = S.ejected === "busy";
  const check = `<svg width="44" height="44" viewBox="0 0 44 44"><circle cx="22" cy="22" r="20" fill="none" stroke="var(--ok)" stroke-width="3"/><path d="M13 22.5l6 6 12-13" fill="none" stroke="var(--ok)" stroke-width="3.5" stroke-linecap="round" stroke-linejoin="round"/></svg>`;
  $("modal").innerHTML = `<div class="modal"><div class="box done">
    <h2>${check}<div>${esc(t("pop_title"))}<div class="by">${esc(sum.folder_name || "")}</div></div></h2>
    <p style="margin-top:14px">${esc(t("pop_sub", { n: sum.files_ok, d: sum.dest_dirs.length, r: Math.round(sum.avg_mb_s), t: fmtTime(sum.duration_s) }) + (sum.skipped ? " " + t("pop_skipped", { s: sum.skipped }) : ""))}</p>
    ${sum.damaged?.length ? `<div class="warn">${esc(t("pop_damaged", { n: sum.damaged.length }))}<br>${sum.damaged.slice(0, 3).map((c) => `<b>${esc(c.rel.split("/").pop())}</b> (${esc(c.dest)})`).join("<br>")}${sum.damaged.length > 3 ? "<br>…" : ""}</div>` : ""}
    <p class="ejmsg">${esc(ej ? t("pop_ejected") : "")}</p>
    <div class="acts">
      <button class="sec" id="mclose">${esc(t("close"))}</button>
      <span style="display:flex;gap:10px">
        <button class="sec" id="mpdf"${sum.reports?.some((x) => x.endsWith(".pdf")) ? "" : " disabled"}>${esc(t("open_pdf"))}</button>
        <button class="go ok" id="meject"${ej || busy ? " disabled" : ""}>${esc(t(ej ? "pop_ejected_btn" : busy ? "pop_ejecting" : "pop_eject"))}</button>
      </span>
    </div></div></div>`;
  $("mclose").onclick = () => { $("modal").innerHTML = ""; S.modalFn = null; };
  $("mpdf").onclick = () => { const r = sum.reports?.find((x) => x.endsWith(".pdf")); r && api.open(r); };
  $("meject").onclick = ejectCard;
}

async function ejectCard() {
  const src = S.summary?.job?.source || S.source;
  if (!src || S.ejected) return;
  S.ejected = "busy"; S.modalFn && S.modalFn();
  try {
    await api.eject(src);
    S.ejected = true; log("ok", t("pop_ejected"));
  } catch (e) {
    S.ejected = false; log("error", t("eject_fail", { e: String(e) }));
  }
  if (S.modalFn === showDone) showDone();
}

async function reverify() {
  if (S.running) return;
  const p = await api.pickMhl();
  if (!p) return;
  S.mode = "reverify"; S.summary = null; S.rvReport = null; $("banner").innerHTML = "";
  ["openPdf", "reveal"].forEach((b) => $(b).classList.add("hide"));
  resetDashboard(); $("log").innerHTML = "";
  if (api.demo) log("info", t("reverify_start", { p }));
  S.running = true; refresh(); setChip("run", "chip_reverify");
  try { await api.reverify(p); }
  catch (e) { S.running = false; S.mode = null; refresh(); setChip("err", "chip_error"); log("fatal", String(e)); }
}

function rvMsg(r) {
  const extra = r.extra?.length ? " " + t("rv_extra", { n: r.extra.length }) : "";
  return (r.ok ? t("rv_ok_msg", { n: r.files_ok }) : r.cancelled ? t("rv_cancel_msg") : t("rv_err_msg", { n: r.errors.length })) + extra;
}

// Fin de re-vérification : même présentation qu'un déchargement (cercle, bandeau, son)
function finishReverify(r) {
  S.running = false; S.mode = null; S.cancelArmed = 0; refresh();
  const ok = r.ok;
  setChip(ok ? "ok" : "err", ok ? "chip_verified" : r.cancelled ? "chip_cancelled" : "chip_errors");
  $("ringArc").style.stroke = ok ? "var(--ok)" : "var(--err)";
  if (ok) { $("pct").textContent = "100"; $("ringArc").style.strokeDashoffset = 0; }
  ringLabel(r.cancelled ? "ring_label_rv" : "ring_done");
  $("phase").textContent = t(ok ? "ph_verified" : r.cancelled ? "ph_cancelled" : "ph_errors");
  $("cur").textContent = "";
  S.rvReport = r; $("footMsg").textContent = rvMsg(r);
  if (r.reports?.length) ["openPdf", "reveal"].forEach((b) => $(b).classList.remove("hide"));
  // Amène le premier clip en erreur à l'écran
  const bad = S.clipState.findIndex((st) => st[0] === "err");
  if (bad >= 0) $("clip" + bad)?.scrollIntoView({ block: "center", behavior: "smooth" });
  $("banner").innerHTML = `<div class="banner ${ok ? "ok" : "err"}">${esc(t(ok ? "rv_banner_ok" : r.cancelled ? "banner_cancel" : "banner_err"))}
    <span>${esc(ok ? t("rv_banner_ok_sub") : r.cancelled ? "" : t("rv_banner_err_sub", { m: r.missing, d: r.mismatched }))}</span></div>`;
  setTimeout(() => ($("banner").innerHTML = ""), 9000);
  if (store.get("sound", true)) ding(ok);
}

// ------------------------------------------------------------------ Divers

function setChip(cls, key) {
  S.chipCls = cls; S.chipKey = key;
  const c = $("chip"); c.className = "chip " + cls; c.textContent = t(key);
}
function log(level, msg) {
  const d = new Date(), tm = d.toTimeString().slice(0, 8);
  $("log").insertAdjacentHTML("beforeend", `<div class="${esc(level)}"><span class="t">${tm}</span>${esc(msg)}</div>`);
  $("log").scrollTop = 1e9;
}
function ding(ok) { try { new Audio("data:audio/wav;base64," + chime(ok)).play().catch(() => {}); } catch {} }

// petit signal sonore généré (deux notes montantes = OK, descendantes = erreur)
function chime(ok) {
  const sr = 22050, notes = ok ? [880, 1320] : [440, 330], dur = 0.16, n = Math.floor(sr * dur * notes.length);
  const buf = new DataView(new ArrayBuffer(44 + n * 2));
  const w = (o, s) => [...s].forEach((c, i) => buf.setUint8(o + i, c.charCodeAt(0)));
  w(0, "RIFF"); buf.setUint32(4, 36 + n * 2, true); w(8, "WAVEfmt "); buf.setUint32(16, 16, true); buf.setUint16(20, 1, true);
  buf.setUint16(22, 1, true); buf.setUint32(24, sr, true); buf.setUint32(28, sr * 2, true); buf.setUint16(32, 2, true);
  buf.setUint16(34, 16, true); w(36, "data"); buf.setUint32(40, n * 2, true);
  for (let i = 0; i < n; i++) {
    const tt = i / sr, f = notes[Math.min(notes.length - 1, Math.floor(tt / dur))], lt = tt % dur;
    const env = Math.min(1, lt * 60) * Math.exp(-lt * 14);
    buf.setInt16(44 + i * 2, Math.sin(2 * Math.PI * f * tt) * env * 9000, true);
  }
  let s = ""; new Uint8Array(buf.buffer).forEach((b) => (s += String.fromCharCode(b)));
  return btoa(s);
}

init();
