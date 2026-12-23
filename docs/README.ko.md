<div align="center">

<img src="../assets/logo.svg" width="96" alt="">

# AstroFiles

**Windows 10 및 11을 위한 무료의 빠르고 미니멀한 파일 탐색기. Rust로 만들었습니다.**

[English](../README.md) · [Español](README.es.md) · [Português](README.pt-BR.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [Italiano](README.it.md) · [Русский](README.ru.md) · [日本語](README.ja.md) · **한국어** · [简体中文](README.zh-CN.md)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="hero-dark.webp">
  <img src="hero-light.webp" alt="AstroFiles">
</picture>

</div>

익숙한 탐색기처럼 보이고 동작하면서 부족했던 기능을 더했습니다. 두 개의 창, 제대로 된 검색, 일괄 이름 바꾸기, 디스크 사용량, 중복 파일 찾기, 실행 취소. 작은 프로그램 하나뿐이며 설치, 광고, 계정, 원격 분석이 없습니다.

## 기능

- **탭과 두 개의 창.** 다시 열면 탭이 복원됩니다. `Ctrl+D`로 두 폴더를 나란히 놓습니다.
- **빠른 속도.** 여러 스레드로 폴더를 읽고 정렬하며, 보이는 부분만 그립니다.
- **미리 보기.** 이미지, 텍스트, 색상 코드, ZIP 내용을 열지 않고 확인합니다.
- **강력한 검색.** `청구서 ext:pdf size:>1mb modified:<30d`는 모든 하위 폴더를, `content:`는 파일 내용을 검색합니다.
- **실행 취소.** `Ctrl+Z`로 복사, 이동, 이름 바꾸기, 새 파일을 되돌립니다.
- **일괄 이름 바꾸기.** 패턴, 찾기 및 바꾸기를 지원하고 결과를 미리 보여 줍니다.
- **디스크 사용량.** 무엇이 드라이브를 채우는지 지도로 보여 줍니다.
- **중복 파일.** 내용이 같은 파일을 찾고 항상 하나는 남깁니다.
- **ZIP.** 진행률을 보며 압축하고 풉니다.
- **키보드 중심.** `Ctrl+K`로 모든 명령을 이름으로 찾습니다.
- **밝은 테마와 어두운 테마.** Windows를 따르거나 직접 테마와 색을 고릅니다.
- **열 개 언어.** Windows의 언어로 시작합니다.

| | |
| --- | --- |
| ![](split.webp) | ![](disk-usage.webp) |
| ![](batch-rename.webp) | ![](list.webp) |

## 다운로드

[릴리스 페이지](https://github.com/AstroSoftwareMoon/AstroFiles/releases)에서 `AstroFiles.exe`를 받아 실행하세요. 설치할 필요가 없습니다. 64비트 Windows 10 또는 11이 필요합니다.

> [!NOTE]
> 유료 인증서로 서명되지 않아 처음 실행할 때 SmartScreen 경고가 표시될 수 있습니다.

## 빌드

[Rust](https://rustup.rs) 1.92 이상이 필요합니다.

```sh
git clone https://github.com/AstroSoftwareMoon/AstroFiles
cd AstroFiles
cargo build --release
```

## 참여하기

아이디어, 오류 보고, 변경 제안을 환영합니다. 번역은 기계가 했으므로 원어민의 교정이 큰 도움이 됩니다. 각 언어는 [`locales/`](../locales)의 파일 하나입니다. 자세한 내용은 [영문 README](../README.md)를 참고하세요.

## 라이선스

[MIT](../LICENSE)
