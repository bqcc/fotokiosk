//! Krok 1: wybór formatu i papieru. Ten sam wybór w dwóch widokach: lista z cenami albo
//! odbitki narysowane w prawdziwej wielkości.

use crate::{
    aplikacja::{Ekran, Kiosk, Okno},
    czesci::*,
    dotyk::teraz,
    ikony::{self, ikona},
    motyw::*,
};
use gpui::{
    Animation, AnimationExt, AnyElement, App, Bounds, Context, Div, FontWeight, Pixels, Rgba, SharedString,
    SpringAnimation, SpringConfig, SpringState, Stateful, Window, div, ease_out_quint, prelude::*, px, rgb,
};
use rdzen::{
    gesty::{Cel, Skutek},
    produkty::{self, Format, Produkt},
    tasma::{PIKSELE_NA_MM, Tasma},
    wybor::NAJWIECEJ_FORMATOW,
};
use std::{cell::Cell, rc::Rc, time::Duration};

/// Kolumna z nazwą formatu.
const NAZWA: f32 = 190.0;
const ODSTEP_KOLUMN: f32 = 12.0;
/// Między papierami bez ramki i z ramką.
const ODSTEP_GRUP: f32 = 36.0;
const WIERSZ: f32 = 96.0;
/// Pole z papierami pod odbitkami. Nad nim ma zostać tyle miejsca, żeby zmieściły się odbitki
/// do 21x30, więc nie powiększać bez sprawdzenia testów w `tasma.rs`.
const POLE_PAPIEROW: f32 = 118.0;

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
    ogladana: Option<usize>,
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

fn wielka_litera(tekst: &str) -> String {
    let mut znaki = tekst.chars();
    znaki.next().map(|c| c.to_uppercase().chain(znaki).collect()).unwrap_or_default()
}

fn nazwa_grupy(biala_ramka: bool) -> &'static str {
    if biala_ramka { "Z białą ramką" } else { "Bez ramki" }
}

/// Kolor w `t` drogi między dwoma.
fn posredni(a: u32, b: u32, t: f32) -> Rgba {
    let (a, b, t) = (rgb(a), rgb(b), t.clamp(0.0, 1.0));
    let k = |a: f32, b: f32| a + (b - a) * t;
    Rgba { r: k(a.r, b.r), g: k(a.g, b.g), b: k(a.b, b.b), a: 1.0 }
}

