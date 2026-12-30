//! Okno filtra w trybie „wg daty”: kolejność zdjęć i zakres dni wybierany w kalendarzu.

use crate::{
    aplikacja::Kiosk,
    czesci::*,
    ekrany::zdjec,
    ikony::{self, ikona},
    motyw::*,
    styl::{self, Skorka},
};
use gpui::{Context, Div, FontWeight, SharedString, Stateful, div, prelude::*, px, rgb};
use rdzen::daty::{self, DNI_TYGODNIA, Dzien, Filtr, Miesiac};
use std::collections::BTreeMap;

/// Filtr, który klient właśnie ustawia. Lista dostanie go po zatwierdzeniu.
#[derive(Clone, Copy, Default)]
pub struct Szkic {
    pub filtr: Filtr,
    /// Miesiąc, który widać w kalendarzu.
    pub miesiac: Miesiac,
    /// Następny dotknięty dzień będzie końcem zakresu, a nie początkiem.
    pub koniec: bool,
}

/// Kwadrat z jednym dniem.
const DZIEN: (f32, f32) = (80.0, 64.0);
const MIEDZY_DNIAMI: f32 = 4.0;
const KALENDARZ: f32 = 7.0 * DZIEN.0 + 6.0 * MIEDZY_DNIAMI;

impl Kiosk {
    fn zmien_szkic(&mut self, cx: &mut Context<Self>, zmien: impl FnOnce(&mut Szkic)) {
        zmien(&mut self.szkic);
        cx.notify();
    }

    pub fn okno_filtru(&self, cx: &mut Context<Self>) -> Div {
        let filtr = self.szkic.filtr;
        let ile = self.ile_przepusci(&filtr);
        let naglowek = div()
            .flex()
            .items_center()
            .gap(px(20.0))
            .child(kolo(ikony::FILTR, 72.0, styl::ARKUSZ_AKCENT_JASNY, styl::ARKUSZ_AKCENT))
            .child(
                div()
                    .flex_1()
                    .text_size(px(TYTUL))
                    .line_height(px(52.0))
                    .font_weight(styl::WAGA_TYTULU)
                    .child("Które zdjęcia pokazać?"),
            )
            .child(
                Przycisk::nowy("filtr-zamknij", "", Wyglad::Arkusz)
                    .ikona_przed(ikony::KRZYZYK)
                    .szerokosc(72.0)
                    .klik(cx.listener(|k, _, _, cx| k.okno_zostan(cx))),
            );
        styl::arkusz()
            .w(px(1180.0))
            .p(px(36.0))
            .flex()
            .flex_col()
            .gap(px(28.0))
            .text_color(rgb(NA_ARKUSZU))
            .child(naglowek)
            .child(div().flex().gap(px(48.0)).child(self.kolejnosc_i_zakres(cx)).child(self.kalendarz(cx)))
            .child(
                div()
                    .flex()
                    .gap(px(20.0))
                    .child(
                        Przycisk::nowy("filtr-wyczysc", "Wyczyść daty", Wyglad::Arkusz)
                            .wysokosc(88.0)
                            .rozciagniety()
                            .wylaczony(!filtr.ma_zakres())
                            .klik(cx.listener(|k, _, _, cx| {
                                k.zmien_szkic(cx, |s| {
                                    (s.filtr.od, s.filtr.do_, s.koniec) = (None, None, false);
                                });
                            })),
                    )
                    .child(
                        Przycisk::nowy("filtr-pokaz", napis_pokaz(ile), Wyglad::Glowny)
                            .wysokosc(88.0)
                            .rozciagniety()
                            .wylaczony(ile == 0)
                            .klik(cx.listener(move |k, _, window, cx| {
                                if ile > 0 {
                                    k.okno_dalej(window, cx);
                                }
                            })),
                    ),
            )
    }

