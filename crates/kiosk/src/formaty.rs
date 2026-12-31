//! Krok 1: wybór formatu i papieru. Ten sam wybór w dwóch widokach: lista z cenami albo
//! odbitki narysowane w prawdziwej wielkości. Układ całego ekranu jest w `styl/panel.rs`.

use crate::{
    aplikacja::{Ekran, Kiosk},
    czesci::*,
    dotyk::teraz,
    ikony::{self, ikona},
    motyw::*,
    styl,
};
use gpui::{
    Animation, AnimationExt, AnyElement, App, Bounds, Context, Div, FontWeight, Pixels, Rgba, SharedString,
    SpringAnimation, SpringConfig, SpringState, Stateful, Window, div, ease_out_quint, prelude::*, px, rgb,
};
use rdzen::{
    gesty::{Cel, Skutek},
    produkty::{self, Format, Kanal, Produkt},
    tasma::{PIKSELE_NA_MM, Tasma},
    wybor::NAJWIECEJ_FORMATOW,
};
use std::{cell::Cell, rc::Rc, time::Duration};

/// Kolumna z nazwą formatu.
const NAZWA: f32 = 190.0;
const NAZWA_W_OKNIE: f32 = 160.0;
const ODSTEP_KOLUMN: f32 = 12.0;
/// Między papierami bez ramki i z ramką.
const ODSTEP_GRUP: f32 = 36.0;
/// Pole z papierami pod odbitkami.
pub const POLE_PAPIEROW: f32 = 118.0;
/// Tyle miejsca na odbitki musi zostawić układ ekranu na ekranie 1080, żeby zmieściły się całe
/// odbitki do 21x30. Tę samą wysokość sprawdzają testy w `tasma.rs`.
pub const WYSOKOSC_ODBITEK: f32 = 770.0;

/// Przejazd do następnych odbitek: rusza od razu, staje miękko i nie odbija.
const PRZEJAZD: SpringConfig = SpringConfig::new(140.0, 23.7, 1.0);
const ZAZNACZENIE: SpringConfig = SpringConfig::new(400.0, 40.0, 1.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WidokFormatow {
    Lista,
    Rzeczywisty,
}

/// Stan podglądu rzeczywistego. Odbitki mają numery formatów z `produkty::formaty`.
pub struct Odbitki {
    /// Miejsce na odbitki w oknie, ustalane przy rysowaniu.
    pub pole: Rc<Cell<Bounds<Pixels>>>,
    /// Układ ostatniej klatki. Palec trafia w to, co klient widzi.
    tasma: Tasma,
    przewiniecie: f32,
    /// Dokąd jedzie po naciśnięciu przycisku i jak szybko.
    cel: Option<f32>,
    predkosc: f32,
    klatka: f64,
    /// Odbitka, pod którą widać papiery.
    pub ogladana: Option<usize>,
    /// Po otwarciu podglądu od razu widać odbitkę, którą klient już wybrał.
    pokaz: Option<usize>,
}

impl Default for Odbitki {
    fn default() -> Self {
        Self {
            pole: Rc::default(),
            tasma: Tasma::nowa(&[], 0.0, 0.0),
            przewiniecie: 0.0,
            cel: None,
            predkosc: 0.0,
            klatka: 0.0,
            ogladana: None,
            pokaz: None,
        }
    }
}

impl Odbitki {
    /// Dla następnego klienta. Miejsce w oknie się nie zmienia.
    pub fn zacznij_od_nowa(&mut self) {
        *self = Self { pole: self.pole.clone(), ..Self::default() };
    }

    pub fn cel(&self, x: f32, y: f32) -> Cel {
        let x = x + self.przewiniecie;
        self.tasma.odbitki.iter().position(|o| o.zawiera(x, y)).map_or(Cel::Tlo, Cel::Kafelek)
    }

    /// Ruch palca. Przerywa przejazd, który zaczął przycisk.
    pub fn przewin(&mut self, o: f32) -> bool {
        self.cel = None;
        let chcialo = self.przewiniecie + o;
        self.przewiniecie = chcialo.clamp(0.0, self.najdalej());
        self.przewiniecie == chcialo
    }

    fn najdalej(&self) -> f32 {
        (self.tasma.szerokosc - f32::from(self.pole.get().size.width)).max(0.0)
    }

    fn jedz(&mut self, dokad: f32) {
        if self.cel.is_none() {
            self.predkosc = 0.0;
            self.klatka = teraz();
        }
        self.cel = Some(dokad);
    }

    /// Gdzie taśma będzie, gdy stanie. Dwa szybkie naciśnięcia to dwa postoje.
    fn docelowe(&self) -> f32 {
        self.cel.unwrap_or(self.przewiniecie)
    }

    fn krok_przejazdu(&mut self, window: &mut Window, cx: &App) {
        let Some(cel) = self.cel else { return };
        let czas = teraz();
        let minelo = (czas - self.klatka).clamp(0.0, 0.05) as f32;
        self.klatka = czas;
        let stan = SpringState { position: self.przewiniecie, velocity: self.predkosc };
        let stan = PRZEJAZD.step(stan, cel, minelo);
        if cx.reduce_motion() || PRZEJAZD.is_settled(stan, cel, 0.5) {
            (self.przewiniecie, self.cel) = (cel, None);
        } else {
            (self.przewiniecie, self.predkosc) = (stan.position, stan.velocity);
            window.request_animation_frame();
        }
    }
}

pub fn wielka_litera(tekst: &str) -> String {
    let mut znaki = tekst.chars();
    znaki.next().map(|c| c.to_uppercase().chain(znaki).collect()).unwrap_or_default()
}

pub fn nazwa_grupy(biala_ramka: bool) -> &'static str {
    if biala_ramka { "Z białą ramką" } else { "Bez ramki" }
}

