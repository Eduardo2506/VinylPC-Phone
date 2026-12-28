if (location.hostname === "eduardo2506.github.io") {
  const resto = location.pathname.replace(/^\/VinylPC-Phone\/?/i, "/");
  location.replace("https://vinylmusic.vercel.app" + resto + location.search + location.hash);
}
