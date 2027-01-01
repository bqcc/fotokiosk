//! Stan kiosku i wszystko, co klient może w nim zmienić. Rysowanie jest w `ekrany`.

use crate::{
    czesci::Dotykane,
    dotyk::{Faza, Palec, teraz},
    edycja::{DoDruku, Edycja},
    ekrany::{opis_nosnika, zdjec},
    filtr::Szkic,
    formaty::{Odbitki, WidokFormatow},
    kafelki::{NA_PASKU_POLE, OKLADKA},
    kopie::Kopie,
    odlozone::{self, Odlozone, Zamowienie, Zapis, Zapisana},
    podglady::{Podglady, Poznane, Strony, Widok, Wpis, Wynik},
    pomiar::Pomiar,
};
use gpui::{App, Bounds, Context, Pixels, RenderImage, SharedString, Window, point, px};
use nosniki::{Nosnik, Plik, Rodzaj};
use rdzen::{
    Prostokat,
    daty::{self, Dzien, Filtr, Miesiac},
    edycja::Zmiana,
    foldery::{Kafle, Zawartosc},
    gesty::{Cel, Gesty, Skutek},
    kadr::{Kadr, Uchwyt},
    klawiatura::{Klawiatura, Uklad},
    kolejnosc::{Kolejnosc, Wedlug},
    obrobka::{NAJWIEKSZY_KAT, Obrobka, kat_z_suwaka},
    produkty::{Kanal, Produkt},
    siatka::{self, NIEZNANA_PROPORCJA, Narzedzie, Siatka, WIELKOSC_NA_START, WIELKOSCI},
    sprawdzanie::Usuniete,
    wybor::{NAJWIECEJ_FORMATOW, Pozycja, Wybor, ZdjecieId, kopia, numer_kopii, oryginal, plik},
    zaznaczenie::Zaznaczenie,
    zrodla::Zrodlo,
};
use zlecenia::Wysylka;
use std::{
    cell::Cell,
    collections::{BTreeMap, HashMap, HashSet},
    ffi::OsString,
    ops::Range,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, SystemTime},
};

/// Szerokość suwaka po prawej stronie listy.
pub const SUWAK: f32 = 64.0;
pub const UCHWYT_SUWAKA: f32 = 120.0;
/// Tyle obok uchwytu palec jeszcze go łapie.
const LUZ_UCHWYTU: f32 = 12.0;
/// Odstęp suwaka od górnej i dolnej krawędzi listy.
pub const BRZEG_SUWAKA: f32 = 8.0;
/// Odstęp zdjęcia od boków pełnego ekranu. Mieszczą się w nim uchwyty ramki, a palec może
/// zacząć ruch trochę poza zdjęciem.
const BRZEG_POWIEKSZENIA: f32 = 44.0;
/// Podziałka do obracania na dole pełnego ekranu i szerokość jednego stopnia na niej.
pub const PODZIALKA: f32 = 128.0;
pub const STOPIEN: f32 = 14.0;
/// Odstęp zdjęcia od paska u góry pełnego ekranu i od podziałki.
const ODSTEP_POD_GORA: f32 = 20.0;
const ODSTEP_NAD_PODZIALKA: f32 = 28.0;
/// Większego podglądu nie robimy, choćby na odbitce miał być sam mały kawałek zdjęcia.
const NAJWIEKSZY_PODGLAD: f32 = 2600.0;
/// Powyżej tej prędkości (piksele na sekundę) nie widać szczegółów, wystarczą miniatury.
const SZYBKO: f32 = 2500.0;
/// Tyle sekund lista podjeżdża do dotkniętego zdjęcia.
const CZAS_PODJAZDU: f64 = 0.22;
/// To samo dla telefonu. Całe zdjęcie idzie z niego 0,15 s, a lista na nie nie poczeka.
const SZYBKO_Z_TELEFONU: f32 = 300.0;
/// Krótszego ładowania nie pokazujemy, bo tylko by mignęło.
const POKAZ_LADOWANIE: f64 = 1.0;
const MYSZ: u32 = u32::MAX;
/// Tyle układ czeka na proporcje wszystkich zdjęć w okolicy, żeby zmienić się raz, a nie kilka razy.
const CZEKAJ_NA_PROPORCJE: f64 = 0.4;
/// Tak długo podpowiedź jest wyróżniona po naciśnięciu nieczynnego przycisku.
const UWAGA: Duration = Duration::from_millis(2500);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ekran {
    Start,
    Format,
    Zdjecia,
    /// Ta sama lista, ale tylko z tym, co klient zamówił. Stan jest w `sprawdzanie`.
    Sprawdzanie,
    /// Aktywne zdjęcie na cały ekran, żeby dokładniej ustawić kadr.
    Powiekszenie,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Okno {
    /// Zakres dat na liście.
    Filtr,
    /// Grupa zdjęć z telefonu: aparat, WhatsApp, pobrane…
    Zrodlo,
    /// Kolejność zdjęć na liście.
    Kolejnosc,
    /// Wpisywanie liczby sztuk. Czego dotyczy, mówi `sztuki_dla`.
    Sztuki,
    /// Menu pod trzema kropkami aktywnego zdjęcia.
    Opcje,
    /// To samo na pełnym ekranie, z dodatkowymi zmianami zdjęcia.
    OpcjeEdycji,
    /// Klient zamyka pełny ekran, a coś na nim zmienił.
    ZapisacZmiany,
    /// Zmiany wszystkich zaznaczonych zdjęć naraz.
    Edycja,
    /// Wybór innego formatu dla zaznaczonych zdjęć.
    InnyFormat,
    /// „Drukuj wszystkie” przy miesiącu albo folderze: potwierdzenie i liczba sztuk.
    DrukujWszystkie,
    CzyZakonczyc,
    Podsumowanie,
    /// Włożono inny nośnik w trakcie zlecenia.
    NoweZlecenie,
    /// Obecnego zlecenia nie dało się zapisać, więc nowe by je skasowało.
    NieOdlozono,
    /// Z tego nośnika jest zlecenie odłożone w ciągu ostatnich 24 godzin.
    Przywrocic,
    /// Nośnik jest odłączony, a części zamówionych zdjęć program nie zdążył zapisać.
    BrakujeZdjec,
    /// Zdjęcia się przygotowują.
    Wysylanie,
    Wyslane,
    /// Powód jest w `niepowodzenie`.
    NieWyslano,
}

/// Co klient widzi na liście.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Przegladanie {
    /// Zdjęcia z całego nośnika.
    Wszystkie,
    /// Folder po folderze, jak w Eksploratorze Windows.
    Foldery,
}

/// Czyją liczbę sztuk zmienia okno z klawiaturą.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SztukiDla {
    Aktywnego,
    Zaznaczonych,
    /// Zaznaczonych, ale dopiero w formacie, który klient dla nich wybiera.
    InnegoFormatu,
    /// Całego miesiąca albo folderu.
    Wszystkich,
}

/// Zdjęcia z jednego miesiąca, z otwartego folderu albo na jednym papierze.
pub struct Grupa {
    /// Ich miejsca na liście.
    miejsca: Range<usize>,
    pub nazwa: SharedString,
    pub zdjecia: SharedString,
    /// Obok nazwy jest „Drukuj wszystkie”.
    pub drukuj: bool,
}

/// Lista w drodze do dotkniętego zdjęcia: od kiedy, skąd, dokąd i gdzie jest teraz.
struct Podjazd {
    od: f64,
    skad: f32,
    dokad: f32,
    teraz: f32,
}

/// Gdzie na ekranie leży zdjęcie.
#[derive(Clone, Copy)]
pub struct Miejsce {
    /// Zdjęcie ułożone prosto. Kadr to jego ułamki, także wtedy, gdy klient je obrócił.
    pub obraz: Prostokat,
    /// Tyle zajmuje razem z obrotem.
    pub calosc: Prostokat,
    /// Tę część widać. Przy pełnym kadrze może to być sam kawałek zdjęcia.
    pub widac: Prostokat,
    /// Odbitka z białymi paskami, gdy zdjęcie ma być na niej całe.
    pub kartka: Option<Prostokat>,
}

/// Klient ogląda zamówienie, zanim je wyśle.
pub struct Sprawdzanie {
    /// Papier, którego odbitki widać. `None`: wszystkie, jeden papier po drugim.
    pub tylko: Option<Kanal>,
    pub usuniete: Usuniete,
    lista: MiejsceNaLiscie,
}

/// Gdzie była lista zdjęć, gdy klient przeszedł do sprawdzania.
struct MiejsceNaLiscie {
    format: usize,
    przewiniecie: f32,
    /// Zdjęcie na górze ekranu i jego odległość od krawędzi. `None`: widać było foldery.
    zdjecie: Option<(ZdjecieId, f32)>,
    pole: Bounds<Pixels>,
}

pub enum Wiadomosc {
    Nosniki(nosniki::Zmiana),
    Porcja(u32, Vec<Plik>),
    KoniecListy(u32, std::io::Result<()>),
    /// I ile zdjęć jeszcze na to czeka.
    Poznane(u32, Poznane, usize),
    Podglad(Wynik),
    /// Przybyła kopia wybranego zdjęcia.
    Skopiowano,
    /// Tyle pozycji zlecenia jest już przygotowanych.
    Postep(u32, usize),
    Wyslane(u32, Result<u16, zlecenia::Blad>),
}

pub struct Kiosk {
    pub produkty: Vec<Produkt>,
    pub ekran: Ekran,
    pub okno: Option<Okno>,
    /// Podpowiedź na dole jest wyróżniona, bo klient nacisnął przycisk, który jeszcze nie działa.
    pub uwaga: bool,
    /// Które to z kolei wyróżnienie. Starsze nie gasi nowszego.
    nr_uwagi: u32,

    pub nosniki: Vec<Nosnik>,
    /// Podłączone telefony, które trzeba odblokować, żeby pokazały zdjęcia.
    pub czekajace_telefony: Vec<String>,
    pub nosnik: Option<Nosnik>,
    pub odlaczony: bool,

    /// Włożony w trakcie zlecenia, czeka na odpowiedź klienta.
    pub czeka: Option<Nosnik>,
    folder_odlozonych: PathBuf,
    /// Znalezione dla tego nośnika i czas od odłożenia.
    pub odlozone: Option<(Odlozone, Duration)>,
    /// Pozycje wracającego zlecenia, których zdjęć lista jeszcze nie podała.
    do_przywrocenia: HashMap<(String, u64), Vec<Zapisana>>,
    przywrocone: bool,
    /// Zapisuje zamówienie po każdej zmianie, na wypadek braku prądu.
    zapis: Zapis,
    pub kopie: Kopie,
    /// Co ostatnio dostały: wersja wyboru, papiery i miejsce nośnika.
    zapisane: (u64, Vec<Kanal>, PathBuf),
    /// Ile zamówionych zdjęć da się wydrukować bez nośnika i ile jest wszystkich. Liczone tylko
    /// wtedy, gdy klient to widzi.
    pub bez_nosnika: (usize, usize),

    sesja: u32,
    /// Przerywa wątki czytające ten nośnik.
    przerwij: Arc<AtomicBool>,
    /// Wspólne z wątkami, które zapisują zamówienie.
    pub zdjecia: Arc<Vec<Plik>>,
    /// Szerokość / wysokość każdego zdjęcia. Zero: jeszcze nieznana.
    pub proporcje: Vec<f32>,
    /// Dzień zrobienia każdego zdjęcia. Policzony raz, bo filtr i podpisy pytają o niego ciągle.
    dni: Vec<Option<Dzien>>,
    /// Skąd jest każde zdjęcie. Też policzone raz.
    zrodla: Vec<Zrodlo>,
    /// Miejsce na ekranie -> numer zdjęcia. Kopie stoją zaraz za oryginałem.
    pub kolejnosc: Vec<ZdjecieId>,
    /// Papier każdego miejsca na liście. Tylko przy sprawdzaniu, gdzie to samo zdjęcie stoi
    /// osobno w każdym formacie. Poza nim puste: wszystkie miejsca mają format z `kanal`.
    papiery: Vec<Kanal>,
    pub sprawdzanie: Option<Sprawdzanie>,
    pub przegladanie: Przegladanie,
    /// Wszystkie zdjęcia i foldery pamiętają swoją kolejność osobno.
    kolejnosc_wszystkich: Kolejnosc,
    kolejnosc_w_folderze: Kolejnosc,
    pub filtr: Filtr,
    /// Widać tylko tę grupę zdjęć z telefonu. `None`: wszystkie.
    pub zrodlo: Option<Zrodlo>,
    /// Filtr zmieniany w otwartym oknie.
    pub szkic: Szkic,
    /// Miesiące, gdy zdjęcia są ułożone wg dat. Przy sprawdzaniu papiery.
    pub grupy: Vec<Grupa>,
    /// Nazwy kolejnych folderów od nośnika do tego, który widać. Bez litery dysku, bo ten sam
    /// pendrive może wrócić pod inną.
    pub otwarty: Vec<OsString>,
    /// Przewinięcie w każdym folderze powyżej otwartego. Powrót trafia w to samo miejsce.
    wyzej: Vec<f32>,
    /// Co jest w otwartym folderze. Puste, gdy widać wszystkie zdjęcia.
    pub zawartosc: Zawartosc,
    /// Układ folderów nad zdjęciami.
    pub kafle: Kafle,
    pub lista_gotowa: bool,
    pub blad_listy: Option<String>,

    /// Widać kolumnę z zamówieniem. Schowana oddaje miejsce zdjęciom.
    pub zamowienie: bool,
    /// Klient sam schował albo przywrócił kolumnę, więc program już o niej nie decyduje.
    zamowienie_klienta: bool,
    pub widok_formatow: WidokFormatow,
    pub odbitki: Odbitki,
    pub formaty: Vec<Kanal>,
    pub format: usize,
    pub wybor: Wybor,
    /// Jedyne zdjęcie, którego ramkę można przesuwać bez przytrzymania. Ma pod sobą narzędzia.
    aktywne: Option<ZdjecieId>,
    /// `Some`: tryb zaznaczania. Dotknięcie zdjęcia zaznacza je do edycji, a nie do druku.
    pub zaznaczenie: Option<Zaznaczenie>,
    pub edycja: Edycja,
    pub do_druku: DoDruku,
    pub klawiatura: Klawiatura,
    pub sztuki_dla: SztukiDla,

