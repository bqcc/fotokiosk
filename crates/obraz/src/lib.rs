//! Podglądy zdjęć. Zdjęcie klienta jest tylko czytane.
//!
//! Są dwa poziomy. [`szybki`] bierze miniaturę zapisaną przez aparat i czyta zwykle
//! do 128 KB. [`dokladny`] czyta cały plik, ale JPG rozpakowuje od razu zmniejszony.

use fast_image_resize as fir;
use image::{ImageDecoder, metadata::Orientation};
use std::{
    fmt,
    fs::File,
    io::{self, BufRead, BufReader, Cursor, Read, Seek},
    path::Path,
    sync::Mutex,
};
use turbojpeg::{Colorspace, Decompressor, PixelFormat, ScalingFactor};

/// Obrócony zgodnie z EXIF obraz gotowy do pokazania.
pub struct Podglad {
    pub szer: u32,
    pub wys: u32,
    /// Cztery bajty na piksel: niebieski, zielony, czerwony, 255.
    pub bgra: Vec<u8>,
    /// Wymiary oryginału po obrocie.
    pub oryginal: (u32, u32),
}

#[derive(Debug)]
pub enum Blad {
    /// Nie da się czytać pliku, np. nośnik został wyjęty.
    Odczyt(io::Error),
    /// Plik jest uszkodzony albo nie jest zdjęciem.
    Obraz(String),
}

impl fmt::Display for Blad {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Blad::Odczyt(e) => write!(f, "odczyt: {e}"),
            Blad::Obraz(e) => write!(f, "obraz: {e}"),
        }
    }
}

impl std::error::Error for Blad {}

impl From<io::Error> for Blad {
    fn from(e: io::Error) -> Self {
        // Urwany plik to wada zdjęcia, a nie nośnika.
        match e.kind() {
            io::ErrorKind::UnexpectedEof | io::ErrorKind::InvalidData => Blad::Obraz(e.to_string()),
            _ => Blad::Odczyt(e),
        }
    }
}

fn wada(e: impl fmt::Display) -> Blad {
    Blad::Obraz(e.to_string())
}

const NAJWIECEJ_PAMIECI: usize = 1 << 30;
const NAJWIEKSZY_PLIK: u64 = 512 << 20;

/// Miniatura z EXIF. `None`, gdy plik jej nie ma albo nie można jej ufać.
pub fn szybki(plik: &Path) -> Result<Option<Podglad>, Blad> {
    let mut plik = BufReader::with_capacity(64 << 10, File::open(plik)?);
    let Some(naglowek) = naglowek_jpg(&mut plik)? else { return Ok(None) };
    let Some(miniatura) = naglowek.miniatura else { return Ok(None) };
    let (szer, wys) = naglowek.wymiary;
    let Ok(mut m) = rozpakuj_jpg(&miniatura, u32::MAX) else { return Ok(None) };

    // Aparat często wpisuje zdjęcie 3:2 w miniaturę 4:3 i dodaje czarne pasy.
    let (mini, cale) = (m.szer as f32 / m.wys as f32, szer as f32 / wys as f32);
    if (mini > 1.0) != (cale > 1.0) && (mini / cale - 1.0).abs() > 0.1 {
        return Ok(None);
    }
    if (mini / cale - 1.0).abs() > 0.02 {
        let (s, w) = if mini > cale {
            ((m.wys as f32 * cale).round() as u32, m.wys)
        } else {
            (m.szer, (m.szer as f32 / cale).round() as u32)
        };
        m = m.wytnij_srodek(s.max(1), w.max(1));
    }
    Ok(Some(m.gotowy(naglowek.obrot, (szer, wys))))
}

