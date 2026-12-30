//! Wiadomości .NET Remoting zapisane ręcznie, bajt w bajt jak w nagraniu rozmowy z maszyną.
//! Formaty są publiczne: ramka to [MS-NRTP], treść to [MS-NRBF].
//!
//! Czytamy tylko nazwę metody i argumenty tekstowe. Ogólny odczyt obiektów .NET potrafi
//! uruchomić obcy kod ukryty w danych z sieci.

use jiff::{civil::DateTime, tz::TimeZone};
use std::io::{self, Read};
use zlecenia::Zlecenie;

const NAJDLUZSZE_PYTANIE: usize = 64 << 10;
const NAJDLUZSZY_NAPIS: usize = 4096;
const USLUGA: &str = "NoritsuRemoteOperation";
const INTERFEJS: &str = "Noritsu.InterComm.IRemoteOperation";
const BIBLIOTEKA: &str = "Noritsu.Intercom, Version=1.0.0.0, Culture=neutral, PublicKeyToken=null";
const KLASA_ZLECENIA: &str = "Noritsu.InterComm.OrderInfo";
const KLASA_PLIKU: &str = "Noritsu.InterComm.OrderFileInfo";
const KLASA_ZDJECIA: &str = "Noritsu.InterComm.PhotoFileInfo";
const POCZATEK: [u8; 17] = [0, 1, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF, 1, 0, 0, 0, 0, 0, 0, 0];

#[derive(Debug, PartialEq)]
pub struct Pytanie {
    pub metoda: String,
    pub argumenty: Vec<String>,
}

