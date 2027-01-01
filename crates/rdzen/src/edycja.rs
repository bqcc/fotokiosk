//! Zmiany wielu zaznaczonych zdjęć naraz.

use crate::{
    produkty::{Kanal, Produkt},
    wybor::{NAJWIECEJ_FORMATOW, NAJWIECEJ_SZTUK, Pozycja, Wybor, ZdjecieId},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Zmiana {
    /// Po jednej sztuce tam, gdzie zdjęcie nie jest jeszcze zamówione.
    DoDruku,
    Usun,
    Sztuki(u32),
    Wiecej,
    /// Najmniej jedna sztuka zostaje. Do usuwania jest osobny przycisk.
    Mniej,
    Obroc,
    PelnyKadr(bool),
    /// Lustrzane odbicie: lewa strona z prawą albo góra z dołem.
    Odbij { poziomo: bool },
}

/// Zmienia zdjęcia na podanych papierach. Zwraca, ilu nie dało się obrócić, bo program nie zna
/// jeszcze ich proporcji.
pub fn zmien(
    wybor: &mut Wybor,
    zdjecia: &[ZdjecieId],
    papiery: &[Produkt],
    zmiana: Zmiana,
    proporcja: impl Fn(ZdjecieId) -> Option<f32>,
) -> usize {
    let jeden = papiery.len() == 1;
    let mut pominiete = 0;
    for &id in zdjecia {
        let mut pominiete_to = false;
        for papier in papiery {
            let kanal = papier.kanal;
            let sztuki = wybor.pozycja(id, kanal).map_or(0, |p| p.sztuki);
            match zmiana {
                Zmiana::DoDruku if sztuki == 0 => wybor.ustaw_sztuki(id, kanal, 1),
                Zmiana::Usun => wybor.ustaw_sztuki(id, kanal, 0),
                // Liczba sztuk na wszystkich papierach nie dodaje papierów, na których zdjęcie
                // nie jest zamówione.
                Zmiana::Sztuki(ile) if jeden || sztuki > 0 => wybor.ustaw_sztuki(id, kanal, ile),
                Zmiana::Wiecej if jeden || sztuki > 0 => wybor.zmien_sztuki(id, kanal, 1),
                Zmiana::Mniej if sztuki > 1 => wybor.zmien_sztuki(id, kanal, -1),
                Zmiana::PelnyKadr(pelny) => wybor.ustaw_pelny(id, kanal, pelny),
                Zmiana::Odbij { poziomo } => wybor.odbij(id, kanal, poziomo),
                Zmiana::Obroc if sztuki > 0 => match proporcja(id) {
                    Some(zdjecie) => wybor.przestaw_ramke(id, papier, zdjecie),
                    None => pominiete_to = true,
                },
                _ => {}
            }
        }
        pominiete += usize::from(pominiete_to);
    }
    pominiete
}

/// Zaznaczone zdjęcia na innym papierze: obok obecnych odbitek albo zamiast nich.
pub struct InnyFormat<'a> {
    pub zdjecia: &'a [ZdjecieId],
    /// Papiery, które klient teraz edytuje.
    pub zrodla: &'a [Kanal],
    pub nowy: &'a Produkt,
    pub zamien: bool,
    /// `None`: tyle, ile zdjęcie miało na edytowanych papierach.
    pub sztuki: Option<u32>,
}

/// Zamówienie po zmianie formatu.
pub struct PoZmianie {
    pub wybor: Wybor,
    pub formaty: Vec<Kanal>,
    /// Zdjęcia z ustawionym kadrem, którego nie da się przenieść bez proporcji zdjęcia.
    pub pominiete: usize,
}

