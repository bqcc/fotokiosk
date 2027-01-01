//! HEIC, HEIF i AVIF przez `heif.dll` (libheif z libde265 i dav1d). Licencja LGPL wymaga, żeby
//! bibliotekę dało się podmienić, więc leży obok programu i jest wczytywana przy pierwszym takim
//! zdjęciu. Jak powstaje: `heif/zbuduj-heif.ps1`.

use crate::{Blad, NAJWIECEJ_PAMIECI, Obraz, wada};
use libloading::os::windows::{LOAD_WITH_ALTERED_SEARCH_PATH, Library};
use std::{
    ffi::{CStr, c_char, c_int, c_void},
    io::{self, Read, Seek, SeekFrom},
    marker::PhantomData,
    mem::ManuallyDrop,
    ptr::{null, null_mut},
    sync::LazyLock,
};

/// Czy plik o takim początku jest z tej rodziny. CR3 ma podobny początek, ale to RAW.
pub fn rozpoznaj(poczatek: &[u8]) -> bool {
    const MARKI: [&[u8; 4]; 14] = [
        b"heic", b"heix", b"heim", b"heis", b"hevc", b"hevx", b"hevm", b"hevs", b"mif1", b"mif2", b"msf1", b"miaf",
        b"avif", b"avis",
    ];
    poczatek.get(4..8) == Some(b"ftyp") && MARKI.iter().any(|m| poczatek.get(8..12) == Some(&m[..]))
}

/// Ile pamięci zajmuje rozpakowywanie zdjęcia: gotowe piksele i to, co potrzebuje dekoder.
pub fn pamiec((szer, wys): (u32, u32)) -> usize {
    szer as usize * wys as usize * 10
}

/// Czy na końcu pliku niczego nie brakuje. Biblioteka oddaje ucięte zdjęcie bez błędu, a takiego
/// nie wolno wydrukować.
pub fn caly(dane: &[u8]) -> bool {
    let mut reszta = dane;
    while reszta.len() >= 16 {
        let dlugosc = match u32::from_be_bytes(reszta[..4].try_into().unwrap()) {
            0 => return true,
            1 => u64::from_be_bytes(reszta[8..16].try_into().unwrap()),
            d => d.into(),
        };
        let Some(dalej) = usize::try_from(dlugosc.max(8)).ok().and_then(|d| reszta.get(d..)) else { return false };
        reszta = dalej;
    }
    true
}

#[repr(C)]
struct Wynik {
    kod: c_int,
    szczegol: c_int,
    opis: *const c_char,
}

impl Wynik {
    fn sprawdz(self) -> Result<(), Blad> {
        if self.kod == 0 {
            return Ok(());
        }
        // SAFETY: biblioteka zawsze podaje opis, ważny do następnego jej wywołania.
        let opis = if self.opis.is_null() { "".into() } else { unsafe { CStr::from_ptr(self.opis) }.to_string_lossy() };
        Err(wada(format!("heif {}.{}: {opis}", self.kod, self.szczegol)))
    }
}

/// `heif_reader` w wersji 1.
#[repr(C)]
struct Funkcje {
    wersja: c_int,
    miejsce: extern "C" fn(*mut c_void) -> i64,
    czytaj: extern "C" fn(*mut c_void, usize, *mut c_void) -> c_int,
    przejdz: extern "C" fn(i64, *mut c_void) -> c_int,
    czekaj: extern "C" fn(i64, *mut c_void) -> c_int,
}

macro_rules! funkcje {
    ($($nazwa:ident($($typ:ty),*) $(-> $wynik:ty)?;)*) => {
        /// Nazwy jak w bibliotece.
        #[allow(non_snake_case)]
        struct Dll { $($nazwa: unsafe extern "C" fn($($typ),*) $(-> $wynik)?,)* }

        impl Dll {
            fn wczytaj() -> Result<Self, String> {
                let obok = std::env::current_exe().map_err(|e| e.to_string())?.with_file_name("heif.dll");
                let blad = |e| format!("Brakuje pliku {} albo jest uszkodzony.\n\n{e}", obok.display());
                // Testy i próby na komputerze, na którym powstaje program.
                let z_repozytorium = concat!(env!("CARGO_MANIFEST_DIR"), r"\heif\heif.dll").into();
                let plik = if obok.exists() { &obok } else { &z_repozytorium };
                // SAFETY: to nasza biblioteka, podana pełną ścieżką. Typy funkcji są z jej nagłówków.
                unsafe {
                    // Zostaje w pamięci do końca programu, więc adresy funkcji są zawsze dobre.
                    let dll = ManuallyDrop::new(Library::load_with_flags(plik, LOAD_WITH_ALTERED_SEARCH_PATH).map_err(blad)?);
                    Ok(Self { $($nazwa: *dll.get(concat!(stringify!($nazwa), "\0").as_bytes()).map_err(blad)?,)* })
                }
            }
        }
    };
}

