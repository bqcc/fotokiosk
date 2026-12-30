//! Klawiatura ekranowa: jakie ma klawisze i co się dzieje z tekstem po naciśnięciu.
//! Rysuje ją program, więc ten sam moduł obsłuży każde pole do wpisywania.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Klawisz {
    Znak(char),
    /// Kasuje ostatni znak.
    Cofnij,
    /// Kasuje wszystko.
    Wyczysc,
    /// Następna litera będzie duża.
    Shift,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Uklad {
    /// Same cyfry, jak w telefonie i bankomacie.
    Cyfry,
    /// Litery z polskimi znakami w osobnym rzędzie, cyfry i podstawowe znaki. Bez ukrytych
    /// warstw: wszystko widać od razu.
    Qwerty,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Klawiatura {
    uklad: Uklad,
    tekst: String,
    /// Tyle znaków mieści pole.
    najwiecej: usize,
    shift: bool,
    /// Klient jeszcze niczego nie wpisał: pierwszy znak zastępuje to, co było w polu.
    nietknieta: bool,
}

/// Klawisz i jego szerokość, gdzie 1 to zwykły klawisz z literą.
pub type Rzad = Vec<(Klawisz, f32)>;

impl Klawiatura {
    /// `tekst`: co jest w polu na początku.
    pub fn nowa(uklad: Uklad, tekst: impl Into<String>, najwiecej: usize) -> Self {
        Self { uklad, tekst: tekst.into(), najwiecej, shift: false, nietknieta: true }
    }

    pub fn tekst(&self) -> &str {
        &self.tekst
    }

    /// Wpisana liczba. `None`, gdy pole jest puste albo nie ma w nim liczby.
    pub fn liczba(&self) -> Option<u32> {
        self.tekst.parse().ok()
    }

    /// Pierwszy znak zastąpi to, co jest w polu.
    pub fn nietknieta(&self) -> bool {
        self.nietknieta
    }

    pub fn shift(&self) -> bool {
        self.shift
    }

    pub fn rzedy(&self) -> Vec<Rzad> {
        use Klawisz::*;
        let znaki = |z: &str| -> Rzad { z.chars().map(|c| (Znak(self.wielkosc(c)), 1.0)).collect() };
        match self.uklad {
            Uklad::Cyfry => vec![
                znaki("123"),
                znaki("456"),
                znaki("789"),
                vec![(Wyczysc, 1.0), (Znak('0'), 1.0), (Cofnij, 1.0)],
            ],
            Uklad::Qwerty => {
                let mut dolny = vec![(Shift, 1.5)];
                dolny.extend(znaki("zxcvbnm"));
                dolny.push((Cofnij, 1.5));
                let mut spacja = znaki("-_");
                spacja.push((Znak(' '), 5.0));
                spacja.extend(znaki(".,@"));
                vec![znaki("1234567890"), znaki("qwertyuiop"), znaki("asdfghjkl"), dolny, znaki("ąćęłńóśźż"), spacja]
            }
        }
    }

    fn wielkosc(&self, c: char) -> char {
        if self.shift { c.to_uppercase().next().unwrap_or(c) } else { c }
    }

    pub fn nacisnij(&mut self, klawisz: Klawisz) {
        match klawisz {
            Klawisz::Shift => {
                self.shift = !self.shift;
                // Pole nadal czeka na pierwszy znak.
                return;
            }
            Klawisz::Wyczysc => self.tekst.clear(),
            Klawisz::Cofnij => _ = self.tekst.pop(),
            Klawisz::Znak(c) => {
                // Zero przed liczbą nic nie znaczy, więc następna cyfra je zastępuje.
                if self.nietknieta || self.uklad == Uklad::Cyfry && self.tekst == "0" {
                    self.tekst.clear();
                }
                if self.tekst.chars().count() < self.najwiecej {
                    self.tekst.push(c);
                }
                if c.is_alphabetic() {
                    self.shift = false;
                }
            }
        }
        self.nietknieta = false;
    }
}

#[cfg(test)]
mod testy {
    use super::*;

    fn wpisz(k: &mut Klawiatura, tekst: &str) {
        tekst.chars().for_each(|c| k.nacisnij(Klawisz::Znak(c)));
    }

    #[test]
    fn liczba_sztuk() {
        let mut k = Klawiatura::nowa(Uklad::Cyfry, "1", 3);
        assert_eq!(k.liczba(), Some(1));
        // Pierwsza cyfra zastępuje dotychczasową liczbę, następne się dopisują.
        wpisz(&mut k, "25");
        assert_eq!(k.liczba(), Some(25));
        wpisz(&mut k, "07");
        assert_eq!(k.tekst(), "250");
        k.nacisnij(Klawisz::Cofnij);
        assert_eq!(k.tekst(), "25");
        k.nacisnij(Klawisz::Wyczysc);
        assert_eq!((k.tekst(), k.liczba()), ("", None));
        wpisz(&mut k, "007");
        assert_eq!(k.tekst(), "7");
        // Cofnięcie od razu po otwarciu poprawia ostatnią cyfrę.
        let mut k = Klawiatura::nowa(Uklad::Cyfry, "12", 3);
        k.nacisnij(Klawisz::Cofnij);
        wpisz(&mut k, "5");
        assert_eq!(k.tekst(), "15");
    }

    #[test]
    fn litery_polskie_znaki_i_shift() {
        let mut k = Klawiatura::nowa(Uklad::Qwerty, "", 20);
        k.nacisnij(Klawisz::Shift);
        let klawisze: Vec<_> = k.rzedy().into_iter().flatten().map(|(k, _)| k).collect();
        assert!(klawisze.contains(&Klawisz::Znak('Ż')) && klawisze.contains(&Klawisz::Znak('Q')));
        // Duża jest tylko jedna litera.
        wpisz(&mut k, "Ż");
        assert!(!k.shift() && k.rzedy()[1][0] == (Klawisz::Znak('q'), 1.0));
        wpisz(&mut k, "ółć 7");
        assert_eq!(k.tekst(), "Żółć 7");
        k.nacisnij(Klawisz::Cofnij);
        k.nacisnij(Klawisz::Cofnij);
        k.nacisnij(Klawisz::Cofnij);
        assert_eq!(k.tekst(), "Żół");
    }

    #[test]
    fn kazdy_znak_jest_na_klawiaturze_tylko_raz() {
        for uklad in [Uklad::Cyfry, Uklad::Qwerty] {
            let klawisze: Vec<_> = Klawiatura::nowa(uklad, "", 1).rzedy().into_iter().flatten().map(|(k, _)| k).collect();
            for (i, k) in klawisze.iter().enumerate() {
                assert!(!klawisze[..i].contains(k), "{k:?}");
            }
        }
        let k = Klawiatura::nowa(Uklad::Qwerty, "", 1);
        let najszerszy = k.rzedy().iter().map(|r| r.iter().map(|(_, s)| s).sum::<f32>()).fold(0.0, f32::max);
        assert_eq!(najszerszy, 10.0);
    }
}
