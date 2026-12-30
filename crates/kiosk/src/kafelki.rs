//! Lista zdjęć narysowana bezpośrednio. Położenie każdego zdjęcia jest już policzone w
//! `rdzen::siatka`, więc nie ma po co budować z niego drzewa elementów i układać go drugi raz.
//! W każdej klatce przewijania to najwięcej pracy, a kiosk ma słaby procesor.

use crate::{aplikacja::Kiosk, ikony, motyw::*};
use gpui::{
    App, BorderStyle, Bounds, FontWeight, Pixels, RenderImage, SharedString, TextAlign, TextRun,
    TransformationMatrix, Window, canvas, fill, font, point, prelude::*, px, quad, rgb, rgba, size, transparent_black,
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
/// Węższy pasek ma miejsce tylko na krótkie napisy.
const SZEROKI_PASEK: f32 = 230.0;
const KRESKA: f32 = 18.0;
const PRZERWA: f32 = 11.0;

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
                kafelki.iter().for_each(|k| k.rysuj(ekran, window, cx));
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
        match &self.zdjecie {
            Zdjecie::Jest { obraz, miejsce, ramka } => {
                let miejsce = ekran.na(*miejsce);
                if let Some(z) = &self.zaznaczenie {
                    obwodka(miejsce, z.aktywne, window);
                }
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
                if let Some(z) = &self.zaznaczenie {
                    obwodka(pole, z.aktywne, window);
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
        match &self.zaznaczenie {
            Some(z) => z.rysuj(ekran.na(self.przyciski), window, cx),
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
            let pion = Prostokat { x: r.x + r.szer * t - 1.0, szer: 2.0, ..r };
            let poziom = Prostokat { y: r.y + r.wys * t - 1.0, wys: 2.0, ..r };
            window.paint_quad(fill(prostokat(pion), rgba(TROJPODZIAL)));
            window.paint_quad(fill(prostokat(poziom), rgba(TROJPODZIAL)));
        }
    }
    // Biała linia z ciemną obwódką po obu stronach: widać ją i na śniegu, i na nocnym niebie.
    let linia = if aktywne { 4.0 } else { 3.0 };
    if ramka.klienta {
        ramka_ciagla(r, linia, window);
    } else {
        ramka_przerywana(r, linia, window);
    }
    if aktywne {
        let bok = bok_rogu(r);
        let grubosc = (bok * 0.24).round().clamp(4.0, 10.0);
        let katowniki = [(r.x, r.y), (prawo - bok, r.y), (r.x, dol - bok), (prawo - bok, dol - bok)];
        for (nr, (x, y)) in katowniki.into_iter().enumerate() {
            let (w_prawo, w_dol) = (nr % 2 == 1, nr >= 2);
            let poziom = Prostokat { x, y: if w_dol { y + bok - grubosc } else { y }, szer: bok, wys: grubosc };
            let pion = Prostokat { x: if w_prawo { x + bok - grubosc } else { x }, y, szer: grubosc, wys: bok };
            for p in [poziom, pion] {
                window.paint_quad(fill(prostokat(p.powieksz(2.0)), rgba(OBWODKA)).corner_radii(px(4.0)));
            }
            for p in [poziom, pion] {
                kwadrat(p, 2.0, POWIERZCHNIA, window);
            }
        }
    }
}

fn ramka_ciagla(r: Prostokat, linia: f32, window: &mut Window) {
    let obrys = |p: Prostokat, grubosc: f32, kolor: gpui::Rgba| {
        quad(prostokat(p), px(0.0), transparent_black(), px(grubosc), kolor, BorderStyle::Solid)
    };
    window.paint_quad(obrys(r, linia + 2.0, rgba(OBWODKA)));
    window.paint_quad(obrys(r.powieksz(-1.0), linia, rgb(POWIERZCHNIA)));
}

/// Kreski rozkładają się równo na każdym boku, więc w rogach zawsze jest kreska, a nie przerwa.
fn ramka_przerywana(r: Prostokat, linia: f32, window: &mut Window) {
    let r = r.powieksz(-1.0);
    let mut kreski = Vec::with_capacity(64);
    let rozloz = |dlugosc: f32| {
        let kreska = KRESKA.min(dlugosc);
        let ile = ((dlugosc + PRZERWA) / (KRESKA + PRZERWA)).round().max(2.0);
        (0..ile as usize).map(move |i| ((dlugosc - kreska) * i as f32 / (ile - 1.0)).round())
    };
    for d in rozloz(r.szer) {
        for y in [r.y, r.y + r.wys - linia] {
            kreski.push(Prostokat { x: r.x + d, y, szer: KRESKA.min(r.szer), wys: linia });
        }
    }
    for d in rozloz(r.wys) {
        for x in [r.x, r.x + r.szer - linia] {
            kreski.push(Prostokat { x, y: r.y + d, szer: linia, wys: KRESKA.min(r.wys) });
        }
    }
    kreski.iter().for_each(|k| window.paint_quad(fill(prostokat(k.powieksz(1.0)), rgba(OBWODKA))));
    kreski.iter().for_each(|k| window.paint_quad(fill(prostokat(*k), rgb(POWIERZCHNIA))));
}

/// Obwódka na zewnątrz zdjęcia, żeby niczego na nim nie zasłaniała.
fn obwodka(zdjecie: Prostokat, aktywne: bool, window: &mut Window) {
    let g = if aktywne { 6.0 } else { 4.0 };
    let (b, tlo, kolor) = (prostokat(zdjecie.powieksz(g)), transparent_black(), rgb(NIEBIESKI));
    window.paint_quad(quad(b, px(g + 2.0), tlo, px(g), kolor, BorderStyle::Solid));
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
