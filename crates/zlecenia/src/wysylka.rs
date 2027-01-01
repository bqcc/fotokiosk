//! Całe zlecenie: wszystkie zdjęcia przygotowane w osobnym folderze, potem numer,
//! a na końcu gotowy folder dla maszyny. Gdy choć jedno zdjęcie jest złe, nie powstaje nic.

use crate::{
    Dziennik, Licznik, Linia, Magazyn, Szablon, nazwa, pliki, plik_konta, plik_licznika,
};
use jiff::{Timestamp, Zoned, tz::TimeZone};
use nosniki::BladOdczytu;
use obraz::Odbitka;
use rdzen::{
    kadr::Kadrowanie,
    obrobka::Obrobka,
    produkty::Kanal,
};
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    os::windows::fs::OpenOptionsExt,
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
    },
    thread,
    time::SystemTime,
};
use windows::{Win32::Storage::FileSystem::GetDiskFreeSpaceExW, core::HSTRING};

const WOLNE_MIEJSCE: u64 = 500 << 20;
/// Biblioteki do zdjęć potrafią potrzebować więcej niż zwykłe 2 MB.
const STOS: usize = 8 << 20;

/// Jedno zdjęcie w jednym formacie.
#[derive(Clone, Debug)]
pub struct Pozycja {
    pub plik: PathBuf,
    pub rozmiar: u64,
    pub zmieniony: SystemTime,
    pub kanal: Kanal,
    pub tiraz: u32,
    pub odbitka: Odbitka,
    pub sztuki: u32,
    pub kadr: Kadrowanie,
    /// Obrót suwakiem i odbicia.
    pub obrobka: Obrobka,
}

#[derive(Debug, PartialEq)]
pub enum Blad {
    /// Tych zdjęć nie da się wydrukować. Klient może je odznaczyć i spróbować ponownie.
    Zdjecia(Vec<PathBuf>),
    /// Nośnik odłączony albo podmieniony.
    Nosnik,
    Przerwane,
    /// Wina kiosku, klient nic tu nie poradzi. Treść jest dla obsługi.
    Obsluga(String),
}

/// Jedyny program, który zapisuje zlecenia w tym folderze.
pub struct Wysylka {
    magazyn: Magazyn,
    licznik: Licznik,
    szablon: Szablon,
    dziennik: Dziennik,
    _blokada: File,
}

impl Wysylka {
    /// `Ok(None)`: kiosk nie ma jeszcze konta ani numeracji, więc działa jako wersja próbna.
    pub fn otworz(dane: &Path) -> Result<Option<Self>, String> {
        let (konto, licznik) = (plik_konta(dane), plik_licznika(dane));
        if !konto.exists() && !licznik.exists() {
            return Ok(None);
        }
        let szablon = Szablon::wczytaj(&konto)?;
        let licznik = Licznik::nowy(licznik);
        licznik.sprawdz()?;
        let blokada = File::options().create(true).truncate(false).write(true).share_mode(0).open(dane.join("kiosk.blokada"));
        let blokada = blokada.map_err(|_| "Kiosk jest już uruchomiony i zapisuje zlecenia w tym samym folderze.")?;
        let dziennik = Dziennik::nowy(dane, false);
        let magazyn = Magazyn::otworz(dane, dziennik.clone())
            .map_err(|e| format!("Nie można utworzyć folderów na zlecenia w {}: {e}", dane.display()))?;
        magazyn.posprzataj_niedokonczone();
        Ok(Some(Self { magazyn, licznik, szablon, dziennik, _blokada: blokada }))
    }

    /// Zapisuje zlecenie i zwraca jego numer. `postep` dostaje liczbę gotowych pozycji,
    /// także z innych wątków.
    pub fn wyslij(&self, pozycje: &[Pozycja], przerwij: &AtomicBool, postep: impl Fn(usize) + Sync) -> Result<u16, Blad> {
        let wynik = catch_unwind(AssertUnwindSafe(|| self.przygotuj(pozycje, przerwij, postep)))
            .unwrap_or_else(|_| Err(Blad::Obsluga("błąd w programie".into())));
        match &wynik {
            Ok(numer) => {
                let sztuk: u32 = pozycje.iter().map(|p| p.sztuki).sum();
                self.dziennik.zapisz(format!("Zapisano zlecenie {}: pozycji {}, sztuk {sztuk}", nazwa(*numer), pozycje.len()));
            }
            Err(Blad::Zdjecia(zle)) => self.dziennik.zapisz(format!("Zlecenie wstrzymane, złych zdjęć: {}", zle.len())),
            Err(Blad::Nosnik) => self.dziennik.zapisz("Zlecenie wstrzymane, nie można odczytać nośnika"),
            Err(Blad::Przerwane) => {}
            Err(Blad::Obsluga(e)) => self.dziennik.zapisz(format!("Nie udało się zapisać zlecenia: {e}")),
        }
        wynik
    }

