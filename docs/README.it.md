<div align="center">

<img src="../assets/logo.svg" width="96" alt="">

# AstroFiles

**Un esplora file gratuito, veloce e minimalista per Windows 10 e 11, scritto in Rust.**

[English](../README.md) · [Español](README.es.md) · [Português](README.pt-BR.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · **Italiano** · [Русский](README.ru.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [简体中文](README.zh-CN.md)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="hero-dark.webp">
  <img src="hero-light.webp" alt="AstroFiles">
</picture>

</div>

Ha l'aspetto e il comportamento dell'esploratore che già conosci, e aggiunge ciò che manca: due riquadri, una vera ricerca, rinomina in blocco, uso del disco, duplicati e annulla. Un solo piccolo programma, senza installazione, pubblicità, account o telemetria.

## Funzioni

- **Schede e due riquadri.** Le schede tornano alla riapertura. `Ctrl+D` affianca due cartelle.
- **Veloce.** Più thread leggono e ordinano le cartelle, e gli elenchi disegnano solo ciò che si vede.
- **Anteprima.** Immagini, testo, codice a colori e contenuto degli ZIP, senza aprirli.
- **Ricerca potente.** `fattura ext:pdf size:>1mb modified:<30d` cerca in tutte le sottocartelle, e `content:` dentro i file.
- **Annulla.** `Ctrl+Z` annulla copie, spostamenti, rinomine e nuovi file.
- **Rinomina in blocco.** Con modelli, trova e sostituisci, e il risultato visibile prima di accettare.
- **Uso del disco.** Una mappa mostra che cosa riempie l'unità.
- **Duplicati.** Trova file identici per contenuto e lascia sempre una copia.
- **ZIP.** Comprime ed estrae, con avanzamento.
- **Pensato per la tastiera.** `Ctrl+K` trova ogni comando per nome.
- **Chiaro e scuro.** Segue Windows, o usa tema e colore propri.
- **Dieci lingue.** Parte nella lingua del tuo Windows.

| | |
| --- | --- |
| ![](split.webp) | ![](disk-usage.webp) |
| ![](batch-rename.webp) | ![](list.webp) |

## Scaricare

Prendi `AstroFiles.exe` dalla [pagina delle versioni](https://github.com/AstroSoftwareMoon/AstroFiles/releases) e aprilo. Non c'è nulla da installare. Serve Windows 10 o 11 a 64 bit.

> [!NOTE]
> Il programma non è firmato con un certificato a pagamento, quindi la prima volta Windows può mostrare un avviso SmartScreen.

## Compilare

Con [Rust](https://rustup.rs) 1.92 o successivo:

```sh
git clone https://github.com/AstroSoftwareMoon/AstroFiles
cd AstroFiles
cargo build --release
```

## Contribuire

Idee, segnalazioni e modifiche sono benvenute. Le traduzioni sono state fatte da una macchina; le correzioni dei madrelingua aiutano molto: ogni lingua è un file in [`locales/`](../locales). I dettagli sono nel [README in inglese](../README.md).

## Licenza

[MIT](../LICENSE)
