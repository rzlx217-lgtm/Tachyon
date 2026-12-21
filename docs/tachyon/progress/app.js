"use strict";

const modules = [
  { name: "Asset staging & blok", desc: "Model, blockstate, OBJ, dan tab kreatif Aeronautics.", value: 85, state: "done", label: "STABIL · POLISH MINOR" },
  { name: "Render kapal 6-DOF", desc: "Model parsial, cahaya blok, dan bagian kendaraan yang bergerak.", value: 65, state: "active", label: "ANIMASI & LIGHTING" },
  { name: "Collision pemain & kapal", desc: "OBB, carry, rescue, dan bentuk blok di sisi klien/server.", value: 85, state: "done", label: "FONDASI SELESAI" },
  { name: "Collision kapal & dunia", desc: "Hull voxel, CCD, kontak terrain, dan benturan antarkapal.", value: 80, state: "done", label: "RAPIER · TERUJI" },
  { name: "Honey Glue & perakitan", desc: "Seleksi komponen, preview, NBT, rollback, serta assembly.", value: 80, state: "done", label: "FONDASI SELESAI" },
  { name: "Roda & suspensi", desc: "Kompresi, steering, spin, dan penyetelan kendaraan.", value: 55, state: "active", label: "POLISH & KONTROL" },
  { name: "Propeler & aerodinamika", desc: "Animasi bilah, wash, gaya dorong, dan sumber tenaga.", value: 45, state: "active", label: "RPM CREATE BERIKUTNYA" },
  { name: "Balon & daya apung", desc: "Burner, gas, panas, dan respons volume udara.", value: 40, state: "active", label: "MODEL FISIKA LANJUTAN" },
  { name: "Kursi & kendali", desc: "Raycast 6-DOF, mouse steering, dan akses kontrol kendaraan.", value: 55, state: "active", label: "KONTROL MASIH DIPERLUAS" },
  { name: "Sistem onboard", desc: "Simulasi Sublevel, tenaga kinetik, mesin, dan redstone di kapal.", value: 0, state: "next", label: "TAHAP 3 · BELUM DIMULAI" },
  { name: "Sensor & Typewriter", desc: "Telemetri dasar, sensor Y/kecepatan, diagram, dan input onboard.", value: 10, state: "active", label: "TELEMETRI · REDSTONE TERBUKA" },
  { name: "GUI & identitas kapal", desc: "Diagram tiga tampak, editor nama, dan layar konfigurasi.", value: null, state: "active", label: "POLISH PENGALAMAN" },
  { name: "Mekanik lanjutan", desc: "Swivel Bearing, docking, winch, spring, dan alat onboard.", value: null, state: "active", label: "WAVE LANJUTAN" },
  { name: "Audio & partikel", desc: "Suara mesin, ban, glue, burner, dan jejak propeler.", value: 55, state: "active", label: "EFEK BERLANJUT" },
  { name: "Save, LAN & lifecycle", desc: "Persistensi tervalidasi, rejoin, sinkronisasi, dan shutdown.", value: 75, state: "done", label: "FONDASI · PLAYTEST" },
  { name: "Kontrol sentuh Android", desc: "Peta sentuh untuk pilot, kemudi, dan panel kendaraan.", value: 45, state: "active", label: "PENYELARASAN BERIKUTNYA" }
];

const grid = document.querySelector("#port-grid");
const count = document.querySelector("#visible-count");
const filters = [...document.querySelectorAll(".filter")];
const stateNames = { done: "MATANG", active: "BERJALAN", next: "BERIKUTNYA" };

