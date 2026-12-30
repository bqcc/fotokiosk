//! Podglądy w pamięci i wątki, które je przygotowują. Wątek ekranu nigdy nie czyta
//! nośnika: mówi tylko, co jest widoczne, a gotowe obrazy przychodzą kanałem.

use async_channel::{Receiver, Sender};
use gpui::{App, RenderImage, Window};
use nosniki::Plik;
use obraz::{Blad, Podglad};
use rdzen::{
    kadr::Obrot,
    wybor::{Wybor, ZdjecieId},
};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::PathBuf,
    sync::{
        Arc, Condvar, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

/// Rozpakowane podglądy w pamięci. Powyżej limitu znikają najdawniej oglądane.
const LIMIT_PAMIECI: usize = 250 << 20;
/// Mniejsze pliki czytamy od razu w całości, miniatura nic by nie przyspieszyła.
const MALY_PLIK: u64 = 1_500_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Poziom {
    Miniatura,
    Dokladny,
}

struct Zadanie {
    sesja: u32,
    id: ZdjecieId,
    sciezka: PathBuf,
    poziom: Poziom,
    bok: u32,
    obrot: Obrot,
}

pub struct Wynik {
    sesja: u32,
    id: ZdjecieId,
    bok: u32,
    obraz: Result<Option<Wpis>, Blad>,
}

pub struct Wpis {
    pub obraz: Arc<RenderImage>,
    /// Wymiary zdjęcia obróconego zgodnie z zapisem aparatu, ale przed obrotem klienta.
    oryginal: (u32, u32),
    /// Obrót klienta, który piksele już mają.
    obrot: Obrot,
    /// Dla jakiej wielkości pola powstał. Zero: miniatura z aparatu.
    bok: u32,
    bajty: usize,
    uzyty: u64,
}

impl Wpis {
    /// Szerokość / wysokość przed obrotem klienta.
    pub fn proporcja(&self) -> f32 {
        self.oryginal.0 as f32 / self.oryginal.1 as f32
    }

    /// Szerokość / wysokość gotowego obrazu.
    pub fn proporcja_obrazu(&self) -> f32 {
        self.obrot.proporcja(self.proporcja())
    }

    /// Ekran nie umie obrócić obrazu przy rysowaniu, więc obracamy piksele. Zwraca stary obraz,
    /// który trzeba zabrać z karty graficznej.
    fn obroc(&mut self, obrot: Obrot) -> Option<Arc<RenderImage>> {
        let (rozmiar, piksele) = (self.obraz.size(0), self.obraz.as_bytes(0)?.to_vec());
        let (szer, wys) = (rozmiar.width.0 as u32, rozmiar.height.0 as u32);
        let (szer, wys, piksele) = obraz::obroc(szer, wys, piksele, obrot.brakuje_do(self.obrot));
        self.obrot = obrot;
        Some(std::mem::replace(&mut self.obraz, na_ekran(szer, wys, piksele)))
    }
}

#[derive(Default)]
struct Kolejka {
    zadania: VecDeque<Zadanie>,
    w_toku: HashSet<(u32, ZdjecieId, Poziom)>,
    /// Co jest teraz na ekranie lub tuż obok. Reszty nie ma sensu czytać do końca.
    potrzebne: HashSet<(u32, ZdjecieId)>,
}

#[derive(Default)]
struct Wspolne {
    kolejka: Mutex<Kolejka>,
    nowe: Condvar,
    /// Całe pliki czytamy z nośnika po kolei. Równolegle żaden nie byłby szybciej.
    odczyt: Mutex<()>,
}

fn zablokuj<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Co klient teraz ogląda: numery zdjęć i dłuższy bok każdego z nich w pikselach ekranu.
pub struct Widok<'a> {
    pub widoczne: &'a [(ZdjecieId, u32)],
    /// Tuż poza ekranem, w obie strony.
    pub zapas: &'a [(ZdjecieId, u32)],
    /// Lista jedzie szybko, wystarczą miniatury.
    pub szybko: bool,
}

