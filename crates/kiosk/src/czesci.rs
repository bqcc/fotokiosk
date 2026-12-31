//! Części wspólne dla wszystkich ekranów: przyciski, belki, podpowiedzi. Kolejne ekrany
//! powinny składać się z nich, żeby klient wszędzie widział to samo.

use crate::{
    dotyk::{Faza, Palec},
    ikony::{self, ikona},
    motyw::*,
    styl::{self, Skorka, Stan},
};
use gpui::{
    App, Bounds, BoxShadow, Canvas, ClickEvent, Div, FontWeight, Global, IntoElement, MouseButton, MouseDownEvent,
    MouseUpEvent, Pixels, PlatformInput, RenderOnce, SharedString, Stateful, TouchEvent, TouchId, TouchPhase,
    Window, canvas, div, point, prelude::*, px, rgb, rgba,
};
use rdzen::{
    Prostokat,
    naciskanie::{self, Naciskanie, Reakcja},
};
use std::{cell::RefCell, rc::Rc};

// ---- przyciski pod palcem

/// Gdzie są przyciski ostatniej klatki i który z nich naciska palec.
#[derive(Clone, Default)]
pub struct Dotykane(Rc<RefCell<StanDotykanych>>);

#[derive(Default)]
struct StanDotykanych {
    /// W kolejności rysowania: ostatni leży na wierzchu.
    przyciski: Vec<naciskanie::Przycisk<SharedString>>,
    naciskanie: Naciskanie<SharedString>,
}

impl Global for Dotykane {}

impl Dotykane {
    /// Przed każdym rysowaniem okna oraz pod pytaniem, które zasłania cały ekran.
    pub fn zapomnij_miejsca(&self) {
        self.0.borrow_mut().przyciski.clear();
    }

    /// Czy w tym miejscu leży przycisk. Palec na nim nie przewija tego, co jest pod spodem.
    pub fn jest_przycisk(&self, x: f32, y: f32) -> bool {
        self.0.borrow().przyciski.iter().any(|b| b.pole.zawiera(x, y))
    }

    /// Obsługuje palec poza listą zdjęć. Zwraca zdarzenia, które trzeba przekazać do GPUI.
    pub fn palec(&self, p: Palec, skala: f32) -> Vec<PlatformInput> {
        let stan = &mut *self.0.borrow_mut();
        let (x, y) = (p.x / skala, p.y / skala);
        let przyciski = &stan.przyciski;
        let na_wierzchu = |x, y| przyciski.iter().rev().find(|b| b.pole.zawiera(x, y));
        let reakcja = match p.faza {
            Faza::Nacisk => stan.naciskanie.nacisk(p.id, x, y, na_wierzchu(x, y).cloned(), p.pierwszy),
            Faza::Ruch => stan.naciskanie.ruch(p.id, x, y),
            Faza::Puszczenie => {
                let trzymany = stan.naciskanie.trzymany().cloned();
                match stan.naciskanie.puszczenie(p.id, x, y) {
                    // Pod palcem mogło się właśnie otworzyć pytanie, bo ktoś włożył pendrive.
                    // Puszczenie nie może wtedy na nie odpowiedzieć.
                    Reakcja::Klik { x, y } if na_wierzchu(x, y).map(|b| &b.klucz) != trzymany.as_ref() => Reakcja::Nic,
                    reakcja => reakcja,
                }
            }
            Faza::Anulowanie => stan.naciskanie.anulowanie(p.id),
        };
        let dotyk = |phase, x, y| {
            let id = TouchId(p.id.into());
            PlatformInput::Touch(TouchEvent { id, phase, position: point(px(x), px(y)), ..Default::default() })
        };
        let teraz = dotyk(
            match p.faza {
                Faza::Nacisk => TouchPhase::Started,
                Faza::Ruch => TouchPhase::Moved,
                Faza::Puszczenie => TouchPhase::Ended,
                Faza::Anulowanie => TouchPhase::Cancelled,
            },
            x,
            y,
        );
        match reakcja {
            Reakcja::Nic => Vec::new(),
            Reakcja::Obcy => vec![teraz],
            Reakcja::Oddaj { x, y } => vec![dotyk(TouchPhase::Started, x, y), teraz],
            Reakcja::Klik { x, y } => {
                let (button, position, click_count) = (MouseButton::Left, point(px(x), px(y)), 1);
                vec![
                    PlatformInput::MouseDown(MouseDownEvent { button, position, click_count, ..Default::default() }),
                    PlatformInput::MouseUp(MouseUpEvent { button, position, click_count, ..Default::default() }),
                ]
            }
        }
    }
}

pub fn wcisniety(id: &SharedString, cx: &App) -> bool {
    cx.global::<Dotykane>().0.borrow().naciskanie.wcisniety() == Some(id)
}

