//! Zlecenia dla maszyny: przygotowanie zdjęć, numer, `order.xml` i foldery na dysku.
//!
//! Układ folderów, licznik i `konto.dat` są takie same jak w module C# z paczki, więc
//! w razie awarii zlecenia może wydawać także on. Program niczego nie wysyła przez sieć:
//! zapisuje zlecenie w folderze `Gotowe`, a resztę robi `kiosk-serwer`.

mod konto;
mod licznik;
mod magazyn;
mod pliki;
mod wysylka;

pub use konto::{Linia, Szablon};
pub use licznik::Licznik;
pub use magazyn::{Magazyn, Zlecenie};
pub use pliki::Dziennik;
pub use wysylka::{Blad, Pozycja, Wysylka};

use std::path::{Path, PathBuf};

/// Pliki, które przygotowuje się raz, przy uruchamianiu kiosku.
pub fn plik_konta(dane: &Path) -> PathBuf {
    dane.join("konto.dat")
}

pub fn plik_licznika(dane: &Path) -> PathBuf {
    dane.join("licznik.txt")
}

/// Nazwa folderu zlecenia. Czwarta cyfra zostaje zerem: serwer maszyny wpisuje tam numer części.
pub fn nazwa(numer: u16) -> String {
    format!("o0100{numer:03}")
}

#[cfg(test)]
fn folder_testowy(nazwa: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("fotokiosk-{nazwa}-{}", std::process::id()));
    _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}