pub struct Podglady {
    wspolne: Arc<Wspolne>,
    sesja: u32,
    zegar: u64,
    gotowe: HashMap<ZdjecieId, Wpis>,
    bajty: usize,
    bez_miniatury: HashSet<ZdjecieId>,
    uszkodzone: HashSet<ZdjecieId>,
    nieczytelne: HashSet<ZdjecieId>,
}

impl Podglady {
    pub fn nowe() -> (Self, Receiver<Wynik>) {
        let wspolne = Arc::<Wspolne>::default();
        let (nadaj, odbierz) = async_channel::unbounded();
        let rdzenie = thread::available_parallelism().map_or(4, |n| n.get());
        for _ in 0..(rdzenie - 1).clamp(2, 6) {
            let (wspolne, nadaj) = (wspolne.clone(), nadaj.clone());
            thread::spawn(move || pracuj(&wspolne, &nadaj));
        }
        let puste = Self {
            wspolne,
            sesja: 0,
            zegar: 0,
            gotowe: HashMap::new(),
            bajty: 0,
            bez_miniatury: HashSet::new(),
            uszkodzone: HashSet::new(),
            nieczytelne: HashSet::new(),
        };
        (puste, odbierz)
    }

    /// Nowy nośnik: stare podglądy i zadania przestają obowiązywać.
    pub fn zacznij_od_nowa(&mut self, window: &mut Window, cx: &mut App) {
        self.sesja += 1;
        *zablokuj(&self.wspolne.kolejka) = Kolejka::default();
        for (_, wpis) in self.gotowe.drain() {
            cx.drop_image(wpis.obraz, Some(window));
        }
        self.bajty = 0;
        self.bez_miniatury.clear();
        self.uszkodzone.clear();
        self.nieczytelne.clear();
    }

    /// Nośnik wrócił: zdjęcia, których nie dało się odczytać, próbujemy jeszcze raz.
    pub fn ponow_nieczytelne(&mut self) {
        self.nieczytelne.clear();
    }

    pub fn daj(&self, id: ZdjecieId) -> Option<&Wpis> {
        self.gotowe.get(&id)
    }

    pub fn uszkodzone(&self, id: ZdjecieId) -> bool {
        self.uszkodzone.contains(&id)
    }

    pub fn dokladny_gotowy(&self, id: ZdjecieId) -> bool {
        self.uszkodzone.contains(&id) || self.gotowe.get(&id).is_some_and(|w| w.bok > 0)
    }

    pub fn bajty(&self) -> usize {
        self.bajty
    }

    /// Oddaje proporcję zdjęcia sprzed obrotu klienta, jeśli podgląd ją pokazał.
    pub fn przyjmij(&mut self, wynik: Wynik, window: &mut Window, cx: &mut App) -> Option<(ZdjecieId, f32)> {
        if wynik.sesja != self.sesja {
            return None;
        }
        let proporcja = match &wynik.obraz {
            Ok(Some(wpis)) => Some((wynik.id, wpis.proporcja())),
            _ => None,
        };
        match wynik.obraz {
            Ok(Some(wpis)) => {
                // Miniatura mogła dojść po dokładnym podglądzie.
                if self.gotowe.get(&wynik.id).is_some_and(|stary| stary.bok > wynik.bok) {
                    return proporcja;
                }
                self.bajty += wpis.bajty;
                if let Some(stary) = self.gotowe.insert(wynik.id, Wpis { uzyty: self.zegar, ..wpis }) {
                    self.bajty -= stary.bajty;
                    cx.drop_image(stary.obraz, Some(window));
                }
            }
            Ok(None) => _ = self.bez_miniatury.insert(wynik.id),
            Err(_) if wynik.bok == 0 => _ = self.bez_miniatury.insert(wynik.id),
            Err(Blad::Obraz(_)) => _ = self.uszkodzone.insert(wynik.id),
            Err(Blad::Odczyt(_)) => _ = self.nieczytelne.insert(wynik.id),
        }
        proporcja
    }

