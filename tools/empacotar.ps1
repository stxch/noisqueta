# Gera o pacote do NOISQUETA em C:\dev\pulso-dist:
#   NOISQUETA\ (pasta pronta), NOISQUETA-windows.zip (portatil) e
#   NOISQUETA-Setup-<versao>.exe (instalador, se o Inno Setup estiver instalado).
# Conteudo: NOISQUETA.exe (release sem simbolos) + runtime C++ da Microsoft +
# ffmpeg/ffprobe LGPL (C:\dev\ffmpeg-lgpl) + LEIA-ME + licencas.
# Uso: powershell -ExecutionPolicy Bypass -File tools\empacotar.ps1
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$dist = 'C:\dev\pulso-dist'
$out = Join-Path $dist 'NOISQUETA'

Push-Location $root
# versão do Cargo.toml (workspace) vira a do instalador e a tag do release
$ver = (Select-String -Path (Join-Path $root 'Cargo.toml') -Pattern '^version = "(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
$env:NOISQUETA_VERSAO = $ver
Write-Host "versao $ver"
cargo build --release -p pulso --target-dir C:/dev/pulso-dist-target --config profile.release.debug=false
if ($LASTEXITCODE -ne 0) { throw 'build falhou' }
Pop-Location

if (Test-Path $out) { Remove-Item $out -Recurse -Force }
New-Item -ItemType Directory -Force $out | Out-Null
Copy-Item C:\dev\pulso-dist-target\release\pulso.exe (Join-Path $out 'NOISQUETA.exe')

$crt = Get-ChildItem 'C:\Program Files*\Microsoft Visual Studio\*\*\VC\Redist\MSVC\*\x64\Microsoft.VC*.CRT' -Directory | Sort-Object FullName | Select-Object -Last 1
Copy-Item (Join-Path $crt.FullName 'msvcp140.dll'), (Join-Path $crt.FullName 'vcruntime140.dll'), (Join-Path $crt.FullName 'vcruntime140_1.dll') $out

# ffmpeg LGPL (sem x264/x265); baixe em C:\dev\ffmpeg-lgpl (BtbN/FFmpeg-Builds, win64-lgpl)
$ff = Get-ChildItem 'C:\dev\ffmpeg-lgpl' -Recurse -Filter ffmpeg.exe | Select-Object -First 1
if (-not $ff) { throw 'ffmpeg LGPL nao encontrado em C:\dev\ffmpeg-lgpl' }
$ffroot = Split-Path $ff.DirectoryName
Copy-Item $ff.FullName, (Join-Path $ff.DirectoryName 'ffprobe.exe') $out
Copy-Item (Join-Path $ffroot 'LICENSE.txt') (Join-Path $out 'ffmpeg-LICENSE.txt')

Copy-Item (Join-Path $PSScriptRoot 'LEIA-ME.txt') $out
Copy-Item (Join-Path $root 'LICENSE.md'), (Join-Path $root 'AVISOS-DE-TERCEIROS.md') $out
New-Item -ItemType Directory -Force (Join-Path $out 'fontes-licencas') | Out-Null
Copy-Item (Join-Path $root 'crates\pulso\assets\fonts\*.txt') (Join-Path $out 'fontes-licencas')

$zip = Join-Path $dist 'NOISQUETA-windows.zip'
if (Test-Path $zip) { Remove-Item $zip }
Push-Location $dist
tar -a -c -f NOISQUETA-windows.zip NOISQUETA
Pop-Location
Write-Host "pronto: $zip"

$iscc = @("$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe", 'C:\Program Files (x86)\Inno Setup 6\ISCC.exe') | Where-Object { Test-Path $_ } | Select-Object -First 1
if ($iscc) {
    & $iscc /Q (Join-Path $PSScriptRoot 'instalador.iss')
    if ($LASTEXITCODE -ne 0) { throw 'Inno Setup falhou' }
    Get-ChildItem $dist -Filter 'NOISQUETA-Setup-*.exe' | ForEach-Object { Write-Host "instalador: $($_.FullName)" }
} else {
    Write-Host 'Inno Setup nao instalado: so o zip foi gerado (winget install JRSoftware.InnoSetup)'
}
