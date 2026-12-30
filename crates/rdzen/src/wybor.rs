//! Co klient zamówił. Kluczem jest zdjęcie i kanał, więc każdy format tego samego
//! zdjęcia ma własną liczbę sztuk i własny kadr, a zmiana formatów nic nie gubi.

use crate::{
    kadr::{Kadr, Kadrowanie},
    produkty::{Grosze, Kanal, Produkt},
};
use std::collections::BTreeMap;

/// Numer zdjęcia na liście nośnika. Nie zmienia się przy sortowaniu.
pub type ZdjecieId = u32;

pub const NAJWIECEJ_FORMATOW: usize = 3;
/// Liczba sztuk musi się zmieścić w trzech cyfrach nazwy zdjęcia dla maszyny.
pub const NAJWIECEJ_SZTUK: u32 = 999;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pozycja {
    pub sztuki: u32,
    /// `None`: klient nie ruszył ramki, wysyłamy całe zdjęcie.
    pub kadr: Option<Kadr>,
    /// Całe zdjęcie z białymi paskami. Ramka czeka w `kadr`, aż klient to wyłączy.
    pub pelny: bool,
    /// Klient przestawił ramkę: na poziomym zdjęciu stoi pionowo albo odwrotnie. `kadr` jest
    /// wtedy zawsze podany, bo całego zdjęcia laborant wykadrowałby zwyczajnie.
    pub w_poprzek: bool,
    /// Ramka sprzed przestawienia. Wraca, jeśli klient od razu się rozmyśli.
    pub poprzedni: Option<Kadr>,
}

impl Pozycja {
    /// Szerokość / wysokość odbitki. Układa się tak jak zdjęcie, chyba że klient przestawił ramkę.
    pub fn odbitka(&self, produkt: &Produkt, zdjecie: f32) -> f32 {
        produkt.proporcja((zdjecie >= 1.0) != self.w_poprzek)
    }