    fn przygotuj(&self, pozycje: &[Pozycja], przerwij: &AtomicBool, postep: impl Fn(usize) + Sync) -> Result<u16, Blad> {
        if pozycje.is_empty() {
            return Err(Blad::Obsluga("zlecenie nie ma zdjęć".into()));
        }
        if pozycje.iter().any(|p| !(1..=999).contains(&p.sztuki) || !(1..=999).contains(&p.kanal)) {
            return Err(Blad::Obsluga("liczba sztuk albo kanał poza zakresem 1-999".into()));
        }
        let robocze = &self.magazyn.robocze;
        let mut wolne = 0;
        // SAFETY: Windows tylko zapisuje liczbę do `wolne`.
        unsafe { GetDiskFreeSpaceExW(&HSTRING::from(robocze.as_path()), Some(&mut wolne), None, None) }
            .map_err(|e| Blad::Obsluga(format!("nie można sprawdzić wolnego miejsca: {e}")))?;
        if wolne < WOLNE_MIEJSCE {
            return Err(Blad::Obsluga("za mało wolnego miejsca na dysku".into()));
        }

        let folder = robocze.join(Zoned::now().strftime("%Y%m%d%H%M%S%3f").to_string());
        let zapis = |e: std::io::Error| Blad::Obsluga(format!("błąd zapisu na dysku: {e}"));
        fs::create_dir(&folder).map_err(zapis)?;
        let _sprzatanie = Roboczy(&self.magazyn, &folder);
        let linie = zdjecia(pozycje, &folder, przerwij, postep)?;
        // Od tego miejsca zlecenia nie da się już cofnąć.
        if przerwij.load(Relaxed) {
            return Err(Blad::Przerwane);
        }
        let numer = self.licznik.nastepny(|n| self.magazyn.zajety(&nazwa(n))).map_err(Blad::Obsluga)?;
        let xml = self.szablon.zbuduj(&nazwa(numer), &Zoned::now(), &format!("Kiosk {numer:03}"), &linie);
        self.magazyn.wystaw(&nazwa(numer), &folder, &xml.map_err(Blad::Obsluga)?).map_err(zapis)?;
        Ok(numer)
    }
}

struct Roboczy<'a>(&'a Magazyn, &'a Path);

impl Drop for Roboczy<'_> {
    fn drop(&mut self) {
        self.0.usun(self.1);
    }
}

