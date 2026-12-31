param(
    [string]$SourceDir = $(Join-Path $env:TEMP 'live-trans-tinyasr-src'),
    [string]$DataDir = $(Join-Path $env:APPDATA 'com.livetrans.desktop'),
    [string]$Repo = 'https://github.com/dkaraush/tinyasr.git'
)

$ErrorActionPreference = 'Stop'

if (-not (Test-Path -LiteralPath (Join-Path $SourceDir 'Cargo.toml'))) {
    Write-Output "Cloning TinyASR into $SourceDir"
    git clone --depth 1 $Repo $SourceDir
    if ($LASTEXITCODE -ne 0) { throw 'git clone failed' }
}

$cargoPath = Join-Path $SourceDir 'Cargo.toml'
$cargo = Get-Content -LiteralPath $cargoPath -Raw
if ($cargo -notmatch '"cdylib"') {
    $updated = $cargo -replace 'crate-type\s*=\s*\["rlib",\s*"staticlib"\]', 'crate-type = ["rlib", "staticlib", "cdylib"]'
    if ($updated -notmatch '"cdylib"') {
        throw 'Could not add cdylib to TinyASR Cargo.toml crate-type. Edit it manually and rebuild.'
    }
    Set-Content -LiteralPath $cargoPath -Value $updated -NoNewline
}

Push-Location $SourceDir
try {
    Write-Output 'Building TinyASR shared library with the C API'
    cargo build --release --features c-api
    if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }
} finally {
    Pop-Location
}

$releaseDir = Join-Path $SourceDir 'target\release'
$candidates = @('tinyasr.dll', 'libtinyasr.dll', 'libtinyasr.so', 'tinyasr.so', 'libtinyasr.dylib', 'tinyasr.dylib')
$library = $null
foreach ($name in $candidates) {
    $candidate = Join-Path $releaseDir $name
    if (Test-Path -LiteralPath $candidate) {
        $library = Get-Item -LiteralPath $candidate
        break
    }
}
if ($null -eq $library) {
    throw "Shared library not found in $releaseDir. Ensure cdylib is enabled in TinyASR Cargo.toml."
}

$nativeDir = Join-Path $DataDir 'native'
New-Item -ItemType Directory -Force -Path $nativeDir | Out-Null
$destination = Join-Path $nativeDir $library.Name
Copy-Item -LiteralPath $library.FullName -Destination $destination -Force
Write-Output "Copied $($library.Name) to $destination"
Write-Output 'Restart Live Trans or confirm the library path in Settings > Speech.'