/// Szerokość / wysokość po obrocie, z samego początku pliku. `None`: nie da się ustalić.
pub fn proporcja(plik: &Path) -> Result<Option<f32>, Blad> {
    let mut czytnik = BufReader::with_capacity(16 << 10, File::open(plik)?);
    let (wymiary, obrot) = if czytnik.fill_buf()?.starts_with(&[0xFF, 0xD8]) {
        match naglowek_jpg(&mut czytnik)? {
            Some(n) => (n.wymiary, n.obrot),
            None => return Ok(None),
        }
    } else {
        let czytnik = image::ImageReader::new(czytnik).with_guessed_format()?;
        let mut dekoder = czytnik.into_decoder().map_err(wada)?;
        (dekoder.dimensions(), dekoder.orientation().unwrap_or(Orientation::NoTransforms))
    };
    let (szer, wys) = if na_bok(obrot) { (wymiary.1, wymiary.0) } else { wymiary };
    Ok((szer > 0 && wys > 0).then_some(szer as f32 / wys as f32))
}

fn na_bok(obrot: Orientation) -> bool {
    use Orientation::*;
    matches!(obrot, Rotate90 | Rotate270 | Rotate90FlipH | Rotate270FlipH)
}

/// Cały plik do pamięci. Osobno od [`dokladny`], żeby odczyty z jednego nośnika szły
/// po kolei, a rozpakowywanie równolegle.
pub fn wczytaj(plik: &Path) -> Result<Vec<u8>, Blad> {
    let mut plik = File::open(plik)?;
    let rozmiar = plik.metadata()?.len();
    if rozmiar > NAJWIEKSZY_PLIK {
        return Err(wada("plik większy niż 512 MB"));
    }
    let mut dane = Vec::with_capacity(rozmiar as usize);
    plik.read_to_end(&mut dane)?;
    Ok(dane)
}

/// Podgląd z całego pliku, dłuższy bok ma najwyżej `bok` pikseli.
pub fn dokladny(dane: Vec<u8>, bok: u32) -> Result<Podglad, Blad> {
    // O rodzaju decyduje zawartość: rozszerzenia bywają mylące.
    if dane.starts_with(&[0xFF, 0xD8]) {
        let naglowek = naglowek_jpg(&mut Cursor::new(&dane))?.ok_or_else(|| wada("zły nagłówek JPG"))?;
        let obraz = rozpakuj_jpg(&dane, bok)?.zmniejsz(bok)?;
        Ok(obraz.gotowy(naglowek.obrot, naglowek.wymiary))
    } else {
        inny_format(dane, bok)
    }
}

/// PNG, BMP, TIFF i WebP trzeba rozpakować w całości, więc tylko jeden naraz.
fn inny_format(dane: Vec<u8>, bok: u32) -> Result<Podglad, Blad> {
    static JEDEN_NARAZ: Mutex<()> = Mutex::new(());
    let _blokada = JEDEN_NARAZ.lock().unwrap_or_else(|e| e.into_inner());

    let mut czytnik = image::ImageReader::new(Cursor::new(dane)).with_guessed_format()?;
    let mut limity = image::Limits::default();
    limity.max_alloc = Some(NAJWIECEJ_PAMIECI as u64);
    czytnik.limits(limity);
    let mut dekoder = czytnik.into_decoder().map_err(wada)?;
    let obrot = dekoder.orientation().unwrap_or(Orientation::NoTransforms);
    let obraz = image::DynamicImage::from_decoder(dekoder).map_err(wada)?;
    let oryginal = (obraz.width(), obraz.height());
    let przezroczysty = obraz.color().has_alpha();
    let mut bgra = obraz.into_rgba8().into_raw();
    for p in bgra.as_chunks_mut::<4>().0 {
        // Przezroczyste miejsca na papierze będą białe.
        if przezroczysty && p[3] != 255 {
            let a = u32::from(p[3]);
            for k in &mut p[..3] {
                *k = ((u32::from(*k) * a + 255 * (255 - a) + 127) / 255) as u8;
            }
        }
        p.swap(0, 2);
        p[3] = 255;
    }
    let obraz = Obraz { szer: oryginal.0, wys: oryginal.1, bgra }.zmniejsz(bok)?;
    Ok(obraz.gotowy(obrot, oryginal))
}

struct NaglowekJpg {
    wymiary: (u32, u32),
    obrot: Orientation,
    miniatura: Option<Vec<u8>>,
}

