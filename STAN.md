# Stan prac na 1.01.2027

**Etap 4** z [PLAN.md](PLAN.md) (część 11) jest zrobiony: klient przechodzi całą drogę, od nośnika przez sprawdzenie zdjęć do zlecenia odebranego przez udawaną maszynę. Z prawdziwą maszyną program jeszcze nie rozmawiał i niczego nie wydrukował. Z etapu 2 zostały rzeczy do sprawdzenia na kiosku, są na liście niżej. Z etapu 5 jest już cała obróbka na pełnym ekranie: kadr, obrót zdjęcia, odbicia i cięcie bez proporcji. Zostało ostrzeżenie o małej rozdzielczości. Powiększania na pełnym ekranie nie będzie, tak zdecydował właściciel. **Etap 7** jest napisany przed etapem 6: program czyta wszystkie formaty zdjęć i dzieli zdjęcia z Androida na grupy. Zostały w nim próby na prawdziwych telefonach, zwłaszcza na iPhonie. **Etap 6** jest w toku: wyjęty nośnik i brak prądu nie gubią już zamówienia. Została poprawka wysłanego zlecenia do 24 godzin, PIN-em obsługi. Potwierdzenie na drukarce EPSON właściciel na razie pominął.

Decyzje właściciela są w części 13 planu. Obowiązują też przy projektowaniu.

## Co działa

- Wykrywanie pendrive'ów, kart, dysków USB i telefonów, lista zdjęć i podglądy.
- **Formaty plików:** JPG, PNG, GIF, BMP, TIFF, WebP, HEIC, HEIF, AVIF, JP2, JPEG XL, PDF i RAW. Z animacji bierzemy pierwszą klatkę. Każda strona PDF to osobne zdjęcie, najwyżej 100 z jednego pliku, a gdy jest ich więcej, mówi o tym komunikat. Z RAW bierzemy JPG, który aparat zapisał w środku. Gdy obok leży zdjęcie o tej samej nazwie, RAW nie widać.
- Telefon albo aparat podłączony kablem działa jak każdy inny nośnik: foldery, filtr, wysyłanie i odkładanie zlecenia. Lista zaczyna się od zdjęć z aparatu. Gdy telefon jest zablokowany albo tylko się ładuje, ekran startowy mówi, co zrobić, a po odblokowaniu zdjęcia otwierają się same.
- Formaty i ceny z plików CSV, do 4 formatów naraz. Nowy format albo papier wystarczy dopisać do CSV: lista i podgląd same go pokażą.
- Wybór formatu ma dwie zakładki. „Lista” (domyślna) to tabela: format, papiery bez ramki, papiery z białą ramką. „Podgląd rzeczywisty” pokazuje odbitki w prawdziwej wielkości, od najmniejszej, przesuwane palcem albo przyciskami „Mniejsze” i „Większe”. Dotknięcie odbitki pokazuje pod nią papiery.
- Lista zdjęć przewijana palcem, 7 wielkości, szczypanie.
- Zakładka „Wszystkie”: zdjęcia z całego nośnika. „Sortuj” układa je wg daty, nazwy albo rozmiaru pliku w MB, w obie strony. Wg daty są pogrupowane miesiącami, z nagłówkiem „Lipiec 2026” i przyciskiem „Drukuj wszystkie”. Data to data pliku, nie data zrobienia zdjęcia z EXIF.
- „Filtruj” otwiera kalendarz z zakresem dat. Obok niego są lata, z których są zdjęcia: dotknięcie roku od razu do niego przenosi, a „Cały rok” wybiera go w całości. Filtr działa we „Wszystkich” i w folderach, gdzie zmienia też liczby zdjęć na kafelkach. Gdy jest włączony, przycisk jest niebieski.
- **Grupy zdjęć z telefonu:** przycisk z samą ikoną obok „Filtruj”. Otwiera okno „Skąd pokazać zdjęcia?”: Wszystko (na początek), Aparat, WhatsApp, Messenger, Pobrane, Zrzuty ekranu, Facebook, Instagram, Snapchat, Telegram, Signal, Viber, Bluetooth i Pozostałe, każda z liczbą zdjęć. Widać tylko grupy, które są w telefonie. Po wybraniu przycisk jest niebieski i ma ikonę grupy. Działa razem z datami i w folderach. Przycisk jest tylko przy telefonie i tylko wtedy, gdy są co najmniej dwie grupy.
- Foldery jak w Eksploratorze Windows: kafelki folderów nad zdjęciami. Po wejściu do folderu pod nagłówkiem jest ścieżka: dotknięcie jej części przenosi do tego folderu, a „Folder wyżej” cofa o jeden. W głównym folderze i we „Wszystkich” ścieżki nie ma, a nazwa nośnika stoi w kolumnie z zamówieniem. Folder pokazuje, ile ma zdjęć i ile z nich wybrano. Po powrocie lista stoi tam, gdzie była.
- **„Drukuj wszystkie”** jest przy każdym miesiącu we „Wszystkich”, a w folderach jeden raz, przy nazwie otwartego folderu. Pyta o zgodę i liczbę sztuk (na początek 1), podaje liczbę zdjęć, papier i cenę. Każde zdjęcie dostaje wpisaną liczbę, także wybrane wcześniej, a ustawione kadry zostają. Bierze tylko zdjęcia, które widać: bez podfolderów i bez tych, które ukrył filtr. Folder z samymi podfolderami przycisku nie ma. Przy układzie wg nazwy albo rozmiaru we „Wszystkich” też go nie ma, bo nie ma grup.
- Wybieranie zdjęć, ramka kadru przesuwana palcem i zmieniana za rogi, cena na bieżąco.
- „Zaznacz” włącza tryb zaznaczania: zielony pasek i obwódka, a dotknięcie zdjęcia tylko je zaznacza. Przytrzymanie zdjęcia albo „Od – do” zaznacza zakres: od pierwszego do następnego dotkniętego. „Zaznacz wszystkie wybrane” bierze wszystkie zdjęcia wybrane do druku, także z innych folderów i spoza filtra.
- „Edytuj” zmienia zaznaczone zdjęcia razem, na papierze wybranym w oknie albo na wszystkich: liczba sztuk, wybór do druku i usunięcie, obrót ramki, pełny kadr, odbicie w poziomie i w pionie. „Inny format” dodaje następny papier albo zamienia obecny. „Anuluj zmiany” cofa wszystko od otwarcia okna.
- Pod aktywnym zdjęciem jest panel: strzałki otwierające pełny ekran, „Obróć”, pośrodku −, liczba sztuk i +, a dalej „Pełny kadr”, „Reset” i trzy pionowe kropki z menu. W menu jest na razie „Duplikuj”: to samo zdjęcie drugi raz na liście, z własnym kadrem i liczbą sztuk. Kopia, której klient nie chce na żadnym papierze, znika. Dotknięcie liczby otwiera klawiaturę z cyframi. Drugie dotknięcie zdjęcia chowa panel i zostaje sama duża liczba sztuk, pośrodku niebieskiego paska.
- Przy kilku formatach nad zdjęciem są chmurki „10x15 - 2” z zamówieniem w pozostałych, najwyżej w dwóch liniach. Gdy się nie mieszczą, skracają się do „13x18BR - 1” (błysk, ramka), a reszta to „+1” albo „+2”. Na zdjęciu, które klient kadruje, są półprzezroczyste.
- „Obróć” przestawia ramkę kadru z poziomu na pion albo odwrotnie, a zdjęcie zostaje, jak było. W pełnym kadrze tak samo obraca się biała kartka. Drugie dotknięcie przywraca poprzednią ramkę.
- **Pełny ekran** to dokładniejsza obróbka jednego zdjęcia:
  - podziałka pod zdjęciem obraca je o najwyżej 45° w każdą stronę. Ramka nie wychodzi wtedy poza zdjęcie, a w pełnym kadrze widać całe obrócone zdjęcie i białego jest więcej,
  - „Obróć ramkę” działa tak samo jak na liście (w pełnym kadrze nazywa się „Obróć odbitkę”),
  - przy włączonym „Pełnym kadrze” dochodzi „Przytnij dowolnie”: ramka bez proporcji papieru, zmieniana za boki i rogi. Wycięty kawałek trafia na odbitkę cały, z białymi paskami,
  - trzy kropki: „Odbij w poziomie” i „Odbij w pionie”,
  - „Gotowe” zapisuje. X w rogu też zamyka, a gdy coś się zmieniło, pyta, czy zapisać, czy porzucić.