fn zdjecia(pozycje: &[Pozycja], folder: &Path, przerwij: &AtomicBool, postep: impl Fn(usize) + Sync) -> Result<Vec<Linia>, Blad> {
    // To samo zdjęcie w kilku formatach i strony jednego PDF czytamy z nośnika tylko raz.
    let mut grupy: Vec<Vec<usize>> = Vec::new();
    let mut ktora = HashMap::new();
    for (i, p) in pozycje.iter().enumerate() {
        let nr = *ktora.entry(nosniki::plik_i_strona(&p.plik).0).or_insert(grupy.len());
        if nr == grupy.len() {
            grupy.push(Vec::new());
        }
        grupy[nr].push(i);
    }

    let numery = losowe(pozycje.len())?;
    let linie: Vec<OnceLock<Linia>> = pozycje.iter().map(|_| OnceLock::new()).collect();
    let (nastepna, gotowe) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let zle = Mutex::new(Vec::new());
    // Błąd, po którym dalsza praca nie ma sensu.
    let koniec: OnceLock<Blad> = OnceLock::new();
    // Karty i pendrive'y czytają kilka plików naraz wolniej niż jeden po drugim.
    let nosnik = Mutex::new(());
    let pracuj = || {
        while !przerwij.load(Relaxed) && koniec.get().is_none() {
            let nr = nastepna.fetch_add(1, Relaxed);
            let Some(grupa) = grupy.get(nr) else { return };
            let pierwsza = &pozycje[grupa[0]];
            let dane = {
                let _kolejka = nosnik.lock().unwrap_or_else(|e| e.into_inner());
                nosniki::wczytaj_do_druku(&pierwsza.plik, pierwsza.rozmiar)
            };
            let dane = match dane {
                Ok(dane) => Arc::new(dane),
                Err(BladOdczytu::Nosnik) => return drop(koniec.set(Blad::Nosnik)),
                Err(BladOdczytu::Plik) => {
                    zle.lock().unwrap().extend(grupa);
                    postep(gotowe.fetch_add(grupa.len(), Relaxed) + grupa.len());
                    continue;
                }
            };
            for &i in grupa {
                if przerwij.load(Relaxed) {
                    return;
                }
                match jedno(&pozycje[i], &numery[i], &dane, folder) {
                    Ok(linia) => _ = linie[i].set(linia),
                    Err(Blad::Zdjecia(_)) => zle.lock().unwrap().push(i),
                    Err(e) => return drop(koniec.set(e)),
                }
                postep(gotowe.fetch_add(1, Relaxed) + 1);
            }
        }
    };
    let watki = thread::available_parallelism().map_or(1, |n| (n.get() - 1).clamp(1, 4));
    let nie_ruszyl = thread::scope(|s| {
        let start = |_| thread::Builder::new().stack_size(STOS).spawn_scoped(s, pracuj).err();
        (0..watki).filter_map(start).next()
    });
    if let Some(e) = nie_ruszyl {
        return Err(Blad::Obsluga(format!("nie można uruchomić wątku: {e}")));
    }

    if przerwij.load(Relaxed) {
        return Err(Blad::Przerwane);
    }
    if let Some(e) = koniec.into_inner() {
        return Err(e);
    }
    let mut zle = zle.into_inner().unwrap();
    if !zle.is_empty() {
        zle.sort_unstable();
        // Zdjęcie złe w kilku formatach wymieniamy raz.
        let mut wymienione = HashSet::new();
        let pliki = zle.into_iter().map(|i| &pozycje[i].plik).filter(|&p| wymienione.insert(p));
        return Err(Blad::Zdjecia(pliki.cloned().collect()));
    }
    let linie = linie.into_iter().map(OnceLock::into_inner).collect::<Option<_>>();
    linie.ok_or_else(|| Blad::Obsluga("nie wszystkie zdjęcia zostały przygotowane".into()))
}

fn jedno(p: &Pozycja, numer: &str, dane: &Arc<Vec<u8>>, folder: &Path) -> Result<Linia, Blad> {
    let zle = || Blad::Zdjecia(Vec::new());
    // Biblioteka, która wywróci się na dziwnym pliku, nie może wywrócić kiosku.
    let (_, strona) = nosniki::plik_i_strona(&p.plik);
    let wydruk = catch_unwind(AssertUnwindSafe(|| obraz::do_druku(dane, strona, p.kadr, p.obrobka, p.odbitka)));
    let wydruk = wydruk.map_err(|_| zle())?.map_err(|_| zle())?;
    let obraz = format!("{}_{numer}_CH{:03}.jpg", p.sztuki, p.kanal);
    pliki::zapisz_na_dysk(&folder.join(&obraz), &wydruk.jpg)
        .map_err(|e| Blad::Obsluga(format!("błąd zapisu na dysku: {e}")))?;
    let zmieniony = || Timestamp::try_from(p.zmieniony).unwrap_or(Timestamp::UNIX_EPOCH).to_zoned(TimeZone::system());
    Ok(Linia {
        kanal: p.kanal,
        tiraz: p.tiraz,
        sztuki: p.sztuki,
        folder: p.plik.parent().unwrap_or(Path::new("")).to_string_lossy().into_owned(),
        nazwa: nosniki::nazwa(&p.plik),
        obraz,
        data: wydruk.zrobione.unwrap_or_else(|| zmieniony().datetime()),
        data_z_aparatu: wydruk.zrobione.is_some(),
        kilobajty: wydruk.jpg.len() as u64 / 1024,
    })
}

/// Losowe, różne, dziewięciocyfrowe numery do nazw plików, tak jak w SPC.
fn losowe(ile: usize) -> Result<Vec<String>, Blad> {
    let (mut wynik, mut uzyte) = (Vec::with_capacity(ile), HashSet::new());
    while wynik.len() < ile {
        let liczba = getrandom::u32().map_err(|e| Blad::Obsluga(format!("Windows nie podał losowej liczby: {e}")))?;
        let numer = format!("{:09}", liczba % 1_000_000_000);
        if uzyte.insert(numer.clone()) {
            wynik.push(numer);
        }
    }
    Ok(wynik)
}

#[cfg(test)]
mod testy {
    use super::*;
    use crate::konto::pole;
    use rdzen::kadr::Kadr;