/// Przechodzi po segmentach JPG do wymiarów, przeskakując duże wstawki bez czytania.
fn naglowek_jpg(plik: &mut (impl BufRead + Seek)) -> Result<Option<NaglowekJpg>, Blad> {
    let mut poczatek = [0; 2];
    plik.read_exact(&mut poczatek)?;
    if poczatek != [0xFF, 0xD8] {
        return Ok(None);
    }
    let (mut obrot, mut miniatura) = (Orientation::NoTransforms, None);
    let mut exif_znaleziony = false;
    loop {
        // Między segmentami może być dowolnie dużo bajtów FF.
        let mut znacznik = [0; 1];
        plik.read_exact(&mut znacznik)?;
        if znacznik[0] != 0xFF {
            return Ok(None);
        }
        while znacznik[0] == 0xFF {
            plik.read_exact(&mut znacznik)?;
        }
        let znacznik = znacznik[0];
        if matches!(znacznik, 0x01 | 0xD0..=0xD7) {
            continue;
        }
        let mut dlugosc = [0; 2];
        plik.read_exact(&mut dlugosc)?;
        let Some(dlugosc) = u16::from_be_bytes(dlugosc).checked_sub(2) else { return Ok(None) };
        match znacznik {
            0xE1 if !exif_znaleziony => {
                let mut tresc = vec![0; dlugosc.into()];
                plik.read_exact(&mut tresc)?;
                if let Some(tiff) = tresc.strip_prefix(b"Exif\0\0") {
                    exif_znaleziony = true;
                    (obrot, miniatura) = czytaj_exif(tiff.to_vec());
                }
            }
            // SOF: wymiary. C4, C8 i CC to inne segmenty z tego samego zakresu.
            0xC0..=0xCF if !matches!(znacznik, 0xC4 | 0xC8 | 0xCC) => {
                let mut sof = [0; 5];
                plik.read_exact(&mut sof)?;
                let wys = u16::from_be_bytes([sof[1], sof[2]]).into();
                let szer = u16::from_be_bytes([sof[3], sof[4]]).into();
                if szer == 0 || wys == 0 {
                    return Ok(None);
                }
                return Ok(Some(NaglowekJpg { wymiary: (szer, wys), obrot, miniatura }));
            }
            0xD9 | 0xDA => return Ok(None),
            _ => plik.seek_relative(dlugosc.into())?,
        }
    }
}

fn czytaj_exif(tiff: Vec<u8>) -> (Orientation, Option<Vec<u8>>) {
    use exif::{In, Reader, Tag};
    let wynik = Reader::new().continue_on_error(true).read_raw(tiff);
    // Uszkodzone pole w środku nie może odebrać informacji o obrocie.
    let Ok(exif) = wynik.or_else(|e| e.distill_partial_result(|_| ())) else {
        return (Orientation::NoTransforms, None);
    };
    let liczba = |pole, gdzie| exif.get_field(pole, gdzie)?.value.get_uint(0);
    let obrot = liczba(Tag::Orientation, In::PRIMARY)
        .and_then(|o| Orientation::from_exif(o as u8))
        .unwrap_or(Orientation::NoTransforms);
    let miniatura = || {
        let od = liczba(Tag::JPEGInterchangeFormat, In::THUMBNAIL)? as usize;
        let ile = liczba(Tag::JPEGInterchangeFormatLength, In::THUMBNAIL)? as usize;
        Some(exif.buf().get(od..od.checked_add(ile)?)?.to_vec())
    };
    (obrot, miniatura())
}

