# fhrk-78/harness

AIに作らせてるAIハーネス

26.0.3の a00755d8a13dcda280fd3852cedaf151b2a82472 からMITでライセンスされています

自己主張が強いんじゃなくて、かっこいい名前が思い浮かばなかっただけな😠

なんとかbirdとかにしようと思ってた

## 開発起動

```bash
git clone https://github.com/fhrk-78/harness.git

nsh run --target tui # TUI
nsh run --target windows # Windows
nsh run --target linux # Linux (環境ごとにちょっとパッケージが必要だったり; 自分で調べろ)
```

## ビルド

```bash
# TUI
nsh package --target tui -o out/tui-windows
nsh package --target tui -o out/tui-linux # WindowsはWSLでやる

# Windows
winget install JRSofrware.InnoSetup # Windows (さいしょ)
nsh package --target windows -o out/windows

# Linux
nsh package --target linux -o out/linux
```
