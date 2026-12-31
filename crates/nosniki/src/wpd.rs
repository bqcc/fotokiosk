//! Rozmowa z telefonem przez Windows Portable Devices: Android (MTP), iPhone i aparaty (PTP).
//! Telefon nie ma litery dysku ani zwykłych plików, tylko obiekty z numerami.
//!
//! Niczego w telefonie nie zmieniamy. Listę i całe pliki czytamy z połączenia tylko do odczytu.
//! Windows nie przepuszcza przez nie polecenia „podaj fragment pliku”, dlatego [`Fragmenty`]
//! mają osobne połączenie, które potrafi wydać tylko to jedno polecenie.
//!
//! Wszystko stąd działa w jednym wątku telefonu, patrz `telefon`.

use crate::telefon::{Obiekt, Opis, Ruch, Urzadzenie};
use std::{
    collections::{BTreeSet, HashMap},
    ffi::c_void,
    hash::{DefaultHasher, Hash, Hasher},
    io,
    sync::{Arc, mpsc},
    time::{Duration, SystemTime},
};
use windows::{
    Win32::{
        Devices::{
            DeviceAndDriverInstallation::{
                CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_Get_Device_Interface_List_SizeW,
                CM_Get_Device_Interface_ListW, CR_SUCCESS,
            },
            PortableDevices::*,
        },
        Foundation::{FILETIME, GENERIC_READ, GENERIC_WRITE, PROPERTYKEY},
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, IStream,
                STGM_READ, StructuredStorage::PROPVARIANT,
            },
            Time::{FileTimeToSystemTime, SystemTimeToFileTime, TzSpecificLocalTimeToSystemTime},
            Variant::VT_DATE,
        },
    },
    core::{GUID, HRESULT, HSTRING, Interface, PCWSTR, PWSTR, Ref, implement},
};

/// Tyle najwyżej czekamy na następną porcję opisów, zanim zapytamy o każdy plik osobno.
/// Musi być krótsze niż czas, po którym telefon uznajemy za zawieszony.
const CISZA_W_OPISACH: Duration = Duration::from_secs(12);
/// Dla kilku plików odczyt zbiorczy nic nie przyspiesza.
const OPLACA_SIE_ZBIORCZO: usize = 8;

/// Telefony i aparaty podłączone w tej chwili. To pytanie do Windows, a nie do telefonu, więc
/// zawieszony telefon go nie wstrzyma.
pub fn podlaczone() -> BTreeSet<String> {
    let mut dlugosc = 0;
    let mut bufor;
    let (klasa, obecne) = (&GUID_DEVINTERFACE_WPD, CM_GET_DEVICE_INTERFACE_LIST_PRESENT);
    // SAFETY: Windows zapisuje najwyżej tyle znaków, ile ma `bufor`.
    unsafe {
        if CM_Get_Device_Interface_List_SizeW(&mut dlugosc, klasa, PCWSTR::null(), obecne) != CR_SUCCESS {
            return BTreeSet::new();
        }
        bufor = vec![0u16; dlugosc as usize];
        if CM_Get_Device_Interface_ListW(klasa, PCWSTR::null(), &mut bufor, obecne) != CR_SUCCESS {
            return BTreeSet::new();
        }
    }
    let nazwy = bufor.split(|&c| c == 0).filter(|n| !n.is_empty()).map(String::from_utf16_lossy);
    // Pendrive'y i karty Windows zgłasza także tutaj, a my mamy je już z litery dysku.
    nazwy.filter(|n| !n.to_lowercase().contains("wpdbusenum")).collect()
}

/// iPhone zamienia HEIC na JPG dopiero przy odczycie całego pliku. Fragment mógłby więc pochodzić
/// z innej wersji zdjęcia niż ta, którą wydrukujemy.
fn od_apple(id: &str) -> bool {
    id.to_lowercase().contains("vid_05ac")
}

