//! Ekrany złożone z części z `czesci`. Tu nie ma żadnych decyzji: stan zmienia `aplikacja`.

use crate::{
    aplikacja::{BRZEG_SUWAKA, Ekran, Kiosk, Okno, SUWAK, Sortowanie, UCHWYT_SUWAKA},
    czesci::*,
    dotyk::Faza,
    ikony::{self, ikona},
    motyw::*,
};
use gpui::{
    Animation, AnimationExt, AnyElement, Bounds, Context, Div, FontWeight, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Render, ScrollEvent, SharedString, Window, canvas, div, ease_out_quint,
    img, prelude::*, px, rgb, rgba,
};
use nosniki::{Nosnik, Rodzaj};
use rdzen::{
    foldery::{Okruszek, okruszki},
    siatka::WIELKOSCI,
    wybor::{Suma, ZdjecieId, odmien},
};
use std::{cell::Cell, collections::HashSet, rc::Rc, time::Duration};

const MIESIACE: [&str; 12] = [
    "stycznia", "lutego", "marca", "kwietnia", "maja", "czerwca", "lipca", "sierpnia", "września", "października",
    "listopada", "grudnia",
];

pub fn zdjec(ile: usize) -> String {
    odmien(ile as u64, "zdjęcie", "zdjęcia", "zdjęć")
}

fn sztuk(ile: u32) -> String {
    odmien(ile.into(), "sztuka", "sztuki", "sztuk")
}

