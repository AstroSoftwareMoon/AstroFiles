<div align="center">

<img src="../assets/logo.svg" width="96" alt="">

# AstroFiles

**Ein kostenloser, schneller und minimalistischer Datei-Explorer für Windows 10 und 11, geschrieben in Rust.**

[English](../README.md) · [Español](README.es.md) · [Português](README.pt-BR.md) · [Français](README.fr.md) · **Deutsch** · [Italiano](README.it.md) · [Русский](README.ru.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [简体中文](README.zh-CN.md)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="hero-dark.webp">
  <img src="hero-light.webp" alt="AstroFiles">
</picture>

</div>

Er sieht aus und funktioniert wie der Explorer, den Sie kennen, und ergänzt, was fehlt: zwei Bereiche, eine echte Suche, Stapelumbenennung, Speicherbelegung, Duplikate und Rückgängig. Ein einziges kleines Programm, ohne Werbung, ohne Konto und ohne Telemetrie.

## Funktionen

- **Tabs und zwei Bereiche.** Tabs sind beim nächsten Start wieder da. `Strg+D` zeigt zwei Ordner nebeneinander.
- **Schnell.** Mehrere Threads lesen und sortieren Ordner, und Listen zeichnen nur, was sichtbar ist.
- **Schnellansicht.** Die `Leertaste` zeigt die Datei groß und mit Zoom, die Pfeiltasten gehen weiter.
- **Überall hin.** `Strg+P` und ein Teil des Namens genügen, um zu einer Datei oder einem Ordner zu springen.
- **Vorschau.** Bilder, Text, farbiger Code und der Inhalt von ZIP / 7z-Dateien, ohne sie zu öffnen.
- **Mächtige Suche.** `rechnung ext:pdf size:>1mb modified:<30d` durchsucht alle Unterordner, `content:` auch den Inhalt.
- **Rückgängig.** `Strg+Z` macht Kopieren, Verschieben, Umbenennen, neue Dateien und auch das Löschen in den Papierkorb rückgängig.
- **Ordner vergleichen und abgleichen.** Zeigt, was sich zwischen zwei Ordnern unterscheidet, und kopiert Ihre Auswahl in jede Richtung.
- **ZIP, 7z und mehr.** Komprimiert als ZIP oder 7z, auf Wunsch mit Passwort. Entpackt auch TAR, GZ, BZ2 und XZ.
- **Stapelumbenennung.** Mit Mustern, Suchen und Ersetzen und dem Ergebnis vor dem Bestätigen.
- **Speicherbelegung.** Eine Karte zeigt, was Ihr Laufwerk füllt.
- **Duplikate.** Findet Dateien mit gleichem Inhalt und behält immer eine Kopie.
- **Farbmarkierungen, Ordnergrößen, Prüfsummen und Bildkonvertierung** per Rechtsklick.
- **Teil von Windows.** Ziehen Sie Dateien in andere Programme, öffnen Sie das vollständige Windows-Menü mit `Umschalt+F10` und stellen Sie aus dem Papierkorb wieder her.
- **Für die Tastatur gemacht.** `Strg+K` findet jeden Befehl nach Namen.
- **Hell und dunkel.** Folgt Windows oder nutzt ein eigenes Design mit eigener Farbe.
- **Zehn Sprachen.** Startet in der Sprache Ihres Windows.

| | |
| --- | --- |
| ![](split.webp) | ![](disk-usage.webp) |
| ![](quick-look.webp) | ![](compare.webp) |
| ![](batch-rename.webp) | ![](list.webp) |

## Herunterladen

Laden Sie `AstroFiles-Setup.exe` von der [Release-Seite](https://github.com/AstroSoftwareMoon/AstroFiles/releases) und öffnen Sie die Datei: ein Klick installiert, ohne Administratorrechte. Ohne Installation läuft `AstroFiles.exe` direkt. Erforderlich ist Windows 10 oder 11 mit 64 Bit.

> [!NOTE]
> Das Programm ist nicht mit einem kostenpflichtigen Zertifikat signiert, daher kann Windows beim ersten Start eine SmartScreen-Warnung zeigen.

## Selbst bauen

Mit [Rust](https://rustup.rs) ab 1.93:

```sh
git clone https://github.com/AstroSoftwareMoon/AstroFiles
cd AstroFiles
cargo build --release
```

## Mitmachen

Ideen, Fehlerberichte und Änderungen sind willkommen. Die Übersetzungen stammen von einer Maschine, Korrekturen von Muttersprachlern helfen sehr: Jede Sprache ist eine Datei in [`locales/`](../locales). Einzelheiten stehen im [englischen README](../README.md).

## Lizenz

[MIT](../LICENSE)
