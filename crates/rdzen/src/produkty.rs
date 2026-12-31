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
    /// Numer tego produktu na serwerze maszyny (`TirageId`). Zawsze w parze z kanałem.
    pub tiraz: u32,
    pub jakosc_jpg: u8,
}

/// Rozdzielczość papieru podana w instrukcji serwera maszyny.
const DPI: f64 = 320.0;

impl Produkt {
    /// Dłuższy i krótszy bok odbitki w pikselach.
    pub fn piksele(&self) -> (u32, u32) {
        let px = |mm: f32| (f64::from(mm) * DPI / 25.4).round() as u32;
        (px(self.dluzszy_mm), px(self.krotszy_mm))
    }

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

/// Zamówienie nad zdjęciem ma mało miejsca, więc nazwa papieru ma tam krótsze formy.
impl Produkt {
    /// „10x15 mat ramka”.
    pub fn nazwa_krotsza(&self) -> String {
        let ramka = if self.biala_ramka { " ramka" } else { "" };
        format!("{} {}{ramka}", self.format, self.papier)
    }

    /// „10x15MR”: pierwsza litera papieru i R, gdy jest ramka.
    pub fn skrot(&self) -> String {
        let papier: String = self.papier.chars().take(1).flat_map(char::to_uppercase).collect();
        format!("{}{papier}{}", self.format, if self.biala_ramka { "R" } else { "" })
    }
}

/// Jedna wielkość odbitki i wszystkie papiery, na których można ją zamówić.
#[derive(Clone, Debug, PartialEq)]
pub struct Format<'a> {
    pub nazwa: &'a str,
    pub produkty: Vec<&'a Produkt>,
}

impl Format<'_> {
    /// Najniższa cena i czy na każdym papierze jest taka sama.
    pub fn cena(&self) -> (Grosze, bool) {
        let ceny = || self.produkty.iter().map(|p| p.cena);
        let najnizsza = ceny().min().unwrap_or_default();
        (najnizsza, ceny().all(|c| c == najnizsza))
    }

    pub fn produkt(&self, papier: &str, biala_ramka: bool) -> Option<&Produkt> {
        self.produkty.iter().copied().find(|p| p.papier == papier && p.biala_ramka == biala_ramka)
    }

    /// Czy nazwa to wymiary, przy których można dopisać „cm”.
    pub fn w_cm(&self) -> bool {
        self.nazwa.split('x').all(|bok| bok.parse::<f32>().is_ok())
    }
}

/// Kolumny tabeli papierów w podanych formatach: papiery bez białej ramki, potem z ramką.
/// Grupy, w której nic nie ma, nie zwraca.
pub fn kolumny<'a>(formaty: &[Format<'a>]) -> Vec<(bool, Vec<&'a str>)> {
    let grupa = |biala_ramka| {
        let mut papiery: Vec<&str> = Vec::new();
        for p in formaty.iter().flat_map(|f| &f.produkty).filter(|p| p.biala_ramka == biala_ramka) {
            if !papiery.contains(&p.papier.as_str()) {
                papiery.push(&p.papier);
            }
        }
        (biala_ramka, papiery)
    };
    [grupa(false), grupa(true)].into_iter().filter(|(_, papiery)| !papiery.is_empty()).collect()
}

/// Produkty pogrupowane w formaty, od najmniejszego.
pub fn formaty(produkty: &[Produkt]) -> Vec<Format<'_>> {
    let mut formaty: Vec<Format> = Vec::new();
    for p in produkty {
        match formaty.iter_mut().find(|f| f.nazwa == p.format) {
            Some(f) => f.produkty.push(p),
            None => formaty.push(Format { nazwa: &p.format, produkty: vec![p] }),
        }
    }
    formaty
}

