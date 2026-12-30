//! Styl „Panel”: jasny układ jak w dobrych programach biurowych. Po lewej praca, po prawej
//! kolumna z zamówieniem i ceną, którą można schować. Niebieskie przejście mają „Dalej” i to, co wybrane.

use super::{Kapsula, Karta, Skorka, Stan, cien, cien_wewnatrz, przejscie};
use crate::{
    aplikacja::{Kiosk, Sortowanie},
    czesci::*,
    ekrany::{NOSNIKI, ikona_nosnika, opis_nosnika, sztuk},
    formaty::{WYSOKOSC_ODBITEK, WidokFormatow},
    ikony::{self, ikona},
    motyw::*,
};
use gpui::{
    AnyElement, Background, Context, Div, FontWeight, ImageFormat, ObjectFit, SharedString, Stateful, Window, div, img, prelude::*,
    px, rgb, rgba,
};
use rdzen::{
    produkty::Kanal,
    wybor::{NAJWIECEJ_FORMATOW, Suma, odmien},
};
use std::sync::{Arc, LazyLock};

// ---- kolory

pub const CZCIONKA: &str = "Inter";
pub const CZCIONKI: &[&[u8]] =
    &[include_bytes!("../../czcionki/Inter-Regular.ttf"), include_bytes!("../../czcionki/Inter-Bold.ttf")];
pub const WAGA_PRZYCISKU: FontWeight = FontWeight::SEMIBOLD;
pub const WAGA_TYTULU: FontWeight = FontWeight::BOLD;

pub const TLO: u32 = 0xF4F6F9;
pub const TEKST: u32 = 0x0B1220;
pub const TEKST_DRUGI: u32 = 0x414D60;
pub const LINIA: u32 = 0xDCE1E9FF;
pub const PUSTE: u32 = 0xE2E6EC;
pub const WYBRANE: u32 = 0x0B57C7;
pub const WYBRANE_WCISNIETE: u32 = 0x07377E;
pub const WYBRANE_JASNE: u32 = 0xE3EDFC;
pub const NA_WYBRANYM: u32 = 0xFFFFFF;
pub const ZNAK: u32 = WYBRANE;
/// Początek i koniec przejścia na niebieskich przyciskach.
pub const DALEJ: (u32, u32) = (0x1767DB, 0x0A48AB);
pub const DALEJ_WCISNIETE: u32 = WYBRANE_WCISNIETE;
pub const NA_DALEJ: u32 = 0xFFFFFF;
pub const CZERWONY: u32 = 0xB42318;
pub const CZERWONY_WCISNIETY: u32 = 0x7A1610;
pub const CZERWONY_JASNY: u32 = 0xFEECEA;
pub const UWAGA: u32 = 0xFFF0C7;
pub const UWAGA_TEKST: u32 = 0x5B3B00;

pub const ARKUSZ: u32 = 0xFFFFFF;
pub const ARKUSZ_WYBRANY: u32 = 0xE6F0FD;
pub const ARKUSZ_WCISNIETY: u32 = 0xD9E1EC;
pub const ARKUSZ_OBRYS: u32 = 0x838DA0;
pub const ARKUSZ_LINIA: u32 = 0xDCE1E9;
pub const NA_ARKUSZU: u32 = TEKST;
pub const NA_ARKUSZU_DRUGI: u32 = TEKST_DRUGI;
pub const ARKUSZ_AKCENT: u32 = WYBRANE;
pub const ARKUSZ_AKCENT_JASNY: u32 = WYBRANE_JASNE;
pub const RAMKA_ODBITKI: u32 = WYBRANE;
pub const ZASLONA: u32 = 0x0B122099;

#[cfg(test)]
pub const PARY_NAPISOW: [(u32, u32); 3] = [(TEKST, WYBRANE_JASNE), (TEKST_DRUGI, WYBRANE_JASNE), (TEKST, 0xD9E1EC)];

