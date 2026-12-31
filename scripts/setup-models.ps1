param(
    [string[]]$Languages = @('en'),
    [switch]$All,
    [string]$DataDir = $(Join-Path $env:APPDATA 'com.livetrans.desktop'),
    [string]$Repo = 'dkaraush/tinyasr'
)

$ErrorActionPreference = 'Stop'
$modelsDir = Join-Path $DataDir 'models'
New-Item -ItemType Directory -Force -Path $modelsDir | Out-Null

$languageMap = @{
    'en' = 'en-ru-uk.tzf'
    'ru' = 'en-ru-uk.tzf'
    'uk' = 'en-ru-uk.tzf'
    'vi' = 'vi.tzf'
    'zh' = 'zh.tzf'
    'ja' = 'ja.tzf'
    'ko' = 'ko.tzf'
    'fr' = 'fr-de.tzf'
    'de' = 'fr-de.tzf'
    'es' = 'en-es-it-pt.tzf'
    'it' = 'en-es-it-pt.tzf'
    'pt' = 'en-es-it-pt.tzf'
    'fa' = 'en-fa.tzf'
    'km' = 'en-km.tzf'
    'hi' = 'hi-mr-ur.tzf'
    'mr' = 'hi-mr-ur.tzf'
    'ur' = 'hi-mr-ur.tzf'
    'ta' = 'ta-te-kn-ml.tzf'
    'te' = 'ta-te-kn-ml.tzf'
    'kn' = 'ta-te-kn-ml.tzf'
    'ml' = 'ta-te-kn-ml.tzf'
    'tr' = 'tr-az.tzf'
    'az' = 'tr-az.tzf'
    'th' = 'th-lo.tzf'
    'lo' = 'th-lo.tzf'
    'id' = 'id-ms.tzf'
    'ms' = 'id-ms.tzf'
    'pl' = 'pl-cs-sk.tzf'
    'cs' = 'pl-cs-sk.tzf'
    'sk' = 'pl-cs-sk.tzf'
    'nl' = 'nl-sv-no-da-is-af.tzf'
    'sv' = 'nl-sv-no-da-is-af.tzf'
    'no' = 'nl-sv-no-da-is-af.tzf'
    'da' = 'nl-sv-no-da-is-af.tzf'
    'is' = 'nl-sv-no-da-is-af.tzf'
    'af' = 'nl-sv-no-da-is-af.tzf'
    'bg' = 'bg-sr-hr-bs-sl-mk.tzf'
    'sr' = 'bg-sr-hr-bs-sl-mk.tzf'
    'hr' = 'bg-sr-hr-bs-sl-mk.tzf'
    'bs' = 'bg-sr-hr-bs-sl-mk.tzf'
    'sl' = 'bg-sr-hr-bs-sl-mk.tzf'
    'mk' = 'bg-sr-hr-bs-sl-mk.tzf'
    'hu' = 'hu-fi-et.tzf'
    'fi' = 'hu-fi-et.tzf'
    'et' = 'hu-fi-et.tzf'
    'ka' = 'ka-hy.tzf'
    'hy' = 'ka-hy.tzf'
    'kk' = 'kk-ky.tzf'
    'ky' = 'kk-ky.tzf'
    'lt' = 'lt-lv.tzf'
    'lv' = 'lt-lv.tzf'
    'ro' = 'ro-sq.tzf'
    'sq' = 'ro-sq.tzf'
    'tt' = 'tt-ba.tzf'
    'ba' = 'tt-ba.tzf'
    'uz' = 'uz.tzf'
    'ar' = 'ar.tzf'
    'bn' = 'bn.tzf'
    'el' = 'el.tzf'
    'he' = 'he.tzf'
    'mn' = 'mn.tzf'
    'my' = 'my.tzf'
    'tg' = 'tg.tzf'
    'tk' = 'tk.tzf'
    'yue' = 'yue.tzf'
    'am' = 'am.tzf'
    'be' = 'be.tzf'
    'ku' = 'ku.tzf'
    'gu' = 'gu-bn-pa-si-or-as.tzf'
    'pa' = 'gu-bn-pa-si-or-as.tzf'
    'si' = 'gu-bn-pa-si-or-as.tzf'
    'or' = 'gu-bn-pa-si-or-as.tzf'
    'as' = 'gu-bn-pa-si-or-as.tzf'
}

function Get-GzipModel {
    param(
        [string]$AssetFile,
        [string]$OutputFile
    )
    $target = Join-Path $modelsDir $OutputFile
    if (Test-Path -LiteralPath $target) {
        Write-Output "Exists: $target"
        return
    }
    $url = "https://raw.githubusercontent.com/$Repo/main/models/$AssetFile.gz"
    $tmp = Join-Path $env:TEMP ("live-trans-model-" + $AssetFile + ".gz")
    Write-Output "Downloading $AssetFile.gz"
    Invoke-WebRequest -Uri $url -OutFile $tmp -UseBasicParsing
    $input = [System.IO.File]::OpenRead($tmp)
    try {
        $output = [System.IO.File]::Create($target)
        try {
            $gzip = New-Object System.IO.Compression.GZipStream($input, [System.IO.Compression.CompressionMode]::Decompress)
            try {
                $gzip.CopyTo($output)
            } finally {
                $gzip.Dispose()
            }
        } finally {
            $output.Dispose()
        }
    } finally {
        $input.Dispose()
        Remove-Item -LiteralPath $tmp -Force
    }
    Write-Output "Wrote $target"
}

Get-GzipModel -AssetFile 'silero_vad.onnx' -OutputFile 'silero_vad.onnx'

$modelFiles = @()
if ($All) {
    $modelFiles = @('am.tzf','ar.tzf','be.tzf','bg-sr-hr-bs-sl-mk.tzf','bn.tzf','el.tzf','en-es-it-pt.tzf','en-fa.tzf','en-km.tzf','en-ru-uk.tzf','fa.tzf','fr-de.tzf','gu-bn-pa-si-or-as.tzf','he.tzf','hi-mr-ur.tzf','hu-fi-et.tzf','id-ms.tzf','ja.tzf','ka-hy.tzf','kk-ky.tzf','ko.tzf','ku.tzf','lt-lv.tzf','mn.tzf','my.tzf','nl-sv-no-da-is-af.tzf','pl-cs-sk.tzf','ro-sq.tzf','ta-te-kn-ml.tzf','tg.tzf','th-lo.tzf','tk.tzf','tr-az.tzf','tt-ba.tzf','uz.tzf','vi.tzf','yue.tzf','zh.tzf')
}
foreach ($language in $Languages) {
    foreach ($part in ($language -split ',')) {
        $name = $part.Trim().ToLowerInvariant()
        if ($name.Length -eq 0) { continue }
        if ($name.EndsWith('.tzf')) {
            $modelFiles += $name
        } elseif ($languageMap.ContainsKey($name)) {
            $modelFiles += $languageMap[$name]
        } else {
            $modelFiles += "$name.tzf"
        }
    }
}
$modelFiles = $modelFiles | Select-Object -Unique

foreach ($name in $modelFiles) {
    Get-GzipModel -AssetFile $name -OutputFile $name
}

Write-Output "Models are ready in $modelsDir"
if ($modelFiles -contains 'en-ru-uk.tzf') {
    Write-Output 'English, Russian, and Ukrainian are covered by en-ru-uk.tzf; select that file as the ASR model in Settings > Speech.'
}
Write-Output 'Set the ASR model path and VAD model path in Live Trans Settings > Speech if you use a different data directory.'