pub struct Wpd {
    tresc: IPortableDeviceContent,
    wlasciwosci: IPortableDeviceProperties,
    zasoby: IPortableDeviceResources,
    /// Opisy całego folderu naraz. Nie każde urządzenie to potrafi.
    zbiorczo: Option<IPortableDevicePropertiesBulk>,
    klucze: IPortableDeviceKeyCollection,
    klucze_dat: IPortableDeviceKeyCollection,
    /// `None`: urządzenie nie umie podać fragmentu, więc czytamy całe pliki.
    fragmenty: Option<Fragmenty>,
    /// Ostatni plik przeczytany w całości tylko po to, żeby oddać jego fragment.
    ostatni: Option<(String, Vec<u8>)>,
    ruch: Arc<Ruch>,
    // Zwalniane na końcu, po wszystkim, co z niego korzysta.
    _urzadzenie: IPortableDevice,
}

impl Wpd {
    pub fn otworz(id: &str, ruch: Arc<Ruch>) -> io::Result<Self> {
        // SAFETY: zwykłe wywołania COM w wątku, który sam je przygotował.
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            let urzadzenie = polacz(id, GENERIC_READ.0)?;
            let tresc = urzadzenie.Content()?;
            let wlasciwosci = tresc.Properties()?;
            Ok(Self {
                zasoby: tresc.Transfer()?,
                zbiorczo: wlasciwosci.cast().ok(),
                klucze: klucze(&[
                    WPD_OBJECT_ID,
                    WPD_OBJECT_ORIGINAL_FILE_NAME,
                    WPD_OBJECT_NAME,
                    WPD_OBJECT_SIZE,
                    WPD_OBJECT_CONTENT_TYPE,
                    WPD_OBJECT_DATE_MODIFIED,
                    WPD_OBJECT_ISHIDDEN,
                ])?,
                // Android ich nie podaje, a pytanie o nie kosztuje kilka milisekund na plik.
                klucze_dat: klucze(&[WPD_OBJECT_DATE_CREATED, WPD_OBJECT_DATE_AUTHORED])?,
                fragmenty: (!od_apple(id))
                    .then(|| polacz(id, GENERIC_READ.0 | GENERIC_WRITE.0).ok())
                    .flatten()
                    .map(|urzadzenie| Fragmenty { urzadzenie, sprawdzone: false }),
                ostatni: None,
                ruch,
                wlasciwosci,
                tresc,
                _urzadzenie: urzadzenie,
            })
        }
    }

    fn numery(&self, id: &str, najwyzej: usize) -> io::Result<Vec<String>> {
        let mut numery = Vec::new();
        // SAFETY: napisy zwrócone przez `Next` należą do nas i zwalnia je `napis`.
        unsafe {
            let kolejne = self.tresc.EnumObjects(0, &HSTRING::from(id), None)?;
            while numery.len() < najwyzej {
                let mut porcja = [PWSTR::null(); 128];
                let mut ile = 0;
                let wynik = kolejne.Next(&mut porcja, &mut ile);
                self.ruch.jest();
                numery.extend(porcja[..ile as usize].iter().filter_map(|&n| napis(n)));
                if ile == 0 || wynik.is_err() {
                    wynik.ok()?;
                    break;
                }
            }
        }
        Ok(numery)
    }

    /// Opisy wszystkich plików z folderu jednym pytaniem. `None`: to urządzenie tak nie umie.
    fn opisy_zbiorczo(&self, folder: &str) -> Option<HashMap<String, Czesciowy>> {
        let zbiorczo = self.zbiorczo.as_ref()?;
        let (nadaj, porcje) = mpsc::channel();
        let odbiorca: IPortableDevicePropertiesBulkCallback = Odbiorca(nadaj).into();
        let mut opisy = HashMap::<String, Czesciowy>::new();
        // SAFETY: `odbiorca` żyje tak długo, jak trzyma go Windows (licznik odwołań COM).
        unsafe {
            let folder = HSTRING::from(folder);
            let praca = zbiorczo
                .QueueGetValuesByObjectFormat(&WPD_OBJECT_FORMAT_ALL, &folder, 1, &self.klucze, &odbiorca)
                .ok()?;
            zbiorczo.Start(&praca).ok()?;
            loop {
                match porcje.recv_timeout(CISZA_W_OPISACH) {
                    Ok(Porcja::Opisy(nowe)) => {
                        self.ruch.jest();
                        // Każda cecha pliku przychodzi w osobnym wierszu.
                        nowe.into_iter().for_each(|(id, o)| opisy.entry(id).or_default().uzupelnij(o));
                    }
                    Ok(Porcja::Koniec(dobrze)) => return dobrze.then_some(opisy),
                    Err(_) => {
                        _ = zbiorczo.Cancel(&praca);
                        return None;
                    }
                }
            }
        }
    }

    fn opis_obiektu(&self, id: &str) -> windows::core::Result<Czesciowy> {
        // SAFETY: zwykłe wywołania COM.
        unsafe {
            let id = HSTRING::from(id);
            let mut opis = czesciowy(&self.wlasciwosci.GetValues(&id, &self.klucze)?);
            if opis.data.is_none()
                && opis.folder == Some(false)
                && let Ok(daty) = self.wlasciwosci.GetValues(&id, &self.klucze_dat)
            {
                opis.data = data(&daty, &WPD_OBJECT_DATE_CREATED).or_else(|| data(&daty, &WPD_OBJECT_DATE_AUTHORED));
            }
            Ok(opis)
        }
    }

    fn otworz_plik(&self, id: &str) -> io::Result<(IStream, usize)> {
        let (mut porcja, mut strumien) = (0, None);
        // SAFETY: Windows wypełnia `porcja` i `strumien`.
        unsafe {
            let id = HSTRING::from(id);
            self.zasoby.GetStream(&id, &WPD_RESOURCE_DEFAULT, STGM_READ.0, &mut porcja, &mut strumien)?;
        }
        let strumien = strumien.ok_or_else(|| io::Error::other("telefon nie podał pliku"))?;
        Ok((strumien, (porcja as usize).clamp(64 << 10, 4 << 20)))
    }

    /// Dopisuje następne bajty. `false`: koniec pliku.
    fn dalej(&self, strumien: &IStream, dane: &mut Vec<u8>, ile: usize) -> io::Result<bool> {
        let bylo = dane.len();
        dane.resize(bylo + ile, 0);
        let mut przeczytane = 0;
        // SAFETY: za `bylo` jest dokładnie `ile` bajtów miejsca.
        let wynik = unsafe { strumien.Read(dane[bylo..].as_mut_ptr().cast(), ile as u32, Some(&mut przeczytane)) };
        dane.truncate(bylo + (przeczytane as usize).min(ile));
        self.ruch.jest();
        wynik.ok()?;
        Ok(przeczytane > 0)
    }
}

