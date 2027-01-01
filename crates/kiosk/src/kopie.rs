//! Kopie wybranych zdjęć na dysku kiosku. Dzięki nim klient może wyjąć nośnik przed wysłaniem,
//! a po braku prądu nie trzeba czytać wszystkiego od nowa.
//!
//! Kopiowanie ustępuje wszystkiemu, na co klient patrzy. Zdjęcie, które program i tak przeczytał
//! do podglądu, bierze z pamięci, a resztę czyta z nośnika po jednym i po kawałku, tylko wtedy,
//! gdy ekran na nic nie czeka. Ten sposób wygrał w pomiarach opisanych w `STAN.md`.

use crate::{
    odlozone::{self, Zamowienie, znak_pliku},
    podglady::Przepustka,
};
use nosniki::{BladOdczytu, Kawalkami, Nosnik, Plik, plik_i_strona};
use rdzen::wybor;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant},
};
use windows::{Win32::Storage::FileSystem::GetDiskFreeSpaceExW, core::HSTRING};

/// Tyle na dysku zostaje na zlecenia i Windows. Bez kopii program działa dalej, tylko nośnika nie
/// można wyjąć wcześniej.
const WOLNE_MIEJSCE: u64 = 5 << 30;
/// Co ile sprawdzamy, czy ekran przestał czytać nośnik.
const CO_ILE: Duration = Duration::from_millis(50);
/// Po takim czasie próbujemy jeszcze raz, gdy nośnik albo dysk odmówił.
const PO_BLEDZIE: Duration = if cfg!(test) { Duration::from_millis(300) } else { Duration::from_secs(5) };

/// Zdjęcie bez kopii.
#[derive(Clone)]
struct Brak {
    rozmiar: u64,
    /// Skrót ścieżki, rozmiaru i daty. Pod nim kopia leży na dysku.
    skrot: u64,
}

#[derive(Default)]
struct Stan {
    sesja: u32,
    nosnik: Option<Nosnik>,
    /// Najnowsze, jeszcze nieprzejrzane.
    zamowienie: Option<Arc<Zamowienie>>,
    brakuje: HashMap<PathBuf, Brak>,
    /// Ich kolejność. Mogą tu być także zdjęcia, które mają już kopię.
    kolejnosc: VecDeque<PathBuf>,
    /// Trwa wysyłanie. Samo czyta te zdjęcia, których jeszcze nie ma.
    wstrzymane: bool,
    /// Pod tą samą literą może teraz być nośnik kogoś innego.
    odlaczony: bool,
    /// Rośnie z każdym odłączeniem i podłączeniem. Plik otwarty wcześniej jest już martwy.
    podlaczenie: u32,
    /// Nośnik odmówił. Do tej chwili go nie pytamy.
    odmowa: Option<Instant>,
    posprzataj: bool,
}

enum Praca {
    Posprzataj,
    Przejrzyj(u32, Arc<Zamowienie>),
    Kopiuj,
}

/// Plik w trakcie czytania oraz sesja i podłączenie, w których go otwarto.
type Czytane = Option<((u32, u32), Kawalkami)>;

struct Wspolne {
    stan: Mutex<Stan>,
    nowe: Condvar,
    /// W środku po jednym folderze na nośnik.
    folder: PathBuf,
    folder_odlozonych: PathBuf,
}

#[derive(Clone)]
pub struct Kopie(Arc<Wspolne>);

impl Kopie {
    /// `skopiowano`: wywoływane z wątku kopiowania po każdym zdjęciu.
    pub fn nowe(
        folder: PathBuf,
        folder_odlozonych: PathBuf,
        przepustka: Przepustka,
        skopiowano: impl Fn() + Send + 'static,
    ) -> Self {
        let wspolne = Arc::new(Wspolne { stan: Mutex::default(), nowe: Condvar::new(), folder, folder_odlozonych });
        let w = wspolne.clone();
        thread::Builder::new().spawn(move || pracuj(&w, &przepustka, &skopiowano)).expect("wątek kopiowania");
        Self(wspolne)
    }