pub const SUWAK_TOR: u32 = 0x0B12201F;
pub const SUWAK_UCHWYT: u32 = 0x465268;
pub const SUWAK_WCISNIETY: u32 = 0x0B1220;
pub const SUWAK_ZNAK: u32 = 0xFFFFFF;
/// Data obok suwaka: tło i napis.
pub const DYMEK: (u32, u32) = (TEKST, 0xFFFFFF);

pub const TECZKA: u32 = 0xFFFFFFFF;
pub const TECZKA_WCISNIETA: u32 = 0xD9E1ECFF;
pub const ROG_ZDJECIA: f32 = 8.0;
pub const KARTA: Karta = Karta { promien: 14.0, wybrana: (WYBRANE_JASNE, WYBRANE), aktywna: (WYBRANE, WYBRANE) };
pub const KAPSULA: Kapsula = Kapsula {
    tlo: 0xFFFFFF,
    obrys: 0xFFFFFF,
    tekst: TEKST,
    drugi: TEKST_DRUGI,
    minus: (WYBRANE_JASNE, WYBRANE),
    plus: (WYBRANE, 0xFFFFFF),
    wcisniety: (WYBRANE_WCISNIETE, 0xFFFFFF),
};
/// Tło, znak i obwódka.
pub const PTASZEK_ZDJECIA: (u32, u32, u32) = (WYBRANE, 0xFFFFFF, 0xFFFFFF);

pub const PROMIEN: f32 = 12.0;
pub const ZAKLADKA: f32 = 60.0;

const BIALE: u32 = 0xFFFFFF;
/// Kolumna z zamówieniem.
const KOLUMNA: f32 = 440.0;
const GORA: f32 = 88.0;
/// Ze stopką i papierami zostaje dokładnie tyle, ile trzeba odbitkom do 21x30.
const STOPKA: f32 = 1080.0 - GORA - WYSOKOSC_ODBITEK - crate::formaty::POLE_PAPIEROW;
/// Odstęp przycisków od brzegu ekranu.
const BRZEG: f32 = 16.0;
const ODSTEP_STOPKI: f32 = 12.0;

// ---- skórki

pub fn promien_przycisku(_: f32) -> f32 {
    PROMIEN
}

pub fn przycisk(wyglad: Wyglad, stan: Stan) -> Skorka {
    if stan == Stan::Wylaczony {
        return Skorka::plaska(0xE9ECF1, 0x4E596B, 0xC9D0DB);
    }
    let wcisniety = stan == Stan::Wcisniety;
    match wyglad {
        Wyglad::Zwykly | Wyglad::Arkusz => Skorka {
            cien: if wcisniety { Vec::new() } else { vec![cien(0x0B122014, 2.0, 3.0)] },
            ..Skorka::plaska(if wcisniety { ARKUSZ_WCISNIETY } else { BIALE }, TEKST, ARKUSZ_OBRYS)
        },
        Wyglad::Dalej | Wyglad::Glowny => niebieska(wcisniety),
        Wyglad::Grozny => {
            let tlo = if wcisniety { CZERWONY_WCISNIETY } else { CZERWONY };
            Skorka::plaska(tlo, NA_DALEJ, tlo)
        }
    }
}

/// Niebieskie przejście z jasną krawędzią u góry i cieniem w swoim kolorze.
fn niebieska(wcisnieta: bool) -> Skorka {
    if wcisnieta {
        return Skorka::plaska(DALEJ_WCISNIETE, NA_DALEJ, DALEJ_WCISNIETE);
    }
    Skorka {
        tlo: niebieskie_przejscie(),
        kolor: NA_DALEJ,
        obrys: rgba(0xFFFFFF40),
        cien: vec![cien(DALEJ.1 << 8 | 0x47, 5.0, 14.0), cien_wewnatrz(0xFFFFFF66, 2.0, 2.0)],
    }
}

