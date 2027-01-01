//! Podglądy zdjęć i pliki do druku. Zdjęcie klienta jest tylko czytane.
//!
//! Podglądy mają dwa poziomy. [`szybki`] bierze miniaturę zapisaną przez aparat i czyta zwykle
//! do 128 KB. [`dokladny`] czyta cały plik, ale JPG rozpakowuje od razu zmniejszony.
//! Obrót suwakiem i odbicia dokłada do podglądu [`obrobiony`]. Plik dla maszyny robi [`do_druku`].
//!
//! O rodzaju pliku decyduje zawartość, bo rozszerzenia bywają mylące. Kto co czyta: JPG turbojpeg,
//! HEIC i AVIF [`heif`], RAW [`raw`], PDF [`pdf`], resztę biblioteka `image`.

mod druk;
mod heif;
mod pdf;
mod raw;
mod skos;

#[cfg(test)]
mod formaty;

pub use druk::{Odbitka, Wydruk, do_druku};
pub use heif::sprawdz as sprawdz_heif;
pub use skos::obrobiony;

use fast_image_resize as fir;
use image::{ImageDecoder, metadata::Orientation};
use jiff::civil::DateTime;
use std::{
    fmt,
    io::{self, BufRead, BufReader, Cursor, Read, Seek},
    panic::{AssertUnwindSafe, catch_unwind},
    path::Path,
    sync::{Arc, Mutex, MutexGuard, Once},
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

/// Biblioteka, która wywróci się na dziwnym pliku, nie może zabrać ze sobą wątku kiosku.
fn ostroznie<T>(praca: impl FnOnce() -> Result<T, Blad>) -> Result<T, Blad> {
    catch_unwind(AssertUnwindSafe(praca)).unwrap_or_else(|_| Err(wada("błąd biblioteki")))
}

enum Rodzaj {
    Jpg,
    Heif,
    /// RAW albo zwykły TIFF, to się okaże dalej.
    Raw,
    Pdf,
    Inny,
}

fn rodzaj(poczatek: &[u8]) -> Rodzaj {
    if poczatek.starts_with(&[0xFF, 0xD8]) {
        Rodzaj::Jpg
    } else if heif::rozpoznaj(poczatek) {
        Rodzaj::Heif
    } else if raw::mozliwy(poczatek) {
        Rodzaj::Raw
    } else if pdf::rozpoznaj(poczatek) {
        Rodzaj::Pdf
    } else {
        Rodzaj::Inny
    }
}

fn rozszerzenie(plik: &Path, lista: &[&str]) -> bool {
    plik.extension().is_some_and(|r| lista.iter().any(|l| r.eq_ignore_ascii_case(l)))
}

/// Czy zamiast całego pliku wystarczy kawałek, który weźmie [`z_kawalka`]. To pliki RAW: mają po
/// kilkadziesiąt megabajtów, a zdjęcie w środku jeden albo dwa.
pub fn wystarczy_kawalek(plik: &Path) -> bool {
    const RAW: [&str; 24] = [
        "3fr", "arw", "cr2", "cr3", "crw", "dng", "erf", "fff", "gpr", "iiq", "kdc", "mef", "mos", "mrw", "nef", "nrw",
        "orf", "pef", "raf", "raw", "rw2", "rwl", "srw", "x3f",
    ];
    rozszerzenie(plik, &RAW)
}

/// Czy rozpakowanie całego zdjęcia trwa tak długo, że warto najpierw pokazać miniaturę, nawet gdy
/// plik jest mały.
pub fn ciezki(plik: &Path) -> bool {
    rozszerzenie(plik, &["heic", "heif", "hif", "avif"])
}

/// Miniatura zapisana w pliku. `None`, gdy plik jej nie ma albo nie można jej ufać.
pub fn szybki(plik: impl Read + Seek) -> Result<Option<Podglad>, Blad> {
    let mut plik = BufReader::with_capacity(64 << 10, plik);
    let rodzaj = rodzaj(plik.fill_buf()?);
    ostroznie(|| match rodzaj {
        Rodzaj::Jpg => miniatura_jpg(&mut plik),
        Rodzaj::Heif => {
            let heif = heif::Heif::z_pliku(&mut plik)?;
            let Some(mini) = heif.miniatura(0)? else { return Ok(None) };
            Ok(Some(mini.na_ekran().gotowy(Orientation::NoTransforms, heif.wymiary()?)))
        }
        Rodzaj::Raw => match raw::otworz(&mut plik)? {
            // Prawie każdy aparat ma w RAW zdjęcie 160 x 120.
            Some(raw) => podglad_raw(&raw, &mut plik, 160).map(Some),
            None => Ok(None),
        },
        Rodzaj::Pdf | Rodzaj::Inny => Ok(None),
    })
}

fn miniatura_jpg(plik: &mut (impl BufRead + Seek)) -> Result<Option<Podglad>, Blad> {
    let Some(naglowek) = naglowek_jpg(plik)? else { return Ok(None) };
    let Some(miniatura) = naglowek.exif.miniatura else { return Ok(None) };
    let Ok(m) = podglad_jpg(&miniatura, u32::MAX) else { return Ok(None) };
    Ok(m.bez_pasow(naglowek.wymiary).map(|m| m.gotowy(naglowek.exif.obrot, naglowek.wymiary)))
}

fn podglad_raw(raw: &raw::Raw, plik: &mut dyn heif::Plik, bok: u32) -> Result<Podglad, Blad> {
    let wymiary = raw.wymiary();
    let jpg = raw.wyjmij(plik, bok)?;
    let obraz = match podglad_jpg(&jpg, bok)?.bez_pasow(wymiary) {
        Some(obraz) => obraz,
        None => podglad_jpg(&raw.wyjmij(plik, u32::MAX)?, bok)?,
    };
    Ok(obraz.zmniejsz(bok)?.gotowy(raw.obrot, wymiary))
}

/// Podgląd z pliku, z którego nie trzeba czytać wszystkiego. `None`: jednak trzeba.
pub fn z_kawalka(mut plik: impl Read + Seek, bok: u32) -> Result<Option<Podglad>, Blad> {
    ostroznie(|| raw::otworz(&mut plik)?.map(|raw| podglad_raw(&raw, &mut plik, bok)).transpose())
}

/// Szerokość / wysokość po obrocie, z samego początku pliku. `None`: nie da się ustalić.
pub fn proporcja(plik: impl Read + Seek) -> Result<Option<f32>, Blad> {
    let mut plik = BufReader::with_capacity(16 << 10, plik);
    let rodzaj = rodzaj(plik.fill_buf()?);
    let (wymiary, obrot) = ostroznie(|| {
        Ok(match rodzaj {
            Rodzaj::Jpg => match naglowek_jpg(&mut plik)? {
                Some(n) => (n.wymiary, n.exif.obrot),
                None => ((0, 0), Orientation::NoTransforms),
            },
            Rodzaj::Heif => (heif::Heif::z_pliku(&mut plik)?.wymiary()?, Orientation::NoTransforms),
            // Kształty stron podaje [`strony_pdf`], razem z ich liczbą.
            Rodzaj::Pdf => ((0, 0), Orientation::NoTransforms),
            Rodzaj::Raw | Rodzaj::Inny => match raw_albo_nic(&rodzaj, &mut plik)? {
                Some(raw) => (raw.wymiary(), raw.obrot),
                None => {
                    plik.rewind()?;
                    let mut dekoder = czytnik(plik)?.into_decoder().map_err(wada)?;
                    (dekoder.dimensions(), dekoder.orientation().unwrap_or(Orientation::NoTransforms))
                }
            },
        })
    })?;
    let (szer, wys) = if na_bok(obrot) { (wymiary.1, wymiary.0) } else { wymiary };
    Ok((szer > 0 && wys > 0).then_some(szer as f32 / wys as f32))
}

fn raw_albo_nic(rodzaj: &Rodzaj, plik: &mut dyn heif::Plik) -> Result<Option<raw::Raw>, Blad> {
    if matches!(rodzaj, Rodzaj::Raw) { raw::otworz(plik) } else { Ok(None) }
}

fn na_bok(obrot: Orientation) -> bool {
    use Orientation::*;
    matches!(obrot, Rotate90 | Rotate270 | Rotate90FlipH | Rotate270FlipH)
}

/// Proporcje kolejnych stron PDF, najwyżej `ile`, i liczba wszystkich.
pub fn strony_pdf(dane: Arc<Vec<u8>>, ile: usize) -> Result<(Vec<f32>, usize), Blad> {
    ostroznie(|| pdf::strony(dane, ile))
}

/// Podgląd z całego pliku, dłuższy bok ma najwyżej `bok` pikseli. `strona` liczy się tylko w PDF.
pub fn dokladny(dane: Arc<Vec<u8>>, strona: usize, bok: u32) -> Result<Podglad, Blad> {
    ostroznie(|| match rodzaj(&dane) {
        Rodzaj::Jpg => {
            let naglowek = naglowek_jpg(&mut Cursor::new(&*dane))?.ok_or_else(|| wada("zły nagłówek JPG"))?;
            let obraz = podglad_jpg(&dane, bok)?.zmniejsz(bok)?;
            Ok(obraz.gotowy(naglowek.exif.obrot, naglowek.wymiary))
        }
        Rodzaj::Heif => {
            // Podglądy liczy kilka wątków naraz, więc jednego zdjęcia nie dzielimy.
            let heif = heif::Heif::z_pamieci(&dane, 0)?;
            let wymiary = heif.wymiary()?;
            let obraz = match heif.miniatura(bok)? {
                Some(mini) => mini,
                None => {
                    let _pamiec = druk::zajmij_pamiec(heif::pamiec(wymiary));
                    heif.rozpakuj()?
                }
            };
            Ok(obraz.zmniejsz(bok)?.na_ekran().gotowy(Orientation::NoTransforms, wymiary))
        }
        Rodzaj::Pdf => {
            let mut wymiary = (0, 0);
            let obraz = pdf::strona(dane, strona, |szer, wys| {
                wymiary = (szer.round().max(1.0) as u32, wys.round().max(1.0) as u32);
                bok as f32 / szer.max(wys)
            })?;
            Ok(obraz.na_ekran().gotowy(Orientation::NoTransforms, wymiary))
        }
        rodzaj @ (Rodzaj::Raw | Rodzaj::Inny) => {
            let mut plik = Cursor::new(&*dane);
            if let Some(raw) = raw_albo_nic(&rodzaj, &mut plik)? {
                return podglad_raw(&raw, &mut plik, bok);
            }
            let _blokada = jeden_naraz();
            let (Inny { obraz, obrot, .. }, oryginal) = match maly_jpeg2000(&dane, bok)? {
                Some(gotowy) => gotowy,
                None => {
                    let inny = inny_format(&dane)?;
                    let oryginal = (inny.obraz.szer, inny.obraz.wys);
                    (inny, oryginal)
                }
            };
            Ok(obraz.zmniejsz(bok)?.na_ekran().gotowy(obrot, oryginal))
        }
    })
}

/// JPEG 2000 w najmniejszej zapisanej wielkości, która wystarczy, i wymiary oryginału.
fn maly_jpeg2000(dane: &[u8], bok: u32) -> Result<Option<(Inny, (u32, u32))>, Blad> {
    use hayro_jpeg2000::{DecodeSettings, Image};
    let Ok(obraz) = Image::new(dane, &DecodeSettings::default()) else { return Ok(None) };
    let oryginal @ (szer, wys) = (obraz.width(), obraz.height());
    let skala = bok as f32 / szer.max(wys) as f32;
    if skala >= 1.0 {
        return Ok(None);
    }
    let cel = [szer, wys].map(|b| (b as f32 * skala).ceil().max(1.0) as u32);
    let ustawienia = DecodeSettings { target_resolution: Some(cel.into()), ..DecodeSettings::default() };
    let obraz = Image::new(dane, &ustawienia).map_err(wada)?;
    Ok(Some((z_dekodera(obraz)?, oryginal)))
}

/// PNG, BMP, TIFF, WebP i inne trzeba rozpakować w całości, więc tylko jeden naraz.
fn jeden_naraz() -> MutexGuard<'static, ()> {
    static JEDEN_NARAZ: Mutex<()> = Mutex::new(());
    JEDEN_NARAZ.lock().unwrap_or_else(|e| e.into_inner())
}