    pub gesty: Gesty,
    palce_listy: HashSet<u32>,
    pub przewiniecie: f32,
    ostatnia_klatka: (f64, f32),
    podjazd: Option<Podjazd>,
    pub wielkosc: usize,
    zapas_skali: f32,
    /// Zdjęcie, którego trzyma się zmiana wielkości, i przewinięcie zaraz po niej.
    /// Dzięki temu kilka stopni z rzędu nie gubi zdjęcia po drodze.
    trzymane: Option<((ZdjecieId, Kanal), f32)>,
    /// Układ ostatniej narysowanej klatki. Palec trafia w to, co klient widzi.
    pub siatka: Siatka,
    siatka_dla: (f32, f32),
    /// Tyle zdjęć nie ma jeszcze znanych proporcji i od kiedy je czytamy.
    do_poznania: usize,
    mierzy_od: f64,
    /// Od kiedy na układ czekają nowo poznane proporcje.
    nowe_proporcje: Option<f64>,
    /// Pliki PDF, których strony program już zna, i od kiedy czekają te, których nie ma na liście.
    rozlozone: HashSet<ZdjecieId>,
    nowe_strony: Vec<Strony>,
    strony_od: f64,
    /// Z któregoś PDF widać tylko początek.
    pub ucieto_pdf: bool,
    /// Miejsce listy w oknie, ustalane przy rysowaniu.
    pub pole_listy: Rc<Cell<Bounds<Pixels>>>,
    /// Miejsce na zdjęcie powiększone na cały ekran.
    pub pole_powiekszenia: Rc<Cell<Bounds<Pixels>>>,
    /// Trzy kropki na pełnym ekranie. Przy nich otwiera się menu.
    pub pole_kropek: Rc<Cell<Bounds<Pixels>>>,
    /// Zamówienie zdjęcia sprzed wejścia na pełny ekran. Wraca, gdy klient porzuci zmiany.
    przed_powiekszeniem: Option<Pozycja>,
    /// Przy pełnym kadrze widać całe zdjęcie i ramkę bez proporcji zamiast gotowej odbitki.
    przycinanie: bool,
    /// Kąt pod palcem przed zaokrągleniem. Bez niego wolny ruch podziałką nic by nie zmieniał.
    kat_pod_palcem: Option<f32>,

    /// `None`: wersja próbna, kiosk nie ma jeszcze konta ani numeracji zleceń.
    pub wysylka: Option<Arc<Wysylka>>,
    przerwij_wysylke: Arc<AtomicBool>,
    /// Przygotowane pozycje i wszystkie.
    pub postep: (usize, usize),
    pub niepowodzenie: Option<zlecenia::Blad>,
    pub numer_zlecenia: u16,

    pub podglady: Podglady,
    pub kanal: async_channel::Sender<Wiadomosc>,
    pub pomiar: Option<Pomiar>,
}

impl Kiosk {
    pub fn nowy(
        produkty: Vec<Produkt>,
        podglady: Podglady,
        kanal: async_channel::Sender<Wiadomosc>,
        folder_odlozonych: PathBuf,
        kopie: Kopie,
        wysylka: Option<Wysylka>,
        pomiar: Option<Pomiar>,
    ) -> Self {
        Self {
            zapis: Zapis::nowy(folder_odlozonych.clone(), kopie.clone()),
            kopie,
            zapisane: Default::default(),
            bez_nosnika: (0, 0),
            produkty,
            ekran: Ekran::Start,
            okno: None,
            uwaga: false,
            nr_uwagi: 0,
            nosniki: Vec::new(),
            czekajace_telefony: Vec::new(),
            nosnik: None,
            odlaczony: false,
            czeka: None,
            folder_odlozonych,
            odlozone: None,
            do_przywrocenia: HashMap::new(),
            przywrocone: false,
            sesja: 0,
            przerwij: Arc::default(),
            zdjecia: Arc::default(),
            proporcje: Vec::new(),
            dni: Vec::new(),
            zrodla: Vec::new(),
            kolejnosc: Vec::new(),
            papiery: Vec::new(),
            sprawdzanie: None,
            przegladanie: Przegladanie::Wszystkie,
            kolejnosc_wszystkich: Kolejnosc::NAJNOWSZE,
            kolejnosc_w_folderze: Kolejnosc::NAZWY,
            filtr: Filtr::default(),
            zrodlo: None,
            szkic: Szkic::default(),
            grupy: Vec::new(),
            otwarty: Vec::new(),
            wyzej: Vec::new(),
            zawartosc: Zawartosc::default(),
            kafle: Kafle::default(),
            lista_gotowa: false,
            blad_listy: None,
            zamowienie: true,
            zamowienie_klienta: false,
            widok_formatow: WidokFormatow::Lista,
            odbitki: Odbitki::default(),
            formaty: Vec::new(),
            format: 0,
            wybor: Wybor::default(),
            aktywne: None,
            zaznaczenie: None,
            edycja: Edycja::default(),
            do_druku: DoDruku::default(),
            klawiatura: Klawiatura::nowa(Uklad::Cyfry, "", 0),
            sztuki_dla: SztukiDla::Aktywnego,
            gesty: Gesty::default(),
            palce_listy: HashSet::new(),
            przewiniecie: 0.0,
            ostatnia_klatka: (0.0, 0.0),
            podjazd: None,
            wielkosc: WIELKOSC_NA_START,
            zapas_skali: 1.0,
            trzymane: None,
            siatka: Siatka::default(),
            siatka_dla: (0.0, 0.0),
            do_poznania: 0,
            mierzy_od: 0.0,
            nowe_proporcje: None,
            rozlozone: HashSet::new(),
            nowe_strony: Vec::new(),
            strony_od: 0.0,
            ucieto_pdf: false,
            pole_listy: Rc::default(),
            pole_powiekszenia: Rc::default(),
            pole_kropek: Rc::default(),
            przed_powiekszeniem: None,
            przycinanie: false,
            kat_pod_palcem: None,
            wysylka: wysylka.map(Arc::new),
            przerwij_wysylke: Arc::default(),
            postep: (0, 0),
            niepowodzenie: None,
            numer_zlecenia: 0,
            podglady,
            kanal,
            pomiar,
        }
    }

    // ---- nośnik i lista zdjęć

    pub fn wiadomosc(&mut self, w: Wiadomosc, window: &mut Window, cx: &mut Context<Self>) {
        match w {
            Wiadomosc::Nosniki(zmiana) => self.nowe_nosniki(zmiana, window, cx),
            Wiadomosc::Porcja(sesja, pliki) if sesja == self.sesja => {
                let od = self.zdjecia.len();
                self.dni.extend(pliki.iter().map(|p| nosniki::dzien(p.zmieniony)));
                let korzen = self.nosnik.as_ref().map_or(Path::new(""), |n| &n.sciezka);
                let zrodlo = |p: &Plik| Zrodlo::ze_sciezki(p.sciezka.strip_prefix(korzen).unwrap_or(&p.sciezka));
                self.zrodla.extend(pliki.iter().map(zrodlo));
                Arc::make_mut(&mut self.zdjecia).extend(pliki);
                self.proporcje.resize(self.zdjecia.len(), 0.0);
                self.dopasuj_przywracane(od);
                // Sprawdzane zamówienie nie zależy od tego, co jeszcze jest na nośniku.
                if self.sprawdzanie.is_none() {
                    self.posortuj();
                }
            }
            Wiadomosc::KoniecListy(sesja, wynik) if sesja == self.sesja => {
                self.lista_gotowa = true;
                self.blad_listy = wynik.err().map(|e| e.to_string());
                if let Some(p) = &mut self.pomiar {
                    p.lista(self.zdjecia.len());
                }
                self.mierz();
            }
            Wiadomosc::Poznane(sesja, znane, zostalo) if sesja == self.sesja => {
                self.do_poznania = zostalo;
                znane.proporcje.into_iter().for_each(|(id, p)| self.poznaj_proporcje(id, p));
                for strony in znane.strony {
                    self.poznaj_strony(strony);
                }
            }
            Wiadomosc::Podglad(wynik) => {
                if let Some((id, p)) = self.podglady.przyjmij(wynik, window, cx) {
                    self.poznaj_proporcje(id, p);
                }
            }
            // Kopii przybywa kilka na sekundę. Ekran rysuje się od nowa tylko wtedy, gdy ją pokazuje.
            Wiadomosc::Skopiowano if self.widac_kopie() => self.policz_kopie(),
            Wiadomosc::Skopiowano => return,
            // Wątki kończą w dowolnej kolejności, a licznik ma tylko rosnąć.
            Wiadomosc::Postep(sesja, gotowe) if sesja == self.sesja => self.postep.0 = self.postep.0.max(gotowe),
            Wiadomosc::Wyslane(sesja, wynik) if sesja == self.sesja => self.po_wyslaniu(wynik),
            Wiadomosc::Porcja(..)
            | Wiadomosc::KoniecListy(..)
            | Wiadomosc::Poznane(..)
            | Wiadomosc::Postep(..)
            | Wiadomosc::Wyslane(..) => {}
        }
        cx.notify();
    }

    fn nowe_nosniki(&mut self, zmiana: nosniki::Zmiana, window: &mut Window, cx: &mut Context<Self>) {
        let nosniki::Zmiana { nosniki: lista, czekaja, mut wlozony } = zmiana;
        self.czekajace_telefony = czekaja;
        if self.pomiar.as_ref().is_some_and(|p| p.czeka())
            && let Some(telefon) = lista.iter().find(|n| n.rodzaj == Rodzaj::Telefon)
        {
            self.zacznij_pomiar(telefon.clone(), window, cx);
        }
        let mut od_nowa = None;
        if let Some(moj) = self.nosnik.clone().filter(|n| n.rodzaj != Rodzaj::Folder) {
            // Ten sam pendrive w innym gnieździe może dostać inną literę.
            let teraz = lista.iter().find(|n| **n == moj).or_else(|| lista.iter().find(|n| n.ten_sam(&moj)));
            if let Some(teraz) = teraz {
                if self.odlaczony {
                    self.przenies(&moj, teraz.clone());
                    self.podglady.ponow_nieczytelne();
                    // Wyjęty, zanim powstała lista: nie ma czego zachować, czytamy jeszcze raz.
                    od_nowa = self.blad_listy.is_some().then(|| teraz.clone());
                    if self.lista_gotowa {
                        self.mierz();
                    }
                }
                if wlozony.as_ref() == Some(teraz) {
                    wlozony = None;
                }
            }
            self.odlaczony = teraz.is_none();
            self.kopie.odlaczony(self.odlaczony);
            self.policz_kopie();
            if !self.odlaczony && self.okno == Some(Okno::BrakujeZdjec) {
                // Na to okno czekało. Reszta zdjęć przeczyta się przy wysyłaniu.
                self.okno = Some(Okno::Podsumowanie);
            }
        }
        if self.czeka.as_ref().is_some_and(|n| !lista.contains(n)) {
            self.czeka = None;
            if matches!(self.okno, Some(Okno::NoweZlecenie | Okno::NieOdlozono)) {
                self.okno = None;
            }
        }
        self.nosniki.retain(|n| n.rodzaj == Rodzaj::Folder);
        self.nosniki.extend(lista);
        if matches!(self.okno, Some(Okno::Wysylanie | Okno::Wyslane)) {
            // Najpierw klient musi zobaczyć, co się stało z jego zleceniem.
            self.czeka = wlozony.or(self.czeka.take());
        } else if let Some(moj) = od_nowa {
            // Klient mógł już coś wybrać. Program zapyta, czy do tego wrócić.
            _ = self.odloz();
            self.otworz(moj, window, cx);
        } else if let Some(nowy) = wlozony
            && self.pomiar.is_none()
        {
            let nic_do_stracenia = self.odlaczony && self.wybor.pozycje().next().is_none();
            if self.ekran == Ekran::Start || nic_do_stracenia {
                self.otworz(nowy, window, cx);
            } else {
                self.czeka = Some(nowy);
                self.okno = Some(Okno::NoweZlecenie);
            }
        }
    }

