//! Lista zdjęć narysowana bezpośrednio. Położenie każdego zdjęcia jest już policzone w
//! `rdzen::siatka`, więc nie ma po co budować z niego drzewa elementów i układać go drugi raz.
//! W każdej klatce przewijania to najwięcej pracy, a kiosk ma słaby procesor.

use crate::{
    aplikacja::{Kiosk, Miejsce, Okno, PODZIALKA, STOPIEN},
    edycja::NA_PASKU,
    ekrany::{sztuk, zdjec},
    ikony,
    motyw::*,
    styl,
};
use gpui::{
    App, BorderStyle, Bounds, Corners, Edges, FontWeight, PaintQuad, Pixels, RenderImage, Rgba, ShapedLine,
    SharedString, TextAlign, TextRun, TransformationMatrix, Window, canvas, fill, font, point, prelude::*, px, quad, rgb, rgba, size, transparent_black,
};
use rdzen::{
    Prostokat, chmurki,
    gesty::Cel,
    kadr::Kadr,
    obrobka::NAJWIEKSZY_KAT,
    produkty::Kanal,
    siatka::{Narzedzie, Panel, bok_rogu, drukuj_wszystkie, ramka_na_ekranie},
    wybor::{ZdjecieId, numer_kopii},
    zaznaczenie::Zakres,
};
use std::{collections::HashSet, sync::Arc};

/// O tyle karta wybranego zdjęcia wystaje poza nie. Dwie sąsiednie nie mogą się zetknąć,
/// więc musi być mniejszy niż połowa `ODSTEP` z `siatka.rs`.
const ZAPAS_KARTY: f32 = 6.0;
/// Ptaszek wybranego zdjęcia: średnica z białą obwódką i to, o ile jego środek leży w głąb
/// zdjęcia. Reszta wystaje na tło, ale nie dosięga sąsiedniego zdjęcia.
const PTASZEK: f32 = 64.0;
const PTASZEK_W_GLAB: f32 = 10.0;
/// Kwadrat do zaznaczania stoi w tym samym rogu co ptaszek, ale cały na zdjęciu.
const POLE_WYBORU: f32 = 56.0;
/// Chmurka z zamówieniem w innym formacie: wysokość i to, ile z niej wystaje nad zdjęcie.
const CHMURKA: f32 = 40.0;
const CHMURKA_NAD: f32 = 26.0;
/// Krycie tła i napisu chmurek na zdjęciu, które klient kadruje, i wtedy, gdy trzyma ramkę.
const CHMURKA_NA_AKTYWNYM: (u32, u32) = (0x8C, 0xF0);
const CHMURKA_PRZY_RAMCE: (u32, u32) = (0x33, 0x80);
/// Miejsce na jedno zdjęcie w oknie „Edytuj” i wysokość samego obrazka.
const NA_PASKU_SZER: f32 = 173.0;
const NA_PASKU_WYS: f32 = 150.0;
pub const NA_PASKU_POLE: Prostokat = Prostokat { x: 0.0, y: 0.0, szer: NA_PASKU_SZER, wys: NA_PASKU_WYS };
const KRESKA: f32 = 14.0;
const PRZERWA: f32 = 10.0;

/// Dłuższy bok zdjęcia, które wystaje z narysowanego folderu.
pub const OKLADKA: f32 = 132.0;

enum Zdjecie {
    Jest(Obrazek),
    /// `true`: potrwa to dłużej niż mgnienie, więc widać zegar.
    Wczytuje(bool),
    Uszkodzone,
}

/// Zdjęcie z ramką kadru albo z białymi paskami.
struct Obrazek {
    obraz: Arc<RenderImage>,
    miejsce: Miejsce,
    ramka: Option<Ramka>,
    /// Linie trójpodziału na gotowej odbitce, gdy klient obraca zdjęcie, a ramki nie ma.
    linie: bool,
}

struct Ramka {
    kadr: Kadr,
    /// Ustawił ją klient. Bez tego to tylko propozycja i wysyłamy całe zdjęcie.
    klienta: bool,
    /// Klient właśnie ją przesuwa albo obraca zdjęcie pod nią.
    trzymana: bool,
    /// Bez proporcji papieru: uchwyty ma też na bokach, a puste rogi w środku będą białe.
    dowolna: bool,
}

/// Zdjęcie zamówione na papierze, na który klient teraz wybiera.
struct Wybrane {
    sztuki: u32,
    /// Ma pod sobą narzędzia zamiast samej liczby sztuk.
    aktywne: bool,
}

/// Tryb zaznaczania: kwadrat w rogu zdjęcia.
struct DoZaznaczenia {
    zaznaczone: bool,
    /// Od tego zdjęcia zaczyna się zakres.
    poczatek: bool,
}

/// Zamówienie w innym formacie, od napisu, który mówi najwięcej, do najkrótszego.
struct Chmurka {
    napis: SharedString,
    skrot: SharedString,
}

/// Wszystko, czego trzeba do narysowania jednego zdjęcia, we współrzędnych całej listy.
struct Kafelek {
    pole: Prostokat,
    pasek: Prostokat,
    sztuki: Prostokat,
    zdjecie: Zdjecie,
    wybrane: Option<Wybrane>,
    do_zaznaczenia: Option<DoZaznaczenia>,
    /// „Kopia 1” na zdjęciu powielonym przez klienta.
    kopia: Option<SharedString>,
    podpis: Podpis,
    /// Ile sztuk tego zdjęcia klient zamówił w pozostałych formatach.
    chmurki: Vec<Chmurka>,
}

/// Data albo rozmiar i nazwa pliku. Przy kolejności wg nazw sama nazwa.
pub struct Podpis {
    pub gora: Option<SharedString>,
    pub nazwa: SharedString,
}

/// Przyciski pod aktywnym zdjęciem.
struct Narzedzia {
    panel: Panel,
    sztuki: u32,
    pelny: bool,
    /// Klient coś zmienił, więc jest co cofać.
    zmienione: bool,
    wcisniete: Option<Narzedzie>,
}

/// Folder nad zdjęciami: rysunek, nazwa i ile zdjęć jest w środku.
struct Teczka {
    pole: Prostokat,
    nazwa: SharedString,
    zdjecia: SharedString,
    okladka: Option<(Arc<RenderImage>, f32)>,
    /// Ile zdjęć w środku klient już wybrał, także głębiej.
    wybrane: usize,
    wcisnieta: bool,
}

/// Nazwa miesiąca, folderu albo papieru nad jego zdjęciami.
struct NazwaGrupy {
    pole: Prostokat,
    nazwa: SharedString,
    zdjecia: SharedString,
    /// „Drukuj wszystkie” i czy leży na nim palec.
    drukuj: Option<(Prostokat, bool)>,
}

/// Przelicza współrzędne listy na okno. Najpierw przewinięcie, potem zaokrąglenie: wszystkie
/// krawędzie kafelka jadą razem.
#[derive(Clone, Copy)]
struct Ekran {
    x: f32,
    y: f32,
    skala: f32,
}

impl Ekran {
    fn na(&self, p: Prostokat) -> Prostokat {
        Prostokat { x: p.x + self.x, y: p.y + self.y, ..p }.zaokraglij(self.skala)
    }
}

