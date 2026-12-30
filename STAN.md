# Stan prac na 30.12.2026

Jesteśmy w **etapie 2** z [PLAN.md](PLAN.md) (część 11). Podstawowa aplikacja działa i przeszła próbę na kiosku, a uwagi właściciela po tej próbie są wprowadzone. Istniejące ekrany mają nowy wygląd, który trzeba jeszcze obejrzeć na kiosku. Potem etap 3, wysyłanie zleceń.

Decyzje właściciela są w części 13 planu. Obowiązują też przy projektowaniu.

## Co działa

- Wykrywanie pendrive'ów, kart i dysków USB, lista zdjęć, podglądy JPG, PNG, TIFF, BMP i WebP.
- Formaty i ceny z plików CSV, do 3 formatów naraz. Nowy format albo papier wystarczy dopisać do CSV: lista i podgląd same go pokażą.
- Wybór formatu ma dwie zakładki. „Lista” (domyślna) to tabela: format, papiery bez ramki, papiery z białą ramką. „Podgląd rzeczywisty” pokazuje odbitki w prawdziwej wielkości, od najmniejszej, przesuwane palcem albo przyciskami „Mniejsze” i „Większe”. Dotknięcie odbitki pokazuje pod nią papiery.
- Lista zdjęć przewijana palcem, 7 wielkości, szczypanie, kolejność od najnowszych.
- Foldery jak w Eksploratorze Windows: kafelki folderów nad zdjęciami, ścieżka u góry i „Folder wyżej”. Folder pokazuje, ile ma zdjęć i ile z nich wybrano. Po powrocie lista stoi tam, gdzie była.
- Zaznaczanie, liczba sztuk, ramka kadru przesuwana palcem i zmieniana za rogi, cena na bieżąco.
- Pytanie o nowe zlecenie po włożeniu innego nośnika. Stare czeka 24 godziny.

**Nie ma jeszcze:** wysyłania do maszyny (przycisk „Dalej” kończy się podsumowaniem próbnym), ekranu szczegółów, przeglądu wybranych, HEIC, telefonów, Trybu Łatwego i panelu obsługi.

## Czego nie sprawdzono

- **Wielkości 1:1 z linijką na kiosku.** Skala jest wyliczona z wymiarów ekranu podanych przez właściciela (52,5 x 29,6 cm, czyli panel 23,8 cala). Odbitka 10x15 na ekranie ma mieć 10,0 x 15,2 cm. Ekran w Windows musi mieć 1920x1080, bez rozciągania obrazu.
- Nowego wyglądu, folderów i układu z równą wielkością zdjęć na samym kiosku. Na komputerze programisty, w 1920x1080, przewijanie 5000 zdjęć trzyma 60 klatek na sekundę na karcie NVIDIA i na zintegrowanej AMD, także z zaznaczonymi wszystkimi zdjęciami. Klatek dłuższych niż 25 ms nie ma, 95% trwa do 17,6 ms. Pomiar powtórzony po zwiększeniu odstępów, tylko na domyślnej karcie: 95% do 17,2 ms. Praca procesora na klatkę to zwykle 0,3 do 0,6 ms z dostępnych 16,7 ms. Pomiar nie obejmuje widoku folderów ani podglądu rzeczywistego.
- Czytelności nowego wyglądu z prawdziwymi klientami, zwłaszcza starszymi.
- Odkładania zlecenia z prawdziwym pendrive'em i kartą. Próby były na dyskach wirtualnych.
- Wolnych nośników i prawdziwych telefonów.

## Wygląd

Wszystkie istniejące ekrany mają nowy wygląd. Następne budować z tych samych części, żeby wyglądały jak jeden program.

### Gdzie co jest

| Miejsce | Zawartość |
|---|---|
| `crates/kiosk/src/motyw.rs` | kolory, wielkości napisów i odstępy. Test pilnuje kontrastu napisów |
| `crates/kiosk/src/czesci.rs` | wspólne części: `Przycisk`, zakładki, belki, podpowiedź, ostrzeżenie. Tu też naciśnięcia palcem |
| `crates/kiosk/src/ekrany.rs` | ekrany `start` i `lista_zdjec`, ścieżka folderów (`sciezka`), suwak i pytania (`okno_pytania`) |
| `crates/kiosk/src/formaty.rs` | wybór formatu: lista, podgląd rzeczywisty i przycisk papieru |
| `crates/kiosk/src/kafelki.rs` | zdjęcia na liście (ramka kadru, kapsuła − i +, podpis) i kafelki folderów (`Teczka`) |
| `crates/kiosk/src/ikony.rs`, `ikony/`, `obrazy/` | ikony i ilustracja startowa, rysunki SVG wbudowane w program |
| `crates/kiosk/src/aplikacja.rs` | stan i decyzje. Przy zmianie wyglądu zwykle nie trzeba go ruszać |
| `crates/rdzen/src/siatka.rs` | położenie zdjęć, przycisków i rogów. Z tych samych liczb korzysta dotyk |
| `crates/rdzen/src/foldery.rs` | co jest w otwartym folderze, ścieżka i położenie kafelków folderów |
| `crates/rdzen/src/tasma.rs` | położenie odbitek 1:1 i skala ekranu (`PIKSELE_NA_MM`) |
| `crates/rdzen/src/naciskanie.rs` | kiedy palec naciska przycisk, a kiedy z niego zjechał |

