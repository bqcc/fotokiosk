//! Zdjęcia, które program ma już na własnym dysku. Kto otwiera zdjęcie z nośnika, dostaje jego
//! kopię, więc podglądy i druk działają także po odłączeniu nośnika. Kopie robi `kiosk`, tu jest
//! tylko spis, gdzie która leży.

use crate::plik_i_strona;
use std::{
    collections::HashMap,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    sync::{PoisonError, RwLock},
};

#[derive(Clone)]
struct Kopia {
    plik: PathBuf,
    rozmiar: u64,
}

/// Ścieżka na nośniku -> kopia. Strony PDF mają jedną, wspólną.
static KOPIE: RwLock<Option<HashMap<PathBuf, Kopia>>> = RwLock::new(None);

/// `rozmiar`: tyle bajtów ma mieć kopia. Inna jest uszkodzona i nikt jej nie dostanie.
pub fn zapamietaj_kopie(zdjecie: &Path, kopia: PathBuf, rozmiar: u64) {
    let mut kopie = KOPIE.write().unwrap_or_else(PoisonError::into_inner);
    kopie.get_or_insert_default().insert(plik_i_strona(zdjecie).0.into(), Kopia { plik: kopia, rozmiar });
}

/// Koniec zlecenia albo nośnik wrócił pod inną literą.
pub fn zapomnij_kopie() {
    *KOPIE.write().unwrap_or_else(PoisonError::into_inner) = None;
}

/// Czy to zdjęcie da się wydrukować bez nośnika.
pub fn ma_kopie(zdjecie: &Path) -> bool {
    znajdz(plik_i_strona(zdjecie).0).is_some()
}

fn znajdz(plik: &Path) -> Option<Kopia> {
    KOPIE.read().unwrap_or_else(PoisonError::into_inner).as_ref()?.get(plik).cloned()
}

/// `None`: nie ma kopii albo jest zła, więc trzeba czytać z nośnika.
pub(crate) fn otworz(plik: &Path) -> Option<File> {
    let kopia = znajdz(plik)?;
    let otwarta = File::open(&kopia.plik).ok().filter(|p| p.metadata().is_ok_and(|m| m.len() == kopia.rozmiar));
    if otwarta.is_none()
        && let Some(kopie) = KOPIE.write().unwrap_or_else(PoisonError::into_inner).as_mut()
    {
        kopie.remove(plik);
    }
    otwarta
}

pub(crate) fn wczytaj(plik: &Path) -> Option<Vec<u8>> {
    let mut dane = Vec::new();
    otworz(plik)?.read_to_end(&mut dane).ok()?;
    Some(dane)
}
