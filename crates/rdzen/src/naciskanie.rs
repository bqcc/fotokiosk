//! Naciskanie przycisków poza listą zdjęć.
//!
//! GPUI uznaje dotyk za kliknięcie dopiero po puszczeniu i tylko wtedy, gdy palec nie drgnął
//! o więcej niż 8 pikseli (2 mm). Klient nie widział więc, że przycisk zareagował, a drżąca
//! ręka w ogóle go nie naciskała. Tutaj przycisk zmienia wygląd od razu pod palcem i działa,
//! dopóki palec puści go nad nim.

use crate::Prostokat;

/// O tyle palec może zjechać z przycisku i nadal go naciska. Na kiosku 16 pikseli to 4 mm.
const ZAPAS: f32 = 16.0;
/// Na przewijanej liście dalszy ruch oznacza przewijanie, a nie naciśnięcie.
const LUZ: f32 = 20.0;

type Palec = u32;

/// Co jest pod palcem w chwili dotknięcia.
#[derive(Clone, Debug, PartialEq)]
pub struct Przycisk<K> {
    pub klucz: K,
    pub pole: Prostokat,
    /// Leży na liście, którą można przewinąć, zaczynając od przycisku.
    pub przewijany: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reakcja {
    /// Zdarzenie obsłużone, nic więcej się nie dzieje.
    Nic,
    /// Kliknąć w tym miejscu.
    Klik { x: f32, y: f32 },
    /// To jednak przewijanie. Palec zaczął w tym miejscu i dalej należy do GPUI.
    Oddaj { x: f32, y: f32 },
    /// Palec nie dotknął żadnego przycisku.
    Obcy,
}

struct Nacisk<K> {
    palec: Palec,
    przycisk: Przycisk<K>,
    od: (f32, f32),
    nad: bool,
}

pub struct Naciskanie<K> {
    nacisk: Option<Nacisk<K>>,
}

impl<K> Default for Naciskanie<K> {
    fn default() -> Self {
        Self { nacisk: None }
    }
}

impl<K> Naciskanie<K> {
    /// Przycisk, który ma wyglądać na wciśnięty.
    pub fn wcisniety(&self) -> Option<&K> {
        self.nacisk.as_ref().filter(|n| n.nad).map(|n| &n.przycisk.klucz)
    }

    /// Przycisk, od którego zaczął palec, nawet jeśli chwilowo z niego zjechał.
    pub fn trzymany(&self) -> Option<&K> {
        self.nacisk.as_ref().map(|n| &n.przycisk.klucz)
    }

    /// `pierwszy`: żaden inny palec nie dotyka teraz ekranu.
    pub fn nacisk(&mut self, palec: Palec, x: f32, y: f32, na: Option<Przycisk<K>>, pierwszy: bool) -> Reakcja {
        if pierwszy {
            // Gdyby system zgubił puszczenie poprzedniego palca, przycisk nie może zostać wciśnięty.
            self.nacisk = None;
        }
        if self.nacisk.is_some() {
            // Drugi palec albo oparta dłoń nie naciska niczego więcej.
            return Reakcja::Nic;
        }
        let Some(przycisk) = na else { return Reakcja::Obcy };
        self.nacisk = Some(Nacisk { palec, przycisk, od: (x, y), nad: true });
        Reakcja::Nic
    }

    pub fn ruch(&mut self, palec: Palec, x: f32, y: f32) -> Reakcja {
        let Some(n) = self.nacisk.as_mut().filter(|n| n.palec == palec) else { return Reakcja::Obcy };
        let (x0, y0) = n.od;
        if n.przycisk.przewijany && (x - x0).hypot(y - y0) > LUZ {
            self.nacisk = None;
            return Reakcja::Oddaj { x: x0, y: y0 };
        }
        n.nad = n.przycisk.pole.powieksz(ZAPAS).zawiera(x, y);
        Reakcja::Nic
    }

    pub fn puszczenie(&mut self, palec: Palec, x: f32, y: f32) -> Reakcja {
        let ruch = self.ruch(palec, x, y);
        if ruch != Reakcja::Nic {
            return ruch;
        }
        match self.nacisk.take() {
            // Klik w miejscu dotknięcia: ono na pewno leży na przycisku.
            Some(n) if n.nad => Reakcja::Klik { x: n.od.0, y: n.od.1 },
            _ => Reakcja::Nic,
        }
    }

