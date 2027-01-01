//! Pliki RAW. Bierzemy z nich gotowe zdjęcie JPG, które aparat zapisał w środku: ma takie same
//! kolory jak na ekranie aparatu i czyta się wiele razy szybciej niż surowe dane.

use crate::{Blad, heif::Plik, wada};
use image::metadata::Orientation;
use memchr::memmem;
use std::io::{BufReader, ErrorKind, Read, Seek, SeekFrom};

/// Mniejsze JPG to tylko miniatury. Gdy nie ma większego, szukamy w całym pliku.
const DUZE: u32 = 1000;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Jpg {
    od: u64,
    ile: u64,
    szer: u32,
    wys: u32,
}

impl Jpg {
    fn bok(&self) -> u32 {
        self.szer.max(self.wys)
    }
}

pub struct Raw {
    /// Od najmniejszego, nigdy puste.
    jpg: Vec<Jpg>,
    pub obrot: Orientation,
}

impl Raw {
    /// Wymiary największego zdjęcia w pliku, przed obrotem.
    pub fn wymiary(&self) -> (u32, u32) {
        let najwieksze = &self.jpg[self.jpg.len() - 1];
        (najwieksze.szer, najwieksze.wys)
    }

    /// Najmniejsze zdjęcie o dłuższym boku co najmniej `bok`, a gdy takiego nie ma, największe.
    pub fn wyjmij(&self, plik: &mut dyn Plik, bok: u32) -> Result<Vec<u8>, Blad> {
        let jpg = self.jpg.iter().find(|j| j.bok() >= bok).unwrap_or(&self.jpg[self.jpg.len() - 1]);
        plik.seek(SeekFrom::Start(jpg.od))?;
        let mut dane = Vec::new();
        plik.take(jpg.ile).read_to_end(&mut dane)?;
        Ok(dane)
    }
}

/// Co program wie po przejrzeniu opisu pliku.
#[derive(Default)]
struct Opis {
    /// Miejsce i długość możliwych zdjęć JPG.
    miejsca: Vec<(u64, u64)>,
    obrot: Option<Orientation>,
    /// Zwykły TIFF ma ten sam początek co wiele plików RAW.
    surowy: bool,
}

/// Czy warto sprawdzać plik o takim początku. Zwykły TIFF też tu przechodzi.
pub fn mozliwy(poczatek: &[u8]) -> bool {
    Tiff::nowy(poczatek, 0).is_some() || poczatek.get(4..12) == Some(b"ftypcrx ") || BEZ_OPISU.iter().any(|m| poczatek.starts_with(m))
}

/// Fuji, a dalej Canon CRW, Minolta i Sigma, które nie opisują miejsca podglądu w żaden wspólny
/// sposób.
const BEZ_OPISU: [&[u8]; 4] = [b"FUJIFILMCCD-RAW", b"II\x1A\0", b"\0MRM", b"FOVb"];

/// `None`: to nie jest RAW.
pub fn otworz(plik: &mut dyn Plik) -> Result<Option<Raw>, Blad> {
    let mut b = [0; 92];
    let ile = do_konca(plik, 0, &mut b)?;
    let b = &b[..ile];
    let duze = |od: usize| Some(u64::from(u32::from_be_bytes(b.get(od..od + 4)?.try_into().unwrap())));
    let mut opis = Opis::default();
    let mut plik = BufReader::with_capacity(4 << 10, plik);
    if b.starts_with(BEZ_OPISU[0]) {
        opis.miejsca.extend(duze(84).zip(duze(88)));
    } else if b.get(4..12) == Some(b"ftypcrx ") {
        opis = cr3(&mut plik)?;
    } else if let Some(tiff) = Tiff::nowy(b, 0) {
        opis.surowy = tiff.surowy;
        tiff.przejrzyj(&mut plik, &mut opis)?;
    }
    opis.surowy |= BEZ_OPISU.iter().any(|m| b.starts_with(m));
    if !opis.surowy {
        return Ok(None);
    }
    let mut jpg = Vec::new();
    for (od, ile) in opis.miejsca {
        jpg.extend(wymiary_jpg(&mut plik, od)?.map(|(szer, wys)| Jpg { od, ile, szer, wys }));
    }
    if jpg.iter().all(|j| j.bok() < DUZE) {
        jpg.extend(poszukaj(&mut plik)?);
    }
    if jpg.is_empty() {
        return Err(wada("plik RAW bez zapisanego zdjęcia JPG"));
    }
    jpg.sort_by_key(Jpg::bok);
    Ok(Some(Raw { jpg, obrot: opis.obrot.unwrap_or(Orientation::NoTransforms) }))
}