impl Kiosk {
    pub fn kafelki(&self) -> impl IntoElement + use<> {
        let (gora, wysokosc) = (self.przewiniecie, self.wysokosc_listy());
        let kafelki: Vec<_> = self
            .siatka
            .widoczne(gora, wysokosc)
            .filter(|&i| self.siatka.widac(i, gora, wysokosc))
            .map(|i| self.kafelek(i))
            .collect();
        let teczki = self.teczki(gora, wysokosc);
        let grupa = |(nr, pole): (usize, Prostokat)| NazwaGrupy {
            pole,
            nazwa: self.grupy[nr].nazwa.clone(),
            zdjecia: self.grupy[nr].zdjecia.clone(),
            drukuj: self
                .mozna_drukowac(nr)
                .then(|| (drukuj_wszystkie(pole), self.gesty.nacisniety() == Some(Cel::DrukujWszystkie(nr)))),
        };
        let grupy: Vec<_> = self.siatka.nazwy_grup(gora, wysokosc).map(grupa).collect();
        let narzedzia = self.narzedzia(gora, wysokosc);
        let przewiniecie = self.przewiniecie;
        let pole = self.pole_listy.clone();
        canvas(
            |_, _, _| {},
            move |_, _, window, cx| {
                let miejsce = pole.get().origin;
                let (x, y) = (f32::from(miejsce.x), f32::from(miejsce.y));
                let ekran = Ekran { x, y: y - przewiniecie, skala: window.scale_factor() };
                teczki.iter().for_each(|t| t.rysuj(ekran, window, cx));
                grupy.iter().for_each(|g| g.rysuj(ekran, window, cx));
                // Ptaszki i chmurki wystają poza swoje zdjęcia, więc sąsiednie nie mogą ich
                // przykryć. Aktywne na końcu, bo wystaje z niego najwięcej.
                let aktywny = |k: &&Kafelek| k.aktywny();
                kafelki.iter().filter(|k| !aktywny(k)).for_each(|k| k.rysuj(ekran, window, cx));
                kafelki.iter().filter(|k| !aktywny(k)).for_each(|k| k.rysuj_dodatki(ekran, window, cx));
                for k in kafelki.iter().filter(aktywny) {
                    k.rysuj(ekran, window, cx);
                    k.rysuj_dodatki(ekran, window, cx);
                }
                if let Some(n) = &narzedzia {
                    n.rysuj(ekran, window, cx);
                }
            },
        )
        .absolute()
        .inset_0()
    }

    fn teczki(&self, gora: f32, wysokosc: f32) -> Vec<Teczka> {
        let widoczne = self.kafle.widoczne(gora, wysokosc);
        if widoczne.is_empty() {
            return Vec::new();
        }
        // Zdjęcie wybrane w dwóch formatach liczy się raz.
        let wybrane: HashSet<_> = self.wybor.pozycje().map(|(id, ..)| id).collect();
        let wybrane = self.zawartosc.policz(wybrane.into_iter());
        widoczne
            .map(|i| {
                let folder = &self.zawartosc.foldery[i];
                Teczka {
                    pole: self.kafle.pole(i),
                    nazwa: folder.nazwa.to_string_lossy().into_owned().into(),
                    zdjecia: zdjec(folder.zdjecia).into(),
                    okladka: self.podglady.daj(folder.okladka).map(|w| (w.obraz.clone(), w.proporcja())),
                    wybrane: wybrane[i],
                    wcisnieta: self.gesty.nacisniety() == Some(Cel::Kafelek(i)),
                }
            })
            .collect()
    }

    fn kafelek(&self, i: usize) -> Kafelek {
        let (id, kanal) = (self.kolejnosc[i], self.kanal_miejsca(i));
        let trzymana = self.gesty.kadrowane() == Some(i);
        let zdjecie = match self.obrazek(id, kanal, self.miejsce_obrazu(i), trzymana) {
            Some(obrazek) => Zdjecie::Jest(obrazek),
            None if self.uszkodzone(id) => Zdjecie::Uszkodzone,
            None => Zdjecie::Wczytuje(self.z_telefonu()),
        };
        let aktywne = self.aktywne() == Some(id) && kanal == self.kanal();
        Kafelek {
            pole: self.siatka.pole(i),
            pasek: self.siatka.pasek(i),
            sztuki: self.siatka.sztuki(i),
            zdjecie,
            wybrane: self.wybor.pozycja(id, kanal).map(|p| Wybrane { sztuki: p.sztuki, aktywne }),
            do_zaznaczenia: self.zaznaczenie.as_ref().map(|z| DoZaznaczenia {
                zaznaczone: z.jest(id),
                poczatek: z.zakres() == Zakres::Koniec(id),
            }),
            kopia: Some(numer_kopii(id)).filter(|&nr| nr > 0).map(|nr| format!("Kopia {nr}").into()),
            podpis: self.podpis(id),
            chmurki: match &self.sprawdzanie {
                // Obok siebie leżą odbitki na różnych papierach, więc każda ma swoją nazwę.
                Some(s) if s.tylko.is_none() && self.formaty.len() > 1 => {
                    let (napis, skrot) = self.nazwa_wsrod_wybranych(kanal);
                    vec![Chmurka { napis: napis.into(), skrot: skrot.into() }]
                }
                _ => self.chmurki(id, kanal),
            },
        }
    }

    /// `None`, dopóki nie ma podglądu.
    fn obrazek(&self, id: ZdjecieId, kanal: Kanal, miejsce: Option<Miejsce>, trzymana: bool) -> Option<Obrazek> {
        let (obraz, _) = self.widok_zdjecia(id, kanal)?;
        let ramka = self.kadr(id, kanal).map(|(kadr, klienta)| Ramka { kadr, klienta, trzymana, dowolna: false });
        Some(Obrazek { obraz, miejsce: miejsce?, ramka, linie: false })
    }

    /// „10x15 - 2” dla każdego z pozostałych formatów, w których klient zamówił to zdjęcie.
    fn chmurki(&self, id: ZdjecieId, kanal: Kanal) -> Vec<Chmurka> {
        if self.formaty.len() < 2 {
            return Vec::new();
        }
        let sztuki = |k| Some((k, self.wybor.pozycja(id, k)?.sztuki)).filter(|_| k != kanal);
        let chmurka = |(k, sztuki)| {
            let (napis, skrot) = self.nazwa_wsrod_wybranych(k);
            Chmurka { napis: format!("{napis} - {sztuki}").into(), skrot: format!("{skrot} - {sztuki}").into() }
        };
        self.formaty.iter().filter_map(|&k| sztuki(k)).map(chmurka).collect()
    }

    /// Najkrótsza nazwa papieru, której klient nie pomyli z innym wybranym, i jej skrót. Sam
    /// format nie wystarczy, gdy wybrał go na dwóch papierach.
    pub fn nazwa_wsrod_wybranych(&self, kanal: Kanal) -> (String, String) {
        let produkt = self.produkt(kanal);
        let takich = self.formaty.iter().filter(|&&k| self.produkt(k).format == produkt.format).count();
        if takich > 1 {
            (produkt.nazwa_krotsza(), produkt.skrot())
        } else {
            (produkt.format.clone(), produkt.format.clone())
        }
    }

    fn narzedzia(&self, gora: f32, wysokosc: f32) -> Option<Narzedzia> {
        let nr = self.nr_aktywnego().filter(|&nr| self.siatka.widac(nr, gora, wysokosc))?;
        let pozycja = self.pozycja(self.kolejnosc[nr])?;
        Some(Narzedzia {
            panel: self.siatka.panel(nr, gora, wysokosc),
            sztuki: pozycja.sztuki,
            pelny: pozycja.pelny,
            zmienione: pozycja.zmieniona(),
            wcisniete: match self.gesty.nacisniety() {
                Some(Cel::Przycisk { co, .. }) => Some(co),
                // Widać, skąd wyszło otwarte menu.
                _ => (self.okno == Some(Okno::Opcje)).then_some(Narzedzie::Opcje),
            },
        })
    }