/// Rozpakowuje JPG w najmniejszej skali, w której dłuższy bok ma jeszcze co najmniej `bok`.
fn rozpakuj_jpg(dane: &[u8], bok: u32) -> Result<Obraz, Blad> {
    let mut d = Decompressor::new().map_err(wada)?;
    // Lekko uszkodzone zdjęcie lepiej pokazać, niż ukryć.
    d.set_accept_warnings(true);
    d.set_max_memory(Some(NAJWIECEJ_PAMIECI)).map_err(wada)?;
    d.set_scan_limit(500).map_err(wada)?;
    let h = d.read_header(dane).map_err(wada)?;
    let dluzszy = h.width.max(h.height);
    let skala = [8, 4, 2]
        .map(|m| ScalingFactor::new(1, m))
        .into_iter()
        .find(|s| !h.is_lossless && s.scale(dluzszy) >= bok as usize)
        .unwrap_or(ScalingFactor::ONE);
    d.set_scaling_factor(skala).map_err(wada)?;
    let h2 = h.scaled(skala);
    if h2.width * h2.height * 4 > NAJWIECEJ_PAMIECI {
        return Err(wada("zdjęcie jest za duże"));
    }
    let cmyk = matches!(h.colorspace, Colorspace::CMYK | Colorspace::YCCK);
    let mut obraz = turbojpeg::Image {
        pixels: vec![0; h2.width * h2.height * 4],
        width: h2.width,
        pitch: h2.width * 4,
        height: h2.height,
        format: if cmyk { PixelFormat::CMYK } else { PixelFormat::BGRA },
    };
    d.decompress(dane, obraz.as_deref_mut()).map_err(wada)?;
    let mut bgra = obraz.pixels;
    if cmyk {
        // Programy graficzne zapisują CMYK odwrotnie: 255 to brak farby.
        // Do podglądu wystarczy proste przeliczenie, do druku będzie profil kolorów.
        for p in bgra.as_chunks_mut::<4>().0 {
            let k = u32::from(p[3]);
            let [r, g, b] = [p[0], p[1], p[2]].map(|c| (u32::from(c) * k / 255) as u8);
            *p = [b, g, r, 255];
        }
    }
    Ok(Obraz { szer: h2.width as u32, wys: h2.height as u32, bgra })
}

struct Obraz {
    szer: u32,
    wys: u32,
    bgra: Vec<u8>,
}

impl Obraz {
    fn zmniejsz(self, bok: u32) -> Result<Self, Blad> {
        let dluzszy = self.szer.max(self.wys);
        if dluzszy <= bok {
            return Ok(self);
        }
        let skala = |x: u32| ((u64::from(x) * u64::from(bok) + u64::from(dluzszy) / 2) / u64::from(dluzszy)).max(1) as u32;
        let (szer, wys) = (skala(self.szer), skala(self.wys));
        let zrodlo = fir::images::Image::from_vec_u8(self.szer, self.wys, self.bgra, fir::PixelType::U8x4)
            .map_err(wada)?;
        let mut cel = fir::images::Image::new(szer, wys, fir::PixelType::U8x4);
        let opcje = fir::ResizeOptions::new()
            .resize_alg(fir::ResizeAlg::Convolution(fir::FilterType::Hamming))
            .use_alpha(false);
        fir::Resizer::new().resize(&zrodlo, &mut cel, &opcje).map_err(wada)?;
        Ok(Self { szer, wys, bgra: cel.into_vec() })
    }

    fn wytnij_srodek(self, szer: u32, wys: u32) -> Self {
        let (x, y) = ((self.szer - szer) / 2, (self.wys - wys) / 2);
        let bgra = (y..y + wys)
            .flat_map(|w| {
                let od = ((w * self.szer + x) * 4) as usize;
                &self.bgra[od..od + szer as usize * 4]
            })
            .copied()
            .collect();
        Self { szer, wys, bgra }
    }