    const O10X15: Odbitka = Odbitka { dluzszy: 1915, krotszy: 1260, jakosc: 90 };

    /// Folder danych z kontem i licznikiem ustawionym na 655 oraz folder „nośnika”.
    fn kiosk(nazwa: &str) -> (PathBuf, PathBuf) {
        let dane = crate::folder_testowy(nazwa);
        Szablon::ze_zlecenia_spc(include_str!("../testy/order-653.xml")).unwrap().zapisz(&plik_konta(&dane)).unwrap();
        Licznik::nowy(plik_licznika(&dane)).ustaw(655).unwrap();
        let nosnik = dane.join("nośnik");
        fs::create_dir(&nosnik).unwrap();
        (dane, nosnik)
    }

    fn png(plik: &Path, bok: u32) -> Pozycja {
        image::RgbImage::from_pixel(bok, bok, image::Rgb([90, 120, 30])).save(plik).unwrap();
        pozycja(plik, 203, 1)
    }

    fn pozycja(plik: &Path, kanal: Kanal, sztuki: u32) -> Pozycja {
        let m = fs::metadata(plik).unwrap();
        Pozycja {
            plik: plik.into(),
            rozmiar: m.len(),
            zmieniony: m.modified().unwrap(),
            kanal,
            tiraz: 55445,
            odbitka: O10X15,
            sztuki,
            kadr: Kadrowanie::Cale,
            obrobka: Obrobka::default(),
        }
    }

    fn pusto(dane: &Path) -> bool {
        ["Gotowe", "Robocze"].iter().all(|f| fs::read_dir(dane.join(f)).unwrap().next().is_none())
    }

    #[test]
    fn zlecenie_z_dwoch_zdjec_w_dwoch_formatach() {
        let (dane, nosnik) = kiosk("wysylka");
        let w = Wysylka::otworz(&dane).unwrap().unwrap();
        let a = png(&nosnik.join("Ślub & 1.png"), 600);
        let b = png(&nosnik.join("b.png"), 40);
        let kiedy: Timestamp = "2025-07-01T10:11:12.345Z".parse().unwrap();
        fs::File::options().write(true).open(&b.plik).unwrap().set_modified(kiedy.into()).unwrap();
        let pozycje =
            [pozycja(&a.plik, 203, 3), pozycja(&a.plik, 80, 1), Pozycja { zmieniony: kiedy.into(), sztuki: 120, ..b }];

        let kroki = Mutex::new(Vec::new());
        let numer = w.wyslij(&pozycje, &AtomicBool::new(false), |n| kroki.lock().unwrap().push(n)).unwrap();
        assert_eq!(numer, 656);
        let mut kroki = kroki.into_inner().unwrap();
        kroki.sort();
        assert_eq!(kroki, [1, 2, 3]);

        let m = Magazyn::otworz(&dane, Dziennik::default()).unwrap();
        let [z] = &m.lista()[..] else { panic!("ma być jedno zlecenie") };
        assert_eq!((z.nazwa.as_str(), z.pliki.len()), ("o0100656", 4));
        let xml = String::from_utf8(m.czytaj_plik("o0100656", r"DATA\order.xml").unwrap()).unwrap();
        assert_eq!(pole(&xml, "CmdNomConso"), Some("Kiosk 656"));
        assert_eq!(pole(&xml, "CmdLocalePath"), Some("o0100656"));
        let linie: Vec<&str> = xml.split("<LigneDeCommande>").skip(1).collect();
        let ma = |i: usize, p, w: &str| assert_eq!(pole(linie[i], p), Some(w));
        ma(0, "Channel", "203");
        ma(1, "Channel", "80");
        ma(0, "NomFichier", "Ślub &amp; 1");
        ma(0, "FolderFichier", &format!(r"\root:\{}", nosnik.display()));
        ma(2, "Quantite", "120");
        ma(2, "ImgDateType", "MODIFIED");
        let lokalnie = kiedy.to_zoned(TimeZone::system()).strftime("%Y-%m-%dT%H:%M:%S.345Z").to_string();
        ma(2, "ImgDate", &lokalnie);
        for (linia, (plik, rozmiar)) in linie.iter().zip(&z.pliki) {
            assert_eq!(format!(r"IMAGE\{}", pole(linia, "Image").unwrap()), *plik);
            assert_eq!(pole(linia, "TailleImage").unwrap(), (rozmiar / 1024).to_string());
        }
        assert!(z.pliki[0].0.starts_with(r"IMAGE\3_") && z.pliki[1].0.ends_with("_CH080.jpg"));
        assert!(fs::read_dir(dane.join("Robocze")).unwrap().next().is_none());
        // W dzienniku nie ma nazw zdjęć klienta.
        let dziennik = fs::read_dir(dane.join("Dziennik")).unwrap().next().unwrap().unwrap().path();
        let dziennik = fs::read_to_string(dziennik).unwrap();
        assert!(dziennik.contains("o0100656: pozycji 3, sztuk 124") && !dziennik.contains("lub"));
    }

