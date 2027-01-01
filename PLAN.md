# Plan aplikacji kiosku foto

Stan na 30.12.2026. Co już działa i co dalej: [STAN.md](STAN.md). Podstawa: `plan.txt` (nowsza wersja niż `plan-wlasciciela.txt` w paczce) oraz cała zawartość `kiosk-pakiet.zip`.

Oznaczenia: **[sprawdzone]** potwierdziłem w plikach, testach albo źródłach; **[propozycja]** mój pomysł; **[do próby]** trzeba zmierzyć na kiosku.

## 1. Decyzje w skrócie

| Temat | Decyzja |
|---|---|
| Język | **Rust** w całości, jeden projekt |
| Ekrany | **GPUI 0.3.0**, renderowanie przez DirectX 11 |
| Dotyk | GPUI na Windows go nie obsługuje, więc dopisaliśmy własną warstwę. Sprawdzona na kiosku 30.12.2026 |
| Wyjście awaryjne dla ekranów | **Slint**. Reszta programu nie zależy od wyboru biblioteki ekranów |
| Budowa | Dwa programy: `kiosk.exe` (ekrany) i `kiosk-serwer.exe` (rozmowa z `MASZYNA`) |
| Moduł C# z paczki | Zostaje jako wzorzec, narzędzie testowe i awaryjny serwer. Nie wchodzi do nowego programu |
| Lista formatów | Z plików `produkty-spc.csv` i `kanaly.csv`. **Pobranie jej z `MASZYNA` nie jest możliwe** |

## 2. Co z paczki kształtuje ten plan

1. **To `MASZYNA` pyta kiosk, a nie odwrotnie.** Co ok. 30 s łączy się z portem 1069 i pobiera gotowe zlecenia. Serwer musi działać zawsze, także gdy ekran klienta się zawiesi. Stąd dwa programy.
2. **Formatów nie da się pobrać z `MASZYNA`.** Protokół nie ma takiego pytania. Zapis z `plan.txt` zastępują pliki CSV z importem w panelu obsługi.
3. **Papieru jedwab jeszcze nie ma na serwerze.** Program buduje listę papierów z danych, więc jedwab pojawi się po dopisaniu go do CSV.
4. **Powtórzony numer zlecenia nie zostanie wydrukowany i nikt nie zobaczy błędu.** Dlatego poprawka zlecenia zawsze dostaje nowy numer, a licznik nigdy sam nie zaczyna od 1.
5. **„Odebrane” to nie „wydrukowane”.** Kiosk nie dostaje informacji o druku, więc klient widzi tylko „przekazane do realizacji”.
6. **Proporcje odbitki różnią się od nazwy.** 10x15 to 152 x 100 mm. Ramka kadru liczy się z milimetrów.
7. **Kiosk ma wolny dysk HDD, 7,7 GB pamięci i grafikę Intel HD 530.** Podglądy trzymam w pamięci, a nie na dysku.
8. **Windows na kiosku nie otworzy HEIC z iPhone'a.** Dekoder musi być w programie.
9. **Prawdziwe zlecenie miało 2005 zdjęć na jednym kanale.** Klikanie ich po kolei jest nierealne, więc dodaję „zaznacz wszystkie / ten dzień / ten folder” **[propozycja]**.

Na tym komputerze uruchomiłem testy z paczki: 41 z 41 przeszło. Próba trzech zleceń z udawaną `MASZYNA` skończyła się bez błędów **[sprawdzone]**. Ten sam sprawdzian posłuży do kontroli wersji w Ruście.

## 3. Technologia

### Dlaczego Rust, skoro moduł C# już działa

Paczka zaleca C#, bo rozmowa z `MASZYNA` jest gotowa i sprawdzona drukiem. Wybieram Rust z trzech powodów:

- **Obróbkę zdjęć i tak trzeba napisać od nowa.** Moduł C# nie zna HEIC, białych pasków ani formatów niestandardowych, a wątki prawie go nie przyspieszają.
- **Protokół jest mały i dobrze opisany.** Są nagrane bajty, druga implementacja wzorcowa i prawdziwy klient .NET Remoting do testów. Ryzyko przepisania jest niskie.
- **Jest droga awaryjna.** Zachowuję ten sam układ folderów i ten sam plik licznika. Gdyby serwer w Ruście zawiódł, obok ekranów w Ruście można uruchomić serwer oparty na module C#.

### GPUI: co sprawdziłem

