use crate::protokol::{self, Blad, Pytanie};
use std::{
    collections::HashSet,
    io::{self, BufReader, Read, Write},
    net::{IpAddr, Ipv4Addr, TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering::SeqCst},
    },
    thread,
    time::{Duration, Instant},
};
use zlecenia::{Dziennik, Magazyn};

const NAJWIECEJ_POLACZEN: usize = 16;
/// Maszyna potrafi milczeć na otwartym połączeniu przez 30 sekund.
const LIMIT_CZASU: Duration = Duration::from_secs(60);

pub struct Serwer {
    nasluch: TcpListener,
    stan: Arc<Stan>,
}

struct Stan {
    magazyn: Magazyn,
    maszyna: Ipv4Addr,
    dziennik: Dziennik,
    polaczenia: AtomicUsize,
    /// Pliki, które maszyna już pobrała, ale nie potwierdziła jeszcze zlecenia.
    wyslane: Mutex<HashSet<(String, String)>>,
    ostatnie_pytanie: Mutex<Instant>,
}

impl Serwer {
    /// Odpowiada wyłącznie komputerowi `maszyna`. Protokół nie ma hasła.
    pub fn otworz(magazyn: Magazyn, maszyna: Ipv4Addr, port: u16, dziennik: Dziennik) -> Result<Self, String> {
        // Próba na jednym komputerze nie otwiera niczego na sieć.
        let adres = if maszyna.is_loopback() { Ipv4Addr::LOCALHOST } else { Ipv4Addr::UNSPECIFIED };
        let nasluch = TcpListener::bind((adres, port)).map_err(|e| {
            // PBIntercom w tej sytuacji działa dalej i milczy, a zlecenia nie wychodzą.
            format!("Nie można otworzyć portu {port} do rozmowy z maszyną. Prawdopodobnie działa jeszcze SPC (PBIntercom.exe). {e}")
        })?;
        let stan = Stan {
            magazyn,
            maszyna,
            dziennik,
            polaczenia: AtomicUsize::new(0),
            wyslane: Mutex::default(),
            ostatnie_pytanie: Mutex::new(Instant::now()),
        };
        Ok(Self { nasluch, stan: Arc::new(stan) })
    }

    pub fn port(&self) -> io::Result<u16> {
        Ok(self.nasluch.local_addr()?.port())
    }

    pub fn magazyn(&self) -> &Magazyn {
        &self.stan.magazyn
    }

    /// Od jak dawna maszyna o nic nie pytała. Normalnie pyta co około 30 sekund.
    pub fn cisza(&self) -> Duration {
        self.stan.ostatnie_pytanie.lock().unwrap_or_else(|e| e.into_inner()).elapsed()
    }

    /// Przyjmuje połączenia, aż program się skończy.
    pub fn pracuj(&self) -> ! {
        let mut ostatnia_odmowa: Option<Instant> = None;
        loop {
            let (polaczenie, kto) = match self.nasluch.accept() {
                Ok(p) => p,
                Err(e) => {
                    self.stan.dziennik.zapisz(format!("Błąd przyjmowania połączenia: {e}"));
                    thread::sleep(Duration::from_millis(500));
                    continue;
                }
            };
            let stan = self.stan.clone();
            if kto.ip() != IpAddr::V4(stan.maszyna) || stan.polaczenia.load(SeqCst) >= NAJWIECEJ_POLACZEN {
                // Raz na minutę: ktoś, kto puka bez przerwy, nie może zapełnić dysku dziennikiem.
                if ostatnia_odmowa.is_none_or(|kiedy| kiedy.elapsed() > Duration::from_secs(60)) {
                    ostatnia_odmowa = Some(Instant::now());
                    stan.dziennik.zapisz(format!("Odrzucono połączenie z adresu {}", kto.ip()));
                }
                continue;
            }
            stan.polaczenia.fetch_add(1, SeqCst);
            thread::spawn(move || {
                let _licznik = Zajete(&stan.polaczenia);
                stan.rozmowa(polaczenie);
            });
        }
    }
}

struct Zajete<'a>(&'a AtomicUsize);

impl Drop for Zajete<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, SeqCst);
    }
}

