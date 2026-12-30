//! Tworzy zdjęcia do prób: cargo run --release -p obraz --example zdjecia_probne -- <folder> <ile>
//! Robi 60 różnych plików, a resztę jako dowiązania, więc 5000 zdjęć zajmuje tyle co 60.

use std::{
    fs,
    path::Path,
    time::{Duration, SystemTime},
};

const ROZNYCH: usize = 60;

/// Numer zdjęcia cyframi z siedmiu kresek, żeby było widać, co jest na ekranie.
fn cyfra(numer: usize, x: f32, y: f32) -> bool {
    let cyfry = [0x77, 0x24, 0x5D, 0x6D, 0x2E, 0x6B, 0x7B, 0x25, 0x7F, 0x6F];
    let (kolumna, dx) = ((x / 0.14).floor(), x % 0.14 / 0.14);
    if !(0.0..2.0).contains(&kolumna) || !(0.0..0.4).contains(&y) || x < 0.0 {
        return false;
    }
    let c = if kolumna == 0.0 { numer / 10 % 10 } else { numer % 10 };
    let maska = cyfry[c];
    let (dy, g) = (y / 0.4, 0.09);
    let (lewo, prawo) = ((0.1..0.28).contains(&dx), (0.62..0.8).contains(&dx));
    let poziom = (0.1..0.8).contains(&dx);
    [
        poziom && dy < g,
        lewo && dy < 0.5,
        prawo && dy < 0.5,
        poziom && (dy - 0.5).abs() < g / 2.0,
        lewo && dy >= 0.5,
        prawo && dy >= 0.5,
        poziom && dy > 1.0 - g,
    ]
    .iter()
    .enumerate()
    .any(|(i, &jest)| jest && maska & (1 << i) != 0)
}

fn rysuj(numer: usize, szer: usize, wys: usize, na_bok: bool, szum: u32) -> Vec<u8> {
    let odcien = numer as f32 / ROZNYCH as f32 * std::f32::consts::TAU;
    let mut los = 7u32 + numer as u32;
    let mut rgb = Vec::with_capacity(szer * wys * 3);
    for y in 0..wys {
        for x in 0..szer {
            // Zdjęcie pionowe zapisane na bok, tak jak robią to telefony.
            let (u, v, prop) = if na_bok {
                (1.0 - y as f32 / wys as f32, x as f32 / szer as f32, wys as f32 / szer as f32)
            } else {
                (x as f32 / szer as f32, y as f32 / wys as f32, szer as f32 / wys as f32)
            };
            los = los.wrapping_mul(1664525).wrapping_add(1013904223);
            let ziarno = ((los >> 24) * szum / 255) as f32 - szum as f32 / 2.0;
            let kolo = ((u - 0.5) * prop).hypot(v - 0.5);
            let brzeg = u.min(1.0 - u) * prop < 0.02 || v.min(1.0 - v) < 0.02;
            let kolor = if brzeg {
                [230.0, 40.0, 40.0]
            } else if cyfra(numer, (u - 0.5) * prop + 0.14, v - 0.3) {
                [255.0; 3]
            } else {
                let k = |f: f32| 110.0 + 70.0 * (odcien + f + u * 1.5).sin() - 60.0 * v + if kolo < 0.35 { 25.0 } else { 0.0 };
                [k(0.0), k(2.1), k(4.2)]
            };
            rgb.extend(kolor.map(|c| (c + ziarno).clamp(0.0, 255.0) as u8));
        }
    }
    rgb
}

fn jpg(rgb: &[u8], szer: usize, wys: usize, jakosc: i32) -> Vec<u8> {
    let obraz = turbojpeg::Image { pixels: rgb, width: szer, pitch: szer * 3, height: wys, format: turbojpeg::PixelFormat::RGB };
    turbojpeg::compress(obraz, jakosc, turbojpeg::Subsamp::Sub2x2).unwrap().to_vec()
}

