$ErrorActionPreference = 'Stop'
$project = Split-Path $PSScriptRoot -Parent
Set-Location $project
$hostTriple = (rustc -vV | Select-String '^host: ').Line.Split(' ')[1]
if ($hostTriple -ne 'x86_64-pc-windows-msvc') { throw "Windows x64 MSVC 도구가 필요합니다. 현재 대상은 $hostTriple 입니다." }
# Rust writes source paths into the programs; keep the Windows user name out of them.
$env:CARGO_ENCODED_RUSTFLAGS = "--remap-path-prefix=$env:USERPROFILE=~"
# Tauri builds and bundles both Cargo binary targets.
npm run tauri build -- --config src-tauri/tauri.installer.conf.json --bundles nsis
if ($LASTEXITCODE -ne 0) { throw 'NSIS 설치 파일 빌드 실패' }
