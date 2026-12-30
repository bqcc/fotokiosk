//! Własna numeracja zleceń, od 1 do 999 i od początku.
//!
//! Maszyna nie drukuje zlecenia, którego numer widziała niedawno, i nikt nie widzi błędu.
//! Dlatego licznik pamięta daty, a zgubiony albo uszkodzony plik zgłasza, zamiast zaczynać od 1.

use crate::pliki;
use jiff::{ToSpan, Zoned, civil::DateTime};
use std::{
    collections::HashSet,
    fs::{self, File},
    os::windows::fs::OpenOptionsExt,
    path::PathBuf,
    time::Duration,
};

const NAJWYZSZY: u16 = 999;
/// Maszyna odrzuciła numer jeszcze po około 27 godzinach. Bierzemy zapas.
const OCHRONA_DNI: i64 = 3;
const CZAS: &str = "%Y-%m-%dT%H:%M:%S";
/// Tyle ostatnich wpisów zostaje w pliku.
const PAMIETANE: usize = 2000;

pub struct Licznik {
    plik: PathBuf,
}

impl Licznik {
    pub fn nowy(plik: PathBuf) -> Self {
        Self { plik }
    }

    /// Jednorazowo przy uruchamianiu kiosku: ostatni numer użyty dotąd przez SPC.
    pub fn ustaw(&self, ostatni: u16) -> Result<(), String> {
        if !(1..=NAJWYZSZY).contains(&ostatni) {
            return Err(format!("Numer zlecenia ma być od 1 do {NAJWYZSZY}"));
        }
        let _blokada = self.zablokuj()?;
        let mut wpisy = if self.plik.exists() { self.czytaj()? } else { Vec::new() };
        wpisy.push((ostatni, Zoned::now().datetime()));
        self.zapisz(&wpisy)
    }

    /// Czy plik licznika jest na miejscu i da się go odczytać.
    pub fn sprawdz(&self) -> Result<(), String> {
        self.czytaj().map(drop)
    }

    /// Rezerwuje kolejny numer: zapisuje go na dysku, zanim ktokolwiek go użyje.
    /// `zajety` mówi, czy jest już folder z takim zleceniem.
    pub fn nastepny(&self, zajety: impl Fn(u16) -> bool) -> Result<u16, String> {
        self.nastepny_o(Zoned::now().datetime(), zajety)
    }

    fn nastepny_o(&self, teraz: DateTime, zajety: impl Fn(u16) -> bool) -> Result<u16, String> {
        let _blokada = self.zablokuj()?;
        let mut wpisy = self.czytaj()?;
        let granica = teraz.saturating_sub(OCHRONA_DNI.days());
        let niedawne: HashSet<u16> = wpisy.iter().filter(|w| w.1 > granica).map(|w| w.0).collect();
        let ostatni = wpisy.last().map_or(0, |w| w.0);
        let numer = (0..NAJWYZSZY)
            .map(|i| (ostatni + i) % NAJWYZSZY + 1)
            .find(|n| !niedawne.contains(n) && !zajety(*n))
            .ok_or("Brak wolnych numerów zleceń: wszystkie są zajęte albo użyte w ostatnich dniach")?;
        wpisy.push((numer, teraz));
        self.zapisz(&wpisy)?;
        Ok(numer)
    }

    /// Dwa programy nie mogą wziąć tego samego numeru.
    fn zablokuj(&self) -> Result<File, String> {
        let plik = pliki::z_dopiskiem(&self.plik, ".blokada");
        let mut otworz = File::options();
        otworz.create(true).truncate(false).write(true).share_mode(0);
        pliki::powtarzaj(Duration::from_secs(10), || otworz.open(&plik))
            .map_err(|e| format!("Licznik zleceń jest zajęty: {e}"))
    }

    fn czytaj(&self) -> Result<Vec<(u16, DateTime)>, String> {
        let gdzie = self.plik.display();
        let tekst = fs::read_to_string(&self.plik).map_err(|e| format!("Nie można odczytać licznika {gdzie}: {e}"))?;
        let wpis = |wiersz: &str| {
            let (numer, kiedy) = wiersz.split_once(';')?;
            let numer = numer.parse().ok().filter(|n| (1..=NAJWYZSZY).contains(n))?;
            Some((numer, DateTime::strptime(CZAS, kiedy).ok()?))
        };
        let wpisy: Option<Vec<_>> = tekst.lines().filter(|w| !w.is_empty()).map(wpis).collect();
        wpisy.filter(|w| !w.is_empty()).ok_or_else(|| {
            format!("Plik licznika {gdzie} jest uszkodzony. Poprzednia wersja jest obok, z dopiskiem .poprzedni")
        })
    }

