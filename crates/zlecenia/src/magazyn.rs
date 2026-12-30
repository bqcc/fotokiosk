//! Foldery ze zleceniami. Kiosk zapisuje, `kiosk-serwer` wydaje i archiwizuje.
//! Zlecenie istnieje dopiero wtedy, gdy ma plik `DATA\order.xml`.

use crate::{
    konto::pole,
    pliki::{self, Dziennik, powtarzaj},
};
use jiff::{Zoned, civil::DateTime};
use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
    time::{Duration, SystemTime},
};

const XML: &str = r"DATA\order.xml";
/// Zlecenie wydane maszynie, którego folderu nie dało się od razu przenieść.
const ZNAK_ODEBRANE: &str = "odebrane.txt";
const DLUGO: Duration = Duration::from_secs(15);

/// Zlecenie czekające na maszynę.
#[derive(Clone, Debug, PartialEq)]
pub struct Zlecenie {
    pub nazwa: String,
    /// Czas złożenia według zegara kiosku.
    pub data: DateTime,
    /// Ścieżka w folderze zlecenia i rozmiar. `order.xml` jest ostatni.
    pub pliki: Vec<(String, u64)>,
}

impl Zlecenie {
    pub fn rozmiar(&self) -> u64 {
        self.pliki.iter().map(|p| p.1).sum()
    }
}

pub struct Magazyn {
    gotowe: PathBuf,
    archiwum: PathBuf,
    pub(crate) robocze: PathBuf,
    dziennik: Dziennik,
    /// Wydane, choć ich folder nadal leży w `Gotowe`.
    odebrane: Mutex<HashSet<String>>,
    /// Zepsute zlecenia już opisane w dzienniku. Maszyna pyta o listę co pół minuty.
    zgloszone: Mutex<HashSet<String>>,
}

impl Magazyn {
    pub fn otworz(dane: &Path, dziennik: Dziennik) -> io::Result<Self> {
        let folder = |nazwa| {
            let folder = dane.join(nazwa);
            fs::create_dir_all(&folder).map(|()| folder)
        };
        Ok(Self {
            gotowe: folder("Gotowe")?,
            archiwum: folder("Archiwum")?,
            robocze: folder("Robocze")?,
            dziennik,
            odebrane: Mutex::default(),
            zgloszone: Mutex::default(),
        })
    }

    pub fn zajety(&self, nazwa: &str) -> bool {
        self.gotowe.join(nazwa).exists() || self.archiwum.join(nazwa).exists()
    }

    // ---- strona kiosku

    /// Usuwa to, co zostało po nagłym wyłączeniu. Tylko kiosk, raz przy starcie: w trakcie
    /// pracy niedokończone może być zlecenie, które właśnie powstaje.
    pub(crate) fn posprzataj_niedokonczone(&self) {
        podfoldery(&self.robocze).iter().for_each(|(_, folder)| self.usun(folder));
        for (nazwa, folder) in podfoldery(&self.gotowe) {
            if dobra_nazwa(&nazwa) && !folder.join(XML).exists() {
                self.dziennik.zapisz(format!("Usuwam niedokończone zlecenie {nazwa}"));
                self.usun(&folder);
            }
        }
    }

    /// Przenosi przygotowane zdjęcia do nowego zlecenia i dopiero na końcu odsłania `order.xml`.
    pub(crate) fn wystaw(&self, nazwa: &str, zdjecia: &Path, xml: &str) -> io::Result<()> {
        let cel = self.gotowe.join(nazwa);
        fs::create_dir(&cel)?;
        let zapisz = || {
            fs::create_dir(cel.join("DATA"))?;
            powtarzaj(DLUGO, || fs::rename(zdjecia, cel.join("IMAGE")))?;
            let roboczy = cel.join(r"DATA\order.tmp");
            pliki::zapisz_na_dysk(&roboczy, format!("\u{feff}{xml}").as_bytes())?;
            powtarzaj(DLUGO, || fs::rename(&roboczy, cel.join(XML)))
        };
        zapisz().inspect_err(|_| self.usun(&cel))
    }

    pub(crate) fn usun(&self, folder: &Path) {
        if folder.exists()
            && let Err(e) = powtarzaj(Duration::from_secs(2), || fs::remove_dir_all(folder))
        {
            self.dziennik.zapisz(format!("Nie udało się usunąć folderu {}: {e}", folder.display()));
        }
    }

    // ---- strona serwera

