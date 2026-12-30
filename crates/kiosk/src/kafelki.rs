//! Lista zdjęć narysowana bezpośrednio. Położenie każdego zdjęcia jest już policzone w
//! `rdzen::siatka`, więc nie ma po co budować z niego drzewa elementów i układać go drugi raz.
//! W każdej klatce przewijania to najwięcej pracy, a kiosk ma słaby procesor.

use crate::{
    aplikacja::{Kiosk, Miejsce},
    ekrany::zdjec,
    ikony,
    motyw::*,
    styl,
};
use gpui::{
    App, BorderStyle, Bounds, Corners, Edges, FontWeight, PaintQuad, Pixels, RenderImage, Rgba, ShapedLine,
    SharedString, TextAlign, TextRun, TransformationMatrix, Window, canvas, fill, font, point, prelude::*, px, quad, rgb, rgba, size, transparent_black,
};
use rdzen::{
    Prostokat,
    gesty::Cel,
    kadr::{Kadr, Kadrowanie},
    siatka::{Narzedzie, Panel, bok_rogu, ramka_na_ekranie},
    wybor::ZdjecieId,
};
use std::{collections::HashSet, sync::Arc};

/// O tyle karta zaznaczonego zdjęcia wystaje poza nie. Dwie sąsiednie nie mogą się zetknąć,
/// więc musi być mniejszy niż połowa `ODSTEP` z `siatka.rs`.
const ZAPAS_KARTY: f32 = 6.0;
/// Węższy podpis obok liczby sztuk byłby nieczytelny, więc go nie ma.
const NAJWEZSZY_PODPIS: f32 = 150.0;
/// Ptaszek zaznaczonego zdjęcia: średnica z białą obwódką i to, o ile jego środek leży w głąb
/// zdjęcia. Reszta wystaje na tło, ale nie dosięga sąsiedniego zdjęcia.
const PTASZEK: f32 = 64.0;
const PTASZEK_W_GLAB: f32 = 10.0;
/// Chmurka z zamówieniem w innym formacie: wysokość i to, ile z niej wystaje nad zdjęcie.
const CHMURKA: f32 = 40.0;
const CHMURKA_NAD: f32 = 26.0;
const KRESKA: f32 = 14.0;
const PRZERWA: f32 = 10.0;

/// Dłuższy bok zdjęcia, które wystaje z narysowanego folderu.
pub const OKLADKA: f32 = 132.0;

enum Zdjecie {
    Jest(Obrazek),
    Wczytuje,
    Uszkodzone,
}

/// Zdjęcie z ramką kadru albo z białymi paskami.
struct Obrazek {
    obraz: Arc<RenderImage>,
    miejsce: Miejsce,
    ramka: Option<Ramka>,
}

struct Ramka {
    kadr: Kadr,
    /// Ustawił ją klient. Bez tego to tylko propozycja i wysyłamy całe zdjęcie.
    klienta: bool,
    /// Klient właśnie ją przesuwa.
    trzymana: bool,
}

struct Zaznaczenie {
    sztuki: u32,
    /// Ma pod sobą narzędzia zamiast samej liczby sztuk.
    aktywne: bool,
}

/// Wszystko, czego trzeba do narysowania jednego zdjęcia, we współrzędnych całej listy.
struct Kafelek {
    pole: Prostokat,
    pasek: Prostokat,
    sztuki: Prostokat,
    zdjecie: Zdjecie,
    zaznaczenie: Option<Zaznaczenie>,
    podpis: Podpis,
    /// Ile sztuk tego zdjęcia klient zamówił w pozostałych formatach.
    chmurki: Vec<SharedString>,
}

