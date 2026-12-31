//! Telefon albo aparat podłączony kablem, widziany jak każdy inny nośnik.
//!
//! Zdjęcia z telefonu mają ścieżki `telefon:\<klucz>\<pamięć>\DCIM\…`, których nie ma na żadnym
//! dysku. Reszta programu używa ich jak zwykłych, a plik otwiera przez [`crate::otworz`].
//!
//! Telefon robi jedną rzecz naraz, a jego sterownik potrafi zamilknąć na minuty. Dlatego każdy
//! ma własny wątek i kolejkę, a kto na niego czeka, po [`CISZA`] dostaje błąd.

use crate::{Nosnik, Plik, Pominiete, Przyjecie, Rodzaj, Stan, przyjecie};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque},
    ffi::OsString,
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, ErrorKind, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, RecvTimeoutError},
    },
    thread,
    time::{Duration, Instant, SystemTime},
};

const POCZATEK: &str = "telefon:";
/// Tyle bez jednego bajtu od telefonu oznacza, że się zawiesił.
const CISZA: Duration = Duration::from_secs(25);
/// W tylu bajtach mieści się zwykle nagłówek zdjęcia razem z miniaturą.
const NAGLOWEK: usize = 128 << 10;
const CZEKANIE_NA_POWROT: Duration = Duration::from_millis(if cfg!(test) { 10 } else { 500 });

pub struct Obiekt {
    pub id: String,
    pub nazwa: String,
    pub folder: bool,
    pub ukryty: bool,
    pub rozmiar: Option<u64>,
    pub zmieniony: Option<SystemTime>,
}

pub struct Opis {
    pub nazwa: String,
    /// Ten sam telefon zawsze ma ten sam. `None`: telefon się nie przedstawił.
    pub numer: Option<u32>,
    pub pojemnosc: u64,
}

/// Co musi umieć urządzenie. W programie to `wpd::Wpd`, w testach udawany telefon.
pub trait Urzadzenie {
    fn opis(&mut self) -> io::Result<Opis>;
    /// Pamięć wbudowana i karta. Zablokowany telefon nie pokazuje żadnej albo same puste.
    fn pamieci(&mut self) -> io::Result<Vec<Obiekt>>;
    fn pusty(&mut self, folder: &str) -> io::Result<bool>;
    fn dzieci(&mut self, folder: &str) -> io::Result<Vec<Obiekt>>;
    /// Mniej bajtów niż `ile` oznacza koniec pliku.
    fn czytaj(&mut self, plik: &str, od: u64, ile: usize) -> io::Result<Vec<u8>>;
    fn wczytaj(&mut self, plik: &str, najwyzej: u64) -> io::Result<Vec<u8>>;
}

/// Kiedy telefon ostatnio dał znak życia.
pub struct Ruch(Mutex<Instant>);

impl Ruch {
    pub fn jest(&self) {
        *zablokuj(&self.0) = Instant::now();
    }

    fn cisza(&self) -> Duration {
        zablokuj(&self.0).elapsed()
    }
}

fn zablokuj<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

type Praca = Box<dyn FnOnce(&mut dyn Urzadzenie) + Send>;

#[derive(Default)]
struct Kolejka {
    /// Zdjęcia, na które ktoś patrzy.
    pilne: VecDeque<Praca>,
    /// Lista zdjęć. Ustępuje miejsca po każdym folderze.
    zwykle: VecDeque<Praca>,
    zajety: bool,
    koniec: bool,
}

struct Wspolne {
    kolejka: Mutex<Kolejka>,
    nowe: Condvar,
    ruch: Arc<Ruch>,
}

impl Wspolne {
    fn zakoncz(&self) {
        let mut k = zablokuj(&self.kolejka);
        k.koniec = true;
        // Kto czeka na te prace, od razu dostaje błąd.
        let porzucone = (std::mem::take(&mut k.pilne), std::mem::take(&mut k.zwykle));
        drop(k);
        drop(porzucone);
        self.nowe.notify_all();
    }
}

#[derive(Clone)]
struct Wpis {
    id: String,
    rozmiar: Option<u64>,
}

#[derive(Default)]
struct Mapa {
    /// Ścieżka -> numer w telefonie. Numery żyją tylko do odłączenia.
    wpisy: HashMap<PathBuf, Wpis>,
    /// Foldery, których całą zawartość już znamy.
    zbadane: HashSet<PathBuf>,
}

/// Jedno połączenie z telefonem. Po odłączeniu albo zawieszeniu powstaje nowe.
struct Telefon {
    korzen: PathBuf,
    wspolne: Arc<Wspolne>,
    mapa: Mutex<Mapa>,
    /// Kilka wątków naraz nie może pytać o ten sam folder.
    badanie: Mutex<()>,
    nosnik: Mutex<Option<Nosnik>>,
    cisza: Duration,
}

impl Drop for Telefon {
    fn drop(&mut self) {
        self.wspolne.zakoncz();
    }
}

fn odlaczony() -> io::Error {
    io::Error::new(ErrorKind::NotConnected, "telefon nie odpowiada")
}

