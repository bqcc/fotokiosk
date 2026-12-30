//! Treść `order.xml`. Stała część, z kontem kiosku, pochodzi z jednego prawdziwego
//! zlecenia SPC. Zawiera hasło kiosku, dlatego na dysku jest zaszyfrowana przez Windows
//! i nie trafia do dziennika ani na ekran.

use crate::pliki;
use jiff::{Zoned, civil::DateTime};
use std::{fmt::Write, path::Path};
use windows::Win32::{
    Foundation::{HLOCAL, LocalFree},
    Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_LOCAL_MACHINE, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    },
};

const POCZATEK_LISTY: &str = "<ListLigneDeCommande>";
const KONIEC_LISTY: &str = "</ListLigneDeCommande>";
const DATA: &str = "%Y-%m-%dT%H:%M:%S%.3f";

/// Jedno zdjęcie w jednym formacie.
#[derive(Clone, Debug, PartialEq)]
pub struct Linia {
    pub kanal: u16,
    pub tiraz: u32,
    pub sztuki: u32,
    /// Folder klienta, np. `H:\DCIM`. Tylko informacja.
    pub folder: String,
    /// Nazwa pliku klienta bez rozszerzenia.
    pub nazwa: String,
    /// Nazwa pliku w folderze `IMAGE`.
    pub obraz: String,
    pub data: DateTime,
    pub data_z_aparatu: bool,
    pub kilobajty: u64,
}

pub struct Szablon {
    glowa: String,
    stopka: String,
}

impl Szablon {
    /// Bierze konto ze zlecenia SPC, a usuwa z niego wszystko, co dotyczy klienta.
    pub fn ze_zlecenia_spc(xml: &str) -> Result<Self, String> {
        let xml = xml.trim_start_matches('\u{feff}');
        let miejsca = xml.find(POCZATEK_LISTY).zip(xml.find(KONIEC_LISTY)).filter(|(a, b)| a < b);
        let (a, b) = miejsca.ok_or("To nie jest zlecenie SPC: brak listy zdjęć")?;
        let mut glowa = format!("{}\r\n", &xml[..a + POCZATEK_LISTY.len()]);
        for pole in ["CmdNomConso", "CmdNumTelConso", "Commentaire", "CmdLocalePath", "DateCommande", "DatePassage"] {
            ustaw(&mut glowa, pole, "")?;
        }
        Ok(Self { glowa, stopka: xml[b..].to_string() })
    }

    pub fn zapisz(&self, plik: &Path) -> Result<(), String> {
        let szyfr = dpapi(format!("{}\0{}", self.glowa, self.stopka).as_bytes(), true)
            .map_err(|e| format!("Windows nie zaszyfrował konta: {e}"))?;
        pliki::podmien(plik, &szyfr).map_err(|e| format!("Nie można zapisać konta: {e}"))
    }

    pub fn wczytaj(plik: &Path) -> Result<Self, String> {
        let szyfr = std::fs::read(plik).map_err(|e| format!("Nie można odczytać konta {}: {e}", plik.display()))?;
        let zle = || "Plik konta jest uszkodzony albo pochodzi z innego komputera. Utwórz go ponownie.".to_string();
        let jawne = String::from_utf8(dpapi(&szyfr, false).map_err(|_| zle())?).map_err(|_| zle())?;
        let (glowa, stopka) = jawne.split_once('\0').ok_or_else(zle)?;
        Ok(Self { glowa: glowa.into(), stopka: stopka.into() })
    }

