# fhrk-78/harness

AIに作らせてるAIハーネス

26.beta-1の[Commit`a00755d`](https://github.com/fhrk-78/harness/commit/a00755d8a13dcda280fd3852cedaf151b2a82472)からMITでライセンスされています

自己主張が強いんじゃなくて、かっこいい名前が思い浮かばなかっただけな😠

なんとかbirdとかにしようと思ってた

## インストール

| OS | 種類 | ファイル名 |
| --- | --- | --- |
| Windows | GUI | `fhrk78-harness-setup.exe` |
| Windows | TUI | `fhrk78-harness-tui-windows.zip` |
| Linux | GUI | `fhrk78-harness-linux.tar.gz` |
| Linux | TUI | `fhrk78-harness-tui-linux.tar.gz` |

https://github.com/fhrk-78/harness/releases

## 開発

### 開発起動

```bash
git clone https://github.com/fhrk-78/harness.git

nsh run --target tui # TUI
nsh run --target windows # Windows
nsh run --target linux # Linux (環境ごとにちょっとパッケージが必要だったり; 自分で調べろ)
```

### ビルド

```pwsh
# Windows
winget install JRSofrware.InnoSetup # Windows (さいしょ)
nsh package --target windows -o out/windows

# TUI Windows
nsh package --target tui -o out/tui-windows
Compress-Archive -Path "out/tui-windows/fhrk78-harness" -DestinationPath "out/tui-windows/fhrk78-harness-tui-windows.zip"
```

```bash
# Linux
nsh package --target linux -o out/linux
mv out/linux/fhrk78-harness.tar.gz out/linux/fhrk78-harness-linux.tar.gz

## TUI Linux
nsh package --target tui -o out/tui-linux # WindowsはWSLでやる
mv out/tui-linux/fhrk78-harness.tar.gz out/tui-linux/fhrk78-harness-tui-linux.tar.gz
```