- Kadr, obrót, odbicia, ułożenie ramki i pełny kadr są osobne dla każdego formatu. Wszystko dzieje się w pamięci programu i w pliku do druku, nośnik klienta się nie zmienia. „Reset” przywraca zdjęcie takie, jakie było: bez obrotu i odbić, z ramką na środku.
- Pytanie o nowe zlecenie po włożeniu innego nośnika. Stare czeka 24 godziny. Nośnik włożony w trakcie wysyłania czeka, aż klient naciśnie „Zakończ”.
- „Dalej” na liście otwiera ekran **„Sprawdź zdjęcia”**: samo zamówienie, z całego nośnika, bez względu na otwarty folder i filtr. Działają na nim te same narzędzia co na liście. U góry są zakładki z liczbą zdjęć: „Wszystkie” i każdy papier osobno. We „Wszystkich” zdjęcia stoją papier pod papierem, a to samo zdjęcie na dwóch papierach jest tam dwa razy, za każdym razem z kadrem dla swojego papieru. Przy jednym papierze zakładek nie ma.
- Zdjęcie usunięte przy sprawdzaniu znika, a na dole pojawia się „Cofnij usunięcie”. Przywraca po kolei wszystkie usunięte, od ostatniego, z tym samym kadrem i liczbą sztuk. „Wróć do zdjęć” otwiera listę w tym samym miejscu i z tym samym papierem. Wtedy usuniętych nie można już przywrócić.
- Wysyłanie: podsumowanie (sam rachunek, bez miniatur), pasek postępu z przyciskiem „Przerwij”, duży numer zlecenia na koniec. Gdy zdjęcie jest uszkodzone, program podaje jego nazwę i pozwala usunąć je z zamówienia. Zlecenie przerwane albo zatrzymane przez uszkodzone zdjęcie nie zużywa numeru.
- **Kopie wybranych zdjęć** powstają w tle od razu po wybraniu. Gdy wszystkie są gotowe, klient może wyjąć nośnik i dokończyć zlecenie bez niego. Gdy kilku brakuje, program mówi, ile zdjęć jest zapisanych, i prosi o nośnik albo pozwala usunąć brakujące. Po podłączeniu nośnika sam wraca do podsumowania. Kopie znikają z dysku po „Zakończ”, a przy odłożonym zleceniu po 24 godzinach.
- **Brak prądu:** zamówienie zapisuje się po każdej zmianie. Po włączeniu kiosku i podłączeniu tego samego nośnika program pyta, czy wrócić do zlecenia. Wysłane zlecenie już nie wraca.
- `kiosk-serwer.exe` wydaje zlecenia maszynie i odkłada je do archiwum po potwierdzeniu odbioru.