/// Czytnik biblioteki `image`, który zna też JPEG 2000 i JPEG XL.
fn czytnik<R: BufRead + Seek>(plik: R) -> io::Result<image::ImageReader<R>> {
    static DODATKI: Once = Once::new();
    DODATKI.call_once(|| {
        hayro_jpeg2000::integration::register_decoding_hook();
        jxl_oxide::integration::register_image_decoding_hook();
    });
    image::ImageReader::new(plik).with_guessed_format()
}

struct Inny {
    /// RGBA na białym tle.
    obraz: Obraz,
    obrot: Orientation,
    icc: Option<Vec<u8>>,
    exif: Option<Vec<u8>>,
}

fn inny_format(dane: &[u8]) -> Result<Inny, Blad> {
    let mut czytnik = czytnik(Cursor::new(dane))?;
    let mut limity = image::Limits::default();
    limity.max_alloc = Some(NAJWIECEJ_PAMIECI as u64);
    czytnik.limits(limity);
    z_dekodera(czytnik.into_decoder().map_err(wada)?)
}

fn z_dekodera(mut dekoder: impl ImageDecoder) -> Result<Inny, Blad> {
    let (szer, wys) = dekoder.dimensions();
    if szer as usize * wys as usize * 4 > NAJWIECEJ_PAMIECI {
        return Err(wada("zdjęcie jest za duże"));
    }
    let obrot = dekoder.orientation().unwrap_or(Orientation::NoTransforms);
    // Uszkodzony profil albo opis nie przekreśla dobrego zdjęcia.
    let icc = dekoder.icc_profile().unwrap_or_default();
    let exif = dekoder.exif_metadata().unwrap_or_default();
    let obraz = image::DynamicImage::from_decoder(dekoder).map_err(wada)?;
    let mut obraz = Obraz { szer, wys, piksele: obraz.into_rgba8().into_raw() };
    obraz.na_bialym();
    Ok(Inny { obraz, obrot, icc, exif })
}

