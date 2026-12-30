//! Ekrany złożone z części z `czesci`. Tu nie ma żadnych decyzji: stan zmienia `aplikacja`.

use crate::{
    aplikacja::{BRZEG_SUWAKA, Ekran, Kiosk, Okno, SUWAK, Sortowanie, UCHWYT_SUWAKA},
    czesci::*,
    dotyk::Faza,
    ikony::{self, ikona},
    motyw::*,
};
use gpui::{
    Animation, AnimationExt, AnyElement, BoxShadow, Bounds, Context, Div, FontWeight, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Render, ScrollEvent, SharedString, Stateful, Window, canvas, div,
    ease_out_quint, img, point, prelude::*, px, rgb, rgba,
};
use nosniki::{Nosnik, Rodzaj};
use rdzen::{
    produkty::Produkt,
    siatka::WIELKOSCI,
    wybor::{NAJWIECEJ_FORMATOW, Suma, ZdjecieId, odmien},
};
use std::{collections::HashSet, time::Duration};

const MIESIACE: [&str; 12] = [
    "stycznia", "lutego", "marca", "kwietnia", "maja", "czerwca", "lipca", "sierpnia", "września", "października",
    "listopada", "grudnia",
];

fn zdjec(ile: usize) -> String {
    odmien(ile as u64, "zdjęcie", "zdjęcia", "zdjęć")
}

fn sztuk(ile: u32) -> String {
    odmien(ile.into(), "sztuka", "sztuki", "sztuk")
}

/// Miękki cień kart. Nie używać na przewijanej liście zdjęć.
fn cien() -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: rgba(0x0A1A3314).into(),
        offset: point(px(0.0), px(6.0)),
        blur_radius: px(18.0),
        spread_radius: px(0.0),
        inset: false,
    }]
}

impl Render for Kiosk {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(pomiar) = &mut self.pomiar {
            pomiar.poczatek_rysowania();
        }
        cx.global::<Dotykane>().zapomnij_miejsca();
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
            .text_size(px(TRESC))
            .font_family(CZCIONKA)
            .child(ekran)
            .children(self.okno.map(|o| self.okno_pytania(o, cx)))
            .children(self.pomiar.is_some().then(|| {
                // Rysowane na końcu, więc mierzy całą klatkę.
                let kiosk = cx.entity();
                canvas(
                    |_, _, _| {},
                    move |_, _, _, cx| {
                        kiosk.update(cx, |k, _| k.pomiar.as_mut().map(|p| p.koniec_rysowania()));
                    },
                )
                .absolute()
            }))
    }
}

impl Kiosk {
    // ---- 1. start