    /// Zlecenia czekające na odbiór, od najstarszego.
    pub fn lista(&self) -> Vec<Zlecenie> {
        let mut wynik = Vec::new();
        for (nazwa, folder) in podfoldery(&self.gotowe) {
            if !dobra_nazwa(&nazwa) || !folder.join(XML).exists() {
                continue;
            }
            if self.odebrane().contains(&nazwa) || folder.join(ZNAK_ODEBRANE).exists() {
                _ = self.przenies(&nazwa, Duration::ZERO);
                continue;
            }
            match odczytaj(&nazwa, &folder) {
                Ok(z) => wynik.push(z),
                // Jedno zepsute zlecenie nie może zatrzymać pozostałych.
                Err(e) => {
                    let tresc = format!("Pomijam zlecenie {nazwa}: {e}");
                    if self.zgloszone.lock().unwrap_or_else(|e| e.into_inner()).insert(tresc.clone()) {
                        self.dziennik.zapisz(tresc);
                    }
                }
            }
        }
        wynik.sort_by(|a, b| a.data.cmp(&b.data).then_with(|| a.nazwa.cmp(&b.nazwa)));
        wynik
    }

    /// Dopuszcza tylko nazwy, które sami tworzymy, więc przez sieć nie da się sięgnąć dalej.
    pub fn czytaj_plik(&self, nazwa: &str, sciezka: &str) -> Result<Vec<u8>, String> {
        if !dobra_nazwa(nazwa) || !dobra_sciezka(sciezka) {
            return Err("niedozwolona ścieżka pliku".into());
        }
        let folder = self.gotowe.join(nazwa);
        if !folder.join(XML).exists() {
            return Err(format!("nie ma zlecenia {nazwa}"));
        }
        powtarzaj(Duration::from_secs(3), || fs::read(folder.join(sciezka)))
            .map_err(|e| format!(r"nie można odczytać {nazwa}\{sciezka}: {e}"))
    }

    /// Oznacza zlecenie jako odebrane. Gdy folder jest zajęty, przenosi go później, ale maszyna
    /// od razu dostaje potwierdzenie. Inaczej pytałaby o to samo zlecenie bez końca.
    pub fn archiwizuj(&self, nazwa: &str) -> bool {
        if !dobra_nazwa(nazwa) {
            return false;
        }
        let folder = self.gotowe.join(nazwa);
        if !folder.join(XML).exists() {
            return self.archiwum.join(nazwa).exists();
        }
        self.odebrane().insert(nazwa.into());
        _ = powtarzaj(Duration::from_secs(1), || fs::write(folder.join(ZNAK_ODEBRANE), ""));
        if let Err(e) = self.przenies(nazwa, Duration::from_secs(2)) {
            self.dziennik.zapisz(format!("Zlecenie {nazwa} odebrane, ale jego folder jest zajęty ({e}). Przeniosę go później"));
        }
        true
    }

    fn przenies(&self, nazwa: &str, limit: Duration) -> io::Result<()> {
        let (skad, dokad) = (self.gotowe.join(nazwa), self.archiwum.join(nazwa));
        powtarzaj(limit, || {
            if dokad.exists() {
                let kiedy = Zoned::now().strftime("_%Y%m%d%H%M%S%3f").to_string();
                fs::rename(&dokad, pliki::z_dopiskiem(&dokad, &kiedy))?;
            }
            fs::rename(&skad, &dokad)
        })?;
        _ = fs::remove_file(dokad.join(ZNAK_ODEBRANE));
        // Za kilkaset zleceń ten numer wróci i musi znów pojawić się na liście.
        self.odebrane().remove(nazwa);
        Ok(())
    }

    fn odebrane(&self) -> MutexGuard<'_, HashSet<String>> {
        self.odebrane.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// W archiwum są zdjęcia klientów i konto kiosku, więc nie leżą tam dłużej, niż trzeba.
    pub fn posprzataj_archiwum(&self, starsze_niz: Duration) {
        let granica = SystemTime::now() - starsze_niz;
        for (nazwa, folder) in podfoldery(&self.archiwum) {
            let stare = fs::metadata(folder.join(XML)).and_then(|m| m.modified()).is_ok_and(|m| m < granica);
            let nasze = nazwa.split_once('_').map_or(dobra_nazwa(&nazwa), |(n, k)| dobra_nazwa(n) && cyfry(k, 17..=17));
            if stare && nasze {
                self.usun(&folder);
            }
        }
    }
}

