//! Tryb zaznaczania: klient wskazuje wiele zdjęć, żeby zmienić je naraz. Zaznaczenie nie jest
//! wyborem do druku i samo niczego w zamówieniu nie zmienia.

use crate::wybor::ZdjecieId;
use std::collections::BTreeSet;

/// Zaznaczanie od jednego zdjęcia do drugiego.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Zakres {
    #[default]
    Nie,
    /// Następne dotknięte zdjęcie będzie pierwszym.
    Poczatek,
    /// Pierwsze już jest, następne dotknięte będzie ostatnim.
    Koniec(ZdjecieId),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Zaznaczenie {
    zdjecia: BTreeSet<ZdjecieId>,
    zakres: Zakres,
}

impl Zaznaczenie {
    pub fn ile(&self) -> usize {
        self.zdjecia.len()
    }

    pub fn jest(&self, id: ZdjecieId) -> bool {
        self.zdjecia.contains(&id)
    }

    pub fn zdjecia(&self) -> impl Iterator<Item = ZdjecieId> + '_ {
        self.zdjecia.iter().copied()
    }

    pub fn zakres(&self) -> Zakres {
        self.zakres
    }

    /// Klient dotknął zdjęcia. `lista`: to, co widać, w kolejności na ekranie.
    pub fn stukniecie(&mut self, id: ZdjecieId, lista: &[ZdjecieId]) {
        match std::mem::take(&mut self.zakres) {
            Zakres::Nie => {
                if !self.zdjecia.remove(&id) {
                    self.zdjecia.insert(id);
                }
            }
            Zakres::Poczatek => self.przytrzymanie(id),
            Zakres::Koniec(od) => {
                let miejsce = |szukane| lista.iter().position(|&id| id == szukane);
                match miejsce(od).zip(miejsce(id)) {
                    // Klient może iść także w górę listy.
                    Some((a, b)) => self.zdjecia.extend(&lista[a.min(b)..=a.max(b)]),
                    None => _ = self.zdjecia.insert(id),
                }
            }
        }
    }

    /// Przytrzymane zdjęcie zaczyna zakres.
    pub fn przytrzymanie(&mut self, id: ZdjecieId) {
        self.zdjecia.insert(id);
        self.zakres = Zakres::Koniec(id);
    }

    /// Przycisk „Od – do”. Drugie naciśnięcie rezygnuje z zakresu, a zaznaczone zdjęcia zostają.
    pub fn przelacz_zakres(&mut self) {
        self.zakres = if self.zakres == Zakres::Nie { Zakres::Poczatek } else { Zakres::Nie };
    }

    /// Lista pokazuje co innego, więc zaczętego zakresu nie ma już jak skończyć.
    pub fn porzuc_zakres(&mut self) {
        self.zakres = Zakres::Nie;
    }

    pub fn dodaj(&mut self, zdjecia: impl IntoIterator<Item = ZdjecieId>) {
        self.zdjecia.extend(zdjecia);
        self.zakres = Zakres::Nie;
    }

    pub fn wyczysc(&mut self) {
        *self = Self::default();
    }

    /// Zostają tylko te, które nadal istnieją.
    pub fn zachowaj(&mut self, istnieje: impl Fn(ZdjecieId) -> bool) {
        self.zdjecia.retain(|&id| istnieje(id));
    }
}

#[cfg(test)]
mod testy {
    use super::*;

    const LISTA: [ZdjecieId; 7] = [40, 10, 30, 20, 60, 50, 70];

    fn zaznaczone(z: &Zaznaczenie) -> Vec<ZdjecieId> {
        z.zdjecia().collect()
    }

    #[test]
    fn stukniecie_zaznacza_i_odznacza() {
        let mut z = Zaznaczenie::default();
        z.stukniecie(30, &LISTA);
        z.stukniecie(10, &LISTA);
        assert_eq!((zaznaczone(&z), z.ile()), (vec![10, 30], 2));
        z.stukniecie(30, &LISTA);
        assert!(z.jest(10) && !z.jest(30));
    }

    #[test]
    fn od_do_idzie_po_kolejnosci_na_ekranie_w_obie_strony() {
        for (od, do_) in [(10, 60), (60, 10)] {
            let mut z = Zaznaczenie::default();
            z.stukniecie(70, &LISTA);
            z.przytrzymanie(od);
            assert_eq!(z.zakres(), Zakres::Koniec(od));
            z.stukniecie(do_, &LISTA);
            // Wcześniej zaznaczone zostają, a zakres się skończył.
            assert_eq!((zaznaczone(&z), z.zakres()), (vec![10, 20, 30, 60, 70], Zakres::Nie));
        }
        // Zakres do tego samego zdjęcia to jedno zdjęcie.
        let mut z = Zaznaczenie::default();
        z.przytrzymanie(30);
        z.stukniecie(30, &LISTA);
        assert_eq!(zaznaczone(&z), [30]);
    }

    #[test]
    fn zakres_z_przycisku() {
        let mut z = Zaznaczenie::default();
        z.przelacz_zakres();
        z.stukniecie(20, &LISTA);
        z.stukniecie(50, &LISTA);
        assert_eq!(zaznaczone(&z), [20, 50, 60]);
        // Rezygnacja w połowie zostawia pierwsze zdjęcie.
        z.przelacz_zakres();
        z.stukniecie(40, &LISTA);
        z.przelacz_zakres();
        z.stukniecie(70, &LISTA);
        assert_eq!(zaznaczone(&z), [20, 40, 50, 60, 70]);
    }

    #[test]
    fn poczatek_zakresu_ktorego_juz_nie_widac() {
        let mut z = Zaznaczenie::default();
        z.przytrzymanie(99);
        z.stukniecie(20, &LISTA);
        assert_eq!((zaznaczone(&z), z.zakres()), (vec![20, 99], Zakres::Nie));
        z.zachowaj(|id| id != 99);
        assert_eq!(zaznaczone(&z), [20]);
    }
}
