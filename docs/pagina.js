prepararIdioma();

function entrada(hero) {
if (matchMedia('(prefers-reduced-motion: reduce)').matches || !hero.animate) return () => {};
const img = hero.querySelector('.scene img'), scene = hero.querySelector('.scene'), mark = hero.querySelector('.brand svg'), word = hero.querySelector('.brand span'), lang = hero.querySelector('.idioma'), lines = [...hero.querySelectorAll('h1 span')], ways = hero.querySelector('.ways');
const out = 'cubic-bezier(.23,1,.32,1)', move = 'cubic-bezier(.77,0,.175,1)', all = [];
let over = false, shade = null;
hero.classList.add('entrando');
const page = document.documentElement;
page.classList.add('fija'); history.scrollRestoration = 'manual'; scrollTo(0, 0);
const disc = document.createElement('div'); disc.className = 'e-disco'; disc.innerHTML = mark.outerHTML; hero.appendChild(disc);
const zoom = hero.getBoundingClientRect().width / hero.offsetWidth || 1;
const size = Math.min(200, hero.offsetWidth * .34, hero.offsetHeight * .24), cx = hero.offsetWidth / 2, cy = Math.min(hero.offsetHeight, innerHeight) / 2;
disc.style.width = disc.style.height = size + 'px';
const at = (x, y, s) => `translate(${x - size / 2}px, ${y - size / 2}px) scale(${s})`;
disc.style.transform = at(cx, cy, 1);
const play = (el, frames, delay, duration, easing) => { const a = el.animate(frames, { delay, duration, easing, fill: 'both' }); all.push(a); return a; };
disc.animate([{ opacity: 0, transform: at(cx, cy, .9) }, { opacity: 1, transform: at(cx, cy, 1) }], { duration: 360, easing: out });
const spin = disc.firstElementChild.animate([{ transform: 'rotate(0deg)' }, { transform: 'rotate(360deg)' }], { duration: 900, iterations: Infinity });
const end = () => {
if (over) return; over = true;
removeEventListener('click', end);
page.classList.remove('fija'); history.scrollRestoration = 'auto';
all.forEach((a) => a.cancel()); spin.cancel(); disc.remove(); if (shade) shade.remove();
hero.classList.add('e-lista'); mark.style.opacity = '';
};
const cover = () => {
const W = img.naturalWidth, H = img.naturalHeight, tall = H > W;
const T = tall ? { w: 1170, h: 2532, tv: 'M52 1104L1124 1108L1122 1720L56 1696Z', phone: 'M175 1690L345 1682Q389 1680 389 1722L391 2190Q391 2233 350 2237L178 2256Q135 2260 135 2215L133 1734Q133 1692 175 1690Z', pc: 'M584 1716L1134 1746L1116 2084L552 2040Z' }
: { w: 2420, h: 1512.5, tv: 'M922 111L2370 95L2356 917L924 904Z', phone: 'M1394 838L1532 835Q1574 834 1574 874L1572 1290Q1572 1332 1530 1334L1392 1342Q1351 1344 1351 1302L1352 880Q1352 839 1394 838Z', pc: 'M1700 850L2390 864L2378 1268L1674 1234Z' };
const w = img.offsetWidth, h = img.offsetHeight, k = Math.max(w / T.w, h / T.h), p = getComputedStyle(img).objectPosition.split(' ').map((v) => parseFloat(v) / 100);
shade = document.createElement('div'); shade.className = 'e-sombra';
shade.style.cssText = `left:${img.offsetLeft + (w - T.w * k) * p[0]}px;top:${img.offsetTop + (h - T.h * k) * p[1]}px;width:${T.w * k}px;height:${T.h * k}px`;
shade.innerHTML = `<svg viewBox="0 0 ${T.w} ${T.h}" width="100%" height="100%" style="display:block"><mask id="e-m"><rect width="100%" height="100%" fill="#fff"/><path d="${T.tv}"/><path d="${T.phone}"/><path d="${T.pc}"/></mask><path class="tv" d="${T.tv}"/><path class="phone" d="${T.phone}" stroke="#000" stroke-width="3"/><path class="pc" d="${T.pc}" stroke="#000" stroke-width="3"/><g class="room"><rect x="-1%" y="-1%" width="102%" height="102%" mask="url(#e-m)"/></g></svg>`;
scene.appendChild(shade);
};
const go = () => {
if (over) return;
cover(); hero.classList.add('e-lista');
const box = hero.getBoundingClientRect(), m = mark.getBoundingClientRect(), x = (m.left + m.width / 2 - box.left) / zoom, y = (m.top + m.height / 2 - box.top) / zoom;
const turn = spin.effect.getComputedTiming().progress * 360; spin.cancel();
play(disc.firstElementChild, [{ transform: `rotate(${turn}deg)` }, { transform: `rotate(${turn > 180 ? 720 : 360}deg)` }], 0, 900, 'cubic-bezier(.3,.6,.3,1)');
play(disc, [{ transform: at(cx, cy, 1) }, { transform: at(x, y, m.width / zoom / size) }], 80, 820, move);
play(mark, [{ opacity: 0 }, { opacity: 0 }], 0, 900, 'linear');
play(word, [{ opacity: 0, transform: 'translateX(-8px)' }, { opacity: 1, transform: 'none' }], 820, 420, out);
play(scene, [{ transform: 'scale(1.045)' }, { transform: 'none' }], 200, 1900, out);
const on = [{ opacity: 1 }, { opacity: .35, offset: .25 }, { opacity: .62, offset: .42 }, { opacity: 0 }];
play(shade.querySelector('.tv'), on, 420, 420, 'linear');
play(shade.querySelector('.phone'), on, 640, 320, 'linear');
play(shade.querySelector('.pc'), on, 780, 320, 'linear');
play(shade.querySelector('.room'), [{ opacity: 1 }, { opacity: 0 }], 960, 1000, 'cubic-bezier(.4,0,.3,1)');
lines.forEach((l, i) => play(l, [{ opacity: 0, transform: 'translateY(26px)' }, { opacity: 1, transform: 'none' }], 900 + i * 80, 620, out));
play(ways, [{ opacity: 0, transform: 'translateY(16px)' }, { opacity: 1, transform: 'none' }], 1220, 540, out);
play(lang, [{ opacity: 0 }, { opacity: 1 }], 1220, 540, out);
all[1].finished.then(() => { if (!over) { all[2].cancel(); disc.style.visibility = 'hidden'; } }, () => {});
Promise.all(all.map((a) => a.finished)).then(end, () => {});
};
setTimeout(() => { if (!over) addEventListener('click', end); }, 120);
setTimeout(end, 7000);
const least = new Promise((r) => setTimeout(r, 620)), most = new Promise((r) => setTimeout(r, 3000));
Promise.all([least, Promise.race([most, img.decode().catch(() => {})])]).then(() => { try { if (img.naturalWidth) go(); else end(); } catch (e) { end(); } });
return end;
}
if (performance.getEntriesByType("navigation")[0]?.type !== "back_forward" && !location.hash) entrada(document.querySelector(".hero"));
document.documentElement.classList.remove("esperando");