fn odczytaj(nazwa: &str, folder: &Path) -> Result<Zlecenie, String> {
    let xml = fs::read_to_string(folder.join(XML)).map_err(|e| e.to_string())?;
    // Bez przesunięcia czasu na końcu, bo maszyna ma zobaczyć godzinę z zegara kiosku.
    let data = pole(&xml, "DateCommande").and_then(|d| DateTime::strptime("%Y-%m-%dT%H:%M:%S%.f", d.get(..23)?).ok());
    let data = data.ok_or("brak daty w order.xml")?;
    let obrazy = xml.split("<Image>").skip(1).filter_map(|o| Some(format!(r"IMAGE\{}", o.split_once("</Image>")?.0)));
    let mut sciezki: Vec<String> = obrazy.collect();
    if sciezki.is_empty() {
        return Err("nie ma w nim zdjęć".into());
    }
    sciezki.push(XML.into());
    let plik = |s: String| {
        let rozmiar = Some(&s).filter(|s| dobra_sciezka(s)).and_then(|s| Some(fs::metadata(folder.join(s)).ok()?.len()));
        rozmiar.filter(|&r| r > 0).map(|r| (s.clone(), r)).ok_or(format!("brak pliku {s}"))
    };
    Ok(Zlecenie { nazwa: nazwa.into(), data, pliki: sciezki.into_iter().map(plik).collect::<Result<_, _>>()? })
}

fn podfoldery(folder: &Path) -> Vec<(String, PathBuf)> {
    let wpisy = fs::read_dir(folder).into_iter().flatten().flatten();
    let foldery = wpisy.filter(|w| w.file_type().is_ok_and(|t| t.is_dir()));
    foldery.filter_map(|w| Some((w.file_name().into_string().ok()?, w.path()))).collect()
}

fn cyfry(tekst: &str, ile: std::ops::RangeInclusive<usize>) -> bool {
    ile.contains(&tekst.len()) && tekst.bytes().all(|b| b.is_ascii_digit())
}

fn dobra_nazwa(nazwa: &str) -> bool {
    nazwa.strip_prefix('o').is_some_and(|n| cyfry(n, 7..=7))
}

