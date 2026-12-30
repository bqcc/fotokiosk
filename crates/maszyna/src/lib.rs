//! Rozmowa z serwerem maszyny Noritsu, zamiast programu `PBIntercom.exe` z SPC.
//!
//! To maszyna łączy się z kioskiem, pyta o zlecenia i sama pobiera pliki. Obsługujemy tylko
//! pytania potrzebne do odbioru odbitek. Kasowania zdjęć i podmiany programu przez sieć,
//! które ma `PBIntercom`, tu celowo nie ma.

mod protokol;
mod serwer;

pub use serwer::Serwer;