const agent = navigator.userAgent;
const device = /iPhone|iPad|iPod/.test(agent) || (/Macintosh/.test(agent) && navigator.maxTouchPoints > 1) ? "iphone" : /Android/.test(agent) ? "android" : /Windows NT/.test(agent) ? "windows" : "other";
const ways = [...document.querySelectorAll(".way, .f-botones a")].map(link => [link.dataset.para || link.id, link]);
const ask = document.getElementById("ask");
const [title, words, go, back] = ["ask-title", "ask-words", "ask-go", "ask-back"].map(id => document.getElementById(id));
let ready = null;

if (device === "windows") {
  for (const [kind, link] of ways) link.classList.toggle("first", kind === "windows");
}
document.getElementById("iphone").hidden = device !== "iphone";

function show(heading, text, link) {
  title.textContent = heading;
  words.textContent = text;
  go.hidden = !link;
  if (link) go.href = link;
  back.textContent = texto(link ? "cancelar" : "entendido");
  ask.showModal();
  back.focus();
}

function warning(kind) {
  if (device === "iphone") return [texto("iphoneTitulo"), texto("iphoneTexto")];
  if (kind === "windows" && device === "android") return [texto("paraPcTitulo"), texto("paraPcTexto")];
  if (kind === "android" && device === "windows") return [texto("paraCelularTitulo"), texto("paraCelularTexto")];
  return null;
}