    /// Pierwsze z zaznaczonych zdjęć w oknie „Edytuj”: ramka, liczba sztuk i ile jest pozostałych.
    pub fn pasek_miniatur(&self, zaznaczonych: usize) -> impl IntoElement + use<> {
        let pole = NA_PASKU_POLE;
        let formaty = self.edytowane_formaty();
        let miniatura = |id| {
            let kanal = self.kanal();
            let obrazek = self.obrazek(id, kanal, self.miejsce_w_polu(id, kanal, pole), false);
            let sztuki = formaty.iter().filter_map(|&k| self.wybor.pozycja(id, k)).map(|p| p.sztuki);
            (obrazek, sztuki.sum::<u32>())
        };
        let miniatury: Vec<_> = self.zdjecia_na_pasku().into_iter().map(miniatura).collect();
        let reszta = zaznaczonych - miniatury.len();
        canvas(
            |_, _, _| {},
            move |calosc, _, window, cx| {
                let odstep = (f32::from(calosc.size.width) - NA_PASKU as f32 * NA_PASKU_SZER) / (NA_PASKU - 1) as f32;
                let (y, skala) = (f32::from(calosc.origin.y), window.scale_factor());
                let x = |nr: usize| f32::from(calosc.origin.x) + nr as f32 * (NA_PASKU_SZER + odstep);
                for (nr, (obrazek, sztuki)) in miniatury.iter().enumerate() {
                    let ekran = Ekran { x: x(nr), y, skala };
                    match obrazek {
                        Some(o) => {
                            let cale = ekran.na(o.miejsce.kartka.unwrap_or(o.miejsce.calosc));
                            cien_pod(cale, 0.0, styl::CIEN_ZDJECIA, window);
                            o.rysuj(ekran, 0.0, false, window);
                        }
                        None => kwadrat(ekran.na(pole), styl::ROG_ZDJECIA, PUSTE, window),
                    }
                    let (tekst, waga, kolor) = match *sztuki {
                        0 => ("bez druku".to_string(), FontWeight::NORMAL, NA_ARKUSZU_DRUGI),
                        ile => (sztuk(ile), FontWeight::BOLD, WYBRANE),
                    };
                    let dol = ekran.na(Prostokat { y: NA_PASKU_WYS + 8.0, wys: 32.0, ..pole });
                    napis(tekst.into(), DROBNE, waga, kolor, dol, window, cx);
                }
                if reszta > 0 {
                    let pole = Ekran { x: x(miniatury.len()), y, skala }.na(pole);
                    kwadrat(pole, styl::ROG_ZDJECIA, styl::ZAZNACZENIE_JASNE, window);
                    napis(format!("+{reszta}").into(), NAGLOWEK, FontWeight::BOLD, styl::ZAZNACZENIE, pole, window, cx);
                }
            },
        )
        .w_full()
        .h(px(NA_PASKU_WYS + 40.0))
    }

    /// Jedno zdjęcie na cały ekran i podziałka do obracania. Dotyk obsługuje `aplikacja`, tak
    /// samo jak na liście.
    pub fn powiekszone_zdjecie(&self, id: ZdjecieId) -> impl IntoElement + use<> {
        let obraca = self.gesty.obraca();
        let trzymana = self.gesty.kadrowane().is_some() || obraca;
        let dowolna = self.przycina();
        let ramka = self.kadr_powiekszenia(id).map(|(kadr, klienta)| Ramka { kadr, klienta, trzymana, dowolna });
        let obrazek = self.widok_zdjecia(id, self.kanal()).zip(self.miejsce_powiekszenia(id));
        let obrazek =
            obrazek.map(|((obraz, _), miejsce)| Obrazek { obraz, miejsce, linie: obraca && ramka.is_none(), ramka });
        let kat = self.pozycja(id).map_or(0.0, |p| p.obrobka.kat);
        let pole = self.pole_powiekszenia.clone();
        canvas(
            |_, _, _| {},
            move |_, _, window, cx| {
                let pole = pole.get();
                let ekran = Ekran { x: pole.origin.x.into(), y: pole.origin.y.into(), skala: window.scale_factor() };
                if let Some(o) = &obrazek {
                    o.rysuj(ekran, 0.0, true, window);
                    let (szer, wys) = (f32::from(pole.size.width), f32::from(pole.size.height));
                    let podzialka = ekran.na(Prostokat { x: 0.0, y: wys - PODZIALKA, szer, wys: PODZIALKA });
                    rysuj_podzialke(podzialka, kat, obraca, window, cx);
                }
            },
        )
        .absolute()
        .inset_0()
    }
}

impl Teczka {
    fn rysuj(&self, ekran: Ekran, window: &mut Window, cx: &mut App) {
        let pole = ekran.na(self.pole);
        let tlo = rgba(if self.wcisnieta { styl::TECZKA_WCISNIETA } else { styl::TECZKA });
        let obrys = if self.wybrane > 0 { rgb(WYBRANE) } else { rgba(styl::LINIA) };
        let grubosc = px(if self.wybrane > 0 { 3.0 } else { 1.0 });
        window.paint_quad(quad(prostokat(pole), px(PROMIEN), tlo, grubosc, obrys, BorderStyle::Solid));

        let teczka = Prostokat { x: (pole.x + (pole.szer - 164.0) / 2.0).round(), y: pole.y + 16.0, szer: 164.0, wys: 122.0 };
        let tyl = Prostokat { y: teczka.y + 14.0, wys: teczka.wys - 14.0, ..teczka };
        kwadrat(Prostokat { szer: 68.0, wys: 40.0, ..teczka }, 9.0, FOLDER_TYL, window);
        kwadrat(tyl, 10.0, FOLDER_TYL, window);
        let przod = teczka.y + 60.0;
        if let Some((obraz, proporcja)) = &self.okladka {
            // Dół zdjęcia jest schowany w folderze.
            let wys = (OKLADKA / proporcja).min(92.0);
            let szer = (wys * proporcja).min(OKLADKA);
            let x = (pole.x + (pole.szer - szer) / 2.0).round();
            let zdjecie = Prostokat { x, y: (przod + 36.0 - wys).round(), szer: szer.round(), wys: wys.round() };
            kwadrat(zdjecie.powieksz(3.0), 3.0, BIEL, window);
            _ = window.paint_image(prostokat(zdjecie), prostokat(zdjecie), px(0.0).into(), obraz.clone(), 0, false);
        }
        kwadrat(Prostokat { y: przod, wys: teczka.y + teczka.wys - przod, ..teczka }, 10.0, FOLDER_PRZOD, window);

        let tekst = Prostokat { x: pole.x + 12.0, szer: pole.szer - 24.0, y: pole.y + 146.0, wys: 28.0 };
        dwie_linie(self.nazwa.clone(), tekst, window, cx);
        let dol = Prostokat { y: pole.y + pole.wys - 36.0, ..tekst };
        napis(self.zdjecia.clone(), NAJMNIEJSZE, FontWeight::NORMAL, TEKST_DRUGI, dol, window, cx);

        if self.wybrane > 0 {
            let liczba = self.wybrane.to_string();
            let szer = 54.0 + 13.0 * liczba.len() as f32;
            let znaczek = Prostokat { x: pole.x + pole.szer - szer - 10.0, y: pole.y + 10.0, szer, wys: 40.0 };
            kwadrat(znaczek, 20.0, WYBRANE, window);
            znak(ikony::PTASZEK, znaczek.x + 24.0, znaczek.y + 20.0, 24.0, NA_WYBRANYM, window, cx);
            let miejsce = Prostokat { x: znaczek.x + 36.0, szer: szer - 46.0, ..znaczek };
            napis(liczba.into(), DROBNE, FontWeight::BOLD, NA_WYBRANYM, miejsce, window, cx);
        }
    }
}

