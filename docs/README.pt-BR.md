<div align="center">

<img src="../assets/logo.svg" width="96" alt="">

# AstroFiles

**Um explorador de arquivos gratuito, rápido e minimalista para Windows 10 e 11, escrito em Rust.**

[English](../README.md) · [Español](README.es.md) · **Português** · [Français](README.fr.md) · [Deutsch](README.de.md) · [Italiano](README.it.md) · [Русский](README.ru.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [简体中文](README.zh-CN.md)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="hero-dark.webp">
  <img src="hero-light.webp" alt="AstroFiles">
</picture>

</div>

Parece e funciona como o explorador que você já conhece, e acrescenta o que falta: dois painéis, uma busca de verdade, renomeação em lote, uso do disco, duplicados e desfazer. Um único programa pequeno, sem anúncios, sem conta e sem telemetria.

## Recursos

- **Abas e dois painéis.** As abas voltam ao reabrir o programa. `Ctrl+D` coloca duas pastas lado a lado.
- **Rápido.** As pastas são lidas e ordenadas por várias threads, e as listas só desenham o que aparece.
- **Visualização rápida.** `Espaço` mostra o arquivo em tamanho grande, com zoom, e as setas passam ao próximo.
- **Ir a qualquer lugar.** `Ctrl+P` e parte do nome bastam para chegar a um arquivo ou pasta.
- **Pré-visualização.** Imagens, texto, código colorido e o conteúdo de arquivos ZIP / 7z, sem abri-los.
- **Busca poderosa.** `fatura ext:pdf size:>1mb modified:<30d` procura em todas as subpastas, e `content:` dentro dos arquivos.
- **Desfazer.** `Ctrl+Z` desfaz cópias, movimentações, renomeações, arquivos novos e também o que foi para a lixeira.
- **Comparar e sincronizar pastas.** Mostra o que muda entre duas pastas e copia o que você escolher em cada sentido.
- **ZIP, 7z e mais.** Compacta em ZIP ou 7z, com senha se quiser. Também extrai TAR, GZ, BZ2 e XZ.
- **Renomear em lote.** Com padrões, localizar e substituir, e o resultado visível antes de aceitar.
- **Uso do disco.** Um mapa mostra o que ocupa sua unidade.
- **Duplicados.** Encontra arquivos idênticos pelo conteúdo e sempre mantém uma cópia.
- **Etiquetas de cor, tamanho das pastas, somas de verificação e conversão de imagens,** com o botão direito.
- **Parte do Windows.** Arraste arquivos para outros programas, abra o menu completo do Windows com `Shift+F10` e restaure da lixeira.
- **Feito para o teclado.** `Ctrl+K` encontra qualquer comando pelo nome.
- **Claro e escuro.** Segue o Windows, ou usa tema e cor próprios.
- **Dez idiomas.** Começa no idioma do seu Windows.

| | |
| --- | --- |
| ![](split.webp) | ![](disk-usage.webp) |
| ![](quick-look.webp) | ![](compare.webp) |
| ![](batch-rename.webp) | ![](list.webp) |

## Baixar

Baixe `AstroFiles-Setup.exe` na [página de versões](https://github.com/AstroSoftwareMoon/AstroFiles/releases) e abra: instala com um clique, sem permissões de administrador. Se preferir não instalar, `AstroFiles.exe` funciona direto. Requer Windows 10 ou 11 de 64 bits.

> [!NOTE]
> O programa não é assinado com um certificado pago, então o Windows pode mostrar um aviso do SmartScreen na primeira vez.

## Compilar

Com [Rust](https://rustup.rs) 1.93 ou mais recente:

```sh
git clone https://github.com/AstroSoftwareMoon/AstroFiles
cd AstroFiles
cargo build --release
```

## Contribuir

Ideias, relatos de erros e mudanças são bem-vindos. As traduções foram feitas por máquina; correções de falantes nativos ajudam muito: cada idioma é um arquivo em [`locales/`](../locales). Veja os detalhes no [README em inglês](../README.md).

## Licença

[MIT](../LICENSE)
