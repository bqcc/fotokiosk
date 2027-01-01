//! Zdjęcie dla maszyny: JPG taki, jaki już drukowała w zleceniach próbnych 654 i 655.
//! Najwyżej wielkości odbitki, w kolorach sRGB, bez opisu z aparatu i bez profilu.

use super::*;
use moxcms::{ColorProfile, DataColorSpace, Layout, ProfileText, TransformOptions};
use rdzen::{
    kadr::{Kadr, Kadrowanie, kladzie_poziomo},
    obrobka::{Obrobka, Obrot},
};
use skos::{Poza, Skos};
use std::{
    path::PathBuf,
    sync::{Condvar, LazyLock},
};
use turbojpeg::{Compressor, Subsamp};

/// Wymiary odbitki w pikselach i jakość pliku.
#[derive(Clone, Copy, Debug)]
pub struct Odbitka {
    pub dluzszy: u32,
    pub krotszy: u32,
    pub jakosc: u8,
}

pub struct Wydruk {
    pub jpg: Vec<u8>,
    pub szer: u32,
    pub wys: u32,
    /// Kiedy zrobiono zdjęcie, według zegara aparatu.
    pub zrobione: Option<DateTime>,
}

/// Tyle razy większy od odbitki musi zostać obraz rozpakowany w pomniejszeniu.
/// Ostatnie zmniejszenie robi dokładniejszy filtr, więc nie widać różnicy.
const ZAPAS: f64 = 2.0;

/// Kadr to ułamki zdjęcia obróconego zgodnie z EXIF, a potem odbitego. Przy obrocie suwakiem
/// stoi prosto na obróconym zdjęciu. `strona` liczy się tylko w PDF.
pub fn do_druku(dane: &Arc<Vec<u8>>, strona: usize, kadr: Kadrowanie, obrobka: Obrobka, odbitka: Odbitka) -> Result<Wydruk, Blad> {
    let dobry = match kadr {
        Kadrowanie::Wytnij(k) if obrobka.kat == 0.0 => k.poprawny(),
        Kadrowanie::Wytnij(k) | Kadrowanie::Pelny { kadr: Some(k), .. } => k.sensowny(),
        Kadrowanie::Cale | Kadrowanie::Pelny { kadr: None, .. } => true,
    };
    if !dobry || !obrobka.poprawna() {
        return Err(wada("kadr wychodzi poza zdjęcie"));
    }
    let robota = Robota { kadr, obrobka, odbitka };
    match rodzaj(dane) {
        Rodzaj::Jpg => z_jpg(dane, Orientation::NoTransforms, robota),
        Rodzaj::Heif => z_heif(dane, robota),
        Rodzaj::Pdf => z_pdf(dane.clone(), strona, robota),
        rodzaj @ (Rodzaj::Raw | Rodzaj::Inny) => {
            let mut plik = Cursor::new(&**dane);
            match raw_albo_nic(&rodzaj, &mut plik)? {
                Some(raw) => {
                    let mut wydruk = z_jpg(&raw.wyjmij(&mut plik, u32::MAX)?, raw.obrot, robota)?;
                    // Opis pliku RAW jest na początku, przed zdjęciem.
                    let opis = || czytaj_exif(dane[..dane.len().min(1 << 20)].to_vec()).zrobione;
                    wydruk.zrobione = wydruk.zrobione.or_else(opis);
                    Ok(wydruk)
                }
                None => z_innego(dane, robota),
            }
        }
    }
}

/// Czego klient chce od zdjęcia.
#[derive(Clone, Copy)]
struct Robota {
    kadr: Kadrowanie,
    obrobka: Obrobka,
    odbitka: Odbitka,
}

/// `obrot` obowiązuje, gdy nie ma go w samym JPG.
fn z_jpg(dane: &[u8], obrot: Orientation, robota: Robota) -> Result<Wydruk, Blad> {
    // Ucięty plik daje się rozpakować, tylko reszta zdjęcia jest szara.
    let icc = profil_z_jpg(dane).ok_or_else(|| wada("plik jest niepełny"))?;
    let naglowek = naglowek_jpg(&mut Cursor::new(dane))?.ok_or_else(|| wada("zły nagłówek JPG"))?;
    let obrot = if naglowek.exif.obrot == Orientation::NoTransforms { obrot } else { naglowek.exif.obrot };
    let plan = Plan::nowy(naglowek.wymiary, obrot, robota)?;
    let wystarczy = |szer: u32, wys: u32| {
        plan.szer * f64::from(szer) >= ZAPAS * f64::from(plan.cel.0)
            && plan.wys * f64::from(wys) >= ZAPAS * f64::from(plan.cel.1)
    };
    let skala = skala_jpg(naglowek.wymiary, wystarczy);
    let (szer, wys) = naglowek.wymiary;
    let _pamiec = zajmij_pamiec(skala.scale(szer as usize) * skala.scale(wys as usize) * 4);

    let (obraz, cmyk) = rozpakuj_jpg(dane, PixelFormat::RGBA, wystarczy)?;
    let mut maly = plan.wytnij(obraz)?;
    if cmyk {
        z_cmyk(&mut maly, profil(&icc, DataColorSpace::Cmyk));
    } else if let Some(profil) = profil(&icc, DataColorSpace::Rgb) {
        na_srgb(&mut maly, &profil);
    } else if icc.is_empty() && naglowek.exif.adobe_rgb {
        na_srgb(&mut maly, &ColorProfile::new_adobe_rgb());
    }
    plan.zapisz(maly, robota.odbitka.jakosc, naglowek.exif.zrobione)
}

/// Ucięty JPEG 2000 i JPEG XL dają się rozpakować bez błędu, tylko mniej wyraźnie.
fn caly_inny(dane: &[u8]) -> bool {
    let strumien = dane.starts_with(b"\xFF\x4F\xFF\x51");
    if strumien || dane.get(4..8) == Some(b"jP  ") {
        // Znacznik końca nie może wystąpić w danych obrazu.
        return (strumien || heif::caly(dane)) && memchr::memmem::rfind(dane, b"\xFF\xD9").is_some();
    }
    if dane.starts_with(b"\xFF\x0A") || dane.get(4..8) == Some(b"JXL ") {
        return jxl_oxide::JxlImage::builder().read(dane).is_ok_and(|obraz| obraz.is_loading_done());
    }
    true
}

fn z_innego(dane: &[u8], robota: Robota) -> Result<Wydruk, Blad> {
    if !caly_inny(dane) {
        return Err(wada("plik jest niepełny"));
    }
    let _blokada = jeden_naraz();
    let Inny { obraz, obrot, icc, exif } = inny_format(dane)?;
    let plan = Plan::nowy((obraz.szer, obraz.wys), obrot, robota)?;
    let mut maly = plan.wytnij(obraz)?;
    if let Some(profil) = icc.and_then(|icc| profil(&icc, DataColorSpace::Rgb)) {
        na_srgb(&mut maly, &profil);
    }
    let exif = exif.map(|e| czytaj_exif(e.strip_prefix(b"Exif\0\0").unwrap_or(&e).to_vec()));
    plan.zapisz(maly, robota.odbitka.jakosc, exif.and_then(|e| e.zrobione))
}

