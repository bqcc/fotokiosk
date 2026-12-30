//! Rysowanie trzech ekranów. Tu nie ma żadnych decyzji: stan zmienia `aplikacja`.

use crate::{
    aplikacja::{Ekran, Kiosk, Okno, SUWAK, Sortowanie, UCHWYT_SUWAKA, prostokat},
    dotyk::Faza,
};
use gpui::{
    AnyElement, Bounds, Context, Div, FontWeight, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ObjectFit, Pixels, Render, Rgba, ScrollEvent, SharedString, Stateful, Window, canvas, div,
    img, prelude::*, px, rgb, rgba,
};
use nosniki::{Nosnik, Rodzaj};
use rdzen::{
    Prostokat,
    produkty::Produkt,
    siatka::{WIELKOSCI, bok_rogu, obraz_w_polu, ramka_na_ekranie},
    wybor::{NAJWIECEJ_FORMATOW, ZdjecieId, odmien},
};
use std::collections::HashSet;

const TLO: u32 = 0xF3F4F6;
const BIALY: u32 = 0xFFFFFF;
const TEKST: u32 = 0x1A2230;
const SZARY: u32 = 0x5B6472;
const LINIA: u32 = 0xD5DAE1;
const POLE: u32 = 0xE4E7EC;
const NIEBIESKI: u32 = 0x1556C5;
const JASNONIEBIESKI: u32 = 0xE3ECFB;
const ZIELONY: u32 = 0x147A46;
const OSTRZEZENIE: u32 = 0xFFF1CC;
/// Prawie czarny, do przyciemnień i obwódek. Dwie ostatnie cyfry to krycie.
const CIEN_KADRU: u32 = 0x0A101AB8;
const CIEN_PROPOZYCJI: u32 = 0x0A101A73;
const OBWODKA: u32 = 0x0A101AD9;

fn zdjec(ile: usize) -> String {
    odmien(ile as u64, "zdjęcie", "zdjęcia", "zdjęć")
}

fn sztuk(ile: u32) -> String {
    odmien(ile.into(), "sztuka", "sztuki", "sztuk")
}

/// Każdy przycisk ma co najmniej 64 piksele wysokości, na kiosku 1,7 cm.
fn przycisk(id: impl Into<SharedString>, tekst: impl Into<SharedString>, tlo: u32, kolor: u32) -> Stateful<Div> {
    div()
        .id(id.into())
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(px(64.0))
        .px(px(28.0))
        .rounded(px(12.0))
        .bg(rgb(tlo))
        .text_color(rgb(kolor))
        .text_size(px(24.0))
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .active(|s| s.opacity(0.75))
        .child(tekst.into())
}

fn zwykly(id: impl Into<SharedString>, tekst: impl Into<SharedString>) -> Stateful<Div> {
    przycisk(id, tekst, BIALY, TEKST).border_1().border_color(rgb(LINIA))
}

/// Przycisk, który może być wybrany.
fn wybierany(id: impl Into<SharedString>, tekst: impl Into<SharedString>, wybrany: bool) -> Stateful<Div> {
    if wybrany {
        przycisk(id, tekst, NIEBIESKI, BIALY).border_1().border_color(rgb(NIEBIESKI))
    } else {
        zwykly(id, tekst)
    }
}

fn belka() -> Div {
    div().flex().flex_none().items_center().gap(px(16.0)).px(px(24.0)).bg(rgb(BIALY)).border_color(rgb(LINIA))
}

fn polozenie(p: Prostokat) -> Div {
    let b = prostokat(p);
    div().absolute().left(b.origin.x).top(b.origin.y).w(b.size.width).h(b.size.height)
}

impl Render for Kiosk {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ekran = match self.ekran {
            Ekran::Start => self.start(cx),
            Ekran::Format => self.wybor_formatu(cx),
            Ekran::Zdjecia => self.lista_zdjec(window, cx),
        };
        div()
            .relative()
            .size_full()
            .bg(rgb(TLO))
            .text_color(rgb(TEKST))
            .text_size(px(24.0))
            .font_family("Segoe UI")
            .child(ekran)
            .children(self.okno.map(|o| self.okno_pytania(o, cx)))
    }
}

