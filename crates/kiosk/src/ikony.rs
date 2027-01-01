//! Znaki i obrazki zaszyte w programie. Wszystkie znaki mają tę samą siatkę 24x24 i zaokrąglone
//! linie, a kolor dostają dopiero na ekranie.

use gpui::{AssetSource, Result, SharedString, Svg, prelude::*, px, rgb, svg};
use std::{
    borrow::Cow,
};

macro_rules! ikony {
    ($($(#[$opis:meta])* $nazwa:ident = $plik:literal;)*) => {
        $($(#[$opis])* pub const $nazwa: &str = $plik;)*
        const PLIKI: &[(&str, &[u8])] = &[$(($plik, include_bytes!(concat!("../ikony/", $plik)))),*];
    };
}

ikony! {
    PENDRIVE = "pendrive.svg";
    KARTA = "karta.svg";
    DYSK = "dysk.svg";
    PLYTA = "plyta.svg";
    TELEFON = "telefon.svg";
    FOLDER = "folder.svg";
    PRAWO = "prawo.svg";
    LEWO = "lewo.svg";
    /// Między miejscami na ścieżce folderów.
    WGLAB = "wglab.svg";
    GORA = "gora.svg";
    DOL = "dol.svg";
    PTASZEK = "ptaszek.svg";
    KRZYZYK = "krzyzyk.svg";
    KOSZ = "kosz.svg";
    MINUS = "minus.svg";
    PLUS = "plus.svg";
    LUPA_PLUS = "lupa-plus.svg";
    LUPA_MINUS = "lupa-minus.svg";
    KALENDARZ = "kalendarz.svg";
    ZEGAR = "zegar.svg";
    UWAGA = "uwaga.svg";
    INFORMACJA = "informacja.svg";
    ZEPSUTE = "zepsute.svg";
    ZDJECIA = "zdjecia.svg";
    PALEC = "palec.svg";
    RUCH = "ruch.svg";
    WYJSCIE = "wyjscie.svg";
    LISTA = "lista.svg";
    LINIJKA = "linijka.svg";
    /// Kolumna z boku ekranu.
    SCHOWAJ = "schowaj.svg";
    POKAZ = "pokaz.svg";
    PELNY_EKRAN = "pelny-ekran.svg";
    OBROT = "obrot.svg";
    PELNY_KADR = "pelny-kadr.svg";
    /// Kadr bez zachowania proporcji papieru.
    PRZYTNIJ = "przytnij.svg";
    /// Odbicie zdjęcia w lustrze.
    ODBIJ_POZIOMO = "odbij-poziomo.svg";
    ODBIJ_PIONOWO = "odbij-pionowo.svg";
    /// Kadr z powrotem taki jak na początku.
    RESET = "reset.svg";
    FILTR = "filtr.svg";
    /// Więcej możliwości.
    KROPKI = "kropki.svg";
    DRUKUJ = "drukuj.svg";
    DUPLIKAT = "duplikat.svg";
    SORTUJ = "sortuj.svg";
    NAZWA = "nazwa.svg";
    ROZMIAR = "rozmiar.svg";
    ZAZNACZ = "zaznacz.svg";
    /// Od jednego zdjęcia do drugiego.
    ZAKRES = "zakres.svg";
    EDYTUJ = "edytuj.svg";
    /// Kasowanie ostatniego znaku.
    COFNIJ = "cofnij.svg";
    SHIFT = "shift.svg";
    /// Wybór grupy zdjęć z telefonu, a niżej znaki tych grup.
    GRUPY = "grupy.svg";
    APARAT = "aparat.svg";
    WHATSAPP = "whatsapp.svg";
    MESSENGER = "messenger.svg";
    POBRANE = "pobrane.svg";
    ZRZUTY = "zrzuty.svg";
    FACEBOOK = "facebook.svg";
    INSTAGRAM = "instagram.svg";
    SNAPCHAT = "snapchat.svg";
    TELEGRAM = "telegram.svg";
    SIGNAL = "signal.svg";
    VIBER = "viber.svg";
    BLUETOOTH = "bluetooth.svg";
}

pub struct Zasoby;

impl AssetSource for Zasoby {
    fn load(&self, sciezka: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(PLIKI.iter().find(|(nazwa, _)| *nazwa == sciezka).map(|(_, dane)| Cow::Borrowed(*dane)))
    }

    fn list(&self, _: &str) -> Result<Vec<SharedString>> {
        Ok(PLIKI.iter().map(|(nazwa, _)| SharedString::from(*nazwa)).collect())
    }
}

pub fn ikona(nazwa: &'static str, bok: f32, kolor: u32) -> Svg {
    svg().path(nazwa).flex_none().size(px(bok)).text_color(rgb(kolor))
}