function renderModules(filter = "all") {
  const visible = modules.filter((item) => filter === "all" || item.state === filter);
  count.textContent = String(visible.length).padStart(2, "0");
  grid.replaceChildren(...visible.map((item, index) => {
    const article = document.createElement("article");
    article.className = "port-item";
    article.style.animationDelay = `${Math.min(index * 35, 280)}ms`;
    const number = document.createElement("span");
    number.className = "port-no";
    number.textContent = String(modules.indexOf(item) + 1).padStart(2, "0");
    const main = document.createElement("div");
    main.className = "port-main";
    const line = document.createElement("div");
    line.className = "port-name-line";
    const title = document.createElement("b");
    title.className = "port-name";
    title.textContent = item.name;
    const state = document.createElement("span");
    state.className = `port-state ${item.state}`;
    state.textContent = item.label || stateNames[item.state];
    line.append(title, state);
    const desc = document.createElement("p");
    desc.className = "port-desc";
    desc.textContent = item.desc;
    main.append(line, desc);
    let progress;
    if (item.value === null) {
      progress = document.createElement("span");
      progress.className = "no-percent";
      progress.textContent = item.state === "done" ? "LIVE" : "ITERASI";
    } else {
      progress = document.createElement("span");
      progress.className = "port-bar";
      progress.dataset.value = `${item.value}%`;
      progress.dataset.state = item.state;
      progress.setAttribute("role", "img");
      progress.setAttribute("aria-label", `Estimasi port ${item.value} persen`);
      const fill = document.createElement("i");
      fill.style.width = `${item.value}%`;
      progress.append(fill);
    }
    article.append(number, main, progress);
    return article;
  }));
}

renderModules();
filters.forEach((button) => button.addEventListener("click", () => {
  filters.forEach((item) => item.classList.toggle("active", item === button));
  renderModules(button.dataset.filter);
}));

// Mini World is an interactive concept sketch. Each time jump changes only this
// little pixel diorama and the research indicator, never any game state.
const eras = ["0 — PERMULAAN", "1 — API & ALAT", "2 — DESA AWAL", "3 — MEKANIKA", "4 — ERA LANJUT"];
const biomes = ["LEMBAH LUMUT", "PESISIR SENJA", "HUTAN KUNING", "DATARAN BATU"];
let era = 0;
let biome = 0;
let day = 1;
const eraName = document.querySelector("#era-name");
const biomeName = document.querySelector("#biome-name");
const dayCount = document.querySelector("#day-count");
const researchMeter = document.querySelector("#research-meter");
const researchHint = document.querySelector("#research-hint");
const advanceButton = document.querySelector("#advance-era");
const biomeButton = document.querySelector(".window-full");

function setEra(next) {
  era = (next + eras.length) % eras.length;
  day += 24 + era * 11;
  eraName.textContent = eras[era];
  dayCount.textContent = String(day).padStart(3, "0");
  const insight = Math.min(era, 5);
  researchMeter.style.width = `${Math.max(8, insight * 20)}%`;
  researchHint.textContent = `${insight} / 5 PENGETAHUAN BARU`;
  const order = ["MENUNGGU RISET", "1 NODE TERBUKA", "2 NODE TERBUKA", "3 NODE TERBUKA", "RISET LANJUTAN TERBUKA"];
  document.querySelector(".unlock-box>b").innerHTML = `<span class="lock-pixel">${era ? "✦" : "▣"}</span> ${order[era]}`;
  document.querySelectorAll(".era-step").forEach((step, index) => step.classList.toggle("era-current", index === era));
}

advanceButton.addEventListener("click", () => setEra(era + 1));
biomeButton.addEventListener("click", () => {
  biome = (biome + 1) % biomes.length;
  biomeName.textContent = biomes[biome];
  day += 1;
  dayCount.textContent = String(day).padStart(3, "0");
  biomeButton.classList.add("is-spinning");
  window.setTimeout(() => biomeButton.classList.remove("is-spinning"), 380);
});

const canvas = document.querySelector("#world-canvas");
const ctx = canvas.getContext("2d", { alpha: false });
const palettes = [
  { sky: ["#25304c", "#65728b", "#e8a071"], water: "#4b7580", land: "#607449", dark: "#3b4a39", roof: "#70475a", house: "#d3ac79", accent: "#d3a35d" },
  { sky: ["#29264c", "#95677c", "#f0ad72"], water: "#456a82", land: "#677749", dark: "#45513e", roof: "#715268", house: "#dab389", accent: "#e2ac68" },
  { sky: ["#243c4a", "#798b76", "#e3b36e"], water: "#456a69", land: "#7b7845", dark: "#565339", roof: "#86563f", house: "#dfbd82", accent: "#d4ba69" },
  { sky: ["#242b4a", "#656b84", "#dd9875"], water: "#506a79", land: "#6d745b", dark: "#484b48", roof: "#695267", house: "#c9ae9a", accent: "#b7c2b4" }
];
let tick = 0;
let raf = 0;
let lastPaint = 0;
const reduceMotion = matchMedia("(prefers-reduced-motion: reduce)");