impl Stan {
    /// Jedno połączenie to wiele pytań, jedno po drugim. Zamyka je maszyna.
    fn rozmowa(&self, polaczenie: TcpStream) {
        let gotowe = polaczenie
            .set_nodelay(true)
            .and_then(|()| polaczenie.set_read_timeout(Some(LIMIT_CZASU)))
            .and_then(|()| polaczenie.set_write_timeout(Some(LIMIT_CZASU)));
        if let Err(e) = gotowe {
            return self.dziennik.zapisz(format!("Nie można przygotować połączenia: {e}"));
        }
        let mut wejscie = BufReader::new(Podglad { zrodlo: &polaczenie, poczatek: Vec::new() });
        loop {
            wejscie.get_mut().poczatek.clear();
            let pytanie = match protokol::czytaj(&mut wejscie) {
                Ok(Some(p)) => p,
                // Koniec rozmowy albo cisza na łączu: tak kończy się każde zwykłe połączenie.
                Ok(None) | Err(Blad::Siec) => return,
                Err(Blad::Tresc(e)) => {
                    let tresc = wejscie.get_ref().poczatek.escape_ascii();
                    return self.dziennik.zapisz(format!("Odrzucono wiadomość: {e} | {tresc}"));
                }
            };
            *self.ostatnie_pytanie.lock().unwrap_or_else(|e| e.into_inner()) = Instant::now();
            let wynik = self.odpowiedz(&pytanie).and_then(|o| {
                (&polaczenie).write_all(&o).map_err(|e| format!("połączenie przerwane: {e}"))
            });
            if let Err(e) = wynik {
                return self.dziennik.zapisz(format!("Nie można odpowiedzieć na {}: {e}", pytanie.metoda.escape_debug()));
            }
        }
    }

    fn odpowiedz(&self, p: &Pytanie) -> Result<Vec<u8>, String> {
        let argumenty: Vec<_> = p.argumenty.iter().map(String::as_str).collect();
        Ok(match (p.metoda.as_str(), &argumenty[..]) {
            ("isBorneActive", []) => protokol::logiczna(true),
            // „Zajęty”: przy odpowiedzi „wolny” maszyna próbuje jeszcze aktualizować SPC.
            ("isCmdEnCours", []) => protokol::logiczna(true),
            ("isBorneWaitingPwd", []) => protokol::logiczna(false),
            ("GetPhotoFileInfos", []) => protokol::brak_zdjec(),
            ("GetOrdersReady", []) => protokol::zlecenia(&self.magazyn.lista()),
            ("GetOrderFileData", &[nazwa, sciezka]) => {
                let dane = self.magazyn.czytaj_plik(nazwa, sciezka)?;
                self.wyslane().insert((nazwa.into(), sciezka.into()));
                protokol::plik(&dane)
            }
            ("ArchiveOrder", &[nazwa]) => {
                self.sprawdz_pobrane(nazwa);
                let ok = self.magazyn.archiwizuj(nazwa);
                let co = if ok { nazwa } else { "nieznanego zlecenia" };
                self.dziennik.zapisz(format!("Maszyna potwierdziła odbiór {co}"));
                protokol::logiczna(ok)
            }
            _ => return Err(format!("nieobsługiwane pytanie, argumentów: {}", argumenty.len())),
        })
    }

    /// Zapisuje w dzienniku pliki, których maszyna nie pobrała, choć potwierdza zlecenie.
    fn sprawdz_pobrane(&self, nazwa: &str) {
        let lista = self.magazyn.lista();
        let mut wyslane = self.wyslane();
        for (sciezka, _) in lista.iter().filter(|z| z.nazwa == nazwa).flat_map(|z| &z.pliki) {
            if !wyslane.contains(&(nazwa.into(), sciezka.clone())) {
                self.dziennik.zapisz(format!("UWAGA: maszyna potwierdza {nazwa}, ale nie pobrała {sciezka}"));
            }
        }
        wyslane.retain(|(zlecenie, _)| zlecenie != nazwa);
    }

    fn wyslane(&self) -> std::sync::MutexGuard<'_, HashSet<(String, String)>> {
        self.wyslane.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Pamięta początek wiadomości, żeby po błędzie było wiadomo, co przyszło.
struct Podglad<'a> {
    zrodlo: &'a TcpStream,
    poczatek: Vec<u8>,
}

