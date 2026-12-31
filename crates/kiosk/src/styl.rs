//! Wygląd programu. Kolory, skórki wspólnych części i układ ekranów są w `panel`, a stan, dotyk
//! i dane poza nim, więc wygląd można zmienić bez ruszania działania.

mod panel;

pub use panel::*;

use gpui::{Background, BoxShadow, Rgba, linear_color_stop, linear_gradient, point, px, rgb, rgba};

/// Wygląd przycisku albo zakładki w jednym stanie.
pub struct Skorka {
    pub tlo: Background,
    pub kolor: u32,
    pub obrys: Rgba,
    pub cien: Vec<BoxShadow>,
}

impl Skorka {
    pub fn plaska(tlo: u32, kolor: u32, obrys: u32) -> Self {
        Self { tlo: rgb(tlo).into(), kolor, obrys: rgb(obrys), cien: Vec::new() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stan {
    Zwykly,
    Wcisniety,
    /// Wygląda na nieczynny, ale naciśnięcie nadal wyjaśnia, czego brakuje.
    Wylaczony,
}

/// `kolor` z kryciem w dwóch ostatnich cyfrach.
pub fn cien(kolor: u32, w_dol: f32, rozmycie: f32) -> BoxShadow {
    BoxShadow::new(px(0.0), px(w_dol), rgba(kolor).into()).blur_radius(px(rozmycie))
}

pub fn cien_wewnatrz(kolor: u32, w_dol: f32, rozmycie: f32) -> BoxShadow {
    let mut c = cien(kolor, w_dol, rozmycie).inset();
    c.offset = point(px(0.0), px(w_dol));
    c
}

/// Przejście między dwoma kolorami z kryciem.
pub fn przejscie(kat: f32, od: u32, do_: u32) -> Background {
    linear_gradient(kat, linear_color_stop(rgba(od), 0.0), linear_color_stop(rgba(do_), 1.0))
}

/// Narzędzia pod aktywnym zdjęciem. Pary to tło i znak.
pub struct Narzedzia {
    pub minus: (u32, u32),
    pub plus: (u32, u32),
    pub wcisniety: (u32, u32),
    /// Znak i napis narzędzia, które teraz nic nie zmieni.
    pub nieczynny: u32,
}

/// Karta pod zdjęciem: tło, obrys i jego grubość.
pub struct Karta {
    pub promien: f32,
    pub wybrana: (u32, u32, f32),
    /// W trybie zaznaczania.
    pub zaznaczona: (u32, u32, f32),
    pub aktywna: (u32, u32, f32),
}