/// Kolor w `t` drogi między dwoma.
fn posredni(a: u32, b: u32, t: f32) -> Rgba {
    let (a, b, t) = (rgb(a), rgb(b), t.clamp(0.0, 1.0));
    let k = |a: f32, b: f32| a + (b - a) * t;
    Rgba { r: k(a.r, b.r), g: k(a.g, b.g), b: k(a.b, b.b), a: 1.0 }
}

pub fn nazwa_formatu(f: &Format, rozmiar: f32, drugi: u32) -> Div {
    // Segoe UI ma linię 1,33 wielkości pisma, z czego 0,25 pod literami. Wyrównanie z GPUI
    // stawia mniejszy napis za nisko, więc podnosimy go sami.
    let napis = |rozmiar: f32| div().text_size(px(rozmiar)).line_height(px((rozmiar * 1.33).round()));
    let cm = || napis(TRESC).mb(px(((rozmiar - TRESC) * 0.25).round())).text_color(rgb(drugi)).child("cm");
    div()
        .flex()
        .flex_none()
        .items_end()
        .gap(px(8.0))
        .child(napis(rozmiar).font_weight(styl::WAGA_TYTULU).child(f.nazwa.to_string()))
        .children(f.w_cm().then(cm))
}

/// Komórki jednego wiersza z odstępem między grupami. Nagłówek i wiersze powstają tutaj,
/// więc kolumny zawsze trafiają pod siebie.
fn komorki<'a>(
    kolumny: &[(bool, Vec<&'a str>)],
    mut komorka: impl FnMut(bool, usize, &'a str) -> Div,
) -> Div {
    let grupy = kolumny.iter().map(|(ramka, papiery)| {
        papiery.iter().enumerate().map(|(i, papier)| komorka(*ramka, i, papier).flex_1().min_w_0()).collect::<Vec<_>>()
    });
    let mut wiersz = div().flex_1().min_w_0().flex().items_center().gap(px(ODSTEP_KOLUMN));
    for (nr, grupa) in grupy.enumerate() {
        wiersz = wiersz.when(nr > 0, |w| w.child(div().flex_none().w(px(ODSTEP_GRUP - 2.0 * ODSTEP_KOLUMN)))).children(grupa);
    }
    wiersz
}

impl Kiosk {
    pub fn zakladki_widoku(&self, cx: &mut Context<Self>) -> Div {
        let widok = |id: &'static str, znak, napis: &'static str, w: WidokFormatow, cx: &mut Context<Self>| {
            zakladka(id, Some(znak), napis, self.widok_formatow == w, cx)
                .on_click(cx.listener(move |k, _, _, cx| k.ustaw_widok_formatow(w, cx)))
        };
        styl::grupa()
            .child(widok("widok-lista", ikony::LISTA, "Lista", WidokFormatow::Lista, cx))
            .child(widok("widok-rzeczywisty", ikony::LINIJKA, "Podgląd rzeczywisty", WidokFormatow::Rzeczywisty, cx))
    }

    pub fn nazwy_wybranych(&self) -> Vec<String> {
        self.formaty.iter().map(|&k| self.produkt(k).nazwa()).collect()
    }

    /// Co klient może teraz zrobić na ekranie formatów, dopóki niczego nie wybrał.
    pub fn wskazowka_formatow(&self) -> &'static str {
        match self.widok_formatow {
            WidokFormatow::Rzeczywisty if self.odbitki.ogladana.is_some() => "Teraz wybierz papier",
            WidokFormatow::Rzeczywisty => "To prawdziwa wielkość odbitek. Dotknij tej, którą chcesz",
            WidokFormatow::Lista => "Dotknij papieru, na którym chcesz mieć zdjęcia. Możesz wybrać do czterech",
        }
    }

    pub fn ustaw_widok_formatow(&mut self, widok: WidokFormatow, cx: &mut Context<Self>) {
        if self.widok_formatow == widok {
            return;
        }
        self.widok_formatow = widok;
        let wybrany = self.formaty.last().map(|&k| self.produkt(k).format.clone());
        let numer = wybrany.and_then(|w| produkty::formaty(&self.produkty).iter().position(|f| f.nazwa == w));
        self.odbitki.ogladana = numer.or(self.odbitki.ogladana);
        self.odbitki.pokaz = self.odbitki.ogladana;
        self.odbitki.cel = None;
        self.przejdz(Ekran::Format, cx);
    }

    // ---- lista

    /// Nagłówek i wiersze tabeli: format, papiery bez ramki, papiery z białą ramką.
    pub fn tabela_formatow(&self, wiersz: f32, cx: &mut Context<Self>) -> (Div, Vec<Div>) {
        let formaty = produkty::formaty(&self.produkty);
        let kolumny = produkty::kolumny(&formaty);
        let naglowek = |tekst: &'static str| {
            div().text_size(px(DROBNE)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(TEKST_DRUGI)).child(tekst)
        };
        let naglowki = div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(52.0))
            .px(px(24.0))
            .child(naglowek("Format").flex_none().w(px(NAZWA)))
            .child(komorki(&kolumny, |ramka, i, _| naglowek(if i == 0 { nazwa_grupy(ramka) } else { "" }).whitespace_nowrap()));
        let wiersze = formaty.iter().enumerate().map(|(i, f)| {
            let wybrany = f.produkty.iter().any(|p| self.formaty.contains(&p.kanal));
            let d = div()
                .flex()
                .flex_none()
                .items_center()
                .h(px(wiersz))
                .px(px(24.0))
                .child(nazwa_formatu(f, 34.0, TEKST_DRUGI).w(px(NAZWA)))
                .child(komorki(&kolumny, |ramka, _, papier| {
                    div().children(f.produkt(papier, ramka).map(|p| self.papier(p, PRZYCISK, true, cx)))
                }));
            styl::wiersz_tabeli(d, i == 0, wybrany)
        });
        (naglowki, wiersze.collect())
    }

    /// Papier na zamówienie: dotknięcie go dodaje albo usuwa. `przewijany`: leży na przewijanej
    /// liście.
    fn papier(&self, p: &Produkt, wysokosc: f32, przewijany: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let kanal = p.kanal;
        let wybrany = self.formaty.contains(&kanal);
        let nieczynny = !wybrany && self.formaty.len() == NAJWIECEJ_FORMATOW;
        self.przycisk_papieru("p", p, wysokosc, przewijany, (wybrany, nieczynny), cx).on_click(cx.listener(move |k, _, _, cx| {
            if nieczynny {
                k.zwroc_uwage(cx);
            } else {
                k.przelacz_format(kanal, cx);
            }
        }))
    }

    /// Ta sama tabela w oknie: papier dla zaznaczonych zdjęć. Szarych nie da się teraz wybrać.
    pub fn tabela_dla_zaznaczonych(&self, wybrany: Option<Kanal>, dostepne: &[Kanal], cx: &mut Context<Self>) -> Div {
        let formaty = produkty::formaty(&self.produkty);
        let kolumny = produkty::kolumny(&formaty);
        let naglowki = komorki(&kolumny, |ramka, i, _| {
            let napis = if i == 0 { nazwa_grupy(ramka) } else { "" };
            div().text_size(px(DROBNE)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(NA_ARKUSZU_DRUGI)).whitespace_nowrap().child(napis)
        });
        let wiersze = formaty.iter().map(|f| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .h(px(78.0))
                .child(nazwa_formatu(f, 30.0, NA_ARKUSZU_DRUGI).w(px(NAZWA_W_OKNIE)))
                .child(komorki(&kolumny, |ramka, _, papier| {
                    div().children(f.produkt(papier, ramka).map(|p| {
                        let (kanal, nieczynny) = (p.kanal, !dostepne.contains(&p.kanal));
                        self.przycisk_papieru("inny", p, 66.0, true, (wybrany == Some(kanal), nieczynny), cx).on_click(cx.listener(
                            move |k, _, _, cx| {
                                if !nieczynny {
                                    k.edycja.inny.kanal = Some(kanal);
                                    cx.notify();
                                }
                            },
                        ))
                    }))
                }))
        });
        div()
            .flex()
            .flex_col()
            .child(div().flex().flex_none().items_center().h(px(40.0)).child(div().flex_none().w(px(NAZWA_W_OKNIE))).child(naglowki))
            .child(
                div()
                    .id("formaty-w-oknie")
                    .max_h(px(8.0 * 78.0))
                    .overflow_y_scroll()
                    .child(div().flex().flex_col().children(wiersze)),
            )
    }

    /// Przycisk papieru z ceną.
    fn przycisk_papieru(
        &self,
        id: &str,
        p: &Produkt,
        wysokosc: f32,
        przewijany: bool,
        (wybrany, nieczynny): (bool, bool),
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let id: SharedString = format!("{id}{}", p.kanal).into();
        let skorka = styl::papier(wybrany, nieczynny, wcisniety(&id, cx));
        let po_nacisnieciu = styl::papier(wybrany, nieczynny, true).tlo;
        let kolor = skorka.kolor;
        let (kolko, obrys, ptaszek, cena) = styl::kolko_papieru(wybrany, nieczynny);
        ubierz(div().id(id.clone()), skorka)
            .relative()
            .w_full()
            .h(px(wysokosc))
            .px(px(16.0))
            .flex()
            .items_center()
            .gap(px(12.0))
            .rounded(px(styl::promien_przycisku(wysokosc)))
            .active(move |s| s.bg(po_nacisnieciu))
            .text_color(rgb(kolor))
            .whitespace_nowrap()
            .child(kolko_wyboru(wybrany, kolko, obrys, ptaszek))
            .child(div().flex_1().min_w_0().font_weight(styl::WAGA_PRZYCISKU).truncate().child(wielka_litera(&p.papier)))
            .child(div().flex_none().text_color(rgb(cena)).child(p.cena.to_string()))
            .child(miejsce(id, przewijany))
    }

    // ---- podgląd rzeczywisty

    /// Raz na klatkę: układ dla obecnego okna, rozpęd po palcu i przejazd po przycisku.
    fn klatka_odbitek(&mut self, window: &mut Window, cx: &App) {
        let okno = self.odbitki.pole.get().size;
        // Milimetr ma tyle samo fizycznych pikseli bez względu na powiększenie w Windows.
        let na_mm = PIKSELE_NA_MM / window.scale_factor();
        let wymiary: Vec<_> = produkty::formaty(&self.produkty)
            .iter()
            .map(|f| (f.produkty[0].dluzszy_mm * na_mm, f.produkty[0].krotszy_mm * na_mm))
            .collect();
        self.odbitki.tasma = Tasma::nowa(&wymiary, okno.width.into(), okno.height.into());
        if f32::from(okno.width) > 0.0
            && let Some(i) = self.odbitki.pokaz.take()
        {
            self.odbitki.przewiniecie = self.odbitki.tasma.pokaz(i, self.odbitki.przewiniecie);
        }
        let skutki = self.gesty.tik(teraz());
        self.gest_na_odbitkach(skutki);
        self.odbitki.krok_przejazdu(window, cx);
        self.odbitki.przewiniecie = self.odbitki.przewiniecie.clamp(0.0, self.odbitki.najdalej());
        if self.gesty.trwa() {
            window.request_animation_frame();
        }
    }

    /// Gesty działają tak samo jak na liście zdjęć, tylko w poziomie.
    pub fn gest_na_odbitkach(&mut self, skutki: Vec<Skutek>) {
        for s in skutki {
            match s {
                Skutek::Przewin(o) => {
                    if !self.odbitki.przewin(o) {
                        self.gesty.zatrzymaj_rozped();
                    }
                }
                Skutek::Stukniecie(Cel::Kafelek(i)) => {
                    self.odbitki.ogladana = Some(i);
                    self.odbitki.jedz(self.odbitki.tasma.pokaz(i, self.odbitki.przewiniecie));
                }
                _ => {}
            }
        }
    }

    /// Odbitki w prawdziwej wielkości i pole z papierami tej, której klient dotknął.
    pub fn podglad_rzeczywisty(&mut self, window: &mut Window, cx: &mut Context<Self>) -> (Div, Div) {
        self.klatka_odbitek(window, cx);
        let formaty = produkty::formaty(&self.produkty);
        let o = &self.odbitki;
        let znane = o.pole.get().size.width > px(0.0);
        let odbitki = formaty.iter().enumerate().filter(|_| znane).map(|(i, f)| self.odbitka(i, f));
        let docelowe = o.docelowe();
        let strzalka = |id: &'static str, dokad: f32, cx: &mut Context<Self>| {
            let przycisk = if id == "mniejsze-odbitki" {
                Przycisk::nowy(id, "Mniejsze", Wyglad::Zwykly).ikona_przed(ikony::LEWO)
            } else {
                Przycisk::nowy(id, "Większe", Wyglad::Zwykly).ikona_po(ikony::PRAWO)
            };
            let przycisk = przycisk.wysokosc(GLOWNY_PRZYCISK).klik(cx.listener(move |k, _, _, cx| {
                k.gesty.zatrzymaj_rozped();
                k.odbitki.jedz(dokad);
                cx.notify();
            }));
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .flex()
                .items_center()
                .child(div().rounded(px(PROMIEN)).shadow(cien()).child(przycisk))
        };
        let mniejsze = o.tasma.mniejsze(docelowe).map(|d| strzalka("mniejsze-odbitki", d, cx).left(px(16.0)));
        let wieksze = o.tasma.wieksze(docelowe).map(|d| strzalka("wieksze-odbitki", d, cx).right(px(16.0)));
        let pole = div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .child(self.wejscie(self.odbitki.pole.clone(), cx))
            .children(odbitki)
            .children(mniejsze)
            .children(wieksze);
        (pole, self.papiery_odbitki(o.ogladana.and_then(|i| Some((i, formaty.get(i)?))), cx))
    }

    /// Kartka papieru dokładnie takiej wielkości, jaką klient dostanie do ręki.
    fn odbitka(&self, i: usize, f: &Format) -> AnyElement {
        let miejsce = self.odbitki.tasma.odbitki[i];
        let wysokosc_okna = f32::from(self.odbitki.pole.get().size.height);
        let wystaje = miejsce.y + miejsce.wys > wysokosc_okna;
        let ogladana = self.odbitki.ogladana == Some(i);
        let pod_palcem = self.gesty.nacisniety() == Some(Cel::Kafelek(i));
        let (najnizsza, wszedzie) = f.cena();
        let cena = if wszedzie { najnizsza.to_string() } else { format!("od {najnizsza}") };
        let wybrane = f.produkty.iter().filter(|p| self.formaty.contains(&p.kanal)).map(|p| {
            let ramka = if p.biala_ramka { ", biała ramka" } else { "" };
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .h(px(44.0))
                .pl(px(12.0))
                .pr(px(18.0))
                .rounded_full()
                .bg(rgb(styl::ARKUSZ_AKCENT))
                .text_color(rgb(ARKUSZ))
                .text_size(px(DROBNE))
                .font_weight(FontWeight::SEMIBOLD)
                .whitespace_nowrap()
                .child(ikona(ikony::PTASZEK, 26.0, ARKUSZ))
                .child(format!("{}{ramka}", wielka_litera(&p.papier)))
        });
        // Nazwy wszystkich odbitek stoją na tej samej wysokości, pod przyciskami z boku.
        let tresc = div()
            .relative()
            .w_full()
            .h(px(miejsce.wys.min(wysokosc_okna - miejsce.y)))
            .pb(px(60.0))
            .flex()
            .flex_col()
            .items_center()
            .justify_end()
            .gap(px(10.0))
            .children(wybrane)
            .child(nazwa_formatu(f, 56.0, NA_ARKUSZU_DRUGI))
            .child(div().text_size(px(DUZE)).text_color(rgb(NA_ARKUSZU_DRUGI)).child(cena))
            .children(wystaje.then(|| {
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom(px(16.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(12.0))
                    .text_color(rgb(NA_ARKUSZU_DRUGI))
                    .child(ikona(ikony::DOL, 30.0, styl::ARKUSZ_AKCENT))
                    .child("Ta odbitka jest wyższa niż ekran. Dolnej części nie widać")
            }));
        let kartka = div().size_full().text_color(rgb(NA_ARKUSZU)).rounded(px(4.0)).shadow(cien()).child(tresc).with_spring(
            ("wybor-odbitki", i),
            SpringAnimation::new(ZAZNACZENIE).to(if ogladana { 1.0 } else { 0.0 }),
            move |kartka, t| {
                let tlo = if pod_palcem { rgb(ARKUSZ_WCISNIETY) } else { posredni(ARKUSZ, ARKUSZ_WYBRANY, t) };
                // Gdy krawędź grubieje, margines maleje, więc napisy stoją w miejscu.
                let krawedz = 2.0 + 3.0 * t;
                kartka.bg(tlo).border(px(krawedz)).p(px((5.0 - krawedz).max(0.0))).border_color(posredni(ARKUSZ_OBRYS, styl::RAMKA_ODBITKI, t))
            },
        );
        // Odbitki wchodzą jedna po drugiej, od najmniejszej. Widać, że to osobne kartki.
        let trwa = 300.0 + 45.0 * i as f32;
        let wejscie = Animation::new(Duration::from_millis(trwa as u64));
        div()
            .absolute()
            .left(px(miejsce.x - self.odbitki.przewiniecie.round()))
            .top(px(miejsce.y))
            .w(px(miejsce.szer))
            .h(px(miejsce.wys))
            .child(kartka)
            .with_animation(("odbitka", i), wejscie, move |d, t| {
                let t = ease_out_quint()(((t * trwa - (trwa - 300.0)) / 300.0).clamp(0.0, 1.0));
                d.opacity(t).mt(px((1.0 - t) * 60.0))
            })
            .into_any_element()
    }

    /// Papiery dotkniętej odbitki. Miejsce na nie jest zawsze, żeby odbitki nie skakały.
    fn papiery_odbitki(&self, ogladana: Option<(usize, &Format)>, cx: &mut Context<Self>) -> Div {
        let pole = div()
            .flex_none()
            .h(px(POLE_PAPIEROW))
            .px(px(32.0))
            .flex()
            .items_center();
        let Some((i, f)) = ogladana else {
            return pole
                .justify_center()
                .gap(px(16.0))
                .text_size(px(DUZE))
                .text_color(rgb(TEKST_DRUGI))
                .child(ikona(ikony::PALEC, 40.0, ZNAK))
                .child("Dotknij odbitki, a tutaj pojawi się wybór papieru");
        };
        let kolumny = produkty::kolumny(std::slice::from_ref(f));
        let papiery = komorki(&kolumny, |ramka, nr, papier| {
            div()
                .max_w(px(380.0))
                .child(
                    div()
                        .h(px(30.0))
                        .text_size(px(DROBNE))
                        .line_height(px(26.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(TEKST_DRUGI))
                        .whitespace_nowrap()
                        .child(if nr == 0 { nazwa_grupy(ramka) } else { "" }),
                )
                .children(f.produkt(papier, ramka).map(|p| self.papier(p, PRZYCISK, false, cx)))
        });
        let wejscie = Animation::new(Duration::from_millis(220)).with_easing(ease_out_quint());
        pole.child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .child(nazwa_formatu(f, 34.0, TEKST_DRUGI).w(px(NAZWA)))
                .child(papiery)
                .with_animation(("papiery", i), wejscie, |d, t| d.opacity(t).mt(px((1.0 - t) * 28.0))),
        )
    }
}
