//! Zlecenie odłożone, gdy ktoś włożył inny nośnik. Czeka 24 godziny, a wraca dopiero po
//! podłączeniu tego samego nośnika, więc następny klient go nie zobaczy.
//!
//! Obok leży zamówienie, nad którym klient właśnie pracuje ([`TERAZ`]), zapisywane po każdej
//! zmianie. Kto skończy albo odłoży zlecenie, kasuje je. Jeśli więc jest na dysku przy starcie
//! programu, to znaczy, że kiosk stracił prąd, i staje się zleceniem odłożonym.
//!
//! W pliku są nazwy zdjęć, liczby sztuk i kadry, bez samych zdjęć. Zdjęcia trzyma `kopie`.

use crate::kopie::Kopie;
use nosniki::{Nosnik, Plik, Rodzaj};
use rdzen::{
    kadr::Kadr,
    obrobka::Obrobka,
    produkty::Kanal,
    wybor::{self, NAJWIECEJ_KOPII, Pozycja, Wybor, ZdjecieId, numer_kopii},
};
use std::{
    collections::VecDeque,
    fs::{self, File},
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, PoisonError},
    thread,
    time::{Duration, SystemTime},
};

pub const WAZNE: Duration = Duration::from_secs(24 * 60 * 60);
/// Pełny kadr: całe zdjęcie z białymi paskami.
const PELNY: &str = "pelny";
/// Ramka przestawiona: na poziomym zdjęciu stoi pionowo albo odwrotnie.
const W_POPRZEK: &str = "w-poprzek";
/// Odbicie zdjęcia w lustrze.
const POZIOMO: &str = "poziomo";
const PIONOWO: &str = "pionowo";
const NAGLOWEK: &str = "fotokiosk-odlozone 5";
/// Rozszerzenie zlecenia, które czeka na powrót klienta.
const ODLOZONE: &str = "txt";
/// Rozszerzenie zamówienia, nad którym klient teraz pracuje.
const TERAZ: &str = "teraz";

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

/// Zamówienie w jednej chwili. Robi się je szybko, bo lista zdjęć jest wspólna, a całą resztę
/// pracy wykonują wątki, które je dostaną.
pub struct Zamowienie {
    pub nosnik: Nosnik,
    pub formaty: Vec<Kanal>,
    pub wybor: Wybor,
    pub zdjecia: Arc<Vec<Plik>>,
    /// Pozycje wracającego zlecenia, których zdjęć lista jeszcze nie podała.
    pub czekaja: Vec<Zapisana>,
}

impl Zamowienie {
    pub fn do_zapisu(&self) -> Odlozone {
        let zapisana = |(id, kanal, p): (ZdjecieId, Kanal, &Pozycja)| {
            let plik = znak_pliku(&self.nosnik, &self.zdjecia[wybor::plik(id)]);
            Zapisana { plik, kopia: numer_kopii(id), kanal, pozycja: *p }
        };
        let pozycje = self.wybor.pozycje().map(zapisana).chain(self.czekaja.iter().cloned()).collect();
        Odlozone { formaty: self.formaty.clone(), pozycje }
    }
}

/// Po czym poznać to samo zdjęcie po ponownym włożeniu nośnika: ścieżka względem niego i rozmiar.
pub fn znak_pliku(nosnik: &Nosnik, plik: &Plik) -> (String, u64) {
    let sciezka = plik.sciezka.strip_prefix(&nosnik.sciezka).unwrap_or(&plik.sciezka);
    (sciezka.to_string_lossy().into_owned(), plik.rozmiar)
}

/// Nazwa, pod którą program pamięta ten nośnik.
pub fn klucz(nosnik: &Nosnik) -> String {
    match (nosnik.rodzaj, nosnik.numer_seryjny) {
        (Rodzaj::Folder, _) => {
            let mut h = DefaultHasher::new();
            nosnik.sciezka.hash(&mut h);
            format!("folder-{:016x}", h.finish())
        }
        // Nośnik bez numeru seryjnego poznajemy chociaż po pojemności.
        (_, 0) => format!("bez-numeru-{}", nosnik.pojemnosc),
        (_, numer) => format!("{numer:08x}"),
    }
}