for (const [kind, link] of ways) {
  link.addEventListener("click", event => {
    const file = link.href.split("/").pop();
    if (ready && !ready.includes(file)) {
      event.preventDefault();
      return show(texto("preparandoTitulo"), texto("preparandoTexto"));
    }
    const warned = warning(kind);
    if (warned) {
      event.preventDefault();
      return show(...warned, link.href);
    }
    const help = document.getElementById(`help-${kind}`);
    help.open = true;
    help.scrollIntoView({ block: "center", behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth" });
  });
}
go.addEventListener("click", () => ask.close());
back.addEventListener("click", () => ask.close());
ask.addEventListener("click", event => { if (event.target === ask) ask.close(); });

fetch("https://api.github.com/repos/Eduardo2506/VinylPC-Phone/releases/tags/descargar")
  .then(answer => answer.ok ? answer.json() : answer.status === 404 ? { assets: [] } : null)
  .then(page => { if (page) ready = page.assets.map(file => file.name); })
  .catch(() => {});

function letra(root) {
const lines = [...root.querySelectorAll('.line')], stack = root.querySelector('.stack'), btn = root.querySelector('.pause');
const n = lines.length / 3;
let at = n + 1, timers = [], playing = true, seen = true;
const clear = () => { timers.forEach(clearTimeout); timers = []; };
const later = (f, ms) => timers.push(setTimeout(f, ms));
const place = () => { stack.style.transform = 'translateY(' + -lines[at].offsetTop + 'px)'; };
const show = (all) => {
clear();
lines.forEach((l, i) => { l.classList.toggle('on', i === at); if (i !== at) for (const w of l.children) w.classList.remove('sung'); });
place();
const words = [...lines[at].children];
if (all) { words.forEach((w) => w.classList.add('sung')); return; }
const step = Math.min(340, 2300 / words.length);
words.forEach((w, k) => later(() => w.classList.add('sung'), 260 + k * step));
later(next, 3300);
};
const next = () => {
if (at + 1 >= 2 * n) {
root.classList.add('jump'); at -= n;
lines.forEach((l, i) => { l.classList.toggle('on', i === at); for (const w of l.children) w.classList.toggle('sung', i === at); });
place(); void stack.offsetHeight; root.classList.remove('jump');
}
at++; show();
};
const set = (on) => { playing = on; root.classList.toggle('stopped', !on); nombrar(btn, on ? 'pausar' : 'reproducir'); if (on && seen) show(); else show(true); };
const tap = () => set(!playing);
const pick = (e) => { const l = e.target.closest('.line'); if (!l) return; const i = lines.indexOf(l); at = n + (i % n); set(true); };
const size = () => { root.classList.add('jump'); place(); void stack.offsetHeight; root.classList.remove('jump'); };
const reword = () => { size(); show(!playing || !seen); };
btn.addEventListener('click', tap); stack.addEventListener('click', pick); addEventListener('resize', size); addEventListener('idioma', reword);
const io = new IntersectionObserver(([e]) => { const was = seen; seen = e.isIntersecting; if (was && !seen) clear(); if (!was && seen && playing) show(); });
io.observe(root); show();
if (document.fonts) document.fonts.ready.then(size);
return () => { clear(); io.disconnect(); btn.removeEventListener('click', tap); stack.removeEventListener('click', pick); removeEventListener('resize', size); removeEventListener('idioma', reword); };
}
letra(document.getElementById("letra"));

function ambiente(root) {
const songs = [{"c": ["#b2a8e0", "#b2a8e0"], "f": "imagenes/ambiente-fondo-0.webp"}, {"c": ["#39e09b", "#94e0ba"], "f": "imagenes/ambiente-fondo-1.webp"}, {"c": ["#53e0df", "#acd5e0"], "f": "imagenes/ambiente-fondo-2.webp"}, {"c": ["#e07861", "#e07861"], "f": "imagenes/ambiente-fondo-3.webp"}, {"c": ["#6aa1e0", "#dadde0"], "f": "imagenes/ambiente-fondo-4.webp"}, {"c": ["#9dc5e0", "#9dc5e0"], "f": "imagenes/ambiente-fondo-5.webp"}, {"c": ["#e0221b", "#e0665b"], "f": "imagenes/ambiente-fondo-6.webp"}];
const $ = (q) => root.querySelector(q), $$ = (q) => [...root.querySelectorAll(q)];
const cards = $$('.card'), items = $$('.item'), nows = $$('.now'), hues = $$('.hue i'), walls = $$('.wall i');
const canvas = $('.pc canvas'), ctx = canvas.getContext('2d'), dusk = $('.dusk'), btn = $('.pause');
const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
const n = songs.length, W = canvas.width, H = canvas.height, U = H / 1080, SEG = 1536, mod = (a, b) => ((a % b) + b) % b;
let ready = false, at = 0, playing = true, seen = false, raf = 0, last = 0, turn = 0, top = 0;
const PLACES = [[0, 1, 0, 1], [200, .84, .7, 1], [305, .72, .73, 1], [366, .63, .75, 0]];
const rowY = (s) => s < 0 ? 416 + 46 * s : 416 + 73 * Math.min(s, 1) + 62 * Math.max(s - 1, 0);
const rgb = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16) / 255);
let tones = songs[0].c.map(rgb);
const swap = (pair, style, fast) => {
const up = pair[1 - top], down = pair[top];
Object.assign(up.style, style); up.style.zIndex = 1; down.style.zIndex = 0;
if (!fast) up.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 700, easing: 'cubic-bezier(.23,1,.32,1)' });
};
const show = (fast) => {
const s = songs[at];
root.style.setProperty('--a', s.c[0]);
swap(hues, { backgroundImage: `linear-gradient(90deg, ${s.c[0]} 30%, ${s.c[1]} 72%)` }, fast);
swap(walls, { backgroundImage: `url("${s.f}")` }, fast);
top = 1 - top;
cards.forEach((c, i) => {
const away = mod(i - at + 3, n) - 3, p = PLACES[Math.abs(away)], side = Math.sign(away);
c.style.transform = `perspective(57.3cqw) translateX(${side * p[0] / 19.2}cqw) rotateY(${-side * p[2]}rad) scale(${p[1]})`;
c.style.opacity = p[3]; c.style.zIndex = 5 - Math.abs(away); c.style.visibility = p[3] ? '' : 'hidden';
c.tabIndex = p[3] ? 0 : -1; if (away) c.removeAttribute('aria-current'); else c.setAttribute('aria-current', 'true');
});
items.forEach((r, i) => {
const slot = mod(i - at + 1, 2 * n) - 1;
r.style.transform = `translateY(${rowY(slot) / 19.2}cqw)`;
r.style.opacity = slot < 0 || slot > 7 ? 0 : 1 - Math.min(Math.max((slot - 5.6) / 2.6, 0), 1);
r.style.zIndex = slot ? 0 : 1; r.classList.toggle('on', slot === 0);
});
nows.forEach((e, i) => e.classList.toggle('on', i === at));
turn = 0;
};
const smooth = (a, b, x) => { x = Math.min(Math.max((x - a) / (b - a), 0), 1); return x * x * (3 - 2 * x); };
const SCALE = 1.19, DEPTH = Math.ceil(56 * 2.56 * U), px = [], half = 1920 + 1080;
for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
const l = x, r = W - 1 - x, t = y, b = H - 1 - y, far = Math.min(l, r, t, b);
if (far >= DEPTH) { x = W - DEPTH - 1; continue; }
let along;
if (far === t) along = l < r ? (l < DEPTH ? l - t * t / Math.max(l, 1) : l) : (r < DEPTH ? W - r + t * t / Math.max(r, 1) : l);
else if (far === r) along = W + (t < DEPTH ? t - r * r / Math.max(t, 1) : b < DEPTH ? H - b + r * r / Math.max(b, 1) : t);
else if (far === b) along = W + H + (r < DEPTH ? r - b * b / Math.max(r, 1) : l < DEPTH ? W - l + b * b / Math.max(l, 1) : r);
else along = 2 * W + H + (b < DEPTH ? b - l * l / Math.max(b, 1) : t < DEPTH ? H - t + l * l / Math.max(t, 1) : b);
px.push((y * W + x) * 4, Math.floor(mod(along / (2 * (W + H)), 1) * SEG) % SEG, far / U);
}
const P = Int32Array.from(px), img = ctx.createImageData(W, H), out = img.data;
const G = Array.from({ length: 5 }, () => new Float32Array(SEG)), T = new Float32Array(SEG * 3);
const EXP = Float32Array.from({ length: 256 }, (_, i) => Math.exp(-i / 32)), BELL = Float32Array.from({ length: 256 }, (_, i) => Math.exp(-((i / 100) ** 2)));
let lap = .06, push = 0, hold = 0, level = .55, rest = 9, on = still ? 1 : 0, w0 = 0, w1 = .37, clockT = 0, beat = 0;
const ink = tones.map((t) => [...t]);
const light = (dt) => {
const go = (now, to, up, down) => now + (to - now) * (1 - Math.exp(-dt * (to > now ? up : down)));
on = go(on, playing ? 1 : 0, 3, 1.7); rest += dt;
if (playing && !still) {
clockT += dt;
if (clockT > .64) { clockT -= .64; beat++; push = beat % 2 ? .92 : .7; level = Math.max(level, push); rest = 0; hold = .17; }
}
hold -= dt; if (hold <= 0) push *= Math.exp(-dt / .12);
if (rest > .12) level = go(level, still ? .62 : .42, 3, 3.6);
if (!still) { lap = mod(lap + dt * (.085 + .56 * push), 1); w0 = mod(w0 + dt * (.022 + .12 * push), 1); w1 = mod(w1 - dt * (.013 - .05 * push), 1); }
for (let k = 0; k < 2; k++) for (let c = 0; c < 3; c++) ink[k][c] = still ? tones[k][c] : go(ink[k][c], tones[k][c], 3.4, 3.4);
for (let i = 0; i < SEG; i++) {
const a = i / SEG, tr = mod(a - lap, 1) * 2, pl = tr % 1;
const own = .5 + .5 * Math.min(smooth(0, .08, pl), 1 - smooth(.9, 1, pl)), first = tr < 1 ? own : 1 - own;
const lit = Math.pow(Math.min(pl / .87, 1), 1.2) * (1 - smooth(.86, .995, pl)) * level;
let bump = .5 + .5 * (.62 * Math.sin((a - w0) * 94.25) + .38 * Math.sin((a - w1) * 56.55));
const al = (a * 2 * half) % half, near = Math.min(al, Math.abs(al - 1920), half - al), q = 170 * SCALE;
bump = .32 + (bump - .32) * smooth(q * .25, q, near);
G[0][i] = (.2 + 3.7 * lit * Math.sqrt(lit) * (.8 + .4 * bump)) * on; G[1][i] = 32 / ((2.4 + 2.6 * lit) * SCALE);
G[2][i] = (.08 + 1.24 * lit) * on; const wide = (10 + lit * (9 + 27 * bump)) * SCALE; G[3][i] = 100 / wide;
for (let c = 0; c < 3; c++) T[i * 3 + c] = ink[0][c] * first + ink[1][c] * (1 - first);
}
for (let k = 0; k < P.length; k += 3) {
const o = P[k], s = P[k + 1], f = P[k + 2], e1 = f * G[1][s] | 0, e2 = f * G[3][s] | 0;
const e = (e1 < 256 ? G[0][s] * EXP[e1] : 0) + (e2 < 256 ? G[2][s] * BELL[e2] : 0);
const w = e > 1 ? Math.min((e - 1) * .2, .62) : 0;
for (let c = 0; c < 3; c++) out[o + c] = (T[s * 3 + c] * (1 - w) + w) * 255;
out[o + 3] = Math.min(e, 1) * 255;
}
ctx.putImageData(img, 0, 0);
dusk.style.opacity = .9 - on * (.42 + .5 * Math.min(level, 1)) ;
};
const frame = (now) => {
raf = requestAnimationFrame(frame);
if (now - last < 30) return;
const dt = Math.min((now - last) / 1000, .05); last = now;
light(dt); if (playing && (turn += dt) > 6) pick(at + 1);
};
const wake = () => { cancelAnimationFrame(raf); if (still) light(9); else if (seen && !document.hidden) { last = performance.now(); raf = requestAnimationFrame(frame); } };
const set = (v) => { playing = v; root.classList.toggle('stopped', !v); nombrar(btn, v ? 'luzPausar' : 'luzEncender'); if (still) light(9); };
const pick = (i) => { at = mod(i, n); tones = songs[at].c.map(rgb); show(); if (still) light(9); };
const tap = () => set(!playing);
btn.addEventListener('click', tap);
cards.forEach((c, i) => c.onclick = () => { if (i === at) return tap(); pick(i); if (!playing) set(true); });
const io = new IntersectionObserver(([e]) => { seen = e.isIntersecting; if (seen && !ready) { ready = true; songs.forEach((s) => { new Image().src = s.f; }); } wake(); });
io.observe(root); document.addEventListener('visibilitychange', wake); show(true); light(.4);
return () => { cancelAnimationFrame(raf); io.disconnect(); btn.removeEventListener('click', tap); document.removeEventListener('visibilitychange', wake); };
}
ambiente(document.getElementById("ambiente"));