funkcje! {
    heif_context_alloc() -> *mut c_void;
    heif_context_free(*mut c_void);
    heif_context_set_max_decoding_threads(*mut c_void, c_int);
    heif_context_read_from_memory_without_copy(*mut c_void, *const u8, usize, *const c_void) -> Wynik;
    heif_context_read_from_reader(*mut c_void, *const Funkcje, *mut c_void, *const c_void) -> Wynik;
    heif_context_get_primary_image_handle(*mut c_void, *mut *mut c_void) -> Wynik;
    heif_image_handle_release(*const c_void);
    heif_image_handle_get_width(*const c_void) -> c_int;
    heif_image_handle_get_height(*const c_void) -> c_int;
    heif_image_handle_get_list_of_thumbnail_IDs(*const c_void, *mut u32, c_int) -> c_int;
    heif_image_handle_get_thumbnail(*const c_void, u32, *mut *mut c_void) -> Wynik;
    heif_image_handle_get_raw_color_profile_size(*const c_void) -> usize;
    heif_image_handle_get_raw_color_profile(*const c_void, *mut u8) -> Wynik;
    heif_image_handle_get_list_of_metadata_block_IDs(*const c_void, *const c_char, *mut u32, c_int) -> c_int;
    heif_image_handle_get_metadata_size(*const c_void, u32) -> usize;
    heif_image_handle_get_metadata(*const c_void, u32, *mut u8) -> Wynik;
    heif_decode_image(*const c_void, *mut *mut c_void, c_int, c_int, *const c_void) -> Wynik;
    heif_image_release(*const c_void);
    heif_image_get_primary_width(*const c_void) -> c_int;
    heif_image_get_primary_height(*const c_void) -> c_int;
    heif_image_get_plane_readonly2(*const c_void, c_int, *mut usize) -> *const u8;
}

const RGB: c_int = 1;
const RGBA_RAZEM: c_int = 11;
const KANAL_RAZEM: c_int = 10;

static DLL: LazyLock<Result<Dll, String>> = LazyLock::new(Dll::wczytaj);

/// Dlaczego zdjęcia HEIC i AVIF się nie otworzą. Dla obsługi.
pub fn sprawdz() -> Result<(), String> {
    DLL.as_ref().map(|_| ()).map_err(String::clone)
}

fn dll() -> Result<&'static Dll, Blad> {
    DLL.as_ref().map_err(wada)
}

pub trait Plik: Read + Seek {}
impl<T: Read + Seek> Plik for T {}

/// Plik czytany kawałkami: do wymiarów i miniatury wystarcza zwykle sam początek.
struct Zrodlo<'a> {
    plik: &'a mut dyn Plik,
    miejsce: u64,
    /// Dalej biblioteka nie musi zaglądać. Bez tego szukałaby końca pliku, a telefon oddałby go
    /// wtedy w całości.
    granica: u64,
    blad: Option<io::Error>,
}

