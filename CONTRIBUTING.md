# CONTRIBUTING.md

## 開発環境のセットアップ

Native ShellのCLIが必要

https://nsh.dev/docs/installation/

```bash
git clone -b develop https://github.com/fhrk-78/harness.git f7h
cd f7h
```

## 起動

```bash
nsh run # プラットフォームに合わせた起動
nsh run --target tui # TUIを起動
```

## ビルド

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

## バージョンアップ

`/CHANGELOG.md`, `Cargo.toml`, `nsh.json`を変更
