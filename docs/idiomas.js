function conPalabras(frase) {
  return frase.split(" ").map(palabra => `<span>${palabra}</span>`).join(" ");
}

const textos = {
  es: {
    otro: "English",
    cancionSiesta: "Siesta",
    otroCodigo: "en",
    pausar: "Pausar",
    reproducir: "Reproducir",
    luzPausar: "Pausar la luz",
    luzEncender: "Encender la luz",
    poner: "Poner {cancion}, de {artista}",
    cancelar: "Cancelar",
    entendido: "Entendido",
    iphoneTitulo: "No funciona en iPhone",
    iphoneTexto: "Este archivo no se puede instalar en un iPhone ni en un iPad.",
    paraPcTitulo: "Este archivo es para PC",
    paraPcTexto: "Estás en un celular, y aquí no se puede instalar. ¿Quieres descargarlo de todas formas?",
    paraCelularTitulo: "Este archivo es para celular",
    paraCelularTexto: "Estás en una PC, y aquí no se puede instalar. ¿Quieres descargarlo de todas formas?",
    preparandoTitulo: "Todavía se está preparando",
    preparandoTexto: "La última versión estará lista en unos minutos. Vuelve a intentarlo dentro de un rato."
  },
  en: {
    otro: "Español",
    otroCodigo: "es",
    pausar: "Pause",
    reproducir: "Play",
    luzPausar: "Pause the light",
    luzEncender: "Turn the light on",
    poner: "Play {cancion}, by {artista}",
    cancelar: "Cancel",
    entendido: "Got it",
    iphoneTitulo: "It doesn't work on iPhone",
    iphoneTexto: "This file can't be installed on an iPhone or an iPad.",
    paraPcTitulo: "This file is for PC",
    paraPcTexto: "You're on a phone, and it can't be installed here. Download it anyway?",
    paraCelularTitulo: "This file is for Android",
    paraCelularTexto: "You're on a PC, and it can't be installed here. Download it anyway?",
    preparandoTitulo: "It's still being prepared",
    preparandoTexto: "The latest version will be ready in a few minutes. Try again in a little while.",

    portadaAlt: "Vinyl open on a TV, a laptop and a phone",
    titulo1: "Free music on",
    titulo2: "your phone, PC",
    titulo3: "and TV.",
    paraAndroid: "Download for Android",
    paraWindows: "Download for Windows",
    sinIphone: "Vinyl isn't available for iPhone or iPad yet.",

    letraTitulo: "Lyrics, big and bold.",
    letraTexto: "Follow every line as it plays.",
    ladoBAlt: "Cover of Side B, by Los de Prueba",

    cancionGira: "Spin the Record",
    cancionCafe: "Coffee &amp; Rain",
    cancionMarte: "Monday on Mars",
    cancionAzotea: "Rooftop",
    cancionFaro: "Lighthouse",
    cancionKilometro: "Kilometer 9",
    verso1: "I turn the radio on, the evening fades",
    linea1: conPalabras("I turn the radio on, the evening fades"),
    verso2: "Spin the record, spin the city",
    linea2: conPalabras("Spin the record, spin the city"),
    verso3: "If the needle skips on the same old part",
    linea3: conPalabras("If the needle skips on the same old part"),
    verso4: "there's something it wants to say",
    linea4: conPalabras("there's something it wants to say"),

    ambienteTitulo: "Your room plays along.",
    ambienteTexto: "On your PC, the light takes its colors from the cover and moves with the music.",
    fecha: "Saturday, March 14",
    sigueSonando: "Continue playing",
    aContinuacion: "Up next in Vinyl",

    sigueTitulo: "Start here, continue there.",
    sigueTexto: "Move the song from your phone to your PC or TV, right from the same second.",
    enPc: "<b>Your PC</b>Tap to continue here",
    enTv: "<b>Your TV</b>Tap to continue here",
    enCelular: "<b>Your phone</b>Tap to continue here",
    enPcAria: "Continue on the PC",
    enTvAria: "Continue on the TV",
    enCelularAria: "Continue on the phone",

    caraTitulo: "Give it a new look.",
    caraTexto: "The same song, with the player you like best.",
    estilosAria: "Player style",
    estiloDisco: "Turntable",
    estiloPoster: "Poster",
    estiloTiempo: "Timeline",
    estiloReloj: "Clock",

    cancionTitulo: "What song is that?",
    cancionTexto: "You hear something you like and don't know its name. Vinyl listens and tells you.",
    escuchando: "Listening…",
    otraCancion: "Try another one",

    traerTitulo: "Bring your music.",
    traerYoutube: "YouTube Music gives you songs, albums and playlists.",
    traerSpotify: "From Spotify, bring your playlists and your liked songs.",
    traerApple: "From Apple Music, bring your playlists just by pasting the link.",
    traerTidal: "From Tidal, bring your playlists using your phone.",
    traerArchivos: "And from your files, play what you already have saved.",
    tusArchivos: "Your files",

    dudasTitulo: "Quick questions.",
    anunciosP: "Does it have ads?",
    anunciosR: "<p>No. Vinyl is free and has no ads.</p>",
    cuentaP: "Do I need to create an account?",
    cuentaR: "<p>No. You open it and play music. You only sign in if you want to bring your playlists from another app, like Spotify.</p>",
    internetP: "Does it play without internet?",
    internetR: "<p>Yes. Anything you download plays offline, and so do your own files.</p>",
    dondeP: "Where does it work?",
    dondeR: "<p>On Android phones and TVs, and on Windows PCs.</p>",
    androidP: "How do I install it on Android?",
    androidR: "<ol><li>Open the file you downloaded, <b>Vinyl.apk</b>.</li><li>If your phone asks, allow installing apps from your browser.</li><li>Tap <b>Install</b> and open it.</li></ol><p>Is the download stuck at 100%? Cancel it and open this page in another browser, like Chrome.</p>",
    windowsP: "How do I install it on Windows?",
    windowsR: "<ol><li>Open the file you downloaded, <b>Instalar-Vinyl.exe</b>.</li><li>If a blue Windows message appears, click <b>More info</b> and then <b>Run anyway</b>.</li><li>Click <b>Install</b> and open it.</li></ol>",
    teleP: "How do I put it on my TV?",
    teleR: "<ol><li>Install Vinyl on your phone and connect it to the same Wi-Fi as the TV.</li><li>In Vinyl, go to <b>Device integration</b> and tap <b>Send Vinyl to my TV</b>.</li><li>Follow the steps on the screen.</li></ol><p>Prefer to install it by hand? Use the file <a href=\"https://github.com/Eduardo2506/VinylPC-Phone/releases/download/descargar/Vinyl.apk\">for 64-bit TVs</a> or, if it doesn't open, the <a href=\"https://github.com/Eduardo2506/VinylPC-Phone/releases/download/descargar/Vinyl-32bits.apk\">32-bit one</a>.</p>",

    finalTitulo: "Press play.",
    descargar: "Download"
  }
};

