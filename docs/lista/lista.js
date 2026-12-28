const texts = {
  es: {
    other: "English",
    otherCode: "en",
    unnamed: "Una lista de Vinyl",
    one: "1 canción",
    many: "{n} canciones",
    song: "Canción {n}",
    open: "Abrir en Vinyl",
    copy: "Copiar enlace",
    get: "Descargar Vinyl",
    without: "¿No tienes Vinyl? Descárgala gratis y vuelve a abrir este enlace.",
    apple: "Por ahora Vinyl no está disponible para iPhone ni iPad. Abre este enlace en un Android o en una PC.",
    broken: "Este enlace está incompleto",
    again: "Pide que te lo envíen otra vez y ábrelo entero.",
    paste: "Copia la dirección de arriba y pégala en Vinyl, en «Importar lista».",
    closed: "¿No se abrió? Instala Vinyl o actualízala a la última versión y vuelve a intentarlo.",
    copied: "Enlace copiado. En Vinyl para PC también puedes pegarlo en «Importar lista».",
    failed: "No se pudo copiar. Copia la dirección de arriba, en tu navegador."
  },
  en: {
    other: "Español",
    otherCode: "es",
    unnamed: "A Vinyl playlist",
    one: "1 song",
    many: "{n} songs",
    song: "Song {n}",
    open: "Open in Vinyl",
    copy: "Copy link",
    get: "Download Vinyl",
    without: "Don't have Vinyl? Download it for free and open this link again.",
    apple: "Vinyl isn't available for iPhone or iPad yet. Open this link on an Android phone or a PC.",
    broken: "This link is incomplete",
    again: "Ask them to send it again and open the whole link.",
    paste: "Copy the address above and paste it in Vinyl, under “Import playlist”.",
    closed: "Didn't it open? Install Vinyl or update it to the latest version and try again.",
    copied: "Link copied. In Vinyl for PC you can also paste it under “Import playlist”.",
    failed: "It couldn't be copied. Copy the address above, in your browser."
  }
};

const byId = id => document.getElementById(id);
const agent = navigator.userAgent;
const apple = /iPhone|iPad|iPod/.test(agent) || (/Macintosh/.test(agent) && navigator.maxTouchPoints > 1);
const android = /Android/.test(agent);
const Home = new URL("../", location.href.split("#")[0]).href;
const calm = matchMedia("(prefers-reduced-motion: reduce)").matches;
let list = null, note = "without", language = firstLanguage();

function firstLanguage() {
  try {
    const kept = localStorage.getItem("idioma");
    if (texts[kept]) return kept;
  } catch {}
  for (const one of navigator.languages || []) {
    const code = one.slice(0, 2).toLowerCase();
    if (texts[code]) return code;
  }
  return "en";
}

function say(key, n) {
  return texts[language][key].replace("{n}", n);
}

function read() {
  const found = /^#1\.([\w-]*)\.([\w-]+)\.(\d+)$/.exec(location.hash);
  if (!found || Number(found[3]) * 11 !== found[2].length) return null;
  try {
    const bytes = Uint8Array.from(atob(found[1].replace(/-/g, "+").replace(/_/g, "/")), c => c.charCodeAt(0));
    const name = new TextDecoder("utf-8", { fatal: true }).decode(bytes).trim();
    return { name, ids: found[2].match(/.{11}/g), packed: found[0].slice(1) };
  } catch {
    return null;
  }
}

function picture(id) {
  const image = new Image();
  image.alt = "";
  image.loading = "lazy";
  image.src = `https://i.ytimg.com/vi/${id}/mqdefault.jpg`;
  return image;
}

function sharpen(image, id) {
  const better = new Image();
  better.onload = () => { if (better.naturalWidth > 320) image.src = better.src; };
  better.src = `https://i.ytimg.com/vi/${id}/hq720.jpg`;
}

function tidy(title, author) {
  const artist = author.replace(/ - Topic$/, "").replace(/VEVO$/, "").replace(/(\p{Ll})(\p{Lu})/gu, author.endsWith("VEVO") ? "$1 $2" : "$1$2").trim() || author;
  const plain = text => text.toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");
  let song = title.replace(/\s*[([][^)\]]*\b(official|oficial|lyrics?|letra|m\/v|visualizer|4k|hd)\b[^)\]]*[)\]]/giu, "").trim() || title;
  const parts = /^(.+?)\s+[-–—]\s+(.+)$/.exec(song);
  if (parts && (plain(artist).includes(plain(parts[1])) || plain(parts[1]).includes(plain(artist)))) song = parts[2];
  return [song, artist];
}