    pub fn zacznij_pomiar(&mut self, nosnik: Nosnik, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pomiar) = &mut self.pomiar else { return };
        pomiar.zacznij();
        self.otworz(nosnik, window, cx);
        let pierwszy = self.produkty.iter().find(|p| p.format == "10x15").unwrap_or(&self.produkty[0]);
        self.formaty = vec![pierwszy.kanal];
        self.ekran = Ekran::Zdjecia;
    }

    fn przenies(&mut self, skad: &Nosnik, dokad: Nosnik) {
        if skad.sciezka != dokad.sciezka {
            for plik in Arc::make_mut(&mut self.zdjecia) {
                if let Ok(reszta) = plik.sciezka.strip_prefix(&skad.sciezka) {
                    plik.sciezka = dokad.sciezka.join(reszta);
                }
            }
        }
        self.nosnik = Some(dokad);
    }

    pub fn otworz(&mut self, nosnik: Nosnik, window: &mut Window, cx: &mut Context<Self>) {
        self.wyczysc(window, cx);
        if self.pomiar.is_none() {
            self.odlozone = odlozone::wczytaj(&self.folder_odlozonych, &nosnik);
        }
        self.okno = self.odlozone.is_some().then_some(Okno::Przywrocic);
        let przerwij = self.przerwij.clone();
        let (sesja, korzen, kanal) = (self.sesja, nosnik.sciezka.clone(), self.kanal.clone());
        std::thread::spawn(move || {
            let porcja = |p| _ = kanal.send_blocking(Wiadomosc::Porcja(sesja, p));
            let wynik = nosniki::czytaj_liste(&korzen, &przerwij, porcja).map(drop);
            _ = kanal.send_blocking(Wiadomosc::KoniecListy(sesja, wynik));
        });
        self.kopie.ustaw_nosnik(Some(nosnik.clone()));
        self.nosnik = Some(nosnik);
        self.ekran = Ekran::Format;
        cx.notify();
    }

    /// Koniec zlecenia: następny klient nie może zobaczyć niczego po poprzednim.
    fn wyczysc(&mut self, window: &mut Window, cx: &mut App) {
        self.przerwij.store(true, Ordering::Relaxed);
        self.przerwij = Arc::default();
        self.sesja += 1;
        self.podglady.zacznij_od_nowa(window, cx);
        self.kopie.ustaw_nosnik(None);
        if let Some(nosnik) = self.nosnik.take() {
            self.zapis.usun(nosnik);
        }
        self.zapisane = Default::default();
        self.bez_nosnika = (0, 0);
        self.zdjecia = Arc::default();
        self.proporcje.clear();
        self.dni.clear();
        self.zrodla.clear();
        self.nowe_proporcje = None;
        self.rozlozone.clear();
        self.nowe_strony.clear();
        self.ucieto_pdf = false;
        self.do_poznania = 0;
        self.kolejnosc.clear();
        self.papiery.clear();
        self.sprawdzanie = None;
        self.trzymane = None;
        self.siatka = Siatka::default();
        self.czeka = None;
        self.odlozone = None;
        self.do_przywrocenia.clear();
        self.przywrocone = false;
        self.przegladanie = Przegladanie::Wszystkie;
        self.kolejnosc_wszystkich = Kolejnosc::NAJNOWSZE;
        self.kolejnosc_w_folderze = Kolejnosc::NAZWY;
        self.filtr = Filtr::default();
        self.zrodlo = None;
        self.szkic = Szkic::default();
        self.grupy.clear();
        self.otwarty.clear();
        self.wyzej.clear();
        self.zawartosc = Zawartosc::default();
        self.kafle = Kafle::default();
        self.lista_gotowa = false;
        self.blad_listy = None;
        self.odlaczony = false;
        self.zamowienie = true;
        self.zamowienie_klienta = false;
        self.widok_formatow = WidokFormatow::Lista;
        self.odbitki.zacznij_od_nowa();
        self.formaty.clear();
        self.format = 0;
        self.wybor.wyczysc();
        self.aktywne = None;
        self.zaznaczenie = None;
        self.edycja = Edycja::default();
        self.do_druku = DoDruku::default();
        self.przed_powiekszeniem = None;
        self.przycinanie = false;
        self.zapomnij_palce();
        self.przewiniecie = 0.0;
        self.wielkosc = WIELKOSC_NA_START;
    }

    /// Rozpoczęty gest dotyczył tego, czego już nie ma na ekranie.
    pub fn zapomnij_palce(&mut self) {
        self.gesty = Gesty::default();
        self.palce_listy.clear();
        self.kat_pod_palcem = None;
    }

    pub fn przejdz(&mut self, ekran: Ekran, cx: &mut Context<Self>) {
        // Przy jednym papierze w kolumnie nie ma czego wybierać, więc miejsce dostają zdjęcia.
        // Potem kolumna nie zmienia się sama, także gdy na liście dojdzie drugi papier.
        if !self.zamowienie_klienta && [self.ekran, ekran].contains(&Ekran::Format) {
            self.zamowienie = ekran == Ekran::Format || self.formaty.len() > 1;
        }
        self.ekran = ekran;
        self.uwaga = false;
        self.zapomnij_palce();
        if ekran == Ekran::Format {
            self.zaznaczenie = None;
        }
        if ekran == Ekran::Zdjecia && self.wybor.kopie().next().is_some() {
            // Kopie zamówione tylko na papierze, z którego klient zrezygnował, znikają z listy.
            self.posortuj();
        }
        cx.notify();
    }

    pub fn przelacz_zamowienie(&mut self, cx: &mut Context<Self>) {
        self.zamowienie = !self.zamowienie;
        self.zamowienie_klienta = true;
        // Zdjęcia zmieniają miejsca, więc rozpoczęty gest trafiłby w inne.
        self.zapomnij_palce();
        cx.notify();
    }

    fn zakoncz(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Klient sam skończył to zlecenie, więc jego odłożona kopia też jest zbędna.
        if let Some(nosnik) = self.nosnik.as_ref().filter(|_| self.przywrocone) {
            odlozone::usun(&self.folder_odlozonych, nosnik);
        }
        let nastepny = self.czeka.take();
        self.wyczysc(window, cx);
        self.okno = None;
        self.ekran = Ekran::Start;
        if let Some(nosnik) = nastepny {
            self.otworz(nosnik, window, cx);
        }
        cx.notify();
    }

    // ---- wysyłanie

    /// Lista nie doszła jeszcze do wszystkich zdjęć z odłożonego zlecenia, więc wysłałaby część.
    pub fn przywracanie(&self) -> bool {
        !self.do_przywrocenia.is_empty() && (!self.lista_gotowa || self.czeka_na_strony())
    }

    /// Strony PDF trafiają na listę dopiero po przeczytaniu pliku.
    fn czeka_na_strony(&self) -> bool {
        let strona = |(sciezka, _): &(String, u64)| sciezka.contains(nosniki::STRONA);
        let czekaja = self.do_poznania > 0 || !self.nowe_strony.is_empty();
        czekaja && !self.odlaczony && self.do_przywrocenia.keys().any(strona)
    }

    fn wyslij(&mut self, wysylka: Arc<Wysylka>) {
        let produkty = self.wybrane_produkty();
        let pozycja = |(id, kanal, p): (ZdjecieId, Kanal, &Pozycja)| {
            // Pozycje w formacie, z którego klient zrezygnował, nie są liczone ani wysyłane.
            let produkt = produkty.iter().find(|x| x.kanal == kanal)?;
            let plik = &self.zdjecia[plik(id)];
            let (dluzszy, krotszy) = produkt.piksele();
            Some(zlecenia::Pozycja {
                plik: plik.sciezka.clone(),
                rozmiar: plik.rozmiar,
                zmieniony: plik.zmieniony,
                kanal,
                tiraz: produkt.tiraz,
                odbitka: obraz::Odbitka { dluzszy, krotszy, jakosc: produkt.jakosc_jpg },
                sztuki: p.sztuki,
                kadr: p.kadrowanie(),
                obrobka: p.obrobka,
            })
        };
        let mut pozycje: Vec<_> = self.wybor.pozycje().collect();
        // Laborant dostaje kopie obok ich oryginału.
        pozycje.sort_by_key(|&(id, kanal, _)| (plik(id), id, kanal));
        let pozycje: Vec<_> = pozycje.into_iter().filter_map(pozycja).collect();
        self.przerwij_wysylke = Arc::default();
        self.postep = (0, pozycje.len());
        self.niepowodzenie = None;
        self.okno = Some(Okno::Wysylanie);
        // Wysyłanie samo czyta to, czego jeszcze nie skopiowano. Dwa odczyty by sobie przeszkadzały.
        self.kopie.wstrzymaj(true);
        self.policz_kopie();
        let (sesja, kanal, przerwij) = (self.sesja, self.kanal.clone(), self.przerwij_wysylke.clone());
        std::thread::spawn(move || {
            let postep = |gotowe| _ = kanal.send_blocking(Wiadomosc::Postep(sesja, gotowe));
            let wynik = wysylka.wyslij(&pozycje, &przerwij, postep);
            _ = kanal.send_blocking(Wiadomosc::Wyslane(sesja, wynik));
        });
    }

    pub fn przerywanie(&self) -> bool {
        self.przerwij_wysylke.load(Ordering::Relaxed)
    }

    fn po_wyslaniu(&mut self, wynik: Result<u16, zlecenia::Blad>) {
        self.kopie.wstrzymaj(wynik.is_ok());
        self.okno = match wynik {
            Ok(numer) => {
                // Odłożona kopia zniknęłaby dopiero po „Zakończ”. Do tego czasu klient mógłby
                // wyjąć nośnik, włożyć go znowu i zamówić to samo drugi raz.
                if let Some(nosnik) = self.nosnik.as_ref().filter(|_| self.przywrocone) {
                    odlozone::usun(&self.folder_odlozonych, nosnik);
                }
                if let Some(nosnik) = &self.nosnik {
                    self.zapis.usun(nosnik.clone());
                }
                self.numer_zlecenia = numer;
                Some(Okno::Wyslane)
            }
            Err(zlecenia::Blad::Przerwane) => self.pytanie_o_nowe(),
            Err(powod) => {
                self.niepowodzenie = Some(powod);
                Some(Okno::NieWyslano)
            }
        };
    }

    /// Nośnik włożony w trakcie wysyłania poczekał, aż klient skończy.
    fn pytanie_o_nowe(&self) -> Option<Okno> {
        self.czeka.is_some().then_some(Okno::NoweZlecenie)
    }

    /// Zdjęcia, których nie da się wydrukować.
    pub fn zle_zdjecia(&self) -> &[PathBuf] {
        match &self.niepowodzenie {
            Some(zlecenia::Blad::Zdjecia(pliki)) => pliki,
            _ => &[],
        }
    }

    fn usun_zle_zdjecia(&mut self) {
        let zle: HashSet<_> = self.zle_zdjecia().iter().cloned().collect();
        self.usun_z_zamowienia(|sciezka| zle.contains(sciezka));
    }

    /// Zabiera zdjęcia z zamówienia i pokazuje podsumowanie z nową ceną.
    fn usun_z_zamowienia(&mut self, zbedne: impl Fn(&Path) -> bool) {
        let usuwane: Vec<_> = self.wybor.pozycje().filter(|p| zbedne(&self.zdjecia[plik(p.0)].sciezka)).collect();
        let usuwane: Vec<_> = usuwane.into_iter().map(|(id, kanal, p)| (id, kanal, -(p.sztuki as i32))).collect();
        usuwane.into_iter().for_each(|(id, kanal, zmiana)| self.wybor.zmien_sztuki(id, kanal, zmiana));
        self.niepowodzenie = None;
        self.aktywne = None;
        self.posortuj();
        let zostalo = self.wybor.suma(&self.wybrane_produkty()).sztuki > 0;
        self.okno = if zostalo { Some(Okno::Podsumowanie) } else { self.pytanie_o_nowe() };
    }

    pub fn zwroc_uwage(&mut self, cx: &mut Context<Self>) {
        self.uwaga = true;
        self.nr_uwagi += 1;
        let nr = self.nr_uwagi;
        cx.spawn(async move |kiosk, cx| {
            cx.background_executor().timer(UWAGA).await;
            _ = kiosk.update(cx, |k, cx| {
                if k.nr_uwagi == nr {
                    k.uwaga = false;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    // ---- pytania i odkładanie zlecenia

    /// Lewy przycisk okna. Zamówienie zostaje takie, jakie było, zanim okno zapytało.
    pub fn okno_zostan(&mut self, cx: &mut Context<Self>) {
        match self.okno.take() {
            // Okno zniknie, gdy wątek naprawdę skończy. Mógł już zdążyć zapisać zlecenie.
            Some(Okno::Wysylanie) => {
                self.przerwij_wysylke.store(true, Ordering::Relaxed);
                self.okno = Some(Okno::Wysylanie);
            }
            Some(Okno::NieWyslano | Okno::BrakujeZdjec) => self.okno = self.pytanie_o_nowe(),
            Some(Okno::NoweZlecenie | Okno::NieOdlozono) => {
                self.czeka = None;
                // Pytanie, które przerwało włożenie nośnika.
                self.okno = self.odlozone.is_some().then_some(Okno::Przywrocic);
            }
            // Odłożone zlecenie zostaje na dysku do końca swoich 24 godzin.
            Some(Okno::Przywrocic) => self.odlozone = None,
            Some(Okno::Sztuki) => self.okno = self.okno_przed_sztukami(),
            Some(Okno::Edycja) => self.porzuc_edycje(),
            Some(Okno::InnyFormat) => self.okno = Some(Okno::Edycja),
            Some(Okno::ZapisacZmiany) => self.porzuc_powiekszenie(cx),
            Some(
                Okno::Filtr
                | Okno::Zrodlo
                | Okno::Kolejnosc
                | Okno::Opcje
                | Okno::OpcjeEdycji
                | Okno::DrukujWszystkie
                | Okno::CzyZakonczyc
                | Okno::Podsumowanie
                | Okno::Wyslane,
            )
            | None => {}
        }
        cx.notify();
    }

    /// Prawy przycisk okna.
    pub fn okno_dalej(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.okno {
            Some(Okno::Filtr) => self.zatwierdz_filtr(),
            Some(Okno::Sztuki) => self.zatwierdz_sztuki(),
            Some(Okno::Edycja) => self.zatwierdz_edycje(),
            Some(Okno::InnyFormat) => self.zmien_format_zaznaczonych(),
            Some(Okno::DrukujWszystkie) => self.drukuj_wszystkie(),
            Some(Okno::NieWyslano) if !self.zle_zdjecia().is_empty() => self.usun_zle_zdjecia(),
            Some(Okno::BrakujeZdjec) => self.usun_z_zamowienia(|sciezka| !nosniki::ma_kopie(sciezka)),
            Some(Okno::Podsumowanie | Okno::NieWyslano) if let Some(wysylka) = self.wysylka.clone() => {
                self.policz_kopie();
                if self.odlaczony && self.bez_nosnika.0 < self.bez_nosnika.1 {
                    self.okno = Some(Okno::BrakujeZdjec);
                } else {
                    self.wyslij(wysylka);
                }
            }
            Some(Okno::CzyZakonczyc | Okno::Podsumowanie | Okno::Wyslane) => self.zakoncz(window, cx),
            Some(Okno::NoweZlecenie) if self.odloz().is_err() => self.okno = Some(Okno::NieOdlozono),
            Some(Okno::NoweZlecenie | Okno::NieOdlozono) => {
                self.okno = None;
                if let Some(nowy) = self.czeka.take() {
                    self.otworz(nowy, window, cx);
                }
            }
            Some(Okno::Przywrocic) => self.przywroc(cx),
            Some(Okno::ZapisacZmiany) => self.zapisz_powiekszenie(cx),
            Some(
                Okno::Zrodlo
                | Okno::Kolejnosc
                | Okno::Opcje
                | Okno::OpcjeEdycji
                | Okno::Wysylanie
                | Okno::NieWyslano,
            )
            | None => {}
        }
        cx.notify();
    }

    /// Zapisuje obecny wybór na 24 godziny. Bez wybranych zdjęć nie ma czego odkładać.
    fn odloz(&self) -> std::io::Result<()> {
        let Some(zamowienie) = self.zamowienie_teraz() else { return Ok(()) };
        let zlecenie = zamowienie.do_zapisu();
        if zlecenie.pozycje.is_empty() {
            return Ok(());
        }
        odlozone::zapisz(&self.folder_odlozonych, &zamowienie.nosnik, &zlecenie)
    }

    fn zamowienie_teraz(&self) -> Option<Zamowienie> {
        Some(Zamowienie {
            nosnik: self.nosnik.clone()?,
            formaty: self.formaty.clone(),
            wybor: self.wybor.clone(),
            zdjecia: self.zdjecia.clone(),
            // Zdjęcia z przywracanego zlecenia, do których lista jeszcze nie doszła.
            czekaja: self.do_przywrocenia.values().flatten().cloned().collect(),
        })
    }

    /// Raz na klatkę: każda zmiana zamówienia od razu trafia do wątków, które zapisują je na
    /// dysku i kopiują zdjęcia. Ruch ramki dopiero po puszczeniu palca.
    pub fn pilnuj_zamowienia(&mut self) {
        let Some(nosnik) = &self.nosnik else { return };
        if self.pomiar.as_ref().is_some_and(|p| !p.z_kopiami()) {
            return;
        }
        let (wersja, formaty, miejsce) = &self.zapisane;
        let bez_zmian = *wersja == self.wybor.wersja() && *formaty == self.formaty && *miejsce == nosnik.sciezka;
        // Po wysłaniu nie ma już czego pilnować. Zapisane jeszcze raz wróciłoby jako nowe.
        if bez_zmian || self.gesty.zajete() || matches!(self.okno, Some(Okno::Wysylanie | Okno::Wyslane)) {
            return;
        }
        self.zapisane = (self.wybor.wersja(), self.formaty.clone(), nosnik.sciezka.clone());
        if let Some(zamowienie) = self.zamowienie_teraz().map(Arc::new) {
            self.kopie.zamowienie(zamowienie.clone());
            self.zapis.zapisz(zamowienie);
        }
    }

    /// Klient czyta właśnie, czy może obejść się bez nośnika.
    fn widac_kopie(&self) -> bool {
        self.odlaczony || self.okno == Some(Okno::Wysylanie)
    }

    fn policz_kopie(&mut self) {
        if !self.widac_kopie() {
            return;
        }
        let zamowione = self.wybor.pozycje().filter(|(_, kanal, _)| self.formaty.contains(kanal));
        let pliki: HashSet<_> = zamowione.map(|(id, ..)| plik(id)).collect();
        let z_kopia = pliki.iter().filter(|&&nr| nosniki::ma_kopie(&self.zdjecia[nr].sciezka)).count();
        self.bez_nosnika = (z_kopia, pliki.len());
    }

    /// Po czym poznać to samo zdjęcie po ponownym włożeniu nośnika.
    fn znak_pliku(&self, id: ZdjecieId) -> (String, u64) {
        let opis = &self.zdjecia[plik(id)];
        match &self.nosnik {
            Some(nosnik) => odlozone::znak_pliku(nosnik, opis),
            None => (opis.sciezka.to_string_lossy().into_owned(), opis.rozmiar),
        }
    }

    fn przywroc(&mut self, cx: &mut Context<Self>) {
        self.okno = None;
        let Some((zlecenie, _)) = self.odlozone.take() else { return };
        // Od odłożenia zlecenia lista produktów mogła się zmienić.
        let jest = |kanal: &Kanal| self.produkty.iter().any(|p| p.kanal == *kanal);
        self.formaty = zlecenie.formaty.into_iter().filter(jest).take(NAJWIECEJ_FORMATOW).collect();
        self.format = 0;
        for z in zlecenie.pozycje.into_iter().filter(|z| jest(&z.kanal)) {
            self.do_przywrocenia.entry(z.plik.clone()).or_default().push(z);
        }
        self.przywrocone = true;
        self.dopasuj_przywracane(0);
        self.posortuj();
        if !self.formaty.is_empty() {
            self.przejdz(Ekran::Zdjecia, cx);
        }
    }

    /// Wstawia odłożone pozycje dla zdjęć z listy, od numeru `od`.
    fn dopasuj_przywracane(&mut self, od: usize) {
        for id in od..self.zdjecia.len() {
            if self.do_przywrocenia.is_empty() {
                return;
            }
            let id = id as ZdjecieId;
            for z in self.do_przywrocenia.remove(&self.znak_pliku(id)).unwrap_or_default() {
                self.wybor.wstaw(kopia(id, z.kopia), z.kanal, z.pozycja);
            }
        }
    }

    /// Ile zdjęć z odłożonego zlecenia zniknęło z nośnika.
    pub fn brakuje(&self) -> usize {
        let juz_wiadomo = self.lista_gotowa && self.blad_listy.is_none() && !self.czeka_na_strony();
        if juz_wiadomo { self.do_przywrocenia.len() } else { 0 }
    }

    // ---- układ listy

    /// Najpierw zdjęcia z otwartego folderu, potem cała reszta nośnika.
    fn mierz(&mut self) {
        let caly_nosnik = 0..self.zdjecia.len() as ZdjecieId;
        let pdf = |id: &ZdjecieId| nosniki::to_pdf(&self.zdjecia[*id as usize].sciezka);
        let znane = |id: ZdjecieId| match self.proporcje[id as usize] {
            0.0 => false,
            // Podgląd zdradza kształt pierwszej strony, ale nie liczbę stron.
            _ => self.rozlozone.contains(&id) || !pdf(&id),
        };
        let mut znane: Vec<_> = caly_nosnik.clone().map(znane).collect();
        // Odłożone zlecenie czeka na strony, więc nie mogą być ostatnie.
        let pilne = caly_nosnik.clone().filter(|_| self.przywracanie()).filter(pdf);
        let kolejno = pilne.chain(self.kolejnosc.iter().map(|&id| oryginal(id))).chain(caly_nosnik);
        let nieznane = kolejno.filter(|&id| !std::mem::replace(&mut znane[id as usize], true));
        let nieznane: Vec<_> = nieznane.map(|id| (id, self.zdjecia[id as usize].sciezka.clone())).collect();
        (self.do_poznania, self.mierzy_od) = (nieznane.len(), teraz());
        let (sesja, kanal) = (self.sesja, self.kanal.clone());
        self.podglady.mierz(nieznane, move |znane, zostalo| {
            kanal.send_blocking(Wiadomosc::Poznane(sesja, znane, zostalo)).is_ok()
        });
    }

    /// Ile zdjęć ma już swoje miejsce na liście. `None`: wszystkie, nic się już nie przesunie.
    pub fn ladowanie(&self) -> Option<usize> {
        let trwa = self.do_poznania > 0 && !self.odlaczony && teraz() - self.mierzy_od > POKAZ_LADOWANIE;
        trwa.then(|| self.zdjecia.len() - self.do_poznania)
    }

    #[cfg(feature = "proby")]
    pub fn do_poznania(&self) -> usize {
        self.do_poznania
    }

    fn poznaj_proporcje(&mut self, id: ZdjecieId, proporcja: f32) {
        let stara = &mut self.proporcje[id as usize];
        if (*stara - proporcja).abs() > 0.005 {
            *stara = proporcja;
            self.nowe_proporcje.get_or_insert_with(teraz);
        }
    }

    fn poznaj_strony(&mut self, strony: Strony) {
        if !self.rozlozone.insert(strony.plik) {
            return;
        }
        self.ucieto_pdf |= strony.uciety;
        if !strony.dalsze.is_empty() {
            if self.nowe_strony.is_empty() {
                self.strony_od = teraz();
            }
            self.nowe_strony.push(strony);
        }
    }

    /// Dokłada do listy poznane strony PDF. Zdjęcia, które klient ogląda, zostają na miejscu.
    fn dolaz_strony(&mut self) {
        let od = self.zdjecia.len();
        for Strony { plik, dalsze, .. } in std::mem::take(&mut self.nowe_strony) {
            let pierwsza = self.zdjecia[plik as usize].clone();
            let (dzien, zrodlo) = (self.dni[plik as usize], self.zrodla[plik as usize]);
            for (nr, proporcja) in dalsze.into_iter().enumerate() {
                self.rozlozone.insert(self.zdjecia.len() as ZdjecieId);
                let sciezka = nosniki::strona_pdf(&pierwsza.sciezka, nr + 1);
                Arc::make_mut(&mut self.zdjecia).push(Plik { sciezka, ..pierwsza.clone() });
                self.proporcje.push(proporcja);
                self.dni.push(dzien);
                self.zrodla.push(zrodlo);
            }
        }
        self.dopasuj_przywracane(od);
        if self.sprawdzanie.is_none() {
            let widac = self.pierwsze_widoczne();
            self.posortuj();
            self.pokaz_tam_gdzie_bylo(widac);
        }
    }

    /// Zdjęcie na górze ekranu i jego odległość od krawędzi. `None`: widać foldery.
    fn pierwsze_widoczne(&self) -> Option<(ZdjecieId, f32)> {
        let gora = self.przewiniecie;
        let nr = self.siatka.widoczne(gora, self.wysokosc_listy()).next().filter(|_| gora >= self.kafle.wysokosc())?;
        Some((self.kolejnosc[nr], self.siatka.pole(nr).y - gora))
    }

    /// Na liście przybyło albo ubyło zdjęć, więc to samo może teraz leżeć gdzie indziej.
    fn pokaz_tam_gdzie_bylo(&mut self, zdjecie: Option<(ZdjecieId, f32)>) {
        let Some((id, gora)) = zdjecie else { return };
        let miejsce = |id| self.kolejnosc.iter().position(|&k| k == id);
        if let Some(nr) = miejsce(id).or_else(|| miejsce(oryginal(id))) {
            let najdalej = self.siatka.najdalej(self.wysokosc_listy());
            self.przewiniecie = (self.siatka.pole(nr).y - gora).clamp(0.0, najdalej);
        }
    }

    fn uloz(&mut self) {
        // Dopóki u góry widać foldery, one stoją w miejscu, a zdjęcia pod nimi mogą się przesunąć.
        let sa_foldery = self.przewiniecie < self.kafle.wysokosc();
        let kotwica = self.siatka.kotwica(self.przewiniecie).filter(|_| !sa_foldery);
        let proporcja = |&id: &ZdjecieId| match self.proporcje[plik(id)] {
            0.0 => NIEZNANA_PROPORCJA,
            znana => znana,
        };
        let proporcje: Vec<_> = self.kolejnosc.iter().map(proporcja).collect();
        let grupy: Vec<_> = self.grupy.iter().map(|g| g.miejsca.start).collect();
        self.siatka_dla = (self.szerokosc_listy(), self.wysokosc_listy());
        self.kafle = Kafle::nowe(self.zawartosc.foldery.len(), self.siatka_dla.0);
        self.siatka = self.siatka.odswiezona(
            &proporcje,
            &grupy,
            self.siatka_dla.0,
            self.siatka_dla.1,
            self.wielkosc,
            self.kafle.wysokosc(),
        );
        self.nowe_proporcje = None;
        if let Some(k) = kotwica {
            self.przewiniecie = self.siatka.przewiniecie_do(k);
        }
        self.przewiniecie = self.przewiniecie.clamp(0.0, self.siatka.najdalej(self.siatka_dla.1));
    }

    /// Układa listę od nowa, gdy zmieniło się okno albo doszły proporcje zdjęć.
    fn uloz_w_razie_potrzeby(&mut self, czas: f64) {
        // Dokładanie przerywa gest, więc czeka na palec i na resztę stron z okolicy.
        let strony = !self.nowe_strony.is_empty() && !self.gesty.zajete() && self.podjazd.is_none();
        if strony && (self.do_poznania == 0 || czas - self.strony_od > CZEKAJ_NA_PROPORCJE) {
            self.dolaz_strony();
        }
        let wysokosc = self.wysokosc_listy();
        let okno = self.siatka_dla != (self.szerokosc_listy(), wysokosc);
        let zdjecia = self.nowe_proporcje.is_some_and(|od| {
            let okolica = self.siatka.widoczne(self.przewiniecie - wysokosc, 3.0 * wysokosc);
            let znane = || {
                self.kolejnosc[okolica]
                    .iter()
                    .all(|&id| self.proporcje[plik(id)] != 0.0 || self.uszkodzone(id))
            };
            // Pod palcem, który trzyma zdjęcie, nic nie może się przesunąć.
            !self.gesty.trzyma() && (czas - od > CZEKAJ_NA_PROPORCJE || znane())
        });
        if okno {
            self.uloz();
        } else if zdjecia {
            let przed = self.pomiar.is_some().then(|| self.na_ekranie(self.siatka.widoczne(self.przewiniecie, wysokosc)));
            self.uloz();
            if let Some(przed) = przed {
                let zmienione = przed.iter().filter(|(i, stare)| self.na_ekranie(*i..i + 1)[0].1 != *stare).count();
                self.pomiar.iter_mut().for_each(|p| p.przestawienie(zmienione));
            }
        }
    }

    /// Miejsca zdjęć licząc od góry ekranu, w pełnych pikselach.
    fn na_ekranie(&self, ktore: std::ops::Range<usize>) -> Vec<(usize, [i32; 4])> {
        let miejsce = |i| {
            let p = self.siatka.pole(i);
            (i, [p.x, p.y - self.przewiniecie, p.szer, p.wys].map(|x| x.round() as i32))
        };
        ktore.map(miejsce).collect()
    }

    pub fn posortuj(&mut self) {
        self.papiery.clear();
        if let Some(tylko) = self.sprawdzanie.as_ref().map(|s| s.tylko) {
            self.ustaw_odbitki(tylko);
        } else {
            self.ustaw_zdjecia();
        }
        // Miejsca na liście znaczą już co innego, więc rozpoczęty gest przepada.
        self.gesty = Gesty::default();
        self.uloz();
    }

    /// Lista do wybierania: cały nośnik albo otwarty folder.
    fn ustaw_zdjecia(&mut self) {
        let z = &self.zdjecia;
        let widac = |id: ZdjecieId| self.filtr.przepuszcza(self.dni[plik(id)]) && self.w_grupie(plik(id));
        let (zawartosc, mut zdjecia) = match self.przegladanie {
            Przegladanie::Wszystkie => {
                let widoczne: Vec<_> = (0..z.len() as ZdjecieId).filter(|&id| widac(id)).collect();
                (Zawartosc::default(), widoczne)
            }
            Przegladanie::Foldery => {
                let korzen = self.nosnik.as_ref().map_or(Path::new(""), |n| &n.sciezka);
                let sciezki = z.iter().map(|p| p.sciezka.strip_prefix(korzen).unwrap_or(&p.sciezka));
                let zawartosc = Zawartosc::nowa(sciezki, widac, &self.otwarty);
                let zdjecia = zawartosc.zdjecia.clone();
                (zawartosc, zdjecia)
            }
        };
        self.zawartosc = zawartosc;
        let kolejnosc = self.kolejnosc_zdjec();
        kolejnosc.uloz(&mut zdjecia, |id| {
            let p = &z[plik(id)];
            (&p.sciezka, p.zmieniony, p.rozmiar)
        });
        let mut kopie: HashMap<ZdjecieId, Vec<ZdjecieId>> = HashMap::new();
        for kopia in self.wybor.kopie().filter(|&k| self.zamowione(k)) {
            kopie.entry(oryginal(kopia)).or_default().push(kopia);
        }
        self.kolejnosc = zdjecia;
        if !kopie.is_empty() {
            let z_kopiami = |&id: &ZdjecieId| std::iter::once(id).chain(kopie.remove(&id).unwrap_or_default());
            self.kolejnosc = self.kolejnosc.iter().flat_map(z_kopiami).collect();
        }
        self.grupy.clear();
        let w_folderze = self.przegladanie == Przegladanie::Foldery;
        let grupa = |miejsca: Range<usize>, nazwa: String, drukuj| {
            let ile = self.kolejnosc[miejsca.clone()].iter().filter(|&&id| numer_kopii(id) == 0).count();
            Grupa { miejsca, nazwa: nazwa.into(), zdjecia: zdjec(ile).into(), drukuj }
        };
        let mut grupy = Vec::new();
        // Folder drukuje się cały, więc przycisk ma tylko jego nazwa, a nie miesiące pod nią.
        if w_folderze && !self.kolejnosc.is_empty() {
            grupy.push(grupa(0..self.kolejnosc.len(), self.nazwa_otwartego(), true));
        }
        if kolejnosc.wedlug == Wedlug::Data {
            let miesiac = |&id: &ZdjecieId| self.dni[plik(id)].map(daty::miesiac);
            let mut od = 0;
            for zdjecia in self.kolejnosc.chunk_by(|a, b| miesiac(a) == miesiac(b)) {
                let nazwa = miesiac(&zdjecia[0]).map_or("Bez daty".into(), daty::nazwa_miesiaca);
                grupy.push(grupa(od..od + zdjecia.len(), nazwa, !w_folderze));
                od += zdjecia.len();
            }
        }
        self.grupy = grupy;
    }

    /// Folder, który klient ogląda. Na samej górze to nośnik.
    pub fn nazwa_otwartego(&self) -> String {
        match (self.otwarty.last(), &self.nosnik) {
            (Some(folder), _) => folder.to_string_lossy().into_owned(),
            (None, Some(nosnik)) => opis_nosnika(nosnik).0,
            (None, None) => String::new(),
        }
    }

    /// Czy przy nazwie grupy widać „Drukuj wszystkie”. Przy zaznaczaniu dotknięcia robią co innego.
    pub fn mozna_drukowac(&self, nr: usize) -> bool {
        self.zaznaczenie.is_none() && self.grupy.get(nr).is_some_and(|g| g.drukuj)
    }

    /// Wszystkie zdjęcia grupy, które da się wydrukować. Kopie klient zamawia osobno.
    fn zdjecia_grupy(&self, nr: usize) -> Vec<ZdjecieId> {
        let mozna = |id: &ZdjecieId| numer_kopii(*id) == 0 && !self.uszkodzone(*id);
        self.kolejnosc[self.grupy[nr].miejsca.clone()].iter().copied().filter(mozna).collect()
    }

    /// Lista do sprawdzania: każda zamówiona odbitka osobno, papier po papierze, w środku w tej
    /// samej kolejności co na liście zdjęć.
    fn ustaw_odbitki(&mut self, tylko: Option<Kanal>) {
        self.zawartosc = Zawartosc::default();
        self.kolejnosc.clear();
        self.grupy.clear();
        let kolejnosc = self.kolejnosc_zdjec();
        let widac: Vec<_> = self.formaty.iter().copied().filter(|&k| tylko.is_none_or(|t| t == k)).collect();
        for &kanal in &widac {
            let mut zdjecia = self.wybor.zdjecia_na(kanal);
            if zdjecia.is_empty() {
                continue;
            }
            kolejnosc.uloz(&mut zdjecia, |id| {
                let p = &self.zdjecia[plik(id)];
                (&p.sciezka, p.zmieniony, p.rozmiar)
            });
            if widac.len() > 1 {
                let (od, ile) = (self.kolejnosc.len(), zdjecia.len());
                let nazwa = self.produkt(kanal).nazwa().into();
                self.grupy.push(Grupa { miejsca: od..od + ile, nazwa, zdjecia: zdjec(ile).into(), drukuj: false });
            }
            self.papiery.resize(self.papiery.len() + zdjecia.len(), kanal);
            self.kolejnosc.extend(zdjecia);
        }
    }

    /// Czy zdjęcie jest zamówione w którymś z wybranych formatów.
    pub fn zamowione(&self, id: ZdjecieId) -> bool {
        self.formaty.iter().any(|&kanal| self.wybor.pozycja(id, kanal).is_some())
    }

    pub fn ustaw_przegladanie(&mut self, p: Przegladanie, cx: &mut Context<Self>) {
        if self.przegladanie != p {
            self.przegladanie = p;
            self.pokaz_od(0.0);
            cx.notify();
        }
    }

    pub fn kolejnosc_zdjec(&self) -> Kolejnosc {
        match self.przegladanie {
            Przegladanie::Wszystkie => self.kolejnosc_wszystkich,
            Przegladanie::Foldery => self.kolejnosc_w_folderze,
        }
    }

    /// Wybór w oknie „Sortuj” od razu je zamyka.
    pub fn ustaw_kolejnosc(&mut self, nowa: Kolejnosc, cx: &mut Context<Self>) {
        self.okno = None;
        if self.kolejnosc_zdjec() != nowa {
            match self.przegladanie {
                Przegladanie::Wszystkie => self.kolejnosc_wszystkich = nowa,
                Przegladanie::Foldery => self.kolejnosc_w_folderze = nowa,
            }
            self.pokaz_od(0.0);
        }
        cx.notify();
    }

    // ---- sprawdzanie zamówienia

    /// Lista, z której klient otworzył zdjęcie na pełnym ekranie.
    pub fn ekran_listy(&self) -> Ekran {
        if self.sprawdzanie.is_some() { Ekran::Sprawdzanie } else { Ekran::Zdjecia }
    }

    pub fn zacznij_sprawdzanie(&mut self, cx: &mut Context<Self>) {
        let lista = MiejsceNaLiscie {
            format: self.format,
            przewiniecie: self.przewiniecie,
            zdjecie: self.pierwsze_widoczne(),
            pole: self.pole_listy.get(),
        };
        self.sprawdzanie = Some(Sprawdzanie { tylko: None, usuniete: Usuniete::default(), lista });
        self.zaznaczenie = None;
        self.podjazd = None;
        self.przejdz(Ekran::Sprawdzanie, cx);
        self.pokaz_od(0.0);
    }

    /// Z powrotem na listę, w to samo miejsce i na ten sam papier.
    pub fn wroc_do_zdjec(&mut self, cx: &mut Context<Self>) {
        let Some(Sprawdzanie { lista, .. }) = self.sprawdzanie.take() else { return };
        self.format = lista.format;
        self.podjazd = None;
        self.pole_listy.set(lista.pole);
        self.przejdz(Ekran::Zdjecia, cx);
        self.pokaz_od(lista.przewiniecie);
        self.pokaz_tam_gdzie_bylo(lista.zdjecie);
    }

    pub fn sprawdzaj_tylko(&mut self, tylko: Option<Kanal>, cx: &mut Context<Self>) {
        if let Some(s) = self.sprawdzanie.as_mut().filter(|s| s.tylko != tylko) {
            s.tylko = tylko;
            self.pokaz_od(0.0);
            cx.notify();
        }
    }

    /// Ostatnie usunięte zdjęcie wraca z tym samym kadrem i liczbą sztuk.
    pub fn cofnij_usuniecie(&mut self, cx: &mut Context<Self>) {
        let Some(s) = &mut self.sprawdzanie else { return };
        if let Some((id, kanal)) = s.usuniete.cofnij(&mut self.wybor) {
            // Klient mógł tymczasem przejść na inny papier, a ma zobaczyć, co wróciło.
            s.tylko = s.tylko.map(|_| kanal);
            self.posortuj();
            self.format = self.formaty.iter().position(|&k| k == kanal).unwrap_or(self.format);
            self.aktywne = Some(id);
            if let Some(nr) = self.nr_aktywnego() {
                self.podjedz_do(nr);
            }
        }
        cx.notify();
    }

    // ---- filtr dat

    /// Dzień zrobienia zdjęcia. `None`, gdy plik nie ma sensownej daty.
    pub fn dzien(&self, id: ZdjecieId) -> Option<Dzien> {
        self.dni[plik(id)]
    }

    /// Dni zdjęć, z których wybiera filtr: całego nośnika albo otwartego folderu, razem z jego
    /// podfolderami. Zawsze tylko z wybranej grupy.
    fn dni_do_filtrowania(&self) -> impl Iterator<Item = Option<Dzien>> + '_ {
        let folder = self.nosnik.as_ref().filter(|_| self.w_podfolderze()).map(|n| {
            let mut folder = n.sciezka.clone();
            folder.extend(&self.otwarty);
            folder
        });
        let pasuje = move |nr: &usize| {
            self.w_grupie(*nr) && folder.as_ref().is_none_or(|f| self.zdjecia[*nr].sciezka.starts_with(f))
        };
        (0..self.zdjecia.len()).filter(pasuje).map(|nr| self.dni[nr])
    }

    /// Klient ogląda folder w środku nośnika, a nie jego początek.
    pub fn w_podfolderze(&self) -> bool {
        self.przegladanie == Przegladanie::Foldery && !self.otwarty.is_empty()
    }

    /// Dni, w których zrobiono jakieś zdjęcie, i ile ich wtedy jest.
    pub fn dni_ze_zdjeciami(&self) -> BTreeMap<Dzien, usize> {
        let mut dni = BTreeMap::new();
        self.dni_do_filtrowania().flatten().for_each(|d| *dni.entry(d).or_default() += 1);
        dni
    }

    /// Ile zdjęć pokaże lista z takim filtrem.
    pub fn ile_przepusci(&self, filtr: &Filtr) -> usize {
        self.dni_do_filtrowania().filter(|&d| filtr.przepuszcza(d)).count()
    }

    /// Ile zdjęć z całego nośnika przepuszcza obecny filtr i wybrana grupa.
    pub fn ile_po_filtrze(&self) -> usize {
        self.dni.iter().enumerate().filter(|&(nr, &d)| self.filtr.przepuszcza(d) && self.w_grupie(nr)).count()
    }

    pub fn otworz_filtr(&mut self, cx: &mut Context<Self>) {
        // Kalendarz zaczyna od zdjęć, które są na początku listy.
        let kolejnosc = self.kolejnosc_zdjec();
        let dni = self.dni_do_filtrowania().flatten();
        let najblizszy = if kolejnosc.wedlug == Wedlug::Data && !kolejnosc.malejaco { dni.min() } else { dni.max() };
        let dzien = self.filtr.od.or(self.filtr.do_).or(najblizszy);
        let miesiac: Miesiac = dzien.or_else(|| nosniki::dzien(SystemTime::now())).map_or((2026, 1), daty::miesiac);
        self.szkic = Szkic { filtr: self.filtr, miesiac, koniec: false };
        self.okno = Some(Okno::Filtr);
        cx.notify();
    }

    fn zatwierdz_filtr(&mut self) {
        self.okno = None;
        self.ustaw_filtr(self.szkic.filtr);
    }

    /// Koniec filtrowania, także po grupach zdjęć z telefonu.
    pub fn pokaz_wszystkie(&mut self, cx: &mut Context<Self>) {
        self.zrodlo = None;
        self.ustaw_filtr(Filtr::default());
        cx.notify();
    }

    fn ustaw_filtr(&mut self, filtr: Filtr) {
        if self.filtr != filtr {
            self.filtr = filtr;
            self.pokaz_od(0.0);
        }
    }

    // ---- grupy zdjęć z telefonu

    fn w_grupie(&self, nr: usize) -> bool {
        self.zrodlo.is_none_or(|z| self.zrodla[nr] == z)
    }

    /// Grupy, które są w telefonie, i ile zdjęć z każdej przepuszcza filtr dat. Puste, gdy nie ma
    /// w czym wybierać. Folder z komputera służy do prób, więc zachowuje się jak telefon.
    pub fn grupy_zdjec(&self) -> BTreeMap<Zrodlo, usize> {
        let z_grupami = |n: &Nosnik| matches!(n.rodzaj, Rodzaj::Telefon | Rodzaj::Folder);
        let mut grupy = BTreeMap::new();
        if self.nosnik.as_ref().is_some_and(z_grupami) {
            for (&zrodlo, &dzien) in self.zrodla.iter().zip(&self.dni) {
                *grupy.entry(zrodlo).or_default() += usize::from(self.filtr.przepuszcza(dzien));
            }
        }
        if grupy.len() < 2 { BTreeMap::new() } else { grupy }
    }

    /// Wybór w oknie od razu je zamyka.
    pub fn ustaw_zrodlo(&mut self, nowe: Option<Zrodlo>, cx: &mut Context<Self>) {
        self.okno = None;
        if self.zrodlo != nowe {
            self.zrodlo = nowe;
            if self.w_podfolderze() && self.dni_do_filtrowania().next().is_none() {
                // W tym folderze nie ma zdjęć z nowej grupy, a na początku nośnika są na pewno.
                self.otwarty.clear();
                self.wyzej.clear();
            }
            self.pokaz_od(0.0);
        }
        cx.notify();
    }

    // ---- foldery

    fn otworz_folder(&mut self, nr: usize) {
        let Some(folder) = self.zawartosc.foldery.get(nr) else { return };
        self.otwarty.push(folder.nazwa.clone());
        self.wyzej.push(self.przewiniecie);
        self.pokaz_od(0.0);
    }

    /// Poziom 0 to sam nośnik.
    pub fn wroc_do_folderu(&mut self, poziom: usize, cx: &mut Context<Self>) {
        let Some(&przewiniecie) = self.wyzej.get(poziom) else { return };
        self.otwarty.truncate(poziom);
        self.wyzej.truncate(poziom);
        self.pokaz_od(przewiniecie);
        cx.notify();
    }

    /// Lista z zupełnie inną zawartością, przewinięta w podane miejsce.
    fn pokaz_od(&mut self, przewiniecie: f32) {
        self.aktywne = None;
        if let Some(z) = &mut self.zaznaczenie {
            z.porzuc_zakres();
        }
        self.trzymane = None;
        self.przewiniecie = 0.0;
        self.siatka = Siatka::default();
        self.posortuj();
        self.przewiniecie = przewiniecie.min(self.siatka.najdalej(self.wysokosc_listy()));
    }

    // ---- formaty

    pub fn przelacz_format(&mut self, kanal: Kanal, cx: &mut Context<Self>) {
        if let Some(i) = self.formaty.iter().position(|&k| k == kanal) {
            self.formaty.remove(i);
        } else if self.formaty.len() < NAJWIECEJ_FORMATOW {
            self.formaty.push(kanal);
        }
        self.format = 0;
        cx.notify();
    }

    pub fn produkt(&self, kanal: Kanal) -> &Produkt {
        self.produkty.iter().find(|p| p.kanal == kanal).expect("kanał z listy produktów")
    }

    pub fn wybrane_produkty(&self) -> Vec<Produkt> {
        self.formaty.iter().map(|&k| self.produkt(k).clone()).collect()
    }

    pub fn kanal(&self) -> Kanal {
        self.formaty[self.format]
    }

    /// Papier, którego dotyczy to miejsce na liście.
    pub fn kanal_miejsca(&self, nr: usize) -> Kanal {
        self.papiery.get(nr).copied().unwrap_or_else(|| self.kanal())
    }

    /// Zamówienie zdjęcia w formacie, na który klient teraz zaznacza.
    pub fn pozycja(&self, id: ZdjecieId) -> Option<&Pozycja> {
        self.wybor.pozycja(id, self.kanal())
    }

    /// Kadr do pokazania i informacja, czy ustawił go klient. `None`, dopóki nie ma podglądu,
    /// i przy pełnym kadrze, w którym nic nie odpada.
    pub fn kadr(&self, id: ZdjecieId, kanal: Kanal) -> Option<(Kadr, bool)> {
        let pozycja = self.wybor.pozycja(id, kanal).filter(|p| !p.pelny)?;
        Some(pozycja.ramka(self.produkt(kanal), self.proporcja(id)?))
    }

    /// Zdjęcie takie, jakie widzi klient, po odbiciach i obrocie, i jego szerokość / wysokość.
    pub fn widok_zdjecia(&self, id: ZdjecieId, kanal: Kanal) -> Option<(Arc<RenderImage>, f32)> {
        let wpis = self.podglad(id)?;
        let pozycja = self.wybor.pozycja(id, kanal).filter(|p| p.obrobka != Obrobka::default());
        let Some(pozycja) = pozycja else { return Some((wpis.obraz.clone(), wpis.proporcja())) };
        let granice = pozycja.obrot(wpis.proporcja()).granice();
        let obraz = self.podglady.obrobiony(id, kanal)?.clone();
        Some((obraz, granice.szer * wpis.proporcja() / granice.wys))
    }

    pub fn podglad(&self, id: ZdjecieId) -> Option<&Wpis> {
        self.podglady.daj(oryginal(id))
    }

    pub fn uszkodzone(&self, id: ZdjecieId) -> bool {
        self.podglady.uszkodzone(oryginal(id))
    }

    /// Szerokość / wysokość zdjęcia. `None`, dopóki nie ma podglądu.
    fn proporcja(&self, id: ZdjecieId) -> Option<f32> {
        self.podglad(id).map(|w| w.proporcja())
    }

    /// Proporcja zdjęcia, którego klient może teraz nie widzieć. Wystarczy odczytany początek pliku.
    pub fn poznana_proporcja(&self, id: ZdjecieId) -> Option<f32> {
        self.proporcja(id).or_else(|| Some(self.proporcje[plik(id)]).filter(|&p| p != 0.0))
    }

    /// Wpisuje zdjęcie w podane pole. `None`, dopóki nie ma podglądu.
    pub fn miejsce_w_polu(&self, id: ZdjecieId, kanal: Kanal, pole: Prostokat) -> Option<Miejsce> {
        let pelny = self.wybor.pozycja(id, kanal).filter(|p| p.pelny);
        let Some(pozycja) = pelny else { return self.cale_w_polu(id, kanal, pole) };
        let proporcja = self.proporcja(id)?;
        let kartka = siatka::obraz_w_polu(pole, pozycja.kartka(self.produkt(kanal), proporcja));
        let (tresc, granice) = (pozycja.tresc(proporcja), pozycja.obrot(proporcja).granice());
        let widac = kartka.wpisz(tresc.szer * proporcja / tresc.wys);
        let obraz = siatka::zdjecie_pod_ramka(widac, tresc);
        let calosc = if tresc == granice { widac } else { siatka::ramka_na_ekranie(obraz, granice) };
        Some(Miejsce { obraz, calosc, widac, kartka: Some(kartka) })
    }

    /// Całe zdjęcie razem z rogami, które wystają po obrocie. Bez białej kartki.
    fn cale_w_polu(&self, id: ZdjecieId, kanal: Kanal, pole: Prostokat) -> Option<Miejsce> {
        let proporcja = self.proporcja(id)?;
        let pozycja = self.wybor.pozycja(id, kanal).filter(|p| p.obrobka.kat != 0.0);
        let Some(pozycja) = pozycja else {
            let obraz = siatka::obraz_w_polu(pole, proporcja);
            return Some(Miejsce { obraz, calosc: obraz, widac: obraz, kartka: None });
        };
        let granice = pozycja.obrot(proporcja).granice();
        let calosc = siatka::obraz_w_polu(pole, granice.szer * proporcja / granice.wys);
        Some(Miejsce { obraz: siatka::zdjecie_pod_ramka(calosc, granice), calosc, widac: calosc, kartka: None })
    }

    /// Dłuższy bok podglądu, z którego narysujemy to zdjęcie, w pikselach ekranu.
    fn bok_podgladu(obraz: Prostokat, skala: f32) -> u32 {
        (obraz.szer.max(obraz.wys) * skala).min(NAJWIEKSZY_PODGLAD) as u32
    }

    /// Obrócone i odbite zdjęcia, które zaraz będą narysowane w podanych polach.
    fn obrob(&mut self, pola: &[(ZdjecieId, Kanal, Prostokat)], window: &mut Window, cx: &mut Context<Self>) {
        let skala = window.scale_factor();
        let potrzebne = pola.iter().filter_map(|&(id, kanal, pole)| {
            let obrobka = self.wybor.pozycja(id, kanal)?.obrobka;
            let miejsce = if self.ekran == Ekran::Powiekszenie { self.miejsce_powiekszenia(id) } else { self.miejsce_w_polu(id, kanal, pole) };
            (obrobka != Obrobka::default()).then_some((id, kanal, obrobka, Self::bok_podgladu(miejsce?.calosc, skala)))
        });
        let potrzebne: Vec<_> = potrzebne.collect();
        self.podglady.obrob(&potrzebne, window, cx);
    }

    // ---- aktywne zdjęcie i jego narzędzia

    /// Zdjęcie z narzędziami. Po zmianie formatu tylko wtedy, gdy i w nim jest zamówione.
    pub fn aktywne(&self) -> Option<ZdjecieId> {
        self.aktywne.filter(|&id| self.zaznaczenie.is_none() && self.pozycja(id).is_some())
    }

    /// Miejsce aktywnego zdjęcia na liście.
    pub fn nr_aktywnego(&self) -> Option<usize> {
        let id = self.aktywne()?;
        (0..self.kolejnosc.len()).find(|&nr| self.kolejnosc[nr] == id && self.kanal_miejsca(nr) == self.kanal())
    }

    /// Narzędzia pojawiają się pod zdjęciem `nr` i dotyczą jego papieru.
    fn uaktywnij(&mut self, nr: usize) {
        let kanal = self.kanal_miejsca(nr);
        self.format = self.formaty.iter().position(|&k| k == kanal).unwrap_or(self.format);
        self.aktywne = Some(self.kolejnosc[nr]);
    }

    fn uzyj_narzedzia(&mut self, id: ZdjecieId, co: Narzedzie) {
        let kanal = self.kanal();
        let przed = self.pozycja(id).copied();
        match co {
            Narzedzie::Mniej => self.wybor.zmien_sztuki(id, kanal, -1),
            Narzedzie::Wiecej => self.wybor.zmien_sztuki(id, kanal, 1),
            Narzedzie::Sztuki => {
                let sztuki = self.pozycja(id).map_or(0, |p| p.sztuki);
                self.otworz_sztuki(SztukiDla::Aktywnego, sztuki);
            }
            Narzedzie::PelnyEkran => {
                self.ekran = Ekran::Powiekszenie;
                self.przed_powiekszeniem = przed;
                self.przycinanie = false;
                self.zapomnij_palce();
            }
            Narzedzie::Obroc => {
                // Bez podglądu nie widać ramki, więc nie ma czego przestawiać.
                if let Some(zdjecie) = self.proporcja(id) {
                    if self.przycina() {
                        self.wybor.poloz_swobodny(id, kanal, zdjecie);
                    } else {
                        let produkt = self.produkt(kanal).clone();
                        self.wybor.przestaw_ramke(id, &produkt, zdjecie);
                    }
                }
            }
            Narzedzie::PelnyKadr => {
                self.przycinanie = false;
                self.wybor.przelacz_pelny(id, kanal);
            }
            Narzedzie::Reset => {
                self.przycinanie = false;
                self.wybor.zresetuj_kadr(id, kanal);
            }
            Narzedzie::Opcje => self.okno = Some(Okno::Opcje),
        }
        self.po_zmianie_sztuk(id, przed);
    }

    /// Ostatnia sztuka mogła właśnie zniknąć, a razem z nią kopia zdjęcia.
    fn po_zmianie_sztuk(&mut self, id: ZdjecieId, przed: Option<Pozycja>) {
        let (jest, kanal) = (self.pozycja(id).is_some(), self.kanal());
        self.aktywne = jest.then_some(id);
        if let Some(s) = &mut self.sprawdzanie {
            // Tu widać tylko zamówione, więc zdjęcie znika i czeka na „Cofnij”.
            if let Some(przed) = przed.filter(|_| !jest) {
                s.usuniete.dodaj(id, kanal, przed);
                self.posortuj();
            }
        } else if numer_kopii(id) > 0 && !self.zamowione(id) {
            self.posortuj();
        }
    }

    /// Miejsce trzech kropek aktywnego zdjęcia w oknie programu. Przy nim otwiera się menu.
    pub fn miejsce_opcji(&self) -> Option<Prostokat> {
        let panel = self.siatka.panel(self.nr_aktywnego()?, self.przewiniecie, self.wysokosc_listy());
        let (_, pole) = panel.narzedzia().find(|(co, _)| *co == Narzedzie::Opcje)?;
        let lista = self.pole_listy.get().origin;
        Some(Prostokat { x: pole.x + f32::from(lista.x), y: pole.y - self.przewiniecie + f32::from(lista.y), ..pole })
    }

    /// Drugie takie samo zdjęcie obok pierwszego, żeby wykadrować je inaczej.
    pub fn duplikuj(&mut self, cx: &mut Context<Self>) {
        self.okno = None;
        if let Some(kopia) = self.aktywne().and_then(|id| self.wybor.dodaj_kopie(id, self.kanal())) {
            self.posortuj();
            self.aktywne = Some(kopia);
            if let Some(nr) = self.nr_aktywnego() {
                self.podjedz_do(nr);
            }
        }
        cx.notify();
    }

    /// To samo narzędzie, ale z przycisku na pełnym ekranie.
    pub fn uzyj_na_aktywnym(&mut self, co: Narzedzie, cx: &mut Context<Self>) {
        if let Some(id) = self.aktywne() {
            self.uzyj_narzedzia(id, co);
            cx.notify();
        }
    }

    pub fn otworz_sztuki(&mut self, dla: SztukiDla, teraz: u32) {
        self.klawiatura = Klawiatura::nowa(Uklad::Cyfry, teraz.to_string(), 3);
        self.sztuki_dla = dla;
        self.okno = Some(Okno::Sztuki);
    }

    /// Okno, z którego klient otworzył klawiaturę.
    fn okno_przed_sztukami(&self) -> Option<Okno> {
        match self.sztuki_dla {
            SztukiDla::Aktywnego => None,
            SztukiDla::Zaznaczonych => Some(Okno::Edycja),
            SztukiDla::InnegoFormatu => Some(Okno::InnyFormat),
            SztukiDla::Wszystkich => Some(Okno::DrukujWszystkie),
        }
    }

    fn zatwierdz_sztuki(&mut self) {
        let Some(sztuki) = self.klawiatura.liczba() else { return };
        self.okno = self.okno_przed_sztukami();
        match self.sztuki_dla {
            SztukiDla::Aktywnego => {
                if let Some(id) = self.aktywne() {
                    let przed = self.pozycja(id).copied();
                    self.wybor.ustaw_sztuki(id, self.kanal(), sztuki);
                    self.po_zmianie_sztuk(id, przed);
                }
            }
            SztukiDla::Zaznaczonych => self.zmien_zaznaczone(Zmiana::Sztuki(sztuki)),
            SztukiDla::InnegoFormatu => self.edycja.inny.sztuki = Some(sztuki.max(1)),
            SztukiDla::Wszystkich => self.do_druku.sztuki = sztuki.max(1),
        }
    }

    // ---- tryb zaznaczania. Zmiany zaznaczonych zdjęć są w `edycja`.

    pub fn przelacz_zaznaczanie(&mut self, cx: &mut Context<Self>) {
        self.zaznaczenie = if self.zaznaczenie.is_some() { None } else { Some(Zaznaczenie::default()) };
        self.aktywne = None;
        self.podjazd = None;
        self.zapomnij_palce();
        cx.notify();
    }

    /// Wszystkie zdjęcia wybrane do druku, także z innych folderów i spoza filtra.
    pub fn zaznacz_wybrane(&mut self, cx: &mut Context<Self>) {
        let wybrane: Vec<_> = self.wybor.pozycje().map(|(id, ..)| id).filter(|&id| self.zamowione(id)).collect();
        if let Some(z) = &mut self.zaznaczenie {
            z.dodaj(wybrane);
        }
        cx.notify();
    }

    /// Dotknięcie albo przytrzymanie zdjęcia w trybie zaznaczania.
    fn zaznacz(&mut self, nr: usize, przytrzymane: bool) {
        let id = self.kolejnosc[nr];
        if self.uszkodzone(id) {
            return;
        }
        let Some(z) = &mut self.zaznaczenie else { return };
        if przytrzymane {
            z.przytrzymanie(id);
        } else {
            z.stukniecie(id, &self.kolejnosc);
            z.zachowaj(|id| !self.podglady.uszkodzone(oryginal(id)));
        }
    }

    fn przesun_ramke(&mut self, id: ZdjecieId, miejsce: Option<Miejsce>, uchwyt: Uchwyt, dx: f32, dy: f32) {
        if let Some((Miejsce { obraz, .. }, (kadr, _))) = miejsce.zip(self.kadr(id, self.kanal())) {
            let Some(o) = self.pozycja(id).zip(self.proporcja(id)).map(|(p, zdjecie)| p.obrot(zdjecie)) else { return };
            let nowy = kadr.przeciagnij_na_obroconym(uchwyt, dx / obraz.szer, dy / obraz.wys, &o);
            // Ramka przy krawędzi mogła ani drgnąć. Wtedy nadal wysyłamy całe zdjęcie.
            if nowy != kadr {
                self.wybor.ustaw_kadr(id, self.kanal(), nowy);
            }
        }
    }

    // ---- pełny ekran

    /// Miejsce na powiększone zdjęcie, liczone od rogu pola. Pod nim leży podziałka.
    fn pole_na_powiekszenie(&self) -> Prostokat {
        let pole = self.pole_powiekszenia.get().size;
        let (x, y) = (BRZEG_POWIEKSZENIA, ODSTEP_POD_GORA);
        let wys = f32::from(pole.height) - PODZIALKA - y - ODSTEP_NAD_PODZIALKA;
        Prostokat { x, y, szer: (f32::from(pole.width) - 2.0 * x).max(1.0), wys: wys.max(1.0) }
    }

    pub fn miejsce_powiekszenia(&self, id: ZdjecieId) -> Option<Miejsce> {
        let (kanal, pole) = (self.kanal(), self.pole_na_powiekszenie());
        if self.przycina() { self.cale_w_polu(id, kanal, pole) } else { self.miejsce_w_polu(id, kanal, pole) }
    }

    /// Klient ustawia ramkę bez proporcji papieru.
    pub fn przycina(&self) -> bool {
        self.przycinanie && self.ekran == Ekran::Powiekszenie && self.aktywne().and_then(|id| self.pozycja(id)).is_some_and(|p| p.pelny)
    }

    pub fn przelacz_przycinanie(&mut self, cx: &mut Context<Self>) {
        self.przycinanie = !self.przycinanie;
        self.zapomnij_palce();
        cx.notify();
    }

    /// Ramka na pełnym ekranie. Ta bez proporcji jest zawsze decyzją klienta.
    pub fn kadr_powiekszenia(&self, id: ZdjecieId) -> Option<(Kadr, bool)> {
        if self.przycina() {
            return Some((self.pozycja(id)?.tresc(self.proporcja(id)?), true));
        }
        self.kadr(id, self.kanal())
    }

    fn cel_powiekszenia(&self, x: f32, y: f32) -> Cel {
        let Some(id) = self.aktywne().filter(|&id| self.proporcja(id).is_some()) else { return Cel::Tlo };
        if y > f32::from(self.pole_powiekszenia.get().size.height) - PODZIALKA {
            return Cel::Podzialka;
        }
        let uchwyt = if self.przycina() { siatka::uchwyt_dowolny } else { siatka::uchwyt };
        let gdzie = self.miejsce_powiekszenia(id).zip(self.kadr_powiekszenia(id));
        let ramka = gdzie.and_then(|(m, (kadr, _))| uchwyt(m.obraz, m.calosc, kadr, x, y));
        // Na tym ekranie jest jedno zdjęcie, więc jego numer na liście nic nie znaczy.
        if ramka.is_some() { Cel::Zdjecie { nr: 0, aktywne: true, ramka } } else { Cel::Tlo }
    }

    fn gest_na_powiekszeniu(&mut self, skutki: Vec<Skutek>) {
        for s in skutki {
            let Some(id) = self.aktywne() else { break };
            match s {
                Skutek::Ramka { uchwyt, dx, dy, .. } if self.przycina() => self.przytnij(id, uchwyt, dx, dy),
                Skutek::Ramka { uchwyt, dx, dy, .. } => {
                    self.przesun_ramke(id, self.miejsce_powiekszenia(id), uchwyt, dx, dy);
                }
                Skutek::Podzialka(dx) => self.obroc_suwakiem(id, dx),
                _ => {}
            }
        }
        if !self.gesty.obraca() {
            self.kat_pod_palcem = None;
        }
        // Nie ma tu czego przewijać.
        self.gesty.zatrzymaj_rozped();
    }

    fn przytnij(&mut self, id: ZdjecieId, uchwyt: Uchwyt, dx: f32, dy: f32) {
        let Some((miejsce, zdjecie)) = self.miejsce_powiekszenia(id).zip(self.proporcja(id)) else { return };
        let Some(p) = self.pozycja(id) else { return };
        let granice = p.obrot(zdjecie).granice();
        let (dx, dy) = (dx / miejsce.obraz.szer, dy / miejsce.obraz.wys);
        let nowy = p.tresc(zdjecie).przeciagnij_dowolnie(uchwyt, dx, dy, granice);
        // Ramka wokół całego zdjęcia to znowu „klient niczego nie przyciął”.
        self.wybor.ustaw_swobodny(id, self.kanal(), (!nowy.prawie(granice)).then_some(nowy));
    }

    /// Podziałka jedzie za palcem, więc w lewo kąt rośnie, a zdjęcie obraca się w prawo.
    fn obroc_suwakiem(&mut self, id: ZdjecieId, dx: f32) {
        let Some((teraz, zdjecie)) = self.pozycja(id).map(|p| p.obrobka.kat).zip(self.proporcja(id)) else { return };
        let dokladnie = self.kat_pod_palcem.unwrap_or(teraz) - dx / STOPIEN;
        let dokladnie = dokladnie.clamp(-NAJWIEKSZY_KAT, NAJWIEKSZY_KAT);
        self.kat_pod_palcem = Some(dokladnie);
        let kat = kat_z_suwaka(dokladnie);
        if kat != teraz {
            self.wybor.ustaw_kat(id, self.kanal(), kat, zdjecie);
        }
    }

    pub fn odbij_aktywne(&mut self, poziomo: bool, cx: &mut Context<Self>) {
        self.okno = None;
        if let Some(id) = self.aktywne() {
            self.wybor.odbij(id, self.kanal(), poziomo);
        }
        cx.notify();
    }

    /// Krzyżyk w rogu. Pyta tylko wtedy, gdy jest o co.
    pub fn zamknij_powiekszenie(&mut self, cx: &mut Context<Self>) {
        let teraz = self.aktywne().and_then(|id| self.pozycja(id));
        let widac = |p: &Pozycja| (p.kadrowanie(), p.obrobka);
        if teraz.map(widac) == self.przed_powiekszeniem.as_ref().map(widac) {
            self.zapisz_powiekszenie(cx);
        } else {
            self.okno = Some(Okno::ZapisacZmiany);
            cx.notify();
        }
    }

    pub fn zapisz_powiekszenie(&mut self, cx: &mut Context<Self>) {
        self.okno = None;
        self.przed_powiekszeniem = None;
        self.przycinanie = false;
        self.przejdz(self.ekran_listy(), cx);
    }

    fn porzuc_powiekszenie(&mut self, cx: &mut Context<Self>) {
        if let Some((id, przed)) = self.aktywne().zip(self.przed_powiekszeniem) {
            self.wybor.wstaw(id, self.kanal(), przed);
        }
        self.zapisz_powiekszenie(cx);
    }

    /// Raz na klatkę, przed rysowaniem pełnego ekranu.
    pub fn klatka_powiekszenia(&mut self, id: ZdjecieId, window: &mut Window, cx: &mut Context<Self>) {
        let pole = self.pole_na_powiekszenie();
        let obraz = self.miejsce_powiekszenia(id).map_or(pole, |m| m.obraz);
        let widoczne = &[(oryginal(id), Self::bok_podgladu(obraz, window.scale_factor()))];
        let widok = Widok { widoczne, zapas: &[], szybko: false, wolny: false, ksztalty: Vec::new() };
        self.podglady.zamow(widok, &self.zdjecia, window, cx);
        self.obrob(&[(id, self.kanal(), pole)], window, cx);
    }

    // ---- lista i dotyk

    fn szerokosc_listy(&self) -> f32 {
        (f32::from(self.pole_listy.get().size.width) - SUWAK).max(300.0)
    }

    pub fn wysokosc_listy(&self) -> f32 {
        f32::from(self.pole_listy.get().size.height)
    }

    /// Miejsce zdjęcia we współrzędnych całej listy.
    pub fn miejsce_obrazu(&self, i: usize) -> Option<Miejsce> {
        self.miejsce_w_polu(self.kolejnosc[i], self.kanal_miejsca(i), self.siatka.pole(i))
    }

    fn cel(&self, x: f32, y: f32) -> Cel {
        if x >= f32::from(self.pole_listy.get().size.width) - SUWAK {
            let Some(uchwyt) = self.uchwyt_suwaka() else { return Cel::ObokUchwytu };
            let chwyt = y - uchwyt;
            let trafiony = (-LUZ_UCHWYTU..UCHWYT_SUWAKA + LUZ_UCHWYTU).contains(&chwyt);
            return if trafiony { Cel::Suwak(chwyt) } else { Cel::ObokUchwytu };
        }
        let y = y + self.przewiniecie;
        if let Some(cel) = self.cel_na_aktywnym(x, y) {
            return cel;
        }
        if let Some(nr) = self.kafle.traf(x, y) {
            return Cel::Kafelek(nr);
        }
        if let Some(nr) = self.siatka.traf_drukuj(x, y).filter(|&nr| self.mozna_drukowac(nr)) {
            return Cel::DrukujWszystkie(nr);
        }
        let Some(nr) = self.siatka.traf(x, y) else { return Cel::Tlo };
        if self.zaznaczenie.is_some() {
            return Cel::Zaznaczane(nr);
        }
        let (id, kanal) = (self.kolejnosc[nr], self.kanal_miejsca(nr));
        let ramka = self.miejsce_obrazu(nr).zip(self.kadr(id, kanal));
        let ramka = ramka.and_then(|(miejsce, (kadr, _))| siatka::uchwyt(miejsce.obraz, miejsce.calosc, kadr, x, y));
        Cel::Zdjecie { nr, aktywne: self.aktywne() == Some(id) && kanal == self.kanal(), ramka }
    }

    /// Narzędzia i rogi ramki leżą na sąsiednich zdjęciach, więc aktywne sprawdzamy, zanim
    /// zapytamy, co jest pod palcem.
    fn cel_na_aktywnym(&self, x: f32, y: f32) -> Option<Cel> {
        let nr = self.nr_aktywnego()?;
        if let Some(co) = self.siatka.panel(nr, self.przewiniecie, self.wysokosc_listy()).traf(x, y) {
            return Some(Cel::Przycisk { nr, co });
        }
        let (miejsce, (kadr, _)) = self.miejsce_obrazu(nr).zip(self.kadr(self.kolejnosc[nr], self.kanal()))?;
        let ramka = siatka::rog(miejsce.obraz, miejsce.calosc, kadr, x, y)?;
        Some(Cel::Zdjecie { nr, aktywne: true, ramka: Some(ramka) })
    }

    /// Część ekranu, w której sami rozpoznajemy gesty: lista zdjęć, zdjęcie na pełnym ekranie
    /// albo odbitki 1:1.
    fn pole_gestow(&self) -> Option<Bounds<Pixels>> {
        match self.ekran {
            Ekran::Zdjecia | Ekran::Sprawdzanie => Some(self.pole_listy.get()),
            Ekran::Powiekszenie => Some(self.pole_powiekszenia.get()),
            Ekran::Format if self.widok_formatow == WidokFormatow::Rzeczywisty => Some(self.odbitki.pole.get()),
            Ekran::Format | Ekran::Start => None,
        }
    }

    /// Zdarzenie palca. `false`: palec nie dotyczy listy i ma go obsłużyć GPUI.
    pub fn palec(&mut self, p: Palec, skala: f32, cx: &mut Context<Self>) -> bool {
        let Some(pole) = self.pole_gestow() else { return false };
        let pozycja = point(px(p.x / skala), px(p.y / skala));
        if p.faza == Faza::Nacisk {
            let na_przycisku = || cx.global::<Dotykane>().jest_przycisk(pozycja.x.into(), pozycja.y.into());
            if self.okno.is_some() || !pole.contains(&pozycja) || na_przycisku() {
                return false;
            }
            self.palce_listy.insert(p.id);
        } else if !self.palce_listy.contains(&p.id) {
            return false;
        }
        if matches!(p.faza, Faza::Puszczenie | Faza::Anulowanie) {
            self.palce_listy.remove(&p.id);
        }
        let (x, y) = (f32::from(pozycja.x - pole.origin.x), f32::from(pozycja.y - pole.origin.y));
        // Odbitki przesuwają się w poziomie, więc dla gestów zamieniamy osie.
        let poziomo = self.ekran == Ekran::Format;
        let cel = (p.faza == Faza::Nacisk).then(|| match self.ekran {
            Ekran::Format => self.odbitki.cel(x, y),
            Ekran::Powiekszenie => self.cel_powiekszenia(x, y),
            Ekran::Zdjecia | Ekran::Sprawdzanie | Ekran::Start => self.cel(x, y),
        });
        let (x, y) = if poziomo { (y, x) } else { (x, y) };
        let skutki = match p.faza {
            Faza::Nacisk => {
                self.trzymane = None;
                self.podjazd = None;
                let cel = cel.unwrap_or(Cel::Tlo);
                self.gesty.nacisk(p.id, x, y, p.czas, cel, p.pierwszy);
                Vec::new()
            }
            Faza::Ruch => self.gesty.ruch(p.id, x, y, p.czas),
            Faza::Puszczenie => self.gesty.puszczenie(p.id, x, y, p.czas),
            Faza::Anulowanie => {
                self.gesty.anulowanie(p.id);
                Vec::new()
            }
        };
        match self.ekran {
            Ekran::Format => self.gest_na_odbitkach(skutki),
            Ekran::Powiekszenie => self.gest_na_powiekszeniu(skutki),
            Ekran::Zdjecia | Ekran::Sprawdzanie | Ekran::Start => self.zastosuj(skutki),
        }
        cx.notify();
        true
    }

    /// Mysz działa tak samo jak palec, żeby program dało się sprawdzić na zwykłym komputerze.
    pub fn mysz(&mut self, faza: Faza, x: Pixels, y: Pixels, cx: &mut Context<Self>) {
        let p = Palec {
            id: MYSZ,
            faza,
            x: x.into(),
            y: y.into(),
            czas: teraz(),
            pierwszy: true,
        };
        self.palec(p, 1.0, cx);
    }

    pub fn kolko(&mut self, dy: f32, cx: &mut Context<Self>) {
        self.gesty.zatrzymaj_rozped();
        match self.ekran {
            Ekran::Format => _ = self.odbitki.przewin(-dy),
            Ekran::Zdjecia | Ekran::Sprawdzanie => self.przewin(-dy),
            Ekran::Powiekszenie | Ekran::Start => {}
        }
        cx.notify();
    }

    fn przewin(&mut self, o: f32) {
        let najdalej = self.siatka.najdalej(self.wysokosc_listy());
        let chcialo = self.przewiniecie + o;
        self.przewiniecie = chcialo.clamp(0.0, najdalej);
        if self.przewiniecie != chcialo {
            self.gesty.zatrzymaj_rozped();
        }
    }

    fn zastosuj(&mut self, skutki: Vec<Skutek>) {
        for s in skutki {
            match s {
                Skutek::Przewin(o) => self.przewin(o),
                Skutek::Uaktywnij(nr) => self.uaktywnij(nr),
                Skutek::PoczatekZakresu(nr) => self.zaznacz(nr, true),
                Skutek::Stukniecie(cel) => self.stukniecie(cel),
                Skutek::Ramka { nr, uchwyt, dx, dy } => {
                    self.przesun_ramke(self.kolejnosc[nr], self.miejsce_obrazu(nr), uchwyt, dx, dy);
                }
                Skutek::Suwak(gora) => {
                    let droga = self.wysokosc_listy() - UCHWYT_SUWAKA - 2.0 * BRZEG_SUWAKA;
                    let czesc = ((gora - BRZEG_SUWAKA) / droga.max(1.0)).clamp(0.0, 1.0);
                    self.przewiniecie = czesc * self.siatka.najdalej(self.wysokosc_listy());
                }
                Skutek::Skala { ile, x, y } => {
                    // Stopnie są całkowite, więc zmiana zbiera się, aż wystarczy na jeden.
                    self.zapas_skali *= ile;
                    let nowa = (self.wielkosc as f32 / self.zapas_skali).round() as usize;
                    if nowa != self.wielkosc {
                        self.zapas_skali = 1.0;
                        self.ustaw_wielkosc(nowa, Some((x, y)));
                    }
                }
                // Podziałka jest tylko na pełnym ekranie.
                Skutek::Podzialka(_) => {}
            }
        }
    }

    fn stukniecie(&mut self, cel: Cel) {
        match cel {
            Cel::Tlo | Cel::Suwak(_) | Cel::ObokUchwytu | Cel::Podzialka => self.aktywne = None,
            Cel::Kafelek(nr) => self.otworz_folder(nr),
            Cel::DrukujWszystkie(nr) => self.zapytaj_o_druk(self.zdjecia_grupy(nr), self.grupy[nr].nazwa.clone()),
            // Drugie stuknięcie chowa narzędzia. Zdjęcie zostaje w zamówieniu: stuknięcie nigdy
            // nie kasuje wyboru ani kadru.
            Cel::Zdjecie { aktywne: true, .. } => self.aktywne = None,
            Cel::Zdjecie { nr, .. } => {
                let id = self.kolejnosc[nr];
                if self.uszkodzone(id) {
                    return;
                }
                let kanal = self.kanal_miejsca(nr);
                if self.wybor.pozycja(id, kanal).is_none() {
                    self.wybor.zmien_sztuki(id, kanal, 1);
                }
                self.uaktywnij(nr);
                self.podjedz_do(nr);
            }
            Cel::Zaznaczane(nr) => self.zaznacz(nr, false),
            Cel::Przycisk { nr, co } => self.uzyj_narzedzia(self.kolejnosc[nr], co),
        }
    }

    /// Zdjęcie ucięte krawędzią listy podjeżdża tak, żeby było widać całe z narzędziami.
    fn podjedz_do(&mut self, nr: usize) {
        let skad = self.przewiniecie;
        let dokad = self.siatka.przewiniecie_z_narzedziami(nr, skad, self.wysokosc_listy());
        self.podjazd = (dokad != skad).then_some(Podjazd { od: teraz(), skad, dokad, teraz: skad });
    }

    fn klatka_podjazdu(&mut self, czas: f64) {
        // Listę przewinęło coś innego: podjazd nie może jej szarpać z powrotem.
        let Some(p) = self.podjazd.as_mut().filter(|p| p.teraz == self.przewiniecie) else {
            self.podjazd = None;
            return;
        };
        let t = ((czas - p.od) / CZAS_PODJAZDU).clamp(0.0, 1.0) as f32;
        p.teraz = if t < 1.0 { p.dokad + (p.skad - p.dokad) * (1.0 - t).powi(3) } else { p.dokad };
        self.przewiniecie = p.teraz;
        if t >= 1.0 {
            self.podjazd = None;
        }
    }

    /// Zmienia wielkość podglądów. Zdjęcie spod palców zostaje całe na ekranie, bez palców
    /// aktywne, a gdy go nie widać, pierwsze, które mieściło się w całości.
    pub fn ustaw_wielkosc(&mut self, nowa: usize, palce: Option<(f32, f32)>) {
        let nowa = nowa.clamp(*WIELKOSCI.start(), *WIELKOSCI.end());
        if nowa == self.wielkosc {
            return;
        }
        let krok = if nowa > self.wielkosc { 1 } else { -1 };
        let wysokosc = self.wysokosc_listy();
        let widac = |i: &usize| self.siatka.widac(*i, self.przewiniecie, wysokosc);
        let widoczne = self.siatka.widoczne(self.przewiniecie, wysokosc).filter(widac);
        let gora = |i: usize| self.siatka.pole(i).y - self.przewiniecie;
        let odbitka = |i: usize| (self.kolejnosc[i], self.kanal_miejsca(i));
        let miejsce = |szukana| widoczne.clone().find(|&i| odbitka(i) == szukana);
        let trzymane = self.trzymane.filter(|&(_, przew)| przew == self.przewiniecie);
        let zostaje = trzymane
            .and_then(|(szukana, _)| miejsce(szukana))
            .or_else(|| palce.and_then(|(x, y)| self.siatka.traf(x, y + self.przewiniecie)))
            .or_else(|| self.aktywne().and_then(|id| miejsce((id, self.kanal()))))
            .or_else(|| widoczne.clone().find(|&i| gora(i) >= 0.0))
            .or_else(|| widoczne.clone().next())
            .map(|i| (i, gora(i)));
        let przed = self.siatka.clone();
        self.wielkosc = nowa;
        self.uloz();
        // Przy jednakowych zdjęciach sąsiedni stopień bywa taki sam, a przycisk ma zawsze działać.
        while self.siatka.wyglada_jak(&przed) && WIELKOSCI.contains(&self.wielkosc.saturating_add_signed(krok)) {
            self.wielkosc = self.wielkosc.saturating_add_signed(krok);
            self.uloz();
        }
        if let Some((i, gora)) = zostaje {
            let cel = self.siatka.przewiniecie_z_calym(i, gora, wysokosc);
            self.przewiniecie = cel.clamp(0.0, self.siatka.najdalej(wysokosc));
            self.trzymane = Some(((self.kolejnosc[i], self.kanal_miejsca(i)), self.przewiniecie));
        }
        self.gesty.zatrzymaj_rozped();
    }

    /// Raz na klatkę, przed rysowaniem listy: rozpęd, przytrzymanie i zamówienie podglądów.
    /// Zwraca miejsca do narysowania.
    pub fn klatka(&mut self, window: &mut Window, cx: &mut Context<Self>) -> std::ops::Range<usize> {
        let czas = teraz();
        let skutki = self.gesty.tik(czas);
        self.zastosuj(skutki);
        if let Some(mut pomiar) = self.pomiar.take() {
            pomiar.klatka(self, czas, cx);
            self.pomiar = Some(pomiar);
        }
        self.uloz_w_razie_potrzeby(czas);
        let wysokosc = self.wysokosc_listy();
        self.klatka_podjazdu(czas);
        self.przewiniecie = self.przewiniecie.min(self.siatka.najdalej(wysokosc));

        let (kiedy, gdzie) = std::mem::replace(&mut self.ostatnia_klatka, (czas, self.przewiniecie));
        let predkosc = (self.przewiniecie - gdzie).abs() / (czas - kiedy).clamp(0.001, 1.0) as f32;
        let wolny = self.z_telefonu();
        let szybko = predkosc > if wolny { SZYBKO_Z_TELEFONU } else { SZYBKO };
        let czeka_na_uklad = self.nowe_proporcje.is_some() || !self.nowe_strony.is_empty();
        if szybko || self.gesty.trwa() || self.podjazd.is_some() || self.pomiar.is_some() || czeka_na_uklad {
            window.request_animation_frame();
        }

        let widoczne = self.siatka.widoczne(self.przewiniecie, wysokosc);
        let dalej = self.siatka.widoczne(self.przewiniecie + wysokosc, wysokosc);
        let wczesniej = self.siatka.widoczne((self.przewiniecie - wysokosc).max(0.0), wysokosc);
        let skala = window.scale_factor();
        let potrzebne = |i: usize| {
            let (pole, id, kanal) = (self.siatka.pole(i), self.kolejnosc[i], self.kanal_miejsca(i));
            let kawalek = self.wybor.pozycja(id, kanal).is_some_and(|p| p.pelny && p.swobodny.is_some());
            let obraz = match self.proporcje[plik(id)] {
                0.0 => pole,
                // Kawałek zdjęcia wypełnia całą odbitkę, więc potrzebuje więcej szczegółów.
                _ if kawalek => self.miejsce_obrazu(i).map_or(pole, |m| m.obraz),
                znana => siatka::obraz_w_polu(pole, znana),
            };
            (oryginal(id), Self::bok_podgladu(obraz, skala))
        };
        let ksztalty = widoczne.clone().chain(dalej.clone()).chain(wczesniej.clone()).map(|i| oryginal(self.kolejnosc[i]));
        let ksztalty = ksztalty.filter(|&id| self.proporcje[id as usize] == 0.0 && !self.uszkodzone(id)).collect();
        let foldery = &self.zawartosc.foldery[self.kafle.widoczne(self.przewiniecie, wysokosc)];
        let okladki = foldery.iter().map(|f| (f.okladka, (OKLADKA * skala) as u32));
        // Okno „Edytuj” pokazuje także zdjęcia, których nie ma teraz na liście.
        let w_oknie = if self.okno == Some(Okno::Edycja) { self.zdjecia_na_pasku() } else { Vec::new() };
        let na_pasku = w_oknie.iter().map(|&id| (oryginal(id), (OKLADKA * skala) as u32));
        let na_ekranie: Vec<_> = okladki.chain(widoczne.clone().map(potrzebne)).chain(na_pasku).collect();
        let zapas: Vec<_> =
            dalej.chain(wczesniej).filter(|i| !widoczne.contains(i)).map(potrzebne).collect();
        let widok = Widok { widoczne: &na_ekranie, zapas: &zapas, szybko, wolny, ksztalty };
        self.podglady.zamow(widok, &self.zdjecia, window, cx);
        let na_liscie = widoczne.clone().map(|i| (self.kolejnosc[i], self.kanal_miejsca(i), self.siatka.pole(i)));
        let na_pasku = w_oknie.into_iter().map(|id| (id, self.kanal(), NA_PASKU_POLE));
        let pola: Vec<_> = na_liscie.chain(na_pasku).collect();
        self.obrob(&pola, window, cx);
        widoczne
    }

    /// Położenie uchwytu suwaka od góry listy. `None`, gdy wszystko mieści się na ekranie.
    pub fn uchwyt_suwaka(&self) -> Option<f32> {
        let najdalej = self.siatka.najdalej(self.wysokosc_listy());
        let droga = self.wysokosc_listy() - UCHWYT_SUWAKA - 2.0 * BRZEG_SUWAKA;
        (najdalej > 0.0 && droga > 0.0).then_some(BRZEG_SUWAKA + self.przewiniecie / najdalej * droga)
    }
}