    fn zmien(&self, zmiana: impl FnOnce(&mut Stan)) {
        zmiana(&mut self.0.zablokuj());
        self.0.nowe.notify_one();
    }

    /// Zaczyna się albo kończy zlecenie. Kopie po poprzednim znikają ze spisu od razu, a z dysku
    /// przy najbliższym sprzątaniu.
    pub fn ustaw_nosnik(&self, nosnik: Option<Nosnik>) {
        self.zmien(|s| {
            *s = Stan { sesja: s.sesja + 1, nosnik, posprzataj: s.posprzataj, ..Stan::default() };
            nosniki::zapomnij_kopie();
        });
    }

    pub fn zamowienie(&self, nowe: Arc<Zamowienie>) {
        #[cfg(feature = "proby")]
        if crate::pomiar_kopii::bez_kopii() {
            return;
        }
        self.zmien(|s| s.zamowienie = Some(nowe));
    }

    pub fn wstrzymaj(&self, tak: bool) {
        self.zmien(|s| s.wstrzymane = tak);
    }

    /// Nośnik zniknął albo wrócił.
    pub fn odlaczony(&self, tak: bool) {
        self.zmien(|s| (s.odlaczony, s.podlaczenie, s.odmowa) = (tak, s.podlaczenie + 1, None));
    }

    /// Kasuje kopie, na które nie czeka już żadne zlecenie.
    pub fn posprzataj(&self) {
        self.zmien(|s| s.posprzataj = true);
    }
}

impl Wspolne {
    fn zablokuj(&self) -> MutexGuard<'_, Stan> {
        self.stan.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn czekaj_na_prace(&self) -> Praca {
        let mut stan = self.zablokuj();
        loop {
            if std::mem::take(&mut stan.posprzataj) {
                return Praca::Posprzataj;
            }
            if let Some(z) = stan.zamowienie.take() {
                return Praca::Przejrzyj(stan.sesja, z);
            }
            if !stan.wstrzymane && !stan.brakuje.is_empty() {
                return Praca::Kopiuj;
            }
            stan = self.nowe.wait(stan).unwrap_or_else(PoisonError::into_inner);
        }
    }

    fn folder_nosnika(&self, nosnik: &Nosnik) -> PathBuf {
        self.folder.join(odlozone::klucz(nosnik))
    }

    fn posprzataj(&self) {
        let Ok(foldery) = fs::read_dir(&self.folder) else { return };
        for f in foldery.flatten() {
            let klucz = f.file_name().to_string_lossy().into_owned();
            let teraz = self.zablokuj().nosnik.as_ref().is_some_and(|n| odlozone::klucz(n) == klucz);
            if !teraz && !odlozone::czeka(&self.folder_odlozonych, &klucz) {
                // Plik, który ktoś jeszcze czyta, zniknie następnym razem.
                _ = fs::remove_dir_all(f.path());
            }
        }
    }
}

/// Co wątek kopiowania wie o obecnym zleceniu.
#[derive(Default)]
struct Zlecenie {
    sesja: u32,
    folder: PathBuf,
    korzen: PathBuf,
    /// Gotowe kopie: skrót, plik i jego rozmiar.
    na_dysku: HashMap<u64, (PathBuf, u64)>,
    /// Zdjęcia, które są już w spisie kopii.
    w_spisie: HashSet<PathBuf>,
    /// Tych plików nie da się przeczytać. Powie o tym dopiero wysyłanie.
    zle: HashSet<PathBuf>,
    /// Dysk kiosku odmówił zapisu. Do tej chwili nie ma po co czytać następnych zdjęć.
    dysk_odmowil: Option<Instant>,
}

impl Zlecenie {
    fn dysk_przyjmuje(&mut self) -> bool {
        if self.dysk_odmowil.is_some_and(|do_kiedy| do_kiedy > Instant::now()) {
            return false;
        }
        let jest = jest_miejsce(&self.folder);
        self.dysk_odmowil = (!jest).then(|| Instant::now() + PO_BLEDZIE);
        jest
    }
}