struct NaglowekJpg {
    wymiary: (u32, u32),
    exif: Exif,
}

/// To, co jest nam potrzebne z opisu dołączonego przez aparat.
struct Exif {
    obrot: Orientation,
    miniatura: Option<Vec<u8>>,
    zrobione: Option<DateTime>,
    /// Kolory Adobe RGB. Aparaty oznaczają je często tylko tutaj, bez profilu w pliku.
    adobe_rgb: bool,
}

impl Default for Exif {
    fn default() -> Self {
        Self { obrot: Orientation::NoTransforms, miniatura: None, zrobione: None, adobe_rgb: false }
    }
}

/// Przechodzi po segmentach JPG do wymiarów, przeskakując duże wstawki bez czytania.
fn naglowek_jpg(plik: &mut (impl BufRead + Seek)) -> Result<Option<NaglowekJpg>, Blad> {
    let mut poczatek = [0; 2];
    plik.read_exact(&mut poczatek)?;
    if poczatek != [0xFF, 0xD8] {
        return Ok(None);
    }
    let mut exif = None;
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
            0xE1 if exif.is_none() => {
                let mut tresc = vec![0; dlugosc.into()];
                plik.read_exact(&mut tresc)?;
                if let Some(tiff) = tresc.strip_prefix(b"Exif\0\0") {
                    exif = Some(czytaj_exif(tiff.to_vec()));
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
                return Ok(Some(NaglowekJpg { wymiary: (szer, wys), exif: exif.unwrap_or_default() }));
            }
            0xD9 | 0xDA => return Ok(None),
            _ => plik.seek_relative(dlugosc.into())?,
        }
    }
}

