//! Pendrive'y, karty, dyski USB i telefony: wykrywanie, lista zdjęć i odczyt plików.
//! Wyłącznie odczyt. Program nigdy nie zapisuje niczego na nośniku klienta.
//!
//! Pliki z nośnika otwierać tylko przez [`otworz`], [`wczytaj`] i [`wczytaj_do_druku`], bo
//! zdjęć z telefonu nie ma na żadnym dysku, a strony PDF mają ścieżki ze znakiem [`STRONA`].

#[cfg(feature = "proby")]
pub mod hamulec;
mod kopie;
mod telefon;
mod wpd;

pub use kopie::{ma_kopie, zapamietaj_kopie, zapomnij_kopie};

use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    fs::{File, OpenOptions},
    io::{self, Read, Seek, SeekFrom},
    os::windows::{
        ffi::OsStrExt,
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant, SystemTime},
};
use windows::{
    Win32::{
        Foundation::{FILETIME, HANDLE},
        Storage::FileSystem::{
            BusTypeUsb, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_REPARSE_POINT, GetDiskFreeSpaceExW,
            GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
        },
        System::{
            Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SetThreadErrorMode},
            IO::DeviceIoControl,
            Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime},
            Ioctl::{
                IOCTL_STORAGE_QUERY_PROPERTY, PropertyStandardQuery, STORAGE_DEVICE_DESCRIPTOR,
                STORAGE_PROPERTY_QUERY, StorageDeviceProperty,
            },
        },
    },
    core::PCWSTR,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rodzaj {
    /// Pendrive albo karta w czytniku.
    Wymienny,
    DyskUsb,
    Plyta,
    /// Telefon albo aparat podłączony kablem. Nie ma litery dysku.
    Telefon,
    /// Folder podany przy uruchomieniu, do prób.
    Folder,
}

#[derive(Clone, Debug)]
pub struct Nosnik {
    pub sciezka: PathBuf,
    pub nazwa: String,
    pub rodzaj: Rodzaj,
    /// Odróżnia dwie karty włożone kolejno pod tę samą literę.
    pub numer_seryjny: u32,
    pub pojemnosc: u64,
}

/// Ten sam nośnik to ta sama litera (albo gniazdo telefonu) i ten sam numer seryjny. Reszta to opis, który potrafi
/// się zmienić: napęd płyt podaje inny rozmiar, zanim się rozpędzi.
impl PartialEq for Nosnik {
    fn eq(&self, inny: &Self) -> bool {
        (&self.sciezka, self.numer_seryjny) == (&inny.sciezka, inny.numer_seryjny)
    }
}

impl Nosnik {
    /// Ten sam nośnik, być może pod inną literą.
    pub fn ten_sam(&self, inny: &Self) -> bool {
        self == inny || (self.numer_seryjny != 0 && self.numer_seryjny == inny.numer_seryjny)
    }

    pub fn folder(sciezka: PathBuf) -> Self {
        let nazwa = sciezka.file_name().unwrap_or(sciezka.as_os_str()).to_string_lossy().into_owned();
        Self { sciezka, nazwa, rodzaj: Rodzaj::Folder, numer_seryjny: 0, pojemnosc: 0 }
    }
}

/// Litery dysków poza systemowym.
fn litery() -> BTreeSet<char> {
    let systemowy = std::env::var("SystemDrive").ok().and_then(|d| d.chars().next()).unwrap_or('C');
    let maska = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|i| maska & (1 << i) != 0)
        .map(|i| (b'A' + i) as char)
        .filter(|litera| !litera.eq_ignore_ascii_case(&systemowy))
        .collect()
}

/// Nośnik gotowy do odczytu. Czytnik kart stale trzyma litery także bez kart, dlatego
/// liczy się dopiero dysk, który daje się odczytać. Uśpiony napęd albo uszkodzona karta
/// potrafią zatrzymać to pytanie na wiele sekund.
fn sprawdz_dysk(litera: char) -> Option<Nosnik> {
    const WYMIENNY: u32 = 2;
    const STALY: u32 = 3;
    const PLYTA: u32 = 5;
    // Bez tego Windows potrafi pokazać okno „Włóż dysk do stacji”.
    unsafe { _ = SetThreadErrorMode(SEM_FAILCRITICALERRORS, None) };
    let korzen = format!("{litera}:\\");
    let w = szeroki(&korzen);
    let w = PCWSTR(w.as_ptr());
    let rodzaj = match unsafe { GetDriveTypeW(w) } {
        WYMIENNY => Rodzaj::Wymienny,
        PLYTA => Rodzaj::Plyta,
        // Duże dyski USB Windows zgłasza jako stałe. Dyski wewnętrzne pomijamy.
        STALY if podlaczony_przez_usb(litera) => Rodzaj::DyskUsb,
        _ => return None,
    };
    let mut nazwa = [0u16; 64];
    let mut numer_seryjny = 0;
    unsafe { GetVolumeInformationW(w, Some(&mut nazwa), Some(&mut numer_seryjny), None, None, None) }
        .ok()?;
    let mut pojemnosc = 0;
    unsafe { _ = GetDiskFreeSpaceExW(w, None, Some(&mut pojemnosc), None) };
    let dlugosc = nazwa.iter().position(|&c| c == 0).unwrap_or(nazwa.len());
    Some(Nosnik {
        sciezka: korzen.into(),
        nazwa: String::from_utf16_lossy(&nazwa[..dlugosc]),
        rodzaj,
        numer_seryjny,
        pojemnosc,
    })
}