fn z_heif(dane: &[u8], robota: Robota) -> Result<Wydruk, Blad> {
    if !heif::caly(dane) {
        return Err(wada("plik jest niepełny"));
    }
    let heif = heif::Heif::z_pamieci(dane, 4)?;
    let wymiary = heif.wymiary()?;
    let plan = Plan::nowy(wymiary, Orientation::NoTransforms, robota)?;
    let _pamiec = zajmij_pamiec(heif::pamiec(wymiary));
    let mut maly = plan.wytnij(heif.rozpakuj()?)?;
    if let Some(profil) = heif.icc().and_then(|icc| profil(&icc, DataColorSpace::Rgb)) {
        na_srgb(&mut maly, &profil);
    }
    plan.zapisz(maly, robota.odbitka.jakosc, heif.exif().and_then(|e| czytaj_exif(e).zrobione))
}

fn z_pdf(dane: Arc<Vec<u8>>, strona: usize, robota: Robota) -> Result<Wydruk, Blad> {
    // Strona nie ma pikseli, więc rysujemy ją tak dużą, żeby kadr miał wielkość odbitki.
    const NAJWIEKSZY_BOK: f32 = 12_000.0;
    let mut plan = None;
    let _blokada = jeden_naraz();
    let obraz = pdf::strona(dane, strona, |szer, wys| {
        let na_miare = NAJWIEKSZY_BOK / szer.max(wys);
        let duza = [szer, wys].map(|b| (b * na_miare).round().max(1.0) as u32);
        let gotowy = Plan::nowy(duza.into(), Orientation::NoTransforms, robota);
        let skala = gotowy.as_ref().map_or(1.0, |p| (f64::from(p.cel.0) / (p.szer * f64::from(duza[0]))) as f32);
        plan = Some(gotowy);
        na_miare * skala.min(1.0)
    })?;
    let plan = plan.ok_or_else(|| wada("pdf: pusta strona"))??;
    plan.zapisz(plan.wytnij(obraz)?, robota.odbitka.jakosc, None)
}

// ---- rozmiar i położenie

/// Co wyciąć z pliku i do jakiej wielkości zmniejszyć. Wszystko w układzie pliku,
/// czyli przed obrotem.
struct Plan {
    /// Ułamki pliku.
    x: f64,
    y: f64,
    szer: f64,
    wys: f64,
    cel: (u32, u32),
    obrot: Orientation,
    obrobka: Obrobka,
    /// Obrót suwakiem: z wyciętego kawałka, już odbitego, na gotowy kadr.
    skos: Option<Skos>,
    poza: Poza,
    /// Biała kartka pod całym zdjęciem, już po obrocie.
    kartka: Option<(u32, u32)>,
}

impl Plan {
    fn nowy(plik: (u32, u32), obrot: Orientation, robota: Robota) -> Result<Self, Blad> {
        let na_bok = na_bok(obrot);
        let zamien = |(a, b): (u32, u32)| if na_bok { (b, a) } else { (a, b) };
        let (szer, wys) = zamien(plik);
        let (szer, wys) = (f64::from(szer), f64::from(wys));
        let Robota { obrobka, odbitka, .. } = robota;
        let skosny = Obrot::nowy((szer / wys) as f32, obrobka.kat);
        let (cale, granice) = (Kadr { x: 0.0, y: 0.0, szer: 1.0, wys: 1.0 }, skosny.granice());
        let (kadr, robota) = match robota.kadr {
            // Laborant nie skadruje za klienta obróconego zdjęcia, bo miałoby puste rogi.
            Kadrowanie::Cale if !skosny.prosto() => {
                let (a, b) = (odbitka.dluzszy as f32, odbitka.krotszy as f32);
                let papier = if szer >= wys { a / b } else { b / a };
                let kadr = Kadr::domyslny((szer / wys) as f32, papier).dopasowany(&skosny);
                (kadr, Robota { kadr: Kadrowanie::Wytnij(kadr), ..robota })
            }
            Kadrowanie::Cale => (cale, robota),
            Kadrowanie::Wytnij(k) => (k.dopasowany(&skosny), robota),
            Kadrowanie::Pelny { kadr, .. } => (kadr.map_or(granice, |k| k.w_granicach(granice)), robota),
        };
        let [x, y, k_szer, k_wys] = [kadr.x, kadr.y, kadr.szer, kadr.wys].map(f64::from);
        // Zaokrąglenia mogły wysunąć prosty kadr o włos poza zdjęcie.
        let prosty = [x, y, x + k_szer, y + k_wys].map(|v| v.clamp(0.0, 1.0));
        let (cel, kartka) = match skosny.prosto() {
            true => rozmiar((prosty[2] - prosty[0]) * szer, (prosty[3] - prosty[1]) * wys, robota)?,
            false => rozmiar(k_szer * szer, k_wys * wys, robota)?,
        };
        let (kawalek, cel, skos) = if skosny.prosto() {
            (prosty, cel, None)
        } else {
            // Kawałek zdjęcia pod obróconym kadrem, od razu w gęstości odbitki, i kilka pikseli
            // zapasu dla filtra.
            const ZAPAS_FILTRA: f64 = 3.0;
            let gestosc = f64::from(cel.0) / (k_szer * szer);
            let rogi = [(x, y), (x + k_szer, y), (x, y + k_wys), (x + k_szer, y + k_wys)].map(|(x, y)| skosny.na_zdjeciu(x, y));
            let os = |v: [f64; 4], bok: f64| {
                let zapas = ZAPAS_FILTRA / (bok * gestosc);
                let od = (v.iter().copied().fold(f64::INFINITY, f64::min) - zapas).clamp(0.0, 1.0);
                let do_ = (v.iter().copied().fold(f64::NEG_INFINITY, f64::max) + zapas).clamp(0.0, 1.0);
                if do_ > od { (od, do_) } else { (0.0, 1.0) }
            };
            let ((x1, x2), (y1, y2)) = (os(rogi.map(|r| r.0), szer), os(rogi.map(|r| r.1), wys));
            let pikseli = |ile: f64, bok: f64| (ile * bok * gestosc).round().max(1.0);
            let (p_szer, p_wys) = (pikseli(x2 - x1, szer), pikseli(y2 - y1, wys));
            let skos = Skos::nowy(cel, |u, v| {
                let (a, b) = skosny.na_zdjeciu(x + u * k_szer, y + v * k_wys);
                ((a - x1) / (x2 - x1) * p_szer, (b - y1) / (y2 - y1) * p_wys)
            });
            ([x1, y1, x2, y2], (p_szer as u32, p_wys as u32), Some(skos))
        };
        // W pliku zdjęcie nie jest jeszcze odbite.
        let przed_odbiciem = |x: f64, y: f64| {
            w_pliku(obrot, if obrobka.poziomo { 1.0 - x } else { x }, if obrobka.pionowo { 1.0 - y } else { y })
        };
        let (a, b) = (przed_odbiciem(kawalek[0], kawalek[1]), przed_odbiciem(kawalek[2], kawalek[3]));
        Ok(Self {
            x: a.0.min(b.0),
            y: a.1.min(b.1),
            szer: (a.0 - b.0).abs(),
            wys: (a.1 - b.1).abs(),
            cel: zamien(cel),
            obrot,
            obrobka,
            skos,
            poza: if kartka.is_some() { Poza::Biale } else { Poza::Nic },
            kartka,
        })
    }