#[derive(Debug)]
pub enum Blad {
    /// Połączenie przerwane albo minął czas.
    Siec,
    /// Przyszło coś innego niż pytanie, które znamy.
    Tresc(&'static str),
}

impl From<io::Error> for Blad {
    fn from(_: io::Error) -> Self {
        Self::Siec
    }
}

// ---- odczyt pytania

/// Czyta jedno pytanie. `None`: druga strona zakończyła połączenie.
pub fn czytaj(s: &mut impl Read) -> Result<Option<Pytanie>, Blad> {
    let mut pierwszy = [0];
    if s.read(&mut pierwszy)? == 0 {
        return Ok(None);
    }
    let ramka: [u8; 13] = bajty(s)?;
    if pierwszy != *b"." || ramka[..5] != *b"NET\x01\0" {
        return Err(Blad::Tresc("to nie jest wiadomość .NET Remoting"));
    }
    if ramka[5..9] != [0; 4] {
        return Err(Blad::Tresc("nieznany rodzaj wiadomości"));
    }
    let dlugosc = dlugosc(&ramka[9..], NAJDLUZSZE_PYTANIE)?;
    let mut adres: Option<String> = None;
    for _ in 0..20 {
        let znacznik = u16::from_le_bytes(bajty(s)?);
        if znacznik == 0 {
            let adres = adres.ok_or(Blad::Tresc("brak adresu usługi"))?;
            if !do_uslugi(&adres) {
                return Err(Blad::Tresc("nieznana usługa"));
            }
            let mut tresc = vec![0; dlugosc];
            s.read_exact(&mut tresc)?;
            return wywolanie(&tresc).map(Some);
        }
        if znacznik == 1 {
            napis_naglowka(s)?;
            napis_naglowka(s)?;
            continue;
        }
        match bajty(s)? {
            [0] => {}
            [1] => {
                let napis = napis_naglowka(s)?;
                if znacznik == 4 {
                    adres = Some(napis);
                }
            }
            [2] => drop(bajty::<1>(s)?),
            [3] => drop(bajty::<2>(s)?),
            [4] => drop(bajty::<4>(s)?),
            _ => return Err(Blad::Tresc("nieznany nagłówek")),
        }
    }
    Err(Blad::Tresc("za dużo nagłówków"))
}

/// Część adresu z IP i portem zależy od ustawień maszyny, więc liczy się tylko koniec.
fn do_uslugi(adres: &str) -> bool {
    adres.rsplit('/').next().is_some_and(|koniec| koniec.eq_ignore_ascii_case(USLUGA))
}

fn wywolanie(mut tresc: &[u8]) -> Result<Pytanie, Blad> {
    let s = &mut tresc;
    let poczatek: [u8; 17] = bajty(s)?;
    // Numery obiektów na miejscach 1-8 zależą od rodzaju klienta .NET. Oba warianty są dobre.
    if poczatek[0] != POCZATEK[0] || poczatek[9..] != POCZATEK[9..] || bajty(s)? != [0x15] {
        return Err(Blad::Tresc("to nie jest wywołanie metody"));
    }
    let flagi = u32::from_le_bytes(bajty(s)?);
    let metoda = wartosc(s)?;
    if !wartosc(s)?.starts_with(INTERFEJS) {
        return Err(Blad::Tresc("nieznany interfejs"));
    }
    let argumenty = match flagi & 3 {
        1 => Vec::new(),
        2 => {
            let ile = dlugosc(&bajty::<4>(s)?, 8)?;
            (0..ile).map(|_| wartosc(s)).collect::<Result<_, _>>()?
        }
        _ => return Err(Blad::Tresc("nieobsługiwany zapis argumentów")),
    };
    Ok(Pytanie { metoda, argumenty })
}

fn wartosc(s: &mut impl Read) -> Result<String, Blad> {
    if bajty(s)? != [0x12] {
        return Err(Blad::Tresc("argument nie jest tekstem"));
    }
    // Długość po siedem bitów w bajcie, najstarszy bit zapowiada następny bajt.
    let mut dlugosc = 0;
    for i in 0..3 {
        let [b] = bajty(s)?;
        dlugosc |= usize::from(b & 0x7F) << (7 * i);
        if b & 0x80 == 0 {
            return tekst(s, dlugosc);
        }
    }
    Err(Blad::Tresc("za długi tekst"))
}

fn tekst(s: &mut impl Read, dlugosc: usize) -> Result<String, Blad> {
    if dlugosc > NAJDLUZSZY_NAPIS {
        return Err(Blad::Tresc("za długi tekst"));
    }
    let mut b = vec![0; dlugosc];
    s.read_exact(&mut b)?;
    String::from_utf8(b).map_err(|_| Blad::Tresc("tekst nie jest w UTF-8"))
}

fn napis_naglowka(s: &mut impl Read) -> Result<String, Blad> {
    let [kodowanie] = bajty(s)?;
    let dlugosc = dlugosc(&bajty::<4>(s)?, NAJDLUZSZY_NAPIS)?;
    if kodowanie == 1 {
        return tekst(s, dlugosc);
    }
    let mut b = vec![0; dlugosc];
    s.read_exact(&mut b)?;
    let znaki: Vec<_> = b.as_chunks().0.iter().map(|&z| u16::from_le_bytes(z)).collect();
    Ok(String::from_utf16_lossy(&znaki))
}

fn dlugosc(b: &[u8], najwiecej: usize) -> Result<usize, Blad> {
    let b = b.try_into().map_err(|_| Blad::Tresc("nieprawidłowa długość"))?;
    let dlugosc = usize::try_from(i32::from_le_bytes(b)).ok().filter(|&d| d <= najwiecej);
    dlugosc.ok_or(Blad::Tresc("nieprawidłowa długość"))
}

fn bajty<const N: usize>(s: &mut impl Read) -> io::Result<[u8; N]> {
    let mut b = [0; N];
    s.read_exact(&mut b).map(|()| b)
}

// ---- odpowiedzi

pub fn logiczna(wartosc: bool) -> Vec<u8> {
    let mut p = Pisarz::nowy();
    p.bajty(&[0x16, 0x41, 0x08, 0, 0, 1, wartosc.into()]);
    p.odwolania(1);
    p.kontekst(2, -3);
    p.koniec()
}

pub fn plik(dane: &[u8]) -> Vec<u8> {
    let mut p = Pisarz::nowy();
    p.bajty(&[0x16, 0x41, 0x10, 0, 0]);
    p.odwolania(2);
    p.rekord(0x0F, 2);
    p.liczba(dane.len() as i32);
    p.bajty(&[2]);
    p.bajty(dane);
    p.kontekst(3, -4);
    p.koniec()
}

/// Kiosk nie udostępnia zdjęć do przeglądania, więc lista jest zawsze pusta.
pub fn brak_zdjec() -> Vec<u8> {
    let mut p = Pisarz::nowy();
    p.poczatek_listy(KLASA_ZDJECIA, 0);
    p.tablica(5, KLASA_ZDJECIA, &[]);
    p.koniec()
}

pub fn zlecenia(zlecenia: &[Zlecenie]) -> Vec<u8> {
    let mut p = Pisarz::nowy();
    p.poczatek_listy(KLASA_ZLECENIA, zlecenia.len());
    // Numery obiektów rosną w kolejności, w jakiej ktoś się do nich pierwszy raz odwołał:
    // wszystkie zlecenia, potem ich listy, tablice plików i na końcu pliki.
    let mut numer = 6;
    let mut nowy = || {
        numer += 1;
        numer
    };
    let id_zlecen: Vec<_> = zlecenia.iter().map(|_| nowy()).collect();
    p.tablica(5, KLASA_ZLECENIA, &id_zlecen);

    let mut id_list = Vec::new();
    for (z, &id) in zlecenia.iter().zip(&id_zlecen) {
        // Pełny opis klasy ma tylko pierwszy obiekt, kolejne się na niego powołują.
        if id == id_zlecen[0] {
            p.klasa(id, KLASA_ZLECENIA, &["_DirName", "_DirSize", "_OrderDate", "_FileInfoList"]);
            p.bajty(&[1, 0, 0, 3, 9, 13]);
            p.napis(&lista(KLASA_PLIKU));
            p.liczba(4);
        } else {
            p.jak(id, id_zlecen[0]);
        }
        p.rekord(0x06, nowy());
        p.napis(&z.nazwa);
        p.dluga(z.rozmiar());
        p.dluga(czas(z.data));
        id_list.push(nowy());
        p.rekord(0x09, id_list[id_list.len() - 1]);
    }

    let mut id_tablic = Vec::new();
    for (z, &id) in zlecenia.iter().zip(&id_list) {
        id_tablic.push(nowy());
        if id == id_list[0] {
            p.opis_listy(id, KLASA_PLIKU);
        } else {
            p.jak(id, id_list[0]);
        }
        p.rekord(0x09, id_tablic[id_tablic.len() - 1]);
        p.liczba(z.pliki.len() as i32);
        p.liczba(z.pliki.len() as i32);
    }

    let mut id_plikow = Vec::new();
    for (z, &id) in zlecenia.iter().zip(&id_tablic) {
        let od = id_plikow.len();
        id_plikow.extend(z.pliki.iter().map(|_| nowy()));
        p.tablica(id, KLASA_PLIKU, &id_plikow[od..]);
    }

    for ((sciezka, rozmiar), &id) in zlecenia.iter().flat_map(|z| &z.pliki).zip(&id_plikow) {
        if id == id_plikow[0] {
            p.klasa(id, KLASA_PLIKU, &["_FilePath", "_FileSize"]);
            p.bajty(&[1, 0, 9]);
            p.liczba(4);
        } else {
            p.jak(id, id_plikow[0]);
        }
        p.rekord(0x06, nowy());
        p.napis(sciezka);
        p.dluga(*rozmiar);
    }
    p.koniec()
}

/// Czas .NET: setki nanosekund od roku 1, z najstarszym bitem oznaczającym czas lokalny.
fn czas(data: DateTime) -> u64 {
    const DO_1970: i128 = 621_355_968_000_000_000;
    let od_1970 = data.to_zoned(TimeZone::UTC).map_or(0, |z| z.timestamp().as_nanosecond() / 100);
    (od_1970 + DO_1970) as u64 | 1 << 63
}

fn lista(klasa: &str) -> String {
    format!("System.Collections.Generic.List`1[[{klasa}, {BIBLIOTEKA}]]")
}

/// Pisze rekordy [MS-NRBF]. Pierwszy bajt rekordu to jego rodzaj.
struct Pisarz(Vec<u8>);

impl Pisarz {
    fn nowy() -> Self {
        // Zera na końcu: długość, uzupełniana w `koniec`, i pusta lista nagłówków.
        let mut b = b".NET\x01\0\x02\0\0\0\0\0\0\0\0\0".to_vec();
        b.extend(POCZATEK);
        Self(b)
    }