/// Czyta od podanego miejsca, ile się da.
fn do_konca(plik: &mut (impl Read + Seek + ?Sized), od: u64, bufor: &mut [u8]) -> Result<usize, Blad> {
    plik.seek(SeekFrom::Start(od))?;
    let mut ile = 0;
    while ile < bufor.len() {
        match plik.read(&mut bufor[ile..]) {
            Ok(0) => break,
            Ok(n) => ile += n,
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok(ile)
}

/// Wymiary JPG, który da się pokazać. Surowe dane też bywają zapisane jako JPG, ale bezstratny.
fn wymiary_jpg(plik: &mut (impl Read + Seek), od: u64) -> Result<Option<(u32, u32)>, Blad> {
    let mut miejsce = od + 2;
    let mut b = [0; 9];
    if do_konca(plik, od, &mut b[..2])? < 2 || b[..2] != [0xFF, 0xD8] {
        return Ok(None);
    }
    // Zdjęcie z aparatu ma kilkanaście segmentów, przypadkowe bajty zwykle żadnego.
    for _ in 0..200 {
        let ile = do_konca(plik, miejsce, &mut b)?;
        if ile < 4 || b[0] != 0xFF {
            return Ok(None);
        }
        match b[1] {
            0xFF => miejsce += 1,
            0xC0..=0xC2 if ile == 9 => {
                let liczba = |i| u32::from(u16::from_be_bytes([b[i], b[i + 1]]));
                let (wys, szer) = (liczba(5), liczba(7));
                return Ok((b[4] == 8 && szer > 0 && wys > 0).then_some((szer, wys)));
            }
            0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF | 0xD8..=0xDA | 0 => return Ok(None),
            _ => miejsce += 2 + u64::from(u16::from_be_bytes([b[2], b[3]])),
        }
    }
    Ok(None)
}

/// Aparaty trzymają podgląd w różnych miejscach, często opisanych tylko po swojemu. Szukamy więc
/// pierwszego dużego JPG w całym pliku.
fn poszukaj(plik: &mut (impl Read + Seek)) -> Result<Option<Jpg>, Blad> {
    const PORCJA: usize = 1 << 20;
    let szukaj = memmem::Finder::new(b"\xFF\xD8\xFF");
    let (mut bufor, mut od) = (vec![0; PORCJA], 0u64);
    loop {
        let ile = do_konca(plik, od, &mut bufor)?;
        for miejsce in szukaj.find_iter(&bufor[..ile]) {
            let miejsce = od + miejsce as u64;
            if let Some((szer, wys)) = wymiary_jpg(plik, miejsce)?
                && szer.max(wys) >= DUZE
            {
                return Ok(Some(Jpg { od: miejsce, ile: dlugosc_jpg(plik, miejsce)?, szer, wys }));
            }
        }
        if ile < PORCJA {
            return Ok(None);
        }
        // Znacznik mógł wypaść na granicy porcji.
        od += PORCJA as u64 - 2;
    }
}

/// Do znacznika końca obrazu. Nie może wystąpić w jego danych, a miniatura w opisie jest przed
/// nimi.
fn dlugosc_jpg(plik: &mut (impl Read + Seek), od: u64) -> Result<u64, Blad> {
    let (mut b, mut miejsce) = ([0; 4], od + 2);
    while do_konca(plik, miejsce, &mut b)? == 4 && b[..2] != [0xFF, 0xDA] {
        miejsce += if b[1] == 0xFF { 1 } else { 2 + u64::from(u16::from_be_bytes([b[2], b[3]])) };
    }
    let mut bufor = vec![0; 1 << 20];
    loop {
        let ile = do_konca(plik, miejsce, &mut bufor)?;
        if let Some(koniec) = memmem::find(&bufor[..ile], b"\xFF\xD9") {
            return Ok(miejsce + koniec as u64 + 2 - od);
        }
        if ile < bufor.len() {
            return Ok(miejsce + ile as u64 - od);
        }
        miejsce += ile as u64 - 1;
    }
}

// ---- TIFF: CR2, NEF, ARW, DNG, ORF, RW2 i wiele innych

struct Tiff {
    /// Od tego miejsca w pliku liczą się wszystkie adresy.
    baza: u64,
    od_konca: bool,
    pierwszy: u32,
    surowy: bool,
}

impl Tiff {
    fn nowy(b: &[u8], baza: u64) -> Option<Self> {
        let (od_konca, surowy) = match b.get(..4)? {
            b"II*\0" => (true, b.get(8..10) == Some(b"CR")),
            b"MM\0*" => (false, false),
            // Olympus i Panasonic.
            b"IIRO" | b"IIRS" | b"IIU\0" => (true, true),
            b"MMOR" => (false, true),
            _ => return None,
        };
        let mut tiff = Self { baza, od_konca, pierwszy: 0, surowy };
        tiff.pierwszy = tiff.u32(b.get(4..8)?);
        Some(tiff)
    }

    fn u32(&self, b: &[u8]) -> u32 {
        let b = [b[0], b[1], b[2], b[3]];
        if self.od_konca { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }
    }

    fn u16(&self, b: &[u8]) -> u16 {
        if self.od_konca { u16::from_le_bytes([b[0], b[1]]) } else { u16::from_be_bytes([b[0], b[1]]) }
    }

    fn przejrzyj(&self, plik: &mut (impl Read + Seek), opis: &mut Opis) -> Result<(), Blad> {
        const PANASONIC_JPG: u16 = 0x2E;
        const KOMPRESJA: u16 = 0x103;
        const FOTOMETRIA: u16 = 0x106;
        const PASKI: u16 = 0x111;
        const OBROT: u16 = 0x112;
        const DLUGOSCI_PASKOW: u16 = 0x117;
        const PODKATALOGI: u16 = 0x14A;
        const JPG_OD: u16 = 0x201;
        const JPG_ILE: u16 = 0x202;
        const WERSJA_DNG: u16 = 0xC612;

        let mut katalogi = vec![self.pierwszy];
        let mut nr = 0;
        // Uszkodzony plik może mieć katalogi w kółko.
        while let Some(&katalog) = katalogi.get(nr).filter(|_| nr < 32) {
            nr += 1;
            let od = self.baza + u64::from(katalog);
            let mut b = [0; 2];
            if katalog == 0 || do_konca(plik, od, &mut b)? < 2 {
                continue;
            }
            let mut pola = vec![0; usize::from(self.u16(&b)) * 12 + 4];
            let ile = do_konca(plik, od + 2, &mut pola)?;
            let (mut kompresja, mut paski, mut dlugosci, mut jpg_od, mut jpg_ile) = (0, None, None, None, None);
            for p in pola[..ile].as_chunks::<12>().0 {
                let (pole, typ, liczba) = (self.u16(p), self.u16(&p[2..]), self.u32(&p[4..]));
                let wartosc = if typ == 3 { self.u16(&p[8..]).into() } else { self.u32(&p[8..]) };
                match pole {
                    PANASONIC_JPG => opis.miejsca.push((self.baza + u64::from(wartosc), liczba.into())),
                    KOMPRESJA => kompresja = wartosc,
                    // Matryca z filtrem kolorów albo surowe dane liniowe.
                    FOTOMETRIA => opis.surowy |= matches!(wartosc, 32803 | 34892),
                    WERSJA_DNG => opis.surowy = true,
                    PASKI if liczba == 1 => paski = Some(wartosc),
                    DLUGOSCI_PASKOW if liczba == 1 => dlugosci = Some(wartosc),
                    JPG_OD => jpg_od = Some(wartosc),
                    JPG_ILE => jpg_ile = Some(wartosc),
                    OBROT if nr == 1 => opis.obrot = Orientation::from_exif(wartosc as u8),
                    PODKATALOGI if liczba == 1 => katalogi.push(wartosc),
                    PODKATALOGI => {
                        let mut adresy = vec![0; liczba.min(16) as usize * 4];
                        let ile = do_konca(plik, self.baza + u64::from(wartosc), &mut adresy)?;
                        katalogi.extend(adresy[..ile].as_chunks::<4>().0.iter().map(|a| self.u32(a)));
                    }
                    _ => {}
                }
            }
            // Następny katalog jest zapisany zaraz za polami.
            if ile == pola.len() {
                katalogi.push(self.u32(&pola[ile - 4..]));
            }
            let miejsce = jpg_od.zip(jpg_ile).or(paski.zip(dlugosci).filter(|_| matches!(kompresja, 6 | 7)));
            opis.miejsca.extend(miejsce.map(|(od, ile)| (self.baza + u64::from(od), ile.into())));
        }
        Ok(())
    }
}

// ---- CR3: pudełka jak w filmach MP4

fn cr3(plik: &mut (impl Read + Seek)) -> Result<Opis, Blad> {
    let mut opis = Opis { surowy: true, ..Opis::default() };
    let mut miejsce = 0u64;
    for _ in 0..16 {
        let mut b = [0; 16];
        if do_konca(plik, miejsce, &mut b)? < 16 {
            break;
        }
        let dlugosc = match u32::from_be_bytes([b[0], b[1], b[2], b[3]]) {
            0 => break,
            1 => u64::from_be_bytes(b[8..].try_into().unwrap()),
            d => d.into(),
        };
        if &b[4..8] == b"moov" {
            let mut opisy = vec![0; dlugosc.min(4 << 20) as usize];
            let ile = do_konca(plik, miejsce, &mut opisy)?;
            let opisy = &opisy[..ile];
            // Opis aparatu to mały TIFF.
            if let Some(od) = memmem::find(opisy, b"CMT1")
                && let Some(tiff) = Tiff::nowy(&opisy[od + 4..], miejsce + od as u64 + 4)
            {
                let mut aparat = Opis::default();
                tiff.przejrzyj(plik, &mut aparat)?;
                opis.obrot = aparat.obrot;
            }
            // Pierwsza ścieżka to zdjęcie JPG w pełnej wielkości.
            let pole = |nazwa: &[u8], od: usize| {
                let od = memmem::find(opisy, nazwa)? + nazwa.len() + od;
                Some(u32::from_be_bytes(opisy.get(od..od + 4)?.try_into().unwrap()))
            };
            let adres = || Some(u64::from(pole(b"co64", 8)?) << 32 | u64::from(pole(b"co64", 12)?));
            // Jedna długość dla wszystkich zdjęć na ścieżce, a zamiast niej zero i osobna lista.
            let dlugosc = pole(b"stsz", 4).filter(|&d| d > 0).or_else(|| pole(b"stsz", 12));
            opis.miejsca.extend(adres().zip(dlugosc.map(u64::from)));
        }
        let Some(dalej) = miejsce.checked_add(dlugosc.max(8)) else { break };
        miejsce = dalej;
    }
    Ok(opis)
}