fn podlaczony_przez_usb(litera: char) -> bool {
    // Prawa dostępu 0: tylko pytanie o urządzenie, bez czytania danych.
    let dysk = OpenOptions::new().access_mode(0).open(format!(r"\\.\{litera}:"));
    let Ok(dysk) = dysk else { return false };
    let pytanie = STORAGE_PROPERTY_QUERY {
        PropertyId: StorageDeviceProperty,
        QueryType: PropertyStandardQuery,
        ..Default::default()
    };
    // Opis ma zmienną długość; na końcu są napisy, których nie potrzebujemy.
    #[repr(C, align(8))]
    struct Bufor([u8; 1024]);
    let mut bufor = Bufor([0; 1024]);
    let mut dlugosc = 0;
    let wynik = unsafe {
        DeviceIoControl(
            HANDLE(dysk.as_raw_handle()),
            IOCTL_STORAGE_QUERY_PROPERTY,
            Some((&raw const pytanie).cast()),
            size_of_val(&pytanie) as u32,
            Some(bufor.0.as_mut_ptr().cast()),
            bufor.0.len() as u32,
            Some(&mut dlugosc),
            None,
        )
    };
    wynik.is_ok()
        && dlugosc as usize >= size_of::<STORAGE_DEVICE_DESCRIPTOR>()
        && unsafe { &*bufor.0.as_ptr().cast::<STORAGE_DEVICE_DESCRIPTOR>() }.BusType == BusTypeUsb
}

fn szeroki(tekst: &str) -> Vec<u16> {
    std::ffi::OsStr::new(tekst).encode_wide().chain([0]).collect()
}

/// Miejsce, w którym może być nośnik.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Miejsce {
    Dysk(char),
    /// Nazwa urządzenia w Windows.
    Telefon(String),
}

fn miejsca() -> BTreeSet<Miejsce> {
    #[cfg(feature = "proby")]
    if let Some(folder) = udawany() {
        return folder.is_dir().then_some(Miejsce::Dysk('?')).into_iter().collect();
    }
    let telefony = telefon::podlaczone().into_iter().map(Miejsce::Telefon);
    litery().into_iter().map(Miejsce::Dysk).chain(telefony).collect()
}

/// Co jest w jednym z miejsc.
#[derive(Clone, Debug, PartialEq)]
enum Stan {
    Pusty,
    /// Telefon jest podłączony, ale nie pokazuje zdjęć: zablokowany albo bez zgody właściciela.
    Czeka(String),
    Gotowy(Nosnik),
}

/// Folder, który w próbie udaje pendrive. Zmiana jego nazwy to wyjęcie z gniazda. Prawdziwych
/// nośników program wtedy nie widzi.
#[cfg(feature = "proby")]
fn udawany() -> Option<PathBuf> {
    std::env::var_os("FOTOKIOSK_UDAWANY").map(PathBuf::from)
}

fn sprawdz(miejsce: Miejsce) -> Stan {
    #[cfg(feature = "proby")]
    if let Some(folder) = udawany() {
        let nosnik = Nosnik { rodzaj: Rodzaj::Wymienny, numer_seryjny: 77, pojemnosc: 16 << 30, ..Nosnik::folder(folder) };
        return Stan::Gotowy(nosnik);
    }
    match miejsce {
        Miejsce::Dysk(litera) => sprawdz_dysk(litera).map_or(Stan::Pusty, Stan::Gotowy),
        Miejsce::Telefon(id) => telefon::sprawdz(&id),
    }
}

pub struct Zmiana {
    pub nosniki: Vec<Nosnik>,
    /// Nazwy telefonów, które trzeba odblokować. Nazwa może być pusta.
    pub czekaja: Vec<String>,
    /// Nośnik, który ktoś właśnie włożył. Zastany przy starcie programu się nie liczy.
    pub wlozony: Option<Nosnik>,
}

struct Badane {
    /// `None`: jeszcze nie wiadomo, co tam jest.
    stan: Option<Stan>,
    sprawdzane: bool,
}

/// Co sekundę sprawdza dyski i telefony i zgłasza każdą zmianę. Kończy się, gdy `zmiana` zwróci
/// `false`. Każde miejsce ma własny wątek, żeby jedno powolne nie wstrzymywało pozostałych.
pub fn obserwuj(zmiana: impl FnMut(Zmiana) -> bool + Send + 'static) {
    thread::spawn(move || obserwuj_miejsca(miejsca, sprawdz, Duration::from_secs(1), zmiana));
}