    fn kolejnosc_i_zakres(&self, cx: &mut Context<Self>) -> Div {
        let Szkic { filtr, koniec, .. } = self.szkic;
        let kolejnosc = |id: &'static str, napis: &'static str, od_najstarszych: bool, cx: &mut Context<Self>| {
            let wybrana = filtr.od_najstarszych == od_najstarszych;
            let (tlo, obrys, ptaszek, _) = styl::kolko_papieru(wybrana, false);
            wiersz(id, styl::papier(wybrana, false, wcisniety(&id.into(), cx)), styl::papier(wybrana, false, true))
                .child(kolko_wyboru(wybrana, tlo, obrys, ptaszek))
                .child(div().font_weight(FontWeight::SEMIBOLD).child(napis))
                .on_click(cx.listener(move |k, _, _, cx| {
                    k.zmien_szkic(cx, |s| s.filtr.od_najstarszych = od_najstarszych);
                }))
        };
        let granica = |id: &'static str, napis: &'static str, dzien: Option<Dzien>, bez: &'static str, to_koniec: bool, cx: &mut Context<Self>| {
            let teraz = koniec == to_koniec;
            let skorka = |wcisniety: bool| match (teraz, wcisniety) {
                (_, true) => Skorka::plaska(ARKUSZ_WCISNIETY, NA_ARKUSZU, ARKUSZ_OBRYS),
                (true, _) => Skorka::plaska(ARKUSZ_WYBRANY, NA_ARKUSZU, WYBRANE),
                _ => Skorka::plaska(ARKUSZ, NA_ARKUSZU, ARKUSZ_OBRYS),
            };
            wiersz(id, skorka(wcisniety(&id.into(), cx)), skorka(true))
                .child(ikona(ikony::KALENDARZ, 30.0, if teraz { ZNAK } else { NA_ARKUSZU_DRUGI }))
                .child(div().w(px(36.0)).text_color(rgb(NA_ARKUSZU_DRUGI)).child(napis))
                .child(
                    div()
                        .font_weight(if dzien.is_some() { FontWeight::BOLD } else { FontWeight::NORMAL })
                        .child(dzien.map_or(bez.into(), daty::slownie)),
                )
                .on_click(cx.listener(move |k, _, _, cx| {
                    k.zmien_szkic(cx, |s| {
                        s.koniec = to_koniec;
                        // Kalendarz pokazuje dzień, który klient chce poprawić.
                        s.miesiac = dzien.map_or(s.miesiac, daty::miesiac);
                    });
                }))
        };
        let etykieta = |napis: &'static str| div().text_size(px(DUZE)).font_weight(FontWeight::BOLD).child(napis);
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(etykieta("Kolejność"))
            .child(kolejnosc("filtr-najnowsze", "Od najnowszych", false, cx))
            .child(kolejnosc("filtr-najstarsze", "Od najstarszych", true, cx))
            .child(etykieta("Zakres dat").mt(px(22.0)))
            .child(granica("filtr-od", "Od", filtr.od, "pierwszego zdjęcia", false, cx))
            .child(granica("filtr-do", "Do", filtr.do_, "ostatniego zdjęcia", true, cx))
    }

    fn kalendarz(&self, cx: &mut Context<Self>) -> Div {
        let Szkic { miesiac, koniec, .. } = self.szkic;
        let dni = self.dni_ze_zdjeciami();
        // Strzałki przeskakują miesiące, w których nie ma ani jednego zdjęcia.
        let poprzedni = dni.keys().map(|&d| daty::miesiac(d)).rfind(|&m| m < miesiac);
        let nastepny = dni.keys().map(|&d| daty::miesiac(d)).find(|&m| m > miesiac);
        let strzalka = |id: &'static str, znak: &'static str, dokad: Option<Miesiac>, cx: &mut Context<Self>| {
            Przycisk::nowy(id, "", Wyglad::Arkusz)
                .ikona_przed(znak)
                .szerokosc(84.0)
                .wysokosc(64.0)
                .wylaczony(dokad.is_none())
                .klik(cx.listener(move |k, _, _, cx| {
                    k.zmien_szkic(cx, |s| s.miesiac = dokad.unwrap_or(s.miesiac));
                }))
        };
        let gora = div()
            .flex()
            .items_center()
            .justify_between()
            .child(strzalka("filtr-wczesniej", ikony::LEWO, poprzedni, cx))
            .child(div().text_size(px(DUZE)).font_weight(FontWeight::BOLD).child(daty::nazwa_miesiaca(miesiac)))
            .child(strzalka("filtr-pozniej", ikony::PRAWO, nastepny, cx));
        let nazwy = div().flex().gap(px(MIEDZY_DNIAMI)).children(DNI_TYGODNIA.map(|nazwa| {
            div().w(px(DZIEN.0)).text_center().text_size(px(DROBNE)).text_color(rgb(NA_ARKUSZU_DRUGI)).child(nazwa)
        }));
        let puste = daty::pierwszy_dzien_tygodnia(miesiac);
        // Zawsze sześć tygodni, żeby okno nie zmieniało wysokości.
        let tygodnie = (0..6).map(|tydzien| {
            div().flex().h(px(DZIEN.1)).gap(px(MIEDZY_DNIAMI)).children((0..7).map(|kolumna| {
                let nr = (tydzien * 7 + kolumna + 1usize).checked_sub(puste).unwrap_or(0) as u16;
                let jest = (1..=daty::ile_dni(miesiac)).contains(&nr);
                let miejsce = div().w(px(DZIEN.0));
                if jest { miejsce.child(self.dzien_kalendarza((miesiac.0, miesiac.1, nr), &dni, cx)) } else { miejsce }
            }))
        });
        let (pierwszy, ostatni) = ((miesiac.0, miesiac.1, 1), (miesiac.0, miesiac.1, daty::ile_dni(miesiac)));
        div()
            .flex_none()
            .w(px(KALENDARZ))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(gora)
            .child(nazwy)
            .child(div().flex().flex_col().gap(px(MIEDZY_DNIAMI)).children(tygodnie))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().text_color(rgb(NA_ARKUSZU_DRUGI)).child(if koniec {
                        "Dotknij ostatniego dnia"
                    } else {
                        "Dotknij pierwszego dnia"
                    }))
                    .child(Przycisk::nowy("filtr-miesiac", "Cały miesiąc", Wyglad::Arkusz).wysokosc(64.0).klik(cx.listener(
                        move |k, _, _, cx| {
                            k.zmien_szkic(cx, |s| {
                                (s.filtr.od, s.filtr.do_, s.koniec) = (Some(pierwszy), Some(ostatni), true);
                            });
                        },
                    ))),
            )
    }

    /// Dzień ze zdjęciami ma kropkę i grube cyfry.
    fn dzien_kalendarza(&self, dzien: Dzien, dni: &BTreeMap<Dzien, usize>, cx: &mut Context<Self>) -> Stateful<Div> {
        let Filtr { od, do_, .. } = self.szkic.filtr;
        let sa_zdjecia = dni.contains_key(&dzien);
        let brzeg = od == Some(dzien) || do_ == Some(dzien);
        let w_srodku = self.szkic.filtr.ma_zakres() && self.szkic.filtr.przepuszcza(Some(dzien));
        let id: SharedString = format!("dzien{}", dzien.2).into();
        let (tlo, kolor) = match (wcisniety(&id, cx), brzeg, w_srodku) {
            (true, ..) => (ARKUSZ_WCISNIETY, NA_ARKUSZU),
            (_, true, _) => (WYBRANE, NA_WYBRANYM),
            (_, _, true) => (WYBRANE_JASNE, NA_ARKUSZU),
            _ => (ARKUSZ, if sa_zdjecia { NA_ARKUSZU } else { NA_ARKUSZU_DRUGI }),
        };
        div()
            .id(id.clone())
            .relative()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(PROMIEN))
            .bg(rgb(tlo))
            .active(|s| s.bg(rgb(ARKUSZ_WCISNIETY)))
            .text_color(rgb(kolor))
            .text_size(px(if sa_zdjecia { DUZE } else { TRESC }))
            .font_weight(if sa_zdjecia { FontWeight::BOLD } else { FontWeight::NORMAL })
            .child(dzien.2.to_string())
            .children(sa_zdjecia.then(|| {
                let kropka = div().size(px(8.0)).rounded_full().bg(rgb(if brzeg { NA_WYBRANYM } else { ZNAK }));
                div().absolute().bottom(px(5.0)).left_0().right_0().flex().justify_center().child(kropka)
            }))
            .child(miejsce(id, false))
            .on_click(cx.listener(move |k, _, _, cx| {
                k.zmien_szkic(cx, |s| {
                    s.filtr.wybierz(dzien, s.koniec);
                    s.koniec = true;
                });
            }))
    }
}

fn napis_pokaz(ile: usize) -> String {
    if ile == 0 { "Nie ma zdjęć z tych dni".into() } else { format!("Pokaż {}", zdjec(ile)) }
}

/// Jedna z możliwości po lewej stronie okna.
fn wiersz(id: &'static str, skorka: Skorka, pod_palcem: Skorka) -> Stateful<Div> {
    let tlo = pod_palcem.tlo;
    ubierz(div().id(id), skorka)
        .relative()
        .flex()
        .items_center()
        .gap(px(14.0))
        .h(px(72.0))
        .px(px(18.0))
        .rounded(px(PROMIEN))
        .active(move |s| s.bg(tlo))
        .child(miejsce(id.into(), false))
}