/// Telefon działa i pokazuje zdjęcia. Gdy się zablokuje, pamięci znikają albo są puste.
fn dostepny(u: &mut dyn Urzadzenie) -> io::Result<bool> {
    for pamiec in u.pamieci()? {
        if !u.pusty(&pamiec.id)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Jeden nieczytelny plik nie może wyglądać jak odłączony telefon, i odwrotnie.
fn z_ponowieniem<T>(u: &mut dyn Urzadzenie, praca: impl Fn(&mut dyn Urzadzenie) -> io::Result<T>) -> io::Result<T> {
    match praca(u) {
        Err(e) if e.kind() != ErrorKind::InvalidData => {}
        wynik => return wynik,
    }
    praca(u).map_err(|e| match dostepny(u) {
        Ok(true) => io::Error::new(ErrorKind::InvalidData, e),
        _ => odlaczony(),
    })
}

impl Telefon {
    fn polacz<U: Urzadzenie>(
        korzen: PathBuf,
        cisza: Duration,
        otworz: impl FnOnce(Arc<Ruch>) -> io::Result<U> + Send + 'static,
    ) -> Arc<Self> {
        let ruch = Arc::new(Ruch(Mutex::new(Instant::now())));
        let wspolne = Arc::new(Wspolne { kolejka: Mutex::default(), nowe: Condvar::new(), ruch });
        let w = wspolne.clone();
        thread::spawn(move || {
            // Także wtedy, gdy wątek się wywróci, czekający muszą się o tym dowiedzieć.
            struct Koniec(Arc<Wspolne>);
            impl Drop for Koniec {
                fn drop(&mut self) {
                    self.0.zakoncz();
                }
            }
            let koniec = Koniec(w);
            if let Ok(mut u) = otworz(koniec.0.ruch.clone()) {
                obsluguj(&koniec.0, &mut u);
            }
        });
        Arc::new(Self {
            korzen,
            wspolne,
            mapa: Mutex::default(),
            badanie: Mutex::default(),
            nosnik: Mutex::default(),
            cisza,
        })
    }

    fn dziala(&self) -> bool {
        !zablokuj(&self.wspolne.kolejka).koniec
    }

    fn zajety(&self) -> bool {
        let k = zablokuj(&self.wspolne.kolejka);
        !k.koniec && (k.zajety || !k.pilne.is_empty() || !k.zwykle.is_empty())
    }

    /// Wykonuje pracę w wątku telefonu i czeka na wynik.
    fn zlec<T: Send + 'static>(
        &self,
        pilne: bool,
        praca: impl FnOnce(&mut dyn Urzadzenie) -> io::Result<T> + Send + 'static,
    ) -> io::Result<T> {
        let (nadaj, wynik) = mpsc::channel();
        let praca: Praca = Box::new(move |u| _ = nadaj.send(praca(u)));
        {
            let mut k = zablokuj(&self.wspolne.kolejka);
            if k.koniec {
                return Err(odlaczony());
            }
            if !k.zajety && k.pilne.is_empty() && k.zwykle.is_empty() {
                // Telefon milczał, bo nikt go o nic nie pytał.
                self.wspolne.ruch.jest();
            }
            if pilne { k.pilne.push_back(praca) } else { k.zwykle.push_back(praca) }
        }
        self.wspolne.nowe.notify_one();
        loop {
            match wynik.recv_timeout(self.cisza / 20) {
                Ok(Err(e)) if e.kind() == ErrorKind::NotConnected => {
                    // Następne sprawdzenie połączy się od nowa i powie o tym reszcie programu.
                    self.wspolne.zakoncz();
                    return Err(e);
                }
                Ok(wynik) => return wynik,
                Err(RecvTimeoutError::Disconnected) => return Err(odlaczony()),
                Err(RecvTimeoutError::Timeout) if self.wspolne.ruch.cisza() > self.cisza => {
                    self.wspolne.zakoncz();
                    return Err(odlaczony());
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    }

    /// Zawartość folderu ze ścieżkami, jakich używa program.
    fn wylistuj(&self, folder: &Path) -> io::Result<Vec<(PathBuf, Obiekt)>> {
        let obiekty = if folder == self.korzen {
            self.zlec(false, |u| z_ponowieniem(u, |u| u.pamieci()))?
        } else {
            let id = self.znajdz(folder)?.id;
            self.zlec(false, move |u| z_ponowieniem(u, |u| u.dzieci(&id)))?
        };
        let mut uzyte = HashSet::new();
        let obiekty: Vec<_> = obiekty
            .into_iter()
            .map(|o| {
                let mut nazwa = bezpieczna_nazwa(&o.nazwa);
                // Dwie pamięci albo dwa pliki o tej samej nazwie muszą mieć różne ścieżki.
                for nr in 2.. {
                    if uzyte.insert(nazwa.clone()) {
                        break;
                    }
                    nazwa = z_numerem(&bezpieczna_nazwa(&o.nazwa), nr);
                }
                (dopisz(folder, &nazwa), o)
            })
            .collect();
        let mut mapa = zablokuj(&self.mapa);
        for (sciezka, o) in &obiekty {
            mapa.wpisy.insert(sciezka.clone(), Wpis { id: o.id.clone(), rozmiar: o.rozmiar });
        }
        mapa.zbadane.insert(folder.into());
        Ok(obiekty)
    }

    /// Numer pliku albo folderu. Po ponownym podłączeniu telefonu numery są inne, więc szuka
    /// ich od nowa, folder po folderze.
    fn znajdz(&self, sciezka: &Path) -> io::Result<Wpis> {
        let znany = || zablokuj(&self.mapa).wpisy.get(sciezka).cloned();
        if let Some(wpis) = znany() {
            return Ok(wpis);
        }
        let brak = || io::Error::new(ErrorKind::NotFound, "nie ma takiego pliku w telefonie");
        let folder = sciezka.parent().filter(|f| f.starts_with(&self.korzen)).ok_or_else(brak)?;
        if folder != self.korzen {
            self.znajdz(folder)?;
        }
        let _kolej = zablokuj(&self.badanie);
        if !zablokuj(&self.mapa).zbadane.contains(folder) {
            self.wylistuj(folder)?;
        }
        znany().ok_or_else(brak)
    }

    fn wczytaj(&self, plik: &Path, najwyzej: u64) -> io::Result<(Vec<u8>, Option<u64>)> {
        let Wpis { id, rozmiar } = self.znajdz(plik)?;
        Ok((self.zlec(true, move |u| z_ponowieniem(u, |u| u.wczytaj(&id, najwyzej)))?, rozmiar))
    }

    fn odpowiada(&self) -> bool {
        self.zlec(true, dostepny).unwrap_or(false)
    }

    fn sprawdz(&self, id: &str) -> Stan {
        // Telefon, który właśnie oddaje zdjęcia, na pewno działa. Nie przerywamy mu.
        if let Some(nosnik) = zablokuj(&self.nosnik).clone().filter(|_| self.zajety()) {
            return Stan::Gotowy(nosnik);
        }
        let znany = zablokuj(&self.nosnik).clone();
        let znany_juz = znany.is_some();
        let wynik = self.zlec(true, move |u| {
            let gotowy = dostepny(u)?;
            Ok((gotowy, if gotowy && znany_juz { None } else { Some(u.opis()?) }))
        });
        match wynik {
            Ok((true, None)) => znany.map_or(Stan::Pusty, Stan::Gotowy),
            Ok((true, Some(opis))) => {
                let nosnik = Nosnik {
                    sciezka: self.korzen.clone(),
                    nazwa: opis.nazwa,
                    rodzaj: Rodzaj::Telefon,
                    numer_seryjny: opis.numer.unwrap_or((skrot(id) as u32).max(1)),
                    pojemnosc: opis.pojemnosc,
                };
                *zablokuj(&self.nosnik) = Some(nosnik.clone());
                Stan::Gotowy(nosnik)
            }
            // Zablokowany pokaże zdjęcia dopiero po nowym połączeniu.
            Ok((false, opis)) => {
                self.wspolne.zakoncz();
                Stan::Czeka(opis.map(|o| o.nazwa).unwrap_or_default())
            }
            Err(_) => {
                self.wspolne.zakoncz();
                Stan::Czeka(String::new())
            }
        }
    }

}

/// Lista całego telefonu. Gdy ktoś go odłączy w trakcie, czeka, aż wróci, i czyta dalej: klient
/// mógł już wybrać zdjęcia, więc nie wolno zaczynać od zera.
fn lista(
    korzen: &Path,
    polaczenie: impl Fn() -> io::Result<Arc<Telefon>>,
    przerwij: &AtomicBool,
    mut porcja: impl FnMut(Vec<Plik>),
) -> io::Result<Pominiete> {
    let mut pominiete = Pominiete::default();
    let mut bufor = Vec::new();
    // Najpierw to, po co klient przyszedł. Cała pamięć może potrwać.
    let mut foldery = BTreeMap::from([((0, 0), korzen.to_path_buf())]);
    let mut kolejny = 0;
    let mut ostatnio = Instant::now();
    while let Some((waga, folder)) = foldery.pop_first() {
        if przerwij.load(Ordering::Relaxed) {
            return Ok(pominiete);
        }
        let obiekty = match polaczenie().and_then(|t| t.wylistuj(&folder)) {
            Ok(o) => o,
            Err(e) if folder == korzen => return Err(e),
            Err(e) if e.kind() == ErrorKind::NotConnected => {
                if !bufor.is_empty() {
                    porcja(std::mem::take(&mut bufor));
                }
                foldery.insert(waga, folder);
                thread::sleep(CZEKANIE_NA_POWROT);
                continue;
            }
            Err(_) => {
                pominiete.foldery += 1;
                continue;
            }
        };
        for (sciezka, o) in obiekty {
            if o.ukryty {
                continue;
            }
            if o.folder {
                if let Some(waga) = waga_folderu(sciezka.strip_prefix(korzen).unwrap_or(&sciezka)) {
                    kolejny += 1;
                    foldery.insert((waga, kolejny), sciezka);
                }
                continue;
            }
            match przyjecie(&o.nazwa, o.rozmiar) {
                Przyjecie::Zdjecie => bufor.push(Plik {
                    sciezka,
                    rozmiar: o.rozmiar.unwrap_or(0),
                    zmieniony: o.zmieniony.unwrap_or(SystemTime::UNIX_EPOCH),
                }),
                Przyjecie::NaPozniej(rodzaj) => *pominiete.nieobslugiwane.entry(rodzaj).or_default() += 1,
                Przyjecie::Nic => {}
            }
        }
        // Setki małych folderów nie mogą setki razy układać listy na ekranie.
        if bufor.len() >= crate::PORCJA || !bufor.is_empty() && ostatnio.elapsed() > Duration::from_millis(400) {
            porcja(std::mem::take(&mut bufor));
            ostatnio = Instant::now();
        }
    }
    if !bufor.is_empty() {
        porcja(bufor);
    }
    Ok(pominiete)
}

fn obsluguj(wspolne: &Wspolne, u: &mut dyn Urzadzenie) {
    let mut k = zablokuj(&wspolne.kolejka);
    loop {
        if k.koniec {
            return;
        }
        let Some(praca) = k.pilne.pop_front().or_else(|| k.zwykle.pop_front()) else {
            k = wspolne.nowe.wait(k).unwrap_or_else(|e| e.into_inner());
            continue;
        };
        k.zajety = true;
        drop(k);
        wspolne.ruch.jest();
        praca(u);
        wspolne.ruch.jest();
        k = zablokuj(&wspolne.kolejka);
        k.zajety = false;
    }
}

/// Kolejność czytania folderów, mniejsza liczba wcześniej. `None`: tam nie zaglądamy.
fn waga_folderu(sciezka: &Path) -> Option<u32> {
    let czesci: Vec<_> = sciezka.iter().skip(1).map(|c| c.to_string_lossy().to_lowercase()).collect();
    let czesci: Vec<_> = czesci.iter().map(String::as_str).collect();
    if czesci.last().is_some_and(|n| n.starts_with('.') || n.contains("sticker")) {
        return None;
    }
    Some(match czesci[..] {
        // Dane aplikacji. Android i tak ich nie pokazuje, a próba potrafi trwać minutę.
        ["android", "data" | "obb", ..] => return None,
        ["dcim"] | ["dcim", "camera"] | [] => 0,
        ["dcim", ..] => 1,
        ["pictures" | "download", ..] => 2,
        ["whatsapp", ..] | ["android"] | ["android", "media", ..] => 3,
        _ => 4,
    })
}

/// Android pozwala na znaki, które w ścieżce Windows znaczą co innego.
fn bezpieczna_nazwa(nazwa: &str) -> String {
    let nazwa: String = nazwa.chars().map(|c| if matches!(c, '\\' | '/') || c.is_control() { '_' } else { c }).collect();
    if matches!(nazwa.as_str(), "" | "." | "..") { "_".into() } else { nazwa }
}

fn z_numerem(nazwa: &str, nr: u32) -> String {
    match nazwa.rsplit_once('.') {
        Some((poczatek, koniec)) if !poczatek.is_empty() => format!("{poczatek} ({nr}).{koniec}"),
        _ => format!("{nazwa} ({nr})"),
    }
}

/// Jak `Path::join`, ale nazwa w rodzaju „C:zdjęcie.jpg” nie zastąpi całej ścieżki.
fn dopisz(folder: &Path, nazwa: &str) -> PathBuf {
    let mut sciezka = OsString::from(folder);
    sciezka.push("\\");
    sciezka.push(nazwa);
    sciezka.into()
}

fn skrot(id: &str) -> u64 {
    let mut h = DefaultHasher::new();
    id.to_lowercase().hash(&mut h);
    h.finish()
}

fn korzen(id: &str) -> PathBuf {
    format!("{POCZATEK}\\{:016x}", skrot(id)).into()
}

pub fn to_telefon(sciezka: &Path) -> bool {
    sciezka.iter().next().is_some_and(|c| c == POCZATEK)
}

/// Obecne połączenia, według korzenia ścieżek.
static POLACZENIA: Mutex<BTreeMap<PathBuf, Arc<Telefon>>> = Mutex::new(BTreeMap::new());

fn polaczenie(plik: &Path) -> io::Result<Arc<Telefon>> {
    let korzen: PathBuf = plik.iter().take(2).collect();
    zablokuj(&POLACZENIA).get(&korzen).filter(|t| t.dziala()).cloned().ok_or_else(odlaczony)
}

/// Podłączone telefony. Zapomina o tych, które ktoś odłączył.
pub fn podlaczone() -> BTreeSet<String> {
    let telefony = crate::wpd::podlaczone();
    let korzenie: HashSet<_> = telefony.iter().map(|id| korzen(id)).collect();
    let mut polaczenia = zablokuj(&POLACZENIA);
    let odlaczone: Vec<_> = polaczenia.extract_if(.., |k, _| !korzenie.contains(k)).collect();
    drop(polaczenia);
    odlaczone.iter().for_each(|(_, t)| t.wspolne.zakoncz());
    telefony
}

pub fn sprawdz(id: &str) -> Stan {
    let korzen = korzen(id);
    let telefon = {
        let mut polaczenia = zablokuj(&POLACZENIA);
        // Zerwane połączenie trzeba najpierw zgłosić. Bez tego program nie wiedziałby, że może
        // jeszcze raz spróbować zdjęć, których przed chwilą nie dało się odczytać.
        if let Some(zerwane) = polaczenia.get(&korzen).filter(|t| !t.dziala()).cloned() {
            polaczenia.remove(&korzen);
            let nosnik = zablokuj(&zerwane.nosnik).take();
            if let Some(nosnik) = nosnik {
                return Stan::Czeka(nosnik.nazwa);
            }
        }
        let nowe = || {
            let id = id.to_owned();
            Telefon::polacz(korzen.clone(), CISZA, move |ruch| crate::wpd::Wpd::otworz(&id, ruch))
        };
        polaczenia.entry(korzen.clone()).or_insert_with(nowe).clone()
    };
    telefon.sprawdz(id)
}

pub fn czytaj_liste(korzen: &Path, przerwij: &AtomicBool, porcja: impl FnMut(Vec<Plik>)) -> io::Result<Pominiete> {
    lista(korzen, || polaczenie(korzen), przerwij, porcja)
}

pub fn wczytaj(plik: &Path, najwyzej: u64) -> io::Result<Vec<u8>> {
    Ok(polaczenie(plik)?.wczytaj(plik, najwyzej)?.0)
}

pub fn wczytaj_do_druku(plik: &Path, najwyzej: u64) -> io::Result<Vec<u8>> {
    let telefon = polaczenie(plik)?;
    do_druku(&telefon, plik, najwyzej)
}

/// iPhone zamienia HEIC na JPG dopiero przy odczycie, więc rozmiar z listy bywa inny niż
/// prawdziwy. Urwanego zdjęcia nie wolno jednak wydrukować: inny rozmiar musi się powtórzyć.
fn do_druku(telefon: &Telefon, plik: &Path, najwyzej: u64) -> io::Result<Vec<u8>> {
    let (dane, rozmiar) = telefon.wczytaj(plik, najwyzej)?;
    if rozmiar == Some(dane.len() as u64) {
        return Ok(dane);
    }
    let (drugi_raz, _) = telefon.wczytaj(plik, najwyzej)?;
    if drugi_raz.len() == dane.len() && !dane.is_empty() {
        Ok(drugi_raz)
    } else {
        Err(io::Error::new(ErrorKind::InvalidData, "telefon oddaje za każdym razem inny plik"))
    }
}

pub fn odpowiada(plik: &Path) -> bool {
    polaczenie(plik).is_ok_and(|t| t.odpowiada())
}

pub fn otworz(plik: &Path) -> io::Result<Czytnik> {
    Czytnik::nowy(polaczenie(plik)?, plik)
}

/// Plik z telefonu czytany od początku, tylko tak daleko, jak trzeba.
pub struct Czytnik {
    telefon: Arc<Telefon>,
    id: String,
    /// Wszystko od początku pliku do najdalszego przeczytanego miejsca.
    dane: Vec<u8>,
    caly: bool,
    miejsce: u64,
}

impl Czytnik {
    fn nowy(telefon: Arc<Telefon>, plik: &Path) -> io::Result<Self> {
        let id = telefon.znajdz(plik)?.id;
        Ok(Self { telefon, id, dane: Vec::new(), caly: false, miejsce: 0 })
    }

    fn doczytaj(&mut self, dokad: u64) -> io::Result<()> {
        while !self.caly && (self.dane.len() as u64) < dokad {
            let od = self.dane.len();
            // Im dalej, tym większe porcje, żeby cały plik nie był tysiącem pytań.
            let ile = NAGLOWEK.max(od).min(8 << 20);
            let id = self.id.clone();
            let nowe = self.telefon.zlec(true, move |u| z_ponowieniem(u, |u| u.czytaj(&id, od as u64, ile)))?;
            self.caly = nowe.len() < ile;
            self.dane.extend(nowe);
            if self.dane.len() as u64 > crate::NAJWIEKSZY_PLIK {
                return Err(io::Error::new(ErrorKind::InvalidData, "za duży plik"));
            }
        }
        Ok(())
    }
}

impl Read for Czytnik {
    fn read(&mut self, bufor: &mut [u8]) -> io::Result<usize> {
        self.doczytaj(self.miejsce.saturating_add(1))?;
        let reszta = self.dane.get(self.miejsce as usize..).unwrap_or_default();
        let ile = reszta.len().min(bufor.len());
        bufor[..ile].copy_from_slice(&reszta[..ile]);
        self.miejsce += ile as u64;
        Ok(ile)
    }
}

impl Seek for Czytnik {
    fn seek(&mut self, dokad: SeekFrom) -> io::Result<u64> {
        let miejsce = match dokad {
            SeekFrom::Start(m) => Some(m),
            SeekFrom::Current(o) => self.miejsce.checked_add_signed(o),
            SeekFrom::End(o) => {
                self.doczytaj(u64::MAX)?;
                (self.dane.len() as u64).checked_add_signed(o)
            }
        };
        self.miejsce = miejsce.ok_or(ErrorKind::InvalidInput)?;
        Ok(self.miejsce)
    }
}

#[cfg(test)]
mod testy {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    /// Telefon na niby. Numery plików zależą od połączenia, tak jak w prawdziwym.
    #[derive(Clone)]
    struct Udawany {
        /// Ścieżka od nazwy pamięci, zawartość i to, co telefon mówi o rozmiarze.
        pliki: Vec<(&'static str, Vec<u8>, Option<u64>)>,
        nr: usize,
        zablokowany: Arc<AtomicBool>,
        zawieszony: Arc<AtomicBool>,
        nieczytelne: &'static str,
        listowania: Arc<AtomicUsize>,
        /// Za każdym odczytem o tyle bajtów mniej.
        urywa: usize,
        odczyty: usize,
    }

    fn udawany(pliki: &[(&'static str, usize)]) -> Udawany {
        let tresc = |ile: usize| (0..ile).map(|i| (i * 7 / 3) as u8).collect::<Vec<_>>();
        Udawany {
            pliki: pliki.iter().map(|&(p, ile)| (p, tresc(ile), Some(ile as u64))).collect(),
            nr: 1,
            zablokowany: Arc::default(),
            zawieszony: Arc::default(),
            nieczytelne: "nic",
            listowania: Arc::default(),
            urywa: 0,
            odczyty: 0,
        }
    }

    impl Udawany {
        fn sciezka<'a>(&self, id: &'a str) -> io::Result<&'a str> {
            while self.zawieszony.load(Ordering::Relaxed) {
                thread::sleep(Duration::from_millis(5));
            }
            id.strip_prefix(&format!("{}:", self.nr)).ok_or_else(|| io::Error::other("stary numer"))
        }

        fn plik(&mut self, id: &str) -> io::Result<Vec<u8>> {
            let sciezka = self.sciezka(id)?;
            if sciezka.contains(self.nieczytelne) || self.zablokowany.load(Ordering::Relaxed) {
                return Err(io::Error::other("urządzenie nie działa"));
            }
            let mut dane = self.pliki.iter().find(|p| p.0 == sciezka).unwrap().1.clone();
            dane.truncate(dane.len() - self.urywa * self.odczyty);
            self.odczyty += 1;
            Ok(dane)
        }

        fn poziom(&self, folder: &str) -> Vec<Obiekt> {
            let mut widziane = HashSet::new();
            let mut obiekty = Vec::new();
            for (sciezka, _, rozmiar) in &self.pliki {
                let Some(reszta) = sciezka.strip_prefix(folder) else { continue };
                let (nazwa, folder_w_srodku) = reszta.split_once('/').map_or((reszta, false), |(n, _)| (n, true));
                if folder_w_srodku && !widziane.insert(nazwa) {
                    continue;
                }
                obiekty.push(Obiekt {
                    id: format!("{}:{}", self.nr, &sciezka[..folder.len() + nazwa.len()]),
                    nazwa: nazwa.split('#').next().unwrap().into(),
                    folder: folder_w_srodku,
                    ukryty: nazwa.contains("ukryty"),
                    rozmiar: *rozmiar,
                    zmieniony: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000)),
                });
            }
            obiekty
        }
    }

    impl Urzadzenie for Udawany {
        fn opis(&mut self) -> io::Result<Opis> {
            Ok(Opis { nazwa: "Telefon Ani".into(), numer: Some(77), pojemnosc: 128 })
        }

        fn pamieci(&mut self) -> io::Result<Vec<Obiekt>> {
            self.sciezka(&format!("{}:", self.nr))?;
            Ok(if self.zablokowany.load(Ordering::Relaxed) { Vec::new() } else { self.poziom("") })
        }

        fn pusty(&mut self, folder: &str) -> io::Result<bool> {
            let folder = format!("{}/", self.sciezka(folder)?);
            Ok(self.poziom(&folder).is_empty())
        }

        fn dzieci(&mut self, folder: &str) -> io::Result<Vec<Obiekt>> {
            self.listowania.fetch_add(1, Ordering::Relaxed);
            let folder = format!("{}/", self.sciezka(folder)?);
            if folder.contains(self.nieczytelne) {
                return Err(io::Error::other("brak dostępu"));
            }
            Ok(self.poziom(&folder))
        }

        fn czytaj(&mut self, plik: &str, od: u64, ile: usize) -> io::Result<Vec<u8>> {
            let dane = self.plik(plik)?;
            let od = (od as usize).min(dane.len());
            Ok(dane[od..dane.len().min(od + ile)].to_vec())
        }

        fn wczytaj(&mut self, plik: &str, najwyzej: u64) -> io::Result<Vec<u8>> {
            let dane = self.plik(plik)?;
            if dane.len() as u64 > najwyzej { Err(ErrorKind::InvalidData.into()) } else { Ok(dane) }
        }
    }

    fn polacz(u: &Udawany) -> Arc<Telefon> {
        let u = u.clone();
        Telefon::polacz("telefon:\\abc".into(), Duration::from_millis(200), move |_| Ok(u))
    }

    fn lista(t: &Arc<Telefon>) -> (Vec<String>, Pominiete) {
        let mut pliki = Vec::new();
        let pominiete =
            super::lista(&t.korzen, || Ok(t.clone()), &AtomicBool::new(false), |p| pliki.extend(p)).unwrap();
        let sciezka = |p: &Plik| p.sciezka.strip_prefix("telefon:\\abc").unwrap().to_str().unwrap().to_owned();
        (pliki.iter().map(sciezka).collect(), pominiete)
    }

    #[test]
    fn lista_zaczyna_od_aparatu_i_omija_smieci() {
        let u = udawany(&[
            ("Pamięć/Muzyka/okładka.png", 5),
            ("Pamięć/Android/data/com.gra/a.jpg", 5),
            ("Pamięć/Android/media/com.whatsapp/WhatsApp/Media/WhatsApp Images/w.jpg", 5),
            ("Pamięć/Android/media/com.whatsapp/WhatsApp/Media/WhatsApp Stickers/s.webp", 5),
            ("Pamięć/Download/p.jpeg", 5),
            ("Pamięć/DCIM/.thumbnails/1.jpg", 5),
            ("Pamięć/DCIM/Screenshots/z.jpg", 5),
            ("Pamięć/DCIM/Camera/1.JPG", 5),
            ("Pamięć/DCIM/Camera/2.heic", 5),
            ("Pamięć/DCIM/Camera/film.mp4", 5),
            ("Pamięć/DCIM/Camera/pusty.jpg", 0),
            ("Pamięć/DCIM/Camera/ukryty.jpg", 5),
            ("Karta SD/DCIM/100/k.jpg", 5),
        ]);
        let (pliki, pominiete) = lista(&polacz(&u));
        assert_eq!(
            pliki,
            [
                r"Pamięć\DCIM\Camera\1.JPG",
                r"Pamięć\DCIM\Screenshots\z.jpg",
                r"Karta SD\DCIM\100\k.jpg",
                r"Pamięć\Download\p.jpeg",
                r"Pamięć\Android\media\com.whatsapp\WhatsApp\Media\WhatsApp Images\w.jpg",
                r"Pamięć\Muzyka\okładka.png",
            ]
        );
        assert_eq!(pominiete, Pominiete { nieobslugiwane: BTreeMap::from([("heic".into(), 1)]), foldery: 0 });
    }

    #[test]
    fn dziwne_nazwy_maja_osobne_sciezki() {
        let u = udawany(&[
            ("Pamięć#1/DCIM/C:a\\b\t.jpg", 1),
            ("Pamięć#1/DCIM/x.jpg#1", 2),
            ("Pamięć#1/DCIM/x.jpg#2", 3),
            ("Pamięć#2/DCIM/x.jpg", 4),
        ]);
        let t = polacz(&u);
        let mut znane = Vec::new();
        for p in lista(&t).0 {
            let plik = dopisz(&t.korzen, &p);
            assert_eq!(plik.iter().take(2).collect::<PathBuf>(), t.korzen);
            znane.push((t.wczytaj(&plik, 100).unwrap().0.len(), p));
        }
        znane.sort();
        // „.jpg#1” służy tylko do udawania dwóch plików o tej samej nazwie.
        let nazwy: Vec<_> = znane.iter().map(|(_, p)| p.as_str()).collect();
        assert_eq!(
            nazwy,
            [r"Pamięć\DCIM\C:a_b_.jpg", r"Pamięć\DCIM\x.jpg", r"Pamięć\DCIM\x (2).jpg", r"Pamięć (2)\DCIM\x.jpg"]
        );
        assert_eq!(znane.iter().map(|z| z.0).collect::<Vec<_>>(), [1, 2, 3, 4]);
    }

    /// Po ponownym podłączeniu lista zostaje, a telefon nadaje plikom nowe numery.
    #[test]
    fn stara_sciezka_dziala_po_ponownym_podlaczeniu() {
        let mut u = udawany(&[("Pamięć/DCIM/Camera/a.jpg", 9), ("Pamięć/DCIM/Camera/b.jpg", 10)]);
        lista(&polacz(&u));
        u.nr = 2;
        let t = polacz(&u);
        u.listowania.store(0, Ordering::Relaxed);
        let plik = |n: &str| dopisz(Path::new(r"telefon:\abc\Pamięć\DCIM\Camera"), n);
        thread::scope(|s| {
            for (nazwa, ile) in [("a.jpg", 9), ("b.jpg", 10)].repeat(4) {
                let (t, plik) = (&t, &plik);
                s.spawn(move || assert_eq!(t.wczytaj(&plik(nazwa), 100).unwrap().0.len(), ile));
            }
        });
        // Pamięć, DCIM i Camera, każdy folder raz, choć pytało osiem wątków.
        assert_eq!(u.listowania.load(Ordering::Relaxed), 3);
        assert_eq!(t.wczytaj(&plik("c.jpg"), 100).unwrap_err().kind(), ErrorKind::NotFound);
        assert_eq!(u.listowania.load(Ordering::Relaxed), 3);
    }

    #[test]
    fn lista_czeka_na_powrot_telefonu() {
        let mut u = udawany(&[("Pamięć/DCIM/Camera/a.jpg", 9), ("Pamięć/Pictures/b.jpg", 9)]);
        let t = Mutex::new(polacz(&u));
        u.nr = 2;
        let (pytania, mut pliki) = (AtomicUsize::new(0), Vec::new());
        let polaczenie = || {
            match pytania.fetch_add(1, Ordering::Relaxed) {
                // Pamięć i DCIM już są, odłączony przy następnym folderze.
                3 => zablokuj(&t).wspolne.zakoncz(),
                6 => *zablokuj(&t) = polacz(&u),
                _ => {}
            }
            Ok(zablokuj(&t).clone())
        };
        super::lista(Path::new("telefon:\\abc"), polaczenie, &AtomicBool::new(false), |p| pliki.extend(p)).unwrap();
        let nazwy: Vec<_> = pliki.iter().map(|p| p.sciezka.file_name().unwrap().to_str().unwrap()).collect();
        assert_eq!(nazwy, ["a.jpg", "b.jpg"]);
        // Odłączony, zanim cokolwiek powstało: o tym program musi się dowiedzieć od razu.
        assert!(super::lista(Path::new("telefon:\\abc"), || Err(odlaczony()), &AtomicBool::new(false), |_| ()).is_err());
    }

    #[test]
    fn zablokowany_telefon_czeka_a_odblokowany_jest_gotowy() {
        let u = udawany(&[("Pamięć/DCIM/a.jpg", 9)]);
        u.zablokowany.store(true, Ordering::Relaxed);
        let t = polacz(&u);
        assert_eq!(t.sprawdz("id"), Stan::Czeka("Telefon Ani".into()));
        assert!(!t.dziala());

        u.zablokowany.store(false, Ordering::Relaxed);
        let t = polacz(&u);
        let Stan::Gotowy(n) = t.sprawdz("id") else { panic!("ma być gotowy") };
        assert_eq!((n.numer_seryjny, n.rodzaj, n.sciezka.clone()), (77, Rodzaj::Telefon, t.korzen.clone()));
        assert_eq!(t.sprawdz("id"), Stan::Gotowy(n));

        // Zablokował się w trakcie: to kłopot z telefonem, a nie uszkodzone zdjęcie.
        let plik = Path::new(r"telefon:\abc\Pamięć\DCIM\a.jpg");
        t.wczytaj(plik, 100).unwrap();
        u.zablokowany.store(true, Ordering::Relaxed);
        assert_eq!(t.wczytaj(plik, 100).unwrap_err().kind(), ErrorKind::NotConnected);
        assert!(!t.odpowiada());
        assert!(matches!(t.sprawdz("id"), Stan::Czeka(_)));
    }

    #[test]
    fn zawieszony_telefon_nie_zatrzymuje_programu() {
        let u = udawany(&[("Pamięć/DCIM/a.jpg", 9)]);
        let t = polacz(&u);
        lista(&t);
        // Długa bezczynność to nie zawieszenie.
        thread::sleep(Duration::from_millis(300));
        assert!(t.odpowiada());
        u.zawieszony.store(true, Ordering::Relaxed);
        let start = Instant::now();
        let plik = Path::new(r"telefon:\abc\Pamięć\DCIM\a.jpg");
        assert_eq!(t.wczytaj(plik, 100).unwrap_err().kind(), ErrorKind::NotConnected);
        assert!(start.elapsed() < Duration::from_secs(3));
        assert!(!t.dziala());
        u.zawieszony.store(false, Ordering::Relaxed);
        assert!(polacz(&u).odpowiada());

        let nieudany = Telefon::polacz::<Udawany>("telefon:\\abc".into(), CISZA, |_| Err(odlaczony()));
        assert!(matches!(nieudany.sprawdz("id"), Stan::Czeka(_)));
    }

    #[test]
    fn jeden_zly_plik_albo_folder_nie_psuje_reszty() {
        let mut u = udawany(&[("Pamięć/DCIM/zły.jpg", 9), ("Pamięć/DCIM/a.jpg", 9), ("Pamięć/zły/b.jpg", 9)]);
        u.nieczytelne = "zły";
        let t = polacz(&u);
        let (pliki, pominiete) = lista(&t);
        assert_eq!((pliki.len(), pominiete.foldery), (2, 1));
        let zly = Path::new(r"telefon:\abc\Pamięć\DCIM\zły.jpg");
        assert_eq!(t.wczytaj(zly, 100).unwrap_err().kind(), ErrorKind::InvalidData);
        assert!(t.odpowiada());
    }

    #[test]
    fn do_druku_idzie_tylko_caly_plik() {
        let plik = Path::new(r"telefon:\abc\Pamięć\DCIM\a.jpg");
        let mut u = udawany(&[("Pamięć/DCIM/a.jpg", 900)]);
        assert_eq!(do_druku(&polacz(&u), plik, 1000).unwrap().len(), 900);
        // iPhone podał rozmiar HEIC, a oddaje JPG.
        u.pliki[0].2 = Some(500);
        assert_eq!(do_druku(&polacz(&u), plik, 1000).unwrap().len(), 900);
        u.urywa = 10;
        assert_eq!(do_druku(&polacz(&u), plik, 1000).unwrap_err().kind(), ErrorKind::InvalidData);
        assert_eq!(polacz(&u).wczytaj(plik, 100).unwrap_err().kind(), ErrorKind::InvalidData);
    }

    #[test]
    fn czytnik_dziala_jak_zwykly_plik() {
        let u = udawany(&[("Pamięć/DCIM/a.jpg", 700_000)]);
        let wzor = u.pliki[0].1.clone();
        let t = polacz(&u);
        let mut c = Czytnik::nowy(t, Path::new(r"telefon:\abc\Pamięć\DCIM\a.jpg")).unwrap();
        let mut bufor = [0; 1000];
        c.read_exact(&mut bufor).unwrap();
        assert_eq!((&bufor[..], c.dane.len()), (&wzor[..1000], NAGLOWEK));
        c.seek(SeekFrom::Start(400_000)).unwrap();
        c.read_exact(&mut bufor).unwrap();
        assert_eq!(bufor[..], wzor[400_000..401_000]);
        c.seek(SeekFrom::Current(-401_000)).unwrap();
        let mut calosc = Vec::new();
        c.read_to_end(&mut calosc).unwrap();
        assert!(calosc == wzor);
        assert_eq!(c.seek(SeekFrom::End(-1)).unwrap(), 699_999);
        c.seek(SeekFrom::Start(1 << 40)).unwrap();
        assert_eq!(c.read(&mut bufor).unwrap(), 0);
        assert!(c.seek(SeekFrom::Current(i64::MIN)).is_err());
    }
}