impl Kafelek {
    fn aktywny(&self) -> bool {
        self.wybrane.as_ref().is_some_and(|w| w.aktywne)
    }

    fn rysuj(&self, ekran: Ekran, window: &mut Window, cx: &mut App) {
        let pole = ekran.na(self.pole);
        let zaznaczone = self.do_zaznaczenia.as_ref().is_some_and(|z| z.zaznaczone);
        match &self.wybrane {
            Some(w) if w.aktywne => karta(pole, styl::KARTA.aktywna, window),
            Some(_) => {
                let calosc = Prostokat { wys: pole.wys + self.pasek.wys, ..pole }.zaokraglij(ekran.skala);
                karta(calosc, if zaznaczone { styl::KARTA.zaznaczona } else { styl::KARTA.wybrana }, window);
            }
            None if zaznaczone => karta(pole, styl::KARTA.zaznaczona, window),
            None => {
                let zdjecie = if let Zdjecie::Jest(o) = &self.zdjecie { ekran.na(o.miejsce.obraz) } else { pole };
                cien_pod(zdjecie, styl::ROG_ZDJECIA, styl::CIEN_ZDJECIA, window);
            }
        }
        match &self.zdjecie {
            Zdjecie::Jest(obrazek) => {
                if obrazek.ma_puste_rogi() {
                    kwadrat(pole, 0.0, CIEN_KADRU >> 8, window);
                }
                let rog = if self.wybrane.is_some() || zaznaczone { 0.0 } else { styl::ROG_ZDJECIA };
                obrazek.rysuj(ekran, rog, self.aktywny(), window);
            }
            Zdjecie::Wczytuje(_) | Zdjecie::Uszkodzone => {
                kwadrat(pole, styl::ROG_ZDJECIA, PUSTE, window);
                if let Zdjecie::Wczytuje(true) = self.zdjecie {
                    let (x, y) = (pole.x + pole.szer / 2.0, pole.y + pole.wys / 2.0);
                    znak(ikony::ZEGAR, x, y, 48.0, styl::ARKUSZ_OBRYS, window, cx);
                }
                if matches!(self.zdjecie, Zdjecie::Uszkodzone) {
                    let srodek = pole.y + pole.wys / 2.0;
                    znak(ikony::ZEPSUTE, pole.x + pole.szer / 2.0, srodek - 34.0, 56.0, TEKST_DRUGI, window, cx);
                    for (nr, linia) in ["Nie można", "odczytać"].into_iter().enumerate() {
                        let linia_pole = Prostokat { y: srodek + 6.0 + 28.0 * nr as f32, wys: 28.0, ..pole };
                        napis(linia.into(), DROBNE, FontWeight::NORMAL, TEKST_DRUGI, linia_pole, window, cx);
                    }
                }
            }
        }
        match &self.wybrane {
            Some(w) if !w.aktywne => liczba_sztuk(w.sztuki, ekran.na(self.sztuki), window, cx),
            Some(_) => {}
            // Podpis bliżej swojego zdjęcia niż tego pod spodem.
            None => self.podpis.rysuj(Prostokat { y: pole.y + pole.wys + 6.0, wys: 54.0, ..pole }, window, cx),
        }
    }

    /// To, co wystaje poza zdjęcie albo na nim leży.
    fn rysuj_dodatki(&self, ekran: Ekran, window: &mut Window, cx: &mut App) {
        let pole = ekran.na(self.pole);
        // W tym rogu aktywne zdjęcie ma uchwyt ramki, a w trybie zaznaczania jest tam kwadrat.
        let zajete = if let Some(z) = &self.do_zaznaczenia {
            pole_wyboru(pole, z.zaznaczone, window, cx);
            if z.poczatek {
                let linia = linia_tekstu("Od tego".into(), TRESC, FontWeight::BOLD, styl::NA_ZAZNACZENIU, window);
                let szer = f32::from(linia.width()).ceil() + 36.0;
                let x = (pole.x + (pole.szer - szer) / 2.0).round();
                let miejsce = Prostokat { x, y: (pole.y + pole.wys / 2.0 - 26.0).round(), szer, wys: 52.0 };
                kwadrat(miejsce.powieksz(3.0), 15.0, BIEL, window);
                kwadrat(miejsce, 12.0, styl::ZAZNACZENIE, window);
                rysuj_linie(&linia, TRESC, miejsce, false, window, cx);
            }
            POLE_WYBORU + 8.0
        } else if self.wybrane.is_some() && !self.aktywny() {
            ptaszek(pole, window, cx);
            PTASZEK / 2.0 + PTASZEK_W_GLAB + 4.0
        } else {
            0.0
        };
        let trzymana = matches!(&self.zdjecie, Zdjecie::Jest(Obrazek { ramka: Some(r), .. }) if r.trzymana);
        let krycie = match self.aktywny() {
            false => None,
            true if trzymana => Some(CHMURKA_PRZY_RAMCE),
            true => Some(CHMURKA_NA_AKTYWNYM),
        };
        if let Some(kopia) = &self.kopia {
            let linia = [linia_chmurki(kopia.clone(), DROBNE, krycie, window)];
            let szer = szerokosc_chmurki(&linia[0], ZAPAS_NAPISU);
            let miejsce = Prostokat { x: pole.x + 8.0, y: pole.y + pole.wys - CHMURKA - 8.0, szer, wys: CHMURKA };
            rysuj_chmurke(&linia[0], DROBNE, miejsce, krycie, window, cx);
        }
        rysuj_chmurki(&self.chmurki, pole, zajete, krycie, window, cx);
    }
}

/// Odstęp napisu od brzegu chmurki, z obu stron razem. Na małych podglądach jest mniejszy.
const ZAPAS_NAPISU: f32 = 28.0;
const ZAPAS_MALY: f32 = 16.0;