function rect(x, y, w, h, color) {
  ctx.fillStyle = color;
  ctx.fillRect(Math.round(x), Math.round(y), Math.round(w), Math.round(h));
}
function drawCloud(x, y, width, color) {
  const shift = Math.floor((tick * .025 + x + biome * 23) % 350) - 24;
  rect(shift, y, width, 4, color);
  rect(shift + 5, y - 4, width - 13, 5, color);
  rect(shift + 11, y - 7, Math.max(8, width - 28), 4, color);
}
function drawMountain(x, base, height, width, color) {
  for (let row = 0; row < height; row += 3) {
    const spread = Math.floor((row / height) * width / 2);
    rect(x + width / 2 - spread, base - height + row, spread * 2, 4, color);
  }
  rect(x + width * .42, base - height + 9, 10, 3, "#b5a3a6");
}
function drawTree(x, y, s, leaf, trunk) {
  rect(x + 5 * s, y, 5 * s, 4 * s, leaf);
  rect(x + 2 * s, y + 4 * s, 11 * s, 4 * s, leaf);
  rect(x, y + 8 * s, 15 * s, 5 * s, leaf);
  rect(x + 5 * s, y + 13 * s, 5 * s, 6 * s, trunk);
  rect(x + 2 * s, y + 7 * s, 3 * s, 3 * s, "#b0bb71");
}
function drawPerson(x, y, shirt, phase) {
  const step = tick % 28 < 14 ? 0 : 2;
  const bob = tick % 100 < 2 && phase === 1 ? -2 : 0;
  rect(x + 2, y - 7 + bob, 5, 5, "#d7a57e");
  rect(x + 1, y - 8 + bob, 6, 2, "#443c43");
  rect(x, y - 2 + bob, 9, 6, shirt);
  rect(x + 1 - step / 2, y + 4 + bob, 3, 5, "#384659");
  rect(x + 5 + step / 2, y + 4 + bob, 3, 5, "#384659");
  rect(x - 2, y, 2, 4, "#d7a57e");
}
function drawWorld() {
  if (!ctx) return;
  const p = palettes[biome];
  const grad = ctx.createLinearGradient(0, 0, 0, 135);
  grad.addColorStop(0, p.sky[0]); grad.addColorStop(.65, p.sky[1]); grad.addColorStop(1, p.sky[2]);
  rect(0, 0, 320, 190, "#26324c"); ctx.fillStyle = grad; ctx.fillRect(0, 0, 320, 139);
  // Tiny sky pixels and a stepping sun preserve the intentionally low-res look.
  for (let i = 0; i < 19; i++) {
    const x = (i * 67 + 13) % 316, y = (i * 31 + 15) % 68;
    rect(x, y, i % 4 === 0 ? 2 : 1, 1, i % 3 ? "#f7d3aa" : "#c9c1d6");
  }
  const sunX = 224 - biome * 9, sunY = 43 + biome * 2;
  rect(sunX + 8, sunY, 30, 4, "#ffd88f"); rect(sunX + 4, sunY + 4, 38, 25, "#ffd88f");
  rect(sunX, sunY + 9, 46, 15, "#ffd88f"); rect(sunX + 4, sunY + 29, 38, 4, "#ffd88f");
  rect(sunX + 5, sunY + 15, 36, 3, "#ffbd83");
  drawCloud(25, 33, 37, "#b8b2c1"); drawCloud(176, 23, 43, "#9396ad");
  drawMountain(-14, 126, 42, 97, "#515975"); drawMountain(63, 131, 56, 122, "#535b71"); drawMountain(211, 128, 44, 111, "#505970");
  // Water, far bank, and pixel steps in the grass.
  rect(0, 122, 320, 20, "#64745c"); rect(0, 135, 320, 30, p.water);
  rect(0, 137, 84, 3, "#81917b"); rect(188, 135, 132, 3, "#879078");
  rect(0, 149, 320, 2, "#69909a"); rect(43, 158, 39, 2, "#8ba0a0"); rect(234, 153, 48, 2, "#8ba0a0");
  rect(0, 164, 320, 26, p.land); rect(0, 164, 320, 4, p.dark);
  rect(0, 169, 77, 2, "#81905b"); rect(147, 166, 72, 3, "#81905b"); rect(249, 172, 71, 2, "#81905b");
  // Little cottages cluster around the communal fire.
  const houses = [[53, 122, .8], [110, 119, 1], [231, 125, .78]];
  houses.forEach(([hx, hy, scale], index) => {
    const s = scale, w = 29 * s, h = 25 * s;
    rect(hx + 3 * s, hy + 13 * s, w - 6 * s, h - 7 * s, p.house);
    rect(hx, hy + 10 * s, w, 5 * s, p.roof); rect(hx + 5 * s, hy + 5 * s, w - 10 * s, 6 * s, p.roof); rect(hx + 11 * s, hy, w - 18 * s, 6 * s, p.roof);
    rect(hx + 7 * s, hy + 16 * s, 5 * s, 7 * s, "#29334a"); rect(hx + 18 * s, hy + 16 * s, 5 * s, 5 * s, "#a8b6a4");
    rect(hx + 18 * s, hy + 16 * s, 1, 5, "#52626a");
    if (index === 1) { rect(hx + 20, hy - 9, 4, 9, "#826257"); rect(hx + 20, hy - 10, 4, 2, "#d29c73"); }
  });
  // A storehouse and crops are the first sign of shared planning.
  rect(176, 138, 23, 15, "#ba9867"); rect(173, 134, 29, 5, "#71556a"); rect(181, 141, 5, 12, "#2e3946");
  for (let i = 0; i < 4; i++) { rect(205 + i * 8, 159 - (i % 2), 4, 6, "#6f9a57"); rect(206 + i * 8, 157 - (i % 2), 2, 2, "#b6c06b"); }
  drawTree(25, 133, 1.5, "#49684d", "#57493e"); drawTree(288, 128, 1.8, "#45664b", "#51453e"); drawTree(265, 151, 1, "#708452", "#625044");
  // Fire and smoke animate at low cadence, as if watched in a tiny simulation.
  rect(96, 154, 16, 4, "#55443e"); rect(98, 151, 12, 3, "#9e734c");
  const flick = Math.floor(tick / 7) % 3;
  rect(101, 146 - flick, 6, 5 + flick, "#ffb85e"); rect(103, 143 - flick, 3, 5, "#fff0a0");
  rect(108 + (tick % 13 < 7 ? 0 : 1), 140 - flick, 2, 2, "#f4c68a");
  drawPerson(89 + Math.sin(tick / 31) * 3, 159, "#8d85c0", 0);
  drawPerson(117 + Math.sin(tick / 37) * 3, 158, "#d18565", 1);
  drawPerson(202 + Math.sin(tick / 43) * 3, 162, "#7b9d89", 1);
  // Sparkles are sparse and legible at native resolution.
  if (tick % 37 < 14) rect(123, 147, 2, 2, "#f7e49a");
  if (tick % 53 < 13) rect(219, 142, 2, 2, "#c8dca5");
}