fn z_exif(jpg: &[u8], obrot: u8, miniatura: &[u8]) -> Vec<u8> {
    let mut t = b"MM\0*\0\0\0\x08".to_vec();
    t.extend([0, 1, 1, 0x12, 0, 3, 0, 0, 0, 1, 0, obrot, 0, 0, 0, 0, 0, 26]);
    t.extend([0, 2, 2, 1, 0, 4, 0, 0, 0, 1, 0, 0, 0, 56, 2, 2, 0, 4, 0, 0, 0, 1]);
    t.extend((miniatura.len() as u32).to_be_bytes());
    t.extend([0; 4]);
    t.extend(miniatura);
    let mut wynik = vec![0xFF, 0xD8, 0xFF, 0xE1];
    wynik.extend((t.len() as u16 + 8).to_be_bytes());
    wynik.extend(b"Exif\0\0");
    wynik.extend(t);
    wynik.extend(&jpg[2..]);
    wynik
}

fn zdjecie(numer: usize) -> (Vec<u8>, &'static str) {
    match numer % 10 {
        // Uszkodzone: tylko początek pliku.
        9 if numer == 59 => (b"\xFF\xD8\xFF\xE0zepsute".to_vec(), "jpg"),
        9 => {
            let rgb = rysuj(numer, 1600, 1100, false, 6);
            let mut png = std::io::Cursor::new(Vec::new());
            image::RgbImage::from_raw(1600, 1100, rgb).unwrap().write_to(&mut png, image::ImageFormat::Png).unwrap();
            (png.into_inner(), "png")
        }
        // Z komunikatora: małe, bez EXIF.
        7 | 8 => (jpg(&rysuj(numer, 1200, 1600, false, 10), 1200, 1600, 80), "jpg"),
        n => {
            let (szer, wys, na_bok) = match n {
                0..=2 => (4000, 3000, false),
                3..=4 => (4000, 3000, true),
                _ => (6000, 4000, false),
            };
            let duze = jpg(&rysuj(numer, szer, wys, na_bok, 26), szer, wys, 92);
            let mini = jpg(&rysuj(numer, 160, 160 * wys / szer, na_bok, 0), 160, 160 * wys / szer, 75);
            (z_exif(&duze, if na_bok { 6 } else { 1 }, &mini), "jpg")
        }
    }
}

fn main() {
    let argumenty: Vec<_> = std::env::args().collect();
    let [_, folder, ile] = &argumenty[..] else { panic!("podaj folder i liczbę zdjęć") };
    let (folder, ile) = (Path::new(folder), ile.parse::<usize>().unwrap());
    let dzis = SystemTime::now();
    let sciezka = |i: usize, koncowka: &str| {
        folder.join(format!("DCIM/{}", 100 + i / 500)).join(format!("IMG_{i:05}.{koncowka}"))
    };
    let koncowki: Vec<_> = std::thread::scope(|s| {
        let watki: Vec<_> = (0..ROZNYCH.min(ile))
            .map(|i| {
                s.spawn(move || {
                    let (dane, koncowka) = zdjecie(i);
                    let plik = sciezka(i, koncowka);
                    fs::create_dir_all(plik.parent().unwrap()).unwrap();
                    fs::write(&plik, dane).unwrap();
                    let czas = dzis - Duration::from_secs(86_400 * 3 * i as u64);
                    fs::File::options().write(true).open(&plik).unwrap().set_modified(czas).unwrap();
                    koncowka
                })
            })
            .collect();
        watki.into_iter().map(|w| w.join().unwrap()).collect()
    });
    for i in ROZNYCH..ile {
        let koncowka = koncowki[i % ROZNYCH];
        let cel = sciezka(i, koncowka);
        fs::create_dir_all(cel.parent().unwrap()).unwrap();
        fs::hard_link(sciezka(i % ROZNYCH, koncowka), cel).unwrap();
    }
    println!("{ile} zdjęć w {}", folder.display());
}