impl Wpd {
    fn caly(&mut self, plik: &str) -> io::Result<&[u8]> {
        if self.ostatni.as_ref().is_none_or(|(id, _)| id != plik) {
            self.ostatni = None;
            self.ostatni = Some((plik.into(), self.wczytaj(plik, crate::NAJWIEKSZY_PLIK)?));
        }
        Ok(self.ostatni.as_ref().map_or(&[], |(_, dane)| dane))
    }
}

fn fragment(dane: &[u8], od: u64, ile: usize) -> &[u8] {
    let od = usize::try_from(od).unwrap_or(usize::MAX).min(dane.len());
    &dane[od..dane.len().min(od.saturating_add(ile))]
}

/// `dostep`: czego Windows ma nam pozwolić używać.
///
/// # Safety
/// Wątek musi mieć przygotowane COM.
unsafe fn polacz(id: &str, dostep: u32) -> windows::core::Result<IPortableDevice> {
    unsafe {
        let klient = polecenie()?;
        klient.SetStringValue(&WPD_CLIENT_NAME, windows::core::w!("Fotokiosk"))?;
        klient.SetUnsignedIntegerValue(&WPD_CLIENT_DESIRED_ACCESS, dostep)?;
        let urzadzenie: IPortableDevice = CoCreateInstance(&PortableDeviceFTM, None, CLSCTX_INPROC_SERVER)?;
        urzadzenie.Open(&HSTRING::from(id), &klient)?;
        Ok(urzadzenie)
    }
}

