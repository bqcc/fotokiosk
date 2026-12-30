# Fotokiosk

Program na kiosk w zakładzie foto: klient podłącza nośnik, wybiera zdjęcia, format i kadr. Plan całości: [PLAN.md](PLAN.md). Co działa i co dalej: [STAN.md](STAN.md). Program na razie **nie wysyła zleceń do maszyny**.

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
| `--pomiar <plik>` | z `--folder`: sam przewija listę i zapisuje wyniki do pliku |

Wyjście: Alt+F4. Folder do skopiowania na kiosk tworzy `zbuduj.ps1`.

## Części

| Folder | Zawartość |
|---|---|
| `crates/rdzen` | produkty, ceny, kadr, wybór, układ zdjęć, gesty. Bez ekranu i dysku |
| `crates/obraz` | podglądy zdjęć |
| `crates/nosniki` | wykrywanie nośników i lista zdjęć, tylko odczyt |
| `crates/kiosk` | ekrany (GPUI), dotyk, pamięć podglądów, zlecenia odłożone na 24 godziny (`C:\ProgramData\Fotokiosk\odlozone`) |
| `konfiguracja` | produkty i wymiary. Program szuka tego folderu kolejno w `C:\ProgramData\Fotokiosk`, obok siebie i w bieżącym folderze |

`crates/kiosk/examples/palec.rs` udaje palce i robi zrzuty okna, gdy nie ma ekranu dotykowego.

## Potrzebne do budowania

Rust, CMake, NASM oraz Visual Studio Build Tools z Windows SDK.