fn obserwuj_miejsca<M: Clone + Ord + Send + 'static>(
    miejsca: impl Fn() -> BTreeSet<M>,
    sprawdz: impl Fn(M) -> Stan + Clone + Send + 'static,
    przerwa: Duration,
    mut zmiana: impl FnMut(Zmiana) -> bool,
) {
    let (nadaj, wyniki) = mpsc::channel();
    let mut badane = BTreeMap::<M, Badane>::new();
    let mut start = true;
    let teraz = |badane: &BTreeMap<M, Badane>, wlozony| {
        let mut z = Zmiana { nosniki: Vec::new(), czekaja: Vec::new(), wlozony };
        for b in badane.values() {
            match &b.stan {
                Some(Stan::Gotowy(n)) => z.nosniki.push(n.clone()),
                Some(Stan::Czeka(nazwa)) => z.czekaja.push(nazwa.clone()),
                Some(Stan::Pusty) | None => {}
            }
        }
        z
    };
    loop {
        let miejsca = miejsca();
        let zniknal_nosnik = badane
            .extract_if(.., |m, _| !miejsca.contains(m))
            .filter(|(_, b)| matches!(b.stan, Some(Stan::Gotowy(_) | Stan::Czeka(_))))
            .count()
            > 0;
        if zniknal_nosnik && !zmiana(teraz(&badane, None)) {
            return;
        }
        for miejsce in miejsca {
            // Miejsce, które doszło w trakcie pracy, to nowo podłączony dysk albo telefon.
            let nowe = || Badane { stan: if start { None } else { Some(Stan::Pusty) }, sprawdzane: false };
            let b = badane.entry(miejsce.clone()).or_insert_with(nowe);
            if !std::mem::replace(&mut b.sprawdzane, true) {
                let (nadaj, sprawdz) = (nadaj.clone(), sprawdz.clone());
                thread::spawn(move || nadaj.send((miejsce.clone(), sprawdz(miejsce))));
            }
        }
        start = false;
        let nastepny_obieg = Instant::now() + przerwa;
        while let Ok((miejsce, wynik)) =
            wyniki.recv_timeout(nastepny_obieg.saturating_duration_since(Instant::now()))
        {
            let Some(b) = badane.get_mut(&miejsce) else { continue };
            b.sprawdzane = false;
            let poprzednio = b.stan.replace(wynik.clone());
            if poprzednio.as_ref().unwrap_or(&Stan::Pusty) == &wynik {
                continue;
            }
            // Telefon odblokowany przed chwilą też się liczy jako włożony.
            let wlozony = match wynik {
                Stan::Gotowy(n) if poprzednio.is_some() => Some(n),
                _ => None,
            };
            if !zmiana(teraz(&badane, wlozony)) {
                return;
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct Plik {
    pub sciezka: PathBuf,
    pub rozmiar: u64,
    pub zmieniony: SystemTime,
}

/// Dzień według zegara komputera: rok, miesiąc, dzień.
pub fn dzien(czas: SystemTime) -> Option<(u16, u16, u16)> {
    // FILETIME liczy setki nanosekund od 1601 roku.
    const OD_1601_DO_1970: u64 = 11_644_473_600;
    // Zero to brak daty, a nie zdjęcie z 1970 roku.
    let od_1970 = czas.duration_since(SystemTime::UNIX_EPOCH).ok()?.as_secs();
    if od_1970 == 0 {
        return None;
    }
    let t = (od_1970 + OD_1601_DO_1970) * 10_000_000;
    let t = FILETIME { dwLowDateTime: t as u32, dwHighDateTime: (t >> 32) as u32 };
    let (mut utc, mut lokalny) = Default::default();
    unsafe {
        FileTimeToSystemTime(&t, &mut utc).ok()?;
        SystemTimeToTzSpecificLocalTime(None, &utc, &mut lokalny).ok()?;
    }
    Some((lokalny.wYear, lokalny.wMonth, lokalny.wDay))
}

/// Czego nie pokazujemy klientowi i dlaczego.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Pominiete {
    /// Foldery, których nie dało się otworzyć.
    pub foldery: usize,
}

const ZDJECIA: [&str; 23] = [
    "jpg", "jpeg", "jpe", "jfif", "png", "bmp", "dib", "gif", "tif", "tiff", "webp", "heic", "heif", "hif", "avif", "jp2",
    "j2k", "jpf", "jpx", "j2c", "jpc", "jxl", "pdf",
];
/// Surowe pliki z aparatów. Obok leży często JPG z tego samego ujęcia.
const SUROWE: [&str; 24] = [
    "3fr", "arw", "cr2", "cr3", "crw", "dng", "erf", "fff", "gpr", "iiq", "kdc", "mef", "mos", "mrw", "nef", "nrw", "orf",
    "pef", "raf", "raw", "rw2", "rwl", "srw", "x3f",
];
const PORCJA: usize = 500;
/// Większych nie czytamy: zabrakłoby pamięci, a zdjęcia tak duże nie bywają.
const NAJWIEKSZY_PLIK: u64 = 512 << 20;

/// Zdjęcia z jednego folderu. Z pary RAW i JPG zostaje sam JPG: to jedno ujęcie, a klient nie
/// powinien zamówić go dwa razy.
#[derive(Default)]
struct Folder {
    surowe: Vec<(String, Plik)>,
    /// Nazwy pozostałych zdjęć, bez rozszerzenia.
    nazwy: HashSet<String>,
}

impl Folder {
    /// Oddaje plik, gdy od razu wiadomo, że to zdjęcie. `rozmiar`: `None`, gdy nośnik go nie
    /// podał.
    fn przyjmij(&mut self, nazwa: &str, rozmiar: Option<u64>, plik: impl FnOnce() -> Plik) -> Option<Plik> {
        // Nazwa od kropki: pliki pomocnicze macOS i kosze Androida.
        let (nazwa, rozszerzenie) =
            nazwa.rsplit_once('.').filter(|_| !nazwa.starts_with('.') && rozmiar != Some(0))?;
        let na_liscie = |lista: &[&str]| lista.iter().any(|r| r.eq_ignore_ascii_case(rozszerzenie));
        if na_liscie(&ZDJECIA) {
            self.nazwy.insert(nazwa.to_lowercase());
            return Some(plik());
        }
        if na_liscie(&SUROWE) {
            self.surowe.push((nazwa.to_lowercase(), plik()));
        }
        None
    }

    /// Koniec folderu: pliki RAW, które nie mają obok gotowego zdjęcia.
    fn koniec(self) -> impl Iterator<Item = Plik> {
        self.surowe.into_iter().filter(move |(nazwa, _)| !self.nazwy.contains(nazwa)).map(|(_, plik)| plik)
    }
}

// ---- strony PDF

/// Oddziela plik PDF od numeru strony: `E:\oferta.pdf|003`. Windows nie pozwala na ten znak w
/// nazwach plików, a z nazw w telefonie go usuwamy. Pierwsza strona ma ścieżkę samego pliku.
pub const STRONA: char = '|';

/// Ścieżka kolejnej strony, licząc od zera. Zera w numerze układają strony po kolei.
pub fn strona_pdf(plik: &Path, nr: usize) -> PathBuf {
    let mut sciezka = plik.as_os_str().to_owned();
    if nr > 0 {
        sciezka.push(format!("{STRONA}{:03}", nr + 1));
    }
    sciezka.into()
}

/// Prawdziwy plik i numer strony, licząc od zera.
pub fn plik_i_strona(sciezka: &Path) -> (&Path, usize) {
    let numer = |s: &str| {
        let (plik, nr) = s.rsplit_once(STRONA)?;
        Some((plik.len(), nr.parse::<usize>().ok()?.checked_sub(1)?))
    };
    // Nazwa może mieć znaki spoza Unicode, ale znak strony jest wtedy i tak na samym końcu.
    match sciezka.to_str().and_then(|s| numer(s).map(|(ile, nr)| (Path::new(&s[..ile]), nr))) {
        Some(wynik) => wynik,
        None => (sciezka, 0),
    }
}

pub fn to_pdf(sciezka: &Path) -> bool {
    plik_i_strona(sciezka).0.extension().is_some_and(|r| r.eq_ignore_ascii_case("pdf"))
}

/// Nazwa bez rozszerzenia, taka, jaką widzą klient i laborant. Numer strony jest na początku, bo
/// koniec długiej nazwy nie mieści się pod zdjęciem.
pub fn nazwa(sciezka: &Path) -> String {
    let (plik, strona) = plik_i_strona(sciezka);
    let nazwa = plik.file_stem().unwrap_or_default().to_string_lossy();
    if strona == 0 { nazwa.into_owned() } else { format!("Strona {}, {nazwa}", strona + 1) }
}

// ---- odczyt

/// Otwarty plik z nośnika.
pub enum Czytnik {
    Dysk(File),
    Telefon(telefon::Czytnik),
    #[cfg(feature = "proby")]
    Hamowany(hamulec::Czytnik),
}

impl Read for Czytnik {
    fn read(&mut self, bufor: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::Dysk(p) => p.read(bufor),
            Self::Telefon(p) => p.read(bufor),
            #[cfg(feature = "proby")]
            Self::Hamowany(p) => p.read(bufor),
        }
    }
}

impl Seek for Czytnik {
    fn seek(&mut self, dokad: SeekFrom) -> io::Result<u64> {
        match self {
            Self::Dysk(p) => p.seek(dokad),
            Self::Telefon(p) => p.seek(dokad),
            #[cfg(feature = "proby")]
            Self::Hamowany(p) => p.seek(dokad),
        }
    }
}

/// Do czytania samego początku pliku. Cały plik szybciej odda [`wczytaj`].
pub fn otworz(plik: &Path) -> io::Result<Czytnik> {
    let (plik, _) = plik_i_strona(plik);
    if let Some(kopia) = kopie::otworz(plik) {
        return Ok(Czytnik::Dysk(kopia));
    }
    if telefon::to_telefon(plik) {
        return telefon::otworz(plik).map(Czytnik::Telefon);
    }
    let otwarty = File::open(plik)?;
    #[cfg(feature = "proby")]
    if hamulec::profil_z_ustawien().is_some() {
        return Ok(Czytnik::Hamowany(hamulec::Czytnik::nowy(otwarty, plik)));
    }
    Ok(Czytnik::Dysk(otwarty))
}

/// Cały plik do pamięci.
pub fn wczytaj(plik: &Path) -> io::Result<Vec<u8>> {
    let (plik, _) = plik_i_strona(plik);
    if let Some(dane) = kopie::wczytaj(plik) {
        return Ok(dane);
    }
    if telefon::to_telefon(plik) {
        return telefon::wczytaj(plik, NAJWIEKSZY_PLIK);
    }
    z_dysku(plik)
}

fn z_dysku(sciezka: &Path) -> io::Result<Vec<u8>> {
    let mut plik = File::open(sciezka)?;
    let rozmiar = plik.metadata()?.len();
    if rozmiar > NAJWIEKSZY_PLIK {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "plik większy niż 512 MB"));
    }
    let mut dane = Vec::with_capacity(rozmiar as usize);
    plik.read_to_end(&mut dane)?;
    #[cfg(feature = "proby")]
    hamulec::caly_plik(sciezka, rozmiar);
    Ok(dane)
}