    /// Czyta w tle proporcje zdjęć, żeby układ był gotowy, zanim klient do nich dojedzie.
    /// Miniatury zdjęć widocznych na ekranie mają pierwszeństwo. Kończy się, gdy `oddaj`
    /// zwróci `false`, po `przerwij` albo gdy nośnik zniknie.
    pub fn mierz(
        &self,
        zdjecia: Vec<(ZdjecieId, PathBuf)>,
        przerwij: Arc<AtomicBool>,
        mut oddaj: impl FnMut(Vec<(ZdjecieId, f32)>) -> bool + Send + 'static,
    ) {
        const NARAZ: usize = 8;
        const CO_ILE: Duration = Duration::from_millis(150);
        let wspolne = self.wspolne.clone();
        thread::spawn(move || {
            let (mut gotowe, mut ostatnio, mut zniknal) = (Vec::new(), Instant::now(), false);
            for paczka in zdjecia.chunks(NARAZ) {
                while zablokuj(&wspolne.kolejka).zadania.iter().any(|z| z.poziom == Poziom::Miniatura) {
                    thread::sleep(Duration::from_millis(5));
                }
                if przerwij.load(Ordering::Relaxed) {
                    return;
                }
                {
                    let _kolej = zablokuj(&wspolne.odczyt);
                    for (id, sciezka) in paczka {
                        match obraz::proporcja(sciezka) {
                            Ok(Some(p)) => gotowe.push((*id, p)),
                            Err(Blad::Odczyt(_)) => zniknal = true,
                            Ok(None) | Err(Blad::Obraz(_)) => {}
                        }
                    }
                }
                if zniknal {
                    break;
                }
                // Bez przerwy ten wątek zabierałby blokadę odczytu podglądom.
                thread::sleep(Duration::from_millis(1));
                if ostatnio.elapsed() >= CO_ILE {
                    ostatnio = Instant::now();
                    if !oddaj(std::mem::take(&mut gotowe)) {
                        return;
                    }
                }
            }
            oddaj(gotowe);
        });
    }

    /// Ustala, co przygotować: najpierw widoczne, potem zapas. Zastępuje całą poprzednią
    /// kolejkę, więc zdjęcia, które już zjechały z ekranu, nie zajmują wątków. Gotowe podglądy
    /// dostają przy okazji obrót, który klient przed chwilą zmienił.
    pub fn zamow(&mut self, widok: Widok, pliki: &[Plik], wybor: &Wybor, window: &mut Window, cx: &mut App) {
        let Widok { widoczne, zapas, szybko } = widok;
        self.zegar += 1;
        let mut zadania = VecDeque::new();
        for grupa in [widoczne, zapas] {
            let (mut miniatury, mut dokladne) = (Vec::new(), Vec::new());
            for &(id, potrzebny) in grupa {
                let obrot = wybor.obrot(id);
                let (bok_gotowego, jest) = match self.gotowe.get_mut(&id) {
                    Some(wpis) => {
                        wpis.uzyty = self.zegar;
                        if wpis.obrot != obrot
                            && let Some(stary) = wpis.obroc(obrot)
                        {
                            cx.drop_image(stary, Some(window));
                        }
                        (wpis.bok, true)
                    }
                    None => (0, false),
                };
                // Drobna zmiana wysokości rzędu nie jest powodem, żeby czytać plik jeszcze raz.
                let wystarczy = bok_gotowego > 0 && bok_gotowego + bok_gotowego / 12 >= potrzebny;
                if self.uszkodzone.contains(&id) || self.nieczytelne.contains(&id) || wystarczy {
                    continue;
                }
                let bok = potrzebny.next_multiple_of(64);
                let plik = &pliki[id as usize];
                let maly = plik.rozmiar < MALY_PLIK;
                let zadanie = |poziom| Zadanie {
                    sesja: self.sesja,
                    id,
                    sciezka: plik.sciezka.clone(),
                    poziom,
                    bok: if poziom == Poziom::Miniatura { 0 } else { bok },
                    obrot,
                };
                if !jest && !maly && !self.bez_miniatury.contains(&id) {
                    miniatury.push(zadanie(Poziom::Miniatura));
                }
                if !szybko || maly {
                    dokladne.push(zadanie(Poziom::Dokladny));
                }
            }
            zadania.extend(miniatury);
            zadania.extend(dokladne);
        }
        {
            let mut kolejka = zablokuj(&self.wspolne.kolejka);
            zadania.retain(|z| !kolejka.w_toku.contains(&(z.sesja, z.id, z.poziom)));
            kolejka.zadania = zadania;
            kolejka.potrzebne = widoczne.iter().chain(zapas).map(|&(id, _)| (self.sesja, id)).collect();
        }
        self.wspolne.nowe.notify_all();
        self.zwolnij_pamiec(window, cx);
    }