impl InnyFormat<'_> {
    /// Czy zamówienie ma miejsce na ten papier.
    pub fn zmiesci_sie(&self, wybor: &Wybor, formaty: &[Kanal]) -> bool {
        self.formaty(formaty, |kanal| wybor.pozycje().any(|(id, k, _)| k == kanal && !self.zdjecia.contains(&id)))
            .is_some()
    }

    /// `None`, gdy formatów byłoby za dużo. Zamówienie się wtedy nie zmienia.
    pub fn zastosuj(
        &self,
        stary: &Wybor,
        formaty: &[Kanal],
        proporcja: impl Fn(ZdjecieId) -> Option<f32>,
    ) -> Option<PoZmianie> {
        let kanal = self.nowy.kanal;
        let mut wybor = stary.clone();
        let mut pominiete = 0;
        for &id in self.zdjecia {
            let obecne = || self.zrodla.iter().filter_map(|&k| stary.pozycja(id, k).copied());
            if self.zamien && obecne().next().is_none() {
                continue;
            }
            let jest = stary.pozycja(id, kanal).copied();
            // Kadr, obrócenie i pełny kadr przechodzą z obecnych odbitek.
            let nowa = jest.or_else(|| obecne().next().unwrap_or_default().na_innym(self.nowy, proporcja(id)));
            let Some(nowa) = nowa else {
                pominiete += 1;
                continue;
            };
            let zostaje = if self.zamien && self.zrodla.contains(&kanal) { 0 } else { jest.map_or(0, |p| p.sztuki) };
            let dochodzi = self.sztuki.unwrap_or_else(|| obecne().map(|p| p.sztuki).sum());
            if self.zamien {
                self.zrodla.iter().for_each(|&k| wybor.ustaw_sztuki(id, k, 0));
            }
            wybor.wstaw(id, kanal, Pozycja { sztuki: (zostaje + dochodzi).clamp(1, NAJWIECEJ_SZTUK), ..nowa });
        }
        let formaty = self.formaty(formaty, |k| wybor.pozycje().any(|(_, inny, _)| inny == k))?;
        Some(PoZmianie { wybor, formaty, pominiete })
    }

    /// Zastąpiony papier, na którym nic nie zostało, oddaje nowemu swoje miejsce.
    fn formaty(&self, obecne: &[Kanal], uzywany: impl Fn(Kanal) -> bool) -> Option<Vec<Kanal>> {
        let nowy = self.nowy.kanal;
        let zostaje = |k: Kanal| k == nowy || !self.zamien || !self.zrodla.contains(&k) || uzywany(k);
        let mut formaty: Vec<_> = obecne.iter().copied().filter(|&k| zostaje(k)).collect();
        if !formaty.contains(&nowy) {
            let zwolnione = obecne.iter().position(|&k| !zostaje(k)).unwrap_or(formaty.len());
            formaty.insert(zwolnione, nowy);
        }
        (formaty.len() <= NAJWIECEJ_FORMATOW).then_some(formaty)
    }
}

#[cfg(test)]
mod testy {
    use super::*;
    use crate::{kadr::Kadr, produkty::Grosze};

    fn papier(kanal: Kanal) -> Produkt {
        Produkt {
            kanal,
            format: kanal.to_string(),
            papier: "błysk".into(),
            biala_ramka: false,
            cena: Grosze(100),
            dluzszy_mm: 152.0,
            krotszy_mm: 102.0,
            tiraz: 1,
            jakosc_jpg: 95,
        }
    }

    fn sztuki(w: &Wybor) -> Vec<(ZdjecieId, Kanal, u32)> {
        w.pozycje().map(|(id, kanal, p)| (id, kanal, p.sztuki)).collect()
    }

    fn wybor(pozycje: &[(ZdjecieId, Kanal, u32)]) -> Wybor {
        let mut w = Wybor::default();
        pozycje.iter().for_each(|&(id, kanal, ile)| w.ustaw_sztuki(id, kanal, ile));
        w
    }

