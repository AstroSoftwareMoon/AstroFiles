<div align="center">

<img src="../assets/logo.svg" width="96" alt="">

# AstroFiles

**Windows 10 / 11 向けの、無料で高速、ミニマルなファイル エクスプローラー。Rust 製です。**

[English](../README.md) · [Español](README.es.md) · [Português](README.pt-BR.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [Italiano](README.it.md) · [Русский](README.ru.md) · **日本語** · [한국어](README.ko.md) · [简体中文](README.zh-CN.md)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="hero-dark.webp">
  <img src="hero-light.webp" alt="AstroFiles">
</picture>

</div>

見た目も操作も使い慣れたエクスプローラーのまま、足りない機能を加えました。2 画面表示、本格的な検索、一括リネーム、ディスク使用量、重複ファイルの検出、元に戻す。小さなプログラム 1 つだけで、広告、アカウント、テレメトリはありません。

## 機能

- **タブと 2 画面。** タブは次回起動時に復元されます。`Ctrl+D` で 2 つのフォルダーを並べます。
- **高速。** 複数スレッドでフォルダーを読み込んで並べ替え、見える部分だけを描画します。
- **クイックルック。** `Space` でファイルを大きく表示し、拡大もできます。矢印キーで次へ進みます。
- **どこへでも移動。** `Ctrl+P` と名前の一部だけで、ファイルやフォルダーへ移動できます。
- **プレビュー。** 画像、テキスト、色付きのコード、ZIP / 7z の中身を開かずに確認できます。
- **強力な検索。** `請求書 ext:pdf size:>1mb modified:<30d` ですべてのサブフォルダーを、`content:` でファイルの中身を検索します。
- **元に戻す。** `Ctrl+Z` でコピー、移動、名前の変更、新規作成に加え、ごみ箱への削除も取り消せます。
- **フォルダーの比較と同期。** 2 つのフォルダーの違いを表示し、選んだものを双方向にコピーします。
- **ZIP、7z など。** ZIP または 7z に圧縮でき、パスワードも設定できます。TAR、GZ、BZ2、XZ の展開にも対応します。
- **一括リネーム。** パターンや検索と置換に対応し、結果を事前に確認できます。
- **ディスク使用量。** 何が容量を使っているかを地図で表示します。
- **重複ファイル。** 内容が同じファイルを見つけ、必ず 1 つは残します。
- **色のタグ、フォルダーのサイズ、チェックサム、画像の変換**を右クリックから使えます。
- **Windows の一部として。** ほかのプログラムへのドラッグ、`Shift+F10` での Windows の完全なメニュー、ごみ箱からの復元に対応します。
- **キーボード中心。** `Ctrl+K` ですべてのコマンドを名前で探せます。
- **ライトとダーク。** Windows に合わせるか、独自のテーマと色を選べます。
- **10 言語。** お使いの Windows の言語で起動します。

| | |
| --- | --- |
| ![](split.webp) | ![](disk-usage.webp) |
| ![](quick-look.webp) | ![](compare.webp) |
| ![](batch-rename.webp) | ![](japanese.webp) |

## ダウンロード

[リリース ページ](https://github.com/AstroSoftwareMoon/AstroFiles/releases)から `AstroFiles-Setup.exe` を入手して開くと、管理者権限なしでワンクリックでインストールできます。インストールしたくない場合は `AstroFiles.exe` をそのまま使えます。64 ビット版の Windows 10 または 11 が必要です。

> [!NOTE]
> 有料の証明書で署名していないため、初回に SmartScreen の警告が表示されることがあります。

## ビルド

[Rust](https://rustup.rs) 1.93 以降が必要です。

```sh
git clone https://github.com/AstroSoftwareMoon/AstroFiles
cd AstroFiles
cargo build --release
```

## 参加する

アイデア、不具合の報告、変更の提案を歓迎します。翻訳は機械によるものなので、母語話者による修正は大きな助けになります。各言語は [`locales/`](../locales) の 1 ファイルです。詳しくは[英語版 README](../README.md) をご覧ください。

## ライセンス

[MIT](../LICENSE)