    fn start(&self, cx: &mut Context<Self>) -> AnyElement {
        let sa_nosniki = !self.nosniki.is_empty();
        let opis = if sa_nosniki {
            "Dotknij nośnika ze zdjęciami do wydruku."
        } else {
            "Podłącz pendrive, kartę pamięci albo dysk USB. Zdjęcia otworzą się same."
        };
        let lewa = div()
            .w(px(880.0))
            .flex()
            .flex_col()
            .gap(px(24.0))
            .child(
                div()
                    .text_size(px(POWITANIE))
                    .line_height(px(104.0))
                    .font_weight(FontWeight::BOLD)
                    .child("Odbitki ze zdjęć"),
            )
            .child(
                div()
                    .max_w(px(760.0))
                    .text_size(px(36.0))
                    .line_height(px(50.0))
                    .text_color(rgb(TEKST_DRUGI))
                    .child(opis),
            )
            .child(if sa_nosniki { self.lista_nosnikow(cx) } else { obslugiwane_nosniki() });
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(64.0))
            .px(px(64.0))
            .child(lewa)
            .child(img(ikony::ODBITKI.clone()).flex_none().w(px(840.0)).h(px(800.0)))
            .into_any_element()
    }

    fn lista_nosnikow(&self, cx: &mut Context<Self>) -> AnyElement {
        let jeden = self.nosniki.len() == 1;
        div()
            .id("nosniki")
            .mt(px(24.0))
            .max_h(px(560.0))
            .overflow_y_scroll()
            .child(div().flex().flex_wrap().gap(px(20.0)).children(self.nosniki.iter().enumerate().map(|(i, nosnik)| {
                let (tytul, opis) = opis_nosnika(nosnik);
                let id: SharedString = format!("nosnik{i}").into();
                let tlo = if wcisniety(&id, cx) { WCISNIETY } else { POWIERZCHNIA };
                let nosnik = nosnik.clone();
                div()
                    .id(id.clone())
                    .relative()
                    .flex()
                    .items_center()
                    .gap(px(20.0))
                    .w(px(if jeden { 760.0 } else { 430.0 }))
                    .h(px(136.0))
                    .px(px(24.0))
                    .rounded(px(PROMIEN_KARTY))
                    .border(px(3.0))
                    .border_color(rgb(NIEBIESKI))
                    .bg(rgb(tlo))
                    .active(|s| s.bg(rgb(WCISNIETY)))
                    .child(kolo(ikona_nosnika(nosnik.rodzaj), 84.0, NIEBIESKI_JASNY, NIEBIESKI))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_size(px(DUZE)).font_weight(FontWeight::SEMIBOLD).truncate().child(tytul))
                            .child(div().text_color(rgb(TEKST_DRUGI)).truncate().child(opis)),
                    )
                    .child(ikona(ikony::PRAWO, 40.0, NIEBIESKI))
                    .child(miejsce(id, true))
                    .on_click(cx.listener(move |k, _, window, cx| k.otworz(nosnik.clone(), window, cx)))
            })))
            .into_any_element()
    }

    // ---- 2. format i papier

    fn wybor_formatu(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut formaty: Vec<(&str, Vec<&Produkt>)> = Vec::new();
        for p in &self.produkty {
            match formaty.iter_mut().find(|(format, _)| *format == p.format) {
                Some((_, produkty)) => produkty.push(p),
                None => formaty.push((&p.format, vec![p])),
            }
        }
        let ile = self.formaty.len();
        let wybrane: Vec<_> = self.formaty.iter().map(|&k| self.produkt(k).nazwa()).collect();
        let (znak, wskazowka) = if ile == 0 {
            (ikony::PALEC, "Dotknij papieru, na którym chcesz mieć zdjęcia".to_string())
        } else if ile == NAJWIECEJ_FORMATOW {
            (ikony::PTASZEK, format!("{}. To już trzy. Żeby zmienić, odznacz jeden", wybrane.join("  +  ")))
        } else {
            (ikony::PTASZEK, wybrane.join("  +  "))
        };
        let karty: Vec<_> = formaty.iter().map(|(format, produkty)| self.karta_formatu(format, produkty, cx)).collect();
        let mut karty = karty.into_iter();
        let mut wiersze = Vec::new();
        while let Some(lewa) = karty.next() {
            let prawa = karty.next().unwrap_or_else(|| div().flex_1());
            wiersze.push(div().flex().flex_1().gap(px(20.0)).child(lewa).child(prawa));
        }
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(belka_ze_srodkiem(
                div().child(tytul_ekranu("Wybierz format i papier", "Krok 1 z 3. Możesz wybrać do trzech")),
                div().child(self.stan_listy()),
            ))
            .child(
                div().id("formaty").flex_1().min_h_0().overflow_y_scroll().child(
                    div().flex().flex_col().min_h_full().gap(px(20.0)).px(px(MARGINES)).py(px(24.0)).children(wiersze),
                ),
            )
            .child(
                dolna_belka()
                    .child(Przycisk::nowy("wroc", "Zakończ", Wyglad::Zwykly).ikona_przed(ikony::KRZYZYK).klik(
                        cx.listener(|k, _, _, cx| {
                            k.okno = Some(Okno::CzyZakonczyc);
                            cx.notify();
                        }),
                    ))
                    .child(podpowiedz(znak, wskazowka, self.uwaga))
                    .child(
                        Przycisk::nowy("dalej", "Dalej: zdjęcia", Wyglad::Dalej)
                            .ikona_po(ikony::PRAWO)
                            .wylaczony(ile == 0)
                            .klik(cx.listener(|k, _, _, cx| {
                                if k.formaty.is_empty() {
                                    k.zwroc_uwage(cx);
                                } else {
                                    k.ekran = Ekran::Zdjecia;
                                    k.uwaga = false;
                                    cx.notify();
                                }
                            })),
                    ),
            )
            .into_any_element()
    }

    fn karta_formatu(&self, format: &str, produkty: &[&Produkt], cx: &mut Context<Self>) -> Div {
        let wybrany = produkty.iter().any(|p| self.formaty.contains(&p.kanal));
        // Wszystkie rysunki w tej samej skali, żeby dało się je porównać: 450 mm to 150 pikseli.
        let bok = |mm: f32| px((mm / 3.0).min(150.0));
        let rysunek = div()
            .flex_none()
            .w(px(150.0))
            .flex()
            .justify_center()
            .child(
                div()
                    .w(bok(produkty[0].dluzszy_mm))
                    .h(bok(produkty[0].krotszy_mm))
                    .rounded(px(3.0))
                    .border_2()
                    .border_color(rgb(NIEBIESKI))
                    .bg(rgb(if wybrany { NIEBIESKI } else { NIEBIESKI_JASNY })),
            );
        let w_cm = format.split('x').all(|bok| bok.parse::<f32>().is_ok());
        let papiery = produkty.chunks(2).map(|para| {
            // Odstępy jak w `papier`, inaczej pojedynczy przycisk wychodzi szerszy niż w parze.
            let puste = (para.len() < 2).then(|| div().flex_1().min_w_0().px(px(16.0)));
            div()
                .flex()
                .gap(px(12.0))
                .children(para.iter().map(|p| self.papier(p, cx)))
                .children(puste)
        });
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(20.0))
            .p(px(20.0))
            .rounded(px(PROMIEN_KARTY))
            .bg(rgb(POWIERZCHNIA))
            .border_1()
            .border_color(rgb(LINIA))
            .shadow(cien())
            .child(rysunek)
            .child(
                div()
                    .flex_none()
                    .w(px(120.0))
                    .child(
                        div().text_size(px(38.0)).line_height(px(44.0)).font_weight(FontWeight::BOLD).child(format.to_string()),
                    )
                    .children(w_cm.then(|| div().text_size(px(DROBNE)).text_color(rgb(TEKST_DRUGI)).child("cm"))),
            )
            .child(div().flex_1().min_w_0().flex().flex_col().gap(px(12.0)).children(papiery))
    }

    fn papier(&self, p: &Produkt, cx: &mut Context<Self>) -> Stateful<Div> {
        let kanal = p.kanal;
        let wybrany = self.formaty.contains(&kanal);
        let nieczynny = !wybrany && self.formaty.len() == NAJWIECEJ_FORMATOW;
        let id: SharedString = format!("p{kanal}").into();
        let pod_palcem = wcisniety(&id, cx);
        let (tlo, kolor, drugi, obrys) = match (wybrany, nieczynny) {
            (true, _) => (NIEBIESKI, POWIERZCHNIA, POWIERZCHNIA, NIEBIESKI),
            (_, true) => (TLO, WYLACZONY_TEKST, WYLACZONY_TEKST, LINIA),
            _ => (POWIERZCHNIA, TEKST, TEKST_DRUGI, OBRYS),
        };
        let po_nacisnieciu = if wybrany { NIEBIESKI_WCISNIETY } else { WCISNIETY };
        let papier = match p.papier.char_indices().nth(1) {
            Some((i, _)) => p.papier[..i].to_uppercase() + &p.papier[i..],
            None => p.papier.to_uppercase(),
        };
        // Puste kółko zaprasza do zaznaczenia, a ptaszek mówi „wybrane” także bez kolorów.
        let kolko = div()
            .flex_none()
            .size(px(34.0))
            .rounded_full()
            .border_2()
            .border_color(rgb(if wybrany { POWIERZCHNIA } else { obrys }))
            .bg(rgb(POWIERZCHNIA))
            .flex()
            .items_center()
            .justify_center()
            .children(wybrany.then(|| ikona(ikony::PTASZEK, 24.0, NIEBIESKI)));
        div()
            .id(id.clone())
            .relative()
            .flex_1()
            .min_w_0()
            .h(px(80.0))
            .px(px(14.0))
            .flex()
            .items_center()
            .gap(px(12.0))
            .rounded(px(PROMIEN))
            .border_2()
            .border_color(rgb(obrys))
            .bg(rgb(if pod_palcem { po_nacisnieciu } else { tlo }))
            .active(move |s| s.bg(rgb(po_nacisnieciu)))
            .text_color(rgb(kolor))
            .whitespace_nowrap()
            .child(kolko)
            .child(
                div()
                    .min_w_0()
                    .line_height(px(31.0))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .truncate()
                            .child(if p.biala_ramka { format!("{papier}, biała ramka") } else { papier }),
                    )
                    .child(div().text_color(rgb(drugi)).child(p.cena.to_string())),
            )
            .child(miejsce(id, true))
            .on_click(cx.listener(move |k, _, _, cx| {
                if nieczynny {
                    k.zwroc_uwage(cx);
                } else {
                    k.przelacz_format(kanal, cx);
                }
            }))
    }

    fn stan_listy(&self) -> Div {
        let (znak, kolor, tekst) = if self.blad_listy.is_some() {
            (ikony::UWAGA, CZERWONY, "Nie można odczytać nośnika".into())
        } else if self.lista_gotowa {
            (ikony::ZDJECIA, NIEBIESKI, zdjec(self.zdjecia.len()))
        } else {
            (ikony::ZDJECIA, NIEBIESKI, format!("Szukam zdjęć: {}", self.zdjecia.len()))
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(12.0))
            .text_color(rgb(TEKST_DRUGI))
            .child(ikona(znak, 32.0, kolor))
            .child(tekst)
    }

    // ---- 3. zdjęcia

    fn lista_zdjec(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let widoczne = self.klatka(window, cx);
        let suma = self.wybor.suma(&self.wybrane_produkty());
        let pusto = self.kolejnosc.is_empty();
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(self.belka_zdjec(cx))
            .children((self.formaty.len() > 1).then(|| self.przelacznik_formatow(cx)))
            .children(self.komunikat().map(ostrzezenie))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_hidden()
                    .child(self.wejscie_listy(cx))
                    .child(self.kafelki(widoczne.clone()))
                    .children(self.suwak(widoczne.start))
                    .children(pusto.then(|| self.pusta_lista())),
            )
            .child(self.podsumowanie_na_dole(suma, cx))
            .into_any_element()
    }

    fn belka_zdjec(&self, cx: &mut Context<Self>) -> Div {
        let teraz = self.wielkosc;
        let wielkosc = |id: &'static str, znak: &'static str, nowe: usize, cx: &mut Context<Self>| {
            Przycisk::nowy(id, "", Wyglad::Zwykly)
                .ikona_przed(znak)
                .wysokosc(68.0)
                .szerokosc(84.0)
                .wylaczony(!WIELKOSCI.contains(&nowe))
                .klik(cx.listener(move |k, _, _, cx| {
                    k.ustaw_wielkosc(nowe, None);
                    cx.notify();
                }))
        };
        let sort = |id: &'static str, znak, tekst: &'static str, s: Sortowanie, cx: &mut Context<Self>| {
            zakladka(id, Some(znak), tekst, self.sortowanie == s, cx)
                .on_click(cx.listener(move |k, _, _, cx| k.ustaw_sortowanie(s, cx)))
        };
        let ile = if self.lista_gotowa { zdjec(self.zdjecia.len()) } else { format!("szukam: {}", self.zdjecia.len()) };
        belka_ze_srodkiem(
            div().child(tytul_ekranu("Zaznacz zdjęcia", format!("Krok 2 z 3, {ile}"))).child(
                grupa()
                    .child(sort("najnowsze", ikony::KALENDARZ, "Najnowsze", Sortowanie::Najnowsze, cx))
                    .child(sort("foldery", ikony::FOLDER, "Foldery", Sortowanie::Foldery, cx)),
            ),
            div()
                .child(div().text_color(rgb(TEKST_DRUGI)).child("Wielkość zdjęć"))
                .child(wielkosc("mniejsze", ikony::LUPA_MINUS, teraz + 1, cx))
                .child(wielkosc("wieksze", ikony::LUPA_PLUS, teraz - 1, cx)),
        )
    }

    /// Który z wybranych formatów dostaje następne zaznaczone zdjęcie.
    fn przelacznik_formatow(&self, cx: &mut Context<Self>) -> Div {
        gorna_belka().child(div().flex_none().text_color(rgb(TEKST_DRUGI)).child("Zaznaczam na:")).child(
            grupa().children(self.formaty.iter().enumerate().map(|(i, &kanal)| {
                let produkt = self.produkt(kanal);
                let wybrany = i == self.format;
                let sztuki = self.wybor.suma(std::slice::from_ref(produkt)).sztuki;
                zakladka(format!("f{kanal}"), wybrany.then_some(ikony::PTASZEK), produkt.nazwa(), wybrany, cx)
                    .children((sztuki > 0).then(|| {
                        div()
                            .min_w(px(40.0))
                            .px(px(10.0))
                            .rounded_full()
                            .text_center()
                            .bg(rgb(if wybrany { POWIERZCHNIA } else { NIEBIESKI_JASNY }))
                            .text_color(rgb(NIEBIESKI))
                            .child(sztuki.to_string())
                    }))
                    .on_click(cx.listener(move |k, _, _, cx| {
                        k.format = i;
                        cx.notify();
                    }))
            })),
        )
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

    fn pusta_lista(&self) -> Div {
        let tekst = if self.lista_gotowa { "Nie ma tu zdjęć do pokazania" } else { "Szukam zdjęć…" };
        div()
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(24.0))
            .child(kolo(ikony::ZDJECIA, 120.0, NIEBIESKI_JASNY, NIEBIESKI))
            .child(div().text_size(px(NAGLOWEK)).text_color(rgb(TEKST_DRUGI)).child(tekst))
    }

    fn podsumowanie_na_dole(&self, suma: Suma, cx: &mut Context<Self>) -> Div {
        let pusto = suma.sztuki == 0;
        let ramka = self.aktywne.is_some_and(|id| self.kadr(id).is_some());
        let (znak, wskazowka) = if self.kolejnosc.is_empty() {
            (ikony::INFORMACJA, "Zdjęcia pojawią się tutaj")
        } else if pusto {
            (ikony::PALEC, "Dotknij zdjęcia, które chcesz wydrukować")
        } else if ramka {
            (ikony::RUCH, "Przesuń ramkę palcem, żeby zmienić kadr")
        } else {
            (ikony::PALEC, "Dotknij następnego zdjęcia albo naciśnij Dalej")
        };
        dolna_belka()
            .child(Przycisk::nowy("formaty-wroc", "Formaty", Wyglad::Zwykly).ikona_przed(ikony::LEWO).klik(
                cx.listener(|k, _, _, cx| {
                    k.ekran = Ekran::Format;
                    k.uwaga = false;
                    cx.notify();
                }),
            ))
            .child(podpowiedz(znak, wskazowka, self.uwaga))
            .children((!pusto).then(|| {
                div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .items_end()
                    .child(
                        div()
                            .text_size(px(TYTUL))
                            .line_height(px(48.0))
                            .font_weight(FontWeight::BOLD)
                            .child(suma.cena.to_string()),
                    )
                    .child(
                        div()
                            .text_size(px(DROBNE))
                            .line_height(px(28.0))
                            .text_color(rgb(TEKST_DRUGI))
                            .child(format!("{}, {}", zdjec(suma.zdjecia), sztuk(suma.sztuki))),
                    )
            }))
            .child(
                Przycisk::nowy("podsumowanie", "Dalej", Wyglad::Dalej)
                    .ikona_po(ikony::PRAWO)
                    .szerokosc(240.0)
                    .wylaczony(pusto)
                    .klik(cx.listener(move |k, _, _, cx| {
                        if pusto {
                            k.zwroc_uwage(cx);
                        } else {
                            k.okno = Some(Okno::Podsumowanie);
                            cx.notify();
                        }
                    })),
            )
    }

    /// Niewidoczna warstwa: zapamiętuje miejsce listy i zbiera ruchy myszy.
    fn wejscie_listy(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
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

    /// Data albo folder zdjęcia. `dlugi`: jest miejsce na miesiąc słowem.
    pub fn podpis(&self, id: ZdjecieId, dlugi: bool) -> String {
        let plik = &self.zdjecia[id as usize];
        match self.sortowanie {
            Sortowanie::Najnowsze => match nosniki::dzien(plik.zmieniony) {
                Some((rok, miesiac, dzien)) if dlugi && (1..=12).contains(&miesiac) => {
                    format!("{dzien} {} {rok}", MIESIACE[miesiac as usize - 1])
                }
                Some((rok, miesiac, dzien)) => format!("{dzien}.{miesiac:02}.{rok}"),
                None => String::new(),
            },
            Sortowanie::Foldery => {
                let folder = plik.sciezka.parent().and_then(|p| p.file_name());
                folder.map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
            }
        }
    }

    fn suwak(&self, wskazane: usize) -> Option<Div> {
        let y = self.uchwyt_suwaka()?;
        let przewija = self.gesty.przewija();
        // W trakcie jazdy przez tysiące zdjęć widać, dokąd się dojechało.
        let podpis = przewija.then(|| self.podpis(self.kolejnosc[wskazane], true));
        Some(
            div()
                .absolute()
                .right_0()
                .top_0()
                .bottom_0()
                .w(px(SUWAK))
                .child(
                    div()
                        .absolute()
                        .right(px(27.0))
                        .top(px(BRZEG_SUWAKA))
                        .bottom(px(BRZEG_SUWAKA))
                        .w(px(10.0))
                        .rounded_full()
                        .bg(rgb(LINIA)),
                )
                .child(
                    div()
                        .absolute()
                        .right(px(8.0))
                        .top(px(y))
                        .w(px(48.0))
                        .h(px(UCHWYT_SUWAKA))
                        .rounded_full()
                        .bg(rgb(if przewija { NIEBIESKI_WCISNIETY } else { NIEBIESKI }))
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_between()
                        .py(px(14.0))
                        .child(ikona(ikony::GORA, 28.0, POWIERZCHNIA))
                        .child(ikona(ikony::DOL, 28.0, POWIERZCHNIA)),
                )
                .children(podpis.filter(|p| !p.is_empty()).map(|p| {
                    div()
                        .absolute()
                        .right(px(SUWAK + 8.0))
                        .top(px(y + UCHWYT_SUWAKA / 2.0 - 34.0))
                        .h(px(68.0))
                        .px(px(28.0))
                        .flex()
                        .items_center()
                        .whitespace_nowrap()
                        .rounded_full()
                        .bg(rgb(TEKST))
                        .text_color(rgb(POWIERZCHNIA))
                        .text_size(px(DUZE))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(p)
                })),
        )
    }

    // ---- pytania

    fn okno_pytania(&self, okno: Okno, cx: &mut Context<Self>) -> AnyElement {
        let p = self.pytanie(okno);
        let (tlo_znaku, kolor_znaku) = match p.dalej.1 {
            Wyglad::Grozny => (CZERWONY_JASNY, CZERWONY),
            Wyglad::Dalej => (ZIELONY_JASNY, ZIELONY),
            _ => (NIEBIESKI_JASNY, NIEBIESKI),
        };
        let karta = div()
            .w(px(920.0))
            .p(px(48.0))
            .flex()
            .flex_col()
            .gap(px(28.0))
            .rounded(px(32.0))
            .bg(rgb(POWIERZCHNIA))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(24.0))
                    .child(kolo(p.znak, 80.0, tlo_znaku, kolor_znaku))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(TYTUL))
                                    .line_height(px(52.0))
                                    .font_weight(FontWeight::BOLD)
                                    .child(p.tytul),
                            )
                            .children((okno == Okno::Podsumowanie).then(|| {
                                div().text_color(rgb(TEKST_DRUGI)).child("Krok 3 z 3. Sprawdź, czy wszystko się zgadza")
                            })),
                    ),
            )
            .children((!p.tresc.is_empty()).then(|| {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .text_size(px(DUZE))
                    .line_height(px(40.0))
                    .children(p.tresc.into_iter().map(|t| div().child(t)))
            }))
            .children((okno == Okno::Podsumowanie).then(|| self.rachunek()))
            .child(
                div()
                    .flex()
                    .gap(px(20.0))
                    .mt(px(12.0))
                    .child(
                        Przycisk::nowy(format!("zostan{}", okno as usize), p.zostan, Wyglad::Zwykly)
                            .wysokosc(88.0)
                            .rozciagniety()
                            .klik(cx.listener(|k, _, _, cx| k.okno_zostan(cx))),
                    )
                    .child(
                        Przycisk::nowy(format!("dalej{}", okno as usize), p.dalej.0, p.dalej.1)
                            .wysokosc(88.0)
                            .rozciagniety()
                            .klik(cx.listener(|k, _, window, cx| k.okno_dalej(window, cx))),
                    ),
            );
        // Krótkie pojawienie się: widać, że to nowe okno nad ekranem, a nie inny ekran.
        let wejscie = Animation::new(Duration::from_millis(180)).with_easing(ease_out_quint());
        div()
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(ZASLONA))
            .child(
                // Przyciski spod pytania nie mogą reagować na palec.
                canvas(|_, _, cx| cx.global::<Dotykane>().zapomnij_miejsca(), |_, _, _, _| {}).absolute().inset_0(),
            )
            .child(karta.with_animation(("okno", okno as usize), wejscie, |karta, t| {
                karta.opacity(t).mt(px((1.0 - t) * 48.0))
            }))
            .into_any_element()
    }

    fn pytanie(&self, okno: Okno) -> Pytanie {
        let suma = self.wybor.suma(&self.wybrane_produkty());
        let obecne = format!("{}, {}", zdjec(suma.zdjecia), sztuk(suma.sztuki));
        match okno {
            Okno::CzyZakonczyc => Pytanie {
                znak: ikony::WYJSCIE,
                tytul: "Zakończyć i wrócić na początek?",
                tresc: if suma.sztuki > 0 {
                    vec![format!("Twój wybór ({obecne}) zostanie skasowany.")]
                } else {
                    Vec::new()
                },
                zostan: "Zostaję",
                dalej: ("Zakończ", Wyglad::Grozny),
            },
            Okno::NieOdlozono => Pytanie {
                znak: ikony::UWAGA,
                tytul: "Nie udało się odłożyć zlecenia",
                tresc: vec![format!("Nowe zlecenie skasuje obecne: {obecne}.")],
                zostan: "Zostaję przy obecnym",
                dalej: ("Skasuj i zacznij nowe", Wyglad::Grozny),
            },
            Okno::NoweZlecenie => {
                let nazwa = self.czeka.as_ref().map(|n| opis_nosnika(n).0).unwrap_or_default();
                let mut tresc = vec![format!("Podłączono: {nazwa}")];
                if suma.sztuki > 0 {
                    tresc.push(format!("Obecne zlecenie ({obecne}) poczeka 24 godziny."));
                    tresc.push("Wróci po podłączeniu tego samego nośnika.".into());
                }
                Pytanie {
                    znak: ikony::PENDRIVE,
                    tytul: "Zacząć nowe zlecenie?",
                    tresc,
                    zostan: "Zostaję przy obecnym",
                    dalej: ("Nowe zlecenie", Wyglad::Glowny),
                }
            }
            Okno::Przywrocic => {
                let mut tresc = Vec::new();
                if let Some((zlecenie, minelo)) = &self.odlozone {
                    let zdjecia: HashSet<_> = zlecenie.pozycje.iter().map(|p| &p.plik).collect();
                    let sztuki = zlecenie.pozycje.iter().map(|p| p.pozycja.sztuki).sum();
                    tresc.push(format!("Z tego nośnika wybrano wcześniej {}, {}.", zdjec(zdjecia.len()), sztuk(sztuki)));
                    let minuty = minelo.as_secs() / 60;
                    tresc.push(match minuty {
                        0 => "Odłożono przed chwilą.".into(),
                        1..60 => format!("Odłożono {minuty} min temu."),
                        _ => format!("Odłożono {} godz. temu.", minuty / 60),
                    });
                }
                Pytanie {
                    znak: ikony::ZEGAR,
                    tytul: "Wrócić do odłożonego zlecenia?",
                    tresc,
                    zostan: "Zacznij od nowa",
                    dalej: ("Wróć do zlecenia", Wyglad::Glowny),
                }
            }
            Okno::Podsumowanie => Pytanie {
                znak: ikony::LISTA,
                tytul: "Podsumowanie",
                tresc: Vec::new(),
                zostan: "Wróć do zdjęć",
                dalej: ("Zakończ próbę", Wyglad::Glowny),
            },
        }
    }

    /// Zamówienie wiersz po wierszu, na dole cena razem.
    fn rachunek(&self) -> Div {
        let produkty = self.wybrane_produkty();
        let suma = self.wybor.suma(&produkty);
        let wiersz = |nazwa: String, sztuki: u32, cena: String| {
            div()
                .flex()
                .items_center()
                .gap(px(24.0))
                .py(px(14.0))
                .child(div().flex_1().min_w_0().truncate().child(nazwa))
                .child(div().flex_none().w(px(150.0)).text_right().child(sztuk(sztuki)))
                .child(div().flex_none().w(px(180.0)).text_right().child(cena))
        };
        let pozycje = produkty
            .iter()
            .map(|p| (p, self.wybor.suma(std::slice::from_ref(p))))
            .filter(|(_, s)| s.sztuki > 0)
            .map(|(p, s)| wiersz(p.nazwa(), s.sztuki, s.cena.to_string()).border_b_1().border_color(rgb(LINIA)));
        div()
            .flex()
            .flex_col()
            .text_size(px(DUZE))
            .children(pozycje)
            .child(
                wiersz("Razem".into(), suma.sztuki, suma.cena.to_string())
                    .text_size(px(36.0))
                    .font_weight(FontWeight::BOLD),
            )
            .child(
                ostrzezenie("To wersja próbna. Wysyłanie do maszyny powstanie w etapie 3.")
                    .mt(px(12.0))
                    .rounded(px(PROMIEN)),
            )
    }
}

