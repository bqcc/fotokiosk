//! Stan kiosku i wszystko, co klient może w nim zmienić. Rysowanie jest w `ekrany`.

use crate::{
    czesci::Dotykane,
    dotyk::{Faza, Palec, teraz},
    formaty::{Odbitki, WidokFormatow},
    kafelki::OKLADKA,
    odlozone::{self, Odlozone, Zapisana},
    podglady::{Podglady, Widok, Wynik},
    pomiar::Pomiar,
};
use gpui::{App, Bounds, Context, Pixels, Window, point, px};
use nosniki::{Nosnik, Plik, Pominiete, Rodzaj};
use rdzen::{
    Prostokat,
    foldery::{Kafle, Zawartosc},
    gesty::{Cel, Gesty, Skutek},
    kadr::Kadr,
    produkty::{Kanal, Produkt},
    siatka::{self, Czesc, NIEZNANA_PROPORCJA, Siatka, WIELKOSC_NA_START, WIELKOSCI},
    wybor::{NAJWIECEJ_FORMATOW, Pozycja, Wybor, ZdjecieId},
};
use zlecenia::Wysylka;
use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    ffi::OsString,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

/// Szerokość suwaka po prawej stronie listy.
pub const SUWAK: f32 = 64.0;
pub const UCHWYT_SUWAKA: f32 = 120.0;
/// Odstęp suwaka od górnej i dolnej krawędzi listy.
pub const BRZEG_SUWAKA: f32 = 8.0;
/// Powyżej tej prędkości (piksele na sekundę) nie widać szczegółów, wystarczą miniatury.
const SZYBKO: f32 = 2500.0;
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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Okno {
    CzyZakonczyc,
    Podsumowanie,
    /// Włożono inny nośnik w trakcie zlecenia.
    NoweZlecenie,
    /// Obecnego zlecenia nie dało się zapisać, więc nowe by je skasowało.
    NieOdlozono,
    /// Z tego nośnika jest zlecenie odłożone w ciągu ostatnich 24 godzin.
    Przywrocic,
    /// Zdjęcia się przygotowują.
    Wysylanie,
    Wyslane,
    /// Powód jest w `niepowodzenie`.
    NieWyslano,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sortowanie {
    Najnowsze,
    /// Folder po folderze, jak w Eksploratorze Windows.
    Foldery,
}

pub enum Wiadomosc {
    Nosniki(nosniki::Zmiana),
    Porcja(u32, Vec<Plik>),
    KoniecListy(u32, std::io::Result<Pominiete>),
    Proporcje(u32, Vec<(ZdjecieId, f32)>),
    Podglad(Wynik),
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
    pub nosnik: Option<Nosnik>,
    pub odlaczony: bool,

    /// Włożony w trakcie zlecenia, czeka na odpowiedź klienta.
    pub czeka: Option<Nosnik>,
    folder_odlozonych: PathBuf,
    /// Znalezione dla tego nośnika i czas od odłożenia.
    pub odlozone: Option<(Odlozone, Duration)>,
    /// Pozycje wracającego zlecenia, których zdjęć lista jeszcze nie podała.
    do_przywrocenia: HashMap<(String, u64), Vec<(Kanal, Pozycja)>>,
    przywrocone: bool,

    sesja: u32,
    /// Przerywa wątki czytające ten nośnik.
    przerwij: Arc<AtomicBool>,
    pub zdjecia: Vec<Plik>,
    /// Szerokość / wysokość każdego zdjęcia. Zero: jeszcze nieznana.
    proporcje: Vec<f32>,
    /// Miejsce na ekranie -> numer zdjęcia.
    pub kolejnosc: Vec<ZdjecieId>,
    pub sortowanie: Sortowanie,
    /// Nazwy kolejnych folderów od nośnika do tego, który widać. Bez litery dysku, bo ten sam
    /// pendrive może wrócić pod inną.
    pub otwarty: Vec<OsString>,
    /// Przewinięcie w każdym folderze powyżej otwartego. Powrót trafia w to samo miejsce.
    wyzej: Vec<f32>,
    /// Co jest w otwartym folderze. Puste, gdy lista pokazuje najnowsze.
    pub zawartosc: Zawartosc,
    /// Układ folderów nad zdjęciami.
    pub kafle: Kafle,
    pub lista_gotowa: bool,
    pub blad_listy: Option<String>,
    pub pominiete: Pominiete,

    /// Widać kolumnę z zamówieniem. Schowana oddaje miejsce zdjęciom.
    pub zamowienie: bool,
    pub widok_formatow: WidokFormatow,
    pub odbitki: Odbitki,
    pub formaty: Vec<Kanal>,
    pub format: usize,
    pub wybor: Wybor,
    /// Jedyne zdjęcie, którego ramkę można przesuwać bez przytrzymania.
    pub aktywne: Option<ZdjecieId>,

    pub gesty: Gesty,
    palce_listy: HashSet<u32>,
    pub przewiniecie: f32,
    ostatnia_klatka: (f64, f32),
    pub wielkosc: usize,
    zapas_skali: f32,
    /// Zdjęcie, którego trzyma się zmiana wielkości, i przewinięcie zaraz po niej.
    /// Dzięki temu kilka stopni z rzędu nie gubi zdjęcia po drodze.
    trzymane: Option<(ZdjecieId, f32)>,
    /// Układ ostatniej narysowanej klatki. Palec trafia w to, co klient widzi.
    pub siatka: Siatka,
    siatka_dla: (f32, f32),
    /// Od kiedy na układ czekają nowo poznane proporcje.
    nowe_proporcje: Option<f64>,
    /// Miejsce listy w oknie, ustalane przy rysowaniu.
    pub pole_listy: Rc<Cell<Bounds<Pixels>>>,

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
        wysylka: Option<Wysylka>,
        pomiar: Option<Pomiar>,
    ) -> Self {
        Self {
            produkty,
            ekran: Ekran::Start,
            okno: None,
            uwaga: false,
            nr_uwagi: 0,
            nosniki: Vec::new(),
            nosnik: None,
            odlaczony: false,
            czeka: None,
            folder_odlozonych,
            odlozone: None,
            do_przywrocenia: HashMap::new(),
            przywrocone: false,
            sesja: 0,
            przerwij: Arc::default(),
            zdjecia: Vec::new(),
            proporcje: Vec::new(),
            kolejnosc: Vec::new(),
            sortowanie: Sortowanie::Najnowsze,
            otwarty: Vec::new(),
            wyzej: Vec::new(),
            zawartosc: Zawartosc::default(),
            kafle: Kafle::default(),
            lista_gotowa: false,
            blad_listy: None,
            pominiete: Pominiete::default(),
            zamowienie: true,
            widok_formatow: WidokFormatow::Lista,
            odbitki: Odbitki::default(),
            formaty: Vec::new(),
            format: 0,
            wybor: Wybor::default(),
            aktywne: None,
            gesty: Gesty::default(),
            palce_listy: HashSet::new(),
            przewiniecie: 0.0,
            ostatnia_klatka: (0.0, 0.0),
            wielkosc: WIELKOSC_NA_START,
            zapas_skali: 1.0,
            trzymane: None,
            siatka: Siatka::default(),
            siatka_dla: (0.0, 0.0),
            nowe_proporcje: None,
            pole_listy: Rc::default(),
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
                self.zdjecia.extend(pliki);
                self.proporcje.resize(self.zdjecia.len(), 0.0);
                self.dopasuj_przywracane(od);
                self.posortuj();
            }
            Wiadomosc::KoniecListy(sesja, wynik) if sesja == self.sesja => {
                self.lista_gotowa = true;
                match wynik {
                    Ok(pominiete) => self.pominiete = pominiete,
                    Err(e) => self.blad_listy = Some(e.to_string()),
                }
                if let Some(p) = &mut self.pomiar {
                    p.lista(self.zdjecia.len());
                }
                self.mierz();
            }
            Wiadomosc::Proporcje(sesja, znane) if sesja == self.sesja => {
                znane.into_iter().for_each(|(id, p)| self.poznaj_proporcje(id, p));
            }
            Wiadomosc::Podglad(wynik) => {
                if let Some((id, p)) = self.podglady.przyjmij(wynik, window, cx) {
                    self.poznaj_proporcje(id, p);
                }
            }
            // Wątki kończą w dowolnej kolejności, a licznik ma tylko rosnąć.
            Wiadomosc::Postep(sesja, gotowe) if sesja == self.sesja => self.postep.0 = self.postep.0.max(gotowe),
            Wiadomosc::Wyslane(sesja, wynik) if sesja == self.sesja => self.po_wyslaniu(wynik),
            Wiadomosc::Porcja(..)
            | Wiadomosc::KoniecListy(..)
            | Wiadomosc::Proporcje(..)
            | Wiadomosc::Postep(..)
            | Wiadomosc::Wyslane(..) => {}
        }
        cx.notify();
    }

    fn nowe_nosniki(&mut self, zmiana: nosniki::Zmiana, window: &mut Window, cx: &mut Context<Self>) {
        let nosniki::Zmiana { nosniki: lista, mut wlozony } = zmiana;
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

    fn przenies(&mut self, skad: &Nosnik, dokad: Nosnik) {
        if skad.sciezka != dokad.sciezka {
            for plik in &mut self.zdjecia {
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
            let wynik = nosniki::czytaj_liste(&korzen, &przerwij, porcja);
            _ = kanal.send_blocking(Wiadomosc::KoniecListy(sesja, wynik));
        });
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
        self.zdjecia.clear();
        self.proporcje.clear();
        self.nowe_proporcje = None;
        self.kolejnosc.clear();
        self.trzymane = None;
        self.siatka = Siatka::default();
        self.czeka = None;
        self.odlozone = None;
        self.do_przywrocenia.clear();
        self.przywrocone = false;
        self.sortowanie = Sortowanie::Najnowsze;
        self.otwarty.clear();
        self.wyzej.clear();
        self.zawartosc = Zawartosc::default();
        self.kafle = Kafle::default();
        self.lista_gotowa = false;
        self.blad_listy = None;
        self.pominiete = Pominiete::default();
        self.nosnik = None;
        self.odlaczony = false;
        self.zamowienie = true;
        self.widok_formatow = WidokFormatow::Lista;
        self.odbitki.zacznij_od_nowa();
        self.formaty.clear();
        self.format = 0;
        self.wybor.wyczysc();
        self.aktywne = None;
        self.zapomnij_palce();
        self.przewiniecie = 0.0;
        self.wielkosc = WIELKOSC_NA_START;
    }

    /// Rozpoczęty gest dotyczył tego, czego już nie ma na ekranie.
    fn zapomnij_palce(&mut self) {
        self.gesty = Gesty::default();
        self.palce_listy.clear();
    }

    pub fn przejdz(&mut self, ekran: Ekran, cx: &mut Context<Self>) {
        self.ekran = ekran;
        self.uwaga = false;
        self.zapomnij_palce();
        cx.notify();
    }

    pub fn przelacz_zamowienie(&mut self, cx: &mut Context<Self>) {
        self.zamowienie = !self.zamowienie;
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
        !self.lista_gotowa && !self.do_przywrocenia.is_empty()
    }

    fn wyslij(&mut self, wysylka: Arc<Wysylka>) {
        let produkty = self.wybrane_produkty();
        let pozycja = |(id, kanal, p): (ZdjecieId, Kanal, &Pozycja)| {
            // Pozycje w formacie, z którego klient zrezygnował, nie są liczone ani wysyłane.
            let produkt = produkty.iter().find(|x| x.kanal == kanal)?;
            let plik = &self.zdjecia[id as usize];
            let (dluzszy, krotszy) = produkt.piksele();
            Some(zlecenia::Pozycja {
                plik: plik.sciezka.clone(),
                rozmiar: plik.rozmiar,
                zmieniony: plik.zmieniony,
                kanal,
                tiraz: produkt.tiraz,
                odbitka: obraz::Odbitka { dluzszy, krotszy, jakosc: produkt.jakosc_jpg },
                sztuki: p.sztuki,
                kadr: p.kadr,
            })
        };
        let pozycje: Vec<_> = self.wybor.pozycje().filter_map(pozycja).collect();
        self.przerwij_wysylke = Arc::default();
        self.postep = (0, pozycje.len());
        self.niepowodzenie = None;
        self.okno = Some(Okno::Wysylanie);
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
        self.okno = match wynik {
            Ok(numer) => {
                // Odłożona kopia zniknęłaby dopiero po „Zakończ”. Do tego czasu klient mógłby
                // wyjąć nośnik, włożyć go znowu i zamówić to samo drugi raz.
                if let Some(nosnik) = self.nosnik.as_ref().filter(|_| self.przywrocone) {
                    odlozone::usun(&self.folder_odlozonych, nosnik);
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

    /// Zabiera złe zdjęcia z zamówienia i pokazuje podsumowanie z nową ceną.
    fn usun_zle_zdjecia(&mut self) {
        let zle: HashSet<_> = self.zle_zdjecia().iter().cloned().collect();
        let usuwane: Vec<_> = self.wybor.pozycje().filter(|p| zle.contains(&self.zdjecia[p.0 as usize].sciezka)).collect();
        let usuwane: Vec<_> = usuwane.into_iter().map(|(id, kanal, p)| (id, kanal, -(p.sztuki as i32))).collect();
        usuwane.into_iter().for_each(|(id, kanal, zmiana)| self.wybor.zmien_sztuki(id, kanal, zmiana));
        self.niepowodzenie = None;
        self.aktywne = None;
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

    /// Lewy przycisk okna: nic się nie zmienia.
    pub fn okno_zostan(&mut self, cx: &mut Context<Self>) {
        match self.okno.take() {
            // Okno zniknie, gdy wątek naprawdę skończy. Mógł już zdążyć zapisać zlecenie.
            Some(Okno::Wysylanie) => {
                self.przerwij_wysylke.store(true, Ordering::Relaxed);
                self.okno = Some(Okno::Wysylanie);
            }
            Some(Okno::NieWyslano) => self.okno = self.pytanie_o_nowe(),
            Some(Okno::NoweZlecenie | Okno::NieOdlozono) => {
                self.czeka = None;
                // Pytanie, które przerwało włożenie nośnika.
                self.okno = self.odlozone.is_some().then_some(Okno::Przywrocic);
            }
            // Odłożone zlecenie zostaje na dysku do końca swoich 24 godzin.
            Some(Okno::Przywrocic) => self.odlozone = None,
            Some(Okno::CzyZakonczyc | Okno::Podsumowanie | Okno::Wyslane) | None => {}
        }
        cx.notify();
    }

    /// Prawy przycisk okna.
    pub fn okno_dalej(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.okno {
            Some(Okno::NieWyslano) if !self.zle_zdjecia().is_empty() => self.usun_zle_zdjecia(),
            Some(Okno::Podsumowanie | Okno::NieWyslano) if let Some(wysylka) = self.wysylka.clone() => {
                self.wyslij(wysylka);
            }
            Some(Okno::CzyZakonczyc | Okno::Podsumowanie | Okno::Wyslane) => self.zakoncz(window, cx),
            Some(Okno::NoweZlecenie) if self.odloz().is_err() => self.okno = Some(Okno::NieOdlozono),
            Some(Okno::NoweZlecenie | Okno::NieOdlozono) => {
                self.okno = None;
                if let Some(nowy) = self.czeka.take() {
                    self.otworz(nowy, window, cx);
                }
            }
            Some(Okno::Przywrocic) => self.przywroc(),
            Some(Okno::Wysylanie | Okno::NieWyslano) | None => {}
        }
        cx.notify();
    }

    /// Zapisuje obecny wybór na 24 godziny. Bez wybranych zdjęć nie ma czego odkładać.
    fn odloz(&self) -> std::io::Result<()> {
        let Some(nosnik) = &self.nosnik else { return Ok(()) };
        let mut pozycje: Vec<_> = self
            .wybor
            .pozycje()
            .map(|(id, kanal, p)| Zapisana { plik: self.znak_pliku(id), kanal, pozycja: *p })
            .collect();
        // Zdjęcia z przywracanego zlecenia, do których lista jeszcze nie doszła.
        for (plik, zapisane) in &self.do_przywrocenia {
            let zapisane = zapisane.iter();
            pozycje.extend(zapisane.map(|&(kanal, pozycja)| Zapisana { plik: plik.clone(), kanal, pozycja }));
        }
        if pozycje.is_empty() {
            return Ok(());
        }
        let zlecenie = Odlozone { formaty: self.formaty.clone(), pozycje };
        odlozone::zapisz(&self.folder_odlozonych, nosnik, &zlecenie)
    }

    /// Po czym poznać to samo zdjęcie po ponownym włożeniu nośnika.
    fn znak_pliku(&self, id: ZdjecieId) -> (String, u64) {
        let plik = &self.zdjecia[id as usize];
        let korzen = self.nosnik.as_ref().map(|n| n.sciezka.as_path());
        let sciezka = korzen.and_then(|k| plik.sciezka.strip_prefix(k).ok()).unwrap_or(&plik.sciezka);
        (sciezka.to_string_lossy().into_owned(), plik.rozmiar)
    }

    fn przywroc(&mut self) {
        self.okno = None;
        let Some((zlecenie, _)) = self.odlozone.take() else { return };
        // Od odłożenia zlecenia lista produktów mogła się zmienić.
        let jest = |kanal: &Kanal| self.produkty.iter().any(|p| p.kanal == *kanal);
        self.formaty = zlecenie.formaty.into_iter().filter(jest).take(NAJWIECEJ_FORMATOW).collect();
        self.format = 0;
        for z in zlecenie.pozycje.into_iter().filter(|z| jest(&z.kanal)) {
            self.do_przywrocenia.entry(z.plik).or_default().push((z.kanal, z.pozycja));
        }
        self.przywrocone = true;
        self.dopasuj_przywracane(0);
        if !self.formaty.is_empty() {
            self.ekran = Ekran::Zdjecia;
        }
    }

    /// Wstawia odłożone pozycje dla zdjęć z listy, od numeru `od`.
    fn dopasuj_przywracane(&mut self, od: usize) {
        for id in od..self.zdjecia.len() {
            if self.do_przywrocenia.is_empty() {
                return;
            }
            let id = id as ZdjecieId;
            for (kanal, pozycja) in self.do_przywrocenia.remove(&self.znak_pliku(id)).unwrap_or_default() {
                self.wybor.wstaw(id, kanal, pozycja);
            }
        }
    }

    /// Ile zdjęć z odłożonego zlecenia zniknęło z nośnika.
    pub fn brakuje(&self) -> usize {
        if self.lista_gotowa && self.blad_listy.is_none() { self.do_przywrocenia.len() } else { 0 }
    }

    // ---- układ listy

    /// Najpierw zdjęcia z otwartego folderu, potem cała reszta nośnika.
    fn mierz(&self) {
        let mut znane: Vec<_> = self.proporcje.iter().map(|&p| p != 0.0).collect();
        let kolejno = self.kolejnosc.iter().copied().chain(0..self.zdjecia.len() as ZdjecieId);
        let nieznane = kolejno.filter(|&id| !std::mem::replace(&mut znane[id as usize], true));
        let nieznane = nieznane.map(|id| (id, self.zdjecia[id as usize].sciezka.clone())).collect();
        let (sesja, kanal) = (self.sesja, self.kanal.clone());
        self.podglady.mierz(nieznane, self.przerwij.clone(), move |znane| {
            kanal.send_blocking(Wiadomosc::Proporcje(sesja, znane)).is_ok()
        });
    }

    fn poznaj_proporcje(&mut self, id: ZdjecieId, proporcja: f32) {
        let stara = &mut self.proporcje[id as usize];
        if (*stara - proporcja).abs() > 0.005 {
            *stara = proporcja;
            self.nowe_proporcje.get_or_insert_with(teraz);
        }
    }

    fn uloz(&mut self) {
        // Dopóki u góry widać foldery, one stoją w miejscu, a zdjęcia pod nimi mogą się przesunąć.
        let sa_foldery = self.przewiniecie < self.kafle.wysokosc();
        let kotwica = self.siatka.kotwica(self.przewiniecie).filter(|_| !sa_foldery);
        let proporcja = |&id: &ZdjecieId| match self.proporcje[id as usize] {
            0.0 => NIEZNANA_PROPORCJA,
            znana => znana,
        };
        let proporcje: Vec<_> = self.kolejnosc.iter().map(proporcja).collect();
        self.siatka_dla = (self.szerokosc_listy(), self.wysokosc_listy());
        self.kafle = Kafle::nowe(self.zawartosc.foldery.len(), self.siatka_dla.0);
        self.siatka = self.siatka.odswiezona(
            &proporcje,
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
        let wysokosc = self.wysokosc_listy();
        let okno = self.siatka_dla != (self.szerokosc_listy(), wysokosc);
        let zdjecia = self.nowe_proporcje.is_some_and(|od| {
            let okolica = self.siatka.widoczne(self.przewiniecie - wysokosc, 3.0 * wysokosc);
            let znane = || {
                self.kolejnosc[okolica]
                    .iter()
                    .all(|&id| self.proporcje[id as usize] != 0.0 || self.podglady.uszkodzone(id))
            };
            // Pod palcem, który trzyma zdjęcie, nic nie może się przesunąć.
            !self.gesty.trzyma() && (czas - od > CZEKAJ_NA_PROPORCJE || znane())
        });
        if okno || zdjecia {
            self.uloz();
        }
    }

    fn posortuj(&mut self) {
        let z = &self.zdjecia;
        match self.sortowanie {
            Sortowanie::Najnowsze => {
                self.zawartosc = Zawartosc::default();
                self.kolejnosc = (0..z.len() as ZdjecieId).collect();
                self.kolejnosc.sort_by(|&a, &b| {
                    let (a, b) = (&z[a as usize], &z[b as usize]);
                    b.zmieniony.cmp(&a.zmieniony).then_with(|| a.sciezka.cmp(&b.sciezka))
                });
            }
            Sortowanie::Foldery => {
                let korzen = self.nosnik.as_ref().map_or(Path::new(""), |n| &n.sciezka);
                let sciezki = z.iter().map(|p| p.sciezka.strip_prefix(korzen).unwrap_or(&p.sciezka));
                self.zawartosc = Zawartosc::nowa(sciezki, &self.otwarty);
                self.kolejnosc.clone_from(&self.zawartosc.zdjecia);
            }
        }
        // Miejsca na liście znaczą już co innego, więc rozpoczęty gest przepada.
        self.gesty = Gesty::default();
        self.uloz();
    }

    pub fn ustaw_sortowanie(&mut self, s: Sortowanie, cx: &mut Context<Self>) {
        if self.sortowanie != s {
            self.sortowanie = s;
            self.pokaz_od(0.0);
            cx.notify();
        }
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

    /// Kadr do pokazania i informacja, czy ustawił go klient. `None`, dopóki nie ma podglądu.
    pub fn kadr(&self, id: ZdjecieId) -> Option<(Kadr, bool)> {
        let kanal = self.kanal();
        if let Some(kadr) = self.wybor.pozycja(id, kanal)?.kadr {
            return Some((kadr, true));
        }
        let zdjecie = self.podglady.daj(id)?.proporcja();
        let odbitka = self.produkt(kanal).proporcja(zdjecie >= 1.0);
        Some((Kadr::domyslny(zdjecie, odbitka), false))
    }

    // ---- lista i dotyk

    fn szerokosc_listy(&self) -> f32 {
        (f32::from(self.pole_listy.get().size.width) - SUWAK).max(300.0)
    }

    pub fn wysokosc_listy(&self) -> f32 {
        f32::from(self.pole_listy.get().size.height)
    }

    /// Miejsce zdjęcia we współrzędnych całej listy.
    pub fn miejsce_obrazu(&self, i: usize) -> Option<Prostokat> {
        let wpis = self.podglady.daj(self.kolejnosc[i])?;
        Some(siatka::obraz_w_polu(self.siatka.pole(i), wpis.proporcja()))
    }

    fn cel(&self, x: f32, y: f32) -> Cel {
        if x >= f32::from(self.pole_listy.get().size.width) - SUWAK {
            return Cel::Suwak;
        }
        let y = y + self.przewiniecie;
        if let Some(cel) = self.rog_aktywnego(x, y) {
            return cel;
        }
        if let Some(nr) = self.kafle.traf(x, y) {
            return Cel::Kafelek(nr);
        }
        let Some((nr, czesc)) = self.siatka.traf(x, y) else { return Cel::Tlo };
        let id = self.kolejnosc[nr];
        let zaznaczone = self.wybor.pozycja(id, self.kanal()).is_some();
        match czesc {
            Czesc::Minus if zaznaczone => Cel::Przycisk { nr, zmiana: -1 },
            Czesc::Plus if zaznaczone => Cel::Przycisk { nr, zmiana: 1 },
            _ => {
                let ramka = self.miejsce_obrazu(nr).zip(self.kadr(id));
                let ramka = ramka.and_then(|(obraz, (kadr, _))| siatka::uchwyt(obraz, kadr, x, y));
                Cel::Zdjecie { nr, aktywne: self.aktywne == Some(id), ramka }
            }
        }
    }

    /// Rogi ramki wystają poza zdjęcie, więc aktywne sprawdzamy, zanim zapytamy, co leży pod palcem.
    fn rog_aktywnego(&self, x: f32, y: f32) -> Option<Cel> {
        let id = self.aktywne?;
        let nr = self.kolejnosc.iter().position(|&k| k == id)?;
        let (obraz, (kadr, _)) = self.miejsce_obrazu(nr).zip(self.kadr(id))?;
        let ramka = self.siatka.rog(nr, obraz, kadr, x, y)?;
        Some(Cel::Zdjecie { nr, aktywne: true, ramka: Some(ramka) })
    }

    /// Część ekranu, w której sami rozpoznajemy gesty: lista zdjęć albo odbitki 1:1.
    fn pole_gestow(&self) -> Option<Bounds<Pixels>> {
        match self.ekran {
            Ekran::Zdjecia => Some(self.pole_listy.get()),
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
        let cel = |k: &Self| if poziomo { k.odbitki.cel(x, y) } else { k.cel(x, y) };
        let cel = (p.faza == Faza::Nacisk).then(|| cel(self));
        let (x, y) = if poziomo { (y, x) } else { (x, y) };
        let skutki = match p.faza {
            Faza::Nacisk => {
                self.trzymane = None;
                let cel = cel.unwrap_or(Cel::Tlo);
                self.gesty.nacisk(p.id, x, y, p.czas, cel, p.pierwszy)
            }
            Faza::Ruch => self.gesty.ruch(p.id, x, y, p.czas),
            Faza::Puszczenie => self.gesty.puszczenie(p.id, x, y, p.czas),
            Faza::Anulowanie => {
                self.gesty.anulowanie(p.id);
                Vec::new()
            }
        };
        if poziomo {
            self.gest_na_odbitkach(skutki);
        } else {
            self.zastosuj(skutki);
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
        if self.ekran == Ekran::Format {
            self.odbitki.przewin(-dy);
        } else {
            self.przewin(-dy);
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
                Skutek::Uaktywnij(nr) => self.aktywne = Some(self.kolejnosc[nr]),
                Skutek::Stukniecie(cel) => self.stukniecie(cel),
                Skutek::Ramka { nr, uchwyt, dx, dy } => {
                    let id = self.kolejnosc[nr];
                    let miejsce = self.miejsce_obrazu(nr);
                    if let Some((obraz, (kadr, _))) = miejsce.zip(self.kadr(id)) {
                        let nowy = kadr.przeciagnij(uchwyt, dx / obraz.szer, dy / obraz.wys);
                        // Ramka przy krawędzi mogła ani drgnąć. Wtedy nadal wysyłamy całe zdjęcie.
                        if nowy != kadr {
                            self.wybor.ustaw_kadr(id, self.kanal(), nowy);
                        }
                    }
                }
                Skutek::Suwak(y) => {
                    let droga = self.wysokosc_listy() - UCHWYT_SUWAKA - 2.0 * BRZEG_SUWAKA;
                    let czesc = ((y - BRZEG_SUWAKA - UCHWYT_SUWAKA / 2.0) / droga.max(1.0)).clamp(0.0, 1.0);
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
            }
        }
    }

    fn stukniecie(&mut self, cel: Cel) {
        match cel {
            Cel::Tlo | Cel::Suwak => self.aktywne = None,
            Cel::Kafelek(nr) => self.otworz_folder(nr),
            Cel::Zdjecie { nr, .. } => {
                let id = self.kolejnosc[nr];
                if self.podglady.uszkodzone(id) {
                    return;
                }
                // Stuknięcie nigdy nie kasuje wyboru ani kadru.
                if self.wybor.pozycja(id, self.kanal()).is_none() {
                    self.wybor.zmien_sztuki(id, self.kanal(), 1);
                }
                self.aktywne = Some(id);
            }
            Cel::Przycisk { nr, zmiana } => {
                let id = self.kolejnosc[nr];
                self.wybor.zmien_sztuki(id, self.kanal(), zmiana);
                let zostalo = self.wybor.pozycja(id, self.kanal()).is_some();
                self.aktywne = zostalo.then_some(id);
            }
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
        let miejsce = |id| widoczne.clone().find(|&i| self.kolejnosc[i] == id);
        let trzymane = self.trzymane.filter(|&(_, przew)| przew == self.przewiniecie);
        let zostaje = trzymane
            .and_then(|(id, _)| miejsce(id))
            .or_else(|| palce.and_then(|(x, y)| Some(self.siatka.traf(x, y + self.przewiniecie)?.0)))
            .or_else(|| self.aktywne.and_then(miejsce))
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
            self.trzymane = Some((self.kolejnosc[i], self.przewiniecie));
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
        self.przewiniecie = self.przewiniecie.min(self.siatka.najdalej(wysokosc));

        let (kiedy, gdzie) = std::mem::replace(&mut self.ostatnia_klatka, (czas, self.przewiniecie));
        let predkosc = (self.przewiniecie - gdzie).abs() / (czas - kiedy).clamp(0.001, 1.0) as f32;
        let szybko = predkosc > SZYBKO;
        if szybko || self.gesty.trwa() || self.pomiar.is_some() || self.nowe_proporcje.is_some() {
            window.request_animation_frame();
        }

        let widoczne = self.siatka.widoczne(self.przewiniecie, wysokosc);
        let dalej = self.siatka.widoczne(self.przewiniecie + wysokosc, wysokosc);
        let wczesniej = self.siatka.widoczne((self.przewiniecie - wysokosc).max(0.0), wysokosc);
        let skala = window.scale_factor();
        let potrzebne = |i: usize| {
            let (pole, id) = (self.siatka.pole(i), self.kolejnosc[i]);
            let proporcja = self.proporcje[id as usize];
            let obraz = if proporcja == 0.0 { pole } else { siatka::obraz_w_polu(pole, proporcja) };
            (id, (obraz.szer.max(obraz.wys) * skala) as u32)
        };
        let foldery = &self.zawartosc.foldery[self.kafle.widoczne(self.przewiniecie, wysokosc)];
        let okladki = foldery.iter().map(|f| (f.okladka, (OKLADKA * skala) as u32));
        let na_ekranie: Vec<_> = okladki.chain(widoczne.clone().map(potrzebne)).collect();
        let zapas: Vec<_> =
            dalej.chain(wczesniej).filter(|i| !widoczne.contains(i)).map(potrzebne).collect();
        let widok = Widok { widoczne: &na_ekranie, zapas: &zapas, szybko };
        self.podglady.zamow(widok, &self.zdjecia, window, cx);
        widoczne
    }

    /// Położenie uchwytu suwaka od góry listy. `None`, gdy wszystko mieści się na ekranie.
    pub fn uchwyt_suwaka(&self) -> Option<f32> {
        let najdalej = self.siatka.najdalej(self.wysokosc_listy());
        let droga = self.wysokosc_listy() - UCHWYT_SUWAKA - 2.0 * BRZEG_SUWAKA;
        (najdalej > 0.0 && droga > 0.0).then_some(BRZEG_SUWAKA + self.przewiniecie / najdalej * droga)
    }
}
