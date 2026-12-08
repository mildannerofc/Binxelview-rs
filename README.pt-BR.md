# Binxelview (Rust)

Reescrita em Rust do [**Binxelview**](https://github.com/bbbradsmith/binxelview), o explorador de imagens
binárias de Brad Smith: mostra os dados de qualquer arquivo como uma grade de pixels, para achar gráficos sem
compressão, mapas de tiles, paletas e outros dados organizados em grade durante engenharia reversa.

* **Mesmo resultado do original**: os algoritmos (extração de pixels, strides, tiling, twiddle e paletas) são um
  port direto e os 31 presets `.bxp` são **os originais, sem alteração**. Presets, arquivos `.ini`, opções de linha
  de comando e formatos de paleta (RGB24, VGA 6 bits, RIFF da Microsoft, imagem indexada) são compatíveis.
* **UI moderna** (egui) com **tema claro, escuro e do sistema** (*Options → Theme*), aceleração por GPU,
  diálogos nativos e arrastar e soltar arquivos.
* **Multiplataforma**: Windows, Linux e macOS em x64 e ARM64 (e Windows x86).

## Downloads

Na página de [Releases](../../releases):

* Windows: `binxelview-<versão>-windows-{x64,x86,arm64}.zip`
* Linux: `.deb` (amd64/arm64), `.AppImage` (x86_64/aarch64) e `.tar.gz`
* macOS: `.dmg` universal ou `.zip` arm64/x64 (assinatura ad-hoc: no primeiro uso, botão direito → Abrir)

## Uso rápido

Abra um arquivo (`Ctrl+O` ou arraste), escolha um preset no menu **Preset**, role pelo arquivo e ajuste os
parâmetros até a grade alinhar. Passe o mouse sobre a imagem para ver posição e valor de cada pixel; clique com o
botão direito para salvar a imagem, mover a posição ou copiar pixels para a paleta.

Atalhos: `Ctrl+O` abrir, `Ctrl+R` recarregar, `Ctrl+W` janela de pixels, `Alt+0` início, `Alt+B/I/X/R/N` avança
1 byte/bit/pixel/linha/imagem (com `Shift` volta).

## Compilar

```sh
cargo build --release   # Rust 1.95+
cargo test
```

O workflow `.github/workflows/build.yml` compila tudo (Windows x64/x86/ARM64, Linux x64/ARM64 com DEB e
AppImage, macOS arm64/x64/universal) e, ao enviar uma tag `vX.Y.Z`, publica uma Release com os pacotes e
`SHA256SUMS.txt`.

Licença: Creative Commons Attribution 4.0 (ver `LICENSE.md`). Programa original © Brad Smith et al.