/// Czyta `produkty-spc.csv` i `kanaly.csv`. Każda wątpliwość to błąd z numerem wiersza:
/// zła cena albo wymiar nie może po cichu trafić na ekran klienta.
/// Kanały ze znacznikiem Szablon=tak lub Pewne=nie są pomijane.
pub fn wczytaj(produkty_csv: &str, kanaly_csv: &str) -> Result<Vec<Produkt>, String> {
    let mut wymiary = HashMap::new();
    let tabela = Tabela::nowa("kanaly.csv", kanaly_csv, &["Kanal", "SzerokoscMm", "DlugoscMm", "JakoscJpg"])?;
    for (nr, pola) in &tabela.wiersze {
        let blad = |co| format!("kanaly.csv, wiersz {nr}: {co}");
        let kanal = kanal(&pola[0]).ok_or_else(|| blad("zły kanał"))?;
        let a: f32 = pola[1].parse().map_err(|_| blad("zła szerokość"))?;
        let b: f32 = pola[2].parse().map_err(|_| blad("zła długość"))?;
        if !(20.0..=2000.0).contains(&a) || !(20.0..=2000.0).contains(&b) {
            return Err(blad("wymiar poza zakresem 20-2000 mm"));
        }
        let jakosc = pola[3].parse().ok().filter(|j| (1..=100).contains(j));
        let jakosc = jakosc.ok_or_else(|| blad("jakość JPG ma być od 1 do 100"))?;
        if wymiary.insert(kanal, (a.max(b), a.min(b), jakosc)).is_some() {
            return Err(blad("powtórzony kanał"));
        }
    }

    let mut produkty: Vec<Produkt> = Vec::new();
    let tabela = Tabela::nowa(
        "produkty-spc.csv",
        produkty_csv,
        &["Kanal", "Format", "Papier", "Ramka", "Cena", "Szablon", "Pewne", "TirageId"],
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
        let kanal = kanal(&pola[0]).ok_or_else(|| blad("zły kanał"))?;
        if produkty.iter().any(|p| p.kanal == kanal) {
            return Err(blad("powtórzony kanał"));
        }
        if pola[1].is_empty() || pola[2].is_empty() {
            return Err(blad("pusty format albo papier"));
        }
        // Klient widzi jeden przycisk na format, papier i ramkę. Drugi taki sam by zniknął.
        let biala_ramka = tak_nie(&pola[3], "Ramka")?;
        if produkty.iter().any(|p| p.format == pola[1] && p.papier == pola[2] && p.biala_ramka == biala_ramka) {
            return Err(blad("ten format, papier i ramka są już w innym wierszu"));
        }
        let &(dluzszy_mm, krotszy_mm, jakosc_jpg) = wymiary
            .get(&kanal)
            .ok_or_else(|| blad("tego kanału nie ma w kanaly.csv"))?;
        produkty.push(Produkt {
            kanal,
            format: pola[1].clone(),
            papier: pola[2].clone(),
            biala_ramka,
            cena: Grosze::z_tekstu(&pola[4]).ok_or_else(|| blad("zła cena, ma być np. 1,00"))?,
            dluzszy_mm,
            krotszy_mm,
            tiraz: pola[7].parse().ok().filter(|&t| t > 0).ok_or_else(|| blad("zły TirageId"))?,
            jakosc_jpg,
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

/// W nazwie zdjęcia dla maszyny jest miejsce na dokładnie trzy cyfry.
fn kanal(tekst: &str) -> Option<Kanal> {
    tekst.parse().ok().filter(|k| (1..=999).contains(k))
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
        let z_ramka = Produkt { biala_ramka: true, ..p203.clone() };
        assert_eq!([p203, &z_ramka].map(Produkt::nazwa_krotsza), ["10x15 błysk", "10x15 błysk ramka"]);
        assert_eq!([p203, &z_ramka].map(Produkt::skrot), ["10x15B", "10x15BR"]);
        assert!((p203.proporcja(true) - 1.52).abs() < 0.001);
        // 18x24 ma w pliku strony w odwrotnej kolejności niż 10x15.
        let p80 = p.iter().find(|p| p.kanal == 80).unwrap();
        assert_eq!((p80.dluzszy_mm, p80.krotszy_mm), (240.0, 178.0));
        // Pary kanał i TirageId oraz piksele, z którymi maszyna wydrukowała zlecenia próbne.
        assert_eq!((p203.tiraz, p203.jakosc_jpg, p203.piksele()), (55445, 90, (1915, 1260)));
        assert_eq!((p80.tiraz, p80.piksele()), (63970, (3024, 2243)));
    }

    #[test]
    fn formaty_od_najmniejszego_z_papierami_i_cena() {
        let p = wczytaj(PRODUKTY, KANALY).unwrap();
        let f = formaty(&p);
        let nazwy: Vec<_> = f.iter().map(|f| f.nazwa).collect();
        assert_eq!(nazwy, ["9x13", "10x15", "13x18", "15x21", "18x24", "21x30", "30x40", "30x45"]);
        assert_eq!(f.iter().map(|f| f.produkty.len()).sum::<usize>(), p.len());
        // Tabela ma wspólne kolumny dla wszystkich formatów, a pod jednym formatem tylko jego papiery.
        assert_eq!(kolumny(&f), [(false, vec!["błysk", "mat"]), (true, vec!["błysk", "mat"])]);
        assert_eq!(kolumny(&f[6..7]), [(false, vec!["mat"])]);
        assert!(f[6].produkt("mat", false).is_some_and(|p| p.format == "30x40"));
        assert_eq!((f[6].produkt("błysk", false), f[6].produkt("mat", true)), (None, None));
        assert!(f.iter().all(Format::w_cm));
        assert_eq!(f[1].cena(), (Grosze(100), true));
        // 15x21 z białą ramką kosztuje dziś mniej niż bez niej.
        assert_eq!(f[3].cena(), (Grosze(199), false));
    }

    #[test]
    fn bledy_nie_przechodza_po_cichu() {
        let blad = |z: &str, na: &str| wczytaj(&PRODUKTY.replacen(z, na, 1), KANALY).unwrap_err();
        assert!(blad("\"4,00\"", "\"4.00\"").contains("wiersz 2: zła cena"));
        assert!(blad("\"4,00\"", "\"+4,00\"").contains("zła cena"));
        assert!(blad("\"202\"", "\"201\"").contains("powtórzony"));
        assert!(blad("\"202\"", "\"300\"").contains("nie ma w kanaly.csv"));
        assert!(blad("\"Cena\"", "\"Koszt\"").contains("brak kolumny Cena"));
        assert!(blad("\"63970\"", "\"\"").contains("wiersz 2: zły TirageId"));
        assert!(blad("\"202\"", "\"1202\"").contains("zły kanał"));
        let jakosc = KANALY.replacen(";90", ";0", 1);
        assert!(wczytaj(PRODUKTY, &jakosc).unwrap_err().contains("wiersz 2: jakość JPG"));
        assert!(blad("\"21x30\";\"mat\"", "\"21x30\";\"błysk\"").contains("są już w innym wierszu"));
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