    fn koniec(mut self) -> Vec<u8> {
        self.0.push(0x0B);
        let dlugosc = (self.0.len() - 16) as i32;
        self.0[10..14].copy_from_slice(&dlugosc.to_le_bytes());
        self.0
    }

    fn bajty(&mut self, b: &[u8]) {
        self.0.extend_from_slice(b);
    }

    fn liczba(&mut self, v: i32) {
        self.bajty(&v.to_le_bytes());
    }

    fn dluga(&mut self, v: u64) {
        self.bajty(&v.to_le_bytes());
    }

    fn napis(&mut self, s: &str) {
        let mut n = s.len();
        while n >= 0x80 {
            self.0.push(n as u8 | 0x80);
            n >>= 7;
        }
        self.0.push(n as u8);
        self.bajty(s.as_bytes());
    }

    fn rekord(&mut self, rodzaj: u8, id: i32) {
        self.0.push(rodzaj);
        self.liczba(id);
    }

    /// Obiekt tej samej klasy co wcześniejszy, więc bez opisu pól.
    fn jak(&mut self, id: i32, wzor: i32) {
        self.rekord(0x01, id);
        self.liczba(wzor);
    }

    fn pola(&mut self, nazwa: &str, pola: &[&str]) {
        self.napis(nazwa);
        self.liczba(pola.len() as i32);
        pola.iter().for_each(|p| self.napis(p));
    }