function idiomaInicial() {
  try {
    const guardado = localStorage.getItem("idioma");
    if (textos[guardado]) return guardado;
  } catch {}
  for (const uno of navigator.languages || []) {
    const codigo = uno.slice(0, 2).toLowerCase();
    if (textos[codigo]) return codigo;
  }
  return "en";
}

let idioma = idiomaInicial();

const conTexto = ["portada", "portada-celular", "lado-b", "cara-portada", "ambiente-portada-0", "ambiente-portada-2", "ambiente-portada-3", "ambiente-portada-4", "ambiente-portada-5", "ambiente-portada-6"];

function imagen(ruta) {
  const nombre = ruta.split("/").pop();
  if (!conTexto.includes(nombre.replace(".webp", ""))) return ruta;
  return idioma === "en" ? `imagenes/en/${nombre}` : `imagenes/${nombre}`;
}

function cambiarImagenes() {
  for (const [etiqueta, atributo] of [["source", "srcset"], ["img", "src"]]) {
    document.querySelectorAll(`${etiqueta}[${atributo}^="imagenes/"]`).forEach(e => {
      const actual = e.getAttribute(atributo), nueva = imagen(actual);
      if (nueva !== actual) e.setAttribute(atributo, nueva);
    });
  }
}

function texto(clave) {
  return textos[idioma][clave] ?? textos.es[clave];
}

function nombrar(boton, clave) {
  boton.dataset.tAria = clave;
  boton.setAttribute("aria-label", texto(clave));
}

function recordarOriginales() {
  const guardar = (clave, valor) => { textos.es[clave] ??= valor; };
  document.querySelectorAll("[data-t]").forEach(e => guardar(e.dataset.t, e.innerHTML));
  document.querySelectorAll("[data-t-aria]").forEach(e => guardar(e.dataset.tAria, e.getAttribute("aria-label")));
  document.querySelectorAll("[data-t-alt]").forEach(e => guardar(e.dataset.tAlt, e.alt));
}

function traducir() {
  document.documentElement.lang = idioma;
  cambiarImagenes();
  document.querySelectorAll("[data-t]").forEach(e => { e.innerHTML = texto(e.dataset.t); });
  document.querySelectorAll("[data-t-aria]").forEach(e => e.setAttribute("aria-label", texto(e.dataset.tAria)));
  document.querySelectorAll("[data-t-alt]").forEach(e => { e.alt = texto(e.dataset.tAlt); });
  document.querySelectorAll(".card").forEach(e => {
    const cancion = e.querySelector("b").textContent, artista = e.querySelector("span").textContent;
    e.setAttribute("aria-label", texto("poner").replace("{cancion}", cancion).replace("{artista}", artista));
  });
  document.getElementById("idioma").lang = texto("otroCodigo");
  dispatchEvent(new Event("idioma"));
}

function prepararIdioma() {
  recordarOriginales();
  traducir();
  const boton = document.getElementById("idioma"), portada = document.querySelector(".scene img");
  const adelantar = () => {
    const nombre = portada.currentSrc.split("/").pop();
    new Image().src = `imagenes/${idioma === "en" ? "" : "en/"}${nombre}`;
  };
  boton.addEventListener("pointerenter", adelantar);
  boton.addEventListener("focus", adelantar);
  boton.addEventListener("click", () => {
    idioma = texto("otroCodigo");
    try { localStorage.setItem("idioma", idioma); } catch {}
    traducir();
  });
}

document.documentElement.lang = idioma;
document.documentElement.classList.add("esperando");
setTimeout(() => document.documentElement.classList.remove("esperando"), 3000);