| Ustalenie | Znaczenie |
|---|---|
| Od 9.12.2026 GPUI ma własne repozytorium i wydanie 0.3.0 na licencji Apache-2.0 | można używać bez opłat |
| Edytor Zed, zbudowany na GPUI, obsługuje Windows 10 od wersji 1903 | kiosk ma 19045, więc spełnia wymaganie |
| GPUI jest przed wersją 1.0 i zapowiada zmiany łamiące zgodność | blokuję dokładną wersję i aktualizuję świadomie |
| **Na Windows GPUI nie przekazuje dotyku.** Palec działa jak mysz: przesunięcie przeciąga zamiast przewijać | bez poprawki nie nadaje się na kiosk |
| Poprawka czeka jako otwarte zgłoszenie [gpui#1227](https://github.com/zed-industries/gpui/pull/1227) z 29.12.2026 | nie wiadomo, kiedy wejdzie |
| Rdzeń GPUI rozpoznaje już stuknięcie, przewijanie z rozpędem, przytrzymanie i przeciąganie zajęte przez element | gotowa podstawa do rozróżnienia „przewijam” i „kadruję” |
| Szczypania dwoma palcami rdzeń nie rozpoznaje | trzeba dopisać |

**Rozwiązanie (działa na kiosku):** własna warstwa dotyku w aplikacji, bez przerabiania GPUI. Przechwytuje systemowe komunikaty `WM_POINTER` okna i podaje je przez publiczną funkcję `Window::dispatch_event`, która w 0.3.0 przyjmuje zdarzenia dotyku i szczypania. Gdy poprawka wejdzie do GPUI, tę warstwę można usunąć.

**Próba na kiosku 30.12.2026 wypadła dobrze:** przewijanie jest płynne, a ramka słucha palca. Zostajemy przy GPUI, Slint to już tylko wyjście awaryjne.

**Plan B:** Slint. Jego warstwa okien odbiera dotyk na Windows, a od wersji 1.16 ma szczypanie i obrót. Licencja: GPLv3 albo bezpłatna z oznaczeniem autora. Ta druga wyklucza systemy wbudowane, więc przed użyciem na kiosku trzeba ją dokładnie przeczytać.

**Odrzucone:** Tauri i inne rozwiązania z przeglądarką w środku. Tysiące podglądów przechodziłyby przez dodatkową warstwę, a przy 7,7 GB pamięci to zbędny koszt.

### Biblioteki

| Zadanie | Biblioteka | Uwagi |
|---|---|---|
| JPG, odczyt i zapis | `turbojpeg` | odczyt od razu w skali 1/2, 1/4, 1/8; zapis zgodny z plikami SPC (jakość 90, 4:2:0) |
| Zmniejszanie | `fast_image_resize` | wykorzystuje SIMD |
| HEIC, HEIF, AVIF | `libheif` z `libde265` i `dav1d` | licencja LGPL, dlatego jako osobny plik `heif.dll` |
| PDF | `hayro` | cały w Ruście, więc bez następnego pliku DLL (wcześniej plan mówił o PDFium). Każda strona to osobne „zdjęcie” |
| JP2, JPEG XL | `hayro-jpeg2000`, `jxl-oxide` | |
| PNG, TIFF, BMP, WebP, GIF | `image` | |
| RAW z aparatów | podgląd JPG zapisany w pliku | bez pełnego wywoływania RAW |
| Kolory | `moxcms`, w razie braków w CMYK `lcms2` | Display P3 i Adobe RGB na sRGB |
| Telefony | `mtp-rs` | na Windows korzysta z systemowego WPD; ma miniatury i odczyt fragmentów. Autorzy sprawdzili Pixela 9 Pro XL, iPhone **[do próby]** |
| Stan zleceń | SQLite (`rusqlite`) | odporny na zanik prądu |
| Windows | `windows` | nośniki, DPAPI, dotyk, drukarka |

Na kiosk trafia zwykły folder z programem i plikami DLL. Niczego się tam nie instaluje.

## 4. Architektura

```
 KIOSK
 ┌─ kiosk.exe ───────────────────────────────┐      ┌─ kiosk-serwer.exe ───────────┐
 │ ekrany (GPUI, wątek główny, bez dysku)    │      │ port 1069, tylko dla MASZYNA │◄── MASZYNA
 │ nośniki: wykrywanie, lista, odczyt        │      │ archiwum i sprzątanie        │    co ok. 30 s
 │ podglądy: dekodowanie, pamięć podręczna   │      │ uruchamia i pilnuje kiosk.exe│
 │ zlecenie: kopie, przygotowanie JPG, zapis │      └──────────────┬───────────────┘
 └──────────────────┬────────────────────────┘                     │
                    ▼                                              ▼
         folder danych: Gotowe\o0100NNN, Archiwum, Kopie, stan.db, licznik.txt
```

Programy nie rozmawiają ze sobą przez sieć. Łączy je folder ze zleceniami i baza `stan.db`. Uszkodzone zdjęcie klienta może najwyżej zamknąć ekrany. Serwer uruchomi je ponownie, a wybór klienta wróci z bazy.

### Podział kodu

| Część | Zawartość | Zależy od Windows |
|---|---|---|
| `rdzen` | formaty, ceny, kadr, dobór formatu niestandardowego, model zlecenia | nie |
| `obraz` | dekodery, podglądy, plik do druku | częściowo |
| `nosniki` | wykrywanie, lista plików, kolejka odczytu, telefony | tak |
| `zlecenia` | baza, kopie zdjęć, licznik, `order.xml`, foldery | częściowo |
| `maszyna` | protokół portu 1069 | nie |
| `kiosk`, `kiosk-serwer` | dwa programy | tak |
| `narzedzia` | nośnik testowy, pomiary szybkości | nie |

Źródło zdjęć to jeden wspólny interfejs: „podaj listę”, „podaj miniaturę”, „podaj plik”. Dziś są dwa źródła: dysk i telefon. Przesyłanie przez Wi-Fi z etapu 2 będzie trzecim, bez zmian w ekranach.

### Dane na dysku

Folder: `C:\ProgramData\Fotokiosk`, z dostępem tylko dla konta kiosku i administratorów. **Nie na pulpicie**, powody są w raporcie z paczki. `konto.dat` trzeba tam przenieść.

| Element | Jak długo |
|---|---|
| kopie wybranych zdjęć (`Kopie`) | 24 h po wysłaniu, potem kasowane |
| `Archiwum` | 14 dni, jak w SPC |
| podglądy | tylko w pamięci, znikają po kliencie |
| odłożone zlecenia (`odlozone`): nazwy plików, sztuki i kadry, bez zdjęć | 24 h od odłożenia, potem kasowane |

## 5. Droga klienta

| Nr | Ekran | Co się dzieje |
|---|---|---|
| 1 | Start | „Podłącz telefon, pendrive lub kartę”. Przyciski: „Wybierz nośnik ręcznie”, „Popraw wysłane zlecenie” |
| 2 | Format i papier | Od 1 do 4 wyborów. Lista z cenami albo podgląd rzeczywisty. Przy formacie widać tylko dostępne papiery (18x24 dziś wyłącznie błysk). Lista plików czyta się już w tle |
| 3 | Zdjęcia | Zdjęcia podobnej wielkości, ułożone ciasno, na dole stały pasek: liczba sztuk, cena, „Dalej” |
| 4 | Szczegóły | Jedno zdjęcie na całym ekranie: kadr, obrót podziałką, odbicia, pełny kadr z białymi paskami i cięcie bez proporcji |
| 5 | Sprawdź zdjęcia | Tylko wybrane zdjęcia. Zakładki: wszystkie i każdy format osobno. Można poprawić, usunąć i cofnąć usunięcie |
| 6 | Podsumowanie | Cena, liczba sztuk, ostrzeżenia o małej rozdzielczości, „Wyślij” |
| 7 | Gotowe | Numer zlecenia, „Możesz odłączyć nośnik” |

- **Cofnięcie i przejście dalej** pokazują okno z pytaniem i krótkim podsumowaniem.
- **Tryb Łatwy** to przełącznik widoczny zawsze w tym samym miejscu. Zmienia rozmiar przycisków i napisów, ukrywa kadrowanie i szczegóły, pokazuje duży znacznik na całym zdjęciu. Wybór i wcześniejsze kadry zostają.
- **Kolejność i foldery:** wszystkie zdjęcia albo przeglądanie folderów. W obu widokach sortowanie wg daty, nazwy albo rozmiaru pliku i zakres dat od–do. Wg daty zdjęcia są w grupach miesięcznych. Dla Androida także wg grup: Aparat, WhatsApp, Messenger, Pobrane, Zrzuty ekranu i inne aplikacje, które mają w telefonie zdjęcia.
- **Przełącznik formatów** jest widoczny, gdy wybrano więcej niż jeden. Stuknięcie w zdjęcie dodaje aktywny format. Nad zdjęciem widać w chmurkach zamówienie w pozostałych formatach, np. „10x15 - 2”, najwyżej w dwóch liniach.
- **Zaznaczanie wielu zdjęć** to osobny, zielony tryb. Zaznaczonym zdjęciom razem zmienia się liczbę sztuk, wybór do druku, ułożenie ramki, pełny kadr, odbicie i format.
- **„Drukuj wszystkie”** wybiera naraz cały miesiąc albo otwarty folder, po pytaniu o zgodę i liczbę sztuk każdego zdjęcia.
- **Klient nie podaje danych osobowych.** W polu nazwiska program wpisuje „Kiosk” i numer zlecenia. Własny tekst w tym polu przeszedł w zleceniu 655.

### Lista formatów

Domyślna zakładka „Lista”: jeden wiersz na format, w nim papiery z ceną, osobno bez ramki i z białą ramką. Papiery stoją w stałych kolumnach. Bez prostokątów, bo niewiele mówiły, a formatów przybędzie. Dziś 8 formatów mieści się bez przewijania. Próba z 12 formatami i trzecim papierem nie wymagała zmian w programie.

### Podgląd rzeczywisty

Druga zakładka: odbitki 1:1 obok siebie, od najmniejszej, na wspólnej dolnej linii. Trzy najmniejsze widać od razu, a po schowaniu kolumny z zamówieniem cztery. Dalsze przesuwa się palcem albo przyciskami „Mniejsze” i „Większe”. Dotknięcie odbitki pokazuje pod nią papiery i ramkę.

Wymiary pochodzą z milimetrów w `kanaly.csv`. Skala to 36,4 piksela na cm, z ekranu 52,5 x 29,6 cm (panel 23,8 cala). Odbitka stoi pionowo, jeśli się mieści, a większa leży. **30x40 i 30x45 są wyższe niż miejsce na ekranie**, więc ich dolnej części nie widać i mówi o tym napis. Skalę trzeba sprawdzić linijką na kiosku. Jej regulacja w panelu obsługi dojdzie w etapie 8.

### Foldery

Otwarty folder pokazuje najpierw podfoldery, potem swoje zdjęcia, jak w Eksploratorze Windows. Kafelek folderu ma nazwę, zdjęcie z jego wnętrza, liczbę zdjęć i liczbę wybranych, razem z podfolderami. Foldery bez zdjęć są pominięte.

W głównym folderze i w widoku wszystkich zdjęć nazwa nośnika jest w kolumnie z zamówieniem, żeby nie zabierać miejsca zdjęciom. Po wejściu do folderu pod nagłówkiem stoi ścieżka: dotknięcie jej części przenosi do tego folderu, „Folder wyżej” cofa o jeden, a długa ścieżka zachowuje początek i trzy ostatnie miejsca. Wybór zdjęć nie zależy od otwartego folderu.

## 6. Przewijanie a kadrowanie

Zasada właściciela z 30.12.2026: **gdy lista się przewija, dotyk zdjęcia nigdy nie rusza ramki. Gdy lista stoi, ruch po aktywnym zdjęciu przesuwa ramkę.** Zdjęcie uaktywnia stuknięcie albo krótkie przytrzymanie, a nie przesunięcie.

Sam kierunek ruchu by nie wystarczył: w poziomym zdjęciu 4:3 z telefonu na 10x15 ramka przesuwa się tylko w pionie, tak samo jak lista.

| Sytuacja | Skutek |
|---|---|
| Lista się przewija albo jedzie rozpędem | dotyk zdjęcia tylko zatrzymuje lub kontynuuje przewijanie. Niczego nie zaznacza i nie rusza ramki |
| Lista stoi, ruch zaczęty na tle lub na nieaktywnym zdjęciu | przewija |
| Lista stoi, ruch zaczęty na aktywnym zdjęciu | przesuwa ramkę; za róg zmienia jej wielkość |
| Stuknięcie w niezaznaczone zdjęcie | zaznacza 1 sztukę, pokazuje ramkę, zdjęcie staje się aktywne |
| Stuknięcie w zaznaczone | uaktywnia je. Nigdy nie kasuje wyboru ani kadru |
| Stuknięcie w aktywne | chowa narzędzia i uchwyty ramki, zostaje liczba sztuk |
| Przytrzymanie ok. 0,35 s na zaznaczonym zdjęciu, potem ruch | uaktywnia je i od razu przesuwa ramkę |
| Przyciski − i + pod aktywnym zdjęciem | liczba sztuk, zero usuwa zaznaczenie. Stuknięcie w liczbę otwiera klawiaturę z cyframi |
| Strzałki (pełny ekran), „Obróć”, „Pełny kadr”, „Reset” | duże zdjęcie do dokładnej obróbki, ramka kadru z poziomu na pion albo odwrotnie (zdjęcie się nie obraca), całe zdjęcie z białymi paskami, zdjęcie bez żadnych zmian i z ramką na środku |
| Trzy kropki pod aktywnym zdjęciem | menu z „Duplikuj”: to samo zdjęcie jeszcze raz, z osobnym kadrem i liczbą sztuk |
| Pełny ekran: ruch po podziałce | obraca zdjęcie, do 45° w każdą stronę. Ramka zostaje w granicach zdjęcia, a w pełnym kadrze przybywa białego |
| Pełny ekran: „Przytnij dowolnie” (przy pełnym kadrze) | ramka bez proporcji papieru, zmieniana za boki i rogi |
| Pełny ekran: trzy kropki | odbicie w poziomie i w pionie |
| Pełny ekran: X | zamyka. Gdy coś się zmieniło, pyta: zapisać czy porzucić |
| „Drukuj wszystkie” przy nazwie miesiąca albo folderu | okno z pytaniem i liczbą sztuk |
| Tryb zaznaczania: stuknięcie | zaznacza albo odznacza zdjęcie. Wybór do druku i ramka się nie zmieniają |
| Tryb zaznaczania: przytrzymanie, potem stuknięcie w drugie | zaznacza wszystkie zdjęcia od pierwszego do drugiego. To samo robi „Od – do” |
| Szczypanie dwoma palcami | wielkość podglądów. To samo robią przyciski |

Aktywne jest zawsze **jedno** zdjęcie, wyraźnie oznaczone. Dzięki temu przy setkach zaznaczonych zdjęć nadal można przewijać palcem z każdego miejsca.

**Ramka** ma białą linię z ciemną obwódką, więc widać ją na każdym zdjęciu. Przerywana to sama propozycja (klient jej nie ruszył, wysyłamy całe zdjęcie), ciągła to kadr klienta, z mocniejszym przyciemnieniem reszty. Aktywne zdjęcie ma białe narożniki, za które zmienia się wielkość ramki. Palec łapie je w polu o ok. 16 pikseli większym niż rysunek i do 28 pikseli poza zdjęciem. W małych ramkach pole maleje, żeby zostało miejsce na przesuwanie, a przyciski pod zdjęciem mają pierwszeństwo.

**Układ zdjęć:** bez kwadratowego tła, każde zdjęcie w swoich proporcjach. Poziome i pionowe mają podobną powierzchnię, więc pionowe jest naprawdę wyższe: przy starcie poziome 4:3 ma ok. 580x435 pikseli, a pionowe ok. 435x580. Odstęp to 28 pikseli (8 mm), żeby osoby starsze nie trafiały w sąsiednie zdjęcie. Równych rzędów nie ma. Następne zdjęcie trafia w najwyższe wolne miejsce, także pod niższe zdjęcie stojące obok wyższego, a bok może się zmienić o −8% do +18%, żeby wypełnić szerokość. Zdjęcia z paskami i odstępami zajmują tak co najmniej 82% listy, czego pilnuje test.

Wyjątki od równej wielkości: panorama nie jest szersza od ekranu, a zdjęcie pionowe nie jest wyższe od widocznej listy. To drugie widać przy powiększeniu „2 w rzędzie”, gdzie pionowe są trochę mniejsze od poziomych.

Wielkość ma 7 stopni, od jednego zdjęcia na cały ekran do 7 poziomych obok siebie, na starcie 3 poziome albo 4 pionowe. Po zmianie wielkości na ekranie zostaje zdjęcie spod palców albo aktywne.

**Kadr** zapisuję jako ułamki zdjęcia obróconego zgodnie z EXIF, tak jak moduł C#. Obrót podziałką i odbicia są zapisane obok, jako kąt i dwa znaczniki. Każdy format tego samego zdjęcia ma własny kadr, obrót, odbicia, ułożenie ramki i liczbę sztuk. Oryginał na nośniku otwieram wyłącznie do odczytu.

## 7. Szybkość przy tysiącach zdjęć

O szybkości decyduje to, ile danych trzeba przeczytać z nośnika. Zdjęcie 30 MB z pendrive'a czytającego 30 MB/s to cała sekunda, bez względu na język. Dlatego:

| Poziom | Źródło | Ile czytać | Kiedy |
|---|---|---|---|
| 0 | nazwa, data, rozmiar | sam katalog | od razu |
| 1 | miniatura z EXIF | zwykle do 128 KB | dla widocznych natychmiast, potem dla reszty |
| 2 | większy podgląd zapisany przez aparat (MPF) | zwykle poniżej 1 MB | gdy przewijanie zwolni |
| 3 | JPG odczytany w skali 1/8 | cały plik | tylko widoczne zdjęcia bez poziomu 2 |
| 4 | obraz na cały ekran | cały plik | po otwarciu szczegółów, z sąsiednimi zdjęciami |

- **Wirtualizacja:** istnieją tylko widoczne kafelki i niewielki zapas. Liczba zdjęć na nośniku nie wpływa na płynność.
- **Proporcje zdjęć** do układu czytam w tle z początku każdego pliku. Lista poprawia się sama, ale nie wtedy, gdy palec trzyma zdjęcie, i nie przesuwa tego, co widać. Układ liczę od nowa tylko tam, gdzie coś się zmieniło. Całość dla 5000 zdjęć zajmuje 10–40 ms na komputerze programisty; na kiosku **[do próby]**.
- **Jedna kolejka odczytu na nośnik**, z priorytetem: otwarte zdjęcie, widoczne kafelki, kopie wybranych, zapas, reszta. Zadania dla kafelków, które zniknęły z ekranu, są anulowane.
- **Plik czytany raz:** jeśli podgląd wymagał całego pliku, a klient zaznaczy to zdjęcie, kopia powstaje z pamięci.
- **Pamięć:** skompresowane podglądy do 300 MB, rozpakowane do 250 MB, wspólny limit na dekodowanie dużych zdjęć. Podglądów nie zapisuję na HDD.
- **Wątek ekranu** nigdy nie czyta dysku ani nie dekoduje obrazu.
- **Przygotowanie do druku** zaczyna się kilka sekund po ostatniej zmianie zdjęcia. Przy „Wyślij” zostaje tylko to, czego jeszcze nie ma.

### Cele do zmierzenia na kiosku **[propozycja]**

| Pomiar | Cel |
|---|---|
| podłączenie nośnika do ekranu formatów | do 2 s |
| lista 5000 zdjęć z pendrive'a | do 3 s |
| pierwszy ekran miniatur | do 1 s |
| przewijanie | 60 klatek/s, 95% klatek poniżej 16,7 ms |
| reakcja na stuknięcie | do 50 ms |
| pamięć całego programu | do 1,5 GB |

Zestawy testowe: 5000 zdjęć po ok. 8 MB i 1000 zdjęć po ok. 30 MB, na zwykłym pendrivie USB 2.0 i na karcie SD.

## 8. Nośniki i telefony

- **Czytnik kart stale zajmuje 6 liter dysków**, także pusty. Nowy nośnik rozpoznaję po tym, że dysk stał się gotowy: zdarzenie Windows oraz sprawdzanie co sekundę.
- **Dysk zewnętrzny USB** Windows zgłasza jako stały, więc sprawdzam rodzaj połączenia. Dysk systemowy i dyski wewnętrzne są zawsze pomijane. Każdy dysk sprawdza osobny wątek, żeby uszkodzona karta nie wstrzymała pozostałych.
- **Okno autoodtwarzania Windows** wstrzymuje sam program, gdy jest na wierzchu. Nie zmieniam w tym celu ustawień systemu.
- **Pomijane pliki:** ukryte, puste, kosze, pliki `._*` z komputerów Mac, filmy. Z pary RAW i JPG widać tylko JPG.
- **Android:** najpierw znane foldery (Aparat, WhatsApp, Messenger, Pobrane), reszta dopiero w widoku folderów. Przeglądanie całej pamięci telefonu może trwać minuty.
- **iPhone:** tylko folder DCIM. Potrzebna jest instrukcja z obrazkami: odblokuj telefon i stuknij „Zaufaj”.
- **Sterownik telefonu potrafi zawiesić się na minuty** (ostrzegają o tym autorzy `mtp-rs`). Każda operacja ma limit czasu i zrozumiały komunikat.

## 9. Zlecenie

### Kopie w tle

Odpowiedź na punkt „do przeanalizowania” z `plan.txt`: **tak, kopiować w tle tylko wybrane zdjęcia, w oryginale.** Jedna funkcja rozwiązuje trzy sprawy: odłączony nośnik, poprawkę bez nośnika i przygotowanie druku. Zlecenie z 2005 zdjęciami po 10 MB to ok. 20 GB, a wolne jest ok. 300 GB.

Działa od 1.01.2027. Stan zapisuje się po każdej zmianie, poza wątkiem ekranu. „Możesz odłączyć nośnik” pojawia się dopiero, gdy kopie wszystkich zamówionych zdjęć są pełne i naprawdę na dysku. Jak kopiować, żeby klient tego nie odczuł, rozstrzygnęły pomiary na sztucznie spowolnionych nośnikach: wyniki są w [STAN.md](STAN.md).

### Odłączony nośnik

1. Ekran: „Podłącz ponownie nośnik. Zapisane zdjęcia: 34 z 40”.
2. Ten sam nośnik rozpoznaję po numerze seryjnym, a zdjęcia po ścieżce, rozmiarze i dacie. Wybór i kadry wracają, brakujące kopie się uzupełniają.
3. Bez nośnika klient może kontynuować z zapisanymi zdjęciami.

Po awarii albo powrocie klienta **nośnik jest kluczem**: niedokończony wybór pokazuję tylko po podłączeniu tego samego nośnika. Kolejna osoba niczego nie zobaczy. Po braku prądu działa to tak samo jak przy odłożonym zleceniu: program pyta, czy do niego wrócić.

### Inny nośnik w trakcie zlecenia

Decyzja z 30.12.2026, działa od etapu 2:

1. Włożenie innego nośnika wywołuje pytanie „Zacząć nowe zlecenie?”. „Zostaję przy obecnym” niczego nie zmienia.
2. „Nowe zlecenie” odkłada obecne na 24 godziny. Gdy zapis się nie uda, program ostrzega, zanim cokolwiek skasuje.
3. Ten sam nośnik podłączony w ciągu 24 godzin wywołuje pytanie „Wrócić do odłożonego zlecenia?”. Wracają formaty, sztuki i kadry. O zdjęciach, których już nie ma na nośniku, program informuje.
4. „Zacznij od nowa” zostawia odłożone zlecenie do końca jego 24 godzin, chyba że zastąpi je nowsze z tego samego nośnika. „Zakończ” po powrocie do zlecenia kasuje je od razu.

### Plik do druku

Kolejność jak w sprawdzonym module: obrót EXIF, kadr, zmniejszenie do 320 dpi, przeliczenie na sRGB, JPG o jakości 90 bez EXIF i profilu. Nowe:

- **Odbicia i obrót podziałką:** po obrocie EXIF, a przed zmniejszeniem. Zdjęcie jest próbkowane raz, od razu do rozmiaru odbitki.
- **Pełny kadr:** białe płótno w dokładnym rozmiarze odbitki, całe zdjęcie na środku. Po obrocie albo cięciu bez proporcji tak samo leży na nim to, co zostało.
- **Format niestandardowy:** najtańszy papier wybranego rodzaju, na którym mieści się podany rozmiar, także po obrocie. 5x7 cm trafia na 9x13. Zdjęcie leży na białym płótnie z cienką linią cięcia **[propozycja]**. Rozmiar można podać raz albo osobno dla każdego zdjęcia, na klawiaturze numerycznej w programie.
- **Dokładność centymetrów wymaga próbnego wydruku.** Nie wiadomo, ile maszyna przycina na krawędziach.

### Wysłanie

1. Wszystkie JPG powstają w folderze roboczym. Jedno złe zdjęcie zatrzymuje wysłanie i jest pokazane klientowi, a numer nie przepada.
2. Numer jest zapisany na dysku przed użyciem. Program pomija numery z ostatnich 3 dni.
3. Folder `Gotowe\o0100NNN`, zdjęcia, a na końcu zmiana nazwy `order.tmp` na `order.xml`.
4. `kiosk-serwer` podaje zlecenie przy następnym pytaniu `MASZYNA`. Gdy ona nie odpowiada, zlecenie czeka, a klient może normalnie skończyć.

### Poprawka do 24 godzin

**Numery zleceń zostają bez zmian: 001–999, potem od 001** (decyzja z 30.12.2026). Przy 5–15 zleceniach dziennie pełny obrót trwa co najmniej dwa miesiące.

**Wysłane zlecenie otwiera do poprawki tylko obsługa, PIN-em** (decyzja z 30.12.2026). Dzięki temu nikt nie obejrzy cudzych zdjęć, chociaż numery idą po kolei. PIN jest ten sam co do panelu.

- Program wczytuje zdjęcia, kadry i liczby sztuk z kopii na dysku.
- Poprawione zlecenie dostaje **nowy numer**, a w polu nazwiska wpis w rodzaju „Kiosk 657 ZAMIAST 655”, żeby laborant wiedział, co usunąć. Czy widzi to pole na liście, trzeba sprawdzić.
- Jeśli `MASZYNA` jeszcze nie zobaczyła starego zlecenia, program sam je wycofa.

## 10. Panel obsługi i bezpieczeństwo

**Panel** otwiera przytrzymanie rogu ekranu i PIN ustawiony przez właściciela. Zawiera:

- ostatni kontakt z `MASZYNA`, z ostrzeżeniem po 2 minutach ciszy,
- kolejkę, ostatnie zlecenia i pominięte z powodem,
- import CSV z listą zmian; nowe pozycje są ukryte do zatwierdzenia,
- własne nazwy, ceny, kolejność i ukrywanie formatów, w osobnym pliku,
- regulację skali podglądu rzeczywistego, stan licznika, wolne miejsce.

**Bezpieczeństwo:**

- Port 1069 odpowiada tylko adresowi `MASZYNA` i wydaje tylko pliki zleceń. Pytań o kasowanie i aktualizację program nie obsługuje.
- `konto.dat` zostaje w dotychczasowym formacie, zaszyfrowany przez Windows. Hasło nie trafia do dziennika ani do repozytorium.
- Po kliencie znikają podglądy i niewysłane dane.
- Repozytorium na GitHubie powinno być prywatne, bo zawiera paczkę z opisem instalacji w zakładzie.

**Tryb kiosku:** pełny ekran zawsze na wierzchu. Start razem z Windows zamiast SPC oraz wyłączenie gestów od krawędzi ekranu to zmiany w systemie, więc dopiero na etapie wdrożenia i za zgodą.

## 11. Etapy

Kolejność według decyzji z 30.12.2026: najpierw podstawowa aplikacja z przewijaniem zdjęć i backendem, bez wysyłania do maszyny. Od 1.01.2027 etap 7 jest przed etapem 6.

| Etap | Zakres | Gotowe, gdy |
|---|---|---|
| **1. Podstawowa aplikacja** (zrobione 30.12.2026) | Nośniki, lista i podglądy zdjęć, formaty i ceny z CSV, siatka z dotykiem, zaznaczanie, sztuki, ramka kadru. **Bez portu 1069 i bez zleceń** | Przewijanie 5000 zdjęć jest płynne, ramka zachowuje się jak w części 6 |
| **2. Próba na kiosku i wygląd** (w toku) | Zrobione: dotyk i płynność na kiosku, poprawki po próbie, nowoczesny wygląd istniejących ekranów, wspólny dla wszystkich następnych (zasady w [STAN.md](STAN.md)), lista formatów, podgląd rzeczywisty, foldery ze ścieżką. Płynność i wielkość 1:1 potwierdzone 31.12.2026. Zostało: obejrzenie wyglądu na kiosku, szybkość z wolnym nośnikiem, odczyt z prawdziwego iPhone'a | Cele z części 7 zmierzone |
| **3. Wysyłanie** (napisane 30.12.2026, bez prawdziwej maszyny) | Protokół, `order.xml`, licznik, `konto.dat`, JPG, `kiosk-serwer` | Bajty zgodne z wszystkimi wzorcami, `UdawanaMaszyna` bez uwag także dla 2005 zdjęć, `order.xml` identyczny ze zleceniami 653 i 654 |
| **4. Pełna droga klienta** (zrobione 1.01.2027) | Ekran „Sprawdź zdjęcia”. Podsumowanie i wysłanie powstały już w etapie 3 | Od pendrive'a do zlecenia odebranego przez udawaną `MASZYNA` |
| **5. Szczegóły zdjęcia** (w toku) | Zrobione: cały ekran z kadrowaniem, obracanie ramki, pełny kadr z białymi paskami, obrót podziałką, odbicia i cięcie bez proporcji (1.01.2027). Zostało: ostrzeżenie o małej rozdzielczości | Kilka osób spoza zakładu kadruje bez pomocy |
| **6. Odporność** (w toku) | Zrobione 1.01.2027: kopie w tle, zapis po każdej zmianie, odłączenie nośnika, powrót po braku prądu. Zostało: poprawka wysłanego zlecenia do 24 h. Potwierdzenie na EPSON odłożone | Wyjęcie nośnika i wyłączenie prądu w dowolnej chwili nie gubi wyboru ani numeru |
| **7. Telefony i formaty** (napisane 1.01.2027, przed etapem 6) | Zrobione: odczyt telefonów i aparatów przez kabel, wszystkie formaty plików, podział zdjęć z Androida na grupy. Zostało: próba z iPhone'em i grupy na kilku prawdziwych telefonach | Prawdziwe pliki z kilku telefonów mają właściwe kolory i obrót |
| **8. Reszta ekranów** | Tryb Łatwy, format niestandardowy, panel obsługi z regulacją skali 1:1 | Wszystkie punkty `plan.txt` spełnione |
| **9. Wdrożenie** | Próba bez druku, jedna odbitka, przejście na stałe według dokumentu 10 z paczki | Każdy druk za osobną zgodą. SPC zostaje zainstalowany jako droga powrotu |

**Próbne wydruki do zaplanowania** (każdy za zgodą): kanał 080 z nowego programu, podziałka do zmierzenia przycięcia krawędzi, zdjęcie z iPhone'a, zlecenie z kilkuset zdjęciami.

**Potem, jako etap 2 z `plan.txt`:** rabaty ilościowe, klatki z filmów, przesyłanie przez Wi-Fi i panel na komputerze firmowym. Już teraz przygotowuję na to trzy miejsca: progi cenowe w modelu, wspólny interfejs źródeł zdjęć i serwer działający niezależnie od ekranów.

**Na komputerze programisty (Windows 11)** są Rust, CMake, NASM, Visual Studio Build Tools 2019 i Windows SDK z kompilatorem `fxc`. Bibliotekę do HEIC i AVIF buduje osobny skrypt, `crates/obraz/heif/zbuduj-heif.ps1`, a gotowa jest w repozytorium. Program powstaje na Windows 11, ale działa docelowo na kiosku z Windows 10.

## 12. Ryzyka

| Ryzyko | Co robię |
|---|---|
| Dotyk w GPUI na Windows | sprawdzony na kiosku 30.12.2026, działa. Ekrany nadal oddzielone od reszty |
| Zmiany w GPUI przed wersją 1.0 | zablokowana wersja, aktualizacja tylko w zaplanowanym momencie |
| Telefony: wolne, zawieszają się, różne foldery | próba w etapie 2, limity czasu, jasne instrukcje na ekranie |
| Wolny nośnik klienta | miniatury z EXIF i MPF, kopiowanie tylko wybranych |
| Długa praca z odpowiedzią „kiosk zajęty” | najdłuższa próba trwała kilka minut. Obserwacja w pierwszych dniach, ostrzeżenie w panelu |
| Wyłączenie SPC zatrzymuje aktualizację katalogu i `TirageId` | nowe formaty i jedwab dodać i sprawdzić **przed** odejściem od SPC |
| Stan systemu na kiosku | pełne skanowanie komputera przed wdrożeniem, szczegóły w raporcie z paczki |

## 13. Decyzje właściciela

| Temat | Ustalenie z 30.12.2026 |
|---|---|
| Klient zaznaczył zdjęcie i nie ruszył ramki | Wysyłamy **całe** zdjęcie, laborant kadruje jak dziś |
| Numery zleceń | Bez zmian: 001–999, potem od 001 |
| Potwierdzenie na drukarce EPSON | Tak, w późniejszym etapie. Na razie pominięte (1.01.2027) |
| Kopiowanie wybranych zdjęć | W tle, od razu po wybraniu. Najważniejsza jest szybkość: klient nie może odczuć kopiowania, także przy wielu zdjęciach naraz i podczas ładowania listy (1.01.2027) |
| Kopie zdjęć na dysku kiosku | Bez szyfrowania, zostają takie, jakie są na nośniku (1.01.2027) |
| Odbitki z białą ramką (kanały 209–216) | Tak, oferujemy |
| Ceny 1,99 dla 15x21 z ramką | Na razie bez zmian, ustalimy później |
| Kończenie zlecenia po czasie bez dotyku | **Nie dodajemy.** Zlecenie kończy tylko człowiek |
| Poprawianie wysłanego zlecenia | PIN obsługi |
| Wielkość podglądów na starcie | 3 poziome w rzędzie, klient może zmienić (od 1 do 7) |
| Układ zdjęć | Bez kwadratowego tła. Wszystkie zdjęcia podobnej wielkości, pionowe naprawdę wyższe od poziomych, nawet kosztem równych rzędów |
| Odstęp między zdjęciami | Większy, bo osoby starsze mogą mieć problem |
| Wybór formatu | Przejrzysta lista bez prostokątów. Druga zakładka: podgląd rzeczywisty 1:1, z wyborem papieru |
| Foldery | Jak w Eksploratorze Windows albo na Macu. Ścieżka pod nagłówkiem, ale tylko wewnątrz folderu. W głównym folderze i we „Wszystkich” nazwa nośnika jest w kolumnie z zamówieniem. Pasek ładowania zostaje pod nagłówkiem (1.01.2027) |
| Narzędzia pod zdjęciem | Tylko pod aktywnym: pełny ekran, obrót ramki, liczba sztuk na środku, pełny kadr, reset. Mogą przykrywać sąsiednie zdjęcia. Po odkliknięciu zostaje sama duża liczba, też na środku. „Obróć” dotyczy ramki, a nie zdjęcia (31.12.2026). Pełny ekran to same strzałki bez podpisu, a trzy kropki są pionowe (1.01.2027) |
| Obróbka na pełnym ekranie | Obrót podziałką jak w iPhonie: bez pełnego kadru nie wychodzi poza zdjęcie, z pełnym kadrem powiększa białe pole. Cięcie bez proporcji tylko przy pełnym kadrze. Odbicia w menu pod trzema kropkami. X pyta o niezapisane zmiany. Wszystko osobno dla każdego formatu i nigdy na nośniku klienta. Bez powiększania zdjęcia, nie jest potrzebne (1.01.2027) |
| „Drukuj wszystkie” | Przy każdym miesiącu, a w folderach po wejściu do folderu, tylko zdjęcia z niego samego. Pyta o liczbę sztuk, domyślnie 1. Zdjęcia wybrane wcześniej też dostają tę liczbę, a ich kadry zostają (1.01.2027) |
| Liczba formatów w zleceniu | Najwyżej 4 (31.12.2026, wcześniej 3) |
| Inne formaty tego samego zdjęcia | Chmurki nad zdjęciem, np. „9x13 - 1”, najwyżej w dwóch liniach, dalej „+1”. Skrót „ramka” zamiast „biała ramka”, a przy braku miejsca „13x18BR”. Podczas kadrowania półprzezroczyste (31.12.2026) |
| Kolejność i filtr | „Sortuj”: wg nazwy, daty albo rozmiaru pliku w MB. „Filtruj”: zakres dat, także w folderach. Wg daty są grupy miesięczne (31.12.2026). Włączony filtr wyróżnia przycisk, a w kalendarzu można od razu przejść do innego roku (1.01.2027) |
| Pliki, które czyta program | Wszystkie graficzne: JPG, PNG, GIF (jedna klatka), BMP, TIFF, WebP, HEIC, HEIF, AVIF, JP2, PDF i RAW (1.01.2027) |
| Grupy zdjęć z Androida | Przycisk z samą ikoną obok „Filtruj”, po wybraniu z ikoną grupy. Na początek „Wszystko” (1.01.2027) |
| Suwak listy | Tylko przeciąganie uchwytu. Dotknięcie obok niczego nie przewija (1.01.2027) |
| Duplikat zdjęcia | Ten sam format, 1 sztuka, ramka na środku, obok oryginału (31.12.2026) |
| Zaznaczanie wielu zdjęć | Osobny, wyraźnie pokazany tryb, z zakresem „od – do” i przyciskiem „Zaznacz wszystkie wybrane”. Zmiany dotyczą formatu wybranego w oknie albo wszystkich (31.12.2026) |
| Sprawdzanie przed wysłaniem | Osobny ekran z podziałem na formaty i z zakładką „Wszystkie”. W podsumowaniu zostaje sam rachunek, bez miniatur (1.01.2027) |
| Klawiatura ekranowa | Własna, w dwóch układach: same cyfry i QWERTY |
| Cienie | Nagłówek, stopka, kolumna i lekki pod każdym zdjęciem, jeśli nie spowalnia przewijania |
| Inny nośnik w trakcie zlecenia | Pytanie „Zacząć nowe zlecenie?”, a stare czeka 24 godziny |
| Wygląd | Nowoczesny, prosty i czytelny dla osób starszych. Kolejne ekrany budujemy z tych samych części |

## 14. Źródła

- Paczka `kiosk-pakiet.zip`: dokumenty 01–10, raport, kod modułu, wzorce.
- GPUI: [repozytorium](https://github.com/zed-industries/gpui), [wersja 0.3.0](https://docs.rs/gpui/0.3.0/gpui/), [strona o Windows](https://gpui.rs/docs/platforms/windows/), [poprawka dotyku](https://github.com/zed-industries/gpui/pull/1227), [wymagania Zed](https://zed.dev/docs/installation).
- Slint: [wydanie 1.16](https://slint.dev/blog/slint-1.16-released), [licencja bezpłatna](https://github.com/slint-ui/slint/blob/master/LICENSES/LicenseRef-Slint-Royalty-free-2.0.md).
- [mtp-rs](https://docs.rs/crate/mtp-rs/latest), [libheif](https://github.com/strukturag/libheif), [hayro](https://github.com/LaurenzV/hayro).