/// # Safety
/// Jak w [`polacz`].
unsafe fn polecenie() -> windows::core::Result<IPortableDeviceValues> {
    unsafe { CoCreateInstance(&PortableDeviceValues, None, CLSCTX_INPROC_SERVER) }
}

/// Początek zdjęcia bez czytania reszty: 7 ms zamiast 330 ms. Tyle trwa zamknięcie pliku, którego
/// nie przeczytaliśmy do końca.
struct Fragmenty {
    urzadzenie: IPortableDevice,
    /// Pierwszy fragment był taki sam jak przy zwykłym odczycie.
    sprawdzone: bool,
}

impl Fragmenty {
    /// Standardowe polecenie PTP i MTP: numer pliku, od którego bajtu, ile. Niczego nie zmienia.
    const GET_PARTIAL_OBJECT: u32 = 0x101B;
    const UDALO_SIE: u32 = 0x2001;

    fn czytaj(&self, plik: &str, od: u64, ile: usize) -> io::Result<Vec<u8>> {
        // Windows nazywa pliki literą „o” i numerem, jaki nadał im telefon.
        let numer = plik.strip_prefix('o').and_then(|n| u32::from_str_radix(n, 16).ok());
        let (Some(numer), Ok(od), Ok(ile)) = (numer, u32::try_from(od), u32::try_from(ile)) else {
            return Err(io::ErrorKind::Unsupported.into());
        };
        // SAFETY: zwykłe wywołania COM.
        unsafe {
            let parametry: IPortableDevicePropVariantCollection =
                CoCreateInstance(&PortableDevicePropVariantCollection, None, CLSCTX_INPROC_SERVER)?;
            [numer, od, ile].into_iter().try_for_each(|p| parametry.Add(&PROPVARIANT::from(p)))?;
            let poczatek = polecenie()?;
            poczatek.SetUnsignedIntegerValue(&WPD_PROPERTY_MTP_EXT_OPERATION_CODE, Self::GET_PARTIAL_OBJECT)?;
            poczatek.SetIPortableDevicePropVariantCollectionValue(&WPD_PROPERTY_MTP_EXT_OPERATION_PARAMS, &parametry)?;
            let odpowiedz = self.wydaj(&WPD_COMMAND_MTP_EXT_EXECUTE_COMMAND_WITH_DATA_TO_READ, &poczatek)?;
            let rozmowa = tekst(&odpowiedz, &WPD_PROPERTY_MTP_EXT_TRANSFER_CONTEXT).unwrap_or_default();
            let rozmowa = HSTRING::from(rozmowa);
            let razem = odpowiedz.GetUnsignedIntegerValue(&WPD_PROPERTY_MTP_EXT_TRANSFER_TOTAL_DATA_SIZE);
            let dane = razem.and_then(|razem| self.odbierz(&rozmowa, razem.min(ile)));

            // Rozmowę trzeba zamknąć także po błędzie, inaczej telefon czekałby na jej koniec.
            let koniec = polecenie()?;
            koniec.SetStringValue(&WPD_PROPERTY_MTP_EXT_TRANSFER_CONTEXT, &rozmowa)?;
            let wynik = self.wydaj(&WPD_COMMAND_MTP_EXT_END_DATA_TRANSFER, &koniec)?;
            if wynik.GetUnsignedIntegerValue(&WPD_PROPERTY_MTP_EXT_RESPONSE_CODE)? != Self::UDALO_SIE {
                return Err(io::ErrorKind::Unsupported.into());
            }
            Ok(dane?)
        }
    }

