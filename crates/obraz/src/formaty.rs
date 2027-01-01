//! Testy wszystkich formatów poza JPG i PNG. Pliki w `testy/` mają ćwiartki w kolorach
//! [`CWIARTKI`], tak jak widzi je klient.

use crate::{druk::testy::CWIARTKI, testy::jpg, *};
use rdzen::{
    kadr::{Kadr, Kadrowanie},
    obrobka::Obrobka,
};
use turbojpeg::PixelFormat;

const O10X15: Odbitka = Odbitka { dluzszy: 1915, krotszy: 1260, jakosc: 95 };

fn plik(nazwa: &str) -> Arc<Vec<u8>> {
    Arc::new(std::fs::read(format!("{}/testy/{nazwa}", env!("CARGO_MANIFEST_DIR"))).unwrap())
}

/// Kolory środków ćwiartek: LG, PG, LD, PD.
fn kolory(szer: u32, wys: u32, piksele: &[u8]) -> [[u8; 3]; 4] {
    [(1, 1), (3, 1), (1, 3), (3, 3)].map(|(x, y)| {
        let od = ((wys * y / 4 * szer + szer * x / 4) * 4) as usize;
        [piksele[od], piksele[od + 1], piksele[od + 2]]
    })
}

fn sprawdz(co: &str, jest: [[u8; 3]; 4], ma: [[u8; 3]; 4]) {
    let blisko = jest.as_flattened().iter().zip(ma.as_flattened()).all(|(a, b)| a.abs_diff(*b) <= 10);
    assert!(blisko, "{co}: jest {jest:?}, ma być {ma:?}");
}

fn na_ekranie(co: &str, p: &Podglad) {
    sprawdz(co, kolory(p.szer, p.wys, &p.bgra).map(|[b, g, r]| [r, g, b]), CWIARTKI);
}

fn na_papierze(co: &str, w: &Wydruk) {
    let (o, _) = rozpakuj_jpg(&w.jpg, PixelFormat::RGBA, |_, _| false).unwrap();
    sprawdz(co, kolory(o.szer, o.wys, &o.piksele), CWIARTKI);
}

fn druk(dane: &Arc<Vec<u8>>, strona: usize) -> Result<Wydruk, Blad> {
    do_druku(dane, strona, Kadrowanie::Cale, Obrobka::default(), O10X15)
}

#[test]
fn heic_avif_jpeg2000_i_jpeg_xl() {
    for nazwa in ["cwiartki.heic", "obrocone.heic", "cwiartki.avif", "cwiartki.jp2", "cwiartki.jxl"] {
        let dane = plik(nazwa);
        assert_eq!(proporcja(Cursor::new(&*dane)).unwrap(), Some(1.5), "{nazwa}");
        // W pełnej wielkości i w pomniejszeniu, w którym część formatów rozpakowuje się inaczej.
        for (bok, szer) in [(1000, 480), (100, 100)] {
            let p = dokladny(dane.clone(), 0, bok).unwrap();
            assert_eq!((p.szer, p.oryginal), (szer, (480, 320)), "{nazwa} {bok}");
            assert!((p.szer as f32 / p.wys as f32 - 1.5).abs() < 0.02, "{nazwa} {bok}");
            na_ekranie(nazwa, &p);
        }
        let w = druk(&dane, 0).unwrap();
        assert_eq!((w.szer, w.wys), (480, 320), "{nazwa}");
        na_papierze(nazwa, &w);
        // Uciętego zdjęcia nie drukujemy.
        for ile in [dane.len() - 200, dane.len() / 2, 20] {
            assert!(matches!(druk(&dane[..ile].to_vec().into(), 0), Err(Blad::Obraz(_))), "{nazwa} {ile}");
        }
    }
}

#[test]
fn heic_ma_miniature_i_date() {
    let dane = plik("cwiartki.heic");
    let mini = szybki(Cursor::new(&*dane)).unwrap().unwrap();
    assert_eq!((mini.szer, mini.oryginal), (256, (480, 320)));
    na_ekranie("miniatura", &mini);
    assert_eq!(druk(&dane, 0).unwrap().zrobione.unwrap().to_string(), "2024-05-06T07:08:09");
    assert!(szybki(Cursor::new(&*plik("obrocone.heic"))).unwrap().is_none());
    // Zdjęcie dziesięciobitowe.
    let p = dokladny(plik("dziesiec.heic"), 0, 100).unwrap();
    sprawdz("10 bitów", kolory(p.szer, p.wys, &p.bgra), [[50, 100, 200]; 4]);
}