/// Czy na klienta z tym nośnikiem czeka zamówienie.
pub fn czeka(folder: &Path, klucz: &str) -> bool {
    [ODLOZONE, TERAZ].iter().any(|r| folder.join(format!("{klucz}.{r}")).exists())
}

pub fn zapisz(folder: &Path, nosnik: &Nosnik, zlecenie: &Odlozone) -> io::Result<()> {
    zapisz_jako(folder, &format!("{}.{ODLOZONE}", klucz(nosnik)), zlecenie)
}

fn zapisz_jako(folder: &Path, nazwa: &str, zlecenie: &Odlozone) -> io::Result<()> {
    let mut tekst = format!("{NAGLOWEK}\n");
    let formaty: Vec<_> = zlecenie.formaty.iter().map(Kanal::to_string).collect();
    tekst += &format!("{}\n", formaty.join(" "));
    for Zapisana { plik: (sciezka, rozmiar), kopia, kanal, pozycja } in &zlecenie.pozycje {
        let ramka = |k: Option<Kadr>| k.map_or("-".into(), |k| format!("{} {} {} {}", k.x, k.y, k.szer, k.wys));
        let (kadr, swobodny) = (ramka(pozycja.kadr), ramka(pozycja.swobodny));
        let Obrobka { kat, poziomo, pionowo } = pozycja.obrobka;
        let znak = |jest, znak| if jest { znak } else { "-" };
        let (pelny, uklad) = (znak(pozycja.pelny, PELNY), znak(pozycja.w_poprzek, W_POPRZEK));
        // Tabulator nie może wystąpić w nazwie pliku, więc rozdziela pola bez wątpliwości.
        tekst += &format!("{sciezka}\t{rozmiar}\t{kopia}\t{kanal}\t{}\t{pelny}\t{uklad}\t{kadr}", pozycja.sztuki);
        tekst += &format!("\t{swobodny}\t{kat}\t{}\t{}\n", znak(poziomo, POZIOMO), znak(pionowo, PIONOWO));
    }
    fs::create_dir_all(folder)?;
    // Zamiana gotowego pliku: przerwany zapis nie zniszczy poprzedniego zlecenia.
    let roboczy = folder.join(format!("{nazwa}.tmp"));
    zapisz_na_dysk(&roboczy, tekst.as_bytes())?;
    fs::rename(roboczy, folder.join(nazwa))
}

/// Plik na pewno jest na dysku, a nie tylko w pamięci Windows, więc przeżyje brak prądu.
pub fn zapisz_na_dysk(plik: &Path, dane: &[u8]) -> io::Result<()> {
    let mut plik = File::create(plik)?;
    plik.write_all(dane)?;
    plik.sync_all()
}

/// Raz, przy starcie programu: zamówienie, którego nikt nie skończył, staje się odłożonym.
pub fn po_awarii(folder: &Path) {
    let Ok(pliki) = fs::read_dir(folder) else { return };
    for teraz in pliki.flatten().map(|p| p.path()).filter(|p| p.extension().is_some_and(|r| r == TERAZ)) {
        let poprawne = fs::read_to_string(&teraz).is_ok_and(|t| odczytaj(&t).is_some());
        if !(poprawne && fs::rename(&teraz, teraz.with_extension(ODLOZONE)).is_ok()) {
            _ = fs::remove_file(teraz);
        }
    }
}

/// Odłożone zlecenie z tego nośnika i czas, który minął.
pub fn wczytaj(folder: &Path, nosnik: &Nosnik) -> Option<(Odlozone, Duration)> {
    let odlozone = folder.join(format!("{}.{ODLOZONE}", klucz(nosnik)));
    let minelo = wiek(&odlozone)?;
    if minelo >= WAZNE {
        return None;
    }
    Some((odczytaj(&fs::read_to_string(odlozone).ok()?)?, minelo))
}

