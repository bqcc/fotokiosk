//! Dni i miesiące po polsku, zakres dat i kalendarz do jego wybierania.

/// Rok, miesiąc i dzień, oba od 1. W tej kolejności, więc wcześniejszy dzień jest mniejszy.
pub type Dzien = (u16, u16, u16);
pub type Miesiac = (u16, u16);

pub const DNI_TYGODNIA: [&str; 7] = ["Pn", "Wt", "Śr", "Cz", "Pt", "Sb", "Nd"];

const MIESIACE: [(&str, &str); 12] = [
    ("Styczeń", "stycznia"),
    ("Luty", "lutego"),
    ("Marzec", "marca"),
    ("Kwiecień", "kwietnia"),
    ("Maj", "maja"),
    ("Czerwiec", "czerwca"),
    ("Lipiec", "lipca"),
    ("Sierpień", "sierpnia"),
    ("Wrzesień", "września"),
    ("Październik", "października"),
    ("Listopad", "listopada"),
    ("Grudzień", "grudnia"),
];

fn nazwy(miesiac: u16) -> (&'static str, &'static str) {
    MIESIACE[usize::from(miesiac.clamp(1, 12)) - 1]
}

pub fn miesiac((rok, miesiac, _): Dzien) -> Miesiac {
    (rok, miesiac)
}

/// „Lipiec 2026”.
pub fn nazwa_miesiaca((rok, miesiac): Miesiac) -> String {
    format!("{} {rok}", nazwy(miesiac).0)
}

/// „24 lipca 2026”.
pub fn slownie((rok, miesiac, dzien): Dzien) -> String {
    format!("{dzien} {} {rok}", nazwy(miesiac).1)
}

/// „24.07.2026”.
pub fn krotko((rok, miesiac, dzien): Dzien) -> String {
    format!("{dzien:02}.{miesiac:02}.{rok}")
}

pub fn nastepny((rok, miesiac): Miesiac) -> Miesiac {
    if miesiac >= 12 { (rok + 1, 1) } else { (rok, miesiac + 1) }
}

pub fn poprzedni((rok, miesiac): Miesiac) -> Miesiac {
    if miesiac <= 1 { (rok.saturating_sub(1), 12) } else { (rok, miesiac - 1) }
}

pub fn ile_dni((rok, miesiac): Miesiac) -> u16 {
    match miesiac {
        2 if rok % 4 == 0 && (rok % 100 != 0 || rok % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Dzień tygodnia pierwszego dnia miesiąca. Zero to poniedziałek.
pub fn pierwszy_dzien_tygodnia((rok, miesiac): Miesiac) -> usize {
    // Wzór Sakamoto, w którym zero to niedziela.
    const PRZESUNIECIA: [u32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let r = u32::from(rok) - u32::from(miesiac < 3);
    let niedziela_zero = (r + r / 4 - r / 100 + r / 400 + PRZESUNIECIA[usize::from(miesiac) - 1] + 1) % 7;
    (niedziela_zero as usize + 6) % 7
}

/// Które zdjęcia widać w trybie „wg daty” i w jakiej kolejności.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Filtr {
    pub od_najstarszych: bool,
    /// Pierwszy i ostatni dzień zakresu, razem z nimi. `None`: bez ograniczenia z tej strony.
    pub od: Option<Dzien>,
    pub do_: Option<Dzien>,
}

impl Filtr {
    pub fn ma_zakres(&self) -> bool {
        self.od.is_some() || self.do_.is_some()
    }

    /// Zdjęcie bez daty widać tylko wtedy, gdy nie ma zakresu.
    pub fn przepuszcza(&self, dzien: Option<Dzien>) -> bool {
        match dzien {
            Some(d) => self.od.is_none_or(|od| d >= od) && self.do_.is_none_or(|do_| d <= do_),
            None => !self.ma_zakres(),
        }
    }

    /// Klient dotknął dnia w kalendarzu. `koniec`: wybiera teraz ostatni dzień zakresu.
    /// Początek nigdy nie wypada po końcu.
    pub fn wybierz(&mut self, dzien: Dzien, koniec: bool) {
        match koniec {
            false => {
                self.od = Some(dzien);
                self.do_ = self.do_.filter(|&d| d >= dzien);
            }
            true => match self.od.filter(|&od| od > dzien) {
                Some(od) => (self.od, self.do_) = (Some(dzien), Some(od)),
                None => self.do_ = Some(dzien),
            },
        }
    }

    /// „od 1 lipca 2026 do 24 lipca 2026”. Puste bez zakresu.
    pub fn opis_zakresu(&self) -> String {
        match (self.od, self.do_) {
            (Some(od), Some(do_)) if od == do_ => format!("z dnia {}", slownie(od)),
            (Some(od), Some(do_)) => format!("od {} do {}", slownie(od), slownie(do_)),
            (Some(od), None) => format!("od {}", slownie(od)),
            (None, Some(do_)) => format!("do {}", slownie(do_)),
            (None, None) => String::new(),
        }
    }
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn napisy() {
        let d = (2026, 7, 4);
        assert_eq!(nazwa_miesiaca(miesiac(d)), "Lipiec 2026");
        assert_eq!((slownie(d), krotko(d)), ("4 lipca 2026".into(), "04.07.2026".into()));
    }

    #[test]
    fn kalendarz() {
        assert_eq!((nastepny((2026, 12)), poprzedni((2027, 1))), ((2027, 1), (2026, 12)));
        assert_eq!([(2024, 2), (2026, 2), (1900, 2), (2000, 2), (2026, 4), (2026, 12)].map(ile_dni), [29, 28, 28, 29, 30, 31]);
        // Sprawdzone z kalendarzem: 1.12.2026 to wtorek, 1.03.2026 niedziela, 1.02.2024 czwartek.
        assert_eq!([(2026, 12), (2026, 3), (2024, 2)].map(pierwszy_dzien_tygodnia), [1, 6, 3]);
        // Każdy miesiąc zaczyna się tam, gdzie skończył się poprzedni.
        let mut m = (1999, 1);
        while m < (2031, 1) {
            let dalej = nastepny(m);
            assert_eq!((pierwszy_dzien_tygodnia(m) + usize::from(ile_dni(m))) % 7, pierwszy_dzien_tygodnia(dalej), "{m:?}");
            m = dalej;
        }
    }

    #[test]
    fn zakres_dat() {
        let (a, b, c) = ((2025, 12, 31), (2026, 1, 1), (2026, 7, 4));
        let mut f = Filtr::default();
        assert!(f.przepuszcza(Some(a)) && f.przepuszcza(None) && f.opis_zakresu().is_empty());
        f.wybierz(b, false);
        assert!(!f.przepuszcza(Some(a)) && f.przepuszcza(Some(b)) && f.przepuszcza(Some(c)) && !f.przepuszcza(None));
        assert_eq!(f.opis_zakresu(), "od 1 stycznia 2026");
        // Koniec przed początkiem zamienia je miejscami.
        f.wybierz(a, true);
        assert_eq!((f.od, f.do_), (Some(a), Some(b)));
        assert!(!f.przepuszcza(Some(c)));
        assert_eq!(f.opis_zakresu(), "od 31 grudnia 2025 do 1 stycznia 2026");
        // Nowy początek po końcu zaczyna zakres od nowa.
        f.wybierz(c, false);
        assert_eq!((f.od, f.do_), (Some(c), None));
        f.wybierz(c, true);
        assert_eq!(f.opis_zakresu(), "z dnia 4 lipca 2026");
    }
}
