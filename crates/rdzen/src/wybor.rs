//! Co klient zamówił. Kluczem jest zdjęcie i kanał, więc każdy format tego samego
//! zdjęcia ma własną liczbę sztuk i własny kadr, a zmiana formatów nic nie gubi.

use crate::{
    kadr::Kadr,
    produkty::{Grosze, Kanal, Produkt},
};
use std::collections::BTreeMap;

/// Numer zdjęcia na liście nośnika. Nie zmienia się przy sortowaniu.
pub type ZdjecieId = u32;

pub const NAJWIECEJ_FORMATOW: usize = 3;
/// Liczba sztuk musi się zmieścić w trzech cyfrach nazwy zdjęcia dla maszyny.
const NAJWIECEJ_SZTUK: u32 = 999;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pozycja {
    pub sztuki: u32,
    /// `None`: klient nie ruszył ramki, wysyłamy całe zdjęcie.
    pub kadr: Option<Kadr>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Suma {
    pub zdjecia: usize,
    pub sztuki: u32,
    pub cena: Grosze,
}

#[derive(Default)]
pub struct Wybor {
    pozycje: BTreeMap<(ZdjecieId, Kanal), Pozycja>,
}

impl Wybor {
    pub fn pozycja(&self, zdjecie: ZdjecieId, kanal: Kanal) -> Option<&Pozycja> {
        self.pozycje.get(&(zdjecie, kanal))
    }

    /// Wszystkie formaty wybrane dla jednego zdjęcia.
    pub fn formaty_zdjecia(
        &self,
        zdjecie: ZdjecieId,
    ) -> impl Iterator<Item = (Kanal, &Pozycja)> + '_ {
        self.pozycje
            .range((zdjecie, 0)..=(zdjecie, Kanal::MAX))
            .map(|(&(_, kanal), p)| (kanal, p))
    }

    /// Dodaje lub odejmuje sztuki. Zero usuwa zaznaczenie.
    pub fn zmien_sztuki(&mut self, zdjecie: ZdjecieId, kanal: Kanal, zmiana: i32) {
        let klucz = (zdjecie, kanal);
        let teraz = self.pozycje.get(&klucz).map_or(0, |p| p.sztuki);
        let sztuki = teraz.saturating_add_signed(zmiana).min(NAJWIECEJ_SZTUK);
        if sztuki == 0 {
            self.pozycje.remove(&klucz);
        } else {
            self.pozycje.entry(klucz).or_insert(Pozycja { sztuki, kadr: None }).sztuki = sztuki;
        }
    }

    pub fn ustaw_kadr(&mut self, zdjecie: ZdjecieId, kanal: Kanal, kadr: Kadr) {
        if let Some(p) = self.pozycje.get_mut(&(zdjecie, kanal)) {
            p.kadr = Some(kadr);
        }
    }

    pub fn pozycje(&self) -> impl Iterator<Item = (ZdjecieId, Kanal, &Pozycja)> + '_ {
        self.pozycje.iter().map(|(&(zdjecie, kanal), p)| (zdjecie, kanal, p))
    }

    /// Przywraca wcześniej zapisaną pozycję.
    pub fn wstaw(&mut self, zdjecie: ZdjecieId, kanal: Kanal, pozycja: Pozycja) {
        self.pozycje.insert((zdjecie, kanal), pozycja);
    }

    pub fn wyczysc(&mut self) {
        self.pozycje.clear();
    }

    /// Suma dla wybranych formatów. Pozycje w formacie, z którego klient zrezygnował,
    /// czekają w pamięci, ale nie są liczone.
    pub fn suma(&self, formaty: &[Produkt]) -> Suma {
        let mut suma = Suma::default();
        let mut poprzednie = None;
        for (&(zdjecie, kanal), p) in &self.pozycje {
            let Some(produkt) = formaty.iter().find(|f| f.kanal == kanal) else { continue };
            suma.sztuki += p.sztuki;
            suma.cena.0 += produkt.cena.0 * u64::from(p.sztuki);
            if poprzednie.replace(zdjecie) != Some(zdjecie) {
                suma.zdjecia += 1;
            }
        }
        suma
    }
}

/// „1 zdjęcie”, „3 zdjęcia”, „12 zdjęć”.
pub fn odmien(ile: u64, jedno: &str, kilka: &str, wiele: &str) -> String {
    let slowo = match (ile, ile % 10, ile % 100) {
        (1, ..) => jedno,
        (_, 2..=4, d) if !(12..=14).contains(&d) => kilka,
        _ => wiele,
    };
    format!("{ile} {slowo}")
}

#[cfg(test)]
mod testy {
    use super::*;

    fn produkt(kanal: Kanal, cena: u64) -> Produkt {
        Produkt {
            kanal,
            format: "10x15".into(),
            papier: "mat".into(),
            biala_ramka: false,
            cena: Grosze(cena),
            dluzszy_mm: 152.0,
            krotszy_mm: 100.0,
            tiraz: 1,
            jakosc_jpg: 90,
        }
    }

    #[test]
    fn sztuki_cena_i_wiele_formatow() {
        let formaty = [produkt(204, 100), produkt(206, 180)];
        let mut w = Wybor::default();
        w.zmien_sztuki(7, 204, 1);
        w.zmien_sztuki(7, 204, 1);
        w.zmien_sztuki(7, 206, 1);
        w.zmien_sztuki(9, 204, 1);
        assert_eq!(w.suma(&formaty), Suma { zdjecia: 2, sztuki: 4, cena: Grosze(480) });
        assert_eq!(w.formaty_zdjecia(7).count(), 2);
        // Rezygnacja z formatu nie kasuje wyboru, tylko go nie liczy.
        assert_eq!(w.suma(&formaty[..1]).sztuki, 3);
        w.zmien_sztuki(9, 204, -1);
        assert!(w.pozycja(9, 204).is_none());
        w.zmien_sztuki(9, 204, -1);
        assert_eq!(w.suma(&formaty).zdjecia, 1);
    }

    #[test]
    fn kadr_jest_osobny_dla_formatu_i_przezywa_zmiane_sztuk() {
        let mut w = Wybor::default();
        w.zmien_sztuki(1, 204, 1);
        w.zmien_sztuki(1, 206, 1);
        let k = Kadr { x: 0.1, y: 0.0, szer: 0.5, wys: 0.5 };
        w.ustaw_kadr(1, 204, k);
        w.zmien_sztuki(1, 204, 5);
        assert_eq!(w.pozycja(1, 204).unwrap().kadr, Some(k));
        assert_eq!(w.pozycja(1, 206).unwrap().kadr, None);
    }

    #[test]
    fn odmiana() {
        let o = |n| odmien(n, "zdjęcie", "zdjęcia", "zdjęć");
        assert_eq!(o(1), "1 zdjęcie");
        assert_eq!(o(3), "3 zdjęcia");
        assert_eq!(o(12), "12 zdjęć");
        assert_eq!(o(21), "21 zdjęć");
        assert_eq!(o(24), "24 zdjęcia");
        assert_eq!(o(0), "0 zdjęć");
    }
}