function sigue(root) {
const mesa = root.querySelector('.mesa'), fly = root.querySelector('.vuela'), devs = [...root.querySelectorAll('.eq-dev')];
const still = matchMedia('(prefers-reduced-motion: reduce)').matches, tour = ['cel', 'pc', 'cel', 'tv'];
let on = 'cel', step = 0, sec = 67, seen = false, mine = false, left = 0, wait = 0, tick = 0, run = null;
const box = (e) => {
const s = e.getBoundingClientRect(), m = mesa.getBoundingClientRect(), z = m.width / mesa.offsetWidth || 1;
return [(s.left - m.left) / z, (s.top - m.top) / z, s.width / z / 300];
};
const slot = (d) => {
return box(root.querySelector(`.${d}-d .hueco`));
};
const css = ([x, y, k]) => `translate(${x}px, ${y}px) scale(${k})`;
const here = () => box(fly);
const place = () => { if (run) { run.cancel(); run = null; } fly.style.transform = css(slot(on)); };
const paint = () => {
const t = Math.floor(sec / 60) + ':' + String(sec % 60).padStart(2, '0');
root.querySelectorAll('.va').forEach((e) => { e.textContent = t; });
root.querySelectorAll('.linea i').forEach((e) => { e.style.transform = `scaleX(${sec / 192})`; });
};
const move = (d) => {
if (d === on) return;
const a = here(), b = slot(d); on = d;
root.classList.remove('en-cel', 'en-pc', 'en-tv'); root.classList.add('en-' + d);
if (run) run.cancel();
fly.style.transform = css(b);
if (still) { fly.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 300 }); return; }
const lift = Math.min(90, 30 + Math.hypot(b[0] - a[0], b[1] - a[1]) * .12), n = 14, frames = [];
for (let i = 0; i <= n; i++) {
const t = i / n, up = 4 * t * (1 - t), k = a[2] + (b[2] - a[2]) * t, big = k * (1 + .1 * up), off = (big - k) * 150;
frames.push({ transform: css([a[0] + (b[0] - a[0]) * t - off, a[1] + (b[1] - a[1]) * t - lift * up - off, big]) });
}
run = fly.animate(frames, { duration: 850, easing: 'cubic-bezier(.77,0,.175,1)' });
};
const auto = () => { clearTimeout(wait); if (seen && !mine && !still && left > 0) wait = setTimeout(() => { left--; step = (step + 1) % tour.length; move(tour[step]); auto(); }, left === tour.length ? 2200 : 3600); };
const beat = () => { clearInterval(tick); if (seen) tick = setInterval(() => { sec = sec >= 191 ? 67 : sec + 1; paint(); }, 1000); };
const pick = (e) => { mine = true; clearTimeout(wait); move(e.currentTarget.dataset.en); };
devs.forEach((d) => d.addEventListener('click', pick)); addEventListener('resize', place);
root.classList.add('en-cel'); place(); paint();
const io = new IntersectionObserver(([e]) => { seen = e.isIntersecting; if (seen && step === 0) left = tour.length; auto(); beat(); }, { threshold: .35 });
io.observe(mesa);
return () => { clearTimeout(wait); clearInterval(tick); io.disconnect(); devs.forEach((d) => d.removeEventListener('click', pick)); removeEventListener('resize', place); };
}
sigue(document.getElementById("sigue"));