fn czytaj_exif(tiff: Vec<u8>) -> Exif {
    use exif::{In, Reader, Tag, Value};
    let wynik = Reader::new().continue_on_error(true).read_raw(tiff);
    // Uszkodzone pole w środku nie może odebrać informacji o obrocie.
    let Ok(exif) = wynik.or_else(|e| e.distill_partial_result(|_| ())) else {
        return Exif::default();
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
    let tekst = |pole| match &exif.get_field(pole, In::PRIMARY)?.value {
        Value::Ascii(teksty) => teksty.first().map(Vec::as_slice),
        _ => None,
    };
    let zrobione = || {
        // Aparat bez ustawionego zegara wpisuje same zera. To nie jest data.
        let d = exif::DateTime::from_ascii(tekst(Tag::DateTimeOriginal)?).ok()?;
        let [miesiac, dzien, godzina, minuta, sekunda] =
            [d.month, d.day, d.hour, d.minute, d.second].map(|x| i8::try_from(x).ok());
        let rok = i16::try_from(d.year).ok().filter(|&r| r > 1900)?;
        DateTime::new(rok, miesiac?, dzien?, godzina?, minuta?, sekunda?, 0).ok()
    };
    Exif {
        obrot,
        miniatura: miniatura(),
        zrobione: zrobione(),
        adobe_rgb: tekst(Tag::InteroperabilityIndex).is_some_and(|t| t.starts_with(b"R03")),
    }
}

/// Rozpakowuje JPG w najmniejszej skali, w której dłuższy bok ma jeszcze co najmniej `bok`.
fn podglad_jpg(dane: &[u8], bok: u32) -> Result<Obraz, Blad> {
    let (mut obraz, cmyk) = rozpakuj_jpg(dane, PixelFormat::BGRA, |szer, wys| szer.max(wys) >= bok)?;
    if cmyk {
        for p in obraz.piksele.as_chunks_mut::<4>().0 {
            let [r, g, b] = cmyk_bez_profilu(*p);
            *p = [b, g, r, 255];
        }
    }
    Ok(obraz)
}

/// Programy graficzne zapisują CMYK odwrotnie: 255 to brak farby.
/// Do podglądu wystarczy proste przeliczenie, druk używa profilu kolorów.
fn cmyk_bez_profilu([c, m, y, k]: [u8; 4]) -> [u8; 3] {
    [c, m, y].map(|f| (u32::from(f) * u32::from(k) / 255) as u8)
}

/// Najmniejsza skala, w której JPG da się rozpakować od razu, a `wystarczy` ją przyjmuje.
fn skala_jpg((szer, wys): (u32, u32), wystarczy: impl Fn(u32, u32) -> bool) -> ScalingFactor {
    [8, 4, 2]
        .map(|m| ScalingFactor::new(1, m))
        .into_iter()
        .find(|s| wystarczy(s.scale(szer as usize) as u32, s.scale(wys as usize) as u32))
        .unwrap_or(ScalingFactor::ONE)
}

/// Rozpakowuje JPG do podanego układu, a CMYK zawsze do czterech farb. Drugi wynik: to CMYK.
fn rozpakuj_jpg(
    dane: &[u8],
    format: PixelFormat,
    wystarczy: impl Fn(u32, u32) -> bool,
) -> Result<(Obraz, bool), Blad> {
    let mut d = Decompressor::new().map_err(wada)?;
    // Lekko uszkodzone zdjęcie lepiej pokazać, niż ukryć.
    d.set_accept_warnings(true);
    d.set_max_memory(Some(NAJWIECEJ_PAMIECI)).map_err(wada)?;
    d.set_scan_limit(500).map_err(wada)?;
    let h = d.read_header(dane).map_err(wada)?;
    let skala = match h.is_lossless {
        true => ScalingFactor::ONE,
        false => skala_jpg((h.width as u32, h.height as u32), wystarczy),
    };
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
        format: if cmyk { PixelFormat::CMYK } else { format },
    };
    d.decompress(dane, obraz.as_deref_mut()).map_err(wada)?;
    Ok((Obraz { szer: h2.width as u32, wys: h2.height as u32, piksele: obraz.pixels }, cmyk))
}