impl<'a> Zrodlo<'a> {
    fn nowe(plik: &'a mut dyn Plik) -> Result<Self, Blad> {
        // Na początku pliku są opisane bloki. W „meta” jest opis zdjęć, a zaraz za nim zdjęcia.
        let (mut miejsce, mut jest_opis) = (0u64, false);
        let granica = loop {
            let mut b = [0; 16];
            plik.seek(SeekFrom::Start(miejsce))?;
            if let Err(e) = plik.read_exact(&mut b) {
                if jest_opis && e.kind() == io::ErrorKind::UnexpectedEof {
                    break u64::MAX;
                }
                return Err(e.into());
            }
            let dlugosc = match u32::from_be_bytes([b[0], b[1], b[2], b[3]]) {
                0 if jest_opis => break u64::MAX,
                0 => return Err(wada("heif: brak opisu zdjęć")),
                1 => u64::from_be_bytes(b[8..].try_into().unwrap()),
                d => d.into(),
            };
            miejsce = miejsce.checked_add(dlugosc.max(8)).ok_or_else(|| wada("heif: zła długość bloku"))?;
            if jest_opis {
                break miejsce;
            }
            jest_opis = &b[4..8] == b"meta";
        };
        plik.seek(SeekFrom::Start(0))?;
        Ok(Self { plik, miejsce: 0, granica, blad: None })
    }

    fn przejdz(&mut self, dokad: u64) -> io::Result<()> {
        // Ruch w obrębie bufora nie czyta pliku od nowa.
        self.plik.seek_relative(dokad as i64 - self.miejsce as i64)?;
        self.miejsce = dokad;
        Ok(())
    }

    fn zapisz_blad(&mut self, wynik: io::Result<()>) -> c_int {
        match wynik {
            Ok(()) => 0,
            Err(e) => {
                self.blad.get_or_insert(e);
                1
            }
        }
    }
}

/// SAFETY we wszystkich czterech: biblioteka oddaje wskaźnik, który dostała w `z_pliku`, a
/// `Zrodlo` żyje dłużej niż jej kontekst i nikt inny go wtedy nie używa.
extern "C" fn miejsce(z: *mut c_void) -> i64 {
    unsafe { &*z.cast::<Zrodlo>() }.miejsce as i64
}

extern "C" fn czytaj(cel: *mut c_void, ile: usize, z: *mut c_void) -> c_int {
    let (z, cel) = unsafe { (&mut *z.cast::<Zrodlo>(), std::slice::from_raw_parts_mut(cel.cast::<u8>(), ile)) };
    let wynik = z.plik.read_exact(cel);
    z.miejsce += ile as u64;
    z.zapisz_blad(wynik)
}

extern "C" fn przejdz(dokad: i64, z: *mut c_void) -> c_int {
    let z = unsafe { &mut *z.cast::<Zrodlo>() };
    let wynik = z.przejdz(dokad as u64);
    z.zapisz_blad(wynik)
}

extern "C" fn czekaj(dokad: i64, z: *mut c_void) -> c_int {
    const JEST: c_int = 0;
    const ZA_KONCEM: c_int = 2;
    if dokad as u64 <= unsafe { &*z.cast::<Zrodlo>() }.granica { JEST } else { ZA_KONCEM }
}

static CZYTNIK: Funkcje = Funkcje { wersja: 1, miejsce, czytaj, przejdz, czekaj };

/// Otwarty plik. Obrót jest w nim zapisany osobno i biblioteka sama go uwzględnia, więc obrotu z
/// EXIF już nie dokładamy.
pub struct Heif<'a> {
    dll: &'static Dll,
    kontekst: *mut c_void,
    uchwyt: *mut c_void,
    zrodlo: *mut Zrodlo<'a>,
    _dane: PhantomData<&'a [u8]>,
}

impl Drop for Heif<'_> {
    fn drop(&mut self) {
        // SAFETY: wskaźniki są z tej biblioteki albo puste, a każdy zwalniamy raz.
        unsafe {
            if !self.uchwyt.is_null() {
                (self.dll.heif_image_handle_release)(self.uchwyt);
            }
            (self.dll.heif_context_free)(self.kontekst);
            if !self.zrodlo.is_null() {
                drop(Box::from_raw(self.zrodlo));
            }
        }
    }
}

impl<'a> Heif<'a> {
    fn pusty() -> Result<Self, Blad> {
        let dll = dll()?;
        // SAFETY: bez argumentów.
        let kontekst = unsafe { (dll.heif_context_alloc)() };
        if kontekst.is_null() {
            return Err(wada("heif: brak pamięci"));
        }
        Ok(Self { dll, kontekst, uchwyt: null_mut(), zrodlo: null_mut(), _dane: PhantomData })
    }

