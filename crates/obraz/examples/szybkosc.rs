//! Ile trwa odczyt zdjęć: cargo run --release -p obraz --example szybkosc -- <plik albo folder>…
//! Dla każdego pliku: miniatura, kształt, podgląd 512 pikseli i odbitka 10x15.

use obraz::Odbitka;
use rdzen::{kadr::Kadrowanie, obrobka::Obrobka};
use std::{fs::File, path::PathBuf, sync::Arc, time::Instant};

fn ms<T>(praca: impl Fn() -> T) -> (T, f64) {
    // Najkrótszy z trzech, żeby nie mierzyć tego, co robi w tym czasie reszta komputera.
    let razy: Vec<_> = (0..3)
        .map(|_| {
            let start = Instant::now();
            (praca(), start.elapsed().as_secs_f64() * 1000.0)
        })
        .collect();
    razy.into_iter().min_by(|a, b| a.1.total_cmp(&b.1)).unwrap()
}

fn main() {
    let mut pliki = Vec::new();
    for p in std::env::args().skip(1).map(PathBuf::from) {
        if p.is_dir() {
            pliki.extend(std::fs::read_dir(p).unwrap().map(|p| p.unwrap().path()));
        } else {
            pliki.push(p);
        }
    }
    pliki.sort();
    for p in pliki {
        let dane = Arc::new(std::fs::read(&p).unwrap());
        let opis = |wynik: Result<(u32, u32), obraz::Blad>| match wynik {
            Ok((s, w)) => format!("{s}x{w}"),
            Err(e) => e.to_string(),
        };
        print!("{} {} KB", p.file_name().unwrap().to_string_lossy(), dane.len() / 1024);
        let (m, czas) = ms(|| obraz::szybki(File::open(&p).unwrap()));
        print!(" | miniatura {} {czas:.1} ms", opis(m.map(|m| m.map_or((0, 0), |m| (m.szer, m.wys)))));
        let (k, czas) = ms(|| obraz::proporcja(File::open(&p).unwrap()));
        print!(" | kształt {:.3} {czas:.1} ms", k.ok().flatten().unwrap_or(0.0));
        let (d, czas) = ms(|| obraz::dokladny(dane.clone(), 0, 512));
        print!(" | podgląd {} {czas:.1} ms", opis(d.map(|d| (d.szer, d.wys))));
        if obraz::wystarczy_kawalek(&p) {
            let (d, czas) = ms(|| obraz::z_kawalka(File::open(&p).unwrap(), 512));
            print!(" | z kawałka {} {czas:.1} ms", opis(d.map(|d| d.map_or((0, 0), |d| (d.szer, d.wys)))));
        }
        let o10x15 = Odbitka { dluzszy: 1915, krotszy: 1260, jakosc: 90 };
        let (w, czas) = ms(|| obraz::do_druku(&dane, 0, Kadrowanie::Cale, Obrobka::default(), o10x15));
        println!(" | odbitka {} {czas:.1} ms", opis(w.map(|w| (w.szer, w.wys))));
    }
}