    /// System odebrał palec. Przycisk wraca do zwykłego wyglądu bez kliknięcia.
    pub fn anulowanie(&mut self, palec: Palec) -> Reakcja {
        match self.nacisk.take_if(|n| n.palec == palec) {
            Some(_) => Reakcja::Nic,
            None => Reakcja::Obcy,
        }
    }
}

#[cfg(test)]
mod testy {
    use super::*;

    fn na(klucz: &'static str, przewijany: bool) -> Option<Przycisk<&'static str>> {
        Some(Przycisk { klucz, pole: Prostokat { x: 100.0, y: 100.0, szer: 200.0, wys: 72.0 }, przewijany })
    }

    #[test]
    fn widac_nacisniecie_od_razu_a_klik_po_puszczeniu() {
        let mut n = Naciskanie::default();
        assert_eq!(n.nacisk(1, 150.0, 130.0, na("dalej", false), true), Reakcja::Nic);
        assert_eq!(n.wcisniety(), Some(&"dalej"));
        assert_eq!(n.puszczenie(1, 150.0, 130.0), Reakcja::Klik { x: 150.0, y: 130.0 });
        assert_eq!(n.wcisniety(), None);
    }

    #[test]
    fn drzacy_palec_nadal_naciska() {
        let mut n = Naciskanie::default();
        n.nacisk(1, 280.0, 160.0, na("dalej", false), true);
        // 30 pikseli ruchu, na końcu tuż za krawędzią przycisku.
        assert_eq!(n.ruch(1, 310.0, 165.0), Reakcja::Nic);
        assert_eq!(n.wcisniety(), Some(&"dalej"));
        assert_eq!(n.puszczenie(1, 310.0, 165.0), Reakcja::Klik { x: 280.0, y: 160.0 });
    }

    #[test]
    fn zjechanie_z_przycisku_rezygnuje_a_powrot_nie() {
        let mut n = Naciskanie::default();
        n.nacisk(1, 150.0, 130.0, na("zakoncz", false), true);
        n.ruch(1, 150.0, 400.0);
        assert_eq!(n.wcisniety(), None);
        n.ruch(1, 150.0, 140.0);
        assert_eq!(n.wcisniety(), Some(&"zakoncz"));
        assert_eq!(n.puszczenie(1, 150.0, 400.0), Reakcja::Nic);
        assert_eq!(n.wcisniety(), None);
    }

    #[test]
    fn na_przewijanej_liscie_ruch_przewija() {
        let mut n = Naciskanie::default();
        n.nacisk(1, 150.0, 130.0, na("mat", true), true);
        assert_eq!(n.ruch(1, 150.0, 118.0), Reakcja::Nic);
        assert_eq!(n.ruch(1, 150.0, 100.0), Reakcja::Oddaj { x: 150.0, y: 130.0 });
        assert_eq!(n.wcisniety(), None);
        // Od tej chwili palec należy do GPUI.
        assert_eq!(n.ruch(1, 150.0, 60.0), Reakcja::Obcy);
        assert_eq!(n.puszczenie(1, 150.0, 60.0), Reakcja::Obcy);
    }

    #[test]
    fn obcy_drugi_i_zgubiony_palec() {
        let mut n = Naciskanie::default();
        assert_eq!(n.nacisk(1, 5.0, 5.0, None, true), Reakcja::Obcy);
        assert_eq!(n.puszczenie(1, 5.0, 5.0), Reakcja::Obcy);
        n.nacisk(2, 150.0, 130.0, na("dalej", false), true);
        assert_eq!(n.nacisk(3, 160.0, 130.0, na("dalej", false), false), Reakcja::Nic);
        assert_eq!(n.puszczenie(3, 160.0, 130.0), Reakcja::Obcy);
        assert_eq!(n.wcisniety(), Some(&"dalej"));
        assert_eq!(n.anulowanie(2), Reakcja::Nic);
        assert_eq!(n.wcisniety(), None);
        // Puszczenie palca 4 nie dotarło.
        n.nacisk(4, 150.0, 130.0, na("dalej", false), true);
        assert_eq!(n.nacisk(5, 5.0, 5.0, None, true), Reakcja::Obcy);
        assert_eq!(n.wcisniety(), None);
    }
}
