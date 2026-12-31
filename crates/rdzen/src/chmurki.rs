//! Chmurki nad zdjęciem z zamówieniem w pozostałych formatach. Mieszczą się w dwóch liniach,
//! a resztę zastępuje „+1” albo „+2”.

use std::ops::Range;

/// Więcej linii zasłoniłoby zdjęcie.
pub const NAJWIECEJ_LINII: usize = 2;
/// Między chmurkami w jednej linii.
pub const ODSTEP: f32 = 8.0;

/// Rozkłada chmurki o podanych szerokościach w kolejnych liniach. `None`, gdy nie mieszczą się
/// w `miejsce` albo linii byłoby za dużo.
pub fn w_liniach(szerokosci: &[f32], miejsce: f32) -> Option<Vec<Range<usize>>> {
    let mut linie: Vec<Range<usize>> = Vec::new();
    let mut zajete = 0.0;
    for (i, &szer) in szerokosci.iter().enumerate() {
        if szer > miejsce {
            return None;
        }
        match linie.last_mut() {
            Some(linia) if zajete + ODSTEP + szer <= miejsce => {
                linia.end = i + 1;
                zajete += ODSTEP + szer;
            }
            _ => {
                linie.push(i..i + 1);
                zajete = szer;
            }
        }
    }
    (linie.len() <= NAJWIECEJ_LINII).then_some(linie)
}

/// Ile pierwszych chmurek pokazać, gdy wszystkie się nie mieszczą. Na końcu ostatniej linii
/// zostaje miejsce na „+2” o szerokości `reszta`. Jedna chmurka jest zawsze.
pub fn ile_z_reszta(szerokosci: &[f32], reszta: f32, miejsce: f32) -> usize {
    let mieszcza_sie = |ile: usize| {
        let mut z_reszta = szerokosci[..ile].to_vec();
        z_reszta.push(reszta);
        w_liniach(&z_reszta, miejsce).is_some()
    };
    (1..szerokosci.len()).rev().find(|&ile| mieszcza_sie(ile)).unwrap_or(1)
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn obok_siebie_albo_w_dwoch_liniach() {
        assert_eq!(w_liniach(&[], 100.0), Some(vec![]));
        assert_eq!(w_liniach(&[100.0, 100.0, 100.0], 316.0), Some(vec![0..3]));
        assert_eq!(w_liniach(&[100.0, 100.0, 100.0], 315.0), Some(vec![0..2, 2..3]));
        assert_eq!(w_liniach(&[100.0, 100.0], 120.0), Some(vec![0..1, 1..2]));
        assert_eq!(w_liniach(&[100.0, 100.0, 100.0], 120.0), None);
        assert_eq!(w_liniach(&[130.0], 120.0), None);
    }

    #[test]
    fn reszta_ma_miejsce_w_drugiej_linii() {
        assert_eq!(ile_z_reszta(&[100.0; 3], 40.0, 150.0), 2);
        // Druga chmurka nie zostawia miejsca na „+1”, więc znika także ona.
        assert_eq!(ile_z_reszta(&[100.0; 3], 40.0, 120.0), 1);
        assert_eq!(ile_z_reszta(&[200.0; 3], 40.0, 120.0), 1);
    }
}