    fn wytnij(&self, obraz: Obraz) -> Result<Obraz, Blad> {
        let (s, w) = (f64::from(obraz.szer), f64::from(obraz.wys));
        let zrodlo = fir::images::Image::from_vec_u8(obraz.szer, obraz.wys, obraz.piksele, fir::PixelType::U8x4)
            .map_err(wada)?;
        let (x, y) = (self.x * s, self.y * w);
        let opcje = fir::ResizeOptions::new()
            .resize_alg(fir::ResizeAlg::Convolution(fir::FilterType::CatmullRom))
            .crop(x, y, (self.szer * s).min(s - x), (self.wys * w).min(w - y))
            .use_alpha(false);
        let mut cel = fir::images::Image::new(self.cel.0, self.cel.1, fir::PixelType::U8x4);
        fir::Resizer::new().resize(&zrodlo, &mut cel, &opcje).map_err(wada)?;
        Ok(Obraz { szer: self.cel.0, wys: self.cel.1, piksele: cel.into_vec() })
    }

    fn zapisz(&self, obraz: Obraz, jakosc: u8, zrobione: Option<DateTime>) -> Result<Wydruk, Blad> {
        let mut obraz = obraz.obrocony(self.obrot).odbity(self.obrobka.poziomo, self.obrobka.pionowo);
        if let Some(skos) = &self.skos {
            let piksele = skos.zrob(&obraz.piksele, (obraz.szer, obraz.wys), self.poza, true);
            obraz = Obraz { szer: skos.wynik.0, wys: skos.wynik.1, piksele };
        }
        if let Some(kartka) = self.kartka {
            obraz = obraz.na_kartce(kartka);
        }
        let Obraz { szer, wys, piksele } = obraz;
        let mut koder = Compressor::new().map_err(wada)?;
        koder.set_quality(jakosc.into()).map_err(wada)?;
        koder.set_subsamp(Subsamp::Sub2x2).map_err(wada)?;
        let mut jpg = koder
            .compress_to_vec(turbojpeg::Image {
                pixels: &piksele[..],
                width: szer as usize,
                pitch: szer as usize * 4,
                height: wys as usize,
                format: PixelFormat::RGBX,
            })
            .map_err(wada)?;
        // Jak w plikach SPC: jednostka „na cal”, a wartości 0 x 0.
        if jpg.get(2..4) != Some(&[0xFF, 0xE0]) || jpg.get(6..11) != Some(b"JFIF\0") {
            return Err(wada("nieoczekiwany nagłówek zapisanego JPG"));
        }
        jpg[13..18].copy_from_slice(&[1, 0, 0, 0, 0]);
        Ok(Wydruk { jpg, szer, wys, zrobione })
    }
}

type Wymiary = (u32, u32);

/// Rozmiar zdjęcia albo kadru `szer` x `wys` w pliku, już po obrocie, i rozmiar białej
/// kartki, gdy zdjęcie ma być na niej całe.
fn rozmiar(szer: f64, wys: f64, robota: Robota) -> Result<(Wymiary, Option<Wymiary>), Blad> {
    let (dluzszy, krotszy) = (f64::from(robota.odbitka.dluzszy), f64::from(robota.odbitka.krotszy));
    let poziomo = match robota.kadr {
        Kadrowanie::Pelny { w_poprzek, .. } => kladzie_poziomo(szer / wys) != w_poprzek,
        Kadrowanie::Cale | Kadrowanie::Wytnij(_) => szer >= wys,
    };
    let (os, ow) = if poziomo { (dluzszy, krotszy) } else { (krotszy, dluzszy) };
    let calkowite = |s: f64, w: f64| (s.round().max(1.0) as u32, w.round().max(1.0) as u32);
    match robota.kadr {
        Kadrowanie::Wytnij(_) => {
            if (szer / wys / (os / ow) - 1.0).abs() > 0.02 {
                return Err(wada("kadr ma inne proporcje niż odbitka"));
            }
            // Małego kadru nie powiększamy, zrobi to maszyna.
            Ok((if szer >= os && wys >= ow { calkowite(os, ow) } else { calkowite(szer, wys) }, None))
        }
        Kadrowanie::Cale => {
            // Całe zdjęcie ma zakryć odbitkę, żeby po kadrowaniu przez laboranta zostało pełne
            // 320 dpi. Bardzo długą panoramę ograniczamy do dwóch długości odbitki.
            let skala = (os / szer).max(ow / wys).min(1.0).min(2.0 * dluzszy / szer.max(wys));
            Ok((calkowite(szer * skala, wys * skala), None))
        }
        Kadrowanie::Pelny { .. } => {
            let skala = (os / szer).min(ow / wys);
            // Małego zdjęcia nie powiększamy. Mniejsza jest wtedy kartka, a paski takie same.
            let (zdjecie, kartka) = if skala <= 1.0 { (skala, 1.0) } else { (1.0, 1.0 / skala) };
            Ok((calkowite(szer * zdjecie, wys * zdjecie), Some(calkowite(os * kartka, ow * kartka))))
        }
    }
}

/// Punkt widoczny na ekranie -> ten sam punkt w pliku. Ułamki, jak w [`Obraz::obrocony`].
fn w_pliku(obrot: Orientation, x: f64, y: f64) -> (f64, f64) {
    use Orientation::*;
    match obrot {
        NoTransforms => (x, y),
        FlipHorizontal => (1.0 - x, y),
        Rotate180 => (1.0 - x, 1.0 - y),
        FlipVertical => (x, 1.0 - y),
        Rotate90FlipH => (y, x),
        Rotate90 => (y, 1.0 - x),
        Rotate270FlipH => (1.0 - y, 1.0 - x),
        Rotate270 => (1.0 - y, x),
    }
}

// ---- kolory. Maszyna nie dostaje profilu, więc przeliczenie musi zrobić program.