    /// Duplikat zdjęcia: ten sam plik i papier, inny kadr.
    #[test]
    fn to_samo_zdjecie_z_dwoma_kadrami_to_dwie_odbitki() {
        let (dane, nosnik) = kiosk("wysylka-duplikat");
        let w = Wysylka::otworz(&dane).unwrap().unwrap();
        let plik = nosnik.join("a.png");
        // Lewa połowa jest ciemna, prawa jasna, więc oba kadry dają różne obrazy.
        image::RgbImage::from_fn(600, 400, |x, _| image::Rgb([if x < 300 { 10 } else { 240 }; 3])).save(&plik).unwrap();
        let kadr = |x| Kadrowanie::Wytnij(Kadr { x, y: 0.0, szer: 0.5, wys: 0.5 });
        let mut pozycje = [0.0, 0.5, 0.0, 0.0].map(|x| Pozycja { kadr: kadr(x), ..pozycja(&plik, 203, 1) });
        // Ten sam kadr, ale na odbitym zdjęciu: to już inny obraz.
        pozycje[3].obrobka.poziomo = true;
        w.wyslij(&pozycje, &AtomicBool::new(false), |_| {}).unwrap();

        let m = Magazyn::otworz(&dane, Dziennik::default()).unwrap();
        let z = &m.lista()[0];
        assert_eq!(z.pliki.len(), 5);
        let jpg = |i: usize| m.czytaj_plik(&z.nazwa, &z.pliki[i].0).unwrap();
        assert!(jpg(0) != jpg(1) && jpg(0) == jpg(2) && jpg(0) != jpg(3));
    }

    #[test]
    fn strony_pdf_to_osobne_odbitki() {
        let (dane, nosnik) = kiosk("wysylka-pdf");
        let w = Wysylka::otworz(&dane).unwrap().unwrap();
        let plik = nosnik.join("plan.pdf");
        fs::write(&plik, include_bytes!("../../obraz/testy/dwie-strony.pdf")).unwrap();
        let strona = |nr| Pozycja { plik: nosniki::strona_pdf(&plik, nr), ..pozycja(&plik, 203, 1) };
        // Trzeciej strony nie ma, a pozostałe są dobre.
        let wynik = w.wyslij(&[strona(0), strona(1), strona(2)], &AtomicBool::new(false), |_| {});
        assert_eq!(wynik, Err(Blad::Zdjecia(vec![nosniki::strona_pdf(&plik, 2)])));
        w.wyslij(&[strona(0), strona(1)], &AtomicBool::new(false), |_| {}).unwrap();

        let m = Magazyn::otworz(&dane, Dziennik::default()).unwrap();
        let z = &m.lista()[0];
        let jpg = |i: usize| m.czytaj_plik(&z.nazwa, &z.pliki[i].0).unwrap();
        assert!(jpg(0) != jpg(1));
        let xml = String::from_utf8(m.czytaj_plik(&z.nazwa, r"DATA\order.xml").unwrap()).unwrap();
        let nazwy: Vec<_> = xml.split("<LigneDeCommande>").skip(1).map(|l| pole(l, "NomFichier").unwrap()).collect();
        assert_eq!(nazwy, ["plan", "Strona 2, plan"]);
    }