/// Do kształtu i miniatury nie wolno czytać całego pliku, bo telefon oddaje go powoli.
#[test]
fn heic_czyta_tylko_poczatek() {
    struct Liczacy(Cursor<Vec<u8>>, u64);
    impl Read for Liczacy {
        fn read(&mut self, bufor: &mut [u8]) -> io::Result<usize> {
            let ile = self.0.read(bufor)?;
            self.1 = self.1.max(self.0.position());
            Ok(ile)
        }
    }
    impl Seek for Liczacy {
        fn seek(&mut self, dokad: io::SeekFrom) -> io::Result<u64> {
            assert!(!matches!(dokad, io::SeekFrom::End(_)), "szukanie końca czyta cały plik z telefonu");
            self.0.seek(dokad)
        }
    }
    // Za zdjęciem leży długi film, jak w ruchomych zdjęciach Samsunga.
    let mut dane = plik("cwiartki.heic").to_vec();
    let film = 3_000_000u32;
    dane.extend(film.to_be_bytes());
    dane.extend(b"mpvd");
    dane.resize(dane.len() + film as usize - 8, 0);
    let mut plik = Liczacy(Cursor::new(dane), 0);
    assert_eq!(proporcja(&mut plik).unwrap(), Some(1.5));
    plik.rewind().unwrap();
    assert!(szybki(&mut plik).unwrap().is_some());
    assert!(plik.1 < 200_000, "przeczytane {} bajtów", plik.1);
}

/// Wyjęty nośnik w środku czytania to nie jest uszkodzone zdjęcie.
#[test]
fn znikniecie_nosnika_to_nie_wada_zdjecia() {
    struct Znika(Cursor<Vec<u8>>, usize);
    impl Read for Znika {
        fn read(&mut self, bufor: &mut [u8]) -> io::Result<usize> {
            self.1 = self.1.checked_sub(1).ok_or(io::ErrorKind::NotConnected)?;
            let ile = bufor.len().min(600);
            self.0.read(&mut bufor[..ile])
        }
    }
    impl Seek for Znika {
        fn seek(&mut self, dokad: io::SeekFrom) -> io::Result<u64> {
            self.0.seek(dokad)
        }
    }
    let dane = plik("cwiartki.heic").to_vec();
    for odczytow in 0..3 {
        let wynik = szybki(Znika(Cursor::new(dane.clone()), odczytow));
        assert!(matches!(wynik, Err(Blad::Odczyt(_))), "{odczytow}: {:?}", wynik.err());
    }
}

#[test]
fn z_animacji_tylko_pierwsza_klatka() {
    let kolor = |x: u32, y: u32| CWIARTKI[usize::from(x >= 60) + 2 * usize::from(y >= 40)];
    let pierwsza = image::RgbaImage::from_fn(120, 80, |x, y| {
        let [r, g, b] = kolor(x, y);
        image::Rgba([r, g, b, 255])
    });
    let druga = image::RgbaImage::from_pixel(120, 80, image::Rgba([0, 0, 0, 255]));
    let mut gif = Vec::new();
    image::codecs::gif::GifEncoder::new(&mut gif).encode_frames([pierwsza, druga].map(image::Frame::new)).unwrap();
    for (co, dane) in [("gif", Arc::new(gif)), ("webp", plik("ruchome.webp"))] {
        assert_eq!(proporcja(Cursor::new(&*dane)).unwrap(), Some(1.5), "{co}");
        na_ekranie(co, &dokladny(dane.clone(), 0, 300).unwrap());
        na_papierze(co, &druk(&dane, 0).unwrap());
    }
}

// ---- PDF

/// Dwie strony: pozioma w ćwiartki i pionowa, cała czerwona, obrócona w pliku o 90 stopni.
const PDF: &[u8] = include_bytes!("../testy/dwie-strony.pdf");