    #[test]
    fn zmiany_na_jednym_papierze() {
        let mut w = wybor(&[(1, 10, 3), (2, 20, 5), (9, 10, 7)]);
        let mut zmien = |zmiana| {
            assert_eq!(zmien(&mut w, &[1, 2], &[papier(10)], zmiana, |_| Some(1.5)), 0);
            sztuki(&w)
        };
        // Zdjęcie 9 nie jest zaznaczone, a papier 20 nie jest edytowany.
        assert_eq!(zmien(Zmiana::DoDruku), [(1, 10, 3), (2, 10, 1), (2, 20, 5), (9, 10, 7)]);
        assert_eq!(zmien(Zmiana::Wiecej), [(1, 10, 4), (2, 10, 2), (2, 20, 5), (9, 10, 7)]);
        for _ in 0..9 {
            zmien(Zmiana::Mniej);
        }
        assert_eq!(zmien(Zmiana::Mniej), [(1, 10, 1), (2, 10, 1), (2, 20, 5), (9, 10, 7)]);
        assert_eq!(zmien(Zmiana::Usun), [(2, 20, 5), (9, 10, 7)]);
        assert_eq!(zmien(Zmiana::Sztuki(4)), [(1, 10, 4), (2, 10, 4), (2, 20, 5), (9, 10, 7)]);
    }

    #[test]
    fn liczba_sztuk_na_wszystkich_papierach_nie_dodaje_nowych() {
        let papiery = [papier(10), papier(20)];
        let mut w = wybor(&[(1, 10, 3), (2, 10, 1), (2, 20, 5)]);
        zmien(&mut w, &[1, 2, 3], &papiery, Zmiana::Sztuki(2), |_| None);
        assert_eq!(sztuki(&w), [(1, 10, 2), (2, 10, 2), (2, 20, 2)]);
        zmien(&mut w, &[1, 2, 3], &papiery, Zmiana::Wiecej, |_| None);
        assert_eq!(sztuki(&w), [(1, 10, 3), (2, 10, 3), (2, 20, 3)]);
        zmien(&mut w, &[1, 3], &papiery, Zmiana::DoDruku, |_| None);
        assert_eq!(sztuki(&w), [(1, 10, 3), (1, 20, 1), (2, 10, 3), (2, 20, 3), (3, 10, 1), (3, 20, 1)]);
    }

    #[test]
    fn obrot_i_pelny_kadr() {
        let mut w = wybor(&[(1, 10, 1), (2, 10, 1)]);
        let znane = |id| (id == 1).then_some(1.5);
        // Zdjęcie 3 nie jest zamówione, więc nie ma czego obracać ani o czym mówić.
        assert_eq!(zmien(&mut w, &[1, 2, 3], &[papier(10)], Zmiana::Obroc, znane), 1);
        assert!(w.pozycja(1, 10).unwrap().w_poprzek && !w.pozycja(2, 10).unwrap().w_poprzek);
        zmien(&mut w, &[1, 2, 3], &[papier(10)], Zmiana::PelnyKadr(true), znane);
        assert!([1, 2].iter().all(|&id| w.pozycja(id, 10).unwrap().pelny) && w.pozycja(3, 10).is_none());
        // Do odbicia nie trzeba znać proporcji.
        assert_eq!(zmien(&mut w, &[1, 2, 3], &[papier(10)], Zmiana::Odbij { poziomo: true }, znane), 0);
        assert!([1, 2].iter().all(|&id| w.pozycja(id, 10).unwrap().obrobka.poziomo) && w.pozycja(3, 10).is_none());
    }

