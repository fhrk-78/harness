# fhrk-78/harness

AIに作らせてるAIハーネス

WTFPLでライセンスされています

自己主張が強いんじゃなくて、かっこいい名前が思い浮かばなかっただけな😠

なんとかbirdとかにしようと思ってた

## 開発起動

```bash
git clone https://github.com/fhrk-78/harness.git

nsh run --target tui # TUI
nsh run --target windows # Windows
```

## ビルド

`/.nsh/out`に出力される

```bash
# TUI
nsh package --target tui

# Windows
winget install JRSofrware.InnoSetup #インストーラーを作るため
nsh package --target windows
```