    /// Cały plik. `watki`: na ile wątków może rozłożyć kafelki jednego zdjęcia.
    pub fn z_pamieci(dane: &'a [u8], watki: usize) -> Result<Self, Blad> {
        let mut h = Self::pusty()?;
        // SAFETY: `dane` żyją dłużej niż kontekst, pilnuje tego czas życia 'a.
        unsafe {
            (h.dll.heif_context_set_max_decoding_threads)(h.kontekst, watki as c_int);
            (h.dll.heif_context_read_from_memory_without_copy)(h.kontekst, dane.as_ptr(), dane.len(), null()).sprawdz()?;
        }
        h.glowne()?;
        Ok(h)
    }

    /// Tylko to, co będzie potrzebne.
    pub fn z_pliku(plik: &'a mut dyn Plik) -> Result<Self, Blad> {
        let mut h = Self::pusty()?;
        h.zrodlo = Box::into_raw(Box::new(Zrodlo::nowe(plik)?));
        // SAFETY: `zrodlo` zwalniamy dopiero po kontekście, a `CZYTNIK` jest statyczny.
        let wynik = unsafe {
            (h.dll.heif_context_set_max_decoding_threads)(h.kontekst, 0);
            (h.dll.heif_context_read_from_reader)(h.kontekst, &CZYTNIK, h.zrodlo.cast(), null())
        };
        h.wynik(wynik)?;
        h.glowne()?;
        Ok(h)
    }

    /// Wyjęty nośnik to nie to samo co uszkodzone zdjęcie.
    fn wynik(&self, wynik: Wynik) -> Result<(), Blad> {
        let wynik = wynik.sprawdz();
        // SAFETY: biblioteka skończyła pracę, więc nikt inny nie używa źródła.
        let odczyt = unsafe { self.zrodlo.as_mut() }.and_then(|z| z.blad.take());
        wynik.map_err(|e| odczyt.map_or(e, Blad::from))
    }

    fn glowne(&mut self) -> Result<(), Blad> {
        // SAFETY: kontekst jest otwarty.
        let wynik = unsafe { (self.dll.heif_context_get_primary_image_handle)(self.kontekst, &mut self.uchwyt) };
        self.wynik(wynik)
    }

    fn wymiary_uchwytu(&self, uchwyt: *const c_void) -> Result<(u32, u32), Blad> {
        // SAFETY: uchwyt jest z tego kontekstu.
        let (szer, wys) =
            unsafe { ((self.dll.heif_image_handle_get_width)(uchwyt), (self.dll.heif_image_handle_get_height)(uchwyt)) };
        if szer < 1 || wys < 1 {
            return Err(wada("heif: puste zdjęcie"));
        }
        if szer as usize * wys as usize * 4 > NAJWIECEJ_PAMIECI {
            return Err(wada("zdjęcie jest za duże"));
        }
        Ok((szer as u32, wys as u32))
    }

    /// Już po obrocie.
    pub fn wymiary(&self) -> Result<(u32, u32), Blad> {
        self.wymiary_uchwytu(self.uchwyt)
    }

    pub fn icc(&self) -> Option<Vec<u8>> {
        // SAFETY: bufor ma rozmiar, który podała biblioteka.
        unsafe {
            let mut icc = vec![0; (self.dll.heif_image_handle_get_raw_color_profile_size)(self.uchwyt)];
            if icc.is_empty() {
                return None;
            }
            (self.dll.heif_image_handle_get_raw_color_profile)(self.uchwyt, icc.as_mut_ptr()).sprawdz().ok()?;
            Some(icc)
        }
    }

    /// Opis z aparatu, od nagłówka TIFF.
    pub fn exif(&self) -> Option<Vec<u8>> {
        // SAFETY: bufor ma rozmiar, który podała biblioteka.
        let exif = unsafe {
            let mut id = 0;
            if (self.dll.heif_image_handle_get_list_of_metadata_block_IDs)(self.uchwyt, c"Exif".as_ptr(), &mut id, 1) < 1 {
                return None;
            }
            let mut exif = vec![0; (self.dll.heif_image_handle_get_metadata_size)(self.uchwyt, id)];
            if exif.len() < 8 {
                return None;
            }
            (self.dll.heif_image_handle_get_metadata)(self.uchwyt, id, exif.as_mut_ptr()).sprawdz().ok()?;
            exif
        };
        // Pierwsze cztery bajty mówią, ile po nich przeskoczyć.
        let od = u32::from_be_bytes(exif[..4].try_into().unwrap()) as usize;
        Some(exif.get(od.checked_add(4)?..)?.to_vec())
    }