    unsafe fn odbierz(&self, rozmowa: &HSTRING, razem: u32) -> windows::core::Result<Vec<u8>> {
        let mut dane = Vec::with_capacity(razem as usize);
        while dane.len() < razem as usize {
            let brakuje = razem - dane.len() as u32;
            unsafe {
                let dalej = polecenie()?;
                dalej.SetStringValue(&WPD_PROPERTY_MTP_EXT_TRANSFER_CONTEXT, rozmowa)?;
                dalej.SetUnsignedIntegerValue(&WPD_PROPERTY_MTP_EXT_TRANSFER_NUM_BYTES_TO_READ, brakuje)?;
                // Windows chce tu dostać miejsce na wynik, choć oddaje go w nowym.
                dalej.SetBufferValue(&WPD_PROPERTY_MTP_EXT_TRANSFER_DATA, &vec![0; brakuje as usize])?;
                let odpowiedz = self.wydaj(&WPD_COMMAND_MTP_EXT_READ_DATA, &dalej)?;
                let ile = odpowiedz.GetUnsignedIntegerValue(&WPD_PROPERTY_MTP_EXT_TRANSFER_NUM_BYTES_READ)?;
                let (mut bufor, mut dlugosc) = (std::ptr::null_mut(), 0);
                odpowiedz.GetBufferValue(&WPD_PROPERTY_MTP_EXT_TRANSFER_DATA, &mut bufor, &mut dlugosc)?;
                if !bufor.is_null() {
                    dane.extend_from_slice(std::slice::from_raw_parts(bufor, ile.min(dlugosc).min(brakuje) as usize));
                    CoTaskMemFree(Some(bufor as *const c_void));
                }
                if ile == 0 {
                    break;
                }
            }
        }
        Ok(dane)
    }

    unsafe fn wydaj(&self, co: &PROPERTYKEY, tresc: &IPortableDeviceValues) -> windows::core::Result<IPortableDeviceValues> {
        unsafe {
            tresc.SetGuidValue(&WPD_PROPERTY_COMMON_COMMAND_CATEGORY, &co.fmtid)?;
            tresc.SetUnsignedIntegerValue(&WPD_PROPERTY_COMMON_COMMAND_ID, co.pid)?;
            let odpowiedz = self.urzadzenie.SendCommand(0, tresc)?;
            odpowiedz.GetErrorValue(&WPD_PROPERTY_COMMON_HRESULT)?.ok()?;
            Ok(odpowiedz)
        }
    }
}

impl Urzadzenie for Wpd {
    fn opis(&mut self) -> io::Result<Opis> {
        // SAFETY: zwykłe wywołania COM.
        let cechy = unsafe { self.wlasciwosci.GetValues(WPD_DEVICE_OBJECT_ID, None)? };
        let tekst = |klucz| tekst(&cechy, klucz).filter(|t| !t.trim().is_empty());
        let mut pojemnosc = 0;
        for pamiec in self.numery("DEVICE", 16)? {
            // SAFETY: jak wyżej.
            pojemnosc += unsafe {
                self.wlasciwosci
                    .GetValues(&HSTRING::from(pamiec), None)
                    .and_then(|c| c.GetUnsignedLargeIntegerValue(&WPD_STORAGE_CAPACITY))
                    .unwrap_or(0)
            };
        }
        let model = tekst(&WPD_DEVICE_MODEL);
        let numer = tekst(&WPD_DEVICE_SERIAL_NUMBER).map(|numer| {
            let mut h = DefaultHasher::new();
            // Tanie telefony potrafią mieć wszystkie ten sam numer, na przykład „0123456789ABCDEF”.
            (numer, &model, pojemnosc).hash(&mut h);
            (h.finish() as u32).max(1)
        });
        Ok(Opis { nazwa: tekst(&WPD_DEVICE_FRIENDLY_NAME).or(model).unwrap_or_default(), numer, pojemnosc })
    }