**Nie ma jeszcze:** poprawki wysłanego zlecenia, ostrzeżenia o małej rozdzielczości, Trybu Łatwego i panelu obsługi.

## Wysyłanie zleceń

Polecenia i próba z udawaną maszyną są w [README.md](README.md).

### Co sprawdzono 30.12.2026

- `order.xml` wychodzi identyczny ze zleceniami 653 i 654, a odpowiedzi na porcie zgadzają się bajt w bajt ze wszystkimi nagraniami z paczki.
- Udawana maszyna odebrała bez uwag zlecenie z 2005 zdjęciami i zlecenie ze wszystkimi 21 kanałami. Przygotowanie 2005 zdjęć trwało 35 s na komputerze programisty.
- Pliki do druku mają te same wymiary co z modułu C#, a kolory różnią się średnio o 1 na 255. Kompresja JPG jest taka jak w plikach SPC.
- Pionowy kadr z poziomego zdjęcia i całe zdjęcia z białymi paskami, także na kartce ustawionej w poprzek, mają właściwy wycinek i wymiary odbitki. Udawana maszyna odebrała je bez uwag (31.12.2026).
- W oknie programu: wysłanie, przerwanie, uszkodzone zdjęcie i wersja próbna bez konta.
- Obrót, odbicia i cięcie bez proporcji (1.01.2027): piąte zlecenie w próbie ma po jednym takim zdjęciu. Udawana maszyna odebrała je bez uwag, a pliki do druku obejrzane na ekranie mają właściwy wycinek, kąt i białe pola.
- Droga przez „Sprawdź zdjęcia” (1.01.2027): trzy zdjęcia na dwóch papierach, usunięte, przywrócone i wysłane z okna. Udawana maszyna odebrała zlecenie bez uwag, a kadr ustawiony przed usunięciem jest w pliku do druku.
- Wszystkie formaty plików (1.01.2027): zlecenie z okna z 24 zdjęciami, po jednym z każdego formatu i z 12 stronami PDF. Pliki do druku obejrzane na ekranie mają właściwą treść, obrót i wymiary. Uszkodzony HEIC nie wszedł do zamówienia. Tego zlecenia udawana maszyna nie odbierała, a zwykła próba z 2005 zdjęciami przeszła po zmianach bez uwag.

### Jak to działa

- **Wersja próbna** jest wtedy, gdy w folderze danych nie ma ani `konto.dat`, ani `licznik.txt`. Gdy jest tylko jeden z nich, program zgłasza błąd przy starcie.
- Zlecenie powstaje w `Robocze`, a po przeniesieniu do `Gotowe` jako ostatni dostaje nazwę `order.xml`. Zlecenie bez tego pliku jest niedokończone: serwer go nie wydaje, a kiosk usuwa je przy starcie.
- W polu nazwiska program wpisuje „Kiosk” i numer zlecenia. Czy laborant widzi je na liście, trzeba sprawdzić.
- Serwer odpowiada tylko adresowi maszyny. Po dwóch minutach bez pytań zapisuje ostrzeżenie w folderze `Dziennik`.
- Pliki w `crates/*/testy` to wzorce co do bajtu. `.gitattributes` pilnuje, żeby Git nie zmieniał w nich końców linii.

### Zostało do wdrożenia

- Uruchamianie serwera razem z Windows i ponowne po awarii. Na razie nikt go nie pilnuje.
- Dostęp do `C:\ProgramData\Fotokiosk` tylko dla konta kiosku i administratorów. Program sam tego nie ustawia, a `konto.dat` może odszyfrować każde konto na tym samym komputerze. W folderze `kopie` leżą też **zdjęcia klientów**, bez szyfrowania (decyzja właściciela), od wybrania do końca zlecenia albo 24 godziny.
- Prawdziwe konto i ostatni numer z SPC. SPC i `kiosk-serwer` nie mogą działać naraz, bo oba używają portu 1069.

## Kopie i zapis zamówienia

Zasady w `kopie.rs`, wybrane po pomiarach:

1. Zdjęcie, które program i tak przeczytał do ostrego podglądu, kopiuje się z pamięci (ostatnie 200 MB plików). Nośnik nie jest do tego potrzebny.
2. Resztę program czyta z nośnika tylko wtedy, gdy ekran na nic nie czeka: po jednym zdjęciu, w kawałkach po około 40 ms. Telefon oddaje zdjęcie w całości, bo przerwany odczyt potrafi go zawiesić.
3. Z pendrive'a, karty i dysku dopiero po załadowaniu całej listy. Z telefonu od razu, w przerwach.
4. Podczas wysyłania kopiowanie stoi, bo wysyłanie samo czyta to, czego brakuje.

### Pomiary z 1.01.2027

Klient na niby przewija listę 2000 zdjęć, co 2 sekundy staje i wybiera dwa zdjęcia, a w drugiej sekundzie wybiera 100 naraz. Nośnik jest sztucznie spowolniony. Razem przez minutę wybiera 146 zdjęć. Średnie z trzech przebiegów, z gwiazdką jeden przebieg.

