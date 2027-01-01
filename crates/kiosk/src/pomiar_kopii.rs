//! Klient na niby: przewija, zatrzymuje się i wybiera zdjęcia, a program mierzy, jak długo czeka
//! na obraz i kiedy jego zdjęcia mają kopie. Razem z wolnym nośnikiem na niby
//! (`FOTOKIOSK_HAMULEC`) pozwala porównać sposoby kopiowania. Tylko w wersji do prób.
//!
//! `FOTOKIOSK_WYBOR`: ile pierwszych zdjęć klient wybiera naraz w drugiej sekundzie.
//! `FOTOKIOSK_BEZ_KOPII`: program niczego nie kopiuje. Z tym porównuje się resztę.

use crate::aplikacja::Kiosk;
use gpui::Context;
use rdzen::wybor::{ZdjecieId, plik};
use std::{collections::HashMap, path::PathBuf};

const RUNDA: f64 = 2.0;
const PRZEWIJANIE: f64 = 0.6;
const PREDKOSC: f32 = 3000.0;
/// Chwila w rundzie, w której klient dotyka zdjęć.
const DOTYK: f64 = 1.3;
const RUND: usize = 30;
const NAJDLUZEJ: f64 = 400.0;

pub fn bez_kopii() -> bool {
    std::env::var_os("FOTOKIOSK_BEZ_KOPII").is_some()
}

#[derive(Default)]
pub struct Scenariusz {
    plik: PathBuf,
    od: f64,
    poprzednia: f64,
    runda: usize,
    /// W tej rundzie klient zobaczył już wszystkie zdjęcia na ekranie i wszystkie ostro.
    widac: bool,
    ostro: bool,
    dotknal: bool,
    naraz: bool,
    klatki: Vec<f64>,
    do_widac: Vec<f64>,
    do_ostro: Vec<f64>,
    /// Zdjęcia na ekranie podczas postojów, klatka po klatce: wszystkie, z podglądem i ostre.
    na_postoju: [usize; 3],
    bez_kopii: HashMap<ZdjecieId, f64>,
    do_kopii: Vec<f64>,
    wybrane_naraz: usize,
    zaladowane: Option<f64>,
    kopie_po_minucie: (usize, usize),
    koniec: bool,
}

fn procent(dane: &mut [f64], p: usize) -> f64 {
    dane.sort_by(f64::total_cmp);
    dane.get(dane.len().saturating_sub(1) * p / 100).copied().unwrap_or(f64::NAN)
}

impl Scenariusz {
    pub fn nowy(plik: PathBuf) -> Self {
        Self { plik, runda: usize::MAX, ..Self::default() }
    }

