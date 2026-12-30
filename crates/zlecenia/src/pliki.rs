//! Zapis, który przeżyje antywirusa i nagłe wyłączenie prądu, oraz dziennik.

use jiff::Zoned;
use std::{
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    thread::sleep,
    time::{Duration, Instant},
};

/// Powtarza operację, gdy plik jest chwilowo zajęty. Antywirus sprawdza każdy świeżo zapisany.
pub fn powtarzaj<T>(limit: Duration, mut operacja: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    // Brak dostępu, plik używany, plik zablokowany, folder jeszcze niepusty.
    let zajety = |e: &io::Error| matches!(e.raw_os_error(), Some(5 | 32 | 33 | 145));
    let koniec = Instant::now() + limit;
    loop {
        match operacja() {
            Err(e) if zajety(&e) && Instant::now() < koniec => sleep(Duration::from_millis(100)),
            wynik => return wynik,
        }
    }
}

/// Nowy plik, na pewno zapisany na dysku, a nie tylko w pamięci Windows.
pub fn zapisz_na_dysk(plik: &Path, dane: &[u8]) -> io::Result<()> {
    let mut plik = File::create(plik)?;
    plik.write_all(dane)?;
    plik.sync_all()
}

/// Podmienia plik tak, że po awarii zostaje stara albo nowa wersja, nigdy połowa.
/// Stara zostaje obok, z dopiskiem `.poprzedni`.
pub fn podmien(plik: &Path, dane: &[u8]) -> io::Result<()> {
    let nowy = z_dopiskiem(plik, ".nowy");
    zapisz_na_dysk(&nowy, dane)?;
    if plik.exists() {
        fs::copy(plik, z_dopiskiem(plik, ".poprzedni"))?;
    }
    powtarzaj(Duration::from_secs(5), || fs::rename(&nowy, plik))
}

pub fn z_dopiskiem(plik: &Path, dopisek: &str) -> PathBuf {
    let mut nazwa = plik.as_os_str().to_owned();
    nazwa.push(dopisek);
    nazwa.into()
}

/// Co się działo ze zleceniami, jeden plik na dzień. Bez danych klientów i nazw ich zdjęć.
#[derive(Clone, Default)]
pub struct Dziennik {
    folder: Option<PathBuf>,
    na_ekran: bool,
}

impl Dziennik {
    pub fn nowy(dane: &Path, na_ekran: bool) -> Self {
        let folder = dane.join("Dziennik");
        _ = fs::create_dir_all(&folder);
        Self { folder: Some(folder), na_ekran }
    }

    pub fn zapisz(&self, tresc: impl AsRef<str>) {
        let teraz = Zoned::now();
        let tresc = tresc.as_ref().replace(['\r', '\n'], " ");
        let wiersz = format!("{} {tresc}\r\n", teraz.strftime("%Y-%m-%d %H:%M:%S%.3f"));
        if self.na_ekran {
            print!("{wiersz}");
        }
        let Some(folder) = &self.folder else { return };
        // Dziennik nie może zatrzymać zleceń, np. gdy ktoś otworzył plik.
        let plik = folder.join(teraz.strftime("wysylanie-%Y-%m-%d.log").to_string());
        let plik = File::options().create(true).append(true).open(plik);
        _ = plik.and_then(|mut p| p.write_all(wiersz.as_bytes()));
    }
}