/// Dlaczego zdjęcie nie pójdzie do druku.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BladOdczytu {
    /// Nośnik odłączony, zablokowany albo podmieniony na inny.
    Nosnik,
    /// Tylko ten plik.
    Plik,
}

/// Cały plik, z pewnością, że to ten sam, który był na liście. `rozmiar`: ten z listy.
pub fn wczytaj_do_druku(plik: &Path, rozmiar: u64) -> Result<Vec<u8>, BladOdczytu> {
    let (plik, _) = plik_i_strona(plik);
    if let Some(dane) = kopie::wczytaj(plik) {
        return Ok(dane);
    }
    if telefon::to_telefon(plik) {
        return telefon::wczytaj_do_druku(plik, NAJWIEKSZY_PLIK)
            .map_err(|_| if telefon::odpowiada(plik) { BladOdczytu::Plik } else { BladOdczytu::Nosnik });
    }
    sprawdzony(plik, rozmiar, z_dysku(plik))
}

/// Cały plik z dysku albo powód, dla którego go nie ma.
fn sprawdzony(plik: &Path, rozmiar: u64, dane: io::Result<Vec<u8>>) -> Result<Vec<u8>, BladOdczytu> {
    match dane {
        Ok(dane) if dane.len() as u64 == rozmiar => Ok(dane),
        // Inny rozmiar niż na liście: ktoś podmienił nośnik na podobny.
        Ok(_) => Err(BladOdczytu::Nosnik),
        Err(_) if plik.parent().is_none_or(|f| std::fs::read_dir(f).is_err()) => Err(BladOdczytu::Nosnik),
        Err(_) => Err(BladOdczytu::Plik),
    }
}

