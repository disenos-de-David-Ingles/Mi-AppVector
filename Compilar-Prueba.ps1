#Requires -Version 7.3
[CmdletBinding()]
param([switch]$ConRed, [string]$Proyecto = $PSScriptRoot, [ValidateRange(0, 999999)] [int]$Ultimo = 7)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path -LiteralPath $Proyecto).Path
if (!(Test-Path -LiteralPath "$repo/apps/vectorcraft/Cargo.toml")) { throw "No encuentro VectorCraft en $repo" }
$old = $env:VECTORCRAFT_EMBED_FONTS
Push-Location -LiteralPath $repo
try {
    $env:VECTORCRAFT_EMBED_FONTS = '1'
    $flags = @('build','--locked','--profile','preview','-p','vectorcraft','--bin','vectorcraft')
    if (!$ConRed) { $flags += '--offline' }
    cargo +1.100.0 @flags
    if ($LASTEXITCODE -ne 0) { throw 'Compilación fallida. Si faltan dependencias locales, vuelve a ejecutar con -ConRed.' }
    $metadata = cargo +1.100.0 metadata --no-deps --format-version 1 --offline --locked
    if ($LASTEXITCODE -ne 0) { throw 'No se pudo determinar el directorio de Cargo.' }
    $base = ($metadata | ConvertFrom-Json -AsHashtable).target_directory
    $src = (Get-Item -LiteralPath (Join-Path $base 'preview/vectorcraft.exe')).FullName
    $salida = Split-Path -Parent $repo
    $last = $Ultimo
    foreach ($f in Get-ChildItem -LiteralPath $salida -Filter 'VectorCraft-*.exe' -File) {
        if ($f.BaseName -match '^VectorCraft-(\d+)$') { $last = [Math]::Max($last,[int]$Matches[1]) }
    }
    $dest = Join-Path $salida ('VectorCraft-{0:D2}.exe' -f ($last+1))
    [IO.File]::Copy($src,$dest,$false)
    if ((Get-FileHash -LiteralPath $src).Hash -ne (Get-FileHash -LiteralPath $dest).Hash) { throw "Copia distinta del original en $dest" }
    $version = & $dest --version | Out-String
    if ($LASTEXITCODE -ne 0 -or $version -notmatch 'vectorcraft') { throw "Error de versión en $dest" }
    Write-Host $version.Trim()
    Get-Item -LiteralPath $dest | Select-Object FullName,Length
} finally {
    $env:VECTORCRAFT_EMBED_FONTS = $old
    Pop-Location
}