fn pracuj(w: &Wspolne, przepustka: &Przepustka, skopiowano: &dyn Fn()) {
    let mut zlecenie = Zlecenie::default();
    let mut czytane: Czytane = None;
    loop {
        match w.czekaj_na_prace() {
            Praca::Posprzataj => {
                // Po skończonym zleceniu program nie może trzymać otwartego pliku klienta.
                czytane = czytane.filter(|((sesja, _), _)| *sesja == w.zablokuj().sesja);
                w.posprzataj();
            }
            Praca::Przejrzyj(sesja, zamowienie) => {
                if zlecenie.sesja != sesja {
                    let folder = w.folder_nosnika(&zamowienie.nosnik);
                    zlecenie = Zlecenie { sesja, na_dysku: gotowe(&folder), folder, ..Zlecenie::default() };
                }
                przejrzyj(w, &mut zlecenie, &zamowienie);
                skopiowano();
            }
            Praca::Kopiuj if !zlecenie.dysk_przyjmuje() => drop(w.nowe.wait_timeout(w.zablokuj(), CO_ILE)),
            Praca::Kopiuj => {
                let brak = |plik: &Path| w.zablokuj().brakuje.get(plik).cloned();
                // Skoro całe zdjęcie jest w pamięci, nośnik może się nawet w tej chwili odłączyć.
                let (plik, dane) = match przepustka.z_pamieci(|plik, ile| brak(plik).is_some_and(|b| b.rozmiar == ile)) {
                    Some((plik, dane)) => (plik, Ok(dane)),
                    None => match kawalek(w, przepustka, &mut czytane) {
                        Some((plik, dane)) => (plik, dane.map(Arc::new)),
                        None => continue,
                    },
                };
                let Some(brak) = brak(&plik) else { continue };
                match dane {
                    Ok(dane) => zapisz(w, &mut zlecenie, &plik, &brak, &dane),
                    Err(BladOdczytu::Plik) => {
                        zlecenie.zle.insert(plik.clone());
                        w.zablokuj().brakuje.remove(&plik);
                    }
                    Err(BladOdczytu::Nosnik) => w.zablokuj().odmowa = Some(Instant::now() + PO_BLEDZIE),
                }
                skopiowano();
            }
        }
    }
}

/// Czyta z nośnika następny kawałek. Oddaje zdjęcie, gdy to był ostatni.
fn kawalek(
    w: &Wspolne,
    przepustka: &Przepustka,
    czytane: &mut Czytane,
) -> Option<(PathBuf, Result<Vec<u8>, BladOdczytu>)> {
    {
        let mut stan = w.zablokuj();
        if stan.odlaczony || stan.odmowa.is_some_and(|do_kiedy| do_kiedy > Instant::now()) {
            drop(w.nowe.wait_timeout(stan, CO_ILE));
            return None;
        }
        // Klient mógł tymczasem zrezygnować z tego zdjęcia albo skończyć zlecenie.
        let teraz = (stan.sesja, stan.podlaczenie);
        if !czytane.as_ref().is_some_and(|(kiedy, k)| *kiedy == teraz && stan.brakuje.contains_key(k.plik())) {
            let nastepny = loop {
                match stan.kolejnosc.pop_front() {
                    Some(plik) if stan.brakuje.contains_key(&plik) => break plik,
                    Some(_) => {}
                    None => break stan.brakuje.keys().next()?.clone(),
                }
            };
            *czytane = Some((teraz, Kawalkami::nowy(&nastepny, stan.brakuje.get(&nastepny)?.rozmiar)));
        }
    }
    let wynik = {
        let czytany = &mut czytane.as_mut()?.1;
        let _kolej = przepustka.wolny_nosnik(CO_ILE, czytany.telefon())?;
        czytany.dalej()
    };
    // Bez przerwy ten wątek zabierałby nośnik mierzeniu reszty zdjęć.
    thread::sleep(Duration::from_millis(1));
    let wynik = wynik?;
    Some((czytane.take()?.1.plik().into(), wynik))
}