    /// Klasa z biblioteki Noritsu.
    fn klasa(&mut self, id: i32, nazwa: &str, pola: &[&str]) {
        self.rekord(0x05, id);
        self.pola(nazwa, pola);
    }

    fn odwolania(&mut self, ile: i32) {
        self.rekord(0x10, 1);
        self.liczba(ile);
        (0..ile).for_each(|i| self.rekord(0x09, 2 + i));
    }

    fn poczatek_listy(&mut self, klasa: &str, ile: usize) {
        self.bajty(&[0x16, 0x41, 0x10, 0, 0]);
        self.odwolania(2);
        self.rekord(0x0C, 4);
        self.napis(BIBLIOTEKA);
        self.opis_listy(2, klasa);
        self.rekord(0x09, 5);
        self.liczba(ile as i32);
        self.liczba(ile as i32);
        self.kontekst(3, -6);
    }

    fn opis_listy(&mut self, id: i32, klasa: &str) {
        self.rekord(0x04, id);
        self.pola(&lista(klasa), &["_items", "_size", "_version"]);
        self.bajty(&[4, 0, 0]);
        self.napis(&format!("{klasa}[]"));
        self.liczba(4);
        self.bajty(&[8, 8]);
    }

    /// Tablica z odwołaniami. Ma tyle miejsc, ile zajęłaby lista .NET, a wolne są puste.
    fn tablica(&mut self, id: i32, klasa: &str, odwolania: &[i32]) {
        let miejsca = if odwolania.is_empty() { 0 } else { odwolania.len().next_power_of_two().max(4) };
        self.rekord(0x07, id);
        self.0.push(0);
        self.liczba(1);
        self.liczba(miejsca as i32);
        self.0.push(0x04);
        self.napis(klasa);
        self.liczba(4);
        odwolania.iter().for_each(|&o| self.rekord(0x09, o));
        match miejsca - odwolania.len() {
            0 => {}
            1 => self.0.push(0x0A),
            puste @ 2..=255 => self.bajty(&[0x0D, puste as u8]),
            puste => self.rekord(0x0E, puste as i32),
        }
    }

