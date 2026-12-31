param(
    [string]$DataDir = $(Join-Path $env:APPDATA 'com.livetrans.desktop'),
    [switch]$SkipModel
)

$ErrorActionPreference = 'Stop'

$target = Join-Path $DataDir 'vieneu'
New-Item -ItemType Directory -Force -Path $target | Out-Null
$zip = Join-Path $env:TEMP 'live-trans-vieneu-windows-x86_64.zip'
$url = 'https://github.com/vuisme/VieNeu-TTS-Rust/releases/latest/download/vieneu-windows-x86_64.zip'

Write-Output "Downloading $url"
Invoke-WebRequest -Uri $url -OutFile $zip -UseBasicParsing
Expand-Archive -LiteralPath $zip -DestinationPath $target -Force
Remove-Item -LiteralPath $zip -Force

$found = Get-ChildItem -LiteralPath $target -Recurse -Filter 'vieneu.exe' -File | Select-Object -First 1
if ($null -eq $found) {
    throw "vieneu.exe not found after extracting into $target"
}
$resolvedTarget = (Resolve-Path -LiteralPath $target).Path
if ($found.DirectoryName -ne $resolvedTarget) {
    Get-ChildItem -LiteralPath $found.DirectoryName -Force | ForEach-Object {
        Move-Item -LiteralPath $_.FullName -Destination $resolvedTarget -Force
    }
}
$exe = Join-Path $target 'vieneu.exe'
if (-not (Test-Path -LiteralPath $exe)) {
    throw "vieneu.exe was not found at $exe after normalization"
}

if (-not $SkipModel) {
    Push-Location $target
    try {
        Write-Output 'Downloading the VieNeu q8 model'
        & $exe download --model q8
        if ($LASTEXITCODE -ne 0) { throw 'VieNeu model download failed' }
    } finally {
        Pop-Location
    }
}

Write-Output "VieNeu-TTS is installed at $exe"
Write-Output 'Open Settings > TTS in Live Trans and use Check VieNeu status and Test voice.'
