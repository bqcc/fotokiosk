//! Produkty i ceny z plików CSV zakładu. Program nie ma wpisanych na stałe formatów.

use std::{collections::HashMap, fmt};

/// Kwota w groszach.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Grosze(pub u64);

impl Grosze {
    fn z_tekstu(tekst: &str) -> Option<Self> {
        let (zlote, grosze) = tekst.trim().split_once(',')?;
        let same_cyfry = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
        if !same_cyfry(zlote) || grosze.len() != 2 || !same_cyfry(grosze) {
            return None;
        }
        let zlote: u64 = zlote.parse().ok()?;
        Some(Self(zlote.checked_mul(100)? + grosze.parse::<u64>().ok()?))
    }
}

impl fmt::Display for Grosze {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{},{:02} zł", self.0 / 100, self.0 % 100)
    }
}

/// Numer kanału maszyny, np. 203. Jednoznacznie wskazuje format, papier i ramkę.
pub type Kanal = u16;

#[derive(Clone, Debug, PartialEq)]
pub struct Produkt {
    pub kanal: Kanal,
    /// Nazwa formatu, np. „10x15”.
    pub format: String,
    pub papier: String,
    pub biala_ramka: bool,
    pub cena: Grosze,
    pub dluzszy_mm: f32,
    pub krotszy_mm: f32,
}

impl Produkt {
    /// Szerokość / wysokość odbitki ułożonej tak jak zdjęcie.
    pub fn proporcja(&self, zdjecie_poziome: bool) -> f32 {
        if zdjecie_poziome {
            self.dluzszy_mm / self.krotszy_mm
        } else {
            self.krotszy_mm / self.dluzszy_mm
        }
    }

    /// „10x15 mat” albo „10x15 mat, biała ramka”.
    pub fn nazwa(&self) -> String {
        let ramka = if self.biala_ramka { ", biała ramka" } else { "" };
        format!("{} {}{ramka}", self.format, self.papier)
    }
}

/// Czyta `produkty-spc.csv` i `kanaly.csv`. Każda wątpliwość to błąd z numerem wiersza:
/// zła cena albo wymiar nie może po cichu trafić na ekran klienta.
/// Kanały ze znacznikiem Szablon=tak lub Pewne=nie są pomijane.
pub fn wczytaj(produkty_csv: &str, kanaly_csv: &str) -> Result<Vec<Produkt>, String> {
    let mut wymiary = HashMap::new();
    let tabela = Tabela::nowa("kanaly.csv", kanaly_csv, &["Kanal", "SzerokoscMm", "DlugoscMm"])?;
    for (nr, pola) in &tabela.wiersze {
        let blad = |co| format!("kanaly.csv, wiersz {nr}: {co}");
        let kanal: Kanal = pola[0].parse().map_err(|_| blad("zły kanał"))?;
        let a: f32 = pola[1].parse().map_err(|_| blad("zła szerokość"))?;
        let b: f32 = pola[2].parse().map_err(|_| blad("zła długość"))?;
        if !(20.0..=2000.0).contains(&a) || !(20.0..=2000.0).contains(&b) {
            return Err(blad("wymiar poza zakresem 20-2000 mm"));
        }
        if wymiary.insert(kanal, (a.max(b), a.min(b))).is_some() {
            return Err(blad("powtórzony kanał"));
        }
    }

    let mut produkty: Vec<Produkt> = Vec::new();
    let tabela = Tabela::nowa(
        "produkty-spc.csv",
        produkty_csv,
        &["Kanal", "Format", "Papier", "Ramka", "Cena", "Szablon", "Pewne"],
    )?;
    for (nr, pola) in &tabela.wiersze {
        let blad = |co: &str| format!("produkty-spc.csv, wiersz {nr}: {co}");
        let tak_nie = |pole: &str, nazwa: &str| match pole {
            "tak" => Ok(true),
            "nie" => Ok(false),
            _ => Err(blad(&format!("w polu {nazwa} ma być tak albo nie"))),
        };
        if tak_nie(&pola[5], "Szablon")? || !tak_nie(&pola[6], "Pewne")? {
            continue;
        }
        let kanal: Kanal = pola[0].parse().map_err(|_| blad("zły kanał"))?;
        if produkty.iter().any(|p| p.kanal == kanal) {
            return Err(blad("powtórzony kanał"));
        }
        if pola[1].is_empty() || pola[2].is_empty() {
            return Err(blad("pusty format albo papier"));
        }
        let &(dluzszy_mm, krotszy_mm) = wymiary
            .get(&kanal)
            .ok_or_else(|| blad("tego kanału nie ma w kanaly.csv"))?;
        produkty.push(Produkt {
            kanal,
            format: pola[1].clone(),
            papier: pola[2].clone(),
            biala_ramka: tak_nie(&pola[3], "Ramka")?,
            cena: Grosze::z_tekstu(&pola[4]).ok_or_else(|| blad("zła cena, ma być np. 1,00"))?,
            dluzszy_mm,
            krotszy_mm,
        });
    }
    if produkty.is_empty() {
        return Err("produkty-spc.csv: brak produktów".into());
    }
    produkty.sort_by(|a, b| {
        let pole = |p: &Produkt| p.dluzszy_mm * p.krotszy_mm;
        pole(a).total_cmp(&pole(b)).then(a.kanal.cmp(&b.kanal))
    });
    Ok(produkty)
}

