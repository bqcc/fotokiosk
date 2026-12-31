//! Wielkości pisma i wymiary. Kolory są w `styl/panel.rs`, a testy na dole pilnują, żeby
//! napisy były na nich czytelne.
//!
//! Kolor nigdy nie jest jedyną wskazówką, zawsze towarzyszy mu znak albo napis.

pub use crate::styl::{
    ARKUSZ, ARKUSZ_LINIA, ARKUSZ_OBRYS, ARKUSZ_WCISNIETY, ARKUSZ_WYBRANY, CZCIONKA, CZERWONY, CZERWONY_JASNY,
    NA_ARKUSZU, NA_ARKUSZU_DRUGI, NA_WYBRANYM, PROMIEN, PUSTE, TEKST, TEKST_DRUGI, TLO, UWAGA, UWAGA_TEKST, WYBRANE,
    WYBRANE_JASNE, ZNAK,
};

/// Prawie czarny z kryciem w dwóch ostatnich cyfrach. Na zdjęciu.
pub const CIEN_KADRU: u32 = 0x0A101AB8;
pub const CIEN_PROPOZYCJI: u32 = 0x0A101A73;
pub const OBWODKA: u32 = 0x0A101A73;
pub const TROJPODZIAL: u32 = 0xFFFFFF99;
pub const BIEL: u32 = 0xFFFFFF;
/// Cień pod odbitkami.
pub const CIEN: u32 = 0x0A1A3324;
/// Folder ma kolor znany z Eksploratora Windows. To jedyny żółty rysunek na ekranie.
pub const FOLDER_TYL: u32 = 0xE0A526;
pub const FOLDER_PRZOD: u32 = 0xFFD56B;

// ---- pismo. Na kiosku 24 piksele to 6,6 mm. Mniejszego niż DROBNE nie używać.

pub const POWITANIE: f32 = 88.0;
pub const TYTUL: f32 = 42.0;
pub const NAGLOWEK: f32 = 32.0;
pub const DUZE: f32 = 28.0;
pub const TRESC: f32 = 24.0;
pub const DROBNE: f32 = 22.0;
/// Tylko druga linia w pasku pod zdjęciem.
pub const NAJMNIEJSZE: f32 = 20.0;

// ---- wymiary. 36,4 piksela to na kiosku 1 cm.

/// Wysokość zwykłego i głównego przycisku.
pub const PRZYCISK: f32 = 72.0;
pub const GLOWNY_PRZYCISK: f32 = 80.0;
/// Wolne pole w tym samym miejscu każdego ekranu. Czeka na przełącznik Trybu Łatwego (etap 8).
pub const MIEJSCE_TRYBU_LATWEGO: f32 = 280.0;

#[cfg(test)]
mod testy {
    use super::*;
    use crate::styl::{
        CZERWONY_WCISNIETY, DALEJ, DALEJ_WCISNIETE, NA_DALEJ, NA_ZAZNACZENIU, WYBRANE_WCISNIETE, ZAZNACZENIE,
        ZAZNACZENIE_JASNE, ZAZNACZENIE_WCISNIETE,
    };

    fn jasnosc(kolor: u32) -> f64 {
        let k = |przesun: u32| {
            let c = f64::from(kolor >> przesun & 0xFF) / 255.0;
            if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * k(16) + 0.7152 * k(8) + 0.0722 * k(0)
    }

    /// Kontrast według WCAG 2.2, od 1 do 21.
    fn kontrast(a: u32, b: u32) -> f64 {
        let (a, b) = (jasnosc(a), jasnosc(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn napisy_sa_czytelne_dla_slabszych_oczu() {
        // 7:1 to najostrzejszy próg WCAG (AAA).
        let najwazniejsze = [
            (TEKST, TLO),
            (TEKST_DRUGI, TLO),
            (NA_ARKUSZU, ARKUSZ),
            (NA_ARKUSZU, ARKUSZ_WYBRANY),
            (NA_ARKUSZU_DRUGI, ARKUSZ),
            (UWAGA_TEKST, UWAGA),
        ];
        for (tekst, tlo) in najwazniejsze.into_iter().chain(crate::styl::PARY_NAPISOW) {
            assert!(kontrast(tekst, tlo) >= 7.0, "{tekst:06X} na {tlo:06X}: {:.1}", kontrast(tekst, tlo));
        }
        // 4,5:1 to próg podstawowy (AA). Te napisy są też duże i półgrube.
        let pozostale = [
            (TEKST_DRUGI, PUSTE),
            (NA_WYBRANYM, WYBRANE),
            (NA_WYBRANYM, WYBRANE_WCISNIETE),
            (NA_DALEJ, DALEJ.0),
            (NA_DALEJ, DALEJ.1),
            (NA_DALEJ, DALEJ_WCISNIETE),
            (BIEL, CZERWONY),
            (BIEL, CZERWONY_WCISNIETY),
            (CZERWONY, CZERWONY_JASNY),
            (NA_ARKUSZU, ARKUSZ_WCISNIETY),
            (NA_ZAZNACZENIU, ZAZNACZENIE),
            (NA_ZAZNACZENIU, ZAZNACZENIE_WCISNIETE),
            (ZAZNACZENIE, ZAZNACZENIE_JASNE),
        ];
        for (tekst, tlo) in pozostale {
            assert!(kontrast(tekst, tlo) >= 4.5, "{tekst:06X} na {tlo:06X}: {:.1}", kontrast(tekst, tlo));
        }
    }

    #[test]
    fn widac_znaki_i_nacisniecie() {
        for (znak, tlo) in [(ZNAK, TLO), (ZNAK, WYBRANE_JASNE), (WYBRANE, TLO), (ARKUSZ_OBRYS, ARKUSZ)] {
            assert!(kontrast(znak, tlo) >= 3.0, "{znak:06X} na {tlo:06X}: {:.2}", kontrast(znak, tlo));
        }
        let pary = [
            (ARKUSZ, ARKUSZ_WCISNIETY),
            (WYBRANE, WYBRANE_WCISNIETE),
            (DALEJ.1, DALEJ_WCISNIETE),
            (CZERWONY, CZERWONY_WCISNIETY),
            (ZAZNACZENIE, ZAZNACZENIE_WCISNIETE),
        ];
        for (zwykly, wcisniety) in pary {
            assert!(kontrast(zwykly, wcisniety) >= 1.25, "{zwykly:06X}: {:.2}", kontrast(zwykly, wcisniety));
        }
    }
}