    fn zwolnij_pamiec(&mut self, window: &mut Window, cx: &mut App) {
        if self.bajty <= LIMIT_PAMIECI {
            return;
        }
        let mut stare: Vec<_> = self
            .gotowe
            .iter()
            .filter(|(_, w)| w.uzyty != self.zegar)
            .map(|(&id, w)| (w.uzyty, id))
            .collect();
        stare.sort_unstable();
        for (_, id) in stare {
            // Z zapasem, żeby nie sprzątać przy każdym ruchu listy.
            if self.bajty <= LIMIT_PAMIECI / 10 * 9 {
                break;
            }
            if let Some(wpis) = self.gotowe.remove(&id) {
                self.bajty -= wpis.bajty;
                cx.drop_image(wpis.obraz, Some(window));
            }
        }
    }
}

fn pracuj(wspolne: &Wspolne, nadaj: &Sender<Wynik>) {
    loop {
        let zadanie = {
            let mut kolejka = zablokuj(&wspolne.kolejka);
            loop {
                if let Some(z) = kolejka.zadania.pop_front() {
                    kolejka.w_toku.insert((z.sesja, z.id, z.poziom));
                    break z;
                }
                kolejka = wspolne.nowe.wait(kolejka).unwrap_or_else(|e| e.into_inner());
            }
        };
        let obraz = wykonaj(wspolne, &zadanie);
        let Zadanie { sesja, id, poziom, bok, .. } = zadanie;
        zablokuj(&wspolne.kolejka).w_toku.remove(&(sesja, id, poziom));
        if let Some(obraz) = obraz
            && nadaj.send_blocking(Wynik { sesja, id, bok, obraz }).is_err()
        {
            return;
        }
    }
}

/// `None`: zdjęcie zjechało z ekranu, zanim przyszła jego kolej na odczyt.
fn wykonaj(wspolne: &Wspolne, z: &Zadanie) -> Option<Result<Option<Wpis>, Blad>> {
    let podglad = match z.poziom {
        Poziom::Miniatura => obraz::szybki(&z.sciezka),
        Poziom::Dokladny => {
            let dane = {
                let _kolej = zablokuj(&wspolne.odczyt);
                if !zablokuj(&wspolne.kolejka).potrzebne.contains(&(z.sesja, z.id)) {
                    return None;
                }
                obraz::wczytaj(&z.sciezka)
            };
            dane.and_then(|dane| obraz::dokladny(dane, z.bok)).map(Some)
        }
    };
    Some(podglad.map(|p| p.map(|p| gotowy_wpis(p.obrocony(z.obrot), z))))
}

fn gotowy_wpis(p: Podglad, z: &Zadanie) -> Wpis {
    let bajty = p.bgra.len();
    let obraz = na_ekran(p.szer, p.wys, p.bgra);
    Wpis { obraz, oryginal: p.oryginal, obrot: z.obrot, bok: z.bok, bajty, uzyty: 0 }
}

fn na_ekran(szer: u32, wys: u32, bgra: Vec<u8>) -> Arc<RenderImage> {
    // GPUI trzyma piksele jako BGRA, choć typ z biblioteki image nazywa się RGBA.
    let piksele = image::RgbaImage::from_raw(szer, wys, bgra).expect("rozmiar bufora podglądu");
    Arc::new(RenderImage::new(vec![image::Frame::new(piksele)]))
}