/// Ustala, których zamówionych zdjęć jeszcze brakuje.
fn przejrzyj(w: &Wspolne, zlecenie: &mut Zlecenie, z: &Zamowienie) {
    let inna_litera = zlecenie.korzen != z.nosnik.sciezka;
    if inna_litera {
        zlecenie.korzen = z.nosnik.sciezka.clone();
        zlecenie.w_spisie.clear();
        zlecenie.zle.clear();
    }
    let (mut brakuje, mut kolejnosc, mut odzyskane) = (HashMap::new(), VecDeque::new(), Vec::new());
    for (id, ..) in z.wybor.pozycje().filter(|(_, kanal, _)| z.formaty.contains(kanal)) {
        let opis = &z.zdjecia[wybor::plik(id)];
        let (plik, _) = plik_i_strona(&opis.sciezka);
        if zlecenie.w_spisie.contains(plik) || zlecenie.zle.contains(plik) || brakuje.contains_key(plik) {
            continue;
        }
        let skrot = skrot(&z.nosnik, &Plik { sciezka: plik.into(), ..opis.clone() });
        if let Some((kopia, rozmiar)) = zlecenie.na_dysku.get(&skrot) {
            zlecenie.w_spisie.insert(plik.into());
            odzyskane.push((plik.to_path_buf(), kopia.clone(), *rozmiar));
        } else {
            kolejnosc.push_back(plik.to_path_buf());
            brakuje.insert(plik.to_path_buf(), Brak { rozmiar: opis.rozmiar, skrot });
        }
    }
    let mut stan = w.zablokuj();
    if stan.sesja == zlecenie.sesja {
        if inna_litera {
            nosniki::zapomnij_kopie();
        }
        odzyskane.into_iter().for_each(|(plik, kopia, rozmiar)| nosniki::zapamietaj_kopie(&plik, kopia, rozmiar));
        (stan.brakuje, stan.kolejnosc) = (brakuje, kolejnosc);
    }
}

fn zapisz(w: &Wspolne, zlecenie: &mut Zlecenie, plik: &Path, brak: &Brak, dane: &[u8]) {
    let kopia = zlecenie.folder.join(format!("{:016x}-{}", brak.skrot, dane.len()));
    let robocza = kopia.with_extension("tmp");
    // Po braku prądu pełna nazwa oznacza pełną kopię.
    let zapisana = odlozone::zapisz_na_dysk(&robocza, dane).is_ok() && fs::rename(&robocza, &kopia).is_ok();
    #[cfg(feature = "proby")]
    nosniki::hamulec::zapis(dane.len() as u64);
    // Blokada dopiero teraz: ekran nie może czekać na dysk.
    let mut stan = w.zablokuj();
    if stan.sesja != zlecenie.sesja {
        // Klient właśnie skończył. Kopię zabierze sprzątanie.
    } else if zapisana {
        nosniki::zapamietaj_kopie(plik, kopia.clone(), dane.len() as u64);
        stan.brakuje.remove(plik);
        zlecenie.na_dysku.insert(brak.skrot, (kopia, dane.len() as u64));
        zlecenie.w_spisie.insert(plik.into());
    } else {
        zlecenie.dysk_odmowil = Some(Instant::now() + PO_BLEDZIE);
    }
}

fn jest_miejsce(folder: &Path) -> bool {
    let mut wolne = 0;
    _ = fs::create_dir_all(folder);
    // SAFETY: Windows tylko zapisuje liczbę do `wolne`.
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(folder), Some(&mut wolne), None, None) }.is_ok() && wolne > WOLNE_MIEJSCE
}

fn skrot(nosnik: &Nosnik, plik: &Plik) -> u64 {
    let mut h = DefaultHasher::new();
    (znak_pliku(nosnik, plik), plik.zmieniony).hash(&mut h);
    h.finish()
}

/// Kopie, które zostały po odłożonym zleceniu albo po braku prądu.
fn gotowe(folder: &Path) -> HashMap<u64, (PathBuf, u64)> {
    let mut kopie = HashMap::new();
    for plik in fs::read_dir(folder).into_iter().flatten().flatten() {
        let (sciezka, nazwa) = (plik.path(), plik.file_name());
        let opis = nazwa.to_str().and_then(|n| n.split_once('-'));
        let opis = opis.and_then(|(skrot, ile)| Some((u64::from_str_radix(skrot, 16).ok()?, ile.parse().ok()?)));
        match opis.filter(|&(_, ile)| plik.metadata().is_ok_and(|m| m.len() == ile)) {
            Some((skrot, ile)) => _ = kopie.insert(skrot, (sciezka, ile)),
            None => _ = fs::remove_file(sciezka),
        }
    }
    kopie
}