### Zasady

- **Jeden zielony przycisk na ekranie**, zawsze w prawym dolnym rogu: następny krok. Powrót jest w lewym dolnym. Czerwony tylko przy kasowaniu.
- **Na dole zawsze jest zdanie, co teraz zrobić.** Naciśnięcie nieczynnego „Dalej” je podświetla (`zwroc_uwage`), zamiast nic nie robić.
- **Kolor nigdy nie jest jedynym znakiem.** Wybrane ma też ptaszek, przycisk bez napisu ma podpis obok.
- **Zaznaczone zdjęcie leży z przyciskami na jasnoniebieskiej karcie** i ma ptaszek. To, które klient obrabia, leży na pełnej niebieskiej i ma uchwyty ramki.
- **Napisy od 20 pikseli**, zwykłe 24. Przyciski od 64 pikseli, − i + pod zdjęciem 56.
- **Ekran 1920x1080, tylko dotyk.** 36,4 piksela to 1 cm. Klienci to często osoby starsze.
- **Zasady gestów** z części 6 planu. Kiedy lista się przewija, dotyk zdjęcia nie rusza ramki.
- **Zdjęcia podobnej wielkości**, bez kwadratowego tła, pionowe wyższe od poziomych. Między nimi 28 pikseli (8 mm), żeby drżąca ręka trafiła w jedno.
- **Ramka:** przerywana to propozycja (wysyłamy całe zdjęcie), ciągła to kadr klienta. Musi być widoczna na każdym zdjęciu.
- **Bez kończenia zlecenia po czasie bez dotyku.**
- **Środek górnej belki jest wolny** (`MIEJSCE_TRYBU_LATWEGO`). Czeka na przełącznik Trybu Łatwego, zawsze w tym samym punkcie. Tryb powstanie w etapie 8.

Logo i kolorów zakładu jeszcze nie znamy. Kolory zmienia się w jednym miejscu, w `motyw.rs`.

### Pułapki

- **GPUI pokazuje naciśnięcie dopiero po oderwaniu palca**, więc na ekranie dotykowym `.active()` nic nie daje. Dlatego każdy element do naciskania dodaje `.child(miejsce(id, przewijany))` i pyta o `wcisniety(&id, cx)`. `Przycisk` i `zakladka` robią to same.
- **Okno nad ekranem** musi wywołać `zapomnij_miejsca()`, inaczej palec naciska przyciski pod spodem. Tak robi `okno_pytania`.
- **Odstęp między zdjęciami, pasek pod nimi, przyciski i rogi ramki** zmienia się stałymi `ODSTEP`, `PASEK`, `PRZYCISK` i `ROG` w `siatka.rs`, a nie w `kafelki.rs`. Inaczej dotyk rozminie się z rysunkiem.
- **Zdjęcia i foldery na liście są rysowane bezpośrednio** (`paint_quad`, `paint_image`), bez elementów GPUI. Dzięki temu klatka kosztuje mniej. Cieni na liście nie dodawać.
- **GPUI osobno zaokrągla położenie i rozmiar.** Wszystko na zdjęciu przechodzi przez `Prostokat::zaokraglij`, inaczej wracają jednopikselowe linie przy ramce.
- **Przewijanie musi zostać płynne** na Intel HD 530. Po zmianach na liście zdjęć uruchomić pomiar.
- **Lista zdjęć i podgląd rzeczywisty** mają własną obsługę gestów (`Gesty`), a cała reszta naciskanie przez `miejsce`. W podglądzie osie są zamienione, bo przesuwa się w poziomie.
- **Dwa wiersze CSV z tym samym formatem, papierem i ramką to błąd.** Program go zgłasza, bo klient zobaczyłby tylko jeden z nich.
- GPUI ma zablokowaną wersję 0.3.0. Nie aktualizować przy okazji.

### Jak sprawdzać

Zdjęcia próbne i uruchomienie w oknie opisuje [README.md](README.md). Dodatkowo:

```powershell
cargo run --release -p kiosk --example palec -- "stuknij 300 400" "zrzut target/ekran.png"
```

```powershell
cargo run --release -p kiosk -- --rozmiar 1920x1080 --folder dane/zdjecia-probne --pomiar target/pomiar.txt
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