    fn gotowy(self, obrot: Orientation, oryginal: (u32, u32)) -> Podglad {
        use Orientation::*;
        let (s, w) = (self.szer as usize, self.wys as usize);
        let na_bok = na_bok(obrot);
        let (nowa_s, nowa_w) = if na_bok { (w, s) } else { (s, w) };
        let bgra = if obrot == NoTransforms {
            self.bgra
        } else {
            let piksele = self.bgra.as_chunks::<4>().0;
            let mut wynik = Vec::with_capacity(self.bgra.len());
            for y in 0..nowa_w {
                for x in 0..nowa_s {
                    // Skąd w oryginale pochodzi piksel (x, y) obróconego obrazu.
                    let (zx, zy) = match obrot {
                        NoTransforms => (x, y),
                        FlipHorizontal => (s - 1 - x, y),
                        Rotate180 => (s - 1 - x, w - 1 - y),
                        FlipVertical => (x, w - 1 - y),
                        Rotate90FlipH => (y, x),
                        Rotate90 => (y, w - 1 - x),
                        Rotate270FlipH => (s - 1 - y, w - 1 - x),
                        Rotate270 => (s - 1 - y, x),
                    };
                    wynik.extend_from_slice(&piksele[zy * s + zx]);
                }
            }
            wynik
        };
        let oryginal = if na_bok { (oryginal.1, oryginal.0) } else { oryginal };
        Podglad { szer: nowa_s as u32, wys: nowa_w as u32, bgra, oryginal }
    }
}

#[cfg(test)]
mod testy {
    use super::*;

    /// 3 x 2 piksele, każdy inny.
    fn probny() -> image::DynamicImage {
        image::RgbaImage::from_fn(3, 2, |x, y| image::Rgba([x as u8 * 50, y as u8 * 90, 7, 255])).into()
    }

    fn dokladny(plik: &Path, bok: u32) -> Result<Podglad, Blad> {
        super::dokladny(wczytaj(plik)?, bok)
    }

    #[test]
    fn obroty_takie_same_jak_w_bibliotece_image() {
        for exif in 1..=8 {
            let obrot = Orientation::from_exif(exif).unwrap();
            let mut wzor = probny();
            wzor.apply_orientation(obrot);
            let p = Obraz { szer: 3, wys: 2, bgra: probny().into_rgba8().into_raw() }.gotowy(obrot, (3000, 2000));
            assert_eq!((p.szer, p.wys), (wzor.width(), wzor.height()), "exif {exif}");
            assert_eq!(p.bgra, wzor.into_rgba8().into_raw(), "exif {exif}");
            assert_eq!(p.oryginal.0 > p.oryginal.1, exif < 5);
        }
    }

    fn jpg(szer: usize, wys: usize, format: PixelFormat, piksel: &[u8]) -> Vec<u8> {
        let pixels = piksel.repeat(szer * wys);
        let pitch = szer * piksel.len();
        let obraz = turbojpeg::Image { pixels: &pixels[..], width: szer, pitch, height: wys, format };
        turbojpeg::compress(obraz, 90, turbojpeg::Subsamp::None).unwrap().to_vec()
    }

    /// Wstawia po SOI blok EXIF z obrotem i miniaturą.
    fn z_exif(jpg: &[u8], obrot: u8, miniatura: &[u8]) -> Vec<u8> {
        let mut t = b"MM\0*\0\0\0\x08".to_vec();
        t.extend([0, 1, 1, 0x12, 0, 3, 0, 0, 0, 1, 0, obrot, 0, 0, 0, 0, 0, 26]);
        t.extend([0, 2]);
        t.extend([2, 1, 0, 4, 0, 0, 0, 1, 0, 0, 0, 56]);
        t.extend([2, 2, 0, 4, 0, 0, 0, 1]);
        t.extend((miniatura.len() as u32).to_be_bytes());
        t.extend([0; 4]);
        assert_eq!(t.len(), 56);
        t.extend(miniatura);
        let mut wynik = vec![0xFF, 0xD8, 0xFF, 0xE1];
        wynik.extend((t.len() as u16 + 8).to_be_bytes());
        wynik.extend(b"Exif\0\0");
        wynik.extend(t);
        wynik.extend(&jpg[2..]);
        wynik
    }