    fn zapisz(&self, wpisy: &[(u16, DateTime)]) -> Result<(), String> {
        let ostatnie = &wpisy[wpisy.len().saturating_sub(PAMIETANE)..];
        let tekst: String = ostatnie.iter().map(|(n, k)| format!("{n};{}\r\n", k.strftime(CZAS))).collect();
        pliki::podmien(&self.plik, tekst.as_bytes())
            .map_err(|e| format!("Nie można zapisać licznika {}: {e}", self.plik.display()))
    }
}

#[cfg(test)]
mod testy {
    use super::*;
    use jiff::civil::date;

    fn licznik(nazwa: &str) -> Licznik {
        Licznik::nowy(crate::folder_testowy(nazwa).join("licznik.txt"))
    }

    #[test]
    fn po_kolei_przez_999_i_z_pominieciem_uzytych() {
        let l = licznik("licznik-kolejnosc");
        l.ustaw(655).unwrap();
        assert_eq!(l.nastepny(|_| false).unwrap(), 656);
        assert_eq!(Licznik::nowy(l.plik.clone()).nastepny(|_| false).unwrap(), 657);
        assert_eq!(l.nastepny(|n| n < 660).unwrap(), 660);
        l.ustaw(998).unwrap();
        assert_eq!(l.nastepny(|_| false).unwrap(), 999);
        assert_eq!(l.nastepny(|_| false).unwrap(), 1);
        assert!(l.nastepny(|_| true).unwrap_err().contains("Brak wolnych"));
        assert!(l.ustaw(0).is_err() && l.ustaw(1000).is_err());
        // Po nieudanej próbie nic nie zostało zarezerwowane.
        assert_eq!(l.nastepny(|_| false).unwrap(), 2);
    }

    #[test]
    fn numer_wraca_dopiero_po_trzech_dniach() {
        let l = licznik("licznik-dni");
        let start = date(2026, 12, 28).at(12, 0, 0, 0);
        fs::write(&l.plik, "5;2026-12-28T12:00:00\r\n6;2026-12-28T12:00:00\r\n4;2026-12-28T12:00:01\r\n").unwrap();
        assert_eq!(l.nastepny_o(start + 2.days(), |_| false).unwrap(), 7);
        fs::write(&l.plik, "5;2026-12-28T12:00:00\r\n4;2026-12-28T12:00:01\r\n").unwrap();
        assert_eq!(l.nastepny_o(start + 3.days(), |_| false).unwrap(), 5);
        // Ten sam zapis co w module C#, z poprzednią wersją obok.
        let wpisy = "5;2026-12-28T12:00:00\r\n4;2026-12-28T12:00:01\r\n5;2026-12-31T12:00:00\r\n";
        assert_eq!(fs::read_to_string(&l.plik).unwrap(), wpisy);
        assert_eq!(fs::read(pliki::z_dopiskiem(&l.plik, ".poprzedni")).unwrap(), wpisy.as_bytes()[..46]);
    }

    #[test]
    fn brak_i_uszkodzenie_pliku_nie_zaczynaja_od_jeden() {
        let l = licznik("licznik-uszkodzony");
        assert!(l.nastepny(|_| false).is_err());
        assert!(!l.plik.exists());
        for zle in ["", "\0\0\0\0", "12", "12;kiedys", "1000;2026-12-28T12:00:00", "5;2026-12-28T12:00:00\r\n6;2026-1"] {
            fs::write(&l.plik, zle).unwrap();
            assert!(l.nastepny(|_| false).unwrap_err().contains("uszkodzony"), "{zle:?}");
            assert!(l.ustaw(7).is_err(), "{zle:?}");
            assert_eq!(fs::read_to_string(&l.plik).unwrap(), zle);
        }
    }

    #[test]
    fn osiem_watkow_nie_dostaje_powtorek() {
        let l = licznik("licznik-watki");
        l.ustaw(100).unwrap();
        let numery: Vec<u16> = std::thread::scope(|s| {
            let watki: Vec<_> =
                (0..8).map(|_| s.spawn(|| (0..5).map(|_| l.nastepny(|_| false).unwrap()).collect::<Vec<_>>())).collect();
            watki.into_iter().flat_map(|w| w.join().unwrap()).collect()
        });
        assert_eq!(numery.iter().collect::<HashSet<_>>(), (101..=140).collect::<Vec<_>>().iter().collect());
    }
}
