# Fotokiosk

Program na kiosk w zakładzie foto: klient podłącza nośnik, wybiera zdjęcia, format i kadr. Plan całości: [PLAN.md](PLAN.md). Co działa i co dalej: [STAN.md](STAN.md). Zlecenia odbiera na razie tylko **udawana maszyna**. Z prawdziwą program jeszcze nie rozmawiał.

## Uruchomienie

Zdjęcia do prób (60 różnych, powielonych do 5000 bez zajmowania miejsca):

```powershell
cargo run --release -p obraz --example zdjecia_probne -- dane/zdjecia-probne 5000
```

Program w oknie, z folderem zamiast nośnika:

```powershell
cargo run --release -p kiosk -- --rozmiar 1920x1080 --folder dane/zdjecia-probne
```

| Argument | Działanie |
|---|---|
| `--okno` | okno zamiast pełnego ekranu |
| `--rozmiar <szer>x<wys>` | okno o podanym wnętrzu w pikselach. `1920x1080` to rozmiar kiosku |
| `--folder <ścieżka>` | dodaje folder na ekranie startowym |
| `--dane <folder>` | konto, licznik i zlecenia w innym folderze niż `C:\ProgramData\Fotokiosk` |
| `--pomiar <plik>` | sam przewija listę i zapisuje wyniki do pliku. Czyta folder z `--folder`, a bez niego podłączony telefon |

Wyjście: Alt+F4. Folder do skopiowania na kiosk tworzy `zbuduj.ps1`. Obok `kiosk.exe` musi leżeć `heif.dll`, bez niego program się nie uruchomi.

Gdy obok programu leży folder `Zdjęcia pokazowe`, dwukrotne kliknięcie włącza pokaz z tymi zdjęciami. Pokaz ma własny folder danych i niczego nie wysyła.

## Wysyłanie zleceń

`kiosk.exe` zapisuje zlecenie na dysku, a `kiosk-serwer.exe` wydaje je maszynie, gdy ona o nie zapyta. Bez konta i licznika w folderze danych kiosk działa w wersji próbnej: pokazuje podsumowanie i niczego nie zapisuje.

Cała droga z udawaną maszyną, na tym komputerze i na porcie 10690, z 2005 zdjęciami:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\proba-wysylania.ps1
```

Krótsza próba: dopisać `-Zdjec 12`. Skrypt sam rozpakowuje `kiosk-pakiet.zip`, a wyniki zostawia w `target\proba`.

| Polecenie | Działanie |
|---|---|
| `kiosk-serwer --ustaw-konto <order.xml>` | bierze dane konta ze zlecenia SPC i zapisuje je zaszyfrowane w `konto.dat` |
| `kiosk-serwer --ustaw-licznik <numer>` | ostatni numer użyty przez SPC. Następne zlecenie dostanie kolejny |
| `kiosk-serwer --port <port> --maszyna <adres IP>` | wydaje zlecenia, tylko podanemu adresowi |

Do każdego można dodać `--dane <folder>`. Serwer nie ma domyślnego portu ani adresu, więc uruchomiony przypadkiem niczego nie wyśle. **Serwer z portem 1069 i adresem prawdziwej maszyny oznacza druk**, dlatego wymaga osobnej zgody właściciela.

## Części

| Folder | Zawartość |
|---|---|
| `crates/rdzen` | produkty, ceny, kadr, wybór, układ zdjęć, gesty. Bez ekranu i dysku |
| `crates/obraz` | odczyt wszystkich formatów, podglądy zdjęć i pliki JPG do druku. W `heif` jest biblioteka do HEIC i AVIF |
| `crates/nosniki` | wykrywanie nośników i telefonów, lista zdjęć i odczyt plików. Tylko odczyt |
| `crates/zlecenia` | konto, licznik, `order.xml`, foldery zleceń |
| `crates/maszyna` | rozmowa z maszyną. W `testy` są nagrane bajty, z którymi porównują testy |
| `crates/kiosk-serwer` | program wydający zlecenia, archiwum na 14 dni, dziennik |
| `crates/kiosk` | ekrany (GPUI), dotyk, pamięć podglądów, zlecenia odłożone na 24 godziny (`C:\ProgramData\Fotokiosk\odlozone`), kopie wybranych zdjęć (`C:\ProgramData\Fotokiosk\kopie`) |
| `konfiguracja` | produkty i wymiary. Program szuka tego folderu kolejno w `C:\ProgramData\Fotokiosk`, obok siebie i w bieżącym folderze |

`crates/kiosk/examples/palec.rs` udaje palce i robi zrzuty okna, gdy nie ma ekranu dotykowego. Tryb cichy nie zabiera ekranu: program zbudowany z `--features proby` leży pod innymi oknami, a `palec` działa ze zmienną `FOTOKIOSK_CICHO=1`. Gdy takich programów działa kilka, `FOTOKIOSK_PROCES` podaje numer procesu tego właściwego. Takiego programu nie kopiować na kiosk.

## Próby z wolnym i wyjmowanym nośnikiem

Działają tylko w programie zbudowanym z `--features proby`. Zawsze dodawać `--dane <folder próbny>`.

| Zmienna albo argument | Działanie |
|---|---|
| `FOTOKIOSK_HAMULEC=<nazwa>` | spowalnia odczyt zdjęć: `wolny` (stary pendrive, 4 MB/s), `usb2` (20 MB/s), `usb3` (100 MB/s) albo `telefon` (28 MB/s, zdjęcia tylko w całości). Spowalnia też zapis, jak dysk HDD kiosku |
| `FOTOKIOSK_UDAWANY=<folder>` | folder udaje pendrive. Zmiana jego nazwy to wyjęcie z gniazda, a przywrócenie nazwy to włożenie |
| `--pomiar-kopii <plik>` | klient na niby przewija listę i wybiera zdjęcia przez minutę. Zapisuje, jak długo czekał na obraz i na kopie |
| `FOTOKIOSK_WYBOR=<liczba>` | w tym pomiarze: tyle zdjęć klient wybiera naraz w drugiej sekundzie |
| `FOTOKIOSK_BEZ_KOPII=1` | wyłącza kopiowanie, do porównania |

## Potrzebne do budowania

Rust, CMake, NASM oraz Visual Studio Build Tools z Windows SDK.

`heif.dll` (libheif, libde265 i dav1d) jest w repozytorium gotowy. Nową wersję buduje `crates/obraz/heif/zbuduj-heif.ps1`, który pobiera źródła i potrzebuje jeszcze Gita i Pythona 3.10 albo nowszego. Biblioteki libheif i libde265 są na licencji LGPL: ich licencje jadą na kiosk razem z programem, a plik można podmienić na własny.