/// To samo co [`wczytaj_do_druku`], ale po kawałku. Między kawałkami nośnik jest wolny dla
/// podglądów, na które klient patrzy.
pub struct Kawalkami {
    plik: PathBuf,
    rozmiar: u64,
    otwarty: Option<File>,
    dane: Vec<u8>,
    ile: u64,
}

impl Kawalkami {
    /// Tak długo klient nie zauważy, że nośnik był zajęty czymś innym.
    const CZAS: Duration = Duration::from_millis(40);
    const NAJMNIEJ: u64 = 64 << 10;
    const NAJWIECEJ: u64 = 4 << 20;

    pub fn nowy(plik: &Path, rozmiar: u64) -> Self {
        Self { plik: plik_i_strona(plik).0.into(), rozmiar, otwarty: None, dane: Vec::new(), ile: 4 * Self::NAJMNIEJ }
    }

    pub fn plik(&self) -> &Path {
        &self.plik
    }

    /// Czy plik leży w telefonie.
    pub fn telefon(&self) -> bool {
        #[cfg(feature = "proby")]
        if hamulec::profil_z_ustawien().is_some_and(|p| p.telefon) {
            return true;
        }
        telefon::to_telefon(&self.plik)
    }

    /// Gotowy plik albo `None`, gdy to jeszcze nie koniec. Telefon oddaje wszystko naraz, bo
    /// przerwany odczyt potrafi go zawiesić.
    pub fn dalej(&mut self) -> Option<Result<Vec<u8>, BladOdczytu>> {
        if self.telefon() {
            return Some(wczytaj_do_druku(&self.plik, self.rozmiar));
        }
        let od = Instant::now();
        match self.kawalek() {
            Ok(true) => {
                let szybkosc = Self::CZAS.as_secs_f64() / od.elapsed().as_secs_f64().max(1e-4);
                self.ile = ((self.ile as f64 * szybkosc) as u64).clamp(Self::NAJMNIEJ, Self::NAJWIECEJ);
                None
            }
            Ok(false) => Some(sprawdzony(&self.plik, self.rozmiar, Ok(std::mem::take(&mut self.dane)))),
            Err(e) => Some(sprawdzony(&self.plik, self.rozmiar, Err(e))),
        }
    }

    /// `false`: to był koniec pliku.
    fn kawalek(&mut self) -> io::Result<bool> {
        let plik = match &mut self.otwarty {
            Some(plik) => plik,
            pusty => pusty.insert(File::open(&self.plik)?),
        };
        if self.rozmiar > NAJWIEKSZY_PLIK {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "plik większy niż 512 MB"));
        }
        #[cfg(feature = "proby")]
        if hamulec::profil_z_ustawien().is_some() {
            let mut hamowany = hamulec::Czytnik::nowy(plik.try_clone()?, &self.plik);
            hamowany.seek(SeekFrom::Start(self.dane.len() as u64))?;
            let ile = hamowany.take(self.ile).read_to_end(&mut self.dane)?;
            return Ok(ile as u64 == self.ile && self.dane.len() as u64 <= self.rozmiar);
        }
        let ile = plik.take(self.ile).read_to_end(&mut self.dane)? as u64;
        // Plik dłuższy niż na liście to już nie ten plik.
        Ok(ile == self.ile && self.dane.len() as u64 <= self.rozmiar)
    }
}