function cara(root) {
const $ = (s) => root.querySelector(s), $$ = (s) => [...root.querySelectorAll(s)];
const box = $('.repro'), caja = $('.caja'), gira = $('.gira'), tabs = $$('.estilos button'), names = ['disco', 'poster', 'linea', 'reloj'];
const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
let on = 0, sec = 70, seen = false, mine = false, left = 0, wait = 0, tick = 0, spin = null;
const spot = () => {
const w = box.clientWidth, h = box.clientHeight, small = w < h, k = w / 1280;
const deck = small ? w * .985 : Math.min(h / 1.406, w * .485), top = (h - deck * 1.406) / 2;
const pu = small ? w * .88 : Math.min(h * 1.02, w * .5), pk = pu / 640;
if (on === 0) { const r = .526 * 1.406 * deck / 2; return { deck, top, pk, x: .162 * deck - r, y: top + .703 * deck - r, s: 2 * r, cut: 'inset(0px 0px 0px 0px round 400px)' }; }
if (on === 1) {
const mx = pu * .04, my = pu * .3, r = pu * .953, s = Math.max(pu, my + r), x = (mx + r - s) / 2, u = 800 / s, px = (n) => (n * u).toFixed(1) + 'px';
return { deck, top, pk, x, y: 0, s, cut: `inset(${px(my - r)} ${px(x + s - mx - r)} ${px(s - my - r)} ${px(mx - r - x)} round ${px(r)})` };
}
if (on === 2) return small ? { deck, top, pk, x: 20, y: 20, s: 60, cut: 'inset(0px 0px 0px 0px round 210px)' } : { deck, top, pk, x: 30 * k, y: 34 * k, s: 84 * k, cut: 'inset(0px 0px 0px 0px round 210px)' };
return small ? { deck, top, pk, x: 20, y: h - 88, s: 54, cut: 'inset(0px 0px 0px 0px round 180px)' } : { deck, top, pk, x: 330 * k, y: h - 122 * k, s: 58 * k, cut: 'inset(0px 0px 0px 0px round 180px)' };
};
const place = (fast) => {
const p = spot();
if (fast) { caja.classList.add('fijo'); }
caja.style.transform = `translate(${p.x}px, ${p.y}px) scale(${p.s / 800})`; caja.style.clipPath = p.cut;
$$('.plato').forEach((e) => { e.style.cssText = `overflow:visible;left:0;top:${p.top}px;width:${p.deck}px;height:${p.deck * 1.406}px`; });
$('.arcos').style.cssText = `overflow:visible;left:0;top:0;width:${1280 * p.pk}px;height:${800 * p.pk}px`;
if (fast) { void caja.offsetWidth; caja.classList.remove('fijo'); }
paint();
};
const paint = () => {
const t = sec / 192, w = box.clientWidth, small = w < box.clientHeight;
const time = Math.floor(sec / 60) + ':' + String(sec % 60).padStart(2, '0');
$$('.va').forEach((e) => { e.textContent = time; });
$$('.brazo').forEach((e) => { e.style.transform = `rotate(${on === 0 ? 98.37 + (113.32 - 98.37) * t : 88}deg)`; });
$('.va-arco').style.strokeDashoffset = 1 - t; $('.punto').style.transform = `rotate(${-16.41 + (42.40 + 16.41) * t}deg)`;
const wide = $('.toda').offsetWidth, edge = small ? 16 : w * .0234, gap = w * .011, lo = edge + wide + gap, hi = Math.max(lo + 1, w * (small ? 1 : .93) - edge - wide - gap), line = lo + (hi - lo) * t;
$('.pasado').style.transform = `translateX(${line - w}px)`; $('.ida').style.transform = `translateX(${line - gap - wide}px)`; $('.toda').style.transform = `translateX(${line + gap}px)`;
$('.hilo i').style.transform = `scaleX(${t})`;
};
const turn = () => {
if (still) return;
if (on === 0) { if (spin) spin.cancel(); spin = gira.animate([{ transform: 'rotate(0deg)' }, { transform: 'rotate(360deg)' }], { duration: 13846, iterations: Infinity, delay: 500 }); if (!seen) spin.pause(); }
else if (spin) {
const m = new DOMMatrix(getComputedStyle(gira).transform), a = Math.atan2(m.b, m.a) * 180 / Math.PI;
spin.cancel(); spin = null; gira.animate([{ transform: `rotate(${a}deg)` }, { transform: 'rotate(0deg)' }], { duration: 700, easing: 'cubic-bezier(.77,0,.175,1)' });
}
};
const show = (i) => {
if (i === on) return; on = i;
names.forEach((n, k) => box.classList.toggle('d-' + n, k === i));
tabs.forEach((b, k) => b.setAttribute('aria-pressed', k === i)); $('.estilos').style.setProperty('--k', i);
place(); turn();
};
const auto = () => { clearTimeout(wait); if (seen && !mine && !still && left > 0) wait = setTimeout(() => { left--; show((on + 1) % 4); auto(); }, left === 4 ? 2600 : 3200); };
const beat = () => { clearInterval(tick); if (seen) tick = setInterval(() => { sec = sec >= 191 ? 70 : sec + 1; paint(); }, 1000); };
const pick = (e) => { mine = true; clearTimeout(wait); show(tabs.indexOf(e.currentTarget)); };
const size = () => place(true);
tabs.forEach((b) => b.addEventListener('click', pick)); addEventListener('resize', size);
place(true); turn(); if (document.fonts) document.fonts.ready.then(size);
const io = new IntersectionObserver(([e]) => { seen = e.isIntersecting; if (seen && on === 0) left = 4; if (spin) { if (seen) spin.play(); else spin.pause(); } auto(); beat(); }, { threshold: .4 });
io.observe(box);
return () => { clearTimeout(wait); clearInterval(tick); io.disconnect(); if (spin) spin.cancel(); tabs.forEach((b) => b.removeEventListener('click', pick)); removeEventListener('resize', size); };
}
cara(document.getElementById("cara"));

