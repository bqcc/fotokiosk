# Buduje program i składa folder do-kiosku, gotowy do skopiowania na kiosk.
# Niczego nie instaluje i nie kontaktuje się z kioskiem ani z maszyną.
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
cargo test --workspace
if ($LASTEXITCODE) { throw 'Testy nie przeszły.' }
cargo build --release -p kiosk -p kiosk-serwer
if ($LASTEXITCODE) { throw 'Budowanie nie powiodło się.' }
New-Item -ItemType Directory -Force do-kiosku\konfiguracja | Out-Null
Copy-Item target\release\kiosk.exe, target\release\kiosk-serwer.exe do-kiosku\
# heif.dll czyta zdjęcia z iPhone'ów. Licencja każe dołączyć jej tekst.
Copy-Item crates\obraz\heif\heif.dll, crates\obraz\heif\LICENCJA-*.txt do-kiosku\
Copy-Item konfiguracja\*.csv do-kiosku\konfiguracja\
Write-Host "Gotowe: $PSScriptRoot\do-kiosku"