/// Najwyżej dwie linie nad zdjęciem. Gdy pełne napisy się nie mieszczą, zostają skróty, potem
/// mniejsze pismo, a na końcu „+1” zamiast reszty. `zajete`: miejsce na znak w prawym rogu.
fn rysuj_chmurki(chmurki: &[Chmurka], pole: Prostokat, zajete: f32, krycie: Option<(u32, u32)>, window: &mut Window, cx: &mut App) {
    if chmurki.is_empty() {
        return;
    }
    let (lewo, miejsce) = (pole.x - ZAPAS_KARTY, pole.szer + ZAPAS_KARTY - zajete);
    let uloz = |skrot: bool, rozmiar, zapas, window: &Window| {
        let napis = |c: &Chmurka| if skrot { c.skrot.clone() } else { c.napis.clone() };
        let linie: Vec<_> = chmurki.iter().map(|c| linia_chmurki(napis(c), rozmiar, krycie, window)).collect();
        let szerokosci: Vec<_> = linie.iter().map(|l| szerokosc_chmurki(l, zapas)).collect();
        (linie, szerokosci)
    };
    let sposoby = [(false, DROBNE, ZAPAS_NAPISU), (true, DROBNE, ZAPAS_NAPISU), (true, NAJMNIEJSZE, ZAPAS_MALY)];
    let ulozone = sposoby.into_iter().find_map(|(skrot, rozmiar, zapas)| {
        let (napisy, szerokosci) = uloz(skrot, rozmiar, zapas, window);
        chmurki::w_liniach(&szerokosci, miejsce).map(|linie| (napisy, szerokosci, linie, rozmiar))
    });
    let (napisy, szerokosci, linie, rozmiar) = ulozone.unwrap_or_else(|| {
        let (mut napisy, mut szerokosci) = uloz(true, NAJMNIEJSZE, ZAPAS_MALY, window);
        let reszta = |ile: usize| linia_chmurki(format!("+{ile}").into(), NAJMNIEJSZE, krycie, window);
        let ile = chmurki::ile_z_reszta(&szerokosci, szerokosc_chmurki(&reszta(9), ZAPAS_MALY), miejsce);
        if ile < napisy.len() {
            let ostatnia = reszta(napisy.len() - ile);
            napisy.truncate(ile);
            szerokosci.truncate(ile);
            szerokosci.push(szerokosc_chmurki(&ostatnia, ZAPAS_MALY));
            napisy.push(ostatnia);
        }
        // Nawet najwęższe zdjęcie pokazuje pierwszą chmurkę, choćby wystawała poza nie.
        let linie = chmurki::w_liniach(&szerokosci, miejsce).unwrap_or_else(|| (0..napisy.len()).map(|i| i..i + 1).collect());
        (napisy, szerokosci, linie, NAJMNIEJSZE)
    });
    let mut y = pole.y - CHMURKA_NAD;
    for linia in linie {
        let razem = szerokosci[linia.clone()].iter().sum::<f32>() + chmurki::ODSTEP * (linia.len() - 1) as f32;
        let na_srodku = pole.x + (pole.szer - razem) / 2.0;
        let mut x = na_srodku.min(lewo + miejsce - razem).max(lewo).round();
        for i in linia {
            let gdzie = Prostokat { x, y, szer: szerokosci[i], wys: CHMURKA };
            rysuj_chmurke(&napisy[i], rozmiar, gdzie, krycie, window, cx);
            x += szerokosci[i] + chmurki::ODSTEP;
        }
        y += CHMURKA + 6.0;
    }
}

fn linia_chmurki(tekst: SharedString, rozmiar: f32, krycie: Option<(u32, u32)>, window: &Window) -> ShapedLine {
    let kolor = rgba(styl::DYMEK.1 << 8 | krycie.map_or(0xFF, |k| k.1));
    kolorowa_linia(tekst, rozmiar, FontWeight::BOLD, kolor, window)
}

fn szerokosc_chmurki(linia: &ShapedLine, zapas: f32) -> f32 {
    f32::from(linia.width()).ceil() + zapas
}

/// Przezroczysta chmurka nie ma białej obwódki, bo widać przez nią zdjęcie i ramkę kadru.
fn rysuj_chmurke(linia: &ShapedLine, rozmiar: f32, pole: Prostokat, krycie: Option<(u32, u32)>, window: &mut Window, cx: &mut App) {
    if krycie.is_none() {
        kwadrat(pole.powieksz(2.0), 12.0, BIEL, window);
    }
    let tlo = rgba(styl::DYMEK.0 << 8 | krycie.map_or(0xFF, |k| k.0));
    window.paint_quad(fill(prostokat(pole), tlo).corner_radii(px(10.0)));
    rysuj_linie(linia, rozmiar, pole, false, window, cx);
}

impl Obrazek {
    /// Obrócone zdjęcie bez białej kartki.
    fn ma_puste_rogi(&self) -> bool {
        self.miejsce.kartka.is_none() && self.miejsce.calosc != self.miejsce.obraz
    }

    fn rysuj(&self, ekran: Ekran, rog: f32, aktywne: bool, window: &mut Window) {
        if let Some(kartka) = self.miejsce.kartka {
            let kartka = ekran.na(kartka);
            cien_pod(kartka, 0.0, styl::CIEN_ZDJECIA, window);
            kwadrat(kartka, 0.0, BIEL, window);
        }
        let calosc = ekran.na(self.miejsce.calosc);
        if self.ma_puste_rogi() {
            // W kolorze cienia kadru, więc cień nie odcina się w rogach.
            kwadrat(calosc, 0.0, CIEN_KADRU >> 8, window);
        }
        let widac = ekran.na(self.miejsce.widac);
        let ramka = self.ramka.as_ref().map(|r| {
            (r, ramka_na_ekranie(ekran.na(self.miejsce.obraz), r.kadr).zaokraglij(ekran.skala))
        });
        if let Some((_, pole)) = ramka.filter(|(r, _)| r.dowolna) {
            kwadrat(pole, 0.0, BIEL, window);
        }
        // Nieudane wgranie obrazu do karty graficznej zostawia puste miejsce do następnej klatki.
        _ = window.paint_image(prostokat(widac), prostokat(calosc), px(rog).into(), self.obraz.clone(), 0, false);
        if let Some((r, pole)) = ramka {
            rysuj_ramke(calosc, pole, r, aktywne, window);
        }
        if self.linie {
            trojpodzial(widac, window);
        }
    }
}

impl Podpis {
    fn rysuj(&self, pole: Prostokat, window: &mut Window, cx: &mut App) {
        let mut linia = |tekst: &SharedString, rozmiar, waga, kolor, pole: Prostokat| {
            let linia = skrocona(tekst.clone(), rozmiar, waga, kolor, pole.szer, window);
            rysuj_linie(&linia, rozmiar, pole, false, window, cx);
        };
        let Some(gora) = &self.gora else {
            return linia(&self.nazwa, DROBNE, FontWeight::NORMAL, TEKST_DRUGI, pole);
        };
        let polowa = (pole.wys / 2.0).round();
        linia(gora, DROBNE, FontWeight::SEMIBOLD, TEKST, Prostokat { wys: polowa, ..pole });
        let dol = Prostokat { y: pole.y + polowa, wys: pole.wys - polowa, ..pole };
        linia(&self.nazwa, NAJMNIEJSZE, FontWeight::NORMAL, TEKST_DRUGI, dol);
    }
}