function animate(now) {
  raf = requestAnimationFrame(animate);
  if (document.hidden || (reduceMotion.matches && tick > 0)) return;
  if (now - lastPaint < 95) return;
  lastPaint = now;
  tick += 1;
  drawWorld();
}
drawWorld();
raf = requestAnimationFrame(animate);
document.addEventListener("visibilitychange", () => {
  if (document.hidden) cancelAnimationFrame(raf);
  else raf = requestAnimationFrame(animate);
});

const menuToggle = document.querySelector(".menu-toggle");
const nav = document.querySelector(".main-nav");
menuToggle.addEventListener("click", () => {
  const open = menuToggle.getAttribute("aria-expanded") !== "true";
  menuToggle.setAttribute("aria-expanded", String(open));
  menuToggle.setAttribute("aria-label", open ? "Tutup navigasi" : "Buka navigasi");
  nav.classList.toggle("open", open);
});
nav.querySelectorAll("a").forEach((link) => link.addEventListener("click", () => {
  nav.classList.remove("open");
  menuToggle.setAttribute("aria-expanded", "false");
  menuToggle.setAttribute("aria-label", "Buka navigasi");
}));

if ("IntersectionObserver" in window && !reduceMotion.matches) {
  const observer = new IntersectionObserver((entries) => entries.forEach((entry) => {
    if (entry.isIntersecting) { entry.target.classList.add("in-view"); observer.unobserve(entry.target); }
  }), { threshold: .08, rootMargin: "0px 0px -28px 0px" });
  document.querySelectorAll(".section-heading,.phase,.roadmap-note,.civilization-card,.idea-pillars article,.update-row,.verification-banner").forEach((el) => {
    el.classList.add("reveal"); observer.observe(el);
  });
}