    #[test]
    fn zle_zdjecie_odlaczony_nosnik_i_przerwanie_nie_zuzywaja_numeru() {
        let (dane, nosnik) = kiosk("wysylka-bledy");
        let w = Wysylka::otworz(&dane).unwrap().unwrap();
        let dobre = png(&nosnik.join("dobre.png"), 40);
        let nie = AtomicBool::new(false);
        let wyslij = |p: &[Pozycja]| w.wyslij(p, &nie, |_| ());

        fs::write(nosnik.join("złe.jpg"), "to nie zdjęcie").unwrap();
        let zle = pozycja(&nosnik.join("złe.jpg"), 203, 1);
        let zle_dwa = [zle.clone(), dobre.clone(), Pozycja { kanal: 204, ..zle.clone() }];
        assert_eq!(wyslij(&zle_dwa), Err(Blad::Zdjecia(vec![zle.plik.clone()])));
        // Plik zniknął, ale nośnik nadal działa.
        fs::remove_file(&zle.plik).unwrap();
        assert_eq!(wyslij(&[dobre.clone(), zle.clone()]), Err(Blad::Zdjecia(vec![zle.plik])));
        // Inny nośnik z plikiem o tej samej nazwie.
        assert_eq!(wyslij(&[Pozycja { rozmiar: 1, ..dobre.clone() }]), Err(Blad::Nosnik));
        let bez_nosnika = Pozycja { plik: nosnik.join("nie ma").join("a.png"), ..dobre.clone() };
        assert_eq!(wyslij(&[dobre.clone(), bez_nosnika]), Err(Blad::Nosnik));
        assert_eq!(w.wyslij(&[dobre.clone()], &AtomicBool::new(true), |_| ()), Err(Blad::Przerwane));
        assert!(matches!(wyslij(&[]), Err(Blad::Obsluga(_))));
        assert!(matches!(wyslij(&[Pozycja { sztuki: 1000, ..dobre.clone() }]), Err(Blad::Obsluga(_))));
        assert!(pusto(&dane));
        assert_eq!(wyslij(&[dobre]), Ok(656));
    }

    #[test]
    fn po_wyjeciu_nosnika_wysyla_z_kopii() {
        let (dane, nosnik) = kiosk("wysylka-kopie");
        let w = Wysylka::otworz(&dane).unwrap().unwrap();
        let pozycje = ["a.png", "b.png"].map(|n| png(&nosnik.join(n), 300));
        let kopia = |p: &Pozycja, nazwa: &str| {
            let kopia = dane.join(nazwa);
            fs::copy(&p.plik, &kopia).unwrap();
            nosniki::zapamietaj_kopie(&p.plik, kopia, p.rozmiar);
        };
        kopia(&pozycje[0], "pierwsza");
        fs::rename(&nosnik, dane.join("wyjęty")).unwrap();
        assert_eq!(w.wyslij(&pozycje, &AtomicBool::new(false), |_| {}), Err(Blad::Nosnik));
        assert_eq!(w.wyslij(&pozycje[..1], &AtomicBool::new(false), |_| {}), Ok(656));
        fs::rename(dane.join("wyjęty"), &nosnik).unwrap();
        kopia(&pozycje[1], "druga");
        fs::remove_dir_all(&nosnik).unwrap();
        assert_eq!(w.wyslij(&pozycje, &AtomicBool::new(false), |_| {}), Ok(657));
    }

    #[test]
    fn klient_przerywa_w_trakcie() {
        let (dane, nosnik) = kiosk("wysylka-przerwana");
        let w = Wysylka::otworz(&dane).unwrap().unwrap();
        let pozycje: Vec<_> = (0..40).map(|i| png(&nosnik.join(format!("{i}.png")), 300)).collect();
        let przerwij = AtomicBool::new(false);
        let ile = AtomicUsize::new(0);
        let wynik = w.wyslij(&pozycje, &przerwij, |n| {
            ile.fetch_max(n, Relaxed);
            przerwij.store(n >= 5, Relaxed);
        });
        assert_eq!(wynik, Err(Blad::Przerwane));
        assert!(ile.into_inner() < 40);
        assert!(pusto(&dane));
    }

    #[test]
    fn uruchomienie_bez_konta_z_polowa_plikow_i_drugi_raz() {
        let pusty = crate::folder_testowy("wysylka-pusty");
        assert!(Wysylka::otworz(&pusty).unwrap().is_none());
        // Wersja próbna niczego nie tworzy na dysku.
        assert!(fs::read_dir(&pusty).unwrap().next().is_none());

        let (dane, _) = kiosk("wysylka-drugi");
        let w = Wysylka::otworz(&dane).unwrap().unwrap();
        assert!(Wysylka::otworz(&dane).err().unwrap().contains("już uruchomiony"));
        drop(w);
        // Pozostałość po awarii znika przy starcie.
        fs::create_dir_all(dane.join(r"Gotowe\o0100001\IMAGE")).unwrap();
        drop(Wysylka::otworz(&dane).unwrap().unwrap());
        assert!(pusto(&dane));
        fs::remove_file(plik_licznika(&dane)).unwrap();
        assert!(Wysylka::otworz(&dane).err().unwrap().contains("licznika"));
    }
}
