//! Wolny nośnik na niby, tylko do prób (`--features proby`). Zmienna `FOTOKIOSK_HAMULEC` wybiera
//! [`PROFILE`], a bez niej nic nie jest spowolnione.
//!
//! Nośnik robi jedną rzecz naraz i traci czas na każdym skoku do innego pliku, tak jak pendrive i
//! karta. Dlatego kilka odczytów naraz nie jest szybszych niż jeden po drugim.

use std::{
    collections::HashSet,
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{
        Mutex, OnceLock, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

pub struct Profil {
    pub nazwa: &'static str,
    /// Przejście do innego pliku albo w inne miejsce.
    skok: Duration,
    bajty_na_s: u64,
    /// Całego pliku nie da się przerwać w połowie.
    pub telefon: bool,
}

const fn profil(nazwa: &'static str, skok_us: u64, mb_na_s: u64, telefon: bool) -> Profil {
    Profil { nazwa, skok: Duration::from_micros(skok_us), bajty_na_s: mb_na_s * 1_000_000, telefon }
}

/// `telefon` ma czasy zmierzone na Xiaomi: 7 ms na początek zdjęcia, 0,15 s na całe.
pub const PROFILE: [Profil; 4] = [
    profil("wolny", 15_000, 4, false),
    profil("usb2", 2_000, 20, false),
    profil("usb3", 500, 100, false),
    profil("telefon", 5_000, 28, true),
];

/// Dysk HDD kiosku: zapis i potwierdzenie, że dane naprawdę na nim są.
const ZAPIS: Profil = profil("dysk kiosku", 30_000, 80, false);

pub fn profil_z_ustawien() -> Option<&'static Profil> {
    static WYBRANY: OnceLock<Option<&'static Profil>> = OnceLock::new();
    *WYBRANY.get_or_init(|| {
        let nazwa = std::env::var("FOTOKIOSK_HAMULEC").ok()?;
        Some(PROFILE.iter().find(|p| p.nazwa == nazwa).expect("FOTOKIOSK_HAMULEC: nieznana nazwa"))
    })
}

/// Do kiedy nośnik jest zajęty i gdzie skończył czytać.
static NOSNIK: Mutex<Option<(Instant, PathBuf, u64)>> = Mutex::new(None);

static PRZECZYTANE: AtomicU64 = AtomicU64::new(0);

/// Ile bajtów nośnik oddał od początku.
pub fn przeczytane() -> u64 {
    PRZECZYTANE.load(Ordering::Relaxed)
}

fn czytaj(p: &Profil, plik: &Path, od: u64, ile: u64) {
    PRZECZYTANE.fetch_add(ile, Ordering::Relaxed);
    let koniec = {
        let mut nosnik = NOSNIK.lock().unwrap_or_else(PoisonError::into_inner);
        let teraz = Instant::now();
        let (wolny_od, dalej) = match &*nosnik {
            Some((do_kiedy, ostatni, miejsce)) => ((*do_kiedy).max(teraz), ostatni == plik && *miejsce == od),
            None => (teraz, false),
        };
        let trwa = Duration::from_secs_f64(ile as f64 / p.bajty_na_s as f64);
        let koniec = wolny_od + trwa + if dalej { Duration::ZERO } else { p.skok };
        *nosnik = Some((koniec, plik.into(), od + ile));
        koniec
    };
    thread::sleep(koniec.saturating_duration_since(Instant::now()));
}

pub fn caly_plik(plik: &Path, ile: u64) {
    if let Some(p) = profil_z_ustawien() {
        czytaj(p, plik, 0, ile);
    }
}

pub fn zapis(ile: u64) {
    if profil_z_ustawien().is_some() {
        thread::sleep(ZAPIS.skok + Duration::from_secs_f64(ile as f64 / ZAPIS.bajty_na_s as f64));
    }
}

/// Plik, z którego każde 64 KB kosztuje tyle, ile na wolnym nośniku.
pub struct Czytnik {
    plik: File,
    sciezka: PathBuf,
    miejsce: u64,
    wczytane: HashSet<u64>,
}

const BLOK: u64 = 64 << 10;

impl Czytnik {
    pub fn nowy(plik: File, sciezka: &Path) -> Self {
        Self { plik, sciezka: sciezka.into(), miejsce: 0, wczytane: HashSet::new() }
    }
}

impl Read for Czytnik {
    fn read(&mut self, bufor: &mut [u8]) -> io::Result<usize> {
        let ile = self.plik.read(bufor)?;
        if let Some(p) = profil_z_ustawien().filter(|_| ile > 0) {
            let bloki = self.miejsce / BLOK..=(self.miejsce + ile as u64 - 1) / BLOK;
            let nowe: Vec<_> = bloki.filter(|&b| self.wczytane.insert(b)).collect();
            if let Some(&pierwszy) = nowe.first() {
                czytaj(p, &self.sciezka, pierwszy * BLOK, nowe.len() as u64 * BLOK);
            }
        }
        self.miejsce += ile as u64;
        Ok(ile)
    }
}

impl Seek for Czytnik {
    fn seek(&mut self, dokad: SeekFrom) -> io::Result<u64> {
        self.miejsce = self.plik.seek(dokad)?;
        Ok(self.miejsce)
    }
}
