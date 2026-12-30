# Stan prac na 30.12.2026

Jesteśmy w **etapie 2** z [PLAN.md](PLAN.md) (część 11). Podstawowa aplikacja działa i przeszła próbę na kiosku, a uwagi właściciela po tej próbie są wprowadzone. Teraz kolej na wygląd, który przejmuje inny agent. Potem etap 3, wysyłanie zleceń.

Decyzje właściciela są w części 13 planu. Obowiązują też przy projektowaniu.

## Co działa

- Wykrywanie pendrive'ów, kart i dysków USB, lista zdjęć, podglądy JPG, PNG, TIFF, BMP i WebP.
- Formaty i ceny z plików CSV, do 3 formatów naraz.
- Lista zdjęć przewijana palcem, 7 wielkości, szczypanie, sortowanie od najnowszych i według folderów.
- Zaznaczanie, liczba sztuk, ramka kadru przesuwana palcem i zmieniana za rogi, cena na bieżąco.
- Pytanie o nowe zlecenie po włożeniu innego nośnika. Stare czeka 24 godziny.

**Nie ma jeszcze:** wysyłania do maszyny (przycisk „Dalej” kończy się podsumowaniem próbnym), ekranu szczegółów, przeglądu wybranych, HEIC, telefonów, Trybu Łatwego i panelu obsługi.

## Czego nie sprawdzono

- Układu z równą wielkością zdjęć na samym kiosku. Na komputerze programisty przewijanie 5000 zdjęć trzyma 60 klatek na sekundę, 95% klatek do 17,3 ms, bez klatek dłuższych niż 25 ms.
- Odkładania zlecenia z prawdziwym pendrive'em i kartą. Próby były na dyskach wirtualnych.
- Wolnych nośników i prawdziwych telefonów.

## Dla agenta od wyglądu

### Gdzie co jest

| Miejsce | Zawartość |
|---|---|
| `crates/kiosk/src/ekrany.rs` | całe rysowanie. Kolory to stałe na górze pliku, wspólne przyciski zaraz pod nimi |
| `start`, `wybor_formatu`, `lista_zdjec` | trzy ekrany |
| `kafelek`, `rysuj_ramke`, `znak` | zdjęcie z paskiem − i +, ramka kadru |
| `okno_pytania` | wszystkie pytania i podsumowanie |
| `crates/kiosk/src/aplikacja.rs` | stan i decyzje. Przy zmianie wyglądu zwykle nie trzeba go ruszać |
| `crates/rdzen/src/siatka.rs` | położenie zdjęć, przycisków i rogów. Z tych samych liczb korzysta dotyk |

### Co ma zostać

- **Ekran 1920x1080, tylko dotyk.** 37,6 piksela to ok. 1 cm. Przyciski mają 64 piksele, a − i + pod zdjęciem 52. Mniejszych nie robić, klienci to często osoby starsze.
- **Zasady gestów** z części 6 planu. Kiedy lista się przewija, dotyk zdjęcia nie rusza ramki.
- **Zdjęcia podobnej wielkości**, bez kwadratowego tła, pionowe wyższe od poziomych.
- **Ramka:** przerywana to propozycja (wysyłamy całe zdjęcie), ciągła to kadr klienta. Musi być widoczna na każdym zdjęciu.
- **Bez kończenia zlecenia po czasie bez dotyku.**
- Miejsce na przełącznik Trybu Łatwego, zawsze w tym samym punkcie. Tryb powstanie w etapie 8.

Logo i kolorów zakładu jeszcze nie znamy.

### Pułapki

- **Odstęp między zdjęciami, pasek pod nimi i rogi ramki** zmienia się stałymi `ODSTEP`, `PASEK` i `ROG` w `siatka.rs`, a nie w `ekrany.rs`. Inaczej dotyk rozminie się z rysunkiem. Rozmiar przycisków − i + (52 piksele w `znak`) musi się mieścić w pasku.
- **GPUI osobno zaokrągla położenie i rozmiar.** Wszystko na zdjęciu przechodzi przez `Prostokat::zaokraglij`, inaczej wracają jednopikselowe linie przy ramce.
- **Obraz potrzebuje podanego `aspect_ratio`** i `ObjectFit::Fill`, inaczej nie wypełnia swojego pola.
- **Przewijanie musi zostać płynne** na Intel HD 530. Po zmianach na liście zdjęć uruchomić pomiar.
- GPUI ma zablokowaną wersję 0.3.0. Nie aktualizować przy okazji.

### Jak sprawdzać

Zdjęcia próbne i uruchomienie w oknie opisuje [README.md](README.md). Dodatkowo:

```powershell
cargo run --release -p kiosk --example palec -- "stuknij 300 400" "zrzut target/ekran.png"
```

```powershell
cargo run --release -p kiosk -- --folder dane/zdjecia-probne --pomiar target/pomiar.txt
```

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\zbuduj.ps1
```

Pierwsze polecenie dotyka okna i robi zrzut (pozostałe gesty są w `palec.rs`), drugie mierzy płynność, trzecie uruchamia testy i składa folder `do-kiosku`.

## Zasady bezpieczeństwa

- Program nie wysyła zleceń i nie otwiera portu 1069, dopóki właściciel nie zacznie etapu 3.
- Na nośniku klienta nic nie zapisujemy.
- Komputera `MASZYNA` nie ruszamy, a kiosku nie zmieniamy bez zgody właściciela. Każdy próbny wydruk wymaga osobnej zgody. Pełne zasady są w `kiosk-pakiet.zip`, w pliku `CLAUDE.md`.
- Haseł, danych klientów i zdjęć klientów nie zapisujemy w repozytorium.