| Nośnik i sposób kopiowania | Zdjęcia widać po (mediana) | Widoczne zdjęcia podczas postoju | Lista załadowana | Kopie po minucie |
|---|---|---|---|---|
| Pendrive 20 MB/s, bez kopiowania | 184 ms | 89,8% | 65 s | – |
| od razu, bez ustępowania ekranowi * | 255 ms | 87,0% | 73 s | 14 |
| w przerwach, bez kopii z pamięci * | 234 ms | 90,2% | 71 s | 12 |
| w przerwach, z pamięci, także podczas ładowania | 203 ms | 89,6% | 70 s | 110 |
| **w przerwach, z pamięci, po załadowaniu** | 168 ms | 89,3% | 64 s | 98 |
| Telefon 28 MB/s, bez kopiowania | 20 ms | 96,0% | 65 s | – |
| od razu, bez ustępowania ekranowi * | 147 ms | 90,4% | 71 s | 146 |
| **w przerwach, z pamięci, także podczas ładowania** | 18 ms | 95,5% | 69 s | 146 |
| w przerwach, z pamięci, po załadowaniu | 27 ms | 96,0% | 65 s | 122 |
| Stary pendrive 4 MB/s, bez kopiowania * | 559 ms | 70,5% | 137 s | – |
| od razu, bez ustępowania ekranowi * | 885 ms | 53,5% | 188 s | 5 |
| w przerwach, z pamięci, także podczas ładowania * | 760 ms | 64,7% | 147 s | 21 |
| **w przerwach, z pamięci, po załadowaniu** * | 613 ms | 69,2% | 135 s | 20 |

- Ten sam wariant potrafi między przebiegami różnić się o 100–200 ms i 4 punkty procentowe, także bez kopiowania. W ośmiu parach na ostatecznym kodzie (20 MB/s) było średnio 199 ms z kopiowaniem i 220 ms bez, a widocznych zdjęć 89,5% i 88,7%.
- 300 zdjęć wybranych naraz na liście 500 zdjęć: 263 ms i 83,4% z kopiowaniem, 256 ms i 83,2% bez. Krótsze kawałki (15 ms) i czekanie, aż klient przestanie przewijać (300 ms), niczego nie poprawiły, więc ich nie ma.
- Klatki: w każdym wariancie 95% do 17,4 ms. Przebieg bez innych programów w tle, z 300 zdjęciami naraz, nie ma żadnej klatki powyżej 25 ms.
- Na starym pendrivie większość zdjęć nie zdąży się skopiować w ciągu minuty w żadnym wariancie. Trzeba go wtedy zostawić w kiosku do końca wysyłania.
- Zamówienie z 10 000 zdjęć zajmuje ekranowi 0,4 ms przy każdej zmianie, a zapis na dysk 9 ms w tle.
- Pamięć programu, najwięcej: 633 MB (wcześniej 405 MB).

### Co sprawdzono w oknie

Z folderem udającym pendrive i telefon (1.01.2027): wyjęcie w trakcie kopiowania 39 zdjęć, powrót nośnika, usunięcie brakujących, wysłanie całego zlecenia bez nośnika, zabicie programu w trakcie kopiowania i zaraz po wysłaniu. Zamówienie i gotowe kopie wróciły, a wysłane zlecenie nie. Powrotu ustawionych kadrów pilnuje test. Potem próba z udawaną maszyną i 2005 zdjęciami przeszła bez uwag.

## Czego nie sprawdzono

Płynność listy i wielkość odbitek 1:1 właściciel sprawdził 31.12.2026, są dobre. Skala zależy od ekranu 52,5 x 29,6 cm (23,8 cala) w 1920x1080, bez rozciągania obrazu.

- **Wysyłania do prawdziwej maszyny i wydruku** z nowego programu.
- Szybkości przygotowania dużego zlecenia na kiosku i z prawdziwego pendrive'a. Kiosk ma wolniejszy procesor i dysk HDD.
- Wyjęcia prawdziwego nośnika podczas kopiowania i wysyłania, oraz prawdziwego braku prądu. Próby były z udawanym nośnikiem i zabitym programem.
- **Kopiowania na samym kiosku**, z jego dyskiem HDD i prawdziwym wolnym pendrive'em. Spowolnienie w pomiarach jest sztuczne, a procesor programisty szybszy. Gdyby lista tam zwalniała, porównać `--pomiar-kopii` z `FOTOKIOSK_BEZ_KOPII=1` i bez (opis w [README.md](README.md)).
- Nowego wyglądu, folderów i układu z równą wielkością zdjęć na samym kiosku. Na komputerze programisty, w 1920x1080, przewijanie 5000 zdjęć trzyma 60 klatek na sekundę na karcie NVIDIA i na zintegrowanej AMD, także z zaznaczonymi wszystkimi zdjęciami. Klatek dłuższych niż 25 ms nie ma, 95% trwa do 17,6 ms. Pomiar powtórzony po zwiększeniu odstępów, tylko na domyślnej karcie: 95% do 17,2 ms. Praca procesora na klatkę to zwykle 0,3 do 0,6 ms z dostępnych 16,7 ms. Ekran „Sprawdź zdjęcia” z 10 000 odbitek (5000 zdjęć na dwóch papierach) otwiera się w 10 ms i też trzyma 60 klatek: 95% do 17,1 ms, żadna powyżej 25 ms (1.01.2027, domyślna karta). Po dodaniu „Drukuj wszystkie” tak samo: 95% do 17,1 ms, a po dodaniu formatów i grup 95% do 17,0 ms. Pomiar nie obejmuje widoku folderów ani podglądu rzeczywistego.
- **Cieni na liście na samym kiosku.** Na komputerze programisty (NVIDIA) niczego nie spowolniły: 5000 zdjęć, 95% klatek do 17,1 ms, żadna powyżej 25 ms, tak samo jak bez cieni. Intel HD 530 jest dużo słabszy. Gdyby lista tam szarpała, usunąć wywołania `cien_pod` w `kafelki.rs`.
- Wydruku z białymi paskami, z ramką ustawioną w poprzek zdjęcia i ze zdjęciem obróconym podziałką na prawdziwej maszynie.
- **Płynności podziałki na samym kiosku.** Każdy krok obrotu liczy procesor: na komputerze programisty 3 do 5 ms dla zdjęcia na cały ekran. Kiosk jest wolniejszy. Gdyby obrót szarpał, zmniejszyć podgląd na czas ruchu (`bok_podgladu` w `aplikacja.rs`).
- „Drukuj wszystkie” na kiosku z kilkoma tysiącami zdjęć i wysłania takiego zlecenia. W oknie próbowano 840 i 500 zdjęć, bez wysyłania.
- Czytelności nowego wyglądu z prawdziwymi klientami, zwłaszcza starszymi. Dotyczy to też trybu zaznaczania, skrótów „13x18BR”, ekranu „Sprawdź zdjęcia” i obróbki na pełnym ekranie, gdzie strzałki i trzy kropki nie mają podpisu.
- Odkładania zlecenia z prawdziwym pendrive'em i kartą. Próby były na dyskach wirtualnych. Zapisu kopii zdjęć pilnuje test, ale odłożenia zlecenia z kopią i powrotu do niego nie próbowano w oknie programu.
- **Nowych formatów na samym kiosku.** Na komputerze programisty podgląd zdjęcia HEIC 12 Mpx powstaje w 165–236 ms, a miniatura w 2–11 ms, więc lista najpierw pokazuje miniaturę. Plik do druku: 110–130 ms. AVIF, JP2, RAW i strony PDF są szybsze. Kiosk jest wolniejszy.
- **Grup zdjęć na prawdziwym telefonie.** Próba była na folderze z takimi nazwami, jakie tworzą Android i aplikacje. Producent albo nowa wersja aplikacji może użyć innej nazwy: takie zdjęcia trafią do „Pozostałych”, a nazwę dopisuje się w `zrodla.rs`.
- **iPhone'a i telefonów innych niż jeden Xiaomi.** Zachowania, których Xiaomi nie pokazał (zawieszenie, inne numery plików po ponownym podłączeniu, rozmiar pliku inny niż na liście), sprawdzają tylko testy na udawanym telefonie. iPhone ustawiony na „Zachowaj oryginały” oddaje HEIC. Program już je czyta, ale z prawdziwego iPhone'a tego nie próbowano.
- **Otwarcia zdjęć po podłączeniu telefonu na ekranie startowym.** Mają się otworzyć same, ale w oknie kiosku tego jeszcze nie widziano. Reszta drogi jest sprawdzona 31.12.2026 na Xiaomi: ekran „Odblokuj telefon”, wybór zdjęć, odpięcie telefonu w trakcie wybierania na 25 s, powrót i zlecenie z trzech zdjęć zapisane do folderu, bez wysyłki do maszyny.