    fn kontekst(&mut self, id: i32, id_guid: i32) {
        self.rekord(0x04, id);
        self.pola("System.Runtime.Remoting.Messaging.LogicalCallContext", &["E2ETrace.ActivityID"]);
        self.0.push(3);
        self.napis("System.Guid");
        self.rekord(0x04, id_guid);
        self.pola("System.Guid", &["_a", "_b", "_c", "_d", "_e", "_f", "_g", "_h", "_i", "_j", "_k"]);
        self.bajty(&[0; 11]);
        self.bajty(&[8, 7, 7, 2, 2, 2, 2, 2, 2, 2, 2]);
        self.bajty(&[0; 16]);
    }
}

#[cfg(test)]
pub mod testy {
    use super::*;
    use std::path::PathBuf;

    pub fn wzor(nazwa: &str) -> Vec<u8> {
        std::fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testy").join(nazwa)).unwrap()
    }

    fn zlecenie(nazwa: &str, data: &str, pliki: &[(&str, u64)]) -> Zlecenie {
        let pliki = pliki.iter().map(|&(s, r)| (s.to_string(), r)).collect();
        Zlecenie { nazwa: nazwa.into(), data: data.parse().unwrap(), pliki }
    }

    #[test]
    fn odpowiedzi_jak_w_nagraniu() {
        for (nazwa, wartosc) in [("ArchiveOrder", true), ("isBorneActive", true), ("isCmdEnCours", true), ("isBorneWaitingPwd", false)] {
            assert_eq!(logiczna(wartosc), wzor(&format!("nagrane/{nazwa}-odpowiedz1.bin")), "{nazwa}");
        }
        assert_eq!(brak_zdjec(), wzor("nagrane/GetPhotoFileInfos-odpowiedz1.bin"));
        assert_eq!(zlecenia(&[]), wzor("nagrane/GetOrdersReady-pusto-odpowiedz1.bin"));
        let jedno = |nazwa, data, zdjecie| zlecenia(&[zlecenie(nazwa, data, &[(zdjecie, 290_341), (r"DATA\order.xml", 3329)])]);
        assert_eq!(
            jedno("o0100648", "2026-12-29T12:56:48.565", r"IMAGE\1_082335866_CH203.jpg"),
            wzor("nagrane/GetOrdersReady-zlecenie-odpowiedz1.bin")
        );
        assert_eq!(
            jedno("o0100649", "2026-12-29T12:57:10.179", r"IMAGE\1_066554672_CH204.jpg"),
            wzor("nagrane/GetOrdersReady-zlecenie-odpowiedz2.bin")
        );
    }

    #[test]
    fn odpowiedzi_jak_z_prawdziwego_net() {
        let a = zlecenie("o0100701", "2026-12-30T10:00:00.123", &[(r"IMAGE\1_000000001_CH203.jpg", 1000), (r"DATA\order.xml", 3000)]);
        let b = zlecenie(
            "o0100702",
            "2026-12-30T10:01:00.456",
            &[
                (r"IMAGE\1_000000002_CH204.jpg", 1000),
                (r"IMAGE\2_000000003_CH080.jpg", 2000),
                (r"IMAGE\3_000000004_CH216.jpg", 3000),
                (r"IMAGE\4_000000005_CH203.jpg", 4000),
                (r"DATA\order.xml", 5000),
            ],
        );
        let nasze = [
            ("GetOrdersReady-0-zlecen", zlecenia(&[])),
            ("GetOrdersReady-1-zlecenie-2-pliki", zlecenia(std::slice::from_ref(&a))),
            ("GetOrdersReady-2-zlecenia-2-i-5-plikow", zlecenia(&[a, b])),
            ("GetOrderFileData-10-bajtow-0-9", plik(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9])),
            ("GetPhotoFileInfos-pusta", brak_zdjec()),
            ("logiczna-true", logiczna(true)),
            ("logiczna-false", logiczna(false)),
        ];
        for (nazwa, odpowiedz) in nasze {
            assert_eq!(odpowiedz, wzor(&format!("wygenerowane/{nazwa}.bin")), "{nazwa}");
        }
    }