impl Kiosk {
    // ---- 1. start

    fn start(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(28.0))
            .child(div().text_size(px(64.0)).font_weight(FontWeight::BOLD).child("Odbitki ze zdjęć"))
            .child(
                div()
                    .text_size(px(32.0))
                    .text_color(rgb(SZARY))
                    .child("Podłącz pendrive, kartę pamięci albo dysk USB"),
            )
            .child(
                div().flex().flex_wrap().justify_center().gap(px(20.0)).mt(px(24.0)).max_w(px(1200.0)).children(
                    self.nosniki.iter().enumerate().map(|(i, nosnik)| {
                        let (tytul, opis) = opis_nosnika(nosnik);
                        let nosnik = nosnik.clone();
                        div()
                            .id(("nosnik", i))
                            .flex()
                            .flex_col()
                            .justify_center()
                            .w(px(360.0))
                            .h(px(140.0))
                            .px(px(28.0))
                            .rounded(px(16.0))
                            .bg(rgb(BIALY))
                            .border_2()
                            .border_color(rgb(NIEBIESKI))
                            .cursor_pointer()
                            .active(|s| s.bg(rgb(JASNONIEBIESKI)))
                            .child(div().text_size(px(28.0)).font_weight(FontWeight::SEMIBOLD).truncate().child(tytul))
                            .child(div().text_color(rgb(SZARY)).truncate().child(opis))
                            .on_click(cx.listener(move |k, _, window, cx| k.otworz(nosnik.clone(), window, cx)))
                    }),
                ),
            )
            .into_any_element()
    }

    // ---- 2. format i papier

    fn wybor_formatu(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut wiersze: Vec<(&str, Vec<&Produkt>)> = Vec::new();
        for p in &self.produkty {
            match wiersze.iter_mut().find(|(format, _)| *format == p.format) {
                Some((_, produkty)) => produkty.push(p),
                None => wiersze.push((&p.format, vec![p])),
            }
        }
        let pelno = self.formaty.len() == NAJWIECEJ_FORMATOW;
        let wybrane: Vec<_> = self.formaty.iter().map(|&k| self.produkt(k).nazwa()).collect();
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                belka()
                    .h(px(96.0))
                    .border_b_1()
                    .child(div().text_size(px(34.0)).font_weight(FontWeight::BOLD).child("Wybierz format i papier"))
                    .child(div().text_color(rgb(SZARY)).child("Możesz wybrać do trzech"))
                    .child(div().flex_1())
                    .child(div().text_color(rgb(SZARY)).child(self.stan_listy())),
            )
            .child(
                div().id("formaty").flex_1().min_h_0().overflow_y_scroll().px(px(24.0)).py(px(12.0)).children(
                    wiersze.into_iter().map(|(format, produkty)| {
                        let (dl, kr) = (produkty[0].dluzszy_mm, produkty[0].krotszy_mm);
                        div()
                            .flex()
                            .items_center()
                            .gap(px(16.0))
                            .py(px(9.0))
                            .child(
                                // Wszystkie rysunki w tej samej skali: 450 mm to 64 piksele.
                                div().w(px(72.0)).flex().justify_center().child(
                                    div()
                                        .w(px(dl / 450.0 * 64.0))
                                        .h(px(kr / 450.0 * 64.0))
                                        .bg(rgb(JASNONIEBIESKI))
                                        .border_2()
                                        .border_color(rgb(NIEBIESKI)),
                                ),
                            )
                            .child(
                                div()
                                    .w(px(120.0))
                                    .text_size(px(30.0))
                                    .font_weight(FontWeight::BOLD)
                                    .child(format.to_string()),
                            )
                            .children(produkty.into_iter().map(|p| {
                                let kanal = p.kanal;
                                let wybrany = self.formaty.contains(&kanal);
                                let ramka = if p.biala_ramka { ", biała ramka" } else { "" };
                                let napis = format!("{}{ramka}  {}", p.papier, p.cena);
                                // Stała szerokość: papiery układają się w równe kolumny.
                                wybierany(format!("p{kanal}"), napis, wybrany)
                                    .w(px(if p.biala_ramka { 350.0 } else { 210.0 }))
                                    .px(px(8.0))
                                    .when(pelno && !wybrany, |d| d.opacity(0.4))
                                    .on_click(cx.listener(move |k, _, _, cx| k.przelacz_format(kanal, cx)))
                            }))
                    }),
                ),
            )
            .child(
                belka()
                    .h(px(104.0))
                    .border_t_1()
                    .child(zwykly("wroc", "Zakończ").on_click(cx.listener(|k, _, _, cx| {
                        k.okno = Some(Okno::CzyZakonczyc);
                        cx.notify();
                    })))
                    .child(
                        div()
                            .flex_1()
                            .text_center()
                            .text_size(px(26.0))
                            .child(if wybrane.is_empty() { "Nic jeszcze nie wybrano".into() } else { wybrane.join("  +  ") }),
                    )
                    .child(
                        przycisk("dalej", "Dalej: zdjęcia", ZIELONY, BIALY)
                            .when(wybrane.is_empty(), |d| d.opacity(0.4))
                            .on_click(cx.listener(|k, _, _, cx| {
                                if !k.formaty.is_empty() {
                                    k.ekran = Ekran::Zdjecia;
                                    cx.notify();
                                }
                            })),
                    ),
            )
            .into_any_element()
    }

    fn stan_listy(&self) -> String {
        if self.blad_listy.is_some() {
            "Nie można odczytać nośnika".into()
        } else if self.lista_gotowa {
            zdjec(self.zdjecia.len())
        } else {
            format!("Szukam zdjęć: {}", self.zdjecia.len())
        }
    }

    // ---- 3. zdjęcia

    fn lista_zdjec(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let widoczne = self.klatka(window, cx);
        let skala = window.scale_factor();
        let kafelki: Vec<_> = widoczne.clone().map(|i| self.kafelek(i, skala)).collect();
        let suma = self.wybor.suma(&self.wybrane_produkty());
        let wskazane = widoczne.start;

        div()
            .size_full()
            .flex()
            .flex_col()
            .child(self.gorna_belka(cx))
            .children((self.formaty.len() > 1).then(|| self.przelacznik_formatow(cx)))
            .children(self.komunikat().map(|tekst| {
                div().flex_none().px(px(24.0)).py(px(10.0)).bg(rgb(OSTRZEZENIE)).text_size(px(22.0)).child(tekst)
            }))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_hidden()
                    .child(self.wejscie_listy(cx))
                    .children(kafelki)
                    .children(self.suwak(wskazane))
                    .when(self.kolejnosc.is_empty(), |d| {
                        d.child(
                            div()
                                .absolute()
                                .inset_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(32.0))
                                .text_color(rgb(SZARY))
                                .child(if self.lista_gotowa { "Nie ma tu zdjęć do pokazania" } else { "Szukam zdjęć…" }),
                        )
                    }),
            )
            .child(
                belka()
                    .h(px(104.0))
                    .border_t_1()
                    .child(zwykly("formaty-wroc", "Formaty").on_click(cx.listener(|k, _, _, cx| {
                        k.ekran = Ekran::Format;
                        cx.notify();
                    })))
                    .child(div().flex_1())
                    .child(div().text_color(rgb(SZARY)).child(format!("{}, {}", zdjec(suma.zdjecia), sztuk(suma.sztuki))))
                    .child(div().text_size(px(38.0)).font_weight(FontWeight::BOLD).child(suma.cena.to_string()))
                    .child(
                        przycisk("podsumowanie", "Dalej", ZIELONY, BIALY)
                            .px(px(56.0))
                            .when(suma.sztuki == 0, |d| d.opacity(0.4))
                            .on_click(cx.listener(move |k, _, _, cx| {
                                if suma.sztuki > 0 {
                                    k.okno = Some(Okno::Podsumowanie);
                                    cx.notify();
                                }
                            })),
                    ),
            )
            .into_any_element()
    }

    fn gorna_belka(&self, cx: &mut Context<Self>) -> Div {
        let teraz = self.wielkosc;
        let wielkosc = |id: &'static str, znak: &'static str, nowe: usize, cx: &mut Context<Self>| {
            zwykly(id, znak)
                .w(px(72.0))
                .px(px(0.0))
                .text_size(px(34.0))
                .when(!WIELKOSCI.contains(&nowe), |d| d.opacity(0.4))
                .on_click(cx.listener(move |k, _, _, cx| {
                    k.ustaw_wielkosc(nowe, None);
                    cx.notify();
                }))
        };
        let sort = |id: &'static str, tekst: &'static str, s: Sortowanie, cx: &mut Context<Self>| {
            wybierany(id, tekst, self.sortowanie == s)
                .on_click(cx.listener(move |k, _, _, cx| k.ustaw_sortowanie(s, cx)))
        };
        belka()
            .h(px(88.0))
            .border_b_1()
            .child(sort("najnowsze", "Od najnowszych", Sortowanie::Najnowsze, cx))
            .child(sort("foldery", "Foldery", Sortowanie::Foldery, cx))
            .child(div().flex_1().text_center().text_color(rgb(SZARY)).child(self.stan_listy()))
            .child(div().text_color(rgb(SZARY)).child("Wielkość zdjęć"))
            .child(wielkosc("mniejsze", "−", teraz + 1, cx))
            .child(wielkosc("wieksze", "+", teraz - 1, cx))
    }

    fn przelacznik_formatow(&self, cx: &mut Context<Self>) -> Div {
        belka()
            .h(px(84.0))
            .border_b_1()
            .child(div().text_color(rgb(SZARY)).child("Zaznaczam na:"))
            .children(self.formaty.iter().enumerate().map(|(i, &kanal)| {
                wybierany(format!("f{kanal}"), self.produkt(kanal).nazwa(), i == self.format).on_click(cx.listener(
                    move |k, _, _, cx| {
                        k.format = i;
                        cx.notify();
                    },
                ))
            }))
    }

    fn komunikat(&self) -> Option<String> {
        if self.odlaczony {
            return Some("Nośnik został odłączony. Podłącz go ponownie, wybór zostaje.".into());
        }
        if self.blad_listy.is_some() {
            return Some("Nie można odczytać nośnika. Wyjmij go i podłącz jeszcze raz.".into());
        }
        if self.brakuje() > 0 {
            return Some(format!("Na nośniku nie ma już części zdjęć z odłożonego zlecenia: {}", self.brakuje()));
        }
        let ile: usize = self.pominiete.nieobslugiwane.values().sum();
        (ile > 0).then(|| {
            let rodzaje: Vec<_> = self.pominiete.nieobslugiwane.keys().map(|r| r.to_uppercase()).collect();
            format!("Tych plików program jeszcze nie pokazuje: {ile} ({})", rodzaje.join(", "))
        })
    }

    /// Niewidoczna warstwa: zapamiętuje miejsce listy i zbiera ruchy myszy.
    fn wejscie_listy(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let pole = self.pole_listy.clone();
        let kiosk = cx.entity();
        canvas(
            {
                let kiosk = kiosk.clone();
                move |miejsce: Bounds<Pixels>, _, cx| {
                    if pole.replace(miejsce) != miejsce {
                        // Pierwsza klatka albo zmiana okna: układ trzeba policzyć jeszcze raz.
                        kiosk.update(cx, |_, cx| cx.defer(move |cx| cx.refresh_windows()));
                    }
                }
            },
            move |miejsce, _, window, _| {
                let k = kiosk.clone();
                window.on_mouse_event(move |e: &MouseDownEvent, faza, _, cx| {
                    if faza.bubble() && e.button == MouseButton::Left && miejsce.contains(&e.position) {
                        k.update(cx, |k, cx| k.mysz(Faza::Nacisk, e.position.x, e.position.y, cx));
                    }
                });
                let k = kiosk.clone();
                window.on_mouse_event(move |e: &MouseMoveEvent, faza, _, cx| {
                    if faza.bubble() && e.pressed_button == Some(MouseButton::Left) {
                        k.update(cx, |k, cx| k.mysz(Faza::Ruch, e.position.x, e.position.y, cx));
                    }
                });
                let k = kiosk.clone();
                window.on_mouse_event(move |e: &MouseUpEvent, faza, _, cx| {
                    if faza.bubble() && e.button == MouseButton::Left {
                        k.update(cx, |k, cx| k.mysz(Faza::Puszczenie, e.position.x, e.position.y, cx));
                    }
                });
                window.on_mouse_event(move |e: &ScrollEvent, faza, window, cx| {
                    if faza.bubble() && miejsce.contains(&e.position) {
                        let dy = e.delta.pixel_delta(window.line_height()).y;
                        kiosk.update(cx, |k, cx| k.okno.is_none().then(|| k.kolko(f32::from(dy) * 3.0, cx)));
                    }
                });
            },
        )
        .absolute()
        .inset_0()
    }

    fn kafelek(&self, i: usize, skala: f32) -> AnyElement {
        let id = self.kolejnosc[i];
        // Najpierw przewinięcie, potem zaokrąglenie: wszystkie krawędzie kafelka jadą razem.
        let na_ekranie = |p: Prostokat| Prostokat { y: p.y - self.przewiniecie, ..p }.zaokraglij(skala);
        let pole = na_ekranie(self.siatka.pole(i));
        let pasek = na_ekranie(self.siatka.pasek(i));
        let pozycja = self.wybor.pozycja(id, self.kanal());
        let aktywne = self.aktywne == Some(id) && pozycja.is_some();
        // Wszystko w środku kafelka liczymy od jego rogu.
        let w_polu = |p: Prostokat| Prostokat { x: p.x - pole.x, y: p.y - pole.y, ..p };

        let cale = Prostokat { x: 0.0, y: 0.0, ..pole };
        let mut miejsce = cale;
        let mut zdjecie = Vec::new();
        if let Some(wpis) = self.podglady.daj(id) {
            miejsce = w_polu(na_ekranie(obraz_w_polu(self.siatka.pole(i), wpis.proporcja())));
            // Bez podanej proporcji GPUI liczy wysokość z obrazu i zdjęcie nie wypełnia pola.
            let obraz = img(wpis.obraz.clone()).size_full().aspect_ratio(miejsce.szer / miejsce.wys);
            zdjecie.push(polozenie(miejsce).child(obraz.object_fit(ObjectFit::Fill)));
            if let Some((kadr, klienta)) = self.kadr(id) {
                let ramka = ramka_na_ekranie(miejsce, kadr).zaokraglij(skala);
                zdjecie.extend(rysuj_ramke(miejsce, ramka, klienta, aktywne));
            }
        } else {
            let puste = polozenie(cale).rounded(px(6.0)).bg(rgb(POLE));
            zdjecie.push(if self.podglady.uszkodzone(id) {
                puste.flex().items_center().text_center().text_size(px(20.0)).text_color(rgb(SZARY)).child(
                    div().w_full().px(px(8.0)).child("Nie można odczytać tego zdjęcia"),
                )
            } else {
                puste
            });
        }
        if pozycja.is_some() {
            // Obwódka na zewnątrz zdjęcia, żeby niczego na nim nie zasłaniała.
            let g = if aktywne { 6.0 } else { 4.0 };
            let m = miejsce;
            let wokol = Prostokat { x: m.x - g, y: m.y - g, szer: m.szer + 2.0 * g, wys: m.wys + 2.0 * g };
            zdjecie.push(polozenie(wokol).rounded(px(g)).border(px(g)).border_color(rgb(NIEBIESKI)));
        }

        polozenie(Prostokat { wys: pole.wys + pasek.wys, ..pole })
            .children(zdjecie)
            .child(
                polozenie(w_polu(pasek))
                    .pt(px(8.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .children(match pozycja {
                        Some(p) => vec![
                            znak("−").into_any_element(),
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .items_center()
                                .child(div().text_size(px(28.0)).font_weight(FontWeight::BOLD).child(p.sztuki.to_string()))
                                .children(self.inne_formaty(id, pasek.szer))
                                .into_any_element(),
                            znak("+").into_any_element(),
                        ],
                        None => vec![
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_center()
                                .truncate()
                                .text_size(px(18.0))
                                .text_color(rgb(SZARY))
                                .child(self.inne_formaty_tekst(id).unwrap_or_else(|| self.podpis(id)))
                                .into_any_element(),
                        ],
                    }),
            )
            .into_any_element()
    }

    /// Ile tego samego zdjęcia zamówiono w pozostałych formatach.
    fn inne_formaty_tekst(&self, id: ZdjecieId) -> Option<String> {
        let inne: Vec<_> = self
            .wybor
            .formaty_zdjecia(id)
            .filter(|(kanal, _)| *kanal != self.kanal() && self.formaty.contains(kanal))
            .map(|(kanal, p)| format!("{}: {}", self.produkt(kanal).nazwa(), p.sztuki))
            .collect();
        (!inne.is_empty()).then(|| inne.join(", "))
    }

    fn inne_formaty(&self, id: ZdjecieId, bok: f32) -> Option<Div> {
        let mut tekst = self.inne_formaty_tekst(id)?;
        if bok < 220.0 {
            // Między przyciskami nie ma miejsca na nazwę, zostaje liczba sztuk.
            let inne = self.wybor.formaty_zdjecia(id).filter(|(k, _)| *k != self.kanal() && self.formaty.contains(k));
            tekst = format!("+{}", inne.map(|(_, p)| p.sztuki).sum::<u32>());
        }
        Some(div().max_w_full().truncate().text_size(px(14.0)).text_color(rgb(SZARY)).child(tekst))
    }

    fn podpis(&self, id: ZdjecieId) -> String {
        let plik = &self.zdjecia[id as usize];
        match self.sortowanie {
            Sortowanie::Najnowsze => nosniki::dzien(plik.zmieniony)
                .map(|(rok, miesiac, dzien)| format!("{dzien}.{miesiac:02}.{rok}"))
                .unwrap_or_default(),
            Sortowanie::Foldery => {
                let folder = plik.sciezka.parent().and_then(|p| p.file_name());
                folder.map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
            }
        }
    }

    fn suwak(&self, wskazane: usize) -> Option<Div> {
        let y = self.uchwyt_suwaka()?;
        // W trakcie jazdy przez tysiące zdjęć widać, dokąd się dojechało.
        let podpis = self.gesty.przewija().then(|| self.podpis(self.kolejnosc[wskazane]));
        Some(
            div()
                .absolute()
                .right_0()
                .top_0()
                .bottom_0()
                .w(px(SUWAK))
                .child(div().absolute().right(px(22.0)).top_0().bottom_0().w(px(12.0)).bg(rgb(POLE)))
                .child(
                    div()
                        .absolute()
                        .right(px(6.0))
                        .top(px(y))
                        .w(px(44.0))
                        .h(px(UCHWYT_SUWAKA))
                        .rounded(px(12.0))
                        .bg(rgb(NIEBIESKI)),
                )
                .children(podpis.map(|p| {
                    div()
                        .absolute()
                        .right(px(SUWAK + 8.0))
                        .top(px(y + UCHWYT_SUWAKA / 2.0 - 30.0))
                        .h(px(60.0))
                        .px(px(24.0))
                        .flex()
                        .items_center()
                        .whitespace_nowrap()
                        .rounded(px(12.0))
                        .bg(rgb(TEKST))
                        .text_color(rgb(BIALY))
                        .text_size(px(26.0))
                        .child(p)
                })),
        )
    }

    // ---- pytania

    fn okno_pytania(&self, okno: Okno, cx: &mut Context<Self>) -> AnyElement {
        let produkty = self.wybrane_produkty();
        let (tytul, tresc, zostan, dalej) = match okno {
            Okno::CzyZakonczyc => (
                "Zakończyć i wrócić na początek?",
                vec!["Wybrane zdjęcia i kadry zostaną skasowane.".to_string()],
                "Zostaję",
                "Zakończ",
            ),
            Okno::NoweZlecenie | Okno::NieOdlozono => {
                let suma = self.wybor.suma(&produkty);
                let obecne = format!("{}, {}", zdjec(suma.zdjecia), sztuk(suma.sztuki));
                let nazwa = self.czeka.as_ref().map(|n| opis_nosnika(n).0).unwrap_or_default();
                if okno == Okno::NieOdlozono {
                    (
                        "Nie udało się odłożyć zlecenia",
                        vec![format!("Nowe zlecenie skasuje obecne: {obecne}.")],
                        "Zostaję przy obecnym",
                        "Skasuj i zacznij nowe",
                    )
                } else {
                    let mut wiersze = vec![format!("Podłączono: {nazwa}")];
                    if suma.sztuki > 0 {
                        wiersze.push(format!("Obecne zlecenie ({obecne}) poczeka 24 godziny."));
                        wiersze.push("Wróci po podłączeniu tego samego nośnika.".into());
                    }
                    ("Zacząć nowe zlecenie?", wiersze, "Zostaję przy obecnym", "Nowe zlecenie")
                }
            }
            Okno::Przywrocic => {
                let mut wiersze = Vec::new();
                if let Some((zlecenie, minelo)) = &self.odlozone {
                    let zdjecia: HashSet<_> = zlecenie.pozycje.iter().map(|p| &p.plik).collect();
                    let sztuki = zlecenie.pozycje.iter().map(|p| p.pozycja.sztuki).sum();
                    wiersze.push(format!("Z tego nośnika wybrano wcześniej {}, {}.", zdjec(zdjecia.len()), sztuk(sztuki)));
                    let minuty = minelo.as_secs() / 60;
                    wiersze.push(match minuty {
                        0 => "Odłożono przed chwilą.".into(),
                        1..60 => format!("Odłożono {minuty} min temu."),
                        _ => format!("Odłożono {} godz. temu.", minuty / 60),
                    });
                }
                ("Wrócić do odłożonego zlecenia?", wiersze, "Zacznij od nowa", "Wróć do zlecenia")
            }
            Okno::Podsumowanie => {
                let suma = self.wybor.suma(&produkty);
                let mut wiersze: Vec<_> = produkty
                    .iter()
                    .map(|p| (p, self.wybor.suma(std::slice::from_ref(p))))
                    .filter(|(_, s)| s.sztuki > 0)
                    .map(|(p, s)| format!("{}: {}, {}", p.nazwa(), sztuk(s.sztuki), s.cena))
                    .collect();
                wiersze.push(format!("Razem: {}, {}", sztuk(suma.sztuki), suma.cena));
                wiersze.push("To wersja próbna. Wysyłanie do maszyny powstanie w etapie 3.".into());
                ("Podsumowanie", wiersze, "Wróć do zdjęć", "Zakończ próbę")
            }
        };
        div()
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x0A101ABF))
            .child(
                div()
                    .w(px(820.0))
                    .p(px(40.0))
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .rounded(px(20.0))
                    .bg(rgb(BIALY))
                    .child(div().text_size(px(38.0)).font_weight(FontWeight::BOLD).child(tytul))
                    .children(tresc.into_iter().map(|t| div().text_size(px(26.0)).child(t)))
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .mt(px(24.0))
                            .child(zwykly("okno-zostan", zostan).on_click(cx.listener(|k, _, _, cx| k.okno_zostan(cx))))
                            .child(
                                przycisk("okno-dalej", dalej, NIEBIESKI, BIALY)
                                    .on_click(cx.listener(|k, _, window, cx| k.okno_dalej(window, cx))),
                            ),
                    ),
            )
            .into_any_element()
    }
}

