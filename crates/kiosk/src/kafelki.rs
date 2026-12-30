//! Lista zdjęć narysowana bezpośrednio. Położenie każdego zdjęcia jest już policzone w
//! `rdzen::siatka`, więc nie ma po co budować z niego drzewa elementów i układać go drugi raz.
//! W każdej klatce przewijania to najwięcej pracy, a kiosk ma słaby procesor.

use crate::{aplikacja::Kiosk, ikony, motyw::*};
use gpui::{
    App, BorderStyle, Bounds, Corners, Edges, FontWeight, PaintQuad, Pixels, RenderImage, Rgba, SharedString,
    TextAlign, TextRun, TransformationMatrix, Window, canvas, fill, font, point, prelude::*, px, quad, rgb, rgba, size, transparent_black,
};
use rdzen::{
    Prostokat,
    gesty::Cel,
    kadr::Kadr,
    siatka::{bok_rogu, ramka_na_ekranie},
    wybor::ZdjecieId,
};
use std::{ops::Range, sync::Arc};

/// Zaokrąglenie zdjęcia, którego nikt nie wybrał. Wybrane ma ostre rogi, jak odbitka.
const ROG_ZDJECIA: f32 = 6.0;
const OBRYS_PASKA: f32 = 2.0;
/// O tyle karta zaznaczonego zdjęcia wystaje poza nie. Dwie sąsiednie nie mogą się zetknąć,
/// więc musi być mniejszy niż połowa `ODSTEP` z `siatka.rs`.
const ZAPAS_KARTY: f32 = 6.0;
/// Węższy pasek ma miejsce tylko na krótkie napisy.
const SZEROKI_PASEK: f32 = 230.0;
const KRESKA: f32 = 14.0;
const PRZERWA: f32 = 10.0;

enum Zdjecie {
    Jest { obraz: Arc<RenderImage>, miejsce: Prostokat, ramka: Option<Ramka> },
    Wczytuje,
    Uszkodzone,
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
    /// Sztuki tego samego zdjęcia w pozostałych formatach.
    inne: Option<SharedString>,
    aktywne: bool,
    /// Przycisk pod palcem: −1 albo 1.
    wcisniety: Option<i32>,
}

/// Wszystko, czego trzeba do narysowania jednego zdjęcia, we współrzędnych całej listy.
struct Kafelek {
    pole: Prostokat,
    pasek: Prostokat,
    przyciski: Prostokat,
    zdjecie: Zdjecie,
    zaznaczenie: Option<Zaznaczenie>,
    podpis: SharedString,
    /// Podpis mówi o zamówieniu w innym formacie, a nie o dacie.
    zamowione_gdzie_indziej: bool,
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
    pub fn kafelki(&self, widoczne: Range<usize>) -> impl IntoElement + use<> {
        let wysokosc = self.wysokosc_listy();
        let kafelki: Vec<_> = widoczne
            .filter(|&i| self.siatka.widac(i, self.przewiniecie, wysokosc))
            .map(|i| self.kafelek(i))
            .collect();
        let przewiniecie = self.przewiniecie;
        canvas(
            |_, _, _| {},
            move |miejsce, _, window, cx| {
                let (x, y) = (f32::from(miejsce.origin.x), f32::from(miejsce.origin.y));
                let ekran = Ekran { x, y: y - przewiniecie, skala: window.scale_factor() };
                // Aktywne na końcu, żeby sąsiednie zdjęcia nie przykryły jego karty i uchwytów.
                let aktywny = |k: &&Kafelek| k.zaznaczenie.as_ref().is_some_and(|z| z.aktywne);
                kafelki.iter().filter(|k| !aktywny(k)).for_each(|k| k.rysuj(ekran, window, cx));
                kafelki.iter().filter(aktywny).for_each(|k| k.rysuj(ekran, window, cx));
            },
        )
        .absolute()
        .inset_0()
    }

    fn kafelek(&self, i: usize) -> Kafelek {
        let id = self.kolejnosc[i];
        let pasek = self.siatka.pasek(i);
        let szeroki = pasek.szer >= SZEROKI_PASEK;
        let zdjecie = match (self.podglady.daj(id), self.miejsce_obrazu(i)) {
            (Some(wpis), Some(miejsce)) => {
                let trzymana = self.gesty.kadrowane() == Some(i);
                let ramka = self.kadr(id).map(|(kadr, klienta)| Ramka { kadr, klienta, trzymana });
                Zdjecie::Jest { obraz: wpis.obraz.clone(), miejsce, ramka }
            }
            _ if self.podglady.uszkodzone(id) => Zdjecie::Uszkodzone,
            _ => Zdjecie::Wczytuje,
        };
        let inne = self.inne_formaty(id);
        let zaznaczenie = self.wybor.pozycja(id, self.kanal()).map(|p| Zaznaczenie {
            sztuki: p.sztuki,
            inne: inne.as_ref().map(|(napis, ile)| if szeroki { napis.clone() } else { format!("+{ile}").into() }),
            aktywne: self.aktywne == Some(id),
            wcisniety: match self.gesty.nacisniety() {
                Some(Cel::Przycisk { nr, zmiana }) if nr == i => Some(zmiana),
                _ => None,
            },
        });
        let zamowione_gdzie_indziej = inne.is_some();
        Kafelek {
            pole: self.siatka.pole(i),
            pasek,
            przyciski: self.siatka.przyciski(i),
            zdjecie,
            zaznaczenie,
            podpis: inne.map_or_else(|| self.podpis(id, szeroki).into(), |(napis, _)| napis),
            zamowione_gdzie_indziej,
        }
    }