function queson(root) {
const songs = [["cancionMarte", "Cometa Once", "imagenes/ambiente-portada-3.webp"], ["cancionSiesta", "Patio Verde", "imagenes/ambiente-portada-1.webp"], ["cancionKilometro", "La Curva", "imagenes/ambiente-portada-6.webp"], ["cancionCafe", "Dos Paraguas", "imagenes/ambiente-portada-2.webp"]];
const shots = [...root.querySelectorAll('.toma')], btn = root.querySelector('button'), dio = root.querySelector('.dio'), art = dio.querySelector('img'), name = dio.querySelector('b'), who = dio.querySelector('i');
let at = 0, wait = 0, busy = false, started = false;
const listen = (i) => {
clearTimeout(wait); busy = true;
root.classList.remove('hallada-s'); root.classList.add('oyendo-s');
wait = setTimeout(() => {
at = i; shots.forEach((s, k) => s.classList.toggle('si', k === i));
}, started ? 300 : 0);
const sharp = shots[i].querySelector('.clara'), ready = Promise.all([sharp, new Image()].map((im, k) => { if (k) im.src = imagen(songs[i][2]); return im.decode ? im.decode().catch(() => {}) : 0; }));
setTimeout(() => ready.then(() => {
name.dataset.t = songs[i][0]; name.innerHTML = texto(songs[i][0]); who.textContent = songs[i][1]; art.src = imagen(songs[i][2]);
root.classList.remove('oyendo-s'); root.classList.add('hallada-s'); busy = false;
}), 3000);
started = true;
};
const next = () => { if (!busy) listen((at + 1) % songs.length); };
btn.addEventListener('click', next);
const io = new IntersectionObserver(([e]) => { if (e.isIntersecting && !started) listen(0); }, { threshold: .45 });
io.observe(root);
return () => { clearTimeout(wait); io.disconnect(); btn.removeEventListener('click', next); };
}
queson(document.getElementById("cancion"));

