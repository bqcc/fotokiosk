//! Sprawdzanie zamówienia przed wysłaniem: zdjęcia, z których klient właśnie zrezygnował,
//! czekają na „Cofnij”.

use crate::{
    produkty::Kanal,
    wybor::{NAJWIECEJ_KOPII, Pozycja, Wybor, ZdjecieId, kopia},
};

/// Usunięte odbitki, od najdawniejszej. „Cofnij” przywraca je od końca.
#[derive(Clone, Debug, Default)]
pub struct Usuniete(Vec<(ZdjecieId, Kanal, Pozycja)>);

impl Usuniete {
    /// `pozycja`: zamówienie sprzed usunięcia, razem z kadrem.
    pub fn dodaj(&mut self, zdjecie: ZdjecieId, kanal: Kanal, pozycja: Pozycja) {
        self.0.push((zdjecie, kanal, pozycja));
    }

    pub fn ile(&self) -> usize {
        self.0.len()
    }

    pub fn ostatnie(&self) -> Option<(ZdjecieId, Kanal)> {
        self.0.last().map(|&(zdjecie, kanal, _)| (zdjecie, kanal))
    }

    /// Przywraca ostatnie usunięte i mówi, gdzie teraz jest. Numer usuniętej kopii mogła w tym
    /// czasie dostać nowa, wtedy wracająca bierze następny wolny.
    pub fn cofnij(&mut self, wybor: &mut Wybor) -> Option<(ZdjecieId, Kanal)> {
        let (zdjecie, kanal, pozycja) = self.0.pop()?;
        let wolne = |&id: &ZdjecieId| wybor.pozycja(id, kanal).is_none();
        let inne = (1..=NAJWIECEJ_KOPII).map(|numer| kopia(zdjecie, numer));
        let id = std::iter::once(zdjecie).chain(inne).find(wolne)?;
        wybor.wstaw(id, kanal, pozycja);
        Some((id, kanal))
    }
}

#[cfg(test)]
mod testy {
    use super::*;
    use crate::kadr::Kadr;

    fn usun(w: &mut Wybor, u: &mut Usuniete, id: ZdjecieId, kanal: Kanal) {
        u.dodaj(id, kanal, *w.pozycja(id, kanal).unwrap());
        w.ustaw_sztuki(id, kanal, 0);
    }

    #[test]
    fn cofnij_oddaje_sztuki_i_kadr_od_ostatniego() {
        let (mut w, mut u) = (Wybor::default(), Usuniete::default());
        w.ustaw_sztuki(1, 203, 4);
        w.ustaw_kadr(1, 203, Kadr { x: 0.1, y: 0.0, szer: 0.5, wys: 0.5 });
        w.ustaw_sztuki(1, 205, 2);
        let przed: Vec<_> = w.pozycje().map(|(id, k, p)| (id, k, *p)).collect();
        usun(&mut w, &mut u, 1, 203);
        usun(&mut w, &mut u, 1, 205);
        assert_eq!((u.ile(), u.ostatnie()), (2, Some((1, 205))));
        assert_eq!(u.cofnij(&mut w), Some((1, 205)));
        assert_eq!(u.cofnij(&mut w), Some((1, 203)));
        assert_eq!(w.pozycje().map(|(id, k, p)| (id, k, *p)).collect::<Vec<_>>(), przed);
        assert_eq!((u.cofnij(&mut w), u.ostatnie()), (None, None));
    }

    #[test]
    fn wracajaca_kopia_nie_kasuje_nowej() {
        let (mut w, mut u) = (Wybor::default(), Usuniete::default());
        w.ustaw_sztuki(7, 203, 1);
        let stara = w.dodaj_kopie(7, 203).unwrap();
        w.ustaw_sztuki(stara, 203, 5);
        usun(&mut w, &mut u, stara, 203);
        // Nowa kopia dostaje zwolniony numer.
        assert_eq!(w.dodaj_kopie(7, 203), Some(stara));
        let (wrocila, _) = u.cofnij(&mut w).unwrap();
        assert_ne!(wrocila, stara);
        assert_eq!([stara, wrocila].map(|id| w.pozycja(id, 203).unwrap().sztuki), [1, 5]);
    }
}