    fn pamieci(&mut self) -> io::Result<Vec<Obiekt>> {
        let numery = self.numery("DEVICE", usize::MAX)?;
        let opis = |id: String| Some(self.opis_obiektu(&id).ok()?.obiekt(id));
        // Pamięć jest dla nas folderem, cokolwiek telefon o niej mówi.
        Ok(numery.into_iter().filter_map(opis).map(|o| Obiekt { folder: true, ukryty: false, ..o }).collect())
    }

    fn pusty(&mut self, folder: &str) -> io::Result<bool> {
        Ok(self.numery(folder, 1)?.is_empty())
    }

    fn dzieci(&mut self, folder: &str) -> io::Result<Vec<Obiekt>> {
        let numery = self.numery(folder, usize::MAX)?;
        let mut opisy = HashMap::new();
        if numery.len() >= OPLACA_SIE_ZBIORCZO && self.zbiorczo.is_some() {
            match self.opisy_zbiorczo(folder) {
                Some(o) => opisy = o,
                // Następne foldery nie będą już na to czekać.
                None => self.zbiorczo = None,
            }
        }
        let mut obiekty = Vec::with_capacity(numery.len());
        for id in numery {
            let opis = match opisy.remove(&id) {
                Some(o) if o.wystarczy() => o,
                // Telefon pominął ten plik albo nie umie zbiorczo. Mógł też właśnie zniknąć.
                _ => {
                    let opis = self.opis_obiektu(&id);
                    self.ruch.jest();
                    let Ok(opis) = opis else { continue };
                    opis
                }
            };
            obiekty.push(opis.obiekt(id));
        }
        Ok(obiekty)
    }

    fn czytaj(&mut self, plik: &str, od: u64, ile: usize) -> io::Result<Vec<u8>> {
        if let Some(fragmenty) = &self.fragmenty
            && let Ok(dane) = fragmenty.czytaj(plik, od, ile)
        {
            self.ruch.jest();
            if fragmenty.sprawdzone {
                return Ok(dane);
            }
            // Raz na połączenie: czy to na pewno ten sam plik, który oddaje zwykły odczyt.
            let caly = self.caly(plik)?;
            let zgodne = fragment(caly, od, ile) == dane;
            self.fragmenty = self.fragmenty.take().filter(|_| zgodne).map(|f| Fragmenty { sprawdzone: true, ..f });
        }
        // Zamknięcie niedoczytanego pliku trwa dłużej niż przeczytanie go do końca.
        Ok(fragment(self.caly(plik)?, od, ile).to_vec())
    }

    fn wczytaj(&mut self, plik: &str, najwyzej: u64) -> io::Result<Vec<u8>> {
        let (strumien, porcja) = self.otworz_plik(plik)?;
        let mut dane = Vec::new();
        while self.dalej(&strumien, &mut dane, porcja)? {
            if dane.len() as u64 > najwyzej {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "za duży plik"));
            }
        }
        Ok(dane)
    }
}

/// To, co już wiadomo o pliku.
#[derive(Default)]
struct Czesciowy {
    nazwa_pliku: Option<String>,
    nazwa: Option<String>,
    rozmiar: Option<u64>,
    folder: Option<bool>,
    ukryty: Option<bool>,
    data: Option<SystemTime>,
}

impl Czesciowy {
    fn uzupelnij(&mut self, o: Self) {
        self.nazwa_pliku = self.nazwa_pliku.take().or(o.nazwa_pliku);
        self.nazwa = self.nazwa.take().or(o.nazwa);
        self.rozmiar = self.rozmiar.or(o.rozmiar);
        self.folder = self.folder.or(o.folder);
        self.ukryty = self.ukryty.or(o.ukryty);
        self.data = self.data.or(o.data);
    }