pub fn usun(folder: &Path, nosnik: &Nosnik) {
    skasuj(&folder.join(format!("{}.{ODLOZONE}", klucz(nosnik))));
}

/// Sam wpis w folderze Windows kasuje na dysku dopiero po kilku sekundach. Gdyby w tym czasie
/// zabrakło prądu, wysłane zlecenie wróciłoby i klient zamówiłby to samo drugi raz. Dlatego plik
/// najpierw robi się pusty.
fn skasuj(plik: &Path) {
    if let Ok(otwarty) = File::options().write(true).open(plik) {
        _ = otwarty.set_len(0).and_then(|()| otwarty.sync_all());
    }
    _ = fs::remove_file(plik);
}

enum Polecenie {
    Zapisz(Arc<Zamowienie>),
    Usun(Nosnik),
}

/// Zapisuje w tle zamówienie, nad którym klient pracuje. Ekran na dysk nie czeka.
#[derive(Clone)]
pub struct Zapis(Arc<(Mutex<VecDeque<Polecenie>>, Condvar)>);

impl Zapis {
    pub fn nowy(folder: PathBuf, kopie: Kopie) -> Self {
        let zapis = Self(Arc::default());
        let polecenia = zapis.0.clone();
        let praca = move || {
            loop {
                let polecenie = {
                    let kolejka = polecenia.0.lock().unwrap_or_else(PoisonError::into_inner);
                    let pusta = |k: &mut VecDeque<Polecenie>| k.is_empty();
                    let mut kolejka = polecenia.1.wait_while(kolejka, pusta).unwrap_or_else(PoisonError::into_inner);
                    kolejka.pop_front()
                };
                wykonaj(&folder, polecenie, &kopie);
            }
        };
        thread::Builder::new().spawn(praca).expect("wątek zapisu zamówienia");
        zapis
    }

    /// Gdy dysk nie nadąża, liczy się tylko najnowsze.
    pub fn zapisz(&self, zamowienie: Arc<Zamowienie>) {
        self.zlec(Polecenie::Zapisz(zamowienie));
    }

    /// Klient skończył albo odłożył to zlecenie.
    pub fn usun(&self, nosnik: Nosnik) {
        self.zlec(Polecenie::Usun(nosnik));
    }

    fn zlec(&self, nowe: Polecenie) {
        let mut kolejka = self.0.0.lock().unwrap_or_else(PoisonError::into_inner);
        kolejka.retain(|p| !matches!(p, Polecenie::Zapisz(_)));
        kolejka.push_back(nowe);
        self.0.1.notify_one();
    }
}