/// Kopie, które nigdy nie znajdą nośnika. Dla testów zapisu zamówienia.
#[cfg(test)]
pub fn testowe(folder: &Path) -> Kopie {
    let przepustka = crate::podglady::Podglady::nowe().0.przepustka();
    Kopie::nowe(folder.join("kopie"), folder.into(), przepustka, || {})
}

#[cfg(test)]
mod testy {
    use super::*;
    use crate::{odlozone::Odlozone, podglady::Podglady};
    use rdzen::wybor::Wybor;
    use std::{
        sync::atomic::{AtomicU32, Ordering},
        time::SystemTime,
    };

    /// Nośnik z plikami i kiosk, który je kopiuje.
    struct Proba {
        folder: PathBuf,
        nosnik: Nosnik,
        zdjecia: Arc<Vec<Plik>>,
        kopie: Kopie,
    }

    impl Proba {
        fn zamow(&self, ktore: &[u32]) {
            let mut wybor = Wybor::default();
            ktore.iter().for_each(|&id| wybor.ustaw_sztuki(id, 204, 1));
            // Papier, z którego klient zrezygnował, nie jest powodem do kopiowania.
            wybor.ustaw_sztuki(4, 999, 1);
            let (nosnik, zdjecia) = (self.nosnik.clone(), self.zdjecia.clone());
            self.kopie.zamowienie(Arc::new(Zamowienie { nosnik, formaty: vec![204], wybor, zdjecia, czekaja: vec![] }));
        }

        fn z_kopia(&self) -> Vec<usize> {
            (0..self.zdjecia.len()).filter(|&i| nosniki::ma_kopie(&self.zdjecia[i].sciezka)).collect()
        }

        fn czekaj(&self, co: &str, warunek: impl Fn() -> bool) {
            let od = Instant::now();
            while !warunek() {
                assert!(od.elapsed() < Duration::from_secs(20), "{co}, z kopią: {:?}", self.z_kopia());
                thread::sleep(Duration::from_millis(5));
            }
        }
    }

