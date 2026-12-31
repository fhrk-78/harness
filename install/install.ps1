# Installs the harness TUI (f7h) for Windows.
#   pwsh -ExecutionPolicy Bypass -File install.ps1
#   iwr https://github.com/fhrk-78/harness/releases/latest/download/install.ps1 -UseBasicParsing | iex
#
# HARNESS_RELEASE_URL overrides the release download base URL,
# HARNESS_INSTALL_DIR overrides %LOCALAPPDATA%\Programs\harness\bin.
$ErrorActionPreference = 'Stop'

$repo = 'fhrk-78/harness'
$asset = 'fhrk78-harness-tui-windows.zip'
$releaseUrl = if ($env:HARNESS_RELEASE_URL) { $env:HARNESS_RELEASE_URL } else { "https://github.com/$repo/releases/latest/download" }
$installDir = if ($env:HARNESS_INSTALL_DIR) { $env:HARNESS_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA 'Programs\harness\bin' }
$tmpDir = Join-Path ([System.IO.Path]::GetTempPath()) ("harness-install-" + [guid]::NewGuid().ToString('N'))

New-Item -ItemType Directory -Path $tmpDir -Force | Out-Null
try {
    $archive = Join-Path $tmpDir $asset
    Write-Host "Downloading $releaseUrl/$asset"
    Invoke-WebRequest -UseBasicParsing -Uri "$releaseUrl/$asset" -OutFile $archive
    Expand-Archive -Path $archive -DestinationPath $tmpDir -Force
    $srcDir = Get-ChildItem -Path $tmpDir -Directory | Where-Object {
        Test-Path (Join-Path $_.FullName 'nsh\app.json')
    } | Select-Object -First 1
    if (-not $srcDir) {
        throw "no harness package was found in $asset"
    }
    if (-not (Test-Path (Join-Path $srcDir.FullName 'f7h.exe'))) {
        throw "f7h.exe was not found in $asset"
    }
    if (Test-Path $installDir) {
        Remove-Item -Path $installDir -Recurse -Force
    }
    New-Item -ItemType Directory -Path $installDir -Force | Out-Null
    Copy-Item -Path (Join-Path $srcDir.FullName '*') -Destination $installDir -Recurse -Force
} finally {
    Remove-Item -Path $tmpDir -Recurse -Force -ErrorAction SilentlyContinue
}

# Add the install directory to the user PATH.
$normalized = $installDir.TrimEnd('\')
$userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
$entries = @($userPath -split ';' | Where-Object { $_ -ne '' })
if (-not ($entries | Where-Object { $_.TrimEnd('\') -ieq $normalized })) {
    $newPath = (@($entries) + $installDir) -join ';'
    [Environment]::SetEnvironmentVariable('Path', $newPath, 'User')
    Write-Host "Added $installDir to the user PATH"
}
if (-not ($env:Path -split ';' | Where-Object { $_.TrimEnd('\') -ieq $normalized })) {
    $env:Path = "$env:Path;$installDir"
}

Write-Host "Installed f7h to $(Join-Path $installDir 'f7h.exe')"
Write-Host 'Open a new terminal and run: f7h'
