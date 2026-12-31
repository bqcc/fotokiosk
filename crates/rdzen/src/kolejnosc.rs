//! W jakiej kolejności widać zdjęcia: wg nazw plików, wg dat albo wg rozmiaru plików.

use crate::{foldery::klucz_nazwy, wybor::ZdjecieId};
use std::{cmp::Ordering, ffi::OsStr, path::Path};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wedlug {
    Data,
    Nazwa,
    /// Wielkość pliku, a nie wymiary zdjęcia.
    Rozmiar,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kolejnosc {
    pub wedlug: Wedlug,
    /// Od najnowszych, od Z do A, od największych.
    pub malejaco: bool,
}

impl Kolejnosc {
    pub const NAJNOWSZE: Self = Self { wedlug: Wedlug::Data, malejaco: true };
    pub const NAZWY: Self = Self { wedlug: Wedlug::Nazwa, malejaco: false };

    /// `plik` podaje ścieżkę, datę i rozmiar zdjęcia. Zdjęcia, których nie rozróżnia wybrana
    /// cecha, idą po ścieżkach, więc kolejność jest zawsze taka sama.
    pub fn uloz<'a, D: Ord>(self, zdjecia: &mut Vec<ZdjecieId>, plik: impl Fn(ZdjecieId) -> (&'a Path, D, u64)) {
        let kierunek = |o: Ordering| if self.malejaco { o.reverse() } else { o };
        let sciezki = |a, b| plik(a).0.cmp(plik(b).0);
        match self.wedlug {
            Wedlug::Data => zdjecia.sort_by(|&a, &b| kierunek(plik(a).1.cmp(&plik(b).1)).then_with(|| sciezki(a, b))),
            Wedlug::Rozmiar => zdjecia.sort_by(|&a, &b| kierunek(plik(a).2.cmp(&plik(b).2)).then_with(|| sciezki(a, b))),
            Wedlug::Nazwa => {
                let nazwa = |id| klucz_nazwy(plik(id).0.file_name().unwrap_or(OsStr::new("")));
                let mut z_nazwami: Vec<_> = zdjecia.iter().map(|&id| (nazwa(id), id)).collect();
                z_nazwami.sort_by(|a, b| kierunek(a.0.cmp(&b.0)).then_with(|| sciezki(a.1, b.1)));
                *zdjecia = z_nazwami.into_iter().map(|(_, id)| id).collect();
            }
        }
    }
}

/// „3,4 MB” albo „250 KB”.
pub fn rozmiar_pliku(bajty: u64) -> String {
    let mb = bajty as f64 / f64::from(1 << 20);
    if mb < 1.0 { format!("{} KB", bajty.div_ceil(1024)) } else { format!("{mb:.1} MB").replace('.', ",") }
}

#[cfg(test)]
mod testy {
    use super::*;

    const PLIKI: [(&str, u32, u64); 5] = [
        ("b/IMG_100.jpg", 3, 500),
        ("a/IMG_20.jpg", 5, 900),
        ("a/Żaba.jpg", 1, 500),
        ("c/img_20.jpg", 5, 100),
        ("a/IMG_3.jpg", 4, 700),
    ];

    fn uloz(wedlug: Wedlug, malejaco: bool) -> Vec<ZdjecieId> {
        let mut zdjecia = (0..5).collect();
        let plik = |id| {
            let (sciezka, data, rozmiar) = PLIKI[id as usize];
            (Path::new(sciezka), data, rozmiar)
        };
        Kolejnosc { wedlug, malejaco }.uloz(&mut zdjecia, plik);
        zdjecia
    }

    #[test]
    fn w_obie_strony_a_remisy_zawsze_po_sciezkach() {
        assert_eq!(uloz(Wedlug::Data, true), [1, 3, 4, 0, 2]);
        assert_eq!(uloz(Wedlug::Data, false), [2, 0, 4, 1, 3]);
        assert_eq!(uloz(Wedlug::Rozmiar, true), [1, 4, 2, 0, 3]);
        assert_eq!(uloz(Wedlug::Rozmiar, false), [3, 2, 0, 4, 1]);
        // Jak w Eksploratorze: 3 przed 20, a foldery nie mają znaczenia.
        assert_eq!(uloz(Wedlug::Nazwa, false), [4, 1, 3, 0, 2]);
        assert_eq!(uloz(Wedlug::Nazwa, true), [2, 0, 3, 1, 4]);
    }

    #[test]
    fn rozmiar_dla_czlowieka() {
        assert_eq!([0, 1, 250 * 1024, 1 << 20, 3_565_158].map(rozmiar_pliku), ["0 KB", "1 KB", "250 KB", "1,0 MB", "3,4 MB"]);
    }
}