/// Prosty CSV: średnik, opcjonalne cudzysłowy, nagłówek decyduje o kolejności pól.
struct Tabela {
    wiersze: Vec<(usize, Vec<String>)>,
}

impl Tabela {
    fn nowa(plik: &str, tekst: &str, kolumny: &[&str]) -> Result<Self, String> {
        let pola = |wiersz: &str| -> Vec<String> {
            wiersz.split(';').map(|p| p.trim().trim_matches('"').to_string()).collect()
        };
        let mut wiersze = tekst.trim_start_matches('\u{feff}').lines().enumerate();
        let naglowek = pola(wiersze.next().map(|(_, w)| w).unwrap_or_default());
        let miejsca = kolumny
            .iter()
            .map(|k| {
                let miejsce = naglowek.iter().position(|n| n == k);
                miejsce.ok_or_else(|| format!("{plik}: brak kolumny {k}"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut wynik = Vec::new();
        for (i, wiersz) in wiersze.filter(|(_, w)| !w.trim().is_empty()) {
            let pola = pola(wiersz);
            if pola.len() != naglowek.len() {
                return Err(format!("{plik}, wiersz {}: zła liczba pól", i + 1));
            }
            wynik.push((i + 1, miejsca.iter().map(|&m| pola[m].clone()).collect()));
        }
        Ok(Self { wiersze: wynik })
    }
}

#[cfg(test)]
mod testy {
    use super::*;

    const PRODUKTY: &str = include_str!("../../../konfiguracja/produkty-spc.csv");
    const KANALY: &str = include_str!("../../../konfiguracja/kanaly.csv");

    #[test]
    fn prawdziwa_lista_zakladu() {
        let p = wczytaj(PRODUKTY, KANALY).unwrap();
        assert_eq!(p.len(), 21);
        assert_eq!(p.iter().filter(|p| p.biala_ramka).count(), 8);
        let p203 = p.iter().find(|p| p.kanal == 203).unwrap();
        assert_eq!((p203.nazwa().as_str(), p203.cena), ("10x15 błysk", Grosze(100)));
        assert!((p203.proporcja(true) - 1.52).abs() < 0.001);
        // 18x24 ma w pliku strony w odwrotnej kolejności niż 10x15.
        let p80 = p.iter().find(|p| p.kanal == 80).unwrap();
        assert_eq!((p80.dluzszy_mm, p80.krotszy_mm), (240.0, 178.0));
    }

    #[test]
    fn bledy_nie_przechodza_po_cichu() {
        let blad = |z: &str, na: &str| wczytaj(&PRODUKTY.replacen(z, na, 1), KANALY).unwrap_err();
        assert!(blad("\"4,00\"", "\"4.00\"").contains("wiersz 2: zła cena"));
        assert!(blad("\"4,00\"", "\"+4,00\"").contains("zła cena"));
        assert!(blad("\"202\"", "\"201\"").contains("powtórzony"));
        assert!(blad("\"202\"", "\"300\"").contains("nie ma w kanaly.csv"));
        assert!(blad("\"Cena\"", "\"Koszt\"").contains("brak kolumny Cena"));
    }

    #[test]
    fn niepewne_i_szablony_sa_pomijane() {
        let t = PRODUKTY.replacen("\"4,00\";\"nie\";\"tak\"", "\"4,00\";\"nie\";\"nie\"", 1);
        assert_eq!(wczytaj(&t, KANALY).unwrap().len(), 20);
    }

    #[test]
    fn zapis_ceny() {
        assert_eq!(Grosze(199).to_string(), "1,99 zł");
        assert_eq!(Grosze(1500).to_string(), "15,00 zł");
        assert_eq!(Grosze(5).to_string(), "0,05 zł");
    }
}