/// Profil podanego rodzaju. Uszkodzony albo innego rodzaju nie przekreśla zdjęcia.
fn profil(icc: &[u8], rodzaj: DataColorSpace) -> Option<ColorProfile> {
    let profil = ColorProfile::new_from_slice(icc).ok()?;
    let nazwa = match &profil.description {
        Some(ProfileText::PlainString(n)) => n.as_str(),
        Some(ProfileText::Localizable(n)) => n.first().map_or("", |n| &n.value),
        Some(ProfileText::Description(n)) => &n.ascii_string,
        None => "",
    };
    // Zdjęcie jest już w sRGB, a przeliczenie dodałoby tylko błędy zaokrągleń.
    (profil.color_space == rodzaj && !nazwa.contains("sRGB")).then_some(profil)
}

fn na_srgb(obraz: &mut Obraz, z: &ColorProfile) -> bool {
    let srgb = ColorProfile::new_srgb();
    let Ok(przelicz) = z.create_transform_8bit(Layout::Rgba, &srgb, Layout::Rgba, TransformOptions::default()) else {
        return false;
    };
    let mut wynik = vec![0; obraz.piksele.len()];
    let gotowe = przelicz.transform(&obraz.piksele, &mut wynik).is_ok();
    if gotowe {
        obraz.piksele = wynik;
    }
    gotowe
}

fn z_cmyk(obraz: &mut Obraz, z_pliku: Option<ColorProfile>) {
    /// Profil druku z Windows, dla zdjęć bez własnego.
    static DOMYSLNY: LazyLock<Option<ColorProfile>> = LazyLock::new(|| {
        let windows = PathBuf::from(std::env::var_os("SystemRoot")?);
        let plik = windows.join(r"System32\spool\drivers\color\RSWOP.icm");
        profil(&std::fs::read(plik).ok()?, DataColorSpace::Cmyk)
    });
    let odwroc = |obraz: &mut Obraz| obraz.piksele.iter_mut().for_each(|f| *f = 255 - *f);
    if let Some(profil) = z_pliku.as_ref().or(DOMYSLNY.as_ref()) {
        odwroc(obraz);
        if na_srgb(obraz, profil) {
            return;
        }
        odwroc(obraz);
    }
    for p in obraz.piksele.as_chunks_mut::<4>().0 {
        let [r, g, b] = cmyk_bez_profilu(*p);
        *p = [r, g, b, 255];
    }
}

// ---- plik i pamięć

/// Profil kolorów z JPG, pusty, gdy go nie ma. `None`: plik jest ucięty, bo za danymi
/// obrazu nie ma znacznika końca.
fn profil_z_jpg(b: &[u8]) -> Option<Vec<u8>> {
    let mut czesci = Vec::new();
    let mut p = 2;
    loop {
        let &[0xFF, znacznik] = b.get(p..p + 2)? else { return None };
        if znacznik == 0xFF {
            p += 1;
            continue;
        }
        let dlugosc = usize::from(u16::from_be_bytes(b.get(p + 2..p + 4)?.try_into().ok()?));
        let tresc = b.get(p + 4..p + 2 + dlugosc.max(2))?;
        p += 2 + dlugosc;
        match znacznik {
            // Duży profil jest podzielony na ponumerowane części.
            0xE2 => czesci.extend(tresc.strip_prefix(b"ICC_PROFILE\0").and_then(|c| Some((c.first()?, c.get(2..)?)))),
            0xDA => {
                b[p..].windows(2).position(|k| k == [0xFF, 0xD9])?;
                czesci.sort_by_key(|&(nr, _)| nr);
                return Some(czesci.into_iter().flat_map(|(_, c)| c).copied().collect());
            }
            _ => {}
        }
    }
}

/// Wspólny limit dla zdjęć rozpakowanych w tej samej chwili. Kiosk ma 7,7 GB pamięci.
const PAMIEC: usize = 600 << 20;
static ZAJETA: (Mutex<usize>, Condvar) = (Mutex::new(0), Condvar::new());

pub struct Pamiec(usize);

/// Czeka, aż zwolni się miejsce. Zdjęcie większe niż limit wchodzi, gdy jest samo.
pub fn zajmij_pamiec(ile: usize) -> Pamiec {
    let zajeta = ZAJETA.0.lock().unwrap_or_else(|e| e.into_inner());
    let za_duzo = |zajeta: &mut usize| *zajeta > 0 && *zajeta + ile > PAMIEC;
    *ZAJETA.1.wait_while(zajeta, za_duzo).unwrap_or_else(|e| e.into_inner()) += ile;
    Pamiec(ile)
}

impl Drop for Pamiec {
    fn drop(&mut self) {
        *ZAJETA.0.lock().unwrap_or_else(|e| e.into_inner()) -= self.0;
        ZAJETA.1.notify_all();
    }
}

#[cfg(test)]
pub mod testy {
    use super::{super::testy::*, *};
    use Kadrowanie::{Cale, Pelny};

    /// Zdjęcie bez obrotu suwakiem i bez odbić.
    fn do_druku(dane: &[u8], kadr: Kadrowanie, odbitka: Odbitka) -> Result<Wydruk, Blad> {
        z_obrobka(dane, kadr, Obrobka::default(), odbitka)
    }

    fn z_obrobka(dane: &[u8], kadr: Kadrowanie, obrobka: Obrobka, odbitka: Odbitka) -> Result<Wydruk, Blad> {
        super::do_druku(&dane.to_vec().into(), 0, kadr, obrobka, odbitka)
    }

    const O10X15: Odbitka = Odbitka { dluzszy: 1915, krotszy: 1260, jakosc: 90 };

    const PROSTO: Orientation = Orientation::NoTransforms;

    fn wytnij(x: f32, y: f32, szer: f32, wys: f32) -> Kadrowanie {
        Kadrowanie::Wytnij(Kadr { x, y, szer, wys })
    }

    fn plan(szer: u32, wys: u32, kadr: Kadrowanie, odbitka: Odbitka) -> Plan {
        Plan::nowy((szer, wys), PROSTO, Robota { kadr, obrobka: Obrobka::default(), odbitka }).unwrap()
    }

    fn rozmiar(szer: u32, wys: u32, kadr: Kadrowanie, o: Odbitka) -> (u32, u32) {
        plan(szer, wys, kadr, o).cel
    }

    fn srodek(w: &Wydruk) -> [u8; 3] {
        punkt(w, 0.5, 0.5)
    }

    fn punkt(w: &Wydruk, x: f32, y: f32) -> [u8; 3] {
        let (o, _) = rozpakuj_jpg(&w.jpg, PixelFormat::RGBA, |_, _| false).unwrap();
        assert_eq!((o.szer, o.wys), (w.szer, w.wys));
        let miejsce = |ulamek: f32, bok: u32| (ulamek * (bok - 1) as f32) as usize;
        let [r, g, b, _] = o.piksele.as_chunks().0[miejsce(y, w.wys) * w.szer as usize + miejsce(x, w.szer)];
        [r, g, b]
    }

    fn blisko(jest: [u8; 3], ma: [u8; 3], o: u8) -> bool {
        jest.iter().zip(ma).all(|(a, b)| a.abs_diff(b) <= o)
    }