fn nazwa_formatu(f: &Format, rozmiar: f32) -> Div {
    // Segoe UI ma linię 1,33 wielkości pisma, z czego 0,25 pod literami. Wyrównanie z GPUI
    // stawia mniejszy napis za nisko, więc podnosimy go sami.
    let napis = |rozmiar: f32| div().text_size(px(rozmiar)).line_height(px((rozmiar * 1.33).round()));
    let cm = || napis(TRESC).mb(px(((rozmiar - TRESC) * 0.25).round())).text_color(rgb(TEKST_DRUGI)).child("cm");
    div()
        .flex()
        .flex_none()
        .items_end()
        .gap(px(8.0))
        .child(napis(rozmiar).font_weight(FontWeight::BOLD).child(f.nazwa.to_string()))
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
    pub fn wybor_formatu(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let rzeczywisty = self.widok_formatow == WidokFormatow::Rzeczywisty;
        let tresc = if rzeczywisty { self.podglad_rzeczywisty(window, cx) } else { self.lista_formatow(cx) };
        let widok = |id: &'static str, znak, napis: &'static str, w: WidokFormatow, cx: &mut Context<Self>| {
            zakladka(id, Some(znak), napis, self.widok_formatow == w, cx)
                .on_click(cx.listener(move |k, _, _, cx| k.ustaw_widok_formatow(w, cx)))
        };
        let zakladki = grupa()
            .child(widok("widok-lista", ikony::LISTA, "Lista", WidokFormatow::Lista, cx))
            .child(widok("widok-rzeczywisty", ikony::LINIJKA, "Podgląd rzeczywisty", WidokFormatow::Rzeczywisty, cx));

        let ile = self.formaty.len();
        let wybrane: Vec<_> = self.formaty.iter().map(|&k| self.produkt(k).nazwa()).collect();
        let (znak, wskazowka) = match ile {
            0 if rzeczywisty && self.odbitki.ogladana.is_some() => (ikony::PALEC, "Teraz wybierz papier".to_string()),
            0 if rzeczywisty => (ikony::PALEC, "To prawdziwa wielkość odbitek. Dotknij tej, którą chcesz".to_string()),
            0 => (ikony::PALEC, "Dotknij papieru, na którym chcesz mieć zdjęcia. Możesz wybrać do trzech".into()),
            NAJWIECEJ_FORMATOW => {
                (ikony::PTASZEK, format!("{}. To już trzy. Żeby zmienić, odznacz jeden", wybrane.join("  +  ")))
            }
            _ => (ikony::PTASZEK, wybrane.join("  +  ")),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(belka_ze_srodkiem(
                div().child(tytul_ekranu("Wybierz format i papier", format!("Krok 1 z 3, {}", self.ile_zdjec()))),
                div().child(zakladki),
            ))
            .children(self.klopot_z_nosnikiem().map(ostrzezenie))
            .child(tresc)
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
                                    k.przejdz(Ekran::Zdjecia, cx);
                                }
                            })),
                    ),
            )
            .into_any_element()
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

    fn lista_formatow(&self, cx: &mut Context<Self>) -> AnyElement {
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
            .mt(px(8.0))
            .px(px(24.0))
            .child(naglowek("Format").flex_none().w(px(NAZWA)))
            .child(komorki(&kolumny, |ramka, i, _| naglowek(if i == 0 { nazwa_grupy(ramka) } else { "" }).whitespace_nowrap()));
        let ile = formaty.len();
        let wiersze = formaty.iter().enumerate().map(|(i, f)| {
            let wybrany = f.produkty.iter().any(|p| self.formaty.contains(&p.kanal));
            div()
                .flex()
                .flex_none()
                .items_center()
                .h(px(WIERSZ))
                .px(px(24.0))
                .when(i > 0, |d| d.border_t_1().border_color(rgb(LINIA)))
                .when(wybrany, |d| d.bg(rgb(NIEBIESKI_JASNY)))
                .when(i == 0, |d| d.rounded_t(px(PROMIEN_KARTY - 1.0)))
                .when(i + 1 == ile, |d| d.rounded_b(px(PROMIEN_KARTY - 1.0)))
                .child(nazwa_formatu(f, 34.0).w(px(NAZWA)))
                .child(komorki(&kolumny, |ramka, _, papier| {
                    div().children(f.produkt(papier, ramka).map(|p| self.papier(p, true, cx)))
                }))
        });
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .px(px(MARGINES))
            .child(naglowki)
            .child(
                div().id("formaty").flex_1().min_h_0().overflow_y_scroll().child(
                    div()
                        .flex()
                        .flex_col()
                        .mb(px(24.0))
                        .rounded(px(PROMIEN_KARTY))
                        .border_1()
                        .border_color(rgb(LINIA))
                        .bg(rgb(POWIERZCHNIA))
                        .children(wiersze),
                ),
            )
            .into_any_element()
    }

    /// Przycisk papieru z ceną. `przewijany`: leży na przewijanej liście.
    fn papier(&self, p: &Produkt, przewijany: bool, cx: &mut Context<Self>) -> Stateful<Div> {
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
            .w_full()
            .h(px(PRZYCISK))
            .px(px(16.0))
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
                div().flex_1().min_w_0().font_weight(FontWeight::SEMIBOLD).truncate().child(wielka_litera(&p.papier)),
            )
            .child(div().flex_none().text_color(rgb(drugi)).child(p.cena.to_string()))
            .child(miejsce(id, przewijany))
            .on_click(cx.listener(move |k, _, _, cx| {
                if nieczynny {
                    k.zwroc_uwage(cx);
                } else {
                    k.przelacz_format(kanal, cx);
                }
            }))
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

    fn podglad_rzeczywisty(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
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
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_hidden()
                    .child(self.wejscie(self.odbitki.pole.clone(), cx))
                    .children(odbitki)
                    .children(mniejsze)
                    .children(wieksze),
            )
            .child(self.papiery_odbitki(o.ogladana.and_then(|i| Some((i, formaty.get(i)?))), cx))
            .into_any_element()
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
                .bg(rgb(NIEBIESKI))
                .text_color(rgb(POWIERZCHNIA))
                .text_size(px(DROBNE))
                .font_weight(FontWeight::SEMIBOLD)
                .whitespace_nowrap()
                .child(ikona(ikony::PTASZEK, 26.0, POWIERZCHNIA))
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
            .child(nazwa_formatu(f, 56.0))
            .child(div().text_size(px(DUZE)).text_color(rgb(TEKST_DRUGI)).child(cena))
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
                    .text_color(rgb(TEKST_DRUGI))
                    .child(ikona(ikony::DOL, 30.0, NIEBIESKI))
                    .child("Ta odbitka jest wyższa niż ekran. Dolnej części nie widać")
            }));
        let kartka = div().size_full().rounded(px(4.0)).shadow(cien()).child(tresc).with_spring(
            ("wybor-odbitki", i),
            SpringAnimation::new(ZAZNACZENIE).to(if ogladana { 1.0 } else { 0.0 }),
            move |kartka, t| {
                let tlo = if pod_palcem { rgb(WCISNIETY) } else { posredni(POWIERZCHNIA, NIEBIESKI_JASNY, t) };
                // Gdy krawędź grubieje, margines maleje, więc napisy stoją w miejscu.
                let krawedz = 2.0 + 3.0 * t;
                kartka.bg(tlo).border(px(krawedz)).p(px((5.0 - krawedz).max(0.0))).border_color(posredni(OBRYS, NIEBIESKI, t))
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
            .px(px(MARGINES))
            .flex()
            .items_center()
            .overflow_hidden()
            .bg(rgb(POWIERZCHNIA))
            .border_t_1()
            .border_color(rgb(LINIA));
        let Some((i, f)) = ogladana else {
            return pole
                .justify_center()
                .gap(px(16.0))
                .text_size(px(DUZE))
                .text_color(rgb(TEKST_DRUGI))
                .child(ikona(ikony::PALEC, 40.0, NIEBIESKI))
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
                .children(f.produkt(papier, ramka).map(|p| self.papier(p, false, cx)))
        });
        let wejscie = Animation::new(Duration::from_millis(220)).with_easing(ease_out_quint());
        pole.child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .child(nazwa_formatu(f, 34.0).w(px(NAZWA)))
                .child(papiery)
                .with_animation(("papiery", i), wejscie, |d, t| d.opacity(t).mt(px((1.0 - t) * 28.0))),
        )
    }
}