fn niebieskie_przejscie() -> Background {
    przejscie(120.0, DALEJ.0 << 8 | 0xFF, DALEJ.1 << 8 | 0xFF)
}

pub fn grupa() -> Div {
    div().flex().flex_none().items_center().gap(px(4.0)).p(px(4.0)).rounded(px(16.0)).bg(rgb(0xE6EAF0))
}

pub fn zakladka(wybrana: bool, wcisnieta: bool) -> Skorka {
    match (wybrana, wcisnieta) {
        (true, _) => niebieska(false),
        (_, true) => Skorka::plaska(0xCDD5E1, TEKST, 0xCDD5E1),
        _ => Skorka::plaska(0xE6EAF0, TEKST, 0xE6EAF0),
    }
}

pub fn papier(wybrany: bool, nieczynny: bool, wcisniety: bool) -> Skorka {
    match (wybrany, nieczynny, wcisniety) {
        (true, _, w) => niebieska(w),
        (_, true, _) => Skorka::plaska(0xF1F3F6, 0x4E596B, 0xD5DAE3),
        (_, _, w) => Skorka::plaska(if w { ARKUSZ_WCISNIETY } else { BIALE }, TEKST, ARKUSZ_OBRYS),
    }
}

/// Tło, obrys i ptaszek kółka wyboru oraz kolor ceny.
pub fn kolko_papieru(wybrany: bool, nieczynny: bool) -> (u32, u32, u32, u32) {
    match (wybrany, nieczynny) {
        (true, _) => (BIALE, BIALE, WYBRANE, BIALE),
        (_, true) => (0xF1F3F6, 0xB6BECB, BIALE, 0x4E596B),
        _ => (BIALE, ARKUSZ_OBRYS, BIALE, TEKST_DRUGI),
    }
}

pub fn wiersz_tabeli(d: Div, _: bool, _: bool) -> Div {
    d.border_t_1().border_color(rgba(LINIA))
}

pub fn arkusz() -> Div {
    div().rounded(px(20.0)).bg(rgb(ARKUSZ)).shadow(vec![cien(0x0B12204D, 24.0, 64.0)])
}

// ---- układ

static ZDJECIE_STARTU: LazyLock<Arc<gpui::Image>> = LazyLock::new(|| {
    let plik = include_bytes!("../../obrazy/panel-start.webp");
    Arc::new(gpui::Image::from_bytes(ImageFormat::Webp, plik.to_vec()))
});

const ZA_DUZO_PAPIEROW: &str = "To już trzy papiery. Żeby zmienić, odznacz jeden z nich";
const KROKI: [&str; 3] = ["Format", "Zdjęcia", "Wysyłka"];

/// Gdzie klient jest i ile jeszcze zostało. Zrobione kroki mają ptaszek.
fn kroki(teraz: usize) -> Div {
    let krok = |(i, nazwa): (usize, &'static str)| {
        let (napis, waga) = match i == teraz {
            true => (TEKST, FontWeight::BOLD),
            false => (TEKST_DRUGI, FontWeight::NORMAL),
        };
        div()
            .flex_1()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(div().h(px(8.0)).rounded_full().bg(rgb(if i <= teraz { WYBRANE } else { 0xD3D9E3 })))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .text_size(px(DROBNE))
                    .line_height(px(28.0))
                    .text_color(rgb(napis))
                    .font_weight(waga)
                    .children((i < teraz).then(|| ikona(ikony::PTASZEK, 24.0, WYBRANE)))
                    .child(nazwa),
            )
    };
    div()
        .flex()
        .flex_none()
        .items_end()
        .gap(px(8.0))
        .h(px(GORA))
        .px(px(BRZEG))
        .pb(px(14.0))
        .children(KROKI.into_iter().enumerate().map(krok))
}