    pub fn klatka(&mut self, k: &mut Kiosk, czas: f64, cx: &mut Context<Kiosk>) {
        let widoczne = k.siatka.widoczne(k.przewiniecie, k.wysokosc_listy());
        if widoczne.is_empty() || self.koniec {
            return;
        }
        let na_ekranie = k.kolejnosc[widoczne].to_vec();
        if self.od == 0.0 {
            (self.od, self.poprzednia) = (czas, czas);
        }
        let dt = czas - std::mem::replace(&mut self.poprzednia, czas);
        let t = czas - self.od;
        let skopiowane: Vec<_> =
            self.bez_kopii.keys().copied().filter(|&id| nosniki::ma_kopie(&k.zdjecia[plik(id)].sciezka)).collect();
        for id in skopiowane {
            self.do_kopii.extend(self.bez_kopii.remove(&id).map(|od| czas - od));
        }
        if self.zaladowane.is_none() && k.lista_gotowa && k.do_poznania() == 0 {
            self.zaladowane = Some(t);
        }
        let runda = (t / RUNDA) as usize;
        if runda >= RUND {
            if self.kopie_po_minucie.1 == 0 {
                self.kopie_po_minucie = (self.do_kopii.len(), self.do_kopii.len() + self.bez_kopii.len());
            }
            if (self.bez_kopii.is_empty() || bez_kopii()) && self.zaladowane.is_some() || t > NAJDLUZEJ {
                self.zapisz(t);
                cx.quit();
            }
            return;
        }
        self.klatki.push(dt * 1000.0);
        let w_rundzie = t - runda as f64 * RUNDA;
        if runda != self.runda {
            // Czego klient nie doczekał się do końca postoju, liczy się jako cały postój.
            self.koniec_postoju();
            (self.runda, self.widac, self.ostro, self.dotknal) = (runda, false, false, false);
        }
        if w_rundzie < PRZEWIJANIE {
            k.przewiniecie += PREDKOSC * dt as f32;
            return;
        }
        let czeka = (w_rundzie - PRZEWIJANIE) * 1000.0;
        let jest = |id: &ZdjecieId| k.podglady.daj(*id).is_some() || k.podglady.uszkodzone(*id);
        if !self.widac && na_ekranie.iter().all(jest) {
            self.widac = true;
            self.do_widac.push(czeka);
        }
        let ostre = na_ekranie.iter().filter(|&&id| k.podglady.dokladny_gotowy(id)).count();
        let ile = [na_ekranie.len(), na_ekranie.iter().filter(|id| jest(id)).count(), ostre];
        self.na_postoju.iter_mut().zip(ile).for_each(|(suma, ile)| *suma += ile);
        if !self.ostro && na_ekranie.iter().all(|&id| k.podglady.dokladny_gotowy(id)) {
            self.ostro = true;
            self.do_ostro.push(czeka);
        }
        if runda == 1 && !std::mem::replace(&mut self.naraz, true) {
            let ile = std::env::var("FOTOKIOSK_WYBOR").ok().and_then(|i| i.parse().ok()).unwrap_or(0);
            let wybrane: Vec<_> = k.kolejnosc.iter().copied().filter(|&id| !k.uszkodzone(id)).take(ile).collect();
            self.wybrane_naraz = wybrane.len();
            wybrane.into_iter().for_each(|id| self.wybierz(k, id, czas));
        }
        if w_rundzie > DOTYK && !std::mem::replace(&mut self.dotknal, true) {
            let srodek = na_ekranie.len() / 2;
            na_ekranie[srodek..].iter().take(2).for_each(|&id| self.wybierz(k, id, czas));
        }
    }

    fn wybierz(&mut self, k: &mut Kiosk, id: ZdjecieId, czas: f64) {
        if !k.uszkodzone(id) && k.pozycja(id).is_none() {
            let kanal = k.kanal();
            k.wybor.zmien_sztuki(id, kanal, 1);
            self.bez_kopii.insert(id, czas);
        }
    }

    fn koniec_postoju(&mut self) {
        if self.runda == usize::MAX {
            return;
        }
        let caly = (RUNDA - PRZEWIJANIE) * 1000.0;
        if !self.widac {
            self.do_widac.push(caly);
        }
        if !self.ostro {
            self.do_ostro.push(caly);
        }
    }

    fn zapisz(&mut self, t: f64) {
        self.koniec = true;
        self.koniec_postoju();
        let zgubione = self.klatki.iter().filter(|&&ms| ms > 25.0).count();
        let (gotowe, wszystkie) = self.kopie_po_minucie;
        let raport = format!(
            "widac {:.0}/{:.0} ostro {:.0}/{:.0} podglad {:.1}% ostre {:.1}% klatki95 {:.1} zgubione {} zaladowane {:.0} kopia {:.1}/{:.1} po60s {gotowe}/{wszystkie} koniec {:.0} nosnik {} MB\n",
            procent(&mut self.do_widac, 50),
            procent(&mut self.do_widac, 95),
            procent(&mut self.do_ostro, 50),
            procent(&mut self.do_ostro, 95),
            self.na_postoju[1] as f64 / self.na_postoju[0] as f64 * 100.0,
            self.na_postoju[2] as f64 / self.na_postoju[0] as f64 * 100.0,
            procent(&mut self.klatki, 95),
            zgubione,
            self.zaladowane.unwrap_or(f64::NAN),
            procent(&mut self.do_kopii, 50),
            procent(&mut self.do_kopii, 95),
            t,
            nosniki::hamulec::przeczytane() >> 20,
        );
        if let Err(e) = std::fs::write(&self.plik, raport) {
            eprintln!("Nie zapisano pomiaru: {e}");
        }
    }
}
