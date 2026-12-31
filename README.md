# fhrk-78/harness

AIに作らせてるAIハーネス

26.beta-1の[Commit`a00755d`](https://github.com/fhrk-78/harness/commit/a00755d8a13dcda280fd3852cedaf151b2a82472)からMITでライセンスされています

自己主張が強いんじゃなくて、かっこいい名前が思い浮かばなかっただけな😠

なんとかbirdとかにしようと思ってた

## インストール

| OS | 種類 | ファイル名 | 起動 |
| --- | --- | --- | --- |
| Windows | GUI | `fhrk78-harness-setup.exe` | インストーラーを実行 |
| Windows | TUI | `fhrk78-harness-tui-windows.zip` | 展開して `f7h.exe` |
| Linux | GUI | `fhrk78-harness-x86_64.AppImage` | `chmod +x` して実行 |
| Linux | GUI | `fhrk78-harness.flatpak` | `flatpak install --user` して `flatpak run` |
| Linux | TUI | `fhrk78-harness-tui-linux.tar.gz` | 展開して `f7h` |

https://github.com/fhrk-78/harness/releases

TUI（`f7h`）はインストールスクリプトでも入れられる（`%LOCALAPPDATA%\Programs\harness\bin` / `~/.local/bin` に配置して PATH に登録）。

```powershell
# Windows (PowerShell)
irm https://github.com/fhrk-78/harness/releases/latest/download/install.ps1 | iex
```

```bash
# Linux (TUI)
curl -fsSL https://github.com/fhrk-78/harness/releases/latest/download/install.sh | sh
```

```bash
# Linux GUI (AppImage)
chmod +x fhrk78-harness-x86_64.AppImage
./fhrk78-harness-x86_64.AppImage

# Linux GUI (Flatpak)
flatpak install --user fhrk78-harness.flatpak
flatpak run dev.hapichan.harness
```

Linux の GUI は GTK 4 と WebKitGTK を使う（AppImage はシステムのものを使う。Flatpak は GNOME ランタイムに含まれる）。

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
Rename-Item -Path "out/tui-windows/fhrk78-harness/fhrk78harness.exe" -NewName "f7h.exe"
Compress-Archive -Path "out/tui-windows/fhrk78-harness" -DestinationPath "out/tui-windows/fhrk78-harness-tui-windows.zip"
```

```bash
# Linux GUI (AppImage)
# appimagetool が必要 (PATH か NSH_APPIMAGETOOL に置く)
nsh package --target linux --format appimage -o out/linux
# => out/linux/fhrk78-harness-x86_64.AppImage

# Linux GUI (Flatpak)
# flatpak-builder と flatpak があると .flatpak バンドルまで作る（無ければマニフェストだけ）
nsh package --target linux --format flatpak -o out/linux-flatpak
# => out/linux-flatpak/fhrk78-harness.flatpak
#    out/linux-flatpak/flatpak/dev.hapichan.harness.yml

# TUI Linux (WindowsはWSLでやる)
nsh package --target tui -o out/tui-linux
mv out/tui-linux/fhrk78-harness/fhrk78harness out/tui-linux/fhrk78-harness/f7h
tar -czf out/tui-linux/fhrk78-harness.tar.gz -C out/tui-linux fhrk78-harness
mv out/tui-linux/fhrk78-harness.tar.gz out/tui-linux/fhrk78-harness-tui-linux.tar.gz
```
