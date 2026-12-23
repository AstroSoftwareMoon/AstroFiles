<div align="center">

<img src="../assets/logo.svg" width="96" alt="">

# AstroFiles

**Un explorador de archivos gratuito, rápido y minimalista para Windows 10 y 11, escrito en Rust.**

[English](../README.md) · **Español** · [Português](README.pt-BR.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [Italiano](README.it.md) · [Русский](README.ru.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [简体中文](README.zh-CN.md)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="hero-dark.webp">
  <img src="hero-light.webp" alt="AstroFiles">
</picture>

</div>

Se ve y funciona como el explorador que ya conoces, y añade lo que le falta: dos paneles, una búsqueda de verdad, renombrado por lotes, uso del disco, duplicados y deshacer. Un solo programa pequeño, sin instalador, sin anuncios, sin cuenta y sin telemetría.

## Funciones

- **Pestañas y dos paneles.** Las pestañas vuelven al abrir de nuevo el programa. `Ctrl+D` pone dos carpetas una junto a otra.
- **Rápido.** Varios hilos leen y ordenan las carpetas, y las listas solo dibujan lo que se ve.
- **Vista previa.** Imágenes, texto, código en color y el contenido de los ZIP, sin abrirlos.
- **Una búsqueda que te entiende.** `factura ext:pdf size:>1mb modified:<30d` mira en todas las subcarpetas, y `content:` dentro de los archivos.
- **Deshacer.** `Ctrl+Z` anula copias, movimientos, cambios de nombre y archivos nuevos.
- **Renombrar por lotes.** Con patrones, buscar y reemplazar, y el resultado a la vista antes de aceptar.
- **Uso del disco.** Un mapa que muestra qué llena tu unidad.
- **Duplicados.** Encuentra archivos idénticos por su contenido y siempre deja una copia.
- **ZIP.** Comprime y extrae, con progreso.
- **Pensado para el teclado.** `Ctrl+K` encuentra cualquier comando por su nombre y `F1` muestra todos los atajos.
- **Claro y oscuro.** Sigue a Windows, o usa su propio tema y color.
- **Diez idiomas.** Empieza en el idioma de tu Windows.

| | |
| --- | --- |
| ![](split.webp) | ![](disk-usage.webp) |
| ![](batch-rename.webp) | ![](spanish.webp) |

## Descargar

Baja `AstroFiles.exe` de la [página de versiones](https://github.com/AstroSoftwareMoon/AstroFiles/releases) y ábrelo. No hay que instalar nada. Necesita Windows 10 u 11 de 64 bits.

> [!NOTE]
> El programa no está firmado con un certificado de pago, así que Windows puede mostrar un aviso de SmartScreen la primera vez. Cada versión trae un `SHA256SUMS.txt` para comprobar la descarga.

## Compilar

Con [Rust](https://rustup.rs) 1.92 o posterior:

```sh
git clone https://github.com/AstroSoftwareMoon/AstroFiles
cd AstroFiles
cargo build --release
```

## Colaborar

Las ideas, los avisos de errores y los cambios son bienvenidos. Las traducciones las hizo una máquina, así que ayuda mucho que las corrijan hablantes nativos: cada idioma es un archivo en [`locales/`](../locales). Los detalles, los atajos y las limitaciones están en el [README en inglés](../README.md).

## Licencia

[MIT](../LICENSE)
