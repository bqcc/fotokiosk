//! Sprawdza podłączony telefon tak, jak widzi go kiosk: czy jest gotowy, ile ma zdjęć i jak
//! szybko je oddaje. Niczego nie zapisuje i nie wypisuje nazw plików.
//!
//! cargo run --release -p nosniki --example telefon
//!
//! Liczba na końcu (`-- 2000`) mówi, ile zdjęć przeczytać. Bez niej 60.

use nosniki::{Nosnik, Rodzaj, Zmiana};
use std::{
    collections::BTreeMap,
    io::Read,
    sync::{atomic::AtomicBool, mpsc},
    time::{Duration, Instant},
};

fn main() {
    let ile_czytac = std::env::args().nth(1).and_then(|n| n.parse().ok()).unwrap_or(60).max(1);
    let (nadaj, zmiany) = mpsc::channel();
    let start = Instant::now();
    nosniki::obserwuj(move |z| nadaj.send(z).is_ok());
    println!("Szukam telefonu przez 60 sekund…");
    let telefon = loop {
        let Ok(Zmiana { nosniki, czekaja, .. }) = zmiany.recv_timeout(Duration::from_secs(60)) else {
            return println!("Nie ma telefonu.");
        };
        if !czekaja.is_empty() {
            println!("Podłączony, ale nie pokazuje zdjęć: {czekaja:?}. Odblokuj go.");
        }
        if let Some(n) = nosniki.into_iter().find(|n| n.rodzaj == Rodzaj::Telefon) {
            break n;
        }
    };
    println!("Gotowy po {:.1?}: {}, {} GB", start.elapsed(), telefon.nazwa, telefon.pojemnosc / 1_000_000_000);
    sprawdz(&telefon, ile_czytac);
}

fn sprawdz(telefon: &Nosnik, ile_czytac: usize) {
    let start = Instant::now();
    let mut pliki = Vec::new();
    let wynik = nosniki::czytaj_liste(&telefon.sciezka, &AtomicBool::new(false), |porcja| {
        pliki.extend(porcja);
        println!("  {:>6} zdjęć po {:.1?}", pliki.len(), start.elapsed());
    });
    println!("Cała lista po {:.1?}: {wynik:?}", start.elapsed());

    let bez_daty = pliki.iter().filter(|p| nosniki::dzien(p.zmieniony).is_none()).count();
    let mut rodzaje = BTreeMap::<String, usize>::new();
    for p in &pliki {
        let rodzaj = p.sciezka.extension().unwrap_or_default().to_string_lossy().to_lowercase();
        *rodzaje.entry(rodzaj).or_default() += 1;
    }
    println!("Rodzaje: {rodzaje:?}, bez daty: {bez_daty}, bez rozmiaru: {}", pliki.iter().filter(|p| p.rozmiar == 0).count());

    // Zdjęcia z całej listy, od największego.
    pliki.sort_by_key(|p| std::cmp::Reverse(p.rozmiar));
    let co_ktore: Vec<_> = pliki.iter().step_by(pliki.len().div_ceil(ile_czytac).max(1)).collect();
    let (mut poczatki, mut cale, mut bajty, mut zle) = (Duration::ZERO, Duration::ZERO, 0, 0);
    let mut przeczytane = Vec::new();
    for p in &co_ktore {
        let start = Instant::now();
        let mut poczatek = vec![0; 64 << 10];
        let ile = nosniki::otworz(&p.sciezka).and_then(|mut c| c.read(&mut poczatek));
        poczatki += start.elapsed();
        przeczytane.push((ile, poczatek));
    }
    for (p, (ile, poczatek)) in co_ktore.iter().zip(przeczytane) {
        let start = Instant::now();
        let caly = nosniki::wczytaj_do_druku(&p.sciezka, p.rozmiar);
        cale += start.elapsed();
        match (ile, caly) {
            (Ok(ile), Ok(caly)) if caly.starts_with(&poczatek[..ile]) => bajty += caly.len(),
            (ile, caly) => {
                zle += 1;
                println!("  kłopot: początek {ile:?}, cały {:?}", caly.map(|c| c.len()));
            }
        }
    }
    let ile = co_ktore.len().max(1) as u32;
    println!(
        "Odczyt {ile} zdjęć: początek średnio {:.1?}, cały plik średnio {:.1?}, {:.0} MB/s, złych: {zle}",
        poczatki / ile,
        cale / ile,
        bajty as f64 / 1e6 / cale.as_secs_f64()
    );
}