    pub fn kadrowanie(&self) -> Kadrowanie {
        match self.kadr {
            _ if self.pelny => Kadrowanie::Pelny { w_poprzek: self.w_poprzek },
            Some(kadr) => Kadrowanie::Wytnij(kadr),
            None => Kadrowanie::Cale,
        }
    }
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
        let teraz = self.pozycja(zdjecie, kanal).map_or(0, |p| p.sztuki);
        self.ustaw_sztuki(zdjecie, kanal, teraz.saturating_add_signed(zmiana));
    }

    /// Zero usuwa zaznaczenie.
    pub fn ustaw_sztuki(&mut self, zdjecie: ZdjecieId, kanal: Kanal, sztuki: u32) {
        let (klucz, sztuki) = ((zdjecie, kanal), sztuki.min(NAJWIECEJ_SZTUK));
        if sztuki == 0 {
            self.pozycje.remove(&klucz);
        } else {
            self.pozycje.entry(klucz).or_default().sztuki = sztuki;
        }
    }

    pub fn ustaw_kadr(&mut self, zdjecie: ZdjecieId, kanal: Kanal, kadr: Kadr) {
        if let Some(p) = self.pozycje.get_mut(&(zdjecie, kanal)) {
            (p.kadr, p.poprzedni) = (Some(kadr), None);
        }
    }

    pub fn przelacz_pelny(&mut self, zdjecie: ZdjecieId, kanal: Kanal) {
        if let Some(p) = self.pozycje.get_mut(&(zdjecie, kanal)) {
            p.pelny = !p.pelny;
        }
    }

    /// Z powrotem ramka proponowana przez program, pośrodku zdjęcia i ułożona tak jak ono.
    pub fn zresetuj_kadr(&mut self, zdjecie: ZdjecieId, kanal: Kanal) {
        if let Some(p) = self.pozycje.get_mut(&(zdjecie, kanal)) {
            *p = Pozycja { sztuki: p.sztuki, ..Pozycja::default() };
        }
    }

    /// Przestawia ramkę z poziomu na pion albo odwrotnie. Zdjęcie się nie rusza. `zdjecie` to
    /// jego szerokość / wysokość.
    pub fn przestaw_ramke(&mut self, id: ZdjecieId, produkt: &Produkt, zdjecie: f32) {
        let Some(p) = self.pozycje.get_mut(&(id, produkt.kanal)) else { return };
        let teraz = p.kadr.unwrap_or_else(|| Kadr::domyslny(zdjecie, p.odbitka(produkt, zdjecie)));
        p.w_poprzek = !p.w_poprzek;
        let odbitka = p.odbitka(produkt, zdjecie);
        let nowy = p.poprzedni.unwrap_or_else(|| teraz.przestawiony(zdjecie, odbitka));
        // Zwyczajnie ułożona ramka na środku to znowu „klient niczego nie ustawił”.
        let nietknieta = !p.w_poprzek && nowy.jest_domyslny(zdjecie, odbitka);
        (p.poprzedni, p.kadr) = (p.kadr, (!nietknieta).then_some(nowy));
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
    fn pelny_kadr_i_reset() {
        let mut w = Wybor::default();
        w.zmien_sztuki(1, 204, 1);
        w.zmien_sztuki(1, 206, 1);
        let k = Kadr { x: 0.0, y: 0.0, szer: 0.5, wys: 0.25 };
        w.ustaw_kadr(1, 204, k);
        let co = |w: &Wybor, kanal| w.pozycja(1, kanal).unwrap().kadrowanie();
        // Wyłączony pełny kadr oddaje wcześniejszą ramkę. Inne formaty go nie widzą.
        w.przelacz_pelny(1, 204);
        assert_eq!((co(&w, 204), co(&w, 206)), (Kadrowanie::Pelny { w_poprzek: false }, Kadrowanie::Cale));
        w.przelacz_pelny(1, 204);
        assert_eq!(co(&w, 204), Kadrowanie::Wytnij(k));
        w.przelacz_pelny(1, 204);
        w.zresetuj_kadr(1, 204);
        assert_eq!(co(&w, 204), Kadrowanie::Cale);
    }

    #[test]
    fn przestawienie_ramki() {
        let (a, b) = (produkt(204, 100), produkt(206, 180));
        for zdjecie in [4.0 / 3.0, 0.75, 1.0] {
            let mut w = Wybor::default();
            w.zmien_sztuki(1, 204, 3);
            w.zmien_sztuki(1, 206, 1);
            let co = |w: &Wybor, kanal| w.pozycja(1, kanal).unwrap().kadrowanie();
            let proporcja = |k: Kadr| k.szer * zdjecie / k.wys;

            // Nietknięta ramka staje w poprzek zdjęcia, a jej kadr wysyłamy, bo to już decyzja klienta.
            w.przestaw_ramke(1, &a, zdjecie);
            let Kadrowanie::Wytnij(k) = co(&w, 204) else { panic!("{:?}", co(&w, 204)) };
            assert_eq!(proporcja(k) >= 1.0, zdjecie < 1.0);
            assert!((proporcja(k) / a.proporcja(zdjecie < 1.0) - 1.0).abs() < 1e-3);
            assert_eq!((co(&w, 206), w.pozycja(1, 204).unwrap().sztuki), (Kadrowanie::Cale, 3));
            // Drugi raz: znowu nietknięta.
            w.przestaw_ramke(1, &a, zdjecie);
            assert_eq!(co(&w, 204), Kadrowanie::Cale);

            // Ramka ustawiona palcem wraca dokładnie tam, gdzie była.
            let palcem = Kadr::domyslny(zdjecie, a.proporcja(zdjecie >= 1.0));
            let palcem = Kadr { x: 0.0, y: 0.0, szer: palcem.szer * 0.6, wys: palcem.wys * 0.6 };
            w.ustaw_kadr(1, 204, palcem);
            w.przestaw_ramke(1, &a, zdjecie);
            w.przestaw_ramke(1, &a, zdjecie);
            assert_eq!(co(&w, 204), Kadrowanie::Wytnij(palcem));

            // Pełny kadr przestawia białą kartkę. Reset wraca do początku.
            w.przelacz_pelny(1, 206);
            w.przestaw_ramke(1, &b, zdjecie);
            assert_eq!(co(&w, 206), Kadrowanie::Pelny { w_poprzek: true });
            w.zresetuj_kadr(1, 206);
            assert_eq!(w.pozycja(1, 206), Some(&Pozycja { sztuki: 1, ..Pozycja::default() }));
        }
    }

    #[test]
    fn wpisana_liczba_sztuk() {
        let mut w = Wybor::default();
        w.ustaw_sztuki(1, 204, 25);
        assert_eq!(w.pozycja(1, 204).unwrap().sztuki, 25);
        w.ustaw_sztuki(1, 204, 5000);
        assert_eq!(w.pozycja(1, 204).unwrap().sztuki, NAJWIECEJ_SZTUK);
        w.ustaw_sztuki(1, 204, 0);
        assert!(w.pozycja(1, 204).is_none());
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