function trae(root) {
const box = root.querySelector('.t-escena'), plane = root.querySelector('.t-plano'), wave = root.querySelector('.t-onda');
const all = (q) => [...root.querySelectorAll(q)], nodes = all('.t-nodo'), says = all('.t-dice p'), labels = all('.t-sello img'), tones = all('.t-tono i');
const brings = [[6, 3, 0], [0, 5, 1], [1, 4, 3], [3, 6, 2], [2, 0, 5]], src = ["imagenes/ambiente-portada-0.webp", "imagenes/ambiente-portada-1.webp", "imagenes/ambiente-portada-2.webp", "imagenes/ambiente-portada-3.webp", "imagenes/ambiente-portada-4.webp", "imagenes/ambiente-portada-5.webp", "imagenes/ambiente-portada-6.webp"];
const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
let on = 0, seen = false, held = false, turn = 0, timers = [], k = .6;
const fit = () => { const w = box.clientWidth, h = box.clientHeight; k = Math.max(w / 2400 * (w < 641 ? 1.75 : 1.06), Math.min(h / 1200, w / 1500)); plane.style.setProperty('--k', k); };
const mark = (list, i) => list.forEach((e, n) => e.classList.toggle('si', n === i));
const land = (i) => { mark(labels, i); mark(tones, i); if (!still) wave.animate([{ transform: 'scale(.36)', opacity: 1 }, { transform: 'scale(1)', opacity: 0 }], { duration: 900, easing: 'cubic-bezier(.23,1,.32,1)' }); };
const fly = (i, n) => {
const e = new Image(); e.src = imagen(src[i]); e.alt = ''; e.className = 't-viaja'; box.appendChild(e);
const s = e.offsetWidth / 2, icon = n.firstElementChild, a = [n.offsetLeft + n.offsetWidth / 2, n.offsetTop + icon.offsetHeight / 2], b = [box.clientWidth / 2, box.clientHeight - (1200 - 708) * k];
const c = [(a[0] * 1.2 + b[0] * .8) / 2, Math.min(a[1], b[1]) - box.clientHeight * .06], f = [];
for (let j = 0; j <= 18; j++) {
const t = j / 18, q = 1 - t, x = q * q * a[0] + 2 * q * t * c[0] + t * t * b[0], y = q * q * a[1] + 2 * q * t * c[1] + t * t * b[1], flat = Math.max(0, (t - .45) / .55);
f.push({ transform: `translate(${x - s}px, ${y - s}px) perspective(900px) rotateX(${flat * 62}deg) rotateZ(${(a[0] < b[0] ? -8 : 8) * Math.sin(t * Math.PI)}deg) scale(${.4 + Math.min(1, t * 2.6) * .6 - flat * .3})`, opacity: Math.min(1, t * 8, q * 9) });
}
e.animate(f, { duration: 1300, easing: 'cubic-bezier(.77,0,.175,1)' }).finished.then(() => { e.remove(); land(i); }, () => e.remove());
};
const clear = () => { clearTimeout(turn); timers.forEach(clearTimeout); timers = []; };
const show = (i) => {
clear(); on = i; mark(nodes, i); mark(says, i);
nodes.forEach((e, n) => e.setAttribute('aria-pressed', n === i));
if (still) { land(brings[i][2]); return; }
if (!seen) return;
brings[i].forEach((p, n) => timers.push(setTimeout(() => fly(p, nodes[i]), 150 + n * 620)));
if (!held) turn = setTimeout(() => show((on + 1) % nodes.length), 4200);
};
const pick = (e) => { held = true; show(nodes.indexOf(e.currentTarget)); };
nodes.forEach((n) => n.addEventListener('click', pick));
const ro = new ResizeObserver(fit); ro.observe(box); fit();
const io = new IntersectionObserver(([e]) => { const was = seen; seen = e.isIntersecting; root.classList.toggle('t-quieta', !seen); if (!seen) clear(); else if (!was && !held) show(on); }, { threshold: .3 });
io.observe(box);
return () => { clear(); io.disconnect(); ro.disconnect(); nodes.forEach((n) => n.removeEventListener('click', pick)); };
}
trae(document.getElementById("traer"));