    #[test]
    fn rozmiary_jak_w_wydrukowanym_zleceniu() {
        // A i C ze zlecenia 654 bez kadru, B z kadrem od górnej krawędzi.
        assert_eq!(rozmiar(4000, 3000, Cale, O10X15), (1915, 1436));
        assert_eq!(rozmiar(3000, 4000, Cale, O10X15), (1436, 1915));
        assert_eq!(rozmiar(4000, 3000, wytnij(0.0, 0.0, 1.0, 2632.0 / 3000.0), O10X15), (1915, 1260));
        // Małego zdjęcia nie powiększamy, długiej panoramy nie wysyłamy w całej wielkości.
        assert_eq!(rozmiar(640, 480, Cale, O10X15), (640, 480));
        assert_eq!(rozmiar(640, 480, wytnij(0.0, 0.0, 1.0, 640.0 / 1.52 / 480.0), O10X15), (640, 421));
        assert_eq!(rozmiar(1, 1, Cale, O10X15), (1, 1));
        assert_eq!(rozmiar(12000, 1500, Cale, O10X15), (3830, 479));
    }

    #[test]
    fn naglowek_jak_w_plikach_spc() {
        let dane = jpg(3000, 2250, PixelFormat::RGB, &[120, 90, 60]);
        let w = do_druku(&z_exif(&dane, 6, &dane[..2000]), Cale, O10X15).unwrap();
        assert_eq!((w.szer, w.wys), (1436, 1915));
        assert_eq!(w.jpg[..20], *b"\xFF\xD8\xFF\xE0\0\x10JFIF\0\x01\x01\x01\0\0\0\0\0\0");
        let (mut p, mut segmenty) = (2, Vec::new());
        while w.jpg[p + 1] != 0xDA {
            segmenty.push(w.jpg[p + 1]);
            if w.jpg[p + 1] == 0xC0 {
                // Osiem bitów, trzy kolory, próbkowanie 4:2:0.
                assert_eq!((w.jpg[p + 4], w.jpg[p + 9]), (8, 3));
                assert_eq!([w.jpg[p + 11], w.jpg[p + 14], w.jpg[p + 17]], [0x22, 0x11, 0x11]);
            }
            p += 2 + usize::from(u16::from_be_bytes([w.jpg[p + 2], w.jpg[p + 3]]));
        }
        // Zwykły JPG bez EXIF, profilu i komentarzy.
        assert!(segmenty.contains(&0xC0) && segmenty.iter().all(|s| matches!(s, 0xE0 | 0xDB | 0xC0 | 0xC4)), "{segmenty:X?}");
        // Pierwsza liczba standardowej tablicy jakości 90, takiej samej jak w plikach SPC.
        assert_eq!(w.jpg[20..26], [0xFF, 0xDB, 0, 0x43, 0, 3]);
    }

    /// Na ekranie zawsze czerwona, zielona, niebieska i żółta ćwiartka: LG, PG, LD, PD.
    pub const CWIARTKI: [[u8; 3]; 4] = [[200, 30, 30], [30, 170, 30], [30, 30, 200], [200, 200, 30]];