## Telefony

- `crates/nosniki/src/wpd.rs` rozmawia z Windows (WPD, czyli MTP i PTP), `telefon.rs` robi z telefonu nośnik. Program niczego w telefonie nie zmienia. Lista i całe pliki idą z połączenia tylko do odczytu. Osobne połączenie służy wyłącznie do polecenia „podaj fragment pliku”, bo Windows nie przepuszcza go przez tamto.
- Telefon robi jedną rzecz naraz, więc ma jeden wątek i kolejkę. Zdjęcia widoczne na ekranie mają pierwszeństwo przed listą. Po 25 s ciszy program uznaje, że telefon się zawiesił, i łączy się od nowa.
- Numery plików zmieniają się po każdym podłączeniu. Program pamięta ścieżki i sam znajduje nowe numery, dlatego wybór klienta przeżywa odłączenie kabla.
- Opisy plików idą całymi folderami naraz. Pytanie o każdy plik osobno trwało 7 ms na zdjęcie. Zostało jako droga zapasowa dla urządzeń, które inaczej nie umieją.
- iPhone zamienia HEIC na JPG dopiero przy odczycie i podaje wtedy zły rozmiar. Takie zdjęcie przed drukiem jest czytane dwa razy i musi wyjść tak samo długie.
- **Niedoczytanego pliku nie zamykać.** Windows anuluje wtedy odczyt. Na Xiaomi trwa to 330 ms, dłużej niż przeczytanie całego pliku, i najpewniej to zawiesiło telefon 31.12.2026 o 10:38: po piętnastym anulowaniu zamilkł na 5 s, rozłączył się z USB i wrócił po ćwierć sekundy bez dostępu do plików. Kolejne 387 anulowań już tego nie wywołało, więc pewności nie ma. Obecny odczyt niczego nie anuluje: 1766 zdjęć na jednym połączeniu bez błędu i rozłączenia. Początek zdjęcia (miniatura, wymiary) bierze polecenie GetPartialObject w 7 ms. Urządzenie, które go nie zna, oddaje cały plik. iPhone zawsze oddaje cały plik, bo fragment mógłby pochodzić z wersji HEIC.
- **Układ listy zależy od kształtów zdjęć**, a kształt trzeba przeczytać z początku pliku (10 ms na zdjęcie, 2826 zdjęć w około pół minuty). `zmierz` w `podglady.rs` czyta najpierw to, co widać, i sąsiednie ekrany, potem w dół listy, na końcu resztę. Całe zdjęcia (0,15 s każde) czekają na kształty okolicy i na zwolnienie listy. Bez tej kolejności rzędy przestawiały się na oczach klienta.
- **To samo zdjęcie bywa w okolicy dwa razy**, bo rząd na granicy ekranu należy do dwóch ekranów, a kopia ma plik oryginału. `zmierz` liczy je raz. Gdy liczył dwa razy, licznik stawał na „5232 z 5231” (naprawione i sprawdzone na Cat S75 1.01.2027).
- Postęp (`ladowanie`) to pasek na krawędzi nagłówka i licznik pod tytułem. Nie przesuwa listy i nie ma własnej animacji, bo ta kazałaby rysować ekran bez przerwy.
- **Tryb PTP** („Przesyłanie zdjęć”) też działa, ale Android pokazuje w nim tylko DCIM i Pictures. Zdjęć z WhatsAppa i Pobranych wtedy nie ma.
- Pomijane są `Android/data`, `Android/obb`, foldery od kropki i naklejki.