impl Narzedzia {
    fn rysuj(&self, ekran: Ekran, window: &mut Window, cx: &mut App) {
        const MARGINES: f32 = 10.0;
        let calosc = ekran.na(self.panel.pole);
        cien_pod(calosc, 16.0, styl::CIEN_NARZEDZI, window);
        window.paint_quad(quad(prostokat(calosc), px(16.0), rgb(BIEL), px(3.0), rgb(WYBRANE), BorderStyle::Solid));
        for (narzedzie, pole) in self.panel.narzedzia() {
            let pole = ekran.na(pole);
            // Miejsca narzędzi się stykają, a rysunki mają między sobą odstęp.
            let lewo = if pole.x <= calosc.x { MARGINES } else { MARGINES / 2.0 };
            let prawo = if pole.x + pole.szer >= calosc.x + calosc.szer { MARGINES } else { MARGINES / 2.0 };
            let r = Prostokat {
                x: pole.x + lewo,
                y: pole.y + MARGINES,
                szer: pole.szer - lewo - prawo,
                wys: pole.wys - 2.0 * MARGINES,
            };
            // Kreski oddzielają liczbę sztuk od reszty narzędzi.
            if matches!(narzedzie, Narzedzie::Mniej | Narzedzie::PelnyKadr) {
                let kreska = Prostokat { x: pole.x, y: r.y + 4.0, szer: 1.0, wys: r.wys - 8.0 };
                window.paint_quad(fill(prostokat(kreska), rgba(styl::LINIA)));
            }
            let k = styl::NARZEDZIA;
            let wcisniete = self.wcisniete == Some(narzedzie);
            let (x, y) = (r.x + r.szer / 2.0, r.y + r.wys / 2.0);
            let (znaczek, podpis, wlaczone) = match narzedzie {
                Narzedzie::Mniej | Narzedzie::Wiecej => {
                    let (ikona, kolory) = match narzedzie {
                        Narzedzie::Wiecej => (ikony::PLUS, k.plus),
                        _ if self.sztuki > 1 => (ikony::MINUS, k.minus),
                        // Ostatnia sztuka: ten sam przycisk usuwa zdjęcie z zamówienia.
                        _ => (ikony::KOSZ, k.minus),
                    };
                    let (tlo, kolor) = if wcisniete { k.wcisniety } else { kolory };
                    kwadrat(r, PROMIEN, tlo, window);
                    znak(ikona, x, y, 32.0, kolor, window, cx);
                    continue;
                }
                Narzedzie::Opcje | Narzedzie::PelnyEkran => {
                    let ikona = if narzedzie == Narzedzie::Opcje { ikony::KROPKI } else { ikony::PELNY_EKRAN };
                    let (tlo, kolor) = if wcisniete { k.wcisniety } else { (BIEL, TEKST) };
                    kwadrat(r, PROMIEN, tlo, window);
                    znak(ikona, x, y, 38.0, kolor, window, cx);
                    continue;
                }
                Narzedzie::Sztuki => {
                    // Wygląda jak pole do wpisywania, bo dotknięcie otwiera klawiaturę.
                    let tlo = if wcisniete { ARKUSZ_WCISNIETY } else { BIEL };
                    window.paint_quad(quad(prostokat(r), px(PROMIEN), rgb(tlo), px(2.0), rgb(ARKUSZ_OBRYS), BorderStyle::Solid));
                    napis(self.sztuki.to_string().into(), 34.0, FontWeight::BOLD, TEKST, r, window, cx);
                    continue;
                }
                Narzedzie::Obroc => (ikony::OBROT, "Obróć", false),
                // Włączone ma też inny znak, nie tylko kolor.
                Narzedzie::PelnyKadr if self.pelny => (ikony::PTASZEK, "Pełny kadr", true),
                Narzedzie::PelnyKadr => (ikony::PELNY_KADR, "Pełny kadr", false),
                Narzedzie::Reset => (ikony::RESET, "Reset", false),
            };
            let nieczynne = narzedzie == Narzedzie::Reset && !self.zmienione;
            let (tlo, kolor) = match (wcisniete && !nieczynne, wlaczone) {
                (true, _) => k.wcisniety,
                (_, true) => (WYBRANE, NA_WYBRANYM),
                _ => (BIEL, if nieczynne { k.nieczynny } else { TEKST }),
            };
            kwadrat(r, PROMIEN, tlo, window);
            znak(znaczek, x, r.y + 20.0, 30.0, kolor, window, cx);
            let dol = Prostokat { y: r.y + 38.0, wys: 26.0, ..r };
            napis(podpis.into(), NAJMNIEJSZE, FontWeight::SEMIBOLD, kolor, dol, window, cx);
        }
    }
}

/// Duża liczba pośrodku niebieskiego prostokąta: z daleka widać, że zdjęcie jest wybrane.
fn liczba_sztuk(sztuki: u32, pole: Prostokat, window: &mut Window, cx: &mut App) {
    kwadrat(pole, 10.0, WYBRANE, window);
    let uloz = |tekst: String| linia_tekstu(tekst.into(), 34.0, FontWeight::BOLD, NA_WYBRANYM, window);
    let mut linia = uloz(format!("{sztuki} szt."));
    // Na najwęższych zdjęciach zostaje sama liczba.
    if f32::from(linia.width()) > pole.szer - 12.0 {
        linia = uloz(sztuki.to_string());
    }
    rysuj_linie(&linia, 34.0, pole, false, window, cx);
}

impl NazwaGrupy {
    /// „Lipiec 2026”, dalej linia do końca listy, a na jej końcu przycisk.
    fn rysuj(&self, ekran: Ekran, window: &mut Window, cx: &mut App) {
        const ODSTEP: f32 = 18.0;
        let pole = ekran.na(self.pole);
        // Dół zostaje wolny na chmurki i ptaszki pierwszych zdjęć.
        let linia = Prostokat { y: pole.y + 2.0, wys: 44.0, ..pole };
        let mut koniec = pole.x + pole.szer;
        if let Some((pole, wcisniety)) = self.drukuj {
            let pole = ekran.na(pole);
            koniec = pole.x - ODSTEP;
            let tlo = rgb(if wcisniety { ARKUSZ_WCISNIETY } else { BIEL });
            let rog = px(styl::promien_przycisku(pole.wys));
            window.paint_quad(quad(prostokat(pole), rog, tlo, px(2.0), rgb(ARKUSZ_OBRYS), BorderStyle::Solid));
            znak(ikony::DRUKUJ, pole.x + 39.0, pole.y + pole.wys / 2.0, 30.0, TEKST, window, cx);
            let napis = linia_tekstu("Drukuj wszystkie".into(), TRESC, FontWeight::SEMIBOLD, TEKST, window);
            rysuj_linie(&napis, TRESC, Prostokat { x: pole.x + 66.0, ..pole }, true, window, cx);
        }
        let ile = linia_tekstu(self.zdjecia.clone(), DROBNE, FontWeight::NORMAL, TEKST_DRUGI, window);
        // Nazwa folderu bywa dłuższa niż ekran.
        let miejsce = koniec - pole.x - ODSTEP - f32::from(ile.width());
        let tytul = skrocona(self.nazwa.clone(), NAGLOWEK, FontWeight::BOLD, TEKST, miejsce, window);
        rysuj_linie(&tytul, NAGLOWEK, linia, true, window, cx);
        let x = pole.x + f32::from(tytul.width()) + ODSTEP;
        rysuj_linie(&ile, DROBNE, Prostokat { x, y: linia.y + 3.0, ..linia }, true, window, cx);
        let x = (x + f32::from(ile.width()) + ODSTEP).round();
        let kreska = Prostokat { x, y: (linia.y + linia.wys / 2.0 + 2.0).round(), szer: koniec - x, wys: 2.0 };
        if kreska.szer > 0.0 {
            window.paint_quad(fill(prostokat(kreska), rgba(styl::LINIA_GRUPY)));
        }
    }
}

/// Przyciemnia to, co odpadnie. Linia przerywana: ramka tylko proponowana, bo klient jej
/// nie ruszył i wyślemy całe zdjęcie. Linia ciągła: kadr ustawiony przez klienta.
fn rysuj_ramke(obraz: Prostokat, r: Prostokat, ramka: &Ramka, aktywne: bool, window: &mut Window) {
    let cien = rgba(if ramka.klienta { CIEN_KADRU } else { CIEN_PROPOZYCJI });
    let (prawo, dol) = (r.x + r.szer, r.y + r.wys);
    let odpada = [
        Prostokat { wys: r.y - obraz.y, ..obraz },
        Prostokat { y: dol, wys: obraz.y + obraz.wys - dol, ..obraz },
        Prostokat { x: obraz.x, y: r.y, szer: r.x - obraz.x, wys: r.wys },
        Prostokat { x: prawo, y: r.y, szer: obraz.x + obraz.szer - prawo, wys: r.wys },
    ];
    for p in odpada.into_iter().filter(|p| p.szer > 0.5 && p.wys > 0.5) {
        window.paint_quad(fill(prostokat(p), cien));
    }
    if ramka.trzymana {
        trojpodzial(r, window);
    }
    let linia = if aktywne { 3.0 } else { 2.0 };
    if ramka.klienta {
        ramka_ciagla(r, linia, window);
    } else {
        ramka_przerywana(r, linia, window);
    }
    if aktywne {
        narozniki(r, window);
    }
    if ramka.dowolna {
        uchwyty_bokow(r, window);
    }
}

