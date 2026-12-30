//! Części wspólne dla wszystkich ekranów: przyciski, belki, podpowiedzi. Kolejne ekrany
//! powinny składać się z nich, żeby klient wszędzie widział to samo.

use crate::{
    dotyk::{Faza, Palec},
    ikony::{self, ikona},
    motyw::*,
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

#[derive(Clone, Copy, PartialEq)]
pub enum Wyglad {
    /// Biały z obrysem.
    Zwykly,
    /// Jeden na ekranie: prowadzi do następnego kroku.
    Dalej,
    /// Kasuje coś, czego nie da się odzyskać.
    Grozny,
    /// Niebieski, jedyny na ekranie bez zielonego.
    Glowny,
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
    rozciagniety: bool,
    wylaczony: bool,
    klik: Option<Klik>,
}

impl Przycisk {
    pub fn nowy(id: impl Into<SharedString>, napis: impl Into<SharedString>, wyglad: Wyglad) -> Self {
        Self {
            id: id.into(),
            napis: napis.into(),
            wyglad,
            przed: None,
            po: None,
            wysokosc: if wyglad == Wyglad::Zwykly { PRZYCISK } else { GLOWNY_PRZYCISK },
            szerokosc: None,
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
        let (tlo, pod_palcem, kolor, obrys) = match self.wyglad {
            _ if self.wylaczony => (WYLACZONY, WYLACZONY, WYLACZONY_TEKST, WYLACZONY),
            Wyglad::Zwykly => (POWIERZCHNIA, WCISNIETY, TEKST, OBRYS),
            Wyglad::Dalej => (ZIELONY, ZIELONY_WCISNIETY, POWIERZCHNIA, ZIELONY),
            Wyglad::Grozny => (CZERWONY, CZERWONY_WCISNIETY, POWIERZCHNIA, CZERWONY),
            Wyglad::Glowny => (NIEBIESKI, NIEBIESKI_WCISNIETY, POWIERZCHNIA, NIEBIESKI),
        };
        let tlo = if wcisniety(&self.id, cx) { pod_palcem } else { tlo };
        let duzy = self.wyglad != Wyglad::Zwykly;
        let bez_napisu = self.napis.is_empty();
        div()
            .id(self.id.clone())
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .gap(px(14.0))
            .h(px(self.wysokosc))
            .px(px(if bez_napisu { 0.0 } else if duzy { 36.0 } else { 28.0 }))
            .when_some(self.szerokosc, |d, s| d.w(px(s)))
            .when(self.rozciagniety, |d| d.flex_1().min_w_0().px(px(16.0)))
            .rounded(px(PROMIEN))
            .border_2()
            .border_color(rgb(obrys))
            .bg(rgb(tlo))
            .active(move |s| s.bg(rgb(pod_palcem)))
            .text_color(rgb(kolor))
            .text_size(px(if duzy { DUZE } else { TRESC }))
            .font_weight(FontWeight::SEMIBOLD)
            .whitespace_nowrap()
            .children(self.przed.map(|i| ikona(i, 30.0, kolor)))
            .when(!bez_napisu, |d| d.child(self.napis))
            .children(self.po.map(|i| ikona(i, 32.0, kolor)))
            .child(miejsce(self.id, false))
            .when_some(self.klik, |d, klik| d.on_click(klik))
    }
}

/// Jedna z możliwości, z których wybrana jest dokładnie jedna. Stoi obok pozostałych w [`grupa`].
pub fn zakladka(
    id: impl Into<SharedString>,
    znak: Option<&'static str>,
    napis: impl Into<SharedString>,
    wybrana: bool,
    cx: &App,
) -> Stateful<Div> {
    let id = id.into();
    let kolor = if wybrana { POWIERZCHNIA } else { TEKST };
    let tlo = match (wybrana, wcisniety(&id, cx)) {
        (true, _) => NIEBIESKI,
        (false, true) => WCISNIETY,
        (false, false) => POWIERZCHNIA,
    };
    div()
        .id(id.clone())
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(12.0))
        .h(px(64.0))
        .px(px(24.0))
        .rounded(px(PROMIEN - 4.0))
        .bg(rgb(tlo))
        .when(!wybrana, |d| d.active(|s| s.bg(rgb(WCISNIETY))))
        .text_color(rgb(kolor))
        .text_size(px(TRESC))
        .font_weight(FontWeight::SEMIBOLD)
        .whitespace_nowrap()
        .children(znak.map(|z| ikona(z, 28.0, kolor)))
        .child(napis.into())
        .child(miejsce(id, false))
}

/// Wspólny obrys zakładek: widać, że należą do siebie i że wybiera się jedną.
pub fn grupa() -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(4.0))
        .p(px(2.0))
        .rounded(px(PROMIEN))
        .border_2()
        .border_color(rgb(OBRYS))
        .bg(rgb(POWIERZCHNIA))
}

// ---- układ ekranu

pub fn gorna_belka() -> Div {
    belka().h(px(GORNA_BELKA)).border_b_1()
}

pub fn dolna_belka() -> Div {
    belka().h(px(DOLNA_BELKA)).border_t_1()
}

fn belka() -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(24.0))
        .px(px(MARGINES))
        .bg(rgb(POWIERZCHNIA))
        .border_color(rgb(LINIA))
}

/// Górna belka z wolnym środkiem. Obie strony są równe, więc środek jest zawsze w tym samym miejscu.
pub fn belka_ze_srodkiem(lewa: Div, prawa: Div) -> Div {
    let strona = |d: Div| d.flex_1().min_w_0().flex().items_center().gap(px(24.0));
    gorna_belka()
        .child(strona(lewa))
        .child(div().flex_none().w(px(MIEJSCE_TRYBU_LATWEGO)))
        .child(strona(prawa).justify_end())
}

/// Tytuł ekranu i pod nim, na którym kroku jest klient.
pub fn tytul_ekranu(tytul: &'static str, krok: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_none()
        .child(div().text_size(px(NAGLOWEK)).line_height(px(40.0)).font_weight(FontWeight::BOLD).child(tytul))
        .child(
            div().text_size(px(DROBNE)).line_height(px(28.0)).text_color(rgb(TEKST_DRUGI)).child(krok.into()),
        )
}

/// Co klient może teraz zrobić. `uwaga`: właśnie nacisnął nieczynny przycisk.
pub fn podpowiedz(znak: &'static str, tekst: impl Into<SharedString>, uwaga: bool) -> Div {
    let kolor = if uwaga { UWAGA_TEKST } else { TEKST_DRUGI };
    div()
        .flex_1()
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
        .child(ikona(znak, 34.0, if uwaga { UWAGA_TEKST } else { NIEBIESKI }))
        .child(div().min_w_0().line_height(px(30.0)).child(tekst.into()))
}

/// Pasek nad listą zdjęć: coś jest nie tak, ale można pracować dalej.
pub fn ostrzezenie(tekst: impl Into<SharedString>) -> Div {
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(16.0))
        .px(px(MARGINES))
        .py(px(12.0))
        .bg(rgb(UWAGA))
        .text_color(rgb(UWAGA_TEKST))
        .text_size(px(TRESC))
        .child(ikona(ikony::UWAGA, 32.0, UWAGA_TEKST))
        .child(div().min_w_0().child(tekst.into()))
}

/// Miękki cień tego, co leży na ekranie. Nie używać na przewijanej liście zdjęć.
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