impl Read for Podglad<'_> {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        let n = self.zrodlo.read(b)?;
        let ile = n.min(600_usize.saturating_sub(self.poczatek.len()));
        self.poczatek.extend_from_slice(&b[..ile]);
        Ok(n)
    }
}

#[cfg(test)]
mod testy {
    use super::*;
    use crate::protokol::testy::wzor;
    use std::{fs, path::PathBuf};

    fn uruchom(nazwa: &str, maszyna: Ipv4Addr) -> (PathBuf, Arc<Serwer>) {
        let dane = std::env::temp_dir().join(format!("fotokiosk-serwer-{nazwa}-{}", std::process::id()));
        _ = fs::remove_dir_all(&dane);
        let dziennik = Dziennik::nowy(&dane, false);
        let magazyn = Magazyn::otworz(&dane, dziennik.clone()).unwrap();
        let serwer = Arc::new(Serwer::otworz(magazyn, maszyna, 0, dziennik).unwrap());
        let watek = serwer.clone();
        thread::spawn(move || watek.pracuj());
        (dane, serwer)
    }

    fn polacz(s: &Serwer) -> TcpStream {
        let p = TcpStream::connect((Ipv4Addr::LOCALHOST, s.port().unwrap())).unwrap();
        p.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        p
    }

    fn zapytaj(mut p: &TcpStream, pytanie: &str) -> Vec<u8> {
        p.write_all(&wzor(&format!("nagrane/{pytanie}.bin"))).unwrap();
        let mut odpowiedz = vec![0; 16];
        p.read_exact(&mut odpowiedz).unwrap();
        let dlugosc = i32::from_le_bytes(odpowiedz[10..14].try_into().unwrap()) as usize;
        odpowiedz.resize(16 + dlugosc, 0);
        p.read_exact(&mut odpowiedz[16..]).unwrap();
        odpowiedz
    }

    fn dziennik(dane: &std::path::Path) -> String {
        fs::read_dir(dane.join("Dziennik")).unwrap().map(|p| fs::read_to_string(p.unwrap().path()).unwrap()).collect()
    }

    /// Zlecenie 648 takie jak w nagraniu: te same nazwy, rozmiary i data.
    fn zlecenie_648(dane: &std::path::Path) -> (Vec<u8>, Vec<u8>) {
        let folder = dane.join(r"Gotowe\o0100648");
        fs::create_dir_all(folder.join("IMAGE")).unwrap();
        fs::create_dir_all(folder.join("DATA")).unwrap();
        let zdjecie: Vec<u8> = (0..290_341u32).map(|i| (i * 7) as u8).collect();
        fs::write(folder.join(r"IMAGE\1_082335866_CH203.jpg"), &zdjecie).unwrap();
        let mut xml = "<DateCommande>2026-12-29T12:56:48.565+01:00</DateCommande><Image>1_082335866_CH203.jpg</Image>".to_string();
        xml += &" ".repeat(3329 - xml.len());
        fs::write(folder.join(r"DATA\order.xml"), &xml).unwrap();
        (zdjecie, xml.into_bytes())
    }