    /// Bez nazwy pliku nie wiadomo, czy to zdjęcie, a bez rodzaju, czy zajrzeć do środka.
    fn wystarczy(&self) -> bool {
        self.nazwa_pliku.is_some() && self.folder.is_some() && (self.folder == Some(true) || self.data.is_some())
    }

    fn obiekt(self, id: String) -> Obiekt {
        Obiekt {
            id,
            nazwa: self.nazwa_pliku.or(self.nazwa).unwrap_or_default(),
            folder: self.folder.unwrap_or(false),
            ukryty: self.ukryty.unwrap_or(false),
            rozmiar: self.rozmiar,
            zmieniony: self.data,
        }
    }
}

fn czesciowy(cechy: &IPortableDeviceValues) -> Czesciowy {
    let napis = |klucz| tekst(cechy, klucz).filter(|t| !t.is_empty());
    // SAFETY: zwykłe wywołania COM.
    unsafe {
        let rodzaj = cechy.GetGuidValue(&WPD_OBJECT_CONTENT_TYPE).ok();
        Czesciowy {
            nazwa_pliku: napis(&WPD_OBJECT_ORIGINAL_FILE_NAME),
            nazwa: napis(&WPD_OBJECT_NAME),
            rozmiar: cechy.GetUnsignedLargeIntegerValue(&WPD_OBJECT_SIZE).ok(),
            folder: rodzaj.map(|r| r == WPD_CONTENT_TYPE_FOLDER || r == WPD_CONTENT_TYPE_FUNCTIONAL_OBJECT),
            ukryty: cechy.GetBoolValue(&WPD_OBJECT_ISHIDDEN).ok().map(|u| u.as_bool()),
            data: data(cechy, &WPD_OBJECT_DATE_MODIFIED),
        }
    }
}

enum Porcja {
    Opisy(Vec<(String, Czesciowy)>),
    Koniec(bool),
}

/// Odbiera opisy z wątku Windows.
#[implement(IPortableDevicePropertiesBulkCallback)]
struct Odbiorca(mpsc::Sender<Porcja>);

impl IPortableDevicePropertiesBulkCallback_Impl for Odbiorca_Impl {
    fn OnStart(&self, _: *const GUID) -> windows::core::Result<()> {
        Ok(())
    }

    fn OnProgress(&self, _: *const GUID, wiersze: Ref<IPortableDeviceValuesCollection>) -> windows::core::Result<()> {
        let wiersze = wiersze.ok()?;
        let mut ile = 0u32;
        let mut opisy = Vec::new();
        // SAFETY: biblioteka opisuje licznik jako wejście, ale Windows zapisuje do niego wynik.
        unsafe {
            wiersze.GetCount(&raw mut ile)?;
            for i in 0..std::hint::black_box(ile) {
                let cechy = wiersze.GetAt(i)?;
                if let Some(id) = tekst(&cechy, &WPD_OBJECT_ID) {
                    opisy.push((id, czesciowy(&cechy)));
                }
            }
        }
        _ = self.0.send(Porcja::Opisy(opisy));
        Ok(())
    }

    fn OnEnd(&self, _: *const GUID, wynik: HRESULT) -> windows::core::Result<()> {
        _ = self.0.send(Porcja::Koniec(wynik.is_ok()));
        Ok(())
    }
}

fn klucze(lista: &[PROPERTYKEY]) -> windows::core::Result<IPortableDeviceKeyCollection> {
    // SAFETY: zwykłe wywołania COM.
    unsafe {
        let klucze: IPortableDeviceKeyCollection =
            CoCreateInstance(&PortableDeviceKeyCollection, None, CLSCTX_INPROC_SERVER)?;
        lista.iter().try_for_each(|k| klucze.Add(k))?;
        Ok(klucze)
    }
}

fn tekst(cechy: &IPortableDeviceValues, klucz: &PROPERTYKEY) -> Option<String> {
    // SAFETY: zwrócony napis należy do nas.
    unsafe { napis(cechy.GetStringValue(klucz).ok()?) }
}