/// Przegląda cały nośnik i oddaje zdjęcia porcjami, żeby ekran nie czekał na koniec.
/// Błąd dotyczy tylko samego nośnika; kłopot z jednym folderem trafia do `Pominiete`.
pub fn czytaj_liste(
    korzen: &Path,
    przerwij: &AtomicBool,
    mut porcja: impl FnMut(Vec<Plik>),
) -> io::Result<Pominiete> {
    if telefon::to_telefon(korzen) {
        return telefon::czytaj_liste(korzen, przerwij, porcja);
    }
    let mut pominiete = Pominiete::default();
    let mut bufor = Vec::new();
    let mut foldery = vec![korzen.to_path_buf()];
    while let Some(folder) = foldery.pop() {
        let wpisy = match std::fs::read_dir(&folder) {
            Ok(wpisy) => wpisy,
            Err(e) if folder == korzen => return Err(e),
            Err(_) => {
                pominiete.foldery += 1;
                continue;
            }
        };
        let mut w_folderze = Folder::default();
        let mut dodaj = |plik| {
            bufor.push(plik);
            if bufor.len() == PORCJA {
                porcja(std::mem::take(&mut bufor));
            }
        };
        for wpis in wpisy {
            if przerwij.load(Ordering::Relaxed) {
                return Ok(pominiete);
            }
            let Ok(wpis) = wpis else {
                pominiete.foldery += 1;
                break;
            };
            // Na Windows te dane są już w wyniku listowania, bez osobnego odczytu pliku.
            let Ok(dane) = wpis.metadata() else { continue };
            let ukryty = FILE_ATTRIBUTE_HIDDEN.0 | FILE_ATTRIBUTE_REPARSE_POINT.0;
            let nazwa = wpis.file_name();
            let nazwa = nazwa.to_string_lossy();
            // Nazwa od kropki: pliki pomocnicze macOS i kosze Androida.
            if dane.file_attributes() & ukryty != 0 || nazwa.starts_with('.') {
                continue;
            }
            if dane.is_dir() {
                if !["$recycle.bin", "system volume information"]
                    .contains(&nazwa.to_lowercase().as_str())
                {
                    foldery.push(wpis.path());
                }
                continue;
            }
            let plik = || Plik {
                sciezka: wpis.path(),
                rozmiar: dane.len(),
                zmieniony: dane.modified().unwrap_or(SystemTime::UNIX_EPOCH),
            };
            w_folderze.przyjmij(&nazwa, Some(dane.len()), plik).into_iter().for_each(&mut dodaj);
        }
        w_folderze.koniec().for_each(&mut dodaj);
    }
    if !bufor.is_empty() {
        porcja(bufor);
    }
    Ok(pominiete)
}

#[cfg(test)]
mod testy {
    use super::*;
    use std::{
        fs,
        sync::{Arc, Mutex, atomic::AtomicUsize},
    };

