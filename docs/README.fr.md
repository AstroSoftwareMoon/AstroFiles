<div align="center">

<img src="../assets/logo.svg" width="96" alt="">

# AstroFiles

**Un explorateur de fichiers gratuit, rapide et minimaliste pour Windows 10 et 11, écrit en Rust.**

[English](../README.md) · [Español](README.es.md) · [Português](README.pt-BR.md) · **Français** · [Deutsch](README.de.md) · [Italiano](README.it.md) · [Русский](README.ru.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [简体中文](README.zh-CN.md)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="hero-dark.webp">
  <img src="hero-light.webp" alt="AstroFiles">
</picture>

</div>

Il ressemble à l'explorateur que vous connaissez déjà, et ajoute ce qui manque : deux volets, une vraie recherche, le renommage par lot, l'utilisation du disque, les doublons et l'annulation. Un seul petit programme, sans publicité, sans compte et sans télémétrie.

## Fonctions

- **Onglets et deux volets.** Les onglets reviennent à la réouverture. `Ctrl+D` met deux dossiers côte à côte.
- **Rapide.** Plusieurs threads lisent et trient les dossiers, et les listes ne dessinent que ce qui est visible.
- **Aperçu rapide.** `Espace` montre le fichier en grand, avec zoom, et les flèches passent au suivant.
- **Aller partout.** `Ctrl+P` et une partie du nom suffisent pour rejoindre un fichier ou un dossier.
- **Aperçu.** Images, texte, code en couleur et contenu des ZIP / 7z, sans les ouvrir.
- **Recherche puissante.** `facture ext:pdf size:>1mb modified:<30d` parcourt tous les sous-dossiers, et `content:` l'intérieur des fichiers.
- **Annuler.** `Ctrl+Z` annule les copies, déplacements, renommages, nouveaux fichiers et aussi les mises à la corbeille.
- **Comparer et synchroniser des dossiers.** Montre ce qui diffère entre deux dossiers et copie ce que vous choisissez dans chaque sens.
- **ZIP, 7z et plus.** Compresse en ZIP ou 7z, avec mot de passe au besoin. Extrait aussi TAR, GZ, BZ2 et XZ.
- **Renommage par lot.** Avec modèles, rechercher et remplacer, et le résultat visible avant d'accepter.
- **Utilisation du disque.** Une carte montre ce qui remplit votre disque.
- **Doublons.** Trouve les fichiers au contenu identique et garde toujours une copie.
- **Étiquettes de couleur, taille des dossiers, sommes de contrôle et conversion d'images,** par un clic droit.
- **Intégré à Windows.** Glissez des fichiers vers d'autres programmes, ouvrez le menu complet de Windows avec `Maj+F10` et restaurez depuis la corbeille.
- **Pensé pour le clavier.** `Ctrl+K` trouve chaque commande par son nom.
- **Clair et sombre.** Suit Windows, ou utilise son propre thème et sa couleur.
- **Dix langues.** Démarre dans la langue de votre Windows.

| | |
| --- | --- |
| ![](split.webp) | ![](disk-usage.webp) |
| ![](quick-look.webp) | ![](compare.webp) |
| ![](batch-rename.webp) | ![](list.webp) |

## Télécharger

Prenez `AstroFiles-Setup.exe` sur la [page des versions](https://github.com/AstroSoftwareMoon/AstroFiles/releases) et ouvrez-le : il s'installe en un clic, sans droits d'administrateur. Pour ne rien installer, `AstroFiles.exe` fonctionne tel quel. Windows 10 ou 11 64 bits est nécessaire.

> [!NOTE]
> Le programme n'est pas signé avec un certificat payant : Windows peut afficher un avertissement SmartScreen la première fois.

## Compiler

Avec [Rust](https://rustup.rs) 1.93 ou plus récent :

```sh
git clone https://github.com/AstroSoftwareMoon/AstroFiles
cd AstroFiles
cargo build --release
```

## Contribuer

Idées, rapports de bogues et modifications sont bienvenus. Les traductions ont été faites par une machine ; les corrections de locuteurs natifs aident beaucoup : chaque langue est un fichier dans [`locales/`](../locales). Les détails sont dans le [README en anglais](../README.md).

## Licence

[MIT](../LICENSE)
