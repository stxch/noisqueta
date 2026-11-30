# Gera C:\dev\pulso-dist\Pulso-windows.zip para mandar a outra pessoa:
# Pulso.exe (release sem simbolos) + runtime C++ da Microsoft + ffmpeg/ffprobe + LEIA-ME.
# Uso: powershell -ExecutionPolicy Bypass -File tools\empacotar.ps1
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$dist = 'C:\dev\pulso-dist'
$out = Join-Path $dist 'NOISQUETA'

Push-Location $root
cargo build --release -p pulso --target-dir C:/dev/pulso-dist-target --config profile.release.debug=false
if ($LASTEXITCODE -ne 0) { throw 'build falhou' }
Pop-Location

New-Item -ItemType Directory -Force $out | Out-Null
Copy-Item C:\dev\pulso-target\..\pulso-dist-target\release\pulso.exe (Join-Path $out 'NOISQUETA.exe')

$crt = Get-ChildItem 'C:\Program Files*\Microsoft Visual Studio\*\*\VC\Redist\MSVC\*\x64\Microsoft.VC*.CRT' -Directory | Sort-Object FullName | Select-Object -Last 1
Copy-Item (Join-Path $crt.FullName 'msvcp140.dll'), (Join-Path $crt.FullName 'vcruntime140.dll'), (Join-Path $crt.FullName 'vcruntime140_1.dll') $out

$ff = Get-ChildItem "$env:LOCALAPPDATA\Microsoft\WinGet\Packages\Gyan.FFmpeg*" -Recurse -Filter ffmpeg.exe | Select-Object -First 1
$ffroot = Split-Path $ff.DirectoryName
Copy-Item $ff.FullName, (Join-Path $ff.DirectoryName 'ffprobe.exe') $out
Copy-Item (Join-Path $ffroot 'LICENSE') (Join-Path $out 'ffmpeg-LICENSE.txt')

Copy-Item (Join-Path $PSScriptRoot 'LEIA-ME.txt') $out

$zip = Join-Path $dist 'NOISQUETA-windows.zip'
if (Test-Path $zip) { Remove-Item $zip }
Push-Location $dist
tar -a -c -f NOISQUETA-windows.zip NOISQUETA
Pop-Location
Write-Host "pronto: $zip"