/// Kopiuje napis od Windows i zwalnia jego pamięć.
///
/// # Safety
/// `n` jest puste albo pochodzi z wywołania COM, które oddało je na własność.
unsafe fn napis(n: PWSTR) -> Option<String> {
    if n.is_null() {
        return None;
    }
    unsafe {
        let tekst = String::from_utf16_lossy(n.as_wide());
        CoTaskMemFree(Some(n.0 as *const c_void));
        Some(tekst)
    }
}

fn data(cechy: &IPortableDeviceValues, klucz: &PROPERTYKEY) -> Option<SystemTime> {
    // SAFETY: pole `date` czytamy tylko wtedy, gdy wartość jest datą.
    unsafe {
        let wartosc = cechy.GetValue(klucz).ok()?;
        (wartosc.vt() == VT_DATE).then(|| z_daty_ole(wartosc.Anonymous.Anonymous.Anonymous.date)).flatten()
    }
}

/// Dni od 30.12.1899 według zegara ściennego, tak jak podaje je telefon.
fn z_daty_ole(dni: f64) -> Option<SystemTime> {
    const OD_1601_DO_1899: f64 = 109_205.0;
    const OD_1601_DO_1970: u64 = 11_644_473_600;
    const SEKUND: u64 = 10_000_000;
    // Zegar bez ustawionej daty podaje zero albo rok 1970. To nie jest data zdjęcia.
    if !(29_221.0..2_958_466.0).contains(&dni) {
        return None;
    }
    let t = ((dni + OD_1601_DO_1899) * 86_400.0).round() as u64 * SEKUND;
    let t = FILETIME { dwLowDateTime: t as u32, dwHighDateTime: (t >> 32) as u32 };
    let (mut lokalny, mut utc, mut wynik) = Default::default();
    // SAFETY: Windows tylko przelicza podane struktury.
    unsafe {
        FileTimeToSystemTime(&t, &mut lokalny).ok()?;
        TzSpecificLocalTimeToSystemTime(None, &lokalny, &mut utc).ok()?;
        SystemTimeToFileTime(&utc, &mut wynik).ok()?;
    }
    let t = (u64::from(wynik.dwHighDateTime) << 32 | u64::from(wynik.dwLowDateTime)) / SEKUND;
    Some(SystemTime::UNIX_EPOCH + Duration::from_secs(t.checked_sub(OD_1601_DO_1970)?))
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn iphone_nie_dostaje_pytan_o_fragmenty() {
        assert!(od_apple(r"\\?\usb#vid_05ac&pid_12a8&mi_00#6&1a2b3c&0&0000#{6ac27878-a6fa-4155-ba85-f98f491d4f33}"));
        assert!(!od_apple(r"\\?\usb#vid_2717&pid_ff40#abcdef#{6ac27878-a6fa-4155-ba85-f98f491d4f33}"));
    }

    #[test]
    fn data_z_telefonu_to_ten_sam_dzien_na_naszym_zegarze() {
        // 23.01.2023 18:19:10 i ostatnia chwila roku: strefa czasowa nie może przesunąć dnia.
        assert_eq!(crate::dzien(z_daty_ole(44_949.0 + 65_950.0 / 86_400.0).unwrap()), Some((2023, 1, 23)));
        assert_eq!(crate::dzien(z_daty_ole(46_387.0 + 86_399.0 / 86_400.0).unwrap()), Some((2026, 12, 31)));
        assert_eq!(crate::dzien(z_daty_ole(46_387.0).unwrap()), Some((2026, 12, 31)));
        for zla in [0.0, 25_569.0, -5.0, f64::NAN, f64::INFINITY] {
            assert_eq!(z_daty_ole(zla), None);
        }
    }

    #[test]
    fn pendrive_nie_udaje_telefonu() {
        assert!(podlaczone().iter().all(|n| !n.to_lowercase().contains("wpdbusenum")));
    }
}