Sprawdzenie dowolnego telefonu, bez wypisywania nazw plików:

```powershell
cargo run --release -p nosniki --example telefon
```

Z `-- 2000` na końcu czyta do 2000 zdjęć, czyli kilka minut bez przerwy. Rozłączenia (1002) i anulowane odczyty (1004) zapisuje dziennik Windows `Microsoft-Windows-WPD-MTPClassDriver/Operational`.

## Wygląd

Wszystkie istniejące ekrany mają wygląd „Panel”, wybrany przez właściciela 30.12.2026 z trzech propozycji: po lewej praca, po prawej kolumna z zamówieniem i ceną. Następne budować z tych samych części, żeby wyglądały jak jeden program.

### Gdzie co jest

| Miejsce | Zawartość |
|---|---|
| `crates/kiosk/src/styl/panel.rs` | kolory, wygląd przycisków i układ ekranów `start`, `wybor_formatu`, `lista_zdjec`, `sprawdzanie_zamowienia` i `powiekszenie` (pełny ekran). Tu też nazwa nośnika w kolumnie (`nosnik_w_kolumnie`) |
| `crates/kiosk/src/motyw.rs` | wielkości napisów i wymiary. Test pilnuje kontrastu napisów |
| `crates/kiosk/src/czesci.rs` | wspólne części: `Przycisk`, zakładki, belki, podpowiedź, ostrzeżenie. Tu też naciśnięcia palcem |
| `crates/kiosk/src/ekrany.rs` | przyciski z działaniem i podpowiedzi, z których składają się ekrany, ścieżka folderów (`sciezka`), suwak, okna nad ekranem (`nakladka`), pytania i wysyłanie (`okno_pytania`) |
| `crates/kiosk/src/klawiatura.rs` | klawiatura ekranowa i okno z liczbą sztuk |
| `crates/kiosk/src/filtr.rs` | okna „Filtruj” (lata i kalendarz), „Sortuj” i „Skąd pokazać zdjęcia?” z ikonami grup |
| `crates/kiosk/src/edycja.rs` | zielony pasek zaznaczania i okna „Edytuj”, „Inny format” oraz „Drukuj wszystkie” |
| `crates/kiosk/src/formaty.rs` | wybór formatu: lista, podgląd rzeczywisty i przycisk papieru |
| `crates/kiosk/src/kafelki.rs` | zdjęcia na liście i na pełnym ekranie (ramka kadru, panel narzędzi, liczba sztuk, chmurki, podpis), podziałka do obracania, nazwy miesięcy i folderów z „Drukuj wszystkie” (`NazwaGrupy`) i kafelki folderów (`Teczka`) |
| `crates/kiosk/src/ikony.rs`, `ikony/`, `obrazy/`, `czcionki/` | ikony, krajobraz startowy i czcionka Inter, wbudowane w program |
| `crates/kiosk/src/kopie.rs` | kopie wybranych zdjęć: co i kiedy czytać, sprzątanie |
| `crates/kiosk/src/odlozone.rs` | zlecenie odłożone (`.txt`) i zamówienie, nad którym klient pracuje (`.teraz`) |
| `crates/nosniki/src/kopie.rs` | spis, które zdjęcie ma kopię i gdzie |
| `crates/nosniki/src/hamulec.rs`, `crates/kiosk/src/pomiar_kopii.rs` | wolny nośnik i klient na niby. Tylko w wersji do prób |
| `crates/kiosk/src/aplikacja.rs` | stan i decyzje. Przy zmianie wyglądu zwykle nie trzeba go ruszać |
| `crates/rdzen/src/siatka.rs` | położenie zdjęć, panelu narzędzi, rogów, nazw miesięcy i „Drukuj wszystkie”. Z tych samych liczb korzysta dotyk |
| `crates/rdzen/src/wybor.rs` | co jest zamówione: sztuki, kadry i kopie zdjęć. Limit 4 formatów (`NAJWIECEJ_FORMATOW`) |
| `crates/rdzen/src/obrobka.rs` | obrót i odbicia: przeliczanie miejsc między zdjęciem a ekranem |
| `crates/rdzen/src/kadr.rs` | ramka kadru: przesuwanie, rogi, boki, granice obróconego zdjęcia |
| `crates/obraz/src/skos.rs` | obracanie pikseli: szybkie do podglądu, dokładne do druku |
| `crates/obraz/src/heif.rs`, `pdf.rs`, `raw.rs` | odczyt HEIC i AVIF, stron PDF i zdjęć z plików RAW |
| `crates/obraz/heif/` | gotowy `heif.dll`, licencje i skrypt, który go buduje |
| `crates/rdzen/src/zrodla.rs` | grupy zdjęć z telefonu i nazwy folderów, po których je poznajemy |
| `crates/rdzen/src/sprawdzanie.rs` | zdjęcia usunięte przy sprawdzaniu, do przywrócenia |
| `crates/rdzen/src/edycja.rs` | zmiany wielu zdjęć naraz, dodanie i zamiana formatu |
| `crates/rdzen/src/zaznaczenie.rs` | które zdjęcia są zaznaczone i zakres „od – do” |
| `crates/rdzen/src/kolejnosc.rs` | sortowanie wg daty, nazwy i rozmiaru |
| `crates/rdzen/src/chmurki.rs` | ile chmurek mieści się nad zdjęciem |
| `crates/rdzen/src/daty.rs` | grupy miesięcy, zakres dat, lata, kalendarz i daty słownie |
| `crates/rdzen/src/klawiatura.rs` | co wpisuje każdy klawisz. Układy `Cyfry` i `Qwerty`. `Qwerty` jest gotowy, ale żaden ekran go jeszcze nie używa |
| `crates/rdzen/src/foldery.rs` | co jest w otwartym folderze, ścieżka i położenie kafelków folderów |
| `crates/rdzen/src/tasma.rs` | położenie odbitek 1:1 i skala ekranu (`PIKSELE_NA_MM`) |
| `crates/rdzen/src/naciskanie.rs` | kiedy palec naciska przycisk, a kiedy z niego zjechał |