    fn plik(nazwa: &str, dane: &[u8]) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("obraz-test-{}-{nazwa}", std::process::id()));
        std::fs::write(&p, dane).unwrap();
        p
    }

    fn blisko(piksel: &[u8], wzor: [u8; 3]) -> bool {
        piksel.iter().zip(wzor).all(|(a, b)| a.abs_diff(b) <= 4)
    }

    #[test]
    fn miniatura_i_pelny_podglad_maja_te_same_wymiary_i_obrot() {
        let duzy = jpg(1500, 1000, PixelFormat::RGB, &[200, 30, 60]);
        let mini = jpg(160, 120, PixelFormat::RGB, &[200, 30, 60]);
        let p = plik("exif.jpg", &z_exif(&duzy, 6, &mini));
        let s = szybki(&p).unwrap().unwrap();
        let d = dokladny(&p, 300).unwrap();
        assert_eq!((s.oryginal, d.oryginal), ((1000, 1500), (1000, 1500)));
        assert_eq!(proporcja(&p).unwrap(), Some(1000.0 / 1500.0));
        // Czarne pasy z miniatury 4:3 są odcięte: 160x120 -> 160x107 -> po obrocie 107x160.
        assert_eq!((s.szer, s.wys), (107, 160));
        assert_eq!((d.szer, d.wys), (200, 300));
        assert!(blisko(&d.bgra[..3], [60, 30, 200]) && d.bgra[3] == 255);
        std::fs::remove_file(p).unwrap();
    }

    #[test]
    fn miniatura_ulozona_inaczej_niz_zdjecie_jest_odrzucana() {
        let duzy = jpg(1500, 1000, PixelFormat::RGB, &[1, 2, 3]);
        let mini = jpg(90, 160, PixelFormat::RGB, &[1, 2, 3]);
        let p = plik("pion.jpg", &z_exif(&duzy, 1, &mini));
        assert!(szybki(&p).unwrap().is_none());
        std::fs::remove_file(p).unwrap();
    }

    #[test]
    fn cmyk_urwany_i_zle_pliki() {
        // Czysty czerwony w zapisie odwróconym: C brak=0, M i Y brak farby pełne.
        let p = plik("cmyk.jpg", &jpg(400, 300, PixelFormat::CMYK, &[255, 0, 0, 255]));
        let o = dokladny(&p, 100).unwrap();
        assert!(blisko(&o.bgra[..3], [0, 0, 255]), "{:?}", &o.bgra[..4]);
        std::fs::remove_file(p).unwrap();

        let caly = jpg(1500, 1000, PixelFormat::RGB, &[200, 30, 60]);
        let p = plik("urwany.jpg", &caly[..caly.len() / 2]);
        assert_eq!(dokladny(&p, 300).unwrap().oryginal, (1500, 1000));
        std::fs::remove_file(p).unwrap();

        for (nazwa, dane) in [("smieci.jpg", &b"\xFF\xD8\xFF\xE1\0\0"[..]), ("tekst.jpg", b"to nie jest zdjecie"), ("pusty.jpg", b"")] {
            let p = plik(nazwa, dane);
            assert!(matches!(dokladny(&p, 300), Err(Blad::Obraz(_))), "{nazwa}");
            assert!(!matches!(szybki(&p), Ok(Some(_))), "{nazwa}");
            assert!(!matches!(proporcja(&p), Ok(Some(_)) | Err(Blad::Odczyt(_))), "{nazwa}");
            std::fs::remove_file(p).unwrap();
        }
        assert!(matches!(dokladny(Path::new("Z:/nie/ma.jpg"), 300), Err(Blad::Odczyt(_))));
    }

    #[test]
    fn png_z_przezroczystoscia_na_bialym_mimo_zlego_rozszerzenia() {
        let mut dane = Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(600, 400, image::Rgba([0, 0, 0, 0]))
            .write_to(&mut dane, image::ImageFormat::Png)
            .unwrap();
        let p = plik("naprawde-png.jpg", dane.get_ref());
        let o = dokladny(&p, 300).unwrap();
        assert_eq!((o.szer, o.wys, &o.bgra[..4]), (300, 200, &[255; 4][..]));
        assert_eq!(proporcja(&p).unwrap(), Some(1.5));
        std::fs::remove_file(p).unwrap();
    }
}