    /// Nazwy i sztuki pozostałych formatów tego zdjęcia oraz ich suma.
    fn inne_formaty(&self, id: ZdjecieId) -> Option<(SharedString, u32)> {
        if self.formaty.len() < 2 {
            return None;
        }
        let inne = self.wybor.formaty_zdjecia(id);
        let inne: Vec<_> = inne.filter(|(k, _)| *k != self.kanal() && self.formaty.contains(k)).collect();
        let napisy: Vec<_> = inne.iter().map(|(k, p)| format!("{}: {}", self.produkt(*k).nazwa(), p.sztuki)).collect();
        (!inne.is_empty()).then(|| (napisy.join(", ").into(), inne.iter().map(|(_, p)| p.sztuki).sum()))
    }
}

impl Kafelek {
    fn rysuj(&self, ekran: Ekran, window: &mut Window, cx: &mut App) {
        let pole = ekran.na(self.pole);
        if let Some(z) = &self.zaznaczenie {
            karta(pole, ekran.na(self.pasek), z.aktywne, window);
        }
        match &self.zdjecie {
            Zdjecie::Jest { obraz, miejsce, ramka } => {
                let miejsce = ekran.na(*miejsce);
                let rog = if self.zaznaczenie.is_some() { 0.0 } else { ROG_ZDJECIA };
                let b = prostokat(miejsce);
                // Nieudane wgranie obrazu do karty graficznej zostawia puste miejsce do następnej klatki.
                _ = window.paint_image(b, b, px(rog).into(), obraz.clone(), 0, false);
                if let (Some(r), Some(z)) = (ramka, &self.zaznaczenie) {
                    let na_ekranie = ramka_na_ekranie(miejsce, r.kadr).zaokraglij(ekran.skala);
                    rysuj_ramke(miejsce, na_ekranie, r, z.aktywne, window);
                }
            }
            Zdjecie::Wczytuje | Zdjecie::Uszkodzone => {
                kwadrat(pole, ROG_ZDJECIA, PUSTE, window);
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
            Some(z) => {
                z.rysuj(ekran.na(self.przyciski), window, cx);
                if !z.aktywne {
                    ptaszek(pole, window, cx);
                }
            }
            None => {
                let (waga, kolor) = if self.zamowione_gdzie_indziej {
                    (FontWeight::SEMIBOLD, NIEBIESKI)
                } else {
                    (FontWeight::NORMAL, TEKST_DRUGI)
                };
                // Podpis bliżej swojego zdjęcia niż tego pod spodem.
                let miejsce = Prostokat { wys: self.pasek.wys * 0.75, ..self.pasek };
                napis(self.podpis.clone(), DROBNE, waga, kolor, ekran.na(miejsce), window, cx);
            }
        }
    }
}

impl Zaznaczenie {
    /// Przyciski − i + z liczbą sztuk pośrodku.
    fn rysuj(&self, r: Prostokat, window: &mut Window, cx: &mut App) {
        let promien = px(r.wys / 2.0);
        let (tlo, obrys) = (rgb(POWIERZCHNIA), rgb(NIEBIESKI));
        window.paint_quad(quad(prostokat(r), promien, tlo, px(OBRYS_PASKA), obrys, BorderStyle::Solid));
        let srednica = r.wys - 2.0 * OBRYS_PASKA;
        // Ostatnia sztuka: ten sam przycisk usuwa zdjęcie z zamówienia, więc pokazuje kosz.
        let minus = if self.sztuki > 1 { ikony::MINUS } else { ikony::KOSZ };
        let przyciski = [
            (-1, r.x, minus, NIEBIESKI_JASNY, NIEBIESKI),
            (1, r.x + r.szer - r.wys, ikony::PLUS, NIEBIESKI, POWIERZCHNIA),
        ];
        for (zmiana, x, ikona, tlo, kolor) in przyciski {
            let pod_palcem = self.wcisniety == Some(zmiana);
            let (tlo, kolor) = if pod_palcem { (NIEBIESKI_WCISNIETY, POWIERZCHNIA) } else { (tlo, kolor) };
            // Kółko mieści się w obrysie całości, żeby go nie zamalować.
            let kolko = Prostokat { x: x + OBRYS_PASKA, y: r.y + OBRYS_PASKA, szer: srednica, wys: srednica };
            kwadrat(kolko, srednica / 2.0, tlo, window);
            znak(ikona, x + r.wys / 2.0, r.y + r.wys / 2.0, 30.0, kolor, window, cx);
        }
        let srodek = Prostokat { x: r.x + r.wys + 4.0, szer: r.szer - 2.0 * r.wys - 8.0, ..r };
        let liczba = self.sztuki.to_string();
        match &self.inne {
            None => {
                let tekst = if r.szer >= SZEROKI_PASEK { format!("{liczba} szt.") } else { liczba };
                napis(tekst.into(), DUZE, FontWeight::BOLD, TEKST, srodek, window, cx);
            }
            Some(inne) => {
                let gora = Prostokat { y: r.y + 2.0, wys: 28.0, ..srodek };
                napis(liczba.into(), DUZE - 2.0, FontWeight::BOLD, TEKST, gora, window, cx);
                let dol = Prostokat { y: r.y + 26.0, wys: 24.0, ..srodek };
                napis(inne.clone(), NAJMNIEJSZE, FontWeight::NORMAL, TEKST_DRUGI, dol, window, cx);
            }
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
        for (zapas, kolor) in [(1.5, rgba(OBWODKA)), (0.0, rgb(POWIERZCHNIA))] {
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
    window.paint_quad(obrys(r.powieksz(-1.0), linia, rgb(POWIERZCHNIA)));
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
            kwadrat(Prostokat { x: r.x + d, y, szer: KRESKA.min(r.szer), wys: linia }, linia / 2.0, POWIERZCHNIA, window);
        }
    }
    for d in rozloz(r.wys) {
        for x in [r.x, r.x + r.szer - linia] {
            kwadrat(Prostokat { x, y: r.y + d, szer: linia, wys: KRESKA.min(r.wys) }, linia / 2.0, POWIERZCHNIA, window);
        }
    }
}

/// Wspólne tło zdjęcia i jego przycisków. Zaznaczone leży na jasnej karcie z obrysem,
/// a to, które klient właśnie obrabia, na pełnej niebieskiej.
fn karta(pole: Prostokat, pasek: Prostokat, aktywne: bool, window: &mut Window) {
    let calosc = Prostokat { wys: pasek.y + pasek.wys - pole.y, ..pole }.powieksz(ZAPAS_KARTY);
    let tlo = rgb(if aktywne { NIEBIESKI } else { NIEBIESKI_KARTY });
    window.paint_quad(quad(prostokat(calosc), px(PROMIEN), tlo, px(4.0), rgb(NIEBIESKI), BorderStyle::Solid));
}

/// Znacznik na zdjęciu już zaznaczonym. Aktywne go nie ma, bo w rogu jest uchwyt ramki.
fn ptaszek(pole: Prostokat, window: &mut Window, cx: &mut App) {
    let (x, y) = (pole.x + pole.szer - 30.0, pole.y + 30.0);
    for (srednica, kolor) in [(48.0, POWIERZCHNIA), (42.0, NIEBIESKI)] {
        let kolo = Prostokat { x: x - srednica / 2.0, y: y - srednica / 2.0, szer: srednica, wys: srednica };
        kwadrat(kolo, srednica / 2.0, kolor, window);
    }
    znak(ikony::PTASZEK, x, y, 30.0, POWIERZCHNIA, window, cx);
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

/// Jedna linia na środku pola. Za długa kończy się wielokropkiem.
fn napis(tekst: SharedString, rozmiar: f32, waga: FontWeight, kolor: u32, pole: Prostokat, window: &mut Window, cx: &mut App) {
    if tekst.is_empty() {
        return;
    }
    let mut kroj = font(CZCIONKA);
    kroj.weight = waga;
    let uloz = |tekst: SharedString| {
        let ciag = TextRun {
            len: tekst.len(),
            font: kroj.clone(),
            color: rgb(kolor).into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        window.text_system().shape_line(tekst, px(rozmiar), &[ciag], None)
    };
    let mut linia = uloz(tekst.clone());
    if f32::from(linia.width()) > pole.szer {
        let miejsce = px(pole.szer) - uloz("…".into()).width();
        let skrocony = tekst[..linia.closest_index_for_x(miejsce)].trim_end();
        linia = uloz(format!("{skrocony}…").into());
    }
    let wysokosc = (rozmiar * 1.35).round();
    let x = (pole.x + (pole.szer - f32::from(linia.width())) / 2.0).round();
    let y = (pole.y + (pole.wys - wysokosc) / 2.0).round();
    _ = linia.paint(point(px(x), px(y)), px(wysokosc), TextAlign::Left, None, window, cx);
}