/// Niewidoczna warstwa, która zgłasza miejsce przycisku. Bez niej przycisk nie reaguje na palec
/// od razu, tylko po puszczeniu. `przewijany`: leży na przewijanej liście.
pub fn miejsce(id: SharedString, przewijany: bool) -> Canvas<()> {
    let zglos = move |b: Bounds<Pixels>, window: &mut Window, cx: &mut App| {
        let b = b.intersect(&window.content_mask().bounds);
        let pole = Prostokat {
            x: b.origin.x.into(),
            y: b.origin.y.into(),
            szer: b.size.width.into(),
            wys: b.size.height.into(),
        };
        let przycisk = naciskanie::Przycisk { klucz: id, pole, przewijany };
        cx.global::<Dotykane>().0.borrow_mut().przyciski.push(przycisk);
    };
    canvas(zglos, |_, _, _, _| {}).absolute().inset_0()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wyglad {
    /// Zwykły przycisk na ekranie.
    Zwykly,
    /// Zwykły przycisk w oknie z pytaniem.
    Arkusz,
    /// Jeden na ekranie: prowadzi do następnego kroku.
    Dalej,
    /// Kasuje coś, czego nie da się odzyskać.
    Grozny,
    /// Najważniejszy na ekranie bez „Dalej”.
    Glowny,
    /// Zwykły przycisk na pasku trybu zaznaczania.
    NaZaznaczaniu,
}

type Klik = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Przycisk {
    id: SharedString,
    napis: SharedString,
    wyglad: Wyglad,
    przed: Option<&'static str>,
    po: Option<&'static str>,
    wysokosc: f32,
    szerokosc: Option<f32>,
    pismo: Option<f32>,
    rozciagniety: bool,
    wylaczony: bool,
    klik: Option<Klik>,
}

impl Przycisk {
    pub fn nowy(id: impl Into<SharedString>, napis: impl Into<SharedString>, wyglad: Wyglad) -> Self {
        let zwykly = matches!(wyglad, Wyglad::Zwykly | Wyglad::Arkusz | Wyglad::NaZaznaczaniu);
        Self {
            id: id.into(),
            napis: napis.into(),
            wyglad,
            przed: None,
            po: None,
            wysokosc: if zwykly { PRZYCISK } else { GLOWNY_PRZYCISK },
            szerokosc: None,
            pismo: None,
            rozciagniety: false,
            wylaczony: false,
            klik: None,
        }
    }

    pub fn ikona_przed(mut self, ikona: &'static str) -> Self {
        self.przed = Some(ikona);
        self
    }

    pub fn ikona_po(mut self, ikona: &'static str) -> Self {
        self.po = Some(ikona);
        self
    }

    pub fn wysokosc(mut self, wysokosc: f32) -> Self {
        self.wysokosc = wysokosc;
        self
    }

    pub fn szerokosc(mut self, szerokosc: f32) -> Self {
        self.szerokosc = Some(szerokosc);
        self
    }

    /// Inna wielkość napisu niż zwykle.
    pub fn pismo(mut self, wielkosc: f32) -> Self {
        self.pismo = Some(wielkosc);
        self
    }

    /// Zajmuje całe wolne miejsce w wierszu, po równo z sąsiadami.
    pub fn rozciagniety(mut self) -> Self {
        self.rozciagniety = true;
        self
    }

    /// Wygląda na nieczynny. Kliknięcie nadal działa, żeby ekran mógł wyjaśnić, czego brakuje.
    pub fn wylaczony(mut self, wylaczony: bool) -> Self {
        self.wylaczony = wylaczony;
        self
    }

    pub fn klik(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.klik = Some(Box::new(f));
        self
    }
}

impl RenderOnce for Przycisk {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let stan = match (self.wylaczony, wcisniety(&self.id, cx)) {
            (true, _) => Stan::Wylaczony,
            (_, true) => Stan::Wcisniety,
            _ => Stan::Zwykly,
        };
        let skorka = styl::przycisk(self.wyglad, stan);
        let pod_palcem = styl::przycisk(self.wyglad, if self.wylaczony { stan } else { Stan::Wcisniety }).tlo;
        let kolor = skorka.kolor;
        let duzy = !matches!(self.wyglad, Wyglad::Zwykly | Wyglad::Arkusz | Wyglad::NaZaznaczaniu);
        let bez_napisu = self.napis.is_empty();
        ubierz(div().id(self.id.clone()), skorka)
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .gap(px(14.0))
            .h(px(self.wysokosc))
            .px(px(if bez_napisu { 0.0 } else if duzy { 36.0 } else { 28.0 }))
            .when_some(self.szerokosc, |d, s| d.w(px(s)).px(px(8.0)))
            .when(self.rozciagniety, |d| d.flex_1().min_w_0().px(px(16.0)))
            .rounded(px(styl::promien_przycisku(self.wysokosc)))
            .active(move |s| s.bg(pod_palcem))
            .text_size(px(self.pismo.unwrap_or(if duzy { DUZE } else { TRESC })))
            .font_weight(styl::WAGA_PRZYCISKU)
            .whitespace_nowrap()
            .children(self.przed.map(|i| ikona(i, 30.0, kolor)))
            .when(!bez_napisu, |d| d.child(self.napis))
            .children(self.po.map(|i| ikona(i, 32.0, kolor)))
            .child(miejsce(self.id, false))
            .when_some(self.klik, |d, klik| d.on_click(klik))
    }
}