    #[test]
    fn cala_nagrana_rozmowa_na_jednym_polaczeniu() {
        let (dane, serwer) = uruchom("rozmowa", Ipv4Addr::LOCALHOST);
        let p = polacz(&serwer);
        for pytanie in ["isBorneActive", "GetOrdersReady-pusto", "isCmdEnCours", "isBorneWaitingPwd", "GetPhotoFileInfos"] {
            let odpowiedz = zapytaj(&p, &format!("{pytanie}-pytanie1"));
            assert_eq!(odpowiedz, wzor(&format!("nagrane/{pytanie}-odpowiedz1.bin")), "{pytanie}");
        }
        let (zdjecie, xml) = zlecenie_648(&dane);
        assert_eq!(zapytaj(&p, "GetOrdersReady-zlecenie-pytanie1"), wzor("nagrane/GetOrdersReady-zlecenie-odpowiedz1.bin"));
        assert_eq!(zapytaj(&p, "GetOrderFileData-zdjecie-pytanie1"), protokol::plik(&zdjecie));
        assert_eq!(zapytaj(&p, "GetOrderFileData-xml-pytanie2"), protokol::plik(&xml));
        assert_eq!(zapytaj(&p, "ArchiveOrder-pytanie2"), wzor("nagrane/ArchiveOrder-odpowiedz1.bin"));
        assert_eq!(zapytaj(&p, "GetOrdersReady-pusto-pytanie1"), wzor("nagrane/GetOrdersReady-pusto-odpowiedz1.bin"));
        // Powtórzone potwierdzenie: tak. Nieznane zlecenie: nie.
        assert_eq!(zapytaj(&p, "ArchiveOrder-pytanie2"), protokol::logiczna(true));
        assert_eq!(zapytaj(&p, "ArchiveOrder-pytanie1"), protokol::logiczna(false));
        assert!(dane.join(r"Archiwum\o0100648\DATA\order.xml").exists());
        assert!(serwer.cisza() < Duration::from_secs(5));
        assert!(!dziennik(&dane).contains("UWAGA"));
    }

    #[test]
    fn potwierdzenie_bez_pobrania_zostawia_slad() {
        let (dane, serwer) = uruchom("bez-pobrania", Ipv4Addr::LOCALHOST);
        zlecenie_648(&dane);
        let p = polacz(&serwer);
        zapytaj(&p, "GetOrderFileData-xml-pytanie2");
        zapytaj(&p, "ArchiveOrder-pytanie2");
        let dziennik = dziennik(&dane);
        assert!(dziennik.contains(r"nie pobrała IMAGE\1_082335866_CH203.jpg"));
        assert!(!dziennik.contains(r"nie pobrała DATA"));
    }

    #[test]
    fn obcy_komputer_i_obce_pytania_nic_nie_dostaja() {
        use io::ErrorKind::{ConnectionAborted, ConnectionReset};
        let koniec = |mut p: TcpStream| match p.read(&mut [0; 100]) {
            Ok(ile) => ile == 0,
            Err(e) => matches!(e.kind(), ConnectionAborted | ConnectionReset),
        };
        // Maszyna ma inny adres niż ten, z którego przychodzi połączenie.
        let (dane, serwer) = uruchom("obcy", Ipv4Addr::new(127, 0, 0, 2));
        assert!(koniec(polacz(&serwer)));
        thread::sleep(Duration::from_millis(100));
        assert!(dziennik(&dane).contains("Odrzucono połączenie z adresu 127.0.0.1"));

        let (dane, serwer) = uruchom("obce-pytania", Ipv4Addr::LOCALHOST);
        let mut p = polacz(&serwer);
        p.write_all(b"GET / HTTP/1.1\r\n\r\n").unwrap();
        assert!(koniec(p));
        // Metoda, która w SPC kasuje pliki. Nazwa tej samej długości, więc reszta się zgadza.
        let mut kasuj = wzor("nagrane/GetPhotoFileInfos-pytanie1.bin");
        let od = kasuj.windows(17).position(|o| o == b"GetPhotoFileInfos").unwrap();
        kasuj[od..od + 17].copy_from_slice(b"SupprimerPhotoFil");
        let mut p = polacz(&serwer);
        p.write_all(&kasuj).unwrap();
        assert!(koniec(p));
        thread::sleep(Duration::from_millis(100));
        let dziennik = dziennik(&dane);
        assert!(dziennik.contains("GET / HTTP") && dziennik.contains("SupprimerPhotoFil"), "{dziennik}");
        // Po złych wiadomościach serwer dalej działa.
        assert_eq!(zapytaj(&polacz(&serwer), "isBorneActive-pytanie1"), protokol::logiczna(true));
    }

    #[test]
    fn zajety_port_jest_zgloszony_od_razu() {
        let (dane, serwer) = uruchom("port", Ipv4Addr::LOCALHOST);
        let magazyn = Magazyn::otworz(&dane, Dziennik::default()).unwrap();
        let drugi = Serwer::otworz(magazyn, Ipv4Addr::LOCALHOST, serwer.port().unwrap(), Dziennik::default());
        assert!(drugi.err().unwrap().contains("SPC"));
    }
}