impl Render for Kiosk {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(pomiar) = &mut self.pomiar {
            pomiar.poczatek_rysowania();
        }
        cx.global::<Dotykane>().zapomnij_miejsca();
        let ekran = match self.ekran {
            Ekran::Start => self.start(cx),
            Ekran::Format => self.wybor_formatu(window, cx),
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

    // ---- 2. zdjęcia

    pub fn ile_zdjec(&self) -> String {
        if self.lista_gotowa { zdjec(self.zdjecia.len()) } else { format!("szukam: {}", self.zdjecia.len()) }
    }

    fn lista_zdjec(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let widoczne = self.klatka(window, cx);
        let suma = self.wybor.suma(&self.wybrane_produkty());
        let pusto = self.kolejnosc.is_empty() && self.zawartosc.foldery.is_empty();
        let foldery = self.sortowanie == Sortowanie::Foldery;
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(self.belka_zdjec(cx))
            .children((self.formaty.len() > 1).then(|| self.przelacznik_formatow(cx)))
            .children(foldery.then(|| self.sciezka(cx)))
            .children(self.komunikat().map(ostrzezenie))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_hidden()
                    .child(self.wejscie(self.pole_listy.clone(), cx))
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
        belka_ze_srodkiem(
            div().child(tytul_ekranu("Zaznacz zdjęcia", format!("Krok 2 z 3, {}", self.ile_zdjec()))).child(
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

    /// Droga od nośnika do otwartego folderu. Dotknięcie każdego miejsca wraca do niego.
    fn sciezka(&self, cx: &mut Context<Self>) -> Div {
        let poziom = self.otwarty.len();
        let mut droga = div().flex_1().min_w_0().flex().items_center().gap(px(6.0));
        for (nr, okruszek) in okruszki(poziom).into_iter().enumerate() {
            let (dokad, znak, napis) = match okruszek {
                Okruszek::Poziom(0) => {
                    let nosnik = self.nosnik.as_ref();
                    (0, nosnik.map(|n| ikona_nosnika(n.rodzaj)), nosnik.map(|n| opis_nosnika(n).0).unwrap_or_default())
                }
                Okruszek::Poziom(p) => (p, None, self.otwarty[p - 1].to_string_lossy().into_owned()),
                Okruszek::Wielokropek(p) => (p, None, "…".into()),
            };
            let tutaj = dokad == poziom;
            let znak = znak.or(tutaj.then_some(ikony::FOLDER));
            let id: SharedString = format!("sciezka{dokad}").into();
            let kolor = if tutaj { TEKST } else { NIEBIESKI };
            let tlo = match (tutaj, wcisniety(&id, cx)) {
                (true, _) => POWIERZCHNIA,
                (_, true) => WCISNIETY,
                _ => NIEBIESKI_JASNY,
            };
            droga = droga
                .when(nr > 0, |d| d.child(ikona(ikony::WGLAB, 26.0, TEKST_DRUGI)))
                .child(
                    div()
                        .id(id.clone())
                        .relative()
                        .min_w(px(64.0))
                        .max_w(px(420.0))
                        // Długie nazwy skracają się po równo, ale początek drogi zawsze widać.
                        .when(dokad == 0, |d| d.flex_none().max_w(px(280.0)))
                        .h(px(56.0))
                        .px(px(if tutaj { 8.0 } else { 18.0 }))
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(px(12.0))
                        .rounded(px(PROMIEN - 4.0))
                        .bg(rgb(tlo))
                        .text_color(rgb(kolor))
                        .font_weight(if tutaj { FontWeight::BOLD } else { FontWeight::SEMIBOLD })
                        .children(znak.map(|z| ikona(z, 28.0, NIEBIESKI)))
                        .child(div().min_w_0().truncate().child(napis))
                        .when(!tutaj, |d| {
                            d.child(miejsce(id, false))
                                .on_click(cx.listener(move |k, _, _, cx| k.wroc_do_folderu(dokad, cx)))
                        }),
                );
        }
        gorna_belka().h(px(72.0)).child(droga).children((poziom > 0).then(|| {
            Przycisk::nowy("folder-wyzej", "Folder wyżej", Wyglad::Zwykly)
                .ikona_przed(ikony::GORA)
                .wysokosc(56.0)
                .klik(cx.listener(move |k, _, _, cx| k.wroc_do_folderu(poziom - 1, cx)))
        }))
    }

    pub fn klopot_z_nosnikiem(&self) -> Option<&'static str> {
        if self.odlaczony {
            Some("Nośnik został odłączony. Podłącz go ponownie, wybór zostaje.")
        } else if self.blad_listy.is_some() {
            Some("Nie można odczytać nośnika. Wyjmij go i podłącz jeszcze raz.")
        } else {
            None
        }
    }

    fn komunikat(&self) -> Option<String> {
        if let Some(klopot) = self.klopot_z_nosnikiem() {
            return Some(klopot.into());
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
        let sa_foldery = !self.zawartosc.foldery.is_empty();
        let (znak, wskazowka) = if self.kolejnosc.is_empty() && sa_foldery {
            (ikony::FOLDER, "Dotknij folderu, żeby zobaczyć, co w nim jest")
        } else if pusto && sa_foldery {
            (ikony::PALEC, "Otwórz folder albo dotknij zdjęcia, które chcesz wydrukować")
        } else if self.kolejnosc.is_empty() {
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
                cx.listener(|k, _, _, cx| k.przejdz(Ekran::Format, cx)),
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

    /// Niewidoczna warstwa: zapamiętuje w `pole` miejsce listy i zbiera ruchy myszy.
    pub fn wejscie(&self, pole: Rc<Cell<Bounds<Pixels>>>, cx: &mut Context<Self>) -> impl IntoElement + use<> {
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

    /// Data zdjęcia, a w folderze nazwa pliku. `dlugi`: jest miejsce na miesiąc słowem.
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
                plik.sciezka.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
            }
        }
    }

    fn suwak(&self, wskazane: usize) -> Option<Div> {
        let y = self.uchwyt_suwaka()?;
        let przewija = self.gesty.przewija();
        // W trakcie jazdy przez tysiące zdjęć widać, dokąd się dojechało.
        let wsrod_zdjec = self.przewiniecie >= self.kafle.wysokosc();
        let wskazane = self.kolejnosc.get(wskazane).filter(|_| przewija && wsrod_zdjec);
        let podpis = wskazane.map(|&id| self.podpis(id, true));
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