### Zasady

- **Jeden przycisk „Dalej” na ekranie**, zawsze w prawym dolnym rogu. Powrót jest w lewym dolnym. Niebieskie przejście mają tylko „Dalej”, główny przycisk pytania i to, co wybrane, a więc także włączony filtr i wybrana grupa. Czerwony tylko przy kasowaniu.
- **Kolumnę z zamówieniem klient może schować** („Ukryj”) i przywrócić („Zamówienie”). Bez niej cena jest obok „Dalej”, a wybór papieru nad zdjęciami. „Dalej” nie zmienia miejsca. Na ekranie formatów kolumna jest zawsze na początku widoczna. Po przejściu do zdjęć zostaje tylko przy kilku papierach, a przy jednym się chowa. Gdy klient sam ją schował albo przywrócił, program już tego nie zmienia. Następny klient zaczyna od nowa.
- **Na dole zawsze jest zdanie, co teraz zrobić.** Naciśnięcie nieczynnego „Dalej” je podświetla (`zwroc_uwage`), zamiast nic nie robić.
- **Kolor nigdy nie jest jedynym znakiem.** Wybrane ma też ptaszek, przycisk bez napisu ma podpis obok. Wyjątki właściciela: strzałki pełnego ekranu i trzy kropki pod zdjęciem oraz przycisk grup zdjęć z telefonu.
- **„Wybrać” to do druku, „zaznaczyć” to do wspólnej zmiany.** Wybrane jest niebieskie z okrągłym ptaszkiem, zaznaczone zielone z kwadratowym polem. Tych słów i kolorów nie mieszać. Przyciski na zielonym pasku nie zmieniają miejsca, najwyżej szarzeją.
- **Wybrane zdjęcie leży na jasnoniebieskiej karcie**, ma duży ptaszek wystający na tło i liczbę sztuk pośrodku niebieskiego paska. To, które klient obrabia, ma grubą niebieską obwódkę, uchwyty ramki i panel narzędzi.
- **Suwak listy rusza się tylko złapany za uchwyt i przeciągnięty.** Dotknięcie obok uchwytu nic nie robi, żeby przypadkowy dotyk nie przerzucił listy.
- **Panel narzędzi może przykrywać sąsiednie zdjęcia**, ale zawsze mieści się na ekranie. Gdy klient dotknie zdjęcia uciętego krawędzią, lista sama do niego podjeżdża.
- **Nagłówek, stopka i kolumna rzucają cień na pole pracy**, a każde zdjęcie na liście lekki cień na tło.
- **Napisy od 20 pikseli**, zwykłe 24. Przyciski od 64 pikseli, narzędzia pod zdjęciem mają pole dotyku od 70.
- **Ekran 1920x1080, tylko dotyk.** 36,4 piksela to 1 cm. Klienci to często osoby starsze.
- **Zasady gestów** z części 6 planu. Kiedy lista się przewija, dotyk zdjęcia nie rusza ramki.
- **Zdjęcia podobnej wielkości**, bez kwadratowego tła, pionowe wyższe od poziomych. Między nimi 28 pikseli (8 mm), żeby drżąca ręka trafiła w jedno.
- **Ramka:** przerywana to propozycja (wysyłamy całe zdjęcie), ciągła to kadr klienta. Musi być widoczna na każdym zdjęciu.
- **Bez kończenia zlecenia po czasie bez dotyku.**
- **W dolnym pasku, obok kolumny z zamówieniem, jest wolne miejsce** (`MIEJSCE_TRYBU_LATWEGO`). Czeka na przełącznik Trybu Łatwego, zawsze w tym samym punkcie. Tryb powstanie w etapie 8.

Logo i kolorów zakładu jeszcze nie znamy. Kolory zmienia się w jednym miejscu, w `styl/panel.rs`.

### Pułapki