/// Linie trójpodziału pomagają ustawić horyzont i twarz.
fn trojpodzial(r: Prostokat, window: &mut Window) {
    for t in [1.0 / 3.0, 2.0 / 3.0] {
        let pion = Prostokat { x: (r.x + r.szer * t).round(), szer: 1.0, ..r };
        let poziom = Prostokat { y: (r.y + r.wys * t).round(), wys: 1.0, ..r };
        window.paint_quad(fill(prostokat(pion), rgba(TROJPODZIAL)));
        window.paint_quad(fill(prostokat(poziom), rgba(TROJPODZIAL)));
    }
}

/// Grube kreski pośrodku boków ramki bez proporcji. Leżą na zewnątrz, tak jak rogi.
fn uchwyty_bokow(r: Prostokat, window: &mut Window) {
    const GRUBOSC: f32 = 8.0;
    let dlugosc = |bok: f32| (bok * 0.25).round().min(72.0);
    let (poziomy, pionowy) = (dlugosc(r.szer), dlugosc(r.wys));
    let (x, y) = ((r.x + (r.szer - poziomy) / 2.0).round(), (r.y + (r.wys - pionowy) / 2.0).round());
    let uchwyty = [
        Prostokat { x, y: r.y - GRUBOSC, szer: poziomy, wys: GRUBOSC },
        Prostokat { x, y: r.y + r.wys, szer: poziomy, wys: GRUBOSC },
        Prostokat { x: r.x - GRUBOSC, y, szer: GRUBOSC, wys: pionowy },
        Prostokat { x: r.x + r.szer, y, szer: GRUBOSC, wys: pionowy },
    ];
    for u in uchwyty {
        window.paint_quad(fill(prostokat(u.powieksz(1.5)), rgba(OBWODKA)).corner_radii(px(4.0)));
        kwadrat(u, 3.0, BIEL, window);
    }
}

/// Podziałka w stopniach. Jedzie pod stałą kreską pośrodku, a nad nią stoi obecny kąt.
fn rysuj_podzialke(pole: Prostokat, kat: f32, trzymana: bool, window: &mut Window, cx: &mut App) {
    /// Tyle podziałki widać na lewo i na prawo od kreski.
    const ZASIEG: f32 = 470.0;
    const KRESKI_OD: f32 = 52.0;
    const DUZA: f32 = 40.0;
    let srodek = pole.x + pole.szer / 2.0;
    let gora = pole.y + KRESKI_OD;
    let najdalej = NAJWIEKSZY_KAT as i32;
    for stopien in -najdalej..=najdalej {
        let droga = (stopien as f32 - kat) * STOPIEN;
        let widac = 1.0 - (droga / ZASIEG).powi(2);
        if widac <= 0.0 {
            continue;
        }
        let (wys, szer) = match stopien {
            0 => (DUZA, 4.0),
            s if s % 5 == 0 => (DUZA, 2.0),
            _ => (DUZA * 0.55, 2.0),
        };
        let krycie = (widac * if stopien % 5 == 0 { 230.0 } else { 140.0 }) as u32;
        let kreska = Prostokat { x: srodek + droga - szer / 2.0, y: gora + DUZA - wys, szer, wys };
        window.paint_quad(fill(prostokat(kreska), rgba(BIEL << 8 | krycie)));
    }
    let napis_kata = format!("{}°", format!("{kat}").replace('.', ",").replace('-', "−"));
    let (tlo, kolor) = if trzymana { (WYBRANE, NA_WYBRANYM) } else { (BIEL, TEKST) };
    let dymek = Prostokat { x: (srodek - 56.0).round(), y: pole.y + 2.0, szer: 112.0, wys: 40.0 };
    kwadrat(dymek, 10.0, tlo, window);
    napis(napis_kata.into(), DUZE, FontWeight::BOLD, kolor, dymek, window, cx);
    let wskaznik = Prostokat { x: srodek - 3.0, y: dymek.y + dymek.wys, szer: 6.0, wys: gora + DUZA + 6.0 - dymek.y - dymek.wys };
    kwadrat(wskaznik, 3.0, tlo, window);
}

/// Uchwyty w rogach. Leżą na zewnątrz linii, żeby nie zasłaniały tego, co będzie na odbitce.
fn narozniki(r: Prostokat, window: &mut Window) {
    let bok = bok_rogu(r);
    let grubosc = (bok * 0.19).round().clamp(4.0, 8.0);
    let (calosc, zero) = (r.powieksz(grubosc), px(0.0));
    let ramie = bok + grubosc;
    for (w_prawo, w_dol) in [(false, false), (true, false), (false, true), (true, true)] {
        let naroznik = Prostokat {
            x: if w_prawo { calosc.x + calosc.szer - ramie } else { calosc.x },
            y: if w_dol { calosc.y + calosc.wys - ramie } else { calosc.y },
            szer: ramie,
            wys: ramie,
        };
        for (zapas, kolor) in [(1.5, rgba(OBWODKA)), (0.0, rgb(BIEL))] {
            let gruby = px(grubosc + 2.0 * zapas);
            let boki = Edges {
                top: if w_dol { zero } else { gruby },
                bottom: if w_dol { gruby } else { zero },
                left: if w_prawo { zero } else { gruby },
                right: if w_prawo { gruby } else { zero },
            };
            let promien = |ten: bool| if ten { px(3.0 + zapas) } else { zero };
            let rogi = Corners {
                top_left: promien(!w_prawo && !w_dol),
                top_right: promien(w_prawo && !w_dol),
                bottom_left: promien(!w_prawo && w_dol),
                bottom_right: promien(w_prawo && w_dol),
            };
            let b = prostokat(naroznik.powieksz(zapas));
            window.paint_quad(quad(b, rogi, transparent_black(), boki, kolor, BorderStyle::Solid));
        }
    }
}

/// Biała linia z miękką ciemną obwódką: widać ją i na śniegu, i na nocnym niebie.
fn ramka_ciagla(r: Prostokat, linia: f32, window: &mut Window) {
    window.paint_quad(obrys(r, linia + 2.0, rgba(OBWODKA)));
    window.paint_quad(obrys(r.powieksz(-1.0), linia, rgb(BIEL)));
}

fn obrys(r: Prostokat, grubosc: f32, kolor: Rgba) -> PaintQuad {
    quad(prostokat(r), px(0.0), transparent_black(), px(grubosc), kolor, BorderStyle::Solid)
}

/// Białe kreski na ciemnej linii. Rozkładają się równo na każdym boku, więc w rogach zawsze
/// jest kreska, a nie przerwa.
fn ramka_przerywana(r: Prostokat, linia: f32, window: &mut Window) {
    window.paint_quad(obrys(r, linia + 2.0, rgba(OBWODKA)));
    let r = r.powieksz(-1.0);
    let rozloz = |dlugosc: f32| {
        let kreska = KRESKA.min(dlugosc);
        let ile = ((dlugosc + PRZERWA) / (KRESKA + PRZERWA)).round().max(2.0);
        (0..ile as usize).map(move |i| ((dlugosc - kreska) * i as f32 / (ile - 1.0)).round())
    };
    for d in rozloz(r.szer) {
        for y in [r.y, r.y + r.wys - linia] {
            kwadrat(Prostokat { x: r.x + d, y, szer: KRESKA.min(r.szer), wys: linia }, linia / 2.0, BIEL, window);
        }
    }
    for d in rozloz(r.wys) {
        for x in [r.x, r.x + r.szer - linia] {
            kwadrat(Prostokat { x, y: r.y + d, szer: linia, wys: KRESKA.min(r.wys) }, linia / 2.0, BIEL, window);
        }
    }
}