    /// Miniatura o dłuższym boku co najmniej `bok`. `None`: nie ma takiej.
    pub fn miniatura(&self, bok: u32) -> Result<Option<Obraz>, Blad> {
        let cale = self.wymiary()?;
        let mut numery = [0; 8];
        // SAFETY: biblioteka wpisze najwyżej tyle numerów, ile jest miejsc.
        let ile = unsafe {
            (self.dll.heif_image_handle_get_list_of_thumbnail_IDs)(self.uchwyt, numery.as_mut_ptr(), numery.len() as c_int)
        };
        for &id in &numery[..(ile.max(0) as usize).min(numery.len())] {
            let mut uchwyt = null_mut();
            // SAFETY: numer jest z listy, a uchwyt zwalniamy zaraz po użyciu.
            let wynik = unsafe { (self.dll.heif_image_handle_get_thumbnail)(self.uchwyt, id, &mut uchwyt) };
            if self.wynik(wynik).is_err() {
                continue;
            }
            let pasuje = self.wymiary_uchwytu(uchwyt).is_ok_and(|(s, w)| {
                let (mini, duze) = (s as f32 / w as f32, cale.0 as f32 / cale.1 as f32);
                s.max(w) >= bok && (mini / duze - 1.0).abs() < 0.02
            });
            let obraz = pasuje.then(|| self.rozpakuj_uchwyt(uchwyt));
            // SAFETY: jak wyżej.
            unsafe { (self.dll.heif_image_handle_release)(uchwyt) };
            match obraz {
                Some(Ok(obraz)) => return Ok(Some(obraz)),
                Some(Err(e @ Blad::Odczyt(_))) => return Err(e),
                _ => {}
            }
        }
        Ok(None)
    }

    /// RGBA na białym tle, w kolorach z profilu [`Heif::icc`] albo, gdy go nie ma, w sRGB.
    pub fn rozpakuj(&self) -> Result<Obraz, Blad> {
        self.rozpakuj_uchwyt(self.uchwyt)
    }

    fn rozpakuj_uchwyt(&self, uchwyt: *const c_void) -> Result<Obraz, Blad> {
        self.wymiary_uchwytu(uchwyt)?;
        struct Zwolnij(&'static Dll, *mut c_void);
        impl Drop for Zwolnij {
            fn drop(&mut self) {
                // SAFETY: obraz jest z tej biblioteki albo pusty, co ona sama sprawdza.
                unsafe { (self.0.heif_image_release)(self.1) };
            }
        }
        let mut obraz = Zwolnij(self.dll, null_mut());
        // SAFETY: wiersze czytamy tylko w granicach, które podała biblioteka.
        unsafe {
            let wynik = (self.dll.heif_decode_image)(uchwyt, &mut obraz.1, RGB, RGBA_RAZEM, null());
            self.wynik(wynik)?;
            let szer = (self.dll.heif_image_get_primary_width)(obraz.1);
            let wys = (self.dll.heif_image_get_primary_height)(obraz.1);
            let mut odstep = 0;
            let wiersze = (self.dll.heif_image_get_plane_readonly2)(obraz.1, KANAL_RAZEM, &mut odstep);
            let wiersz = szer.max(0) as usize * 4;
            if wiersze.is_null() || wiersz == 0 || wys < 1 || odstep < wiersz {
                return Err(wada("heif: puste zdjęcie"));
            }
            let mut piksele = Vec::with_capacity(wiersz * wys as usize);
            for y in 0..wys as usize {
                piksele.extend_from_slice(std::slice::from_raw_parts(wiersze.add(y * odstep), wiersz));
            }
            let mut gotowy = Obraz { szer: szer as u32, wys: wys as u32, piksele };
            gotowy.na_bialym();
            Ok(gotowy)
        }
    }
}