/// Cztery bajty na piksel.
struct Obraz {
    szer: u32,
    wys: u32,
    piksele: Vec<u8>,
}

impl Obraz {
    /// Przezroczyste miejsca na papierze będą białe.
    fn na_bialym(&mut self) {
        for p in self.piksele.as_chunks_mut::<4>().0 {
            if p[3] != 255 {
                let a = u32::from(p[3]);
                for k in &mut p[..3] {
                    *k = ((u32::from(*k) * a + 255 * (255 - a) + 127) / 255) as u8;
                }
                p[3] = 255;
            }
        }
    }

    /// RGBA na BGRA, którego chce karta graficzna.
    fn na_ekran(mut self) -> Self {
        self.piksele.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p.swap(0, 2));
        self
    }

    /// Miniatura zdjęcia o podanych wymiarach. Aparat często wpisuje zdjęcie 3:2 w miniaturę 4:3
    /// i dodaje czarne pasy. `None`: miniatura jest ułożona inaczej niż zdjęcie.
    fn bez_pasow(self, (szer, wys): (u32, u32)) -> Option<Self> {
        let (mini, cale) = (self.szer as f32 / self.wys as f32, szer as f32 / wys as f32);
        if (mini > 1.0) != (cale > 1.0) && (mini / cale - 1.0).abs() > 0.1 {
            return None;
        }
        if (mini / cale - 1.0).abs() <= 0.02 {
            return Some(self);
        }
        let (s, w) = if mini > cale {
            ((self.wys as f32 * cale).round() as u32, self.wys)
        } else {
            (self.szer, (self.szer as f32 / cale).round() as u32)
        };
        Some(self.wytnij_srodek(s.max(1), w.max(1)))
    }

    fn zmniejsz(self, bok: u32) -> Result<Self, Blad> {
        let dluzszy = self.szer.max(self.wys);
        if dluzszy <= bok {
            return Ok(self);
        }
        let skala = |x: u32| ((u64::from(x) * u64::from(bok) + u64::from(dluzszy) / 2) / u64::from(dluzszy)).max(1) as u32;
        let (szer, wys) = (skala(self.szer), skala(self.wys));
        let zrodlo = fir::images::Image::from_vec_u8(self.szer, self.wys, self.piksele, fir::PixelType::U8x4)
            .map_err(wada)?;
        let mut cel = fir::images::Image::new(szer, wys, fir::PixelType::U8x4);
        let opcje = fir::ResizeOptions::new()
            .resize_alg(fir::ResizeAlg::Convolution(fir::FilterType::Hamming))
            .use_alpha(false);
        fir::Resizer::new().resize(&zrodlo, &mut cel, &opcje).map_err(wada)?;
        Ok(Self { szer, wys, piksele: cel.into_vec() })
    }

    fn wytnij_srodek(self, szer: u32, wys: u32) -> Self {
        let (x, y) = ((self.szer - szer) / 2, (self.wys - wys) / 2);
        let piksele = (y..y + wys)
            .flat_map(|w| {
                let od = ((w * self.szer + x) * 4) as usize;
                &self.piksele[od..od + szer as usize * 4]
            })
            .copied()
            .collect();
        Self { szer, wys, piksele }
    }

    /// Odbicie w lustrze: lewa strona z prawą, góra z dołem.
    fn odbity(mut self, poziomo: bool, pionowo: bool) -> Self {
        let piksele = self.piksele.as_chunks_mut::<4>().0;
        if pionowo {
            piksele.reverse();
        }
        // Odwrócenie całości zamienia też lewą stronę z prawą.
        if poziomo != pionowo {
            piksele.chunks_exact_mut(self.szer as usize).for_each(|wiersz| wiersz.reverse());
        }
        self
    }

    /// Zdjęcie pośrodku białej kartki. Kartka nie może być mniejsza od zdjęcia.
    fn na_kartce(self, (szer, wys): (u32, u32)) -> Self {
        let (szer, wys) = (szer.max(self.szer), wys.max(self.wys));
        let mut piksele = vec![255; (szer * wys * 4) as usize];
        let (x, y) = (((szer - self.szer) / 2) as usize, ((wys - self.wys) / 2) as usize);
        let dlugosc = self.szer as usize * 4;
        for (nr, wiersz) in self.piksele.chunks_exact(dlugosc).enumerate() {
            let od = ((y + nr) * szer as usize + x) * 4;
            piksele[od..od + dlugosc].copy_from_slice(wiersz);
        }
        Self { szer, wys, piksele }
    }

    fn gotowy(self, obrot: Orientation, oryginal: (u32, u32)) -> Podglad {
        let oryginal = if na_bok(obrot) { (oryginal.1, oryginal.0) } else { oryginal };
        let Obraz { szer, wys, piksele } = self.obrocony(obrot);
        Podglad { szer, wys, bgra: piksele, oryginal }
    }

    fn obrocony(self, obrot: Orientation) -> Self {
        use Orientation::*;
        if obrot == NoTransforms {
            return self;
        }
        let (s, w) = (self.szer as usize, self.wys as usize);
        let (nowa_s, nowa_w) = if na_bok(obrot) { (w, s) } else { (s, w) };
        let stare = self.piksele.as_chunks::<4>().0;
        let mut piksele = Vec::with_capacity(self.piksele.len());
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
                piksele.extend_from_slice(&stare[zy * s + zx]);
            }
        }
        Self { szer: nowa_s as u32, wys: nowa_w as u32, piksele }
    }
}

