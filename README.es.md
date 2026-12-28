<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/imagenes/logo-oscuro.png">
    <img src=".github/imagenes/logo-claro.png" alt="Vinyl" height="76">
  </picture>
</h1>

<p align="center">
  <a href="https://vinylmusic.vercel.app/"><img src=".github/imagenes/portada-es.webp" alt="Vinyl: música gratis en el celular, la PC y la TV" width="100%"></a>
</p>

<p align="center">
  <a href="https://github.com/Eduardo2506/VinylPC-Phone/releases/download/descargar/Instalar-Vinyl.exe"><img src=".github/imagenes/descargar-windows-es.png" alt="Descargar para Windows" width="236"></a>
  &nbsp;
  <a href="https://github.com/Eduardo2506/VinylPC-Phone/releases/download/descargar/Vinyl.apk"><img src=".github/imagenes/descargar-android-es.png" alt="Descargar para Android" width="236"></a>
</p>

<p align="center">
  <img src="https://img.shields.io/github/v/release/Eduardo2506/VinylPC-Phone?filter=v*&label=Windows&style=flat-square&labelColor=09090b&color=b2a8e0" alt="Versión para Windows">
  <img src="https://img.shields.io/badge/Android-7.0%2B-b2a8e0?style=flat-square&labelColor=09090b&color=b2a8e0" alt="Android 7.0 o superior">
  <a href="LICENSE"><img src="https://img.shields.io/badge/Licencia-GPL--3.0-b2a8e0?style=flat-square&labelColor=09090b&color=b2a8e0" alt="Licencia GPL-3.0"></a>
</p>

<p align="center"><a href="https://vinylmusic.vercel.app/">Página web</a> · <a href="#instalar">Instalar</a> · <a href="#compilar">Compilar</a> · <a href="README.md">English</a></p>

Vinyl es una app para escuchar música en tu celular, tu PC y tu televisor. Es gratis, no tiene anuncios y no te pide crear una cuenta.

<table>
  <tr>
    <td width="50%"><img src=".github/imagenes/letra-es.webp" alt="La letra en grande, línea por línea"></td>
    <td width="50%"><img src=".github/imagenes/ambiente-es.webp" alt="La luz de la pantalla toma los colores de la portada"></td>
  </tr>
  <tr>
    <td width="50%"><img src=".github/imagenes/sigue-es.webp" alt="La canción pasa del celular a la PC o a la TV"></td>
    <td width="50%"><img src=".github/imagenes/cara-es.webp" alt="Varios estilos de reproductor"></td>
  </tr>
  <tr>
    <td width="50%"><img src=".github/imagenes/cancion-es.webp" alt="Vinyl reconoce la canción que suena"></td>
    <td width="50%"><img src=".github/imagenes/traer-es.webp" alt="Música de YouTube Music, Spotify, Apple Music, Tidal y tus archivos"></td>
  </tr>
</table>

## Qué puedes hacer

**Escuchar**
- Canciones, álbumes y listas de YouTube Music, y también tus propios archivos
- Descargar para oír sin internet
- Ver letras sincronizadas y videos

**Traer y compartir**
- Traer tus listas y Me gusta de Spotify, y tus listas de Apple Music y Tidal
- Compartir una lista con un enlace que cualquiera puede abrir
- Mostrar en Discord lo que escuchas

**Unir tus aparatos**
- Tener las mismas listas, Me gusta y estadísticas en el celular y la PC
- Pasar la canción de uno a otro sin que empiece de nuevo
- Enviar la música al televisor, con portada y letra

**Ponerlo a tu gusto**
- Elegir el estilo del reproductor: tocadiscos, póster, línea de tiempo y más
- Ajustar el sonido con ecualizador, efectos y mezclas tipo DJ
- En la PC: karaoke, letras flotantes, fondo de escritorio animado y luz al ritmo de la música

## Instalar

| Aparato | Archivo | Qué hacer |
|---|---|---|
| **PC con Windows** | [Instalar-Vinyl.exe](https://github.com/Eduardo2506/VinylPC-Phone/releases/download/descargar/Instalar-Vinyl.exe) | Ábrelo y pulsa **Instalar**. Si sale un aviso azul, pulsa **Más información** y luego **Ejecutar de todas formas** |
| **Celular con Android** | [Vinyl.apk](https://github.com/Eduardo2506/VinylPC-Phone/releases/download/descargar/Vinyl.apk) | Ábrelo y permite instalar apps desde tu navegador si te lo pide |
| **TV con Android** | [64 bits](https://github.com/Eduardo2506/VinylPC-Phone/releases/download/descargar/Vinyl.apk) o [32 bits](https://github.com/Eduardo2506/VinylPC-Phone/releases/download/descargar/Vinyl-32bits.apk) | Lo más fácil es enviarla desde el celular: **Integración de dispositivos > Enviar Vinyl a mi televisor** |

Vinyl avisa cuando hay una versión nueva. Por ahora no está disponible para iPhone ni iPad.

## Compilar

<details>
<summary><b>App de PC</b></summary>

<br>

Necesitas Windows y [Rust](https://rustup.rs).

```sh
cd native
cargo run --release --bin vinyl
```

</details>

<details>
<summary><b>App de Android</b></summary>

<br>

Necesitas el SDK de Android y JDK 21.

```sh
cd android
./gradlew assembleArm64FossFast
```

Para televisores y celulares de 32 bits, usa `assembleArmeabiFossFast`.

</details>

## Qué hay en este repositorio

| Carpeta | Contenido |
|---|---|
| [`android`](android) | App para celulares y televisores, en Kotlin |
| [`native`](native) | Interfaz y sonido de la app de PC, en Rust |
| [`core`](core) | Biblioteca, importación y conexión entre aparatos de la app de PC, en Rust |
| [`docs`](docs) | La [página web](https://vinylmusic.vercel.app/) |

## Licencia

Vinyl es software libre con la [Licencia Pública General de GNU, versión 3](LICENSE). Se distribuye sin ninguna garantía.

Vinyl no está afiliada a YouTube, Google, Spotify, Apple, Tidal ni Discord.
