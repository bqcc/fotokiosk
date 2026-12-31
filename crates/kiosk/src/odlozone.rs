//! Zlecenie odłożone, gdy ktoś włożył inny nośnik. Czeka 24 godziny, a wraca dopiero po
//! podłączeniu tego samego nośnika, więc następny klient go nie zobaczy.
//!
//! W pliku są nazwy zdjęć, liczby sztuk i kadry, bez samych zdjęć.

use nosniki::{Nosnik, Rodzaj};
use rdzen::{kadr::Kadr, produkty::Kanal, wybor::{NAJWIECEJ_KOPII, Pozycja}};
use std::{
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

pub const WAZNE: Duration = Duration::from_secs(24 * 60 * 60);
/// Pełny kadr: całe zdjęcie z białymi paskami.
const PELNY: &str = "pelny";
/// Ramka przestawiona: na poziomym zdjęciu stoi pionowo albo odwrotnie.
const W_POPRZEK: &str = "w-poprzek";
const NAGLOWEK: &str = "fotokiosk-odlozone 4";

#[derive(Clone, Debug, PartialEq)]
pub struct Zapisana {
    /// Ścieżka względem nośnika i rozmiar pliku: po tym poznajemy zdjęcie.
    pub plik: (String, u64),
    /// Która to kopia zdjęcia. Zero: oryginał.
    pub kopia: u32,
    pub kanal: Kanal,
    pub pozycja: Pozycja,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Odlozone {
    pub formaty: Vec<Kanal>,
    pub pozycje: Vec<Zapisana>,
}

fn plik(folder: &Path, nosnik: &Nosnik) -> PathBuf {
    let klucz = match (nosnik.rodzaj, nosnik.numer_seryjny) {
        (Rodzaj::Folder, _) => {
            let mut h = DefaultHasher::new();
            nosnik.sciezka.hash(&mut h);
            format!("folder-{:016x}", h.finish())
        }
        // Nośnik bez numeru seryjnego poznajemy chociaż po pojemności.
        (_, 0) => format!("bez-numeru-{}", nosnik.pojemnosc),
        (_, numer) => format!("{numer:08x}"),
    };
    folder.join(klucz + ".txt")
}

pub fn zapisz(folder: &Path, nosnik: &Nosnik, zlecenie: &Odlozone) -> io::Result<()> {
    let mut tekst = format!("{NAGLOWEK}\n");
    let formaty: Vec<_> = zlecenie.formaty.iter().map(Kanal::to_string).collect();
    tekst += &format!("{}\n", formaty.join(" "));
    for Zapisana { plik: (sciezka, rozmiar), kopia, kanal, pozycja } in &zlecenie.pozycje {
        let kadr = pozycja.kadr.map_or("-".into(), |k| format!("{} {} {} {}", k.x, k.y, k.szer, k.wys));
        let znak = |jest, znak| if jest { znak } else { "-" };
        let (pelny, uklad) = (znak(pozycja.pelny, PELNY), znak(pozycja.w_poprzek, W_POPRZEK));
        // Tabulator nie może wystąpić w nazwie pliku, więc rozdziela pola bez wątpliwości.
        tekst += &format!("{sciezka}\t{rozmiar}\t{kopia}\t{kanal}\t{}\t{pelny}\t{uklad}\t{kadr}\n", pozycja.sztuki);
    }
    fs::create_dir_all(folder)?;
    // Zamiana gotowego pliku: przerwany zapis nie zniszczy poprzedniego zlecenia.
    let cel = plik(folder, nosnik);
    let roboczy = cel.with_extension("tmp");
    fs::write(&roboczy, tekst)?;
    fs::rename(roboczy, cel)
}

/// Odłożone zlecenie z tego nośnika i czas, który minął.
pub fn wczytaj(folder: &Path, nosnik: &Nosnik) -> Option<(Odlozone, Duration)> {
    let plik = plik(folder, nosnik);
    let minelo = wiek(&plik)?;
    if minelo >= WAZNE {
        return None;
    }
    Some((odczytaj(&fs::read_to_string(plik).ok()?)?, minelo))
}

pub fn usun(folder: &Path, nosnik: &Nosnik) {
    _ = fs::remove_file(plik(folder, nosnik));
}

/// Kasuje zlecenia starsze niż 24 godziny.
pub fn posprzataj(folder: &Path) {
    let Ok(pliki) = fs::read_dir(folder) else { return };
    for p in pliki.flatten() {
        if wiek(&p.path()).is_some_and(|w| w >= WAZNE) {
            _ = fs::remove_file(p.path());
        }
    }
}

fn wiek(plik: &Path) -> Option<Duration> {
    let zapisany = fs::metadata(plik).ok()?.modified().ok()?;
    // Cofnięty zegar komputera nie może skasować zlecenia.
    Some(SystemTime::now().duration_since(zapisany).unwrap_or_default())
}

/// `None`, gdy coś się nie zgadza: lepiej zacząć od nowa, niż pokazać błędny kadr.
fn odczytaj(tekst: &str) -> Option<Odlozone> {
    let mut wiersze = tekst.lines();
    if wiersze.next()? != NAGLOWEK {
        return None;
    }
    let formaty = wiersze.next()?.split_whitespace().map(|k| k.parse().ok()).collect::<Option<_>>()?;
    let pozycja = |wiersz: &str| {
        let pola: Vec<_> = wiersz.split('\t').collect();
        let [sciezka, rozmiar, kopia, kanal, sztuki, pelny, uklad, kadr] = pola[..] else { return None };
        let kadr = match kadr {
            "-" => None,
            liczby => {
                let l: Vec<f32> = liczby.split(' ').map(|l| l.parse().ok()).collect::<Option<_>>()?;
                let [x, y, szer, wys] = l[..] else { return None };
                Some(Kadr { x, y, szer, wys }).filter(Kadr::poprawny).map(Some)?
            }
        };
        let sztuki = sztuki.parse().ok().filter(|&s| s > 0)?;
        let jest = |pole, znak| if pole == znak { Some(true) } else { (pole == "-").then_some(false) };
        let (pelny, w_poprzek) = (jest(pelny, PELNY)?, jest(uklad, W_POPRZEK)?);
        if w_poprzek && kadr.is_none() {
            return None;
        }
        Some(Zapisana {
            plik: (sciezka.into(), rozmiar.parse().ok()?),
            kopia: kopia.parse().ok().filter(|&k| k <= NAJWIECEJ_KOPII)?,
            kanal: kanal.parse().ok()?,
            pozycja: Pozycja { sztuki, kadr, pelny, w_poprzek, poprzedni: None },
        })
    };
    Some(Odlozone { formaty, pozycje: wiersze.map(pozycja).collect::<Option<_>>()? })
}

#[cfg(test)]
mod testy {
    use super::*;

    fn karta(numer_seryjny: u32) -> Nosnik {
        Nosnik { sciezka: "E:\\".into(), nazwa: "KARTA".into(), rodzaj: Rodzaj::Wymienny, numer_seryjny, pojemnosc: 1 }
    }

    fn zlecenie() -> Odlozone {
        let kadr = Some(Kadr { x: 0.1, y: 0.0, szer: 0.333_333_34, wys: 1.0 });
        let poz = |nazwa: &str, kopia, kanal, sztuki, kadr, pelny, w_poprzek| Zapisana {
            plik: (nazwa.into(), 12_345),
            kopia,
            kanal,
            pozycja: Pozycja { sztuki, kadr, pelny, w_poprzek, poprzedni: None },
        };
        Odlozone {
            formaty: vec![204, 206],
            pozycje: vec![
                poz("DCIM\\100 ŻÓŁĆ\\Zdjęcie 1.jpg", 0, 204, 3, kadr, false, true),
                poz("DCIM\\100 ŻÓŁĆ\\Zdjęcie 1.jpg", 2, 206, 1, kadr, true, false),
                poz("a.png", 0, 204, 999, None, false, false),
            ],
        }
    }

    #[test]
    fn zapis_odczyt_i_wygasniecie() {
        let folder = std::env::temp_dir().join(format!("fotokiosk-odlozone-{}", std::process::id()));
        assert!(wczytaj(&folder, &karta(7)).is_none());
        zapisz(&folder, &karta(7), &zlecenie()).unwrap();
        // Ten sam nośnik pod inną literą nadal pasuje, inny nośnik nie.
        let przeniesiona = Nosnik { sciezka: "G:\\".into(), ..karta(7) };
        assert_eq!(wczytaj(&folder, &przeniesiona).unwrap().0, zlecenie());
        assert!(wczytaj(&folder, &karta(8)).is_none());

        let postarz = |godzin: u64| {
            let kiedy = SystemTime::now() - Duration::from_secs(godzin * 3600);
            fs::File::options().write(true).open(plik(&folder, &karta(7))).unwrap().set_modified(kiedy).unwrap();
        };
        postarz(23);
        posprzataj(&folder);
        assert_eq!(wczytaj(&folder, &karta(7)).unwrap().1.as_secs() / 3600, 23);
        postarz(24);
        assert!(wczytaj(&folder, &karta(7)).is_none());
        posprzataj(&folder);
        assert!(!plik(&folder, &karta(7)).exists());

        zapisz(&folder, &karta(7), &zlecenie()).unwrap();
        usun(&folder, &karta(7));
        assert!(wczytaj(&folder, &karta(7)).is_none());
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn uszkodzony_plik_jest_odrzucany_w_calosci() {
        let dobry = format!("{NAGLOWEK}\n204\na.jpg\t5\t1\t204\t3\tpelny\tw-poprzek\t0 0 1 0.5\n");
        assert_eq!(odczytaj(&dobry).unwrap().pozycje.len(), 1);
        for (stare, nowe) in [
            (NAGLOWEK, "cos innego"),
            ("\t3\t", "\t0\t"),
            ("\t1\t", "\t100\t"),
            ("pelny", "moze"),
            ("w-poprzek", "moze"),
            ("0 0 1 0.5", "-"),
            ("0 0 1 0.5", "0 0.6 1 0.5"),
            ("0 0 1 0.5", "0 0 NaN 0.5"),
            ("0 0 1 0.5", "0 0 1"),
            ("\t204\t", "\t"),
        ] {
            assert!(odczytaj(&dobry.replacen(stare, nowe, 1)).is_none(), "{nowe}");
        }
    }
}