/// `DATA\order.xml` albo zdjęcie, np. `IMAGE\1_082335866_CH203.jpg`.
fn dobra_sciezka(sciezka: &str) -> bool {
    let zdjecie = || {
        let nazwa = sciezka.strip_prefix(r"IMAGE\")?.strip_suffix(".jpg")?;
        let (sztuki, reszta) = nazwa.split_once('_')?;
        let (numer, kanal) = reszta.split_once("_CH")?;
        Some(cyfry(sztuki, 1..=3) && cyfry(numer, 9..=9) && cyfry(kanal, 3..=3))
    };
    sciezka == XML || zdjecie() == Some(true)
}

#[cfg(test)]
mod testy {
    use super::*;
    use std::os::windows::fs::OpenOptionsExt;

    const OBRAZ: &str = "1_082335866_CH203.jpg";

    fn magazyn(nazwa: &str) -> Magazyn {
        Magazyn::otworz(&crate::folder_testowy(nazwa), Dziennik::default()).unwrap()
    }

    fn wystaw(m: &Magazyn, nazwa: &str, data: &str) {
        let zdjecia = m.robocze.join("x");
        fs::create_dir(&zdjecia).unwrap();
        fs::write(zdjecia.join(OBRAZ), "obraz").unwrap();
        let xml = format!("<DateCommande>{data}+01:00</DateCommande><Image>{OBRAZ}</Image>");
        m.wystaw(nazwa, &zdjecia, &xml).unwrap();
        assert!(!zdjecia.exists());
    }

    fn nazwy(m: &Magazyn) -> Vec<String> {
        m.lista().into_iter().map(|z| z.nazwa).collect()
    }

    #[test]
    fn od_wystawienia_do_archiwum() {
        let m = magazyn("magazyn");
        wystaw(&m, "o0100002", "2026-12-29T12:56:48.565");
        wystaw(&m, "o0100001", "2026-12-29T12:56:49.000");
        assert_eq!(nazwy(&m), ["o0100002", "o0100001"]);
        let z = &m.lista()[0];
        assert_eq!(z.data.to_string(), "2026-12-29T12:56:48.565");
        assert_eq!(z.pliki[0], (format!(r"IMAGE\{OBRAZ}"), 5));
        assert_eq!((z.pliki[1].0.as_str(), z.rozmiar()), (XML, 5 + z.pliki[1].1));
        assert_eq!(m.czytaj_plik("o0100002", &z.pliki[0].0).unwrap(), b"obraz");
        assert!(m.czytaj_plik("o0100002", XML).unwrap().starts_with(b"\xEF\xBB\xBF<DateCommande>"));

        assert!(m.archiwizuj("o0100002") && m.archiwizuj("o0100002"));
        assert!(!m.archiwizuj("o0100003") && !m.archiwizuj(r"..\x"));
        assert_eq!(nazwy(&m), ["o0100001"]);
        assert!(m.zajety("o0100002") && !m.zajety("o0100003"));
        // Ten sam numer po pełnym obrocie licznika: stary folder nie ginie, nowy widać na liście.
        wystaw(&m, "o0100002", "2027-12-29T12:00:00.000");
        assert_eq!(nazwy(&m), ["o0100001", "o0100002"]);
        assert!(m.archiwizuj("o0100002"));
        assert_eq!(podfoldery(&m.archiwum).len(), 2);
    }

    #[test]
    fn zajety_folder_nie_wraca_na_liste() {
        let m = magazyn("magazyn-zajety");
        wystaw(&m, "o0100007", "2026-12-29T12:00:00.000");
        let obraz = m.gotowe.join("o0100007").join("IMAGE").join(OBRAZ);
        let trzyma = fs::File::options().read(true).share_mode(1).open(obraz).unwrap();
        assert!(m.archiwizuj("o0100007"));
        assert!(m.gotowe.join("o0100007").exists());
        assert!(m.lista().is_empty());
        // Po ponownym uruchomieniu serwera pamięta o tym znak w folderze.
        let po_starcie = Magazyn::otworz(m.gotowe.parent().unwrap(), Dziennik::default()).unwrap();
        assert!(po_starcie.lista().is_empty());
        drop(trzyma);
        assert!(m.lista().is_empty());
        assert!(m.archiwum.join("o0100007").exists() && !m.gotowe.join("o0100007").exists());
        assert!(!m.archiwum.join("o0100007").join(ZNAK_ODEBRANE).exists());
    }

    #[test]
    fn przez_siec_mozna_dostac_tylko_wlasne_pliki() {
        let m = magazyn("magazyn-sciezki");
        wystaw(&m, "o0100001", "2026-12-29T12:00:00.000");
        fs::write(m.gotowe.parent().unwrap().join("konto.dat"), "tajne").unwrap();
        for (nazwa, sciezka) in [
            ("o0100001", r"..\..\konto.dat"),
            ("o0100001", r"DATA\..\..\..\konto.dat"),
            ("o0100001", r"C:\Windows\win.ini"),
            ("o0100001", "DATA/order.xml"),
            ("o0100001", r"DATA\order.xml:x"),
            ("o0100001", r"IMAGE\1_08233586٣_CH203.jpg"),
            ("..", "konto.dat"),
            ("o010000١", XML),
            ("", XML),
        ] {
            assert!(m.czytaj_plik(nazwa, sciezka).is_err(), "{nazwa} {sciezka}");
        }
    }

    #[test]
    fn zepsute_zlecenia_nie_zatrzymuja_dobrych() {
        let m = magazyn("magazyn-zepsute");
        for (nr, xml) in [
            (1, "<Image>1_082335866_CH203.jpg</Image>"),
            (2, "<DateCommande>2026-12-29T12:00:00.000+01:00</DateCommande>"),
            (3, r"<DateCommande>2026-12-29T12:00:00.000+01:00</DateCommande><Image>..\..\konto.dat</Image>"),
            (4, "<DateCommande>2026-12-29T12:00:00.000+01:00</DateCommande><Image>1_000000000_CH203.jpg</Image>"),
            (5, "<DateCommande>ż</DateCommande>"),
        ] {
            let folder = m.gotowe.join(format!("o010000{nr}")).join("DATA");
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join("order.xml"), xml).unwrap();
        }
        wystaw(&m, "o0100009", "2026-12-29T12:00:00.000");
        assert_eq!(nazwy(&m), ["o0100009"]);
    }

    #[test]
    fn sprzatanie() {
        let m = magazyn("magazyn-sprzatanie");
        wystaw(&m, "o0100001", "2026-12-29T12:00:00.000");
        fs::create_dir_all(m.robocze.join("abc")).unwrap();
        fs::create_dir_all(m.gotowe.join("o0100002").join("IMAGE")).unwrap();
        fs::create_dir_all(m.gotowe.join("cudzy folder")).unwrap();
        m.posprzataj_niedokonczone();
        assert!(podfoldery(&m.robocze).is_empty());
        let mut zostaly: Vec<_> = podfoldery(&m.gotowe).into_iter().map(|p| p.0).collect();
        zostaly.sort();
        assert_eq!(zostaly, ["cudzy folder", "o0100001"]);

        let dzien = Duration::from_secs(24 * 3600);
        for (nazwa, dni) in [("o0100005", 13), ("o0100006", 15), ("o0100007_20261201120000123", 15), ("inny", 15)] {
            let xml = m.archiwum.join(nazwa).join(XML);
            fs::create_dir_all(xml.parent().unwrap()).unwrap();
            fs::write(&xml, "x").unwrap();
            let plik = fs::File::options().write(true).open(&xml).unwrap();
            plik.set_modified(SystemTime::now() - dzien * dni).unwrap();
        }
        m.posprzataj_archiwum(dzien * 14);
        let mut zostaly: Vec<_> = podfoldery(&m.archiwum).into_iter().map(|p| p.0).collect();
        zostaly.sort();
        assert_eq!(zostaly, ["inny", "o0100005"]);
    }
}