    /// `klient`: napis w polu nazwiska. Prawdziwego nazwiska program nie zna.
    pub fn zbuduj(&self, zlecenie: &str, kiedy: &Zoned, klient: &str, linie: &[Linia]) -> Result<String, String> {
        let polnoc = kiedy.start_of_day().map_err(|e| e.to_string())?;
        let z_przesunieciem = |z: &Zoned| z.strftime(&format!("{DATA}%:z")).to_string();
        let mut xml = self.glowa.clone();
        ustaw(&mut xml, "CmdLocalePath", zlecenie)?;
        ustaw(&mut xml, "DateCommande", &z_przesunieciem(kiedy))?;
        ustaw(&mut xml, "DatePassage", &z_przesunieciem(&polnoc))?;
        ustaw(&mut xml, "CmdNomConso", &tekst(klient))?;
        for l in linie {
            let rodzaj_daty = if l.data_z_aparatu { "EXIF:ORIGINAL" } else { "MODIFIED" };
            // Numer kanału bez zer z przodu, choć w nazwie zdjęcia są. Tak zapisuje SPC.
            let pola: [(&str, &str); 14] = [
                ("Channel", &l.kanal.to_string()),
                ("CoefficientPrix", "1"),
                ("CommandeId", "-1"),
                ("FolderFichier", &tekst(&format!(r"\root:\{}", l.folder))),
                ("Id", "-1"),
                ("Image", &l.obraz),
                ("ImgDate", &format!("{}Z", l.data.strftime(DATA))),
                ("ImgDateType", rodzaj_daty),
                ("NomFichier", &tekst(&l.nazwa)),
                ("Quantite", &l.sztuki.to_string()),
                ("TailleImage", &l.kilobajty.to_string()),
                ("TirageId", &l.tiraz.to_string()),
                ("UnitePacks", "0"),
                ("UnitePrix", "-1"),
            ];
            xml += "    <LigneDeCommande>\r\n";
            for (pole, wartosc) in pola {
                _ = write!(xml, "      <{pole}>{wartosc}</{pole}>\r\n");
            }
            xml += "    </LigneDeCommande>\r\n";
        }
        Ok(xml + &self.stopka)
    }
}

/// Treść pola, które w całym tekście występuje dokładnie raz.
pub(crate) fn pole<'a>(xml: &'a str, nazwa: &str) -> Option<&'a str> {
    let (_, reszta) = xml.split_once(&format!("<{nazwa}>"))?;
    let (wartosc, dalej) = reszta.split_once(&format!("</{nazwa}>"))?;
    (!wartosc.contains('<') && !dalej.contains(&format!("<{nazwa}>"))).then_some(wartosc)
}

fn ustaw(xml: &mut String, nazwa: &str, wartosc: &str) -> Result<(), String> {
    let stara = pole(xml, nazwa).ok_or_else(|| format!("Pola {nazwa} nie ma w zleceniu dokładnie raz"))?;
    let od = stara.as_ptr() as usize - xml.as_ptr() as usize;
    let miejsce = od..od + stara.len();
    xml.replace_range(miejsce, wartosc);
    Ok(())
}

/// Usuwa znaki niedozwolone w XML i zabezpiecza pozostałe.
fn tekst(t: &str) -> String {
    let mut wynik = String::with_capacity(t.len());
    for z in t.trim().chars() {
        match z {
            '&' => wynik += "&amp;",
            '<' => wynik += "&lt;",
            '>' => wynik += "&gt;",
            '\u{fffe}' | '\u{ffff}' => {}
            z if z < ' ' => wynik.push(' '),
            z => wynik.push(z),
        }
    }
    wynik
}

/// Szyfr Windows związany z tym komputerem, taki sam jak w module C#.
fn dpapi(dane: &[u8], szyfruj: bool) -> windows::core::Result<Vec<u8>> {
    let wejscie = CRYPT_INTEGER_BLOB { cbData: dane.len() as u32, pbData: dane.as_ptr().cast_mut() };
    let mut wynik = CRYPT_INTEGER_BLOB::default();
    let flagi = CRYPTPROTECT_LOCAL_MACHINE | CRYPTPROTECT_UI_FORBIDDEN;
    // SAFETY: Windows tylko czyta `wejscie`, a `wynik` wskazuje pamięć, którą sam przydzielił
    // i którą po skopiowaniu zwalniamy.
    unsafe {
        if szyfruj {
            CryptProtectData(&wejscie, None, None, None, None, flagi, &mut wynik)?;
        } else {
            CryptUnprotectData(&wejscie, None, None, None, None, flagi, &mut wynik)?;
        }
        let kopia = std::slice::from_raw_parts(wynik.pbData, wynik.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(wynik.pbData.cast())));
        Ok(kopia)
    }
}