function cierre(root) {
root.classList.add('f-espera');
const io = new IntersectionObserver(([e]) => { root.classList.toggle('f-quieta', !e.isIntersecting); if (e.isIntersecting) root.classList.remove('f-espera'); }, { threshold: .3 });
io.observe(root);
return () => io.disconnect();
}
cierre(document.getElementById("descargar"));

function llegadas() {
  const soft = "cubic-bezier(.23,1,.32,1)", calm = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const rise = (y, x = 0) => ({ opacity: 0, translate: `${x}px ${y}px` });
  const lights = [{ opacity: 0 }, { opacity: .6, offset: .22 }, { opacity: .3, offset: .38 }, { opacity: 1 }];
  const title = (id) => [`#${id} h2`, [["h2", rise(38), 0, 800], [".sub, .t-dice", rise(24), 110, 700]]];
  const plan = {
    letra: [title("letra"), ["#letra .tv", [[".tv", { opacity: 0, scale: .93, translate: "0 80px" }, 0, 1000], [".disc", { translate: "-46% 0" }, 420, 1100], [".song", rise(18), 480, 700], [".words", rise(0, 44), 380, 900]]]],
    ambiente: [title("ambiente"), ["#ambiente .pc", [[".room", { opacity: 0 }, 260, 1500], [".pc", lights, 0, 700], [".lean", rise(0, -36), 520, 900], [".card", { opacity: 0, scale: .72 }, 420, 900, 70]]]],
    sigue: [title("sigue"), ["#sigue .cel-d", [[".mesa > picture", { opacity: 0 }, 420, 1300], [".luces", lights, 80, 700], [".cel-d, .vuela", lights, 80, 700], [".pc-d", { opacity: 0 }, 620, 700], [".tv-d", { opacity: 0 }, 780, 700]]]],
    cara: [title("cara"), ["#cara .repro", [[".repro", { opacity: 0, transform: "perspective(1500px) translateY(110px) rotateX(24deg) scale(.94)" }, 0, 1100], [".estilos", rise(26), 420, 700]]]],
    cancion: [["#cancion h2", [[".arte", { opacity: 0, scale: 1.16 }, 0, 1700], ["h2", rise(0, -54), 120, 900], [".sub", rise(0, -40), 220, 850], [".radar", rise(0, -28), 340, 800], ["button", rise(22), 460, 700]]]],
    traer: [title("traer"), ["#traer .t-escena", [[".t-plano", { opacity: 0, translate: "0 200px" }, 0, 1200], [".t-nodo", { opacity: 0, scale: .55, translate: "0 60px" }, 120, 800, 85]]]],
    ayuda: [title("ayuda"), ["#ayuda .d-lista", [["details", rise(34), 0, 700, 65]]]],
    descargar: [["#descargar h2", [["h2", { opacity: 0, scale: .8, translate: "0 40px" }, 0, 900], [".f-botones", rise(24), 180, 700], [".f-luz", { opacity: 0 }, 300, 1400]]]]
  };
  const waiting = new Map();
  const watch = new IntersectionObserver((seen) => {
    for (const e of seen) {
      if (!e.isIntersecting) continue;
      watch.unobserve(e.target);
      for (const a of waiting.get(e.target)) e.boundingClientRect.top < 0 ? a.cancel() : a.play();
      waiting.delete(e.target);
    }
  }, { rootMargin: "0px 0px -14% 0px", threshold: .12 });
  for (const [id, groups] of Object.entries(plan)) {
    const root = document.getElementById(id);
    if (!root || !root.animate) continue;
    for (const [when, steps] of groups) {
      const mark = document.querySelector(when), list = [];
      if (!mark) continue;
      for (const [who, from, delay, duration, gap = 0] of steps) root.querySelectorAll(who).forEach((el, i) => {
        const still = calm && !Array.isArray(from);
        if (still && !("opacity" in from)) return;
        const a = el.animate(calm ? [{ opacity: 0 }, {}] : Array.isArray(from) ? from : [from, {}], { delay: delay + i * gap, duration, easing: Array.isArray(from) && !calm ? "linear" : soft, fill: "backwards" });
        a.pause(); list.push(a);
      });
      waiting.set(mark, list); watch.observe(mark);
    }
  }
}
llegadas();
