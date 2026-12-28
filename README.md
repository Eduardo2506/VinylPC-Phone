<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/imagenes/logo-oscuro.png">
    <img src=".github/imagenes/logo-claro.png" alt="Vinyl" height="76">
  </picture>
</h1>

<p align="center">
  <a href="https://vinylmusic.vercel.app/"><img src=".github/imagenes/portada-en.webp" alt="Vinyl: free music on your phone, PC and TV" width="100%"></a>
</p>

<p align="center">
  <a href="https://github.com/Eduardo2506/VinylPC-Phone/releases/download/descargar/Instalar-Vinyl.exe"><img src=".github/imagenes/descargar-windows-en.png" alt="Download for Windows" width="236"></a>
  &nbsp;
  <a href="https://github.com/Eduardo2506/VinylPC-Phone/releases/download/descargar/Vinyl.apk"><img src=".github/imagenes/descargar-android-en.png" alt="Download for Android" width="236"></a>
</p>

<p align="center">
  <img src="https://img.shields.io/github/v/release/Eduardo2506/VinylPC-Phone?filter=v*&label=Windows&style=flat-square&labelColor=09090b&color=b2a8e0" alt="Windows version">
  <img src="https://img.shields.io/badge/Android-7.0%2B-b2a8e0?style=flat-square&labelColor=09090b&color=b2a8e0" alt="Android 7.0 or later">
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-GPL--3.0-b2a8e0?style=flat-square&labelColor=09090b&color=b2a8e0" alt="GPL-3.0 license"></a>
</p>

<p align="center"><a href="https://vinylmusic.vercel.app/">Website</a> · <a href="#install">Install</a> · <a href="#build">Build</a> · <a href="README.es.md">Español</a></p>

Vinyl is an app for listening to music on your phone, your PC and your TV. It's free, has no ads and doesn't ask you to create an account.

<table>
  <tr>
    <td width="50%"><img src=".github/imagenes/letra-en.webp" alt="Big lyrics, line by line"></td>
    <td width="50%"><img src=".github/imagenes/ambiente-en.webp" alt="The screen light takes its colors from the cover"></td>
  </tr>
  <tr>
    <td width="50%"><img src=".github/imagenes/sigue-en.webp" alt="The song moves from the phone to the PC or the TV"></td>
    <td width="50%"><img src=".github/imagenes/cara-en.webp" alt="Several player styles"></td>
  </tr>
  <tr>
    <td width="50%"><img src=".github/imagenes/cancion-en.webp" alt="Vinyl recognizes the song that is playing"></td>
    <td width="50%"><img src=".github/imagenes/traer-en.webp" alt="Music from YouTube Music, Spotify, Apple Music, Tidal and your files"></td>
  </tr>
</table>

## What you can do

**Listen**
- Songs, albums and playlists from YouTube Music, plus your own files
- Download music to play it offline
- Follow synced lyrics and watch videos

**Bring and share**
- Bring your playlists and liked songs from Spotify, and your playlists from Apple Music and Tidal
- Share a playlist with a link anyone can open
- Show what you're listening to on Discord

**Connect your devices**
- Keep the same playlists, liked songs and stats on your phone and PC
- Move the song from one to the other without starting over
- Send music to your TV, with cover and lyrics

**Make it yours**
- Choose a player style: turntable, poster, timeline and more
- Shape the sound with an equalizer, effects and DJ-style mixes
- On PC: karaoke, floating lyrics, a live wallpaper and lights that follow the music

## Install

| Device | File | What to do |
|---|---|---|
| **Windows PC** | [Instalar-Vinyl.exe](https://github.com/Eduardo2506/VinylPC-Phone/releases/download/descargar/Instalar-Vinyl.exe) | Open it and click **Install**. If a blue message appears, click **More info** and then **Run anyway** |
| **Android phone** | [Vinyl.apk](https://github.com/Eduardo2506/VinylPC-Phone/releases/download/descargar/Vinyl.apk) | Open it and allow installing apps from your browser if asked |
| **Android TV** | [64-bit](https://github.com/Eduardo2506/VinylPC-Phone/releases/download/descargar/Vinyl.apk) or [32-bit](https://github.com/Eduardo2506/VinylPC-Phone/releases/download/descargar/Vinyl-32bits.apk) | The easiest way is to send it from your phone: **Device integration > Send Vinyl to my TV** |

Vinyl tells you when there's a new version. It isn't available for iPhone or iPad yet.

## Build

<details>
<summary><b>PC app</b></summary>

<br>

You need Windows and [Rust](https://rustup.rs).

```sh
cd native
cargo run --release --bin vinyl
```

</details>

<details>
<summary><b>Android app</b></summary>

<br>

You need the Android SDK and JDK 21.

```sh
cd android
./gradlew assembleArm64FossFast
```

For 32-bit TVs and phones, use `assembleArmeabiFossFast`.

</details>

## What's in this repository

| Folder | Contents |
|---|---|
| [`android`](android) | App for phones and TVs, in Kotlin |
| [`native`](native) | Interface and sound of the PC app, in Rust |
| [`core`](core) | Library, imports and device linking for the PC app, in Rust |
| [`docs`](docs) | The [website](https://vinylmusic.vercel.app/) |

## License

Vinyl is free software under the [GNU General Public License, version 3](LICENSE). It comes with no warranty.

Vinyl is not affiliated with YouTube, Google, Spotify, Apple, Tidal or Discord.