    #[test]
    fn nagrane_pytania() {
        for (plik, metoda, argumenty) in [
            ("isBorneActive-pytanie1", "isBorneActive", &[][..]),
            ("isCmdEnCours-pytanie1", "isCmdEnCours", &[]),
            ("isBorneWaitingPwd-pytanie1", "isBorneWaitingPwd", &[]),
            ("GetPhotoFileInfos-pytanie1", "GetPhotoFileInfos", &[]),
            ("GetOrdersReady-pusto-pytanie1", "GetOrdersReady", &[]),
            ("GetOrdersReady-zlecenie-pytanie1", "GetOrdersReady", &[]),
            ("GetOrderFileData-zdjecie-pytanie1", "GetOrderFileData", &["o0100648", r"IMAGE\1_082335866_CH203.jpg"]),
            ("GetOrderFileData-zdjecie-pytanie2", "GetOrderFileData", &["o0100649", r"IMAGE\1_066554672_CH204.jpg"]),
            ("GetOrderFileData-xml-pytanie2", "GetOrderFileData", &["o0100648", r"DATA\order.xml"]),
            ("GetOrderFileData-xml-pytanie1", "GetOrderFileData", &["o0100649", r"DATA\order.xml"]),
            ("ArchiveOrder-pytanie1", "ArchiveOrder", &["o0100649"]),
            ("ArchiveOrder-pytanie2", "ArchiveOrder", &["o0100648"]),
        ] {
            let bajty = wzor(&format!("nagrane/{plik}.bin"));
            let mut s = &bajty[..];
            let p = czytaj(&mut s).unwrap().unwrap();
            assert_eq!((p.metoda.as_str(), &p.argumenty[..]), (metoda, &argumenty.iter().map(|a| a.to_string()).collect::<Vec<_>>()[..]), "{plik}");
            // Cała wiadomość przeczytana, więc następne pytanie zacznie się we właściwym miejscu.
            assert_eq!(czytaj(&mut s).unwrap(), None, "{plik}");
        }
    }

    #[test]
    fn dziwne_bajty_nigdy_nie_wywracaja_programu() {
        let dobre = wzor("nagrane/GetOrderFileData-zdjecie-pytanie1.bin");
        for ile in 1..dobre.len() {
            assert!(czytaj(&mut &dobre[..ile]).is_err(), "ucięte po {ile}");
        }
        for i in 0..dobre.len() {
            for nowy in [0, 1, 0x7F, 0x80, 0xFF] {
                let mut zmienione = dobre.clone();
                zmienione[i] = nowy;
                _ = czytaj(&mut &zmienione[..]);
            }
        }
        assert!(czytaj(&mut &b"GET / HTTP/1.1\r\nHost: kiosk\r\n\r\n"[..]).is_err());
        // Klient .NET bez kontekstu wywołania ma tu zera zamiast 1 i -1.
        let od = dobre.windows(17).position(|o| o == POCZATEK).unwrap();
        let mut bez_kontekstu = dobre.clone();
        bez_kontekstu[od + 1..od + 9].fill(0);
        assert!(czytaj(&mut &bez_kontekstu[..]).is_ok());
    }
}
