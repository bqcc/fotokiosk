//! Wygląd w jednym miejscu: kolory, wielkości pisma, odstępy. Ekrany nie mają własnych liczb
//! z kolorami. Gdy właściciel poda barwy zakładu, zmienia się je tylko tutaj, a testy na dole
//! pilnują, żeby napisy nadal były czytelne.
//!
//! Zasady: jasne i spokojne tło, bo kolor ma być na zdjęciach. Niebieski znaczy „wybrane”,
//! zielony „idź dalej”, czerwony „coś skasujesz”. Kolor nigdy nie jest jedyną wskazówką,
//! zawsze towarzyszy mu znak albo napis.

pub const CZCIONKA: &str = "Segoe UI";

// ---- kolory

pub const TLO: u32 = 0xF2F4F7;
pub const POWIERZCHNIA: u32 = 0xFFFFFF;
pub const TEKST: u32 = 0x111A2B;
pub const TEKST_DRUGI: u32 = 0x424F62;
/// Cienkie linie między częściami ekranu. Sama ozdoba.
pub const LINIA: u32 = 0xD8DEE7;
/// Krawędź przycisku: musi być widać, gdzie się kończy.
pub const OBRYS: u32 = 0x7F8DA1;
/// Miejsce na zdjęcie, które się jeszcze wczytuje.
pub const PUSTE: u32 = 0xE1E6ED;

pub const NIEBIESKI: u32 = 0x0B5CAD;
pub const NIEBIESKI_WCISNIETY: u32 = 0x073E77;
pub const NIEBIESKI_JASNY: u32 = 0xE5EFFA;
/// Karta pod zaznaczonym zdjęciem. Ciemniejsza od `NIEBIESKI_JASNY`, żeby odcinała się od tła.
pub const NIEBIESKI_KARTY: u32 = 0xC9DFF7;
pub const ZIELONY: u32 = 0x12753A;
pub const ZIELONY_WCISNIETY: u32 = 0x0A4F26;
pub const ZIELONY_JASNY: u32 = 0xE2F3E8;
pub const CZERWONY: u32 = 0xB3261E;
pub const CZERWONY_WCISNIETY: u32 = 0x7D1812;
pub const CZERWONY_JASNY: u32 = 0xFBE9E7;
pub const UWAGA: u32 = 0xFFF0C7;
pub const UWAGA_TEKST: u32 = 0x5B3B00;
/// Biały przycisk pod palcem.
pub const WCISNIETY: u32 = 0xD3DEEB;
pub const WYLACZONY: u32 = 0xDCE2EA;
pub const WYLACZONY_TEKST: u32 = 0x4E5B6E;

/// Prawie czarny z kryciem w dwóch ostatnich cyfrach. Na zdjęciu.
pub const CIEN_KADRU: u32 = 0x0A101AB8;
pub const CIEN_PROPOZYCJI: u32 = 0x0A101A73;
pub const OBWODKA: u32 = 0x0A101A73;
pub const TROJPODZIAL: u32 = 0xFFFFFF99;
/// Cień pod kartami i odbitkami.
pub const CIEN: u32 = 0x0A1A3324;
/// Folder ma kolor znany z Eksploratora Windows. To jedyny żółty rysunek na ekranie.
pub const FOLDER_TYL: u32 = 0xE0A526;
pub const FOLDER_PRZOD: u32 = 0xFFD56B;

/// Przyciemnienie ekranu pod pytaniem.
pub const ZASLONA: u32 = 0x0A101AB3;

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

pub const MARGINES: f32 = 32.0;
pub const GORNA_BELKA: f32 = 88.0;
pub const DOLNA_BELKA: f32 = 104.0;
/// Wysokość zwykłego i głównego przycisku.
pub const PRZYCISK: f32 = 72.0;
pub const GLOWNY_PRZYCISK: f32 = 80.0;
pub const PROMIEN: f32 = 16.0;
pub const PROMIEN_KARTY: f32 = 24.0;
/// Wolne pole pośrodku górnej belki każdego ekranu. Czeka na przełącznik Trybu Łatwego
/// (etap 8), który ma być zawsze w tym samym punkcie.
pub const MIEJSCE_TRYBU_LATWEGO: f32 = 280.0;

#[cfg(test)]
mod testy {
    use super::*;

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
            (TEKST, POWIERZCHNIA),
            (TEKST, TLO),
            (TEKST, NIEBIESKI_JASNY),
            (TEKST, WCISNIETY),
            (TEKST_DRUGI, POWIERZCHNIA),
            (TEKST_DRUGI, NIEBIESKI_JASNY),
            (UWAGA_TEKST, UWAGA),
        ];
        for (tekst, tlo) in najwazniejsze {
            assert!(kontrast(tekst, tlo) >= 7.0, "{tekst:06X} na {tlo:06X}: {:.1}", kontrast(tekst, tlo));
        }
        // 4,5:1 to próg podstawowy (AA). Te napisy są też duże i półgrube.
        let pozostale = [
            (TEKST_DRUGI, TLO),
            (TEKST_DRUGI, PUSTE),
            (NIEBIESKI, POWIERZCHNIA),
            (NIEBIESKI, TLO),
            (NIEBIESKI, NIEBIESKI_JASNY),
            (NIEBIESKI, WCISNIETY),
            (ZIELONY, ZIELONY_JASNY),
            (CZERWONY, CZERWONY_JASNY),
            (CZERWONY, POWIERZCHNIA),
            (POWIERZCHNIA, NIEBIESKI),
            (POWIERZCHNIA, NIEBIESKI_WCISNIETY),
            (POWIERZCHNIA, ZIELONY),
            (POWIERZCHNIA, ZIELONY_WCISNIETY),
            (POWIERZCHNIA, CZERWONY),
            (POWIERZCHNIA, CZERWONY_WCISNIETY),
            (WYLACZONY_TEKST, WYLACZONY),
        ];
        for (tekst, tlo) in pozostale {
            assert!(kontrast(tekst, tlo) >= 4.5, "{tekst:06X} na {tlo:06X}: {:.1}", kontrast(tekst, tlo));
        }
    }

    #[test]
    fn widac_krawedzie_przyciskow_i_nacisniecie() {
        for tlo in [POWIERZCHNIA, TLO] {
            assert!(kontrast(OBRYS, tlo) >= 3.0, "{tlo:06X}: {:.2}", kontrast(OBRYS, tlo));
            assert!(kontrast(NIEBIESKI, tlo) >= 3.0);
        }
        let pary = [
            (POWIERZCHNIA, WCISNIETY),
            (NIEBIESKI, NIEBIESKI_WCISNIETY),
            (ZIELONY, ZIELONY_WCISNIETY),
            (CZERWONY, CZERWONY_WCISNIETY),
        ];
        for (zwykly, wcisniety) in pary {
            assert!(kontrast(zwykly, wcisniety) >= 1.3, "{zwykly:06X}: {:.2}", kontrast(zwykly, wcisniety));
        }
    }
}