fn wykonaj(folder: &Path, polecenie: Option<Polecenie>, kopie: &Kopie) {
    let plik = |nosnik| format!("{}.{TERAZ}", klucz(nosnik));
    match polecenie {
        Some(Polecenie::Zapisz(z)) => {
            let zlecenie = z.do_zapisu();
            if zlecenie.pozycje.is_empty() {
                skasuj(&folder.join(plik(&z.nosnik)));
            } else if let Err(e) = zapisz_jako(folder, &plik(&z.nosnik), &zlecenie) {
                // Klient pracuje dalej, tylko brak prądu byłby teraz groźny.
                eprintln!("Nie zapisano zamówienia: {e}");
            }
        }
        Some(Polecenie::Usun(nosnik)) => {
            skasuj(&folder.join(plik(&nosnik)));
            // Dopiero teraz wiadomo, czy kopie zdjęć są jeszcze komuś potrzebne.
            kopie.posprzataj();
        }
        None => {}
    }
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
        let [sciezka, rozmiar, kopia, kanal, sztuki, pelny, uklad, kadr, swobodny, kat, poziomo, pionowo] = pola[..] else {
            return None;
        };
        let jest = |pole, znak| if pole == znak { Some(true) } else { (pole == "-").then_some(false) };
        let obrobka = Obrobka { kat: kat.parse().ok()?, poziomo: jest(poziomo, POZIOMO)?, pionowo: jest(pionowo, PIONOWO)? };
        if !obrobka.poprawna() {
            return None;
        }
        let ramka = |pole: &str| match pole {
            "-" => Some(None),
            liczby => {
                let l: Vec<f32> = liczby.split(' ').map(|l| l.parse().ok()).collect::<Option<_>>()?;
                let [x, y, szer, wys] = l[..] else { return None };
                // Na obróconym zdjęciu ramka może wyjść poza 0..1.
                let dobra = |k: &Kadr| if obrobka.kat == 0.0 { k.poprawny() } else { k.sensowny() };
                Some(Kadr { x, y, szer, wys }).filter(dobra).map(Some)
            }
        };
        let (kadr, swobodny) = (ramka(kadr)?, ramka(swobodny)?);
        let sztuki = sztuki.parse().ok().filter(|&s| s > 0)?;
        let (pelny, w_poprzek) = (jest(pelny, PELNY)?, jest(uklad, W_POPRZEK)?);
        if w_poprzek && kadr.is_none() {
            return None;
        }
        Some(Zapisana {
            plik: (sciezka.into(), rozmiar.parse().ok()?),
            kopia: kopia.parse().ok().filter(|&k| k <= NAJWIECEJ_KOPII)?,
            kanal: kanal.parse().ok()?,
            pozycja: Pozycja { sztuki, kadr, pelny, w_poprzek, poprzedni: None, swobodny, obrobka },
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
            pozycja: Pozycja { sztuki, kadr, pelny, w_poprzek, ..Pozycja::default() },
        };
        let mut obrocone = poz("b.jpg", 0, 206, 1, None, true, false);
        obrocone.pozycja.swobodny = Some(Kadr { x: -0.05, y: 0.25, szer: 1.1, wys: 0.5 });
        obrocone.pozycja.obrobka = Obrobka { kat: -12.3, poziomo: false, pionowo: true };
        Odlozone {
            formaty: vec![204, 206],
            pozycje: vec![
                poz("DCIM\\100 ŻÓŁĆ\\Zdjęcie 1.jpg", 0, 204, 3, kadr, false, true),
                poz("DCIM\\100 ŻÓŁĆ\\Zdjęcie 1.jpg", 2, 206, 1, kadr, true, false),
                poz("a.png", 0, 204, 999, None, false, false),
                obrocone,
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

        let plik = folder.join(klucz(&karta(7)) + ".txt");
        let postarz = |godzin: u64| {
            let kiedy = SystemTime::now() - Duration::from_secs(godzin * 3600);
            fs::File::options().write(true).open(&plik).unwrap().set_modified(kiedy).unwrap();
        };
        postarz(23);
        posprzataj(&folder);
        assert_eq!(wczytaj(&folder, &karta(7)).unwrap().1.as_secs() / 3600, 23);
        postarz(24);
        assert!(wczytaj(&folder, &karta(7)).is_none());
        posprzataj(&folder);
        assert!(!plik.exists());

        zapisz(&folder, &karta(7), &zlecenie()).unwrap();
        usun(&folder, &karta(7));
        assert!(wczytaj(&folder, &karta(7)).is_none());
        fs::remove_dir_all(folder).unwrap();
    }

    fn zamowienie(sztuki: u32) -> Arc<Zamowienie> {
        let plik = |nazwa: &str| Plik { sciezka: nazwa.into(), rozmiar: 5, zmieniony: SystemTime::UNIX_EPOCH };
        let mut wybor = Wybor::default();
        wybor.ustaw_sztuki(wybor::kopia(1, 2), 204, sztuki);
        let czekaja = zlecenie().pozycje[..1].to_vec();
        let zdjecia = Arc::new(vec![plik("E:\\a.jpg"), plik("E:\\DCIM\\b.jpg")]);
        Arc::new(Zamowienie { nosnik: karta(7), formaty: vec![204], wybor, zdjecia, czekaja })
    }

    #[test]
    fn po_awarii_wraca_ostatnia_zmiana() {
        let folder = std::env::temp_dir().join(format!("fotokiosk-awaria-{}", std::process::id()));
        _ = fs::remove_dir_all(&folder);
        let kopie = crate::kopie::testowe(&folder);
        let sztuki = || wczytaj(&folder, &karta(7)).map(|(z, _)| z.pozycje[0].pozycja.sztuki);
        let zrob = |polecenie| wykonaj(&folder, Some(polecenie), &kopie);

        // Zlecenie odłożone wcześniej czeka, dopóki klient pracuje nad nowym.
        zapisz(&folder, &karta(7), &zlecenie()).unwrap();
        zrob(Polecenie::Zapisz(zamowienie(1)));
        zrob(Polecenie::Zapisz(zamowienie(8)));
        assert_eq!(sztuki(), Some(3));
        po_awarii(&folder);
        let (wrocilo, _) = wczytaj(&folder, &karta(7)).unwrap();
        // Są też zdjęcia, do których lista nie doszła przed awarią.
        let [b, czeka] = &wrocilo.pozycje[..] else { panic!("{wrocilo:?}") };
        assert_eq!((b.plik.0.as_str(), b.kopia, b.pozycja.sztuki), ("DCIM\\b.jpg", 2, 8));
        assert_eq!(*czeka, zlecenie().pozycje[0]);

        // Skończone i wysłane nie wraca, a odłożone zostaje.
        zrob(Polecenie::Zapisz(zamowienie(2)));
        zrob(Polecenie::Usun(karta(7)));
        po_awarii(&folder);
        assert_eq!(sztuki(), Some(8));
        // Klient odznaczył wszystko.
        zrob(Polecenie::Zapisz(zamowienie(2)));
        let puste = Zamowienie { czekaja: vec![], wybor: Wybor::default(), ..Arc::into_inner(zamowienie(0)).unwrap() };
        zrob(Polecenie::Zapisz(Arc::new(puste)));
        po_awarii(&folder);
        assert_eq!(sztuki(), Some(8));
        // Przerwany zapis nie psuje tego, co już jest.
        fs::write(folder.join(klucz(&karta(7)) + ".teraz"), "fotokiosk").unwrap();
        po_awarii(&folder);
        assert_eq!(sztuki(), Some(8));
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn zapisuje_w_tle_i_pomija_nieaktualne() {
        let folder = std::env::temp_dir().join(format!("fotokiosk-zapis-{}", std::process::id()));
        _ = fs::remove_dir_all(&folder);
        let zapis = Zapis::nowy(folder.clone(), crate::kopie::testowe(&folder));
        (1..=50).for_each(|sztuki| zapis.zapisz(zamowienie(sztuki)));
        let plik = folder.join(klucz(&karta(7)) + ".teraz");
        let od = std::time::Instant::now();
        while !fs::read_to_string(&plik).is_ok_and(|t| t.contains("\t50\t")) {
            assert!(od.elapsed() < Duration::from_secs(10));
            thread::sleep(Duration::from_millis(5));
        }
        zapis.zapisz(zamowienie(3));
        zapis.usun(karta(7));
        while plik.exists() {
            assert!(od.elapsed() < Duration::from_secs(10));
            thread::sleep(Duration::from_millis(5));
        }
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn uszkodzony_plik_jest_odrzucany_w_calosci() {
        let dobry = format!("{NAGLOWEK}\n204\na.jpg\t5\t1\t204\t3\tpelny\tw-poprzek\t0 0 1 0.5\t0.2 0 0.3 1\t0\tpoziomo\t-\n");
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
            ("0.2 0 0.3 1", "0.2 0 0.9 1"),
            ("\t0\tpoziomo", "\t46\tpoziomo"),
            ("\t0\tpoziomo", "\tNaN\tpoziomo"),
            ("poziomo", "moze"),
        ] {
            assert!(odczytaj(&dobry.replacen(stare, nowe, 1)).is_none(), "{nowe}");
        }
    }
}