    #[test]
    fn lista_pomija_smieci_i_surowe_pliki_z_para() {
        let korzen = std::env::temp_dir().join(format!("nosniki-test-{}", std::process::id()));
        let zapisz = |n: &str, t: &[u8]| {
            let p = korzen.join(n);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, t).unwrap();
        };
        for i in 0..1203 {
            zapisz(&format!("DCIM/100/IMG_{i:04}.JPG"), b"x");
        }
        zapisz("Ślub żółć/zdjęcie.jpeg", b"x");
        zapisz("skan.TIF", b"x");
        zapisz("pusty.jpg", b"");
        zapisz("._IMG_0001.JPG", b"x");
        zapisz(".thumbnails/1.jpg", b"x");
        zapisz("$RECYCLE.BIN/2.jpg", b"x");
        zapisz("telefon.HEIC", b"x");
        zapisz("oferta.pdf", b"x");
        // Z pary zostaje sam JPG, a RAW bez pary zostaje.
        zapisz("aparat/IMG_1.CR2", b"x");
        zapisz("aparat/img_1.jpg", b"x");
        zapisz("aparat/IMG_2.CR2", b"x");
        zapisz("film.mp4", b"x");
        zapisz("notatka.txt", b"x");
        let mut porcje = Vec::new();
        let stop = AtomicBool::new(false);
        let pominiete = czytaj_liste(&korzen, &stop, |p| porcje.push(p)).unwrap();
        assert_eq!(porcje.iter().map(Vec::len).collect::<Vec<_>>(), [500, 500, 209]);
        assert_eq!(pominiete, Pominiete::default());
        let surowe = porcje.iter().flatten().filter(|p| p.sciezka.extension() == Some("CR2".as_ref()));
        assert_eq!(surowe.map(|p| nazwa(&p.sciezka)).collect::<Vec<_>>(), ["IMG_2"]);
        assert!(porcje.iter().flatten().all(|p| p.zmieniony > SystemTime::UNIX_EPOCH));
        let stop = AtomicBool::new(true);
        czytaj_liste(&korzen, &stop, |_| panic!("miało być przerwane")).unwrap();
        fs::remove_dir_all(&korzen).unwrap();
        assert!(czytaj_liste(&korzen, &AtomicBool::new(false), |_| {}).is_err());
    }

    #[test]
    fn strony_pdf_maja_wlasne_sciezki() {
        let plik = Path::new(r"E:\Ślub\plan stołów.pdf");
        assert_eq!(strona_pdf(plik, 0), plik);
        assert_eq!(plik_i_strona(plik), (plik, 0));
        let trzecia = strona_pdf(plik, 2);
        assert_eq!(plik_i_strona(&trzecia), (plik, 2));
        assert_eq!((nazwa(plik), nazwa(&trzecia)), ("plan stołów".into(), "Strona 3, plan stołów".into()));
        assert!(to_pdf(plik) && to_pdf(&trzecia) && !to_pdf(Path::new("a.jpg")));
        // Strona otwiera swój plik i zostaje w tym samym folderze.
        assert_eq!(trzecia.parent(), plik.parent());
        let prawdziwy = std::env::temp_dir().join(format!("nosniki-strona-{}.pdf", std::process::id()));
        fs::write(&prawdziwy, b"pdf").unwrap();
        assert_eq!(wczytaj(&strona_pdf(&prawdziwy, 7)).unwrap(), b"pdf");
        assert_eq!(wczytaj_do_druku(&strona_pdf(&prawdziwy, 7), 3).unwrap(), b"pdf");
        fs::remove_file(prawdziwy).unwrap();
    }

    #[test]
    fn kawalkami_wychodzi_ten_sam_plik_i_te_same_bledy() {
        let folder = std::env::temp_dir().join(format!("nosniki-kawalki-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let caly = |plik: &Path, rozmiar| {
            let mut k = Kawalkami::nowy(plik, rozmiar);
            let mut ile = 1;
            loop {
                match k.dalej() {
                    Some(wynik) => return (wynik, ile),
                    None => ile += 1,
                }
            }
        };
        // Także wtedy, gdy plik kończy się dokładnie razem z kawałkiem.
        for rozmiar in [1, 256 << 10, 3_000_001] {
            let (plik, dane) = (folder.join("a.pdf"), (0..rozmiar).map(|i| (i * 7 / 3) as u8).collect::<Vec<_>>());
            fs::write(&plik, &dane).unwrap();
            let (wynik, ile) = caly(&strona_pdf(&plik, 2), rozmiar as u64);
            assert!(wynik.unwrap() == dane);
            assert!(rozmiar < 1 << 20 || ile > 1);
            // Podmieniony nośnik: plik jest dłuższy albo krótszy niż na liście.
            assert_eq!(caly(&plik, rozmiar as u64 + 1).0, Err(BladOdczytu::Nosnik));
            assert_eq!(caly(&plik, rozmiar as u64 - 1).0, Err(BladOdczytu::Nosnik));
        }
        assert_eq!(caly(&folder.join("b.jpg"), 5).0, Err(BladOdczytu::Plik));
        fs::remove_dir_all(&folder).unwrap();
        assert_eq!(caly(&folder.join("a.pdf"), 5).0, Err(BladOdczytu::Nosnik));
    }

    #[test]
    fn kopia_zastepuje_nosnik_dopoki_jest_cala() {
        let folder = std::env::temp_dir().join(format!("nosniki-kopia-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let (zdjecie, kopia) = (folder.join("nośnik").join("plan.pdf"), folder.join("kopia"));
        fs::write(&kopia, b"caly").unwrap();
        zapamietaj_kopie(&strona_pdf(&zdjecie, 1), kopia.clone(), 4);
        // Folderu „nośnik” nie ma, tak jak po odłączeniu.
        assert!(ma_kopie(&zdjecie) && ma_kopie(&strona_pdf(&zdjecie, 4)));
        assert_eq!(wczytaj(&strona_pdf(&zdjecie, 4)).unwrap(), b"caly");
        let mut dane = Vec::new();
        otworz(&zdjecie).unwrap().read_to_end(&mut dane).unwrap();
        assert_eq!((dane.as_slice(), wczytaj_do_druku(&zdjecie, 999)), (b"caly".as_slice(), Ok(b"caly".to_vec())));
        // Uciętej nikt nie dostanie i program znowu pyta o nośnik.
        fs::write(&kopia, b"cal").unwrap();
        assert_eq!(wczytaj_do_druku(&zdjecie, 4), Err(BladOdczytu::Nosnik));
        assert!(!ma_kopie(&zdjecie));
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn dzien_ze_znacznika_czasu() {
        // 24.12.2026 12:00 UTC: ten sam dzień w każdej strefie od -12 do +11 godzin.
        let t = SystemTime::UNIX_EPOCH + Duration::from_secs(1_798_113_600);
        assert_eq!(dzien(t), Some((2026, 12, 24)));
        assert_eq!(dzien(SystemTime::UNIX_EPOCH), None);
    }

    #[test]
    fn dysk_systemowy_nigdy_nie_jest_nosnikiem() {
        let systemowy = std::env::var("SystemDrive").unwrap().to_uppercase();
        assert!(!litery().contains(&systemowy.chars().next().unwrap()));
    }

    /// Udawane dyski: E ma kartę od początku, F jest pusty, G zawiesza się na długo.
    #[test]
    fn wkladanie_wyjmowanie_i_zawieszony_dysk() {
        let karta = |litera: char, numer_seryjny| Nosnik {
            sciezka: format!("{litera}:\\").into(),
            nazwa: String::new(),
            rodzaj: Rodzaj::Wymienny,
            numer_seryjny,
            pojemnosc: 1,
        };
        let stan = Arc::new(Mutex::new(BTreeMap::from([('E', Some(karta('E', 1))), ('F', None), ('G', None)])));
        let (nadaj, zmiany) = mpsc::channel();
        let (do_liter, do_sprawdzania) = (stan.clone(), stan.clone());
        let sprawdzenia_f = Arc::new(AtomicUsize::new(0));
        let licznik = sprawdzenia_f.clone();
        thread::spawn(move || {
            obserwuj_miejsca(
                move || do_liter.lock().unwrap().keys().copied().collect(),
                move |litera| {
                    if litera == 'G' {
                        thread::sleep(Duration::from_secs(60));
                    }
                    if litera == 'F' {
                        licznik.fetch_add(1, Ordering::SeqCst);
                    }
                    let karta = do_sprawdzania.lock().unwrap().get(&litera).cloned().flatten();
                    karta.map_or(Stan::Pusty, Stan::Gotowy)
                },
                Duration::from_millis(20),
                move |z: Zmiana| nadaj.send((z.nosniki, z.wlozony)).is_ok(),
            )
        });
        let nastepna = || zmiany.recv_timeout(Duration::from_secs(5)).unwrap();
        // Karta zastana przy starcie jest na liście, ale nie zaczyna zlecenia.
        assert_eq!(nastepna(), (vec![karta('E', 1)], None));
        // Drugie sprawdzenie F zaczyna się dopiero po przyjęciu wyniku pierwszego. Wcześniej
        // włożona karta byłaby słusznie uznana za zastaną.
        while sprawdzenia_f.load(Ordering::SeqCst) < 2 {
            thread::sleep(Duration::from_millis(1));
        }
        // Włożona do pustego gniazda, mimo że G wciąż nie odpowiada.
        stan.lock().unwrap().insert('F', Some(karta('F', 2)));
        assert_eq!(nastepna(), (vec![karta('E', 1), karta('F', 2)], Some(karta('F', 2))));
        // Podmieniona karta pod tą samą literą.
        stan.lock().unwrap().insert('E', Some(karta('E', 3)));
        assert_eq!(nastepna(), (vec![karta('E', 3), karta('F', 2)], Some(karta('E', 3))));
        // Pendrive z nową literą, potem wyjęty razem z nią.
        stan.lock().unwrap().insert('H', Some(karta('H', 4)));
        assert_eq!(nastepna().1, Some(karta('H', 4)));
        stan.lock().unwrap().remove(&'H');
        assert_eq!(nastepna(), (vec![karta('E', 3), karta('F', 2)], None));
        // Ten sam nośnik podał inny rozmiar: to nie jest zmiana.
        stan.lock().unwrap().insert('F', Some(Nosnik { pojemnosc: 2, ..karta('F', 2) }));
        assert!(zmiany.recv_timeout(Duration::from_millis(200)).is_err());
        stan.lock().unwrap().insert('F', None);
        assert_eq!(nastepna(), (vec![karta('E', 3)], None));
        assert!(zmiany.recv_timeout(Duration::from_millis(200)).is_err());
    }

    #[test]
    fn odblokowany_telefon_liczy_sie_jako_wlozony() {
        let telefon = Nosnik {
            sciezka: "telefon:\\a".into(),
            nazwa: "Telefon".into(),
            rodzaj: Rodzaj::Telefon,
            numer_seryjny: 5,
            pojemnosc: 1,
        };
        let stan = Arc::new(Mutex::new(Some(Stan::Czeka("Telefon".into()))));
        let (jest, sprawdzany) = (stan.clone(), stan.clone());
        let (nadaj, zmiany) = mpsc::channel();
        thread::spawn(move || {
            obserwuj_miejsca(
                move || jest.lock().unwrap().iter().map(|_| 'T').collect(),
                move |_| sprawdzany.lock().unwrap().clone().unwrap_or(Stan::Pusty),
                Duration::from_millis(20),
                move |z: Zmiana| nadaj.send((z.nosniki, z.czekaja, z.wlozony)).is_ok(),
            )
        });
        let nastepna = || zmiany.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(nastepna(), (vec![], vec!["Telefon".into()], None));
        *stan.lock().unwrap() = Some(Stan::Gotowy(telefon.clone()));
        assert_eq!(nastepna(), (vec![telefon.clone()], vec![], Some(telefon)));
        *stan.lock().unwrap() = None;
        assert_eq!(nastepna(), (vec![], vec![], None));
    }
}