/// Tło, obrys, cień i kolor napisu.
pub fn ubierz<E: Styled>(d: E, s: Skorka) -> E {
    let d = d.border_2().border_color(s.obrys).bg(s.tlo).text_color(rgb(s.kolor));
    if s.cien.is_empty() { d } else { d.shadow(s.cien) }
}

/// Jedna z możliwości, z których wybrana jest dokładnie jedna. Stoi obok pozostałych w
/// `styl::grupa`.
pub fn zakladka(
    id: impl Into<SharedString>,
    znak: Option<&'static str>,
    napis: impl Into<SharedString>,
    wybrana: bool,
    cx: &App,
) -> Stateful<Div> {
    let id = id.into();
    let skorka = styl::zakladka(wybrana, wcisniety(&id, cx));
    let pod_palcem = styl::zakladka(wybrana, true).tlo;
    let kolor = skorka.kolor;
    ubierz(div().id(id.clone()), skorka)
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(12.0))
        .h(px(styl::ZAKLADKA))
        .px(px(24.0))
        .rounded(px(styl::promien_przycisku(styl::ZAKLADKA)))
        .when(!wybrana, |d| d.active(move |s| s.bg(pod_palcem)))
        .text_size(px(TRESC))
        .font_weight(styl::WAGA_PRZYCISKU)
        .whitespace_nowrap()
        .children(znak.map(|z| ikona(z, 28.0, kolor)))
        .child(napis.into())
        .child(miejsce(id, false))
}

// ---- układ ekranu

/// Co klient może teraz zrobić. `uwaga`: właśnie nacisnął nieczynny przycisk.
pub fn podpowiedz(znak: &'static str, tekst: impl Into<SharedString>, uwaga: bool) -> Div {
    let kolor = if uwaga { UWAGA_TEKST } else { TEKST };
    div()
        .min_w_0()
        .flex()
        .items_center()
        .gap(px(16.0))
        .px(px(20.0))
        .py(px(14.0))
        .rounded(px(PROMIEN))
        .when(uwaga, |d| d.bg(rgb(UWAGA)).font_weight(FontWeight::SEMIBOLD))
        .text_size(px(TRESC))
        .text_color(rgb(kolor))
        .child(ikona(znak, 34.0, if uwaga { UWAGA_TEKST } else { ZNAK }))
        .child(div().min_w_0().line_height(px(30.0)).child(tekst.into()))
}

/// Coś jest nie tak, ale można pracować dalej.
pub fn ostrzezenie(tekst: impl Into<SharedString>) -> Div {
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(16.0))
        .px(px(24.0))
        .py(px(12.0))
        .rounded(px(PROMIEN))
        .bg(rgb(UWAGA))
        .text_color(rgb(UWAGA_TEKST))
        .text_size(px(TRESC))
        .child(ikona(ikony::UWAGA, 32.0, UWAGA_TEKST))
        .child(div().min_w_0().child(tekst.into()))
}

/// Miękki cień odbitek. Nie używać na przewijanej liście zdjęć.
pub fn cien() -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: rgba(CIEN).into(),
        offset: point(px(0.0), px(6.0)),
        blur_radius: px(18.0),
        spread_radius: px(0.0),
        inset: false,
    }]
}

/// Znak w kolorowym kole.
pub fn kolo(znak: &'static str, srednica: f32, tlo: u32, kolor: u32) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(srednica))
        .rounded_full()
        .bg(rgb(tlo))
        .child(ikona(znak, (srednica * 0.54).round(), kolor))
}

/// Ptaszek w kółku: pełny, gdy wybrane, pusty, gdy można wybrać. Czytelny także bez kolorów.
pub fn kolko_wyboru(wybrany: bool, tlo: u32, obrys: u32, ptaszek: u32) -> Div {
    div()
        .flex_none()
        .size(px(34.0))
        .rounded_full()
        .border_2()
        .border_color(rgb(obrys))
        .bg(rgb(tlo))
        .flex()
        .items_center()
        .justify_center()
        .children(wybrany.then(|| ikona(ikony::PTASZEK, 24.0, ptaszek)))
}