fn znak(z: &'static str) -> Div {
    div()
        .flex_none()
        .size(px(52.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(10.0))
        .bg(rgb(BIALY))
        .border_1()
        .border_color(rgb(LINIA))
        .text_size(px(32.0))
        .font_weight(FontWeight::SEMIBOLD)
        .child(z)
}

/// Przyciemnia to, co odpadnie. Linia przerywana: ramka tylko proponowana, bo klient jej
/// nie ruszył i wyślemy całe zdjęcie. Linia ciągła: kadr ustawiony przez klienta.
fn rysuj_ramke(obraz: Prostokat, r: Prostokat, klienta: bool, aktywne: bool) -> Vec<Div> {
    let cien: Rgba = rgba(if klienta { CIEN_KADRU } else { CIEN_PROPOZYCJI });
    let (prawo, dol) = (r.x + r.szer, r.y + r.wys);
    let mut wynik: Vec<_> = [
        Prostokat { wys: r.y - obraz.y, ..obraz },
        Prostokat { y: dol, wys: obraz.y + obraz.wys - dol, ..obraz },
        Prostokat { x: obraz.x, y: r.y, szer: r.x - obraz.x, wys: r.wys },
        Prostokat { x: prawo, y: r.y, szer: obraz.x + obraz.szer - prawo, wys: r.wys },
    ]
    .into_iter()
    .filter(|p| p.szer > 0.5 && p.wys > 0.5)
    .map(|p| polozenie(p).bg(cien))
    .collect();
    // Biała linia z ciemną obwódką po obu stronach: widać ją i na śniegu, i na nocnym niebie.
    let (linia, obwodka) = if aktywne { (4.0, 2.0) } else { (3.0, 1.0) };
    wynik.push(polozenie(r).border(px(linia + 2.0 * obwodka)).border_color(rgba(OBWODKA)));
    let srodek = Prostokat {
        x: r.x + obwodka,
        y: r.y + obwodka,
        szer: r.szer - 2.0 * obwodka,
        wys: r.wys - 2.0 * obwodka,
    };
    let biala = polozenie(srodek).border(px(linia)).border_color(rgb(BIALY));
    wynik.push(if klienta { biala } else { biala.border_dashed() });
    if aktywne {
        let bok = bok_rogu(r);
        for (x, y) in [(r.x, r.y), (prawo - bok, r.y), (r.x, dol - bok), (prawo - bok, dol - bok)] {
            let rog = polozenie(Prostokat { x, y, szer: bok, wys: bok });
            wynik.push(rog.rounded(px(8.0)).bg(rgba(0xFFFFFFB8)).border(px(4.0)).border_color(rgba(0x1556C5F2)));
        }
    }
    wynik
}

fn opis_nosnika(n: &Nosnik) -> (String, String) {
    let rodzaj = match n.rodzaj {
        Rodzaj::Wymienny => "Pendrive lub karta",
        Rodzaj::DyskUsb => "Dysk USB",
        Rodzaj::Plyta => "Płyta",
        Rodzaj::Folder => "Folder do prób",
    };
    let tytul = if n.nazwa.is_empty() { rodzaj.to_string() } else { n.nazwa.clone() };
    let mut opis = rodzaj.to_string();
    if n.pojemnosc > 0 {
        opis += &format!(", {:.0} GB", (n.pojemnosc as f64 / 1e9).max(1.0));
    }
    (tytul, opis)
}