struct Pytanie {
    znak: &'static str,
    tytul: &'static str,
    tresc: Vec<String>,
    /// Lewy przycisk: nic się nie zmienia.
    zostan: &'static str,
    dalej: (&'static str, Wyglad),
}

/// Co można podłączyć. Same obrazki, bez obrysu, żeby nikt nie próbował ich naciskać.
fn obslugiwane_nosniki() -> AnyElement {
    let rodzaje = [(ikony::PENDRIVE, "Pendrive"), (ikony::KARTA, "Karta pamięci"), (ikony::DYSK, "Dysk USB")];
    div()
        .mt(px(40.0))
        .flex()
        .gap(px(56.0))
        .children(rodzaje.map(|(znak, nazwa)| {
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(18.0))
                .w(px(190.0))
                .child(kolo(znak, 144.0, NIEBIESKI_JASNY, NIEBIESKI))
                .child(div().text_size(px(DUZE)).font_weight(FontWeight::SEMIBOLD).child(nazwa))
        }))
        .into_any_element()
}

fn ikona_nosnika(rodzaj: Rodzaj) -> &'static str {
    match rodzaj {
        Rodzaj::Wymienny => ikony::PENDRIVE,
        Rodzaj::DyskUsb => ikony::DYSK,
        Rodzaj::Plyta => ikony::PLYTA,
        Rodzaj::Folder => ikony::FOLDER,
    }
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