#[test]
fn kazda_strona_pdf_to_osobne_zdjecie() {
    let dane = Arc::new(PDF.to_vec());
    assert_eq!(strony_pdf(dane.clone(), 50).unwrap(), (vec![1.5, 0.5], 2));
    assert_eq!(strony_pdf(dane.clone(), 1).unwrap(), (vec![1.5], 2));
    let p = dokladny(dane.clone(), 0, 300).unwrap();
    assert_eq!((p.szer, p.wys, p.oryginal), (300, 200, (600, 400)));
    na_ekranie("strona 1", &p);
    let p = dokladny(dane.clone(), 1, 300).unwrap();
    assert_eq!((p.szer, p.wys), (150, 300));
    sprawdz("strona 2", kolory(p.szer, p.wys, &p.bgra), [[30, 30, 200]; 4]);

    // Na papierze strona ma pełną wielkość odbitki, choć w pliku nie ma pikseli.
    let w = druk(&dane, 0).unwrap();
    assert_eq!((w.szer, w.wys), (1915, 1277));
    na_papierze("strona 1", &w);
    let prawy_gorny = Kadr { x: 0.55, y: 0.05, szer: 0.4, wys: 0.4 * 1.5 * 1260.0 / 1915.0 };
    let w = do_druku(&dane, 0, Kadrowanie::Wytnij(prawy_gorny), Obrobka::default(), O10X15).unwrap();
    assert_eq!((w.szer, w.wys), (1915, 1260));
    let (o, _) = rozpakuj_jpg(&w.jpg, PixelFormat::RGBA, |_, _| false).unwrap();
    sprawdz("kadr", kolory(o.szer, o.wys, &o.piksele), [CWIARTKI[1]; 4]);

    assert!(dokladny(dane.clone(), 2, 300).is_err());
    assert!(matches!(strony_pdf(b"%PDF-1.4 i nic dalej".to_vec().into(), 50), Err(Blad::Obraz(_)) | Ok((_, 0))));
}

// ---- RAW

/// Udawany RAW: duży podgląd i miniatura 4:3 z pasami, a między nimi surowe dane.
fn raw(poczatek: &[u8; 8], surowy: bool) -> (Vec<u8>, usize) {
    let duzy = {
        let p = image::RgbImage::from_fn(1500, 1000, |x, y| {
            image::Rgb(CWIARTKI[usize::from(x >= 750) + 2 * usize::from(y >= 500)])
        });
        let obraz = turbojpeg::Image { pixels: p.as_raw().as_slice(), width: 1500, pitch: 4500, height: 1000, format: PixelFormat::RGB };
        turbojpeg::compress(obraz, 90, turbojpeg::Subsamp::None).unwrap().to_vec()
    };
    let mini = jpg(160, 120, PixelFormat::RGB, &[9, 9, 9]);
    let (od_mini, od_surowych) = (1000, 1000 + mini.len());
    let od_duzego = od_surowych + 3_000_000;
    let pole = |nr: u16, typ: u16, v: usize| {
        let mut p = nr.to_le_bytes().to_vec();
        p.extend(typ.to_le_bytes());
        p.extend(1u32.to_le_bytes());
        p.extend((v as u32).to_le_bytes());
        p
    };
    let katalog = |pola: Vec<Vec<u8>>, dalej: u32| {
        let mut k = (pola.len() as u16).to_le_bytes().to_vec();
        k.extend(pola.concat());
        k.extend(dalej.to_le_bytes());
        k
    };
    let mut dane = poczatek.to_vec();
    dane.resize(16, 0);
    dane.extend(katalog(vec![pole(0x112, 3, 6), pole(0x14A, 4, 500)], 300));
    dane.resize(300, 0);
    // Katalog, który wskazuje sam na siebie, nie może zawiesić programu.
    dane.extend(katalog(vec![pole(0x201, 4, od_mini), pole(0x202, 4, mini.len())], 300));
    dane.resize(500, 0);
    let fotometria = if surowy { 32803 } else { 2 };
    dane.extend(katalog(
        vec![pole(0x103, 3, 6), pole(0x106, 3, fotometria), pole(0x111, 4, od_duzego), pole(0x117, 4, duzy.len())],
        0,
    ));
    dane.resize(od_mini, 0);
    dane.extend(&mini);
    dane.resize(od_duzego, 0x5A);
    dane.extend(&duzy);
    (dane, od_duzego)
}

#[test]
fn raw_pokazuje_zdjecie_zapisane_przez_aparat() {
    let (dane, _) = raw(b"II*\0\x10\0\0\0", true);
    // Obrót 6: na ekranie lewa górna ćwiartka to lewa dolna z pliku.
    let ma = [2, 0, 3, 1].map(|i| CWIARTKI[i]);
    assert_eq!(proporcja(Cursor::new(&dane)).unwrap(), Some(1000.0 / 1500.0));
    let p = z_kawalka(Cursor::new(&dane), 600).unwrap().unwrap();
    assert_eq!((p.szer, p.wys, p.oryginal), (400, 600, (1000, 1500)));
    sprawdz("z kawałka", kolory(p.szer, p.wys, &p.bgra).map(|[b, g, r]| [r, g, b]), ma);
    let dane = Arc::new(dane);
    let p = dokladny(dane.clone(), 0, 600).unwrap();
    sprawdz("z całości", kolory(p.szer, p.wys, &p.bgra).map(|[b, g, r]| [r, g, b]), ma);
    // Miniatura bez czarnych pasów: 160x120 -> 160x107 -> po obrocie 107x160.
    let m = szybki(Cursor::new(&*dane)).unwrap().unwrap();
    assert_eq!((m.szer, m.wys, m.oryginal), (107, 160, (1000, 1500)));
    let w = druk(&dane, 0).unwrap();
    assert_eq!((w.szer, w.wys), (1000, 1500));
}