async function names(row) {
  const video = encodeURIComponent(`https://www.youtube.com/watch?v=${row.dataset.id}`);
  try {
    const answer = await fetch(`https://www.youtube.com/oembed?url=${video}&format=json`);
    if (answer.ok) {
      const song = await answer.json();
      const [title, artist] = tidy(song.title, song.author_name);
      row.querySelector("b").textContent = title;
      row.querySelector("small").textContent = artist;
      row.dataset.known = "";
    }
  } catch {}
  row.classList.remove("espera");
}

function words() {
  document.documentElement.lang = language;
  byId("language").textContent = say("other");
  byId("language").lang = say("otherCode");
  for (const id of ["open", "copy", "get"]) byId(id).textContent = say(id);
  const name = list ? list.name || say("unnamed") : say("broken");
  document.title = list ? `${name} · Vinyl` : "Vinyl";
  byId("name").textContent = name;
  byId("name").classList.toggle("larga", name.length > 26);
  byId("count").textContent = !list ? say("again") : list.ids.length === 1 ? say("one") : say("many", list.ids.length);
  byId("note").textContent = list && note ? say(note) : "";
  document.querySelectorAll("#songs li:not([data-known])").forEach(row => { row.querySelector("b").textContent = say("song", row.dataset.at); });
}

function tell(key) {
  note = key;
  words();
}

function covers() {
  const all = [...new Set(list.ids)];
  const chosen = all.length < 4 ? all.slice(0, 1) : [0, 1, 2, 3].map(at => all[Math.floor(at * all.length / 4)]);
  const images = chosen.map(id => { const image = picture(id); image.loading = "eager"; sharpen(image, id); return image; });
  byId("art").classList.toggle("four", chosen.length === 4);
  byId("art").replaceChildren(...images);
  byId("label").src = images[0].src;
  const glow = picture(chosen[0]);
  glow.loading = "eager";
  glow.onload = () => glow.classList.add("si");
  byId("light").replaceChildren(glow);
}

function rows() {
  const waiting = new IntersectionObserver(seen => {
    for (const one of seen) {
      if (!one.isIntersecting) continue;
      waiting.unobserve(one.target);
      names(one.target);
    }
  }, { rootMargin: "400px" });
  byId("songs").replaceChildren(...list.ids.map((id, at) => {
    const [row, number, about, title, artist] = ["li", "span", "div", "b", "small"].map(tag => document.createElement(tag));
    row.className = "espera";
    row.dataset.id = id;
    row.dataset.at = number.textContent = at + 1;
    about.append(title, artist);
    row.append(number, picture(id), about);
    waiting.observe(row);
    return row;
  }));
}

function arrive() {
  const sleeve = byId("sleeve");
  sleeve.classList.add("guardado");
  void sleeve.offsetWidth;
  setTimeout(() => sleeve.classList.remove("guardado"), calm ? 0 : 420);
  if (calm || !sleeve.animate) return;
  const rise = (element, delay, y = 26) => element.animate([{ opacity: 0, translate: `0 ${y}px` }, {}], { delay, duration: 720, easing: "cubic-bezier(.23,1,.32,1)", fill: "backwards" });
  [sleeve, byId("name"), byId("count"), document.querySelector(".ways"), byId("note")].forEach((element, i) => rise(element, i * 70));
  [...byId("songs").children].slice(0, 14).forEach((row, i) => rise(row, 160 + i * 45, 18));
}

async function copy() {
  try {
    await navigator.clipboard.writeText(location.href);
    return true;
  } catch {
    return false;
  }
}

function start() {
  list = read();
  note = apple ? "apple" : "without";
  document.body.classList.toggle("rota", !list);
  byId("open").hidden = !list || apple;
  byId("copy").hidden = !list;
  byId("get").classList.toggle("first", !list);
  if (list) {
    byId("open").href = android
      ? `intent://lista/${list.packed}#Intent;scheme=vinyl;S.browser_fallback_url=${encodeURIComponent(Home)};end`
      : `vinyl://lista/${list.packed}`;
    covers();
    rows();
  } else {
    byId("label").src = "../icono.png";
    for (const id of ["art", "songs", "light"]) byId(id).replaceChildren();
  }
  words();
  arrive();
}

byId("open").addEventListener("click", async event => {
  if (!android && byId("open").href.length > 1900) {
    event.preventDefault();
    if (!await copy()) return tell("paste");
    location.href = "vinyl://lista/pegar";
  }
  setTimeout(() => tell("closed"), 1500);
});
byId("copy").addEventListener("click", async () => tell(await copy() ? "copied" : "failed"));
byId("language").addEventListener("click", () => {
  language = say("otherCode");
  try { localStorage.setItem("idioma", language); } catch {}
  words();
});
addEventListener("hashchange", start);
start();