#[cfg(test)]
mod testy {
    use super::*;

    const Z653: &str = include_str!("../testy/order-653.xml");
    const Z654: &str = include_str!("../testy/order-654.xml");

    /// Odczytuje linie z gotowego zlecenia, żeby zbudować je od nowa.
    fn linie(xml: &str) -> Vec<Linia> {
        let linia = |l: &str| {
            let p = |nazwa| pole(l, nazwa).unwrap();
            Linia {
                kanal: p("Channel").parse().unwrap(),
                tiraz: p("TirageId").parse().unwrap(),
                sztuki: p("Quantite").parse().unwrap(),
                folder: p("FolderFichier").strip_prefix(r"\root:\").unwrap().into(),
                nazwa: p("NomFichier").into(),
                obraz: p("Image").into(),
                data: DateTime::strptime("%Y-%m-%dT%H:%M:%S%.fZ", p("ImgDate")).unwrap(),
                data_z_aparatu: p("ImgDateType") == "EXIF:ORIGINAL",
                kilobajty: p("TailleImage").parse().unwrap(),
            }
        };
        xml.split("<LigneDeCommande>").skip(1).map(linia).collect()
    }

    #[test]
    fn identyczne_ze_zleceniami_z_maszyny() {
        // Szablon z jednego zlecenia musi dać drugie, więc różnią się tylko pola, które wypełniamy.
        for (szablon, wzor, ile) in [(Z653, Z654, 2), (Z654, Z653, 3)] {
            let kiedy = Zoned::strptime("%Y-%m-%dT%H:%M:%S%.f%:z", pole(wzor, "DateCommande").unwrap()).unwrap();
            let linie = linie(wzor);
            assert_eq!(linie.len(), ile);
            let klient = pole(wzor, "CmdNomConso").unwrap();
            let szablon = Szablon::ze_zlecenia_spc(szablon).unwrap();
            let xml = szablon.zbuduj(pole(wzor, "CmdLocalePath").unwrap(), &kiedy, klient, &linie).unwrap();
            assert_eq!(format!("\u{feff}{xml}"), wzor);
        }
    }

    #[test]
    fn konto_jest_zaszyfrowane_i_bez_klienta() {
        let plik = crate::folder_testowy("konto").join("konto.dat");
        let z_klientem = Z653.replace("<CmdNumTelConso></", "<CmdNumTelConso>600100200</");
        let szablon = Szablon::ze_zlecenia_spc(&z_klientem).unwrap();
        szablon.zapisz(&plik).unwrap();
        let surowy = std::fs::read(&plik).unwrap();
        assert!(!surowy.windows(8).any(|o| o == b"Password"));
        let wczytany = Szablon::wczytaj(&plik).unwrap();
        assert_eq!((&wczytany.glowa, &wczytany.stopka), (&szablon.glowa, &szablon.stopka));
        assert!(!wczytany.glowa.contains("600100200") && !wczytany.glowa.contains("2026-12-29"));

        std::fs::write(&plik, &surowy[..surowy.len() - 9]).unwrap();
        assert!(Szablon::wczytaj(&plik).err().unwrap().contains("uszkodzony"));
        assert!(Szablon::ze_zlecenia_spc("<X/>").is_err());
        assert!(Szablon::ze_zlecenia_spc(&Z653.replace("DatePassage", "Data")).err().unwrap().contains("DatePassage"));
    }

    #[test]
    fn trudne_znaki_w_nazwach() {
        assert_eq!(tekst(" Ślub & <Kasia>\u{1}\u{ffff}😀 \t"), "Ślub &amp; &lt;Kasia&gt; 😀");
    }
}
