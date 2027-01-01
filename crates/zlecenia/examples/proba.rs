//! Zlecenia do próby bez maszyny i bez druku. Uruchamia to `proba-wysylania.ps1`.
//! Użycie: `proba <folder danych> <folder ze zdjęciami A, B i C> <ile zdjęć w dużym zleceniu>`

use obraz::Odbitka;
use rdzen::{
    kadr::{
        Kadr,
        Kadrowanie::{self, Cale, Pelny, Wytnij},
    },
    obrobka::Obrobka,
    produkty,
};
use std::{
    error::Error,
    fs,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
    time::Instant,
};
use zlecenia::{Pozycja, Wysylka};

fn main() -> Result<(), Box<dyn Error>> {
    let argumenty: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let [dane, zdjecia, ile] = &argumenty[..] else { return Err("proba <dane> <zdjęcia> <ile>".into()) };
    let ile: usize = ile.to_string_lossy().parse()?;
    let czytaj = |nazwa: &str| fs::read_to_string(Path::new("konfiguracja").join(nazwa));
    let produkty = produkty::wczytaj(&czytaj("produkty-spc.csv")?, &czytaj("kanaly.csv")?)?;

    let nosnik = dane.join("nośnik & próba");
    fs::create_dir_all(&nosnik)?;
    let plik = |nazwa: &str| {
        let cel = nosnik.join(nazwa);
        fs::copy(zdjecia.join(nazwa), &cel).map(|_| cel)
    };
    let (a, b, c) = (plik("A-tylko-wybierz.jpg")?, plik("B-przesun-ramke.jpg")?, plik("C-pionowe-tylko-wybierz.jpg")?);
    let pozycja = |plik: &Path, kanal: u16, sztuki, kadr: Kadrowanie| -> Result<Pozycja, Box<dyn Error>> {
        let m = fs::metadata(plik)?;
        let p = produkty.iter().find(|p| p.kanal == kanal).ok_or(format!("nie ma kanału {kanal}"))?;
        let (dluzszy, krotszy) = p.piksele();
        Ok(Pozycja {
            plik: plik.into(),
            rozmiar: m.len(),
            zmieniony: m.modified()?,
            kanal,
            tiraz: p.tiraz,
            odbitka: Odbitka { dluzszy, krotszy, jakosc: p.jakosc_jpg },
            sztuki,
            kadr,
            obrobka: Obrobka::default(),
        })
    };
    let obrobione = |p: Pozycja, kat, poziomo, pionowo| Pozycja { obrobka: Obrobka { kat, poziomo, pionowo }, ..p };
    // Tak samo kadrowane było zdjęcie B w wydrukowanym zleceniu 654.
    let kadr = Wytnij(Kadr { x: 0.0, y: 0.0, szer: 1.0, wys: 2632.0 / 3000.0 });
    let pionowo = produkty.iter().find(|p| p.kanal == 203).ok_or("nie ma kanału 203")?.proporcja(false);
    let pasek = Kadr { x: 0.1, y: 0.4, szer: 0.8, wys: 0.25 };
    let duze = (0..ile).map(|i| {
        // Osobne pliki dla programu, a na dysku jedno zdjęcie.
        let cel = nosnik.join(format!("duże {i}.jpg"));
        fs::hard_link([&a, &b, &c][i % 3], &cel)?;
        pozycja(&cel, [203, 204][i % 2], 1 + (i as u32 % 3), Cale)
    });
    let zlecenia = [
        vec![pozycja(&a, 203, 1, Cale)?, pozycja(&b, 203, 2, kadr)?, pozycja(&c, 203, 1, Cale)?],
        // Pionowa ramka na poziomym zdjęciu i całe zdjęcia z białymi paskami, na końcu na
        // przestawionej kartce.
        vec![
            pozycja(&a, 203, 1, Wytnij(Kadr::domyslny(4.0 / 3.0, pionowo)))?,
            pozycja(&b, 203, 1, Pelny { w_poprzek: false, kadr: None })?,
            pozycja(&c, 203, 1, Pelny { w_poprzek: true, kadr: None })?,
        ],
        // Obrót suwakiem z ramką papieru i z białymi rogami, odbicia, kadr bez proporcji.
        vec![
            obrobione(pozycja(&a, 203, 1, Cale)?, 12.5, false, false),
            obrobione(pozycja(&b, 203, 1, Pelny { w_poprzek: false, kadr: None })?, -20.0, false, false),
            obrobione(pozycja(&c, 203, 1, Cale)?, 0.0, true, true),
            obrobione(pozycja(&a, 203, 1, Pelny { w_poprzek: false, kadr: Some(pasek) })?, 5.0, true, false),
        ],
        // Każdy sprzedawany kanał raz, także 080 z zerem z przodu.
        produkty.iter().map(|p| pozycja(&a, p.kanal, 999, Cale)).collect::<Result<_, _>>()?,
        duze.collect::<Result<Vec<_>, _>>()?,
    ];

    let wysylka = Wysylka::otworz(dane)?.ok_or("brak konta i licznika")?;
    for pozycje in zlecenia.iter().filter(|z| !z.is_empty()) {
        let start = Instant::now();
        let numer = wysylka.wyslij(pozycje, &AtomicBool::new(false), |_| ()).map_err(|e| format!("{e:?}"))?;
        println!("Zapisano zlecenie {numer:03}: pozycji {}, czas {:.1} s", pozycje.len(), start.elapsed().as_secs_f32());
    }
    Ok(())
}
