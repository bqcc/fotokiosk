# Cała droga zlecenia na jednym komputerze, bez kiosku, bez prawdziwej maszyny i bez druku:
# nasz serwer na porcie próbnym, cztery zlecenia i udawana maszyna z paczki, która je odbiera i sprawdza.
param([int]$Port = 10690, [int]$Zdjec = 2005)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = New-Object Text.UTF8Encoding $false
Set-Location $PSScriptRoot
if ($Port -eq 1069) { throw 'Port 1069 jest dla prawdziwej maszyny. Użyj innego.' }

$pakiet = 'target\proba\kiosk-pakiet'
if (-not (Test-Path $pakiet)) { Expand-Archive kiosk-pakiet.zip target\proba }
$udawana = "$pakiet\modul-wysylania\wynik\testy\UdawanaMaszyna.exe"
if (-not (Test-Path $udawana)) { & "$pakiet\modul-wysylania\zbuduj.ps1" -BezTestow }
cargo build --release -p kiosk-serwer
if ($LASTEXITCODE) { throw 'Budowanie serwera nie powiodło się.' }
cargo build --release -p zlecenia --example proba
if ($LASTEXITCODE) { throw 'Budowanie próby nie powiodło się.' }

$dane = "$PSScriptRoot\target\proba\dane-$(Get-Date -Format yyyyMMdd-HHmmss)"
$program = "$PSScriptRoot\target\release\kiosk-serwer.exe"
# Konto w paczce jest zmyślone.
& $program --ustaw-konto "$pakiet\wzorce\zlecenia\o0100653\DATA\order.xml" --dane $dane
if ($LASTEXITCODE) { throw 'Nie udało się ustawić konta.' }
& $program --ustaw-licznik 100 --dane $dane
if ($LASTEXITCODE) { throw 'Nie udało się ustawić licznika.' }

$serwer = Start-Process $program "--port $Port --maszyna 127.0.0.1 --dane `"$dane`"" -PassThru -WindowStyle Hidden
try {
    & target\release\examples\proba.exe $dane "$pakiet\test-kadrowania" $Zdjec
    if ($LASTEXITCODE) { throw 'Nie udało się zapisać zleceń.' }
    if ($serwer.HasExited) { throw 'Serwer się nie uruchomił. Powód jest w folderze Dziennik.' }
    & $udawana $Port "$dane\Odebrane" 60 jak-maszyna 15 | Tee-Object "$dane\rozmowa.txt" | Select-String 'zlecenie|BLAD|UWAGA|Koniec'
    $uwagi = $LASTEXITCODE
} finally {
    if (-not $serwer.HasExited) { $serwer.Kill() }
}
$czeka = @(Get-ChildItem "$dane\Gotowe").Count
$odebrane = @(Get-ChildItem "$dane\Odebrane" -Directory).Count
$ostrzezenia = @(Select-String 'UWAGA|Odrzucono|Pomijam|Nie można' "$dane\Dziennik\*.log" -Encoding UTF8)
$ostrzezenia | ForEach-Object { $_.Line }
"Odebrane zlecenia: $odebrane, zostało w kolejce: $czeka, ostrzeżeń serwera: $($ostrzezenia.Count)"
"Pliki: $dane"
if ($uwagi -or $czeka -or $odebrane -ne 4 -or $ostrzezenia.Count) { throw 'Próba nie przeszła.' }
Write-Host 'Próba przeszła bez uwag.'