    #[test]
    fn kadr_trafia_w_to_samo_miejsce_przy_kazdym_obrocie_exif() {
        for exif in 1..=8 {
            let obrot = Orientation::from_exif(exif).unwrap();
            let (szer, wys) = if na_bok(obrot) { (800, 1200) } else { (1200, 800) };
            // Plik, który dopiero po obrocie z EXIF wygląda tak jak ma.
            let plik = image::RgbImage::from_fn(szer, wys, |x, y| {
                let (mut u, mut v) = (0.0, 0.0);
                for (a, b) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                    let (s, t) = w_pliku(obrot, a, b);
                    if (s > 0.5) == (x >= szer / 2) && (t > 0.5) == (y >= wys / 2) {
                        (u, v) = (a, b);
                    }
                }
                image::Rgb(CWIARTKI[usize::from(u > 0.5) + 2 * usize::from(v > 0.5)])
            });
            let obraz = turbojpeg::Image {
                pixels: plik.as_raw().as_slice(),
                width: szer as usize,
                pitch: szer as usize * 3,
                height: wys as usize,
                format: PixelFormat::RGB,
            };
            let plik = z_exif(&turbojpeg::compress(obraz, 95, Subsamp::None).unwrap(), exif, &[]);
            let w = do_druku(&plik, Cale, O10X15).unwrap();
            assert_eq!((w.szer, w.wys), (1200, 800), "exif {exif}");
            for (i, kolor) in CWIARTKI.into_iter().enumerate() {
                let (x, y) = ((i % 2) as f32 * 0.5, (i / 2) as f32 * 0.5);
                assert!(blisko(punkt(&w, x + 0.25, y + 0.25), kolor, 6), "exif {exif}, ćwiartka {i}");
                // Kadr leży cały w jednej ćwiartce, więc jego rogi mają jeden kolor.
                let kadr = wytnij(x + 0.1, y + 0.1, 191.5 / 1200.0, 126.0 / 800.0);
                let k = do_druku(&plik, kadr, O10X15).unwrap();
                assert!(k.szer > k.wys);
                for rog in [(0.02, 0.02), (0.98, 0.98)] {
                    assert!(blisko(punkt(&k, rog.0, rog.1), kolor, 6), "exif {exif}, kadr {i}");
                }
            }
        }
    }

    #[test]
    fn duze_zdjecie_w_pomniejszeniu_wyglada_tak_samo() {
        // Wystarczy połowa: 8000 / 2 to więcej niż dwa razy 1915.
        let plan = plan(8000, 6000, Cale, O10X15);
        let wystarczy = |s: u32, _| f64::from(s) >= ZAPAS * f64::from(plan.cel.0);
        assert_eq!(skala_jpg((8000, 6000), wystarczy), ScalingFactor::new(1, 2));
        let w = do_druku(&jpg(8000, 6000, PixelFormat::RGB, &[200, 100, 50]), Cale, O10X15).unwrap();
        assert_eq!((w.szer, w.wys), (1915, 1436));
        assert!(blisko(srodek(&w), [200, 100, 50], 3));
    }

    #[test]
    fn pionowa_ramka_na_poziomym_zdjeciu() {
        // Lewa połowa zdjęcia jest czerwona, prawa niebieska. Ramka stoi po prawej stronie.
        let zdjecie = image::RgbImage::from_fn(1200, 800, |x, _| {
            image::Rgb(if x < 600 { [200, 30, 30] } else { [30, 30, 200] })
        });
        let mut dane = Cursor::new(Vec::new());
        zdjecie.write_to(&mut dane, image::ImageFormat::Png).unwrap();
        let szer = 800.0 * 1260.0 / 1915.0 / 1200.0;
        let w = do_druku(dane.get_ref(), wytnij(0.52, 0.0, szer, 1.0), O10X15).unwrap();
        assert_eq!((w.szer, w.wys), (526, 800));
        assert!([(0.02, 0.02), (0.98, 0.98)].iter().all(|r| blisko(punkt(&w, r.0, r.1), [30, 30, 200], 6)));
        // Duże zdjęcie: plik ma dokładny rozmiar pionowej odbitki.
        let szer = 6000.0 * 1260.0 / 1915.0 / 8000.0;
        assert_eq!(rozmiar(8000, 6000, wytnij(0.1, 0.0, szer, 1.0), O10X15), (1260, 1915));
    }

    #[test]
    fn pelny_kadr_ma_biale_paski_i_dokladny_rozmiar_odbitki() {
        // 4:3 na 10x15: paski po bokach, zdjęcie na całą wysokość.
        let zwykly = Pelny { w_poprzek: false, kadr: None };
        let obrocona = Pelny { w_poprzek: true, kadr: None };
        let p = plan(4000, 3000, zwykly, O10X15);
        assert_eq!((p.cel, p.kartka), ((1680, 1260), Some((1915, 1260))));
        // Panorama: paski u góry i u dołu. Małe zdjęcie zostaje małe, zmniejsza się kartka.
        assert_eq!(plan(12000, 1500, zwykly, O10X15).cel, (1915, 239));
        let p = plan(640, 480, zwykly, O10X15);
        assert_eq!((p.cel, p.kartka), ((640, 480), Some((730, 480))));
        // Klient przestawił kartkę: poziome zdjęcie na pionowej odbitce i odwrotnie.
        let p = plan(4000, 3000, obrocona, O10X15);
        assert_eq!((p.cel, p.kartka), ((1260, 945), Some((1260, 1915))));
        let p = plan(3000, 4000, obrocona, O10X15);
        assert_eq!((p.cel, p.kartka), ((945, 1260), Some((1915, 1260))));

        let dane = jpg(3000, 2250, PixelFormat::RGB, &[120, 90, 60]);
        for (exif, wymiary) in [(1, (1915, 1260)), (6, (1260, 1915))] {
            let w = do_druku(&z_exif(&dane, exif, &[]), zwykly, O10X15).unwrap();
            assert_eq!((w.szer, w.wys), wymiary);
            let na_dlugosci = |u: f32| if w.szer > w.wys { punkt(&w, u, 0.5) } else { punkt(&w, 0.5, u) };
            for (u, ma) in [(0.0, [255; 3]), (0.055, [255; 3]), (0.07, [120, 90, 60]), (0.93, [120, 90, 60]), (0.945, [255; 3]), (1.0, [255; 3])] {
                assert!(blisko(na_dlugosci(u), ma, 4), "{u}: {:?}", na_dlugosci(u));
            }
            let na_szerokosci = |u: f32| if w.szer > w.wys { punkt(&w, 0.5, u) } else { punkt(&w, u, 0.5) };
            assert!([0.0, 1.0].iter().all(|&u| blisko(na_szerokosci(u), [120, 90, 60], 4)));
        }
    }

    // ---- obróbka klienta

    /// Plik, który po obrocie z EXIF ma ćwiartki w kolorach z `CWIARTKI`.
    fn cwiartki(exif: u8) -> Vec<u8> {
        let obrot = Orientation::from_exif(exif).unwrap();
        let (szer, wys) = if na_bok(obrot) { (800, 1200) } else { (1200, 800) };
        let prosto = image::RgbImage::from_fn(1200, 800, |x, y| image::Rgb(CWIARTKI[usize::from(x >= 600) + 2 * usize::from(y >= 400)]));
        let plik = image::RgbImage::from_fn(szer, wys, |x, y| {
            // Odwrotność `w_pliku`: szukamy na ekranie punktu, który leży w tym miejscu pliku.
            let (u, v) = ((f64::from(x) + 0.5) / f64::from(szer), (f64::from(y) + 0.5) / f64::from(wys));
            let sa = [(u, v), (1.0 - u, v), (u, 1.0 - v), (1.0 - u, 1.0 - v), (v, u), (1.0 - v, u), (v, 1.0 - u), (1.0 - v, 1.0 - u)];
            let (a, b) = sa.into_iter().find(|&(a, b)| {
                let (s, t) = w_pliku(obrot, a, b);
                (s - u).abs() < 1e-9 && (t - v).abs() < 1e-9
            }).unwrap();
            *prosto.get_pixel((a * 1200.0) as u32, (b * 800.0) as u32)
        });
        let obraz = turbojpeg::Image {
            pixels: plik.as_raw().as_slice(),
            width: szer as usize,
            pitch: szer as usize * 3,
            height: wys as usize,
            format: PixelFormat::RGB,
        };
        z_exif(&turbojpeg::compress(obraz, 95, Subsamp::None).unwrap(), exif, &[])
    }

    const BIALY: [u8; 3] = [255; 3];

    #[test]
    fn odbicie_po_obrocie_exif_i_z_kadrem() {
        for exif in 1..=8 {
            let plik = cwiartki(exif);
            for (poziomo, pionowo) in [(true, false), (false, true), (true, true)] {
                let obrobka = Obrobka { kat: 0.0, poziomo, pionowo };
                let w = z_obrobka(&plik, Cale, obrobka, O10X15).unwrap();
                assert_eq!((w.szer, w.wys), (1200, 800));
                for i in 0..4 {
                    let (x, y) = (0.25 + (i % 2) as f32 * 0.5, 0.25 + (i / 2) as f32 * 0.5);
                    let kolor = CWIARTKI[i ^ usize::from(poziomo) ^ 2 * usize::from(pionowo)];
                    assert!(blisko(punkt(&w, x, y), kolor, 6), "exif {exif} {obrobka:?} ćwiartka {i}");
                    // Kadr wskazuje miejsce na tym, co klient widzi, czyli już odbitym.
                    let kadr = wytnij(x - 0.1, y - 0.1, 191.5 / 1200.0, 126.0 / 800.0);
                    let k = z_obrobka(&plik, kadr, obrobka, O10X15).unwrap();
                    assert!([0.02, 0.98].iter().all(|&r| blisko(punkt(&k, r, r), kolor, 6)), "exif {exif} {obrobka:?} kadr {i}");
                }
            }
        }
    }

    #[test]
    fn obrocone_zdjecie_bez_pelnego_kadru_nie_ma_bialego() {
        for exif in [1, 6] {
            let plik = cwiartki(exif);
            for kat in [-45.0, -7.5, 0.3, 12.0, 45.0f32] {
                let obrobka = Obrobka { kat, ..Obrobka::default() };
                let domyslny = Kadr::domyslny(1.5, 1915.0 / 1260.0).dopasowany(&Obrot::nowy(1.5, kat));
                for kadr in [Cale, Kadrowanie::Wytnij(domyslny)] {
                    let w = z_obrobka(&plik, kadr, obrobka, O10X15).unwrap();
                    // Powierzchni ubywa, ale piksele zostają tej samej wielkości co w pliku.
                    assert!((w.szer as f32 - domyslny.szer * 1200.0).abs() <= 1.0, "{kat}: {}x{}", w.szer, w.wys);
                    assert!((w.szer as f32 / w.wys as f32 / (1915.0 / 1260.0) - 1.0).abs() < 0.01);
                    for (x, y) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0), (0.5, 0.0), (0.0, 0.5)] {
                        let p = punkt(&w, x, y);
                        assert!(p.iter().any(|&k| k < 100), "{kat} ({x}, {y}): {p:?}");
                    }
                    // Środek czerwonej ćwiartki przesuwa się razem z obrotem.
                    let (x, y) = Obrot::nowy(1.5, kat).na_ekranie(-0.1, -0.1);
                    let na_odbitce = |gdzie: f64, ile: f32| 0.5 + gdzie as f32 / ile;
                    let p = punkt(&w, na_odbitce(x, domyslny.szer), na_odbitce(y, domyslny.wys));
                    assert!(blisko(p, CWIARTKI[0], 6), "{kat}: {p:?}");
                }
            }
        }
    }

    #[test]
    fn obrocony_pelny_kadr_ma_biale_rogi() {
        let plik = cwiartki(6);
        let obrobka = Obrobka { kat: 20.0, poziomo: true, pionowo: false };
        let w = z_obrobka(&plik, Pelny { w_poprzek: false, kadr: None }, obrobka, O10X15).unwrap();
        assert!((w.szer as f32 / w.wys as f32 / (1915.0 / 1260.0) - 1.0).abs() < 0.01);
        assert!([(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)].iter().all(|r| punkt(&w, r.0, r.1) == BIALY));
        // Po odbiciu na środku od lewej jest zieleń, a od prawej czerwień, obrócone o 20 stopni.
        assert!(blisko(punkt(&w, 0.4, 0.3), CWIARTKI[1], 6) && blisko(punkt(&w, 0.65, 0.45), CWIARTKI[0], 6));
        // Kawałek z samego zdjęcia nie ma białego poza paskami kartki.
        let kawalek = Kadr { x: 0.45, y: 0.35, szer: 0.1, wys: 0.3 };
        let w = z_obrobka(&plik, Pelny { w_poprzek: false, kadr: Some(kawalek) }, obrobka, O10X15).unwrap();
        assert_eq!((w.wys, punkt(&w, 0.02, 0.5), punkt(&w, 0.98, 0.5)), (240, BIALY, BIALY));
        assert!([(0.2, 0.01), (0.8, 0.01), (0.2, 0.99), (0.8, 0.99)].iter().all(|r| punkt(&w, r.0, r.1).iter().any(|&k| k < 100)));
    }

    #[test]
    fn kadr_bez_proporcji_lezy_caly_na_kartce() {
        let plik = cwiartki(1);
        // Wąski pionowy pasek z lewej strony: kartka staje pionowo.
        let pasek = Kadr { x: 0.0, y: 0.0, szer: 0.25, wys: 1.0 };
        let w = z_obrobka(&plik, Pelny { w_poprzek: false, kadr: Some(pasek) }, Obrobka::default(), O10X15).unwrap();
        assert_eq!((w.szer, w.wys), (526, 800));
        assert!(blisko(punkt(&w, 0.5, 0.2), CWIARTKI[0], 6) && blisko(punkt(&w, 0.5, 0.8), CWIARTKI[2], 6));
        assert_eq!((punkt(&w, 0.1, 0.5), punkt(&w, 0.9, 0.5)), (BIALY, BIALY));
        let w = z_obrobka(&plik, Pelny { w_poprzek: true, kadr: Some(pasek) }, Obrobka::default(), O10X15).unwrap();
        assert!(w.szer > w.wys);
    }

    #[test]
    fn zla_obrobka_jest_odrzucana() {
        let plik = jpg(300, 200, PixelFormat::RGB, &[90, 90, 90]);
        let skos = |kat| Obrobka { kat, ..Obrobka::default() };
        for (kadr, obrobka) in [
            (Cale, skos(f32::NAN)),
            (Cale, skos(50.0)),
            (wytnij(f32::NAN, 0.0, 0.5, 0.5), skos(5.0)),
            (wytnij(0.0, 0.0, 0.0, 0.5), skos(5.0)),
            (Pelny { w_poprzek: false, kadr: Some(Kadr { x: 0.0, y: 0.0, szer: -1.0, wys: 1.0 }) }, skos(0.0)),
        ] {
            assert!(z_obrobka(&plik, kadr, obrobka, O10X15).is_err(), "{kadr:?} {obrobka:?}");
        }
    }

    // ---- kolory

    fn z_profilem(kolor: [u8; 3], icc: &[u8]) -> Vec<u8> {
        let jpg = jpg(300, 200, PixelFormat::RGB, &kolor);
        let mut wynik = jpg[..2].to_vec();
        // Dwie części w odwrotnej kolejności: numer decyduje, a nie miejsce w pliku.
        let (a, b) = icc.split_at(icc.len() / 2);
        for (nr, czesc) in [(2, b), (1, a)] {
            wynik.extend([0xFF, 0xE2]);
            wynik.extend((czesc.len() as u16 + 16).to_be_bytes());
            wynik.extend(b"ICC_PROFILE\0");
            wynik.extend([nr, 2]);
            wynik.extend(czesc);
        }
        wynik.extend(&jpg[2..]);
        wynik
    }

    const PROBKI: [[u8; 3]; 7] =
        [[200, 60, 50], [60, 160, 70], [50, 70, 180], [225, 172, 140], [128, 128, 128], [255, 255, 255], [0, 0, 0]];

    /// Niezależne przeliczenie na sRGB: macierz z wartości liniowych, bez biblioteki profili.
    fn wzor(kolor: [u8; 3], gamma: Option<f64>, m: [[f64; 3]; 3]) -> [u8; 3] {
        let liniowo = kolor.map(|k| {
            let v = f64::from(k) / 255.0;
            match gamma {
                Some(g) => v.powf(g),
                None if v <= 0.04045 => v / 12.92,
                None => ((v + 0.055) / 1.055).powf(2.4),
            }
        });
        m.map(|w| {
            let v = w.iter().zip(liniowo).map(|(a, b)| a * b).sum::<f64>().clamp(0.0, 1.0);
            let v = if v <= 0.0031308 { 12.92 * v } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
            (v * 255.0).round() as u8
        })
    }

    const Z_P3: [[f64; 3]; 3] =
        [[1.2249401, -0.2249404, 0.0], [-0.0420569, 1.0420571, 0.0], [-0.0196376, -0.0786361, 1.0982735]];
    const Z_ADOBE: [[f64; 3]; 3] = [[1.3982832, -0.3982831, 0.0], [0.0, 1.0, 0.0], [0.0, -0.0429383, 1.0429383]];

    #[test]
    fn profile_sa_przeliczane_na_srgb() {
        let p3 = ColorProfile::new_display_p3().encode().unwrap();
        let adobe = ColorProfile::new_adobe_rgb().encode().unwrap();
        let mut srgb = ColorProfile::new_srgb();
        srgb.description = Some(ProfileText::PlainString("sRGB IEC61966-2.1".into()));
        let srgb = srgb.encode().unwrap();
        for k in PROBKI {
            let sprawdz = |icc: &[u8], ma: [u8; 3], co: &str| {
                let jest = srodek(&do_druku(&z_profilem(k, icc), Cale, O10X15).unwrap());
                assert!(blisko(jest, ma, 4), "{co} {k:?}: jest {jest:?}, ma być {ma:?}");
            };
            sprawdz(&p3, wzor(k, None, Z_P3), "Display P3");
            sprawdz(&adobe, wzor(k, Some(2.19921875), Z_ADOBE), "Adobe RGB");
            sprawdz(&srgb, k, "sRGB");
            sprawdz(&[7; 200], k, "uszkodzony profil");
        }
    }

    #[test]
    fn adobe_rgb_oznaczone_tylko_w_exif_i_data_zdjecia() {
        // Tag Interop w osobnym katalogu EXIF, tak jak zapisują go aparaty.
        let exif = |interop: &[u8; 4], data: &[u8; 20]| {
            let mut t = b"MM\0*\0\0\0\x08".to_vec();
            t.extend([0, 1, 0x87, 0x69, 0, 4, 0, 0, 0, 1, 0, 0, 0, 26, 0, 0, 0, 0]);
            t.extend([0, 2]);
            t.extend([0x90, 0x03, 0, 2, 0, 0, 0, 20, 0, 0, 0, 56]);
            t.extend([0xA0, 0x05, 0, 4, 0, 0, 0, 1, 0, 0, 0, 76]);
            t.extend([0; 4]);
            assert_eq!(t.len(), 56);
            t.extend(data);
            t.extend([0, 1, 0, 1, 0, 2, 0, 0, 0, 4]);
            t.extend(interop);
            t.extend([0; 4]);
            t
        };
        let plik = |k: [u8; 3], tiff: Vec<u8>| {
            let jpg = jpg(300, 200, PixelFormat::RGB, &k);
            let mut w = vec![0xFF, 0xD8, 0xFF, 0xE1];
            w.extend((tiff.len() as u16 + 8).to_be_bytes());
            w.extend(b"Exif\0\0");
            w.extend(tiff);
            w.extend(&jpg[2..]);
            w
        };
        for k in PROBKI {
            let r03 = do_druku(&plik(k, exif(b"R03\0", b"2019:07:08 09:10:11\0")), Cale, O10X15).unwrap();
            let ma = wzor(k, Some(2.19921875), Z_ADOBE);
            assert!(blisko(srodek(&r03), ma, 4), "{k:?}: {:?}, ma być {ma:?}", srodek(&r03));
            assert_eq!(r03.zrobione.unwrap().to_string(), "2019-07-08T09:10:11");
            let r98 = do_druku(&plik(k, exif(b"R98\0", b"0000:00:00 00:00:00\0")), Cale, O10X15).unwrap();
            assert!(blisko(srodek(&r98), k, 4));
            assert_eq!(r98.zrobione, None);
        }
    }

    #[test]
    fn cmyk_i_szarosci() {
        // Zapis odwrócony: 255 to brak farby.
        let cmyk = |farby: [u8; 4]| {
            srodek(&do_druku(&jpg(300, 200, PixelFormat::CMYK, &farby.map(|f| 255 - f)), Cale, O10X15).unwrap())
        };
        let [r, g, b] = cmyk([0, 255, 255, 0]);
        assert!(r > 180 && g < 90 && b < 90, "czerwony {r} {g} {b}");
        assert!(cmyk([0; 4]).iter().all(|&k| k > 240), "biały {:?}", cmyk([0; 4]));
        assert!(cmyk([0, 0, 0, 255]).iter().all(|&k| k < 70), "czarny {:?}", cmyk([0, 0, 0, 255]));

        let szare = turbojpeg::Image { pixels: &[100; 300 * 200][..], width: 300, pitch: 300, height: 200, format: PixelFormat::GRAY };
        let szare = turbojpeg::compress(szare, 90, Subsamp::Gray).unwrap();
        assert!(blisko(srodek(&do_druku(&szare, Cale, O10X15).unwrap()), [100; 3], 3));
    }

    #[test]
    fn png_przezroczyste_i_szesnastobitowe() {
        let png = |o: image::DynamicImage| {
            let mut dane = Cursor::new(Vec::new());
            o.write_to(&mut dane, image::ImageFormat::Png).unwrap();
            srodek(&do_druku(dane.get_ref(), Cale, O10X15).unwrap())
        };
        let kolor = |k| image::RgbaImage::from_pixel(160, 104, image::Rgba(k));
        assert!(blisko(png(kolor([255, 0, 0, 0]).into()), [255; 3], 3));
        assert!(blisko(png(kolor([255, 0, 0, 128]).into()), [255, 127, 127], 6));
        let glebokie = image::ImageBuffer::from_pixel(160, 104, image::Rgb([200u16 * 257, 100 * 257, 50 * 257]));
        assert!(blisko(png(image::DynamicImage::ImageRgb16(glebokie)), [200, 100, 50], 6));
    }

    // ---- to, czego nie wolno wysłać

    #[test]
    fn uszkodzone_pliki_i_zle_kadry_sa_odrzucane() {
        let dobry = jpg(1200, 800, PixelFormat::RGB, &[90, 90, 90]);
        for (co, dane) in [
            ("w połowie", &dobry[..dobry.len() / 2]),
            ("bez dwóch ostatnich bajtów", &dobry[..dobry.len() - 2]),
            ("sam początek", &dobry[..30]),
            ("pusty", &[]),
            ("tekst", b"to nie jest zdjecie"),
            ("zera", &[0; 10_000]),
        ] {
            assert!(matches!(do_druku(dane, Cale, O10X15), Err(Blad::Obraz(_))), "{co}");
        }
        // Telefony dopisują czasem film za końcem zdjęcia.
        let z_filmem = [&dobry[..], &[0; 5000]].concat();
        assert!(do_druku(&z_filmem, Cale, O10X15).is_ok());

        for (x, y, szer, wys) in [(0.5, 0.0, 0.6, 1.0), (0.0, 0.0, 0.0, 1.0), (f32::NAN, 0.0, 1.0, 1.0), (0.0, 0.0, 0.5, 1.0)] {
            assert!(do_druku(&dobry, wytnij(x, y, szer, wys), O10X15).is_err(), "{x} {y} {szer} {wys}");
        }
    }

    #[test]
    fn pamiec_wraca_po_kazdym_zdjeciu() {
        std::thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| {
                    // Każde z osobna przekracza limit, więc muszą iść po kolei.
                    let _p = zajmij_pamiec(PAMIEC + 1);
                    assert_eq!(*ZAJETA.0.lock().unwrap(), PAMIEC + 1);
                });
            }
        });
    }
}