- **Telefon nie ma litery dysku ani plików.** Jego zdjęcia mają ścieżki `telefon:\…`, więc `File::open` ich nie otworzy. Wszystko z nośnika czytać przez `nosniki::otworz`, `wczytaj` i `wczytaj_do_druku`.
- **Te same funkcje oddają kopię z dysku kiosku, gdy już jest.** Dlatego podglądy i wysyłanie działają bez nośnika i nie trzeba o tym pamiętać w innych miejscach.
- **Każda zmiana w `Wybor` musi przejść przez `zmien()`**, bo po numerze wersji program poznaje, że trzeba zapisać zamówienie i skopiować zdjęcia.
- **Plik `.teraz` na dysku przy starcie programu oznacza brak prądu.** Kto kończy zlecenie, musi go skasować (`Zapis::usun`), inaczej wysłane zlecenie wróci i klient zamówi je drugi raz.
- **Strona PDF ma ścieżkę `plik.pdf|003`**, a pierwsza samo `plik.pdf`. Plik i numer rozdziela `nosniki::plik_i_strona`, a nazwę dla klienta podaje `nosniki::nazwa`. Ile stron ma PDF, wiadomo dopiero po jego otwarciu, więc dalsze strony dochodzą do listy w trakcie (`dolaz_strony`).
- **Szukanie końca pliku w telefonie pobiera cały plik.** Miniaturę i wymiary czytać tylko od początku. Pilnuje tego test w `obraz/src/formaty.rs`.
- **Bez `heif.dll` obok `kiosk.exe` program się nie uruchomi** i powie dlaczego. Inaczej zdjęcia z iPhone'ów po cichu by się nie otwierały.
- **GPUI pokazuje naciśnięcie dopiero po oderwaniu palca**, więc na ekranie dotykowym `.active()` nic nie daje. Dlatego każdy element do naciskania dodaje `.child(miejsce(id, przewijany))` i pyta o `wcisniety(&id, cx)`. `Przycisk` i `zakladka` robią to same.
- **Okno nad ekranem** musi wywołać `zapomnij_miejsca()`, inaczej palec naciska przyciski pod spodem. Tak robi `nakladka`, więc nowe okno wystarczy dopisać w niej.
- **Odstęp między zdjęciami, pasek pod nimi, przyciski i rogi ramki** zmienia się stałymi `ODSTEP`, `PASEK`, `NARZEDZIA`, `ROG` i `DRUKUJ_WSZYSTKIE` w `siatka.rs`, a nie w `kafelki.rs`. Inaczej dotyk rozminie się z rysunkiem.
- **Zdjęcia i foldery na liście są rysowane bezpośrednio** (`paint_quad`, `paint_image`), bez elementów GPUI. Dzięki temu klatka kosztuje mniej. Cień (`cien_pod`) karta graficzna liczy z prostokąta, bez rozmywania obrazu. Innych cieni na listę nie dodawać bez pomiaru.
- **Zdjęcie bez kadru maszyna układa po swojemu**, zawsze wzdłuż papieru. Dlatego ramka ustawiona w poprzek zawsze ma w `Pozycja` własny kadr i jest wysyłana jako wycinek, nawet gdy klient jej nie przesunął.
- **Kadr to ułamki zdjęcia już obróconego wg EXIF i odbitego, ale ułożonego prosto.** Ramka stoi na ekranie prosto, a zdjęcie obraca się pod nią wokół swojego środka. Dlatego przy obrocie ułamki mogą wyjść poza 0–1. Przeliczają to `Obrot` i `Pozycja` (`ramka`, `tresc`, `kartka`), a ekran i druk korzystają z tych samych.
- **GPUI nie umie narysować obrazu obróconego ani odbitego.** Takie podglądy liczy procesor i trzyma `Podglady::obrob`, osobno dla każdego zdjęcia i papieru. To, czego nie widać, od razu znika z pamięci. Rysować je przez `widok_zdjecia`, a nie `podglad`.
- **Od jednego miejsca na liście mogą się zaczynać dwie grupy**: folder i pierwszy miesiąc w nim.
- **GPUI osobno zaokrągla położenie i rozmiar.** Wszystko na zdjęciu przechodzi przez `Prostokat::zaokraglij`, inaczej wracają jednopikselowe linie przy ramce.
- **Przewijanie musi zostać płynne** na Intel HD 530. Po zmianach na liście zdjęć uruchomić pomiar.
- **Kopia zdjęcia ma własny numer** (`ZdjecieId`), a plik, datę i podgląd bierze z oryginału: `oryginal(id)` albo `plik(id)`. Indeksowanie `zdjecia` samym numerem kopii wyjdzie poza listę.
- **Przy sprawdzaniu to samo zdjęcie może stać na liście kilka razy**, raz na każdy papier. Papier miejsca podaje `kanal_miejsca(nr)`, a nie `kanal()`, który zawsze dotyczy zdjęcia z narzędziami. Samo `ZdjecieId` nie wystarcza, żeby znaleźć miejsce na liście.
- **Prawie równe zdjęcia muszą kończyć się na tej samej wysokości** (`WYROWNANIE` w `siatka.rs`), inaczej różnica 1 piksela przestawia kolejność w rzędzie.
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

Pomiar zamawia zdjęcia na niby, więc niczego nie zapisuje i nie kopiuje. Kopiowanie mierzy `--pomiar-kopii`, opisany w [README.md](README.md). Bez `--folder` pomiar odbywa się na podłączonym telefonie. Liczy też, ile razy widoczne zdjęcia zmieniły miejsce: 31.12.2026 na Xiaomi przez PTP przy 2000 px/s i najmniejszych zdjęciach było to 0 (wcześniej 15 razy), a pustych miejsc 0,3–0,8% (wcześniej 64%). Przez MTP, 3531 zdjęć: też 0 przestawień, puste miejsca 2,2%, wszystko załadowane po około 25 s.

Pierwsze polecenie dotyka okna i robi zrzut (pozostałe gesty są w `palec.rs`), drugie mierzy płynność, trzecie uruchamia testy i składa folder `do-kiosku`.

## Zasady bezpieczeństwa

- Etap 3 właściciel zaczął 30.12.2026 **bez prawdziwej maszyny i wydruków**. Próby tylko z udawaną maszyną, na porcie innym niż 1069. Uruchomienie serwera na kiosku wymaga osobnej zgody.
- Na nośniku klienta nic nie zapisujemy.
- Komputera `MASZYNA` nie ruszamy, a kiosku nie zmieniamy bez zgody właściciela. Każdy próbny wydruk wymaga osobnej zgody. Pełne zasady są w `kiosk-pakiet.zip`, w pliku `CLAUDE.md`.
- Haseł, danych klientów i zdjęć klientów nie zapisujemy w repozytorium.