    /// Cała droga w jednym teście, bo spis kopii jest wspólny dla programu.
    #[test]
    fn kopiuje_wybrane_przezywa_wyjecie_nosnika_i_sprzata() {
        let folder = std::env::temp_dir().join(format!("fotokiosk-kopie-{}", std::process::id()));
        _ = fs::remove_dir_all(&folder);
        let (karta, odlozone) = (folder.join("karta"), folder.join("odlozone"));
        fs::create_dir_all(&karta).unwrap();
        let zdjecia = (0..5).map(|i| {
            let (sciezka, dane) = (karta.join(format!("{i}.jpg")), vec![i as u8; 300_000 + i]);
            fs::write(&sciezka, &dane).unwrap();
            Plik { sciezka, rozmiar: dane.len() as u64, zmieniony: SystemTime::UNIX_EPOCH }
        });
        let zdjecia = Arc::new(zdjecia.collect());
        let nosnik = Nosnik { rodzaj: nosniki::Rodzaj::Wymienny, numer_seryjny: 5, ..Nosnik::folder(karta.clone()) };
        let (przepustka, ile_razy) = (Podglady::nowe().0.przepustka(), Arc::new(AtomicU32::new(0)));
        let nowe = || {
            let licznik = ile_razy.clone();
            let skopiowano = move || _ = licznik.fetch_add(1, Ordering::Relaxed);
            Kopie::nowe(folder.join("kopie"), odlozone.clone(), przepustka.clone(), skopiowano)
        };
        let mut p = Proba { folder: folder.clone(), nosnik: nosnik.clone(), zdjecia, kopie: nowe() };
        let na_dysku = || fs::read_dir(folder.join("kopie").join("00000005")).map_or(0, |f| f.count());

        p.kopie.ustaw_nosnik(Some(nosnik.clone()));
        p.zamow(&[0, 2]);
        p.czekaj("dwa pierwsze", || p.z_kopia() == [0, 2]);

        // Klient wyjął nośnik. To, co jest skopiowane, nadal da się wydrukować.
        fs::rename(&karta, p.folder.join("wyjęta")).unwrap();
        p.kopie.odlaczony(true);
        p.zamow(&[0, 1, 2]);
        thread::sleep(Duration::from_millis(100));
        assert_eq!(p.z_kopia(), [0, 2]);
        assert_eq!(nosniki::wczytaj_do_druku(&p.zdjecia[2].sciezka, 300_002).unwrap(), vec![2; 300_002]);
        // Ten sam nośnik wrócił pod inną literą.
        let inna = p.folder.join("karta pod inną literą");
        fs::rename(p.folder.join("wyjęta"), &inna).unwrap();
        p.nosnik.sciezka = inna.clone();
        let przeniesione = |z: &Plik| Plik { sciezka: inna.join(z.sciezka.file_name().unwrap()), ..z.clone() };
        p.zdjecia = Arc::new(p.zdjecia.iter().map(przeniesione).collect());
        p.kopie.odlaczony(false);
        p.zamow(&[0, 1, 2]);
        p.czekaj("po powrocie nośnika", || p.z_kopia() == [0, 1, 2]);

        // Dysk kiosku odmawia, a zdjęcie jest w pamięci. Program czeka, zamiast próbować bez przerwy.
        let (moj, schowany) = (folder.join("kopie").join("00000005"), folder.join("schowany"));
        fs::rename(&moj, &schowany).unwrap();
        fs::write(&moj, "tu nie da się zapisać").unwrap();
        przepustka.dodaj(&p.zdjecia[4].sciezka, vec![4; 300_004]);
        let proby = ile_razy.load(Ordering::Relaxed);
        p.zamow(&[0, 1, 2, 4]);
        thread::sleep(Duration::from_millis(500));
        assert!(ile_razy.load(Ordering::Relaxed) - proby < 5);
        fs::remove_file(&moj).unwrap();
        fs::rename(&schowany, &moj).unwrap();
        p.czekaj("gdy dysk znów działa", || p.z_kopia() == [0, 1, 2, 4]);

        // Podczas wysyłania nośnik jest wolny.
        p.kopie.wstrzymaj(true);
        p.zamow(&[0, 1, 2, 3, 4]);
        thread::sleep(Duration::from_millis(100));
        assert_eq!(p.z_kopia(), [0, 1, 2, 4]);

        // Zabrakło prądu w trakcie zapisu. Zlecenie czeka, więc kopie też.
        odlozone::zapisz(&odlozone, &nosnik, &Odlozone { formaty: vec![204], pozycje: vec![] }).unwrap();
        fs::write(folder.join("kopie").join("00000005").join("0000000000000001-9"), "ucięta").unwrap();
        p.kopie.ustaw_nosnik(None);
        assert!(p.z_kopia().is_empty());
        p.kopie = nowe();
        p.kopie.posprzataj();
        p.kopie.ustaw_nosnik(Some(p.nosnik.clone()));
        // Bez nośnika: te kopie mogą pochodzić tylko sprzed awarii.
        fs::rename(&inna, p.folder.join("wyjęta")).unwrap();
        p.zamow(&[0, 1, 2, 4]);
        p.czekaj("po awarii", || p.z_kopia() == [0, 1, 2, 4]);
        assert_eq!(na_dysku(), 4);

        // Dopóki klient pracuje, sprzątanie nie rusza jego kopii. Potem znikają.
        odlozone::usun(&odlozone, &nosnik);
        p.kopie.posprzataj();
        thread::sleep(Duration::from_millis(100));
        assert_eq!(na_dysku(), 4);
        p.kopie.ustaw_nosnik(None);
        p.kopie.posprzataj();
        p.czekaj("sprzątanie", || na_dysku() == 0);
        fs::remove_dir_all(folder).unwrap();
    }
}