    fn inny<'a>(zdjecia: &'a [ZdjecieId], zrodla: &'a [Kanal], nowy: &'a Produkt, zamien: bool, sztuki: Option<u32>) -> InnyFormat<'a> {
        InnyFormat { zdjecia, zrodla, nowy, zamien, sztuki }
    }

    #[test]
    fn dodany_format_zostawia_obecne_odbitki() {
        let w = wybor(&[(1, 10, 3), (2, 30, 2), (9, 10, 1)]);
        let nowy = papier(30);
        let po = inny(&[1, 2, 3], &[10], &nowy, false, Some(2)).zastosuj(&w, &[10, 20], |_| None).unwrap();
        // Zdjęcie 2 miało już dwie sztuki na tym papierze, więc dostaje następne.
        assert_eq!(sztuki(&po.wybor), [(1, 10, 3), (1, 30, 2), (2, 30, 4), (3, 30, 2), (9, 10, 1)]);
        assert_eq!((po.formaty, po.pominiete), (vec![10, 20, 30], 0));
    }

    #[test]
    fn zamieniony_format_oddaje_swoje_miejsce() {
        let nowy = papier(50);
        let formaty = [10, 20, 30, 40];
        let w = wybor(&[(1, 20, 3), (2, 20, 1), (2, 30, 1)]);
        // Wszystkie zdjęcia z papieru 20 są zaznaczone, więc piąty papier wchodzi na jego miejsce.
        let zamiana = inny(&[1, 2, 3], &[20], &nowy, true, None);
        assert!(zamiana.zmiesci_sie(&w, &formaty));
        let po = zamiana.zastosuj(&w, &formaty, |_| None).unwrap();
        assert_eq!(sztuki(&po.wybor), [(1, 50, 3), (2, 30, 1), (2, 50, 1)]);
        assert_eq!(po.formaty, [10, 50, 30, 40]);

        // Zdjęcie 1 zostaje na starym papierze, więc piąty się nie mieści. Dodać też się nie da.
        for nie in [inny(&[2], &[20], &nowy, true, None), inny(&[1, 2], &[20], &nowy, false, Some(1))] {
            assert!(!nie.zmiesci_sie(&w, &formaty) && nie.zastosuj(&w, &formaty, |_| None).is_none());
        }
    }

    #[test]
    fn zamiana_wszystkich_papierow_na_jeden() {
        let w = wybor(&[(1, 10, 3), (1, 20, 2), (2, 20, 4), (3, 30, 1)]);
        let nowy = papier(20);
        let po = inny(&[1, 2], &[10, 20, 30], &nowy, true, None).zastosuj(&w, &[10, 20, 30], |_| None).unwrap();
        assert_eq!(sztuki(&po.wybor), [(1, 20, 5), (2, 20, 4), (3, 30, 1)]);
        assert_eq!(po.formaty, [20, 30]);
        let po = inny(&[1, 2], &[10, 20, 30], &nowy, true, Some(1)).zastosuj(&w, &[10, 20, 30], |_| None).unwrap();
        assert_eq!(sztuki(&po.wybor), [(1, 20, 1), (2, 20, 1), (3, 30, 1)]);
    }

    #[test]
    fn kadr_przechodzi_na_nowy_papier() {
        let mut w = wybor(&[(1, 10, 1), (2, 10, 1), (3, 10, 1)]);
        let kadr = Kadr { x: 0.1, y: 0.2, szer: 0.5, wys: 0.5 };
        w.ustaw_kadr(1, 10, kadr);
        w.ustaw_kadr(2, 10, kadr);
        w.ustaw_pelny(3, 10, true);
        let nowy = Produkt { dluzszy_mm: 178.0, krotszy_mm: 127.0, ..papier(20) };
        let po = inny(&[1, 2, 3], &[10], &nowy, true, None).zastosuj(&w, &[10], |id| (id != 2).then_some(1.5)).unwrap();
        assert!(po.wybor.pozycja(1, 20).unwrap().kadr.is_some_and(|k| k.poprawny()));
        assert!(po.wybor.pozycja(3, 20).unwrap().pelny);
        // Kadr zdjęcia 2 by przepadł, więc zostaje ono na starym papierze razem z formatem.
        assert_eq!((po.pominiete, po.wybor.pozycja(2, 10).unwrap().kadr), (1, Some(kadr)));
        assert_eq!(po.formaty, [10, 20]);
    }
}