#[cfg(test)]
mod testy {
    use super::*;
    use std::{fs::File, path::Path};

    fn szybki(plik: &Path) -> Result<Option<Podglad>, Blad> {
        super::szybki(File::open(plik)?)
    }

    fn proporcja(plik: &Path) -> Result<Option<f32>, Blad> {
        super::proporcja(File::open(plik)?)
    }

    /// 3 x 2 piksele, każdy inny.
    fn probny() -> image::DynamicImage {
        image::RgbaImage::from_fn(3, 2, |x, y| image::Rgba([x as u8 * 50, y as u8 * 90, 7, 255])).into()
    }

    fn dokladny(plik: &Path, bok: u32) -> Result<Podglad, Blad> {
        super::dokladny(std::fs::read(plik)?.into(), 0, bok)
    }

    #[test]
    fn obroty_takie_same_jak_w_bibliotece_image() {
        for exif in 1..=8 {
            let obrot = Orientation::from_exif(exif).unwrap();
            let mut wzor = probny();
            wzor.apply_orientation(obrot);
            let p = Obraz { szer: 3, wys: 2, piksele: probny().into_rgba8().into_raw() }.gotowy(obrot, (3000, 2000));
            assert_eq!((p.szer, p.wys), (wzor.width(), wzor.height()), "exif {exif}");
            assert_eq!(p.bgra, wzor.into_rgba8().into_raw(), "exif {exif}");
            assert_eq!(p.oryginal.0 > p.oryginal.1, exif < 5);
        }
    }

    pub fn jpg(szer: usize, wys: usize, format: PixelFormat, piksel: &[u8]) -> Vec<u8> {
        let pixels = piksel.repeat(szer * wys);
        let pitch = szer * piksel.len();
        let obraz = turbojpeg::Image { pixels: &pixels[..], width: szer, pitch, height: wys, format };
        turbojpeg::compress(obraz, 90, turbojpeg::Subsamp::None).unwrap().to_vec()
    }

    /// Wstawia po SOI blok EXIF z obrotem i miniaturą.
    pub fn z_exif(jpg: &[u8], obrot: u8, miniatura: &[u8]) -> Vec<u8> {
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