/// Tło wybranego albo zaznaczonego zdjęcia. To, które klient właśnie obrabia, wyraźnie się różni.
fn karta(pole: Prostokat, (tlo, obrys, grubosc): (u32, u32, f32), window: &mut Window) {
    let (calosc, promien) = (pole.powieksz(ZAPAS_KARTY), styl::KARTA.promien);
    cien_pod(calosc, promien, styl::CIEN_ZDJECIA, window);
    window.paint_quad(quad(prostokat(calosc), px(promien), rgb(tlo), px(grubosc), rgb(obrys), BorderStyle::Solid));
}

/// Cień: kolor z kryciem, przesunięcie w dół i rozmycie. Karta graficzna liczy go z prostokąta,
/// bez rozmywania obrazu, więc nie spowalnia przewijania.
fn cien_pod(pole: Prostokat, promien: f32, (kolor, w_dol, rozmycie): (u32, f32, f32), window: &mut Window) {
    window.paint_drop_shadows(prostokat(pole), px(promien).into(), &[styl::cien(kolor, w_dol, rozmycie)]);
}

/// Kwadrat w rogu zdjęcia w trybie zaznaczania: pusty czeka na dotknięcie, zielony ma ptaszka.
/// Inny kształt niż ptaszek wybranego zdjęcia, żeby jedno nie udawało drugiego.
fn pole_wyboru(pole: Prostokat, zaznaczone: bool, window: &mut Window, cx: &mut App) {
    let x = pole.x + pole.szer - POLE_WYBORU + PTASZEK_W_GLAB;
    let kwadracik = Prostokat { x, y: pole.y - PTASZEK_W_GLAB, szer: POLE_WYBORU, wys: POLE_WYBORU };
    kwadrat(kwadracik, 14.0, BIEL, window);
    let srodek = kwadracik.powieksz(-4.0);
    if zaznaczone {
        kwadrat(srodek, 10.0, styl::ZAZNACZENIE, window);
        znak(ikony::PTASZEK, srodek.x + srodek.szer / 2.0, srodek.y + srodek.wys / 2.0, 40.0, styl::NA_ZAZNACZENIU, window, cx);
    } else {
        window.paint_quad(quad(prostokat(srodek), px(10.0), rgb(BIEL), px(4.0), rgb(TEKST_DRUGI), BorderStyle::Solid));
    }
}

/// Znacznik wybranego zdjęcia. Leży na rogu i wystaje na tło, więc widać go na każdym zdjęciu.
fn ptaszek(pole: Prostokat, window: &mut Window, cx: &mut App) {
    let (x, y) = (pole.x + pole.szer - PTASZEK_W_GLAB, pole.y + PTASZEK_W_GLAB);
    let (tlo, kolor, obwodka) = styl::PTASZEK_ZDJECIA;
    for (srednica, kolor) in [(PTASZEK, obwodka), (PTASZEK - 8.0, tlo)] {
        let kolo = Prostokat { x: x - srednica / 2.0, y: y - srednica / 2.0, szer: srednica, wys: srednica };
        kwadrat(kolo, srednica / 2.0, kolor, window);
    }
    znak(ikony::PTASZEK, x, y, 42.0, kolor, window, cx);
}

// ---- drobne narzędzia

pub fn prostokat(p: Prostokat) -> Bounds<Pixels> {
    Bounds::new(point(px(p.x), px(p.y)), size(px(p.szer), px(p.wys)))
}

fn kwadrat(p: Prostokat, promien: f32, kolor: u32, window: &mut Window) {
    window.paint_quad(fill(prostokat(p), rgb(kolor)).corner_radii(px(promien)));
}

/// Znak wyśrodkowany w punkcie.
fn znak(nazwa: &'static str, x: f32, y: f32, bok: f32, kolor: u32, window: &mut Window, cx: &mut App) {
    let miejsce = prostokat(Prostokat { x: x - bok / 2.0, y: y - bok / 2.0, szer: bok, wys: bok });
    _ = window.paint_svg(miejsce, nazwa.into(), None, TransformationMatrix::default(), rgb(kolor).into(), cx);
}

fn linia_tekstu(tekst: SharedString, rozmiar: f32, waga: FontWeight, kolor: u32, window: &Window) -> ShapedLine {
    kolorowa_linia(tekst, rozmiar, waga, rgb(kolor), window)
}

fn kolorowa_linia(tekst: SharedString, rozmiar: f32, waga: FontWeight, kolor: Rgba, window: &Window) -> ShapedLine {
    let mut kroj = font(CZCIONKA);
    kroj.weight = waga;
    let ciag = TextRun {
        len: tekst.len(),
        font: kroj,
        color: kolor.into(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    window.text_system().shape_line(tekst, px(rozmiar), &[ciag], None)
}

/// Nazwa folderu w jednej albo dwóch liniach. `pole` to pierwsza z nich, druga leży pod nią.
fn dwie_linie(tekst: SharedString, pole: Prostokat, window: &mut Window, cx: &mut App) {
    let waga = FontWeight::SEMIBOLD;
    let linia = linia_tekstu(tekst.clone(), DROBNE, waga, TEKST, window);
    if f32::from(linia.width()) <= pole.szer {
        return napis(tekst, DROBNE, waga, TEKST, pole, window, cx);
    }
    let najdalej = linia.closest_index_for_x(px(pole.szer - 4.0));
    // Łamiemy po odstępie albo znaku, którym ludzie zastępują go w nazwach.
    let po_slowie = tekst[..najdalej].rfind([' ', '-', '_', '.']).map(|i| i + 1);
    let koniec = po_slowie.filter(|&i| i > najdalej / 3).unwrap_or(najdalej);
    let (gora, dol) = tekst.split_at(koniec);
    let druga = Prostokat { y: pole.y + pole.wys, ..pole };
    napis(gora.trim_end().to_string().into(), DROBNE, waga, TEKST, pole, window, cx);
    napis(dol.trim_start().to_string().into(), DROBNE, waga, TEKST, druga, window, cx);
}

/// Jedna linia na środku pola. Za długa kończy się wielokropkiem.
fn napis(tekst: SharedString, rozmiar: f32, waga: FontWeight, kolor: u32, pole: Prostokat, window: &mut Window, cx: &mut App) {
    let linia = skrocona(tekst, rozmiar, waga, kolor, pole.szer, window);
    rysuj_linie(&linia, rozmiar, pole, false, window, cx);
}

/// Za długi tekst kończy się wielokropkiem.
fn skrocona(tekst: SharedString, rozmiar: f32, waga: FontWeight, kolor: u32, szer: f32, window: &Window) -> ShapedLine {
    let uloz = |tekst: SharedString| linia_tekstu(tekst, rozmiar, waga, kolor, window);
    let linia = uloz(tekst.clone());
    if f32::from(linia.width()) <= szer {
        return linia;
    }
    let miejsce = px(szer) - uloz("…".into()).width();
    let skrocony = tekst[..linia.closest_index_for_x(miejsce)].trim_end();
    uloz(format!("{skrocony}…").into())
}

/// Tekst na środku wysokości pola: od lewej albo pośrodku.
fn rysuj_linie(linia: &ShapedLine, rozmiar: f32, pole: Prostokat, od_lewej: bool, window: &mut Window, cx: &mut App) {
    let wysokosc = (rozmiar * 1.35).round();
    let wolne = if od_lewej { 0.0 } else { pole.szer - f32::from(linia.width()) };
    let x = (pole.x + wolne / 2.0).round();
    let y = (pole.y + (pole.wys - wysokosc) / 2.0).round();
    _ = linia.paint(point(px(x), px(y)), px(wysokosc), TextAlign::Left, None, window, cx);
}