/// Pasek u góry pola pracy: tytuł z liczbą zdjęć i przełączniki.
fn gora(tytul: &'static str, pod_tytulem: String) -> Div {
    let tytul = div()
        .flex()
        .flex_col()
        .flex_none()
        .child(div().text_size(px(34.0)).line_height(px(42.0)).font_weight(WAGA_TYTULU).child(tytul))
        .child(
            div().text_size(px(DROBNE)).line_height(px(26.0)).text_color(rgb(TEKST_DRUGI)).child(pod_tytulem),
        );
    div().flex().flex_none().items_center().gap(px(32.0)).h(px(GORA)).pl(px(32.0)).pr(px(BRZEG)).child(tytul)
}

fn spokojnie(napis: impl Into<SharedString>) -> Div {
    div().line_height(px(34.0)).text_color(rgb(TEKST_DRUGI)).child(napis.into())
}

impl Kiosk {
    /// Pole pracy ze stopką i zamówienie: `prawa` to kolumna z boku albo, gdy klient ją schował,
    /// prawy koniec stopki. „Dalej” i miejsce Trybu Łatwego w obu układach stoją tak samo.
    fn uklad(
        &self,
        praca: Div,
        wroc: Przycisk,
        (znak, wskazowka): (&'static str, impl Into<SharedString>),
        prawa: Div,
    ) -> AnyElement {
        let stopka = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(ODSTEP_STOPKI))
            .h(px(STOPKA))
            .px(px(BRZEG))
            .bg(rgb(BIALE))
            .border_t_1()
            .border_color(rgba(LINIA))
            .child(wroc)
            .child(podpowiedz(znak, wskazowka, self.uwaga).flex_1())
            .child(div().flex_none().w(px(MIEJSCE_TRYBU_LATWEGO)));
        if !self.zamowienie {
            // Szerokości takie, żeby nic w stopce nie drgnęło, gdy kolumna znika.
            let prawa = prawa
                .flex()
                .flex_none()
                .items_center()
                .gap(px(20.0))
                .w(px(KOLUMNA - ODSTEP_STOPKI))
                .pl(px(2.0 * BRZEG + 1.0 - ODSTEP_STOPKI))
                .mb(px(2.0 * BRZEG + GLOWNY_PRZYCISK - STOPKA));
            return div()
                .size_full()
                .flex()
                .flex_col()
                .child(praca.flex_1().min_h_0().flex().flex_col())
                .child(stopka.child(prawa))
                .into_any_element();
        }
        div()
            .size_full()
            .flex()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(praca.flex_1().min_h_0().flex().flex_col())
                    .child(stopka),
            )
            .child(
                prawa
                    .flex_none()
                    .w(px(KOLUMNA))
                    .h_full()
                    .flex()
                    .flex_col()
                    .bg(rgb(BIALE))
                    .border_l_1()
                    .border_color(rgba(LINIA)),
            )
            .into_any_element()
    }

    /// Nagłówek kolumny z przyciskiem, który ją chowa.
    fn naglowek_zamowienia(&self, napis: &'static str, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .child(div().text_size(px(DUZE)).line_height(px(40.0)).font_weight(WAGA_TYTULU).child(napis))
            .child(
                Przycisk::nowy("schowaj-zamowienie", "Ukryj", Wyglad::Zwykly)
                    .ikona_po(ikony::SCHOWAJ)
                    .wysokosc(64.0)
                    .klik(cx.listener(|k, _, _, cx| k.przelacz_zamowienie(cx))),
            )
    }

    /// Stoi na końcu górnego paska tylko wtedy, gdy kolumna jest schowana.
    fn przycisk_zamowienie(&self, cx: &mut Context<Self>) -> Option<Przycisk> {
        (!self.zamowienie).then(|| {
            Przycisk::nowy("pokaz-zamowienie", "Zamówienie", Wyglad::Zwykly)
                .ikona_przed(ikony::POKAZ)
                .wysokosc(64.0)
                .klik(cx.listener(|k, _, _, cx| k.przelacz_zamowienie(cx)))
        })
    }

    /// Kroki są narysowane nad kolumną. Bez niej ten sam numer jest pod tytułem.
    fn pod_tytulem(&self, krok: usize) -> String {
        if self.zamowienie { self.ile_zdjec() } else { format!("Krok {krok} z 3, {}", self.ile_zdjec()) }
    }

    /// Wybrany papier w kolumnie zamówienia. `drugi`: kolor mniejszego napisu.
    fn pozycja(&self, id: SharedString, kanal: Kanal, opis: String, drugi: u32) -> Stateful<Div> {
        div().id(id).relative().flex().items_center().gap(px(14.0)).min_h(px(88.0)).pl(px(16.0)).rounded(px(PROMIEN)).child(
            div()
                .flex_1()
                .min_w_0()
                .child(div().line_height(px(32.0)).font_weight(FontWeight::SEMIBOLD).child(self.produkt(kanal).nazwa()))
                .child(div().text_size(px(DROBNE)).line_height(px(30.0)).text_color(rgb(drugi)).child(opis)),
        )
    }

    pub fn start(&mut self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let sa_nosniki = !self.nosniki.is_empty();
        let krok = |znak: &'static str, napis: &'static str| {
            div()
                .flex()
                .items_center()
                .gap(px(24.0))
                .child(ikona(znak, 44.0, WYBRANE))
                .child(div().text_size(px(DUZE)).line_height(px(38.0)).child(napis))
        };
        let powitanie = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .justify_center()
            .pl(px(112.0))
            .pr(px(48.0))
            .gap(px(64.0))
            .child(
                div()
                    .text_size(px(96.0))
                    .line_height(px(104.0))
                    .font_weight(WAGA_TYTULU)
                    .child(div().child("Wydrukuj"))
                    .child(div().child("swoje zdjęcia")),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(30.0))
                    .child(krok(ikony::PENDRIVE, "Podłącz pendrive, kartę lub dysk"))
                    .child(krok(ikony::ZDJECIA, "Wybierz format i zaznacz zdjęcia"))
                    .child(krok(ikony::PTASZEK, "Odbierz odbitki, podając numer zlecenia")),
            );
        let karta = div()
            .w_full()
            .p(px(32.0))
            .rounded(px(24.0))
            .bg(rgb(BIALE))
            .shadow(vec![cien(0x0B122040, 20.0, 56.0)])
            .flex()
            .flex_col()
            .gap(px(24.0))
            .child(
                div().text_size(px(36.0)).line_height(px(46.0)).font_weight(WAGA_TYTULU).child(if sa_nosniki {
                    "Dotknij nośnika ze zdjęciami"
                } else {
                    "Podłącz nośnik ze zdjęciami"
                }),
            );
        let karta = if sa_nosniki { karta.child(self.nosniki_do_wyboru(cx)) } else { karta.child(co_podlaczyc()) };
        div()
            .size_full()
            .flex()
            .bg(rgb(BIALE))
            .child(powitanie)
            .child(
                div()
                    .relative()
                    .flex_none()
                    .w(px(960.0))
                    .h_full()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .px(px(96.0))
                    .child(img(ZDJECIE_STARTU.clone()).absolute().inset_0().size_full().object_fit(ObjectFit::Cover))
                    .child(karta.relative()),
            )
            .into_any_element()
    }

    fn nosniki_do_wyboru(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let wiersze = self.nosniki.iter().enumerate().map(|(i, nosnik)| {
            let (nazwa, opis) = opis_nosnika(nosnik);
            let id: SharedString = format!("nosnik{i}").into();
            let stan = if wcisniety(&id, cx) { Stan::Wcisniety } else { Stan::Zwykly };
            let pod_palcem = przycisk(Wyglad::Zwykly, Stan::Wcisniety).tlo;
            let nosnik = nosnik.clone();
            ubierz(div().id(id.clone()), Skorka { cien: Vec::new(), ..przycisk(Wyglad::Zwykly, stan) })
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(24.0))
                .h(px(124.0))
                .px(px(24.0))
                .rounded(px(16.0))
                .active(move |s| s.bg(pod_palcem))
                .child(ikona(ikona_nosnika(nosnik.rodzaj), 52.0, WYBRANE))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().text_size(px(NAGLOWEK)).font_weight(FontWeight::BOLD).truncate().child(nazwa))
                        .child(div().text_color(rgb(TEKST_DRUGI)).truncate().child(opis)),
                )
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .size(px(64.0))
                        .rounded(px(PROMIEN))
                        .bg(niebieskie_przejscie())
                        .child(ikona(ikony::PRAWO, 36.0, BIALE)),
                )
                .child(miejsce(id, true))
                .on_click(cx.listener(move |k, _, window, cx| k.otworz(nosnik.clone(), window, cx)))
        });
        div()
            .id("nosniki")
            .max_h(px(560.0))
            .overflow_y_scroll()
            .child(div().flex().flex_col().gap(px(16.0)).children(wiersze))
    }

    pub fn wybor_formatu(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let gora = gora("Wybierz format i papier", self.pod_tytulem(1))
            .bg(rgb(BIALE))
            .border_b_1()
            .border_color(rgba(LINIA))
            .child(div().flex_1())
            .child(self.zakladki_widoku(cx))
            .children(self.przycisk_zamowienie(cx));
        let praca = div().child(gora).children(self.klopot_z_nosnikiem().map(|k| ostrzezenie(k).m(px(BRZEG)).mb(px(0.0))));
        let praca = if self.widok_formatow == WidokFormatow::Lista {
            let (naglowki, wiersze) = self.tabela_formatow(91.0, cx);
            praca.child(
                div().flex_1().min_h_0().flex().flex_col().p(px(BRZEG)).child(
                    div()
                        .min_h_0()
                        .flex()
                        .flex_col()
                        .overflow_hidden()
                        .rounded(px(16.0))
                        .bg(rgb(BIALE))
                        .border_1()
                        .border_color(rgba(LINIA))
                        .child(naglowki)
                        .child(
                            div()
                                .id("formaty")
                                .min_h_0()
                                .overflow_y_scroll()
                                .child(div().flex().flex_col().children(wiersze)),
                        ),
                ),
            )
        } else {
            let (odbitki, papiery) = self.podglad_rzeczywisty(window, cx);
            praca.child(odbitki).child(papiery.px(px(24.0)).bg(rgb(BIALE)).border_t_1().border_color(rgba(LINIA)))
        };
        // Klient dotknął czwartego papieru.
        let za_duzo = self.uwaga && self.formaty.len() == NAJWIECEJ_FORMATOW;
        if !self.zamowienie {
            let wskazowka = match self.formaty.len() {
                0 => (ikony::PALEC, self.wskazowka_formatow().to_string()),
                _ if za_duzo => (ikony::INFORMACJA, ZA_DUZO_PAPIEROW.to_string()),
                _ => (ikony::PTASZEK, self.nazwy_wybranych().join("  +  ")),
            };
            let dalej = div().child(self.przycisk_do_zdjec(cx).rozciagniety());
            return self.uklad(praca, self.przycisk_zakoncz(cx), wskazowka, dalej);
        }
        let zostalo = NAJWIECEJ_FORMATOW - self.formaty.len();
        let naglowek = self.naglowek_zamowienia("Zamówienie", cx);
        let pozycje = self.formaty.iter().map(|&kanal| {
            let opis = format!("{} za sztukę", self.produkt(kanal).cena);
            self.pozycja(format!("wybrany{kanal}").into(), kanal, opis, TEKST_DRUGI)
                .pr(px(10.0))
                .border_1()
                .border_color(rgba(LINIA))
                .bg(rgb(TLO))
                .child(
                    Przycisk::nowy(format!("usun{kanal}"), "", Wyglad::Zwykly)
                        .ikona_przed(ikony::KRZYZYK)
                        .wysokosc(64.0)
                        .szerokosc(64.0)
                        .klik(cx.listener(move |k, _, _, cx| k.przelacz_format(kanal, cx))),
                )
        });
        let zamowienie = div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .px(px(BRZEG))
            .pt(px(12.0))
            .child(naglowek)
            .children(pozycje)
            .child(spokojnie(match zostalo {
                NAJWIECEJ_FORMATOW => "Tu pojawi się wybrany papier. Potem zaznaczysz na niego zdjęcia.".to_string(),
                0 => "To już trzy papiery. Żeby zmienić, usuń jeden z nich.".to_string(),
                ile => format!("Możesz dodać jeszcze {}.", odmien(ile as u64, "papier", "papiery", "papierów")),
            }));
        let kolumna = div()
            .child(kroki(0))
            .child(zamowienie)
            .child(div().flex().flex_none().p(px(BRZEG)).child(self.przycisk_do_zdjec(cx).rozciagniety()));
        let wskazowka = match self.formaty.len() {
            0 => (ikony::PALEC, self.wskazowka_formatow()),
            _ if za_duzo => (ikony::INFORMACJA, ZA_DUZO_PAPIEROW),
            _ => (ikony::PTASZEK, "Gotowe. Naciśnij Dalej, żeby zaznaczyć zdjęcia"),
        };
        self.uklad(praca, self.przycisk_zakoncz(cx), wskazowka, kolumna)
    }

    /// Wybrane papiery. Gdy jest ich kilka, dotknięcie wskazuje, na który idą następne zdjęcia.
    fn papiery_zamowienia(&self, cx: &mut Context<Self>) -> Div {
        let kilka = self.formaty.len() > 1;
        let naglowek = self.naglowek_zamowienia(if kilka { "Zaznaczasz na" } else { "Zamówienie" }, cx);
        let pozycje = self.formaty.iter().enumerate().map(|(i, &kanal)| {
            let suma = self.wybor.suma(std::slice::from_ref(self.produkt(kanal)));
            let opis = match suma.sztuki {
                0 => "Jeszcze bez zdjęć".to_string(),
                ile => format!("{}, {}", sztuk(ile), suma.cena),
            };
            let id: SharedString = format!("f{kanal}").into();
            let wybrana = i == self.format;
            let drugi = if kilka && wybrana { BIALE } else { TEKST_DRUGI };
            let pozycja = self.pozycja(id.clone(), kanal, opis, drugi);
            if !kilka {
                return pozycja.pr(px(16.0)).border_1().border_color(rgba(LINIA)).bg(rgb(TLO));
            }
            let (tlo, obrys, ptaszek, _) = kolko_papieru(wybrana, false);
            let pod_palcem = papier(wybrana, false, true).tlo;
            ubierz(pozycja, papier(wybrana, false, wcisniety(&id, cx)))
                .pr(px(16.0))
                .active(move |s| s.bg(pod_palcem))
                .child(kolko_wyboru(wybrana, tlo, obrys, ptaszek))
                .child(miejsce(id, false))
                .on_click(cx.listener(move |k, _, _, cx| {
                    k.format = i;
                    cx.notify();
                }))
        });
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .px(px(BRZEG))
            .pt(px(12.0))
            .child(naglowek)
            .children(pozycje)
            .children(kilka.then(|| spokojnie("Dotknij innego papieru, żeby zaznaczać na niego.")))
    }

    fn razem(&self, suma: &Suma) -> Div {
        let opis = if suma.sztuki == 0 { "Nie wybrano jeszcze zdjęć".to_string() } else { Self::opis_sumy(suma) };
        div()
            .flex_none()
            .mx(px(BRZEG))
            .pt(px(20.0))
            .border_t_1()
            .border_color(rgba(LINIA))
            .child(
                div()
                    .flex()
                    .items_end()
                    .justify_between()
                    .font_weight(WAGA_TYTULU)
                    .child(div().text_size(px(DUZE)).line_height(px(48.0)).child("Razem"))
                    .child(div().text_size(px(48.0)).line_height(px(56.0)).child(suma.cena.to_string())),
            )
            .child(spokojnie(opis))
    }

    pub fn lista_zdjec(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let widoczne = self.klatka(window, cx);
        let suma = self.wybor.suma(&self.wybrane_produkty());
        let gora = gora("Zaznacz zdjęcia", self.pod_tytulem(2))
            .child(self.zakladki_kolejnosci(cx))
            .child(div().flex_1())
            .child(div().text_color(rgb(TEKST_DRUGI)).child("Wielkość zdjęć"))
            .child(self.przyciski_wielkosci(64.0, cx))
            .children(self.przycisk_zamowienie(cx));
        let foldery = (self.sortowanie == Sortowanie::Foldery).then(|| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(24.0))
                .h(px(80.0))
                .pl(px(24.0))
                .pr(px(BRZEG))
                .border_t_1()
                .border_color(rgba(LINIA))
                .child(self.sciezka(cx))
                .children(self.przycisk_folder_wyzej(cx))
        });
        // Bez kolumny papier zmienia się tutaj. Przy jednym nie ma czego wybierać.
        let papiery = (!self.zamowienie && self.formaty.len() > 1).then(|| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(20.0))
                .h(px(80.0))
                .px(px(32.0))
                .border_t_1()
                .border_color(rgba(LINIA))
                .child(div().flex_none().text_color(rgb(TEKST_DRUGI)).child("Zaznaczasz na"))
                .child(self.zakladki_formatow(cx))
        });
        let praca = div()
            .child(
                div()
                    .flex_none()
                    .bg(rgb(BIALE))
                    .border_b_1()
                    .border_color(rgba(LINIA))
                    .child(gora)
                    .children(papiery)
                    .children(foldery),
            )
            .children(self.komunikat().map(|k| ostrzezenie(k).m(px(BRZEG)).mb(px(0.0))))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .child(self.kafelki())
                    .child(self.pole_zdjec(widoczne.start, cx)),
            );
        if !self.zamowienie {
            let cena = div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .items_end()
                .whitespace_nowrap()
                .child(
                    div().text_size(px(36.0)).line_height(px(42.0)).font_weight(WAGA_TYTULU).child(suma.cena.to_string()),
                )
                .child(
                    div()
                        .text_size(px(DROBNE))
                        .line_height(px(28.0))
                        .text_color(rgb(TEKST_DRUGI))
                        .child(sztuk(suma.sztuki)),
                );
            let prawa = div().child(cena).child(self.przycisk_podsumowania(&suma, cx));
            return self.uklad(praca, self.przycisk_formaty(cx), self.wskazowka_zdjec(&suma), prawa);
        }
        let kolumna = div()
            .child(kroki(1))
            .child(self.papiery_zamowienia(cx))
            .child(self.razem(&suma))
            .child(div().flex().flex_none().p(px(BRZEG)).child(self.przycisk_podsumowania(&suma, cx).rozciagniety()));
        self.uklad(praca, self.przycisk_formaty(cx), self.wskazowka_zdjec(&suma), kolumna)
    }
}

/// Co można podłączyć. Bez obrysów, żeby nikt nie próbował tego naciskać.
fn co_podlaczyc() -> Div {
    let wiersz = |(znak, nazwa): (&'static str, &'static str)| {
        div()
            .flex()
            .items_center()
            .gap(px(24.0))
            .h(px(88.0))
            .child(ikona(znak, 52.0, WYBRANE))
            .child(div().text_size(px(NAGLOWEK)).child(nazwa))
    };
    div().flex().flex_col().children(NOSNIKI.map(wiersz)).child(spokojnie("Zdjęcia otworzą się same."))
}