#[test]
fn raw_bez_opisanego_podgladu_jest_przeszukiwany() {
    // Olympus: inny początek, a podgląd opisany tylko po swojemu.
    let (mut dane, od_duzego) = raw(b"IIRO\x10\0\0\0", true);
    dane[500..560].fill(0);
    let p = z_kawalka(Cursor::new(&dane), 600).unwrap().unwrap();
    assert_eq!(p.oryginal, (1000, 1500));
    // Sam początek bez zdjęcia: zostaje miniatura, a bez niej nic.
    dane.truncate(od_duzego);
    assert_eq!(z_kawalka(Cursor::new(&dane), 600).unwrap().unwrap().oryginal, (120, 160));
    dane.truncate(600);
    assert!(matches!(z_kawalka(Cursor::new(&dane), 600), Err(Blad::Obraz(_))));
}

#[test]
fn zwykly_tiff_to_nie_raw() {
    assert!(z_kawalka(Cursor::new(raw(b"II*\0\x10\0\0\0", false).0), 600).unwrap().is_none());
    let mut dane = Cursor::new(Vec::new());
    image::RgbImage::from_fn(600, 400, |x, y| image::Rgb(CWIARTKI[usize::from(x >= 300) + 2 * usize::from(y >= 200)]))
        .write_to(&mut dane, image::ImageFormat::Tiff)
        .unwrap();
    assert!(szybki(&mut dane).unwrap().is_none());
    dane.set_position(0);
    assert_eq!(proporcja(&mut dane).unwrap(), Some(1.5));
    let dane = Arc::new(dane.into_inner());
    na_ekranie("tiff", &dokladny(dane.clone(), 0, 300).unwrap());
    na_papierze("tiff", &druk(&dane, 0).unwrap());
}

#[test]
fn cr3_i_raf() {
    let jpg = jpg(1500, 1000, PixelFormat::RGB, &[10, 200, 30]);
    let pudelko = |nazwa: &[u8], tresc: &[u8]| [&(tresc.len() as u32 + 8).to_be_bytes()[..], nazwa, tresc].concat();
    let cmt1 = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x08\0\0\0\0\0\0\0";
    // Prawdziwy aparat podaje zero i listę długości.
    let stsz = [&[0; 8], &[0, 0, 0, 1][..], &(jpg.len() as u32).to_be_bytes()].concat();
    let ftyp = pudelko(b"ftyp", b"crx \0\0\0\x01crx isom");
    let moov = |adres: u64| {
        let co64 = [&[0, 0, 0, 0, 0, 0, 0, 1][..], &adres.to_be_bytes()].concat();
        pudelko(b"moov", &[pudelko(b"CMT1", cmt1), pudelko(b"stsz", &stsz), pudelko(b"co64", &co64)].concat())
    };
    let adres = ftyp.len() + moov(0).len() + 8;
    let cr3 = [ftyp, moov(adres as u64), pudelko(b"mdat", &[&jpg[..], &[7; 5000]].concat())].concat();
    let p = z_kawalka(Cursor::new(&cr3), 300).unwrap().unwrap();
    assert_eq!((p.szer, p.wys, p.oryginal), (200, 300, (1000, 1500)));
    assert_eq!(druk(&cr3.into(), 0).unwrap().wys, 1500);

    let mut raf = b"FUJIFILMCCD-RAW 0201".to_vec();
    raf.resize(84, 0);
    raf.extend(148u32.to_be_bytes());
    raf.extend((jpg.len() as u32).to_be_bytes());
    raf.resize(148, 0);
    raf.extend(&jpg);
    raf.extend([7; 5000]);
    let p = z_kawalka(Cursor::new(&raf), 300).unwrap().unwrap();
    assert_eq!((p.szer, p.wys, p.oryginal), (300, 200, (1500, 1000)));
    assert_eq!(druk(&raf.into(), 0).unwrap().szer, 1500);
}