/// Data i nazwa pliku. W folderach sama nazwa.
pub struct Podpis {
    pub data: Option<SharedString>,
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
        let grupa = |(nr, pole): (usize, Prostokat)| (pole, self.grupy[nr].nazwa.clone(), self.grupy[nr].zdjecia.clone());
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
                for (pole, nazwa, zdjecia) in &grupy {
                    nazwa_grupy(ekran.na(*pole), nazwa.clone(), zdjecia.clone(), window, cx);
                }
                // Ptaszki i chmurki wystają poza swoje zdjęcia, więc sąsiednie nie mogą ich
                // przykryć. Aktywne na końcu, bo wystaje z niego najwięcej.
                let aktywny = |k: &&Kafelek| k.zaznaczenie.as_ref().is_some_and(|z| z.aktywne);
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
                    okladka: self.podglady.daj(folder.okladka).map(|w| (w.obraz.clone(), w.proporcja_obrazu())),
                    wybrane: wybrane[i],
                    wcisnieta: self.gesty.nacisniety() == Some(Cel::Kafelek(i)),
                }
            })
            .collect()
    }

    fn kafelek(&self, i: usize) -> Kafelek {
        let id = self.kolejnosc[i];
        let zdjecie = match self.obrazek(id, self.miejsce_obrazu(i), self.gesty.kadrowane() == Some(i)) {
            Some(obrazek) => Zdjecie::Jest(obrazek),
            None if self.podglady.uszkodzone(id) => Zdjecie::Uszkodzone,
            None => Zdjecie::Wczytuje,
        };
        let aktywne = self.aktywne() == Some(id);
        Kafelek {
            pole: self.siatka.pole(i),
            pasek: self.siatka.pasek(i),
            sztuki: self.siatka.sztuki(i),
            zdjecie,
            zaznaczenie: self.pozycja(id).map(|p| Zaznaczenie { sztuki: p.sztuki, aktywne }),
            podpis: self.podpis(id),
            chmurki: self.chmurki(id),
        }
    }

    /// `None`, dopóki nie ma podglądu.
    fn obrazek(&self, id: ZdjecieId, miejsce: Option<Miejsce>, trzymana: bool) -> Option<Obrazek> {
        let obraz = self.podglady.daj(id)?.obraz.clone();
        let ramka = self.kadr(id).map(|(kadr, klienta)| Ramka { kadr, klienta, trzymana });
        Some(Obrazek { obraz, miejsce: miejsce?, ramka })
    }

    /// „10x15 - 2” dla każdego z pozostałych formatów, w których klient zamówił to zdjęcie.
    fn chmurki(&self, id: ZdjecieId) -> Vec<SharedString> {
        if self.formaty.len() < 2 {
            return Vec::new();
        }
        let sztuki = |k| Some((k, self.wybor.pozycja(id, k)?.sztuki)).filter(|_| k != self.kanal());
        let napis = |(k, sztuki)| {
            let produkt = self.produkt(k);
            // Sam format nie wystarczy, gdy klient wybrał go na dwóch papierach.
            let takich = self.formaty.iter().filter(|&&k| self.produkt(k).format == produkt.format).count();
            let nazwa = if takich > 1 { produkt.nazwa() } else { produkt.format.clone() };
            format!("{nazwa} - {sztuki}").into()
        };
        self.formaty.iter().filter_map(|&k| sztuki(k)).map(napis).collect()
    }

    fn narzedzia(&self, gora: f32, wysokosc: f32) -> Option<Narzedzia> {
        let nr = self.nr_aktywnego().filter(|&nr| self.siatka.widac(nr, gora, wysokosc))?;
        let pozycja = self.pozycja(self.kolejnosc[nr])?;
        Some(Narzedzia {
            panel: self.siatka.panel(nr, gora, wysokosc),
            sztuki: pozycja.sztuki,
            pelny: pozycja.pelny,
            zmienione: pozycja.kadrowanie() != Kadrowanie::Cale,
            wcisniete: match self.gesty.nacisniety() {
                Some(Cel::Przycisk { co, .. }) => Some(co),
                _ => None,
            },
        })
    }

    /// Jedno zdjęcie na cały ekran. Dotyk obsługuje `aplikacja`, tak samo jak na liście.
    pub fn powiekszone_zdjecie(&self, id: ZdjecieId) -> impl IntoElement + use<> {
        let obrazek = self.obrazek(id, self.miejsce_powiekszenia(id), self.gesty.kadrowane().is_some());
        let pole = self.pole_powiekszenia.clone();
        canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                let miejsce = pole.get().origin;
                let ekran = Ekran { x: miejsce.x.into(), y: miejsce.y.into(), skala: window.scale_factor() };
                if let Some(o) = &obrazek {
                    o.rysuj(ekran, 0.0, true, window);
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
    fn rysuj(&self, ekran: Ekran, window: &mut Window, cx: &mut App) {
        let pole = ekran.na(self.pole);
        match &self.zaznaczenie {
            Some(z) if z.aktywne => karta(pole, styl::KARTA.aktywna, window),
            Some(_) => {
                let calosc = Prostokat { wys: pole.wys + self.pasek.wys, ..pole }.zaokraglij(ekran.skala);
                karta(calosc, styl::KARTA.wybrana, window);
            }
            None => {
                let zdjecie = if let Zdjecie::Jest(o) = &self.zdjecie { ekran.na(o.miejsce.obraz) } else { pole };
                cien_pod(zdjecie, styl::ROG_ZDJECIA, styl::CIEN_ZDJECIA, window);
            }
        }
        match &self.zdjecie {
            Zdjecie::Jest(obrazek) => {
                let rog = if self.zaznaczenie.is_some() { 0.0 } else { styl::ROG_ZDJECIA };
                obrazek.rysuj(ekran, rog, self.zaznaczenie.as_ref().is_some_and(|z| z.aktywne), window);
            }
            Zdjecie::Wczytuje | Zdjecie::Uszkodzone => {
                kwadrat(pole, styl::ROG_ZDJECIA, PUSTE, window);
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
        match &self.zaznaczenie {
            Some(z) if !z.aktywne => self.liczba_sztuk(z.sztuki, ekran.na(self.sztuki), window, cx),
            Some(_) => {}
            // Podpis bliżej swojego zdjęcia niż tego pod spodem.
            None => self.podpis.rysuj(Prostokat { y: pole.y + pole.wys + 6.0, wys: 54.0, ..pole }, false, window, cx),
        }
    }

    /// Duża liczba w niebieskim prostokącie: z daleka widać, że zdjęcie jest wybrane. Obok
    /// podpis, jeśli się mieści.
    fn liczba_sztuk(&self, sztuki: u32, pole: Prostokat, window: &mut Window, cx: &mut App) {
        let linia = linia_tekstu(format!("{sztuki} szt.").into(), 34.0, FontWeight::BOLD, NA_WYBRANYM, window);
        let na_liczbe = (f32::from(linia.width()) + 40.0).round();
        let na_podpis = pole.szer - na_liczbe - 14.0;
        let jest_podpis = na_podpis >= NAJWEZSZY_PODPIS;
        let liczba = Prostokat { szer: if jest_podpis { na_liczbe } else { pole.szer }, ..pole };
        kwadrat(liczba, 10.0, WYBRANE, window);
        rysuj_linie(&linia, 34.0, liczba, false, window, cx);
        if jest_podpis {
            let miejsce = Prostokat { x: pole.x + na_liczbe + 14.0, szer: na_podpis, ..pole };
            self.podpis.rysuj(miejsce, true, window, cx);
        }
    }

    /// To, co wystaje poza zdjęcie.
    fn rysuj_dodatki(&self, ekran: Ekran, window: &mut Window, cx: &mut App) {
        let pole = ekran.na(self.pole);
        // Aktywne nie ma ptaszka, bo w rogu jest uchwyt ramki.
        let jest_ptaszek = self.zaznaczenie.as_ref().is_some_and(|z| !z.aktywne);
        if jest_ptaszek {
            ptaszek(pole, window, cx);
        }
        let linie: Vec<_> = self
            .chmurki
            .iter()
            .map(|c| linia_tekstu(c.clone(), DROBNE, FontWeight::BOLD, styl::DYMEK.1, window))
            .collect();
        let szerokosc = |l: &ShapedLine| f32::from(l.width()).ceil() + 28.0;
        // Obok siebie, a na wąskim zdjęciu jedna pod drugą.
        let prawo = pole.x + pole.szer - if jest_ptaszek { PTASZEK / 2.0 + PTASZEK_W_GLAB + 4.0 } else { 0.0 };
        let razem = linie.iter().map(szerokosc).sum::<f32>() + 8.0 * linie.len().saturating_sub(1) as f32;
        let obok = razem <= prawo - pole.x;
        let na_srodku = |szer: f32| (pole.x + (pole.szer - szer) / 2.0).min(prawo - szer).max(pole.x - ZAPAS_KARTY).round();
        let (mut x, mut y) = (na_srodku(razem), pole.y - CHMURKA_NAD);
        for linia in &linie {
            let szer = szerokosc(linia);
            let miejsce = Prostokat { x: if obok { x } else { na_srodku(szer) }, y, szer, wys: CHMURKA };
            kwadrat(miejsce.powieksz(2.0), 12.0, BIEL, window);
            kwadrat(miejsce, 10.0, styl::DYMEK.0, window);
            rysuj_linie(linia, DROBNE, miejsce, false, window, cx);
            if obok {
                x += szer + 8.0;
            } else {
                y += CHMURKA + 6.0;
            }
        }
    }
}

impl Obrazek {
    fn rysuj(&self, ekran: Ekran, rog: f32, aktywne: bool, window: &mut Window) {
        if let Some(kartka) = self.miejsce.kartka {
            let kartka = ekran.na(kartka);
            cien_pod(kartka, 0.0, styl::CIEN_ZDJECIA, window);
            kwadrat(kartka, 0.0, BIEL, window);
        }
        let miejsce = ekran.na(self.miejsce.obraz);
        let b = prostokat(miejsce);
        // Nieudane wgranie obrazu do karty graficznej zostawia puste miejsce do następnej klatki.
        _ = window.paint_image(b, b, px(rog).into(), self.obraz.clone(), 0, false);
        if let Some(r) = &self.ramka {
            let na_ekranie = ramka_na_ekranie(miejsce, r.kadr).zaokraglij(ekran.skala);
            rysuj_ramke(miejsce, na_ekranie, r, aktywne, window);
        }
    }
}

impl Podpis {
    fn rysuj(&self, pole: Prostokat, od_lewej: bool, window: &mut Window, cx: &mut App) {
        let mut linia = |tekst: &SharedString, rozmiar, waga, kolor, pole: Prostokat| {
            let linia = skrocona(tekst.clone(), rozmiar, waga, kolor, pole.szer, window);
            rysuj_linie(&linia, rozmiar, pole, od_lewej, window, cx);
        };
        let Some(data) = &self.data else {
            return linia(&self.nazwa, DROBNE, FontWeight::NORMAL, TEKST_DRUGI, pole);
        };
        let polowa = (pole.wys / 2.0).round();
        linia(data, DROBNE, FontWeight::SEMIBOLD, TEKST, Prostokat { wys: polowa, ..pole });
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
                Narzedzie::Sztuki => {
                    // Wygląda jak pole do wpisywania, bo dotknięcie otwiera klawiaturę.
                    let tlo = if wcisniete { ARKUSZ_WCISNIETY } else { BIEL };
                    window.paint_quad(quad(prostokat(r), px(PROMIEN), rgb(tlo), px(2.0), rgb(ARKUSZ_OBRYS), BorderStyle::Solid));
                    napis(self.sztuki.to_string().into(), 34.0, FontWeight::BOLD, TEKST, r, window, cx);
                    continue;
                }
                Narzedzie::PelnyEkran => {
                    let kreska = Prostokat { x: pole.x, y: r.y + 4.0, szer: 1.0, wys: r.wys - 8.0 };
                    window.paint_quad(fill(prostokat(kreska), rgba(styl::LINIA)));
                    (ikony::PELNY_EKRAN, "Pełny ekran", false)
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

/// „Lipiec 2026” nad zdjęciami z tego miesiąca, a dalej linia do końca listy.
fn nazwa_grupy(pole: Prostokat, nazwa: SharedString, zdjecia: SharedString, window: &mut Window, cx: &mut App) {
    // Dół zostaje wolny na chmurki i ptaszki pierwszych zdjęć.
    let linia = Prostokat { wys: 44.0, ..pole };
    let tytul = linia_tekstu(nazwa, NAGLOWEK, FontWeight::BOLD, TEKST, window);
    rysuj_linie(&tytul, NAGLOWEK, linia, true, window, cx);
    let x = pole.x + f32::from(tytul.width()) + 18.0;
    let ile = linia_tekstu(zdjecia, DROBNE, FontWeight::NORMAL, TEKST_DRUGI, window);
    rysuj_linie(&ile, DROBNE, Prostokat { x, y: linia.y + 3.0, ..linia }, true, window, cx);
    let x = (x + f32::from(ile.width()) + 18.0).round();
    let kreska = Prostokat { x, y: (linia.y + linia.wys / 2.0 + 2.0).round(), szer: pole.x + pole.szer - x, wys: 2.0 };
    if kreska.szer > 0.0 {
        window.paint_quad(fill(prostokat(kreska), rgba(styl::LINIA_GRUPY)));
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
        // Linie trójpodziału pomagają ustawić horyzont i twarz.
        for t in [1.0 / 3.0, 2.0 / 3.0] {
            let pion = Prostokat { x: (r.x + r.szer * t).round(), szer: 1.0, ..r };
            let poziom = Prostokat { y: (r.y + r.wys * t).round(), wys: 1.0, ..r };
            window.paint_quad(fill(prostokat(pion), rgba(TROJPODZIAL)));
            window.paint_quad(fill(prostokat(poziom), rgba(TROJPODZIAL)));
        }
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

/// Tło zaznaczonego zdjęcia. To, które klient właśnie obrabia, wyraźnie się różni.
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

/// Znacznik zaznaczonego zdjęcia. Leży na rogu i wystaje na tło, więc widać go na każdym zdjęciu.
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
    let mut kroj = font(CZCIONKA);
    kroj.weight = waga;
    let ciag = TextRun {
        len: tekst.len(),
        font: kroj,
        color: rgb(kolor).into(),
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
