//! Podglądy w pamięci i wątki, które je przygotowują. Wątek ekranu nigdy nie czyta
//! nośnika: mówi tylko, co jest widoczne, a gotowe obrazy przychodzą kanałem.

use async_channel::{Receiver, Sender};
use gpui::{App, RenderImage, Window};
use nosniki::Plik;
use obraz::{Blad, Podglad};
use rdzen::{
    obrobka::Obrobka,
    produkty::Kanal,
    wybor::{ZdjecieId, oryginal},
};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, MutexGuard},
    thread,
    time::{Duration, Instant},
};

/// Rozpakowane podglądy w pamięci. Powyżej limitu znikają najdawniej oglądane.
const LIMIT_PAMIECI: usize = 250 << 20;
/// Całe pliki przeczytane ostatnio z nośnika. Zdjęcie, które klient wybiera, zwykle przed chwilą
/// było tu podglądane, więc kopia i powiększenie nie potrzebują nośnika.
const LIMIT_PLIKOW: usize = 200 << 20;
/// Mniejsze pliki czytamy od razu w całości, miniatura nic by nie przyspieszyła.
const MALY_PLIK: u64 = 1_500_000;
/// Z jednego PDF pokazujemy najwyżej tyle stron. Książka zasypałaby listę zdjęć.
pub const NAJWIECEJ_STRON: usize = 100;
/// Biblioteki do zdjęć potrafią potrzebować więcej niż zwykłe 2 MB.
const STOS: usize = 8 << 20;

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
    /// Dłuższy bok w pikselach ekranu, jakiego potrzebuje lista.
    bok: u32,
}

pub struct Wynik {
    sesja: u32,
    id: ZdjecieId,
    poziom: Poziom,
    obraz: Result<Option<Wpis>, Blad>,
}

pub struct Wpis {
    pub obraz: Arc<RenderImage>,
    /// Wymiary zdjęcia po obrocie.
    pub oryginal: (u32, u32),
    /// Dla jakiej wielkości pola powstał. Zero: miniatura z aparatu, za mała na to pole.
    bok: u32,
    bajty: usize,
    uzyty: u64,
}

impl Wpis {
    pub fn proporcja(&self) -> f32 {
        self.oryginal.0 as f32 / self.oryginal.1 as f32
    }
}

#[derive(Default)]
struct Kolejka {
    zadania: VecDeque<Zadanie>,
    w_toku: HashSet<(u32, ZdjecieId, Poziom)>,
    /// Co jest teraz na ekranie lub tuż obok. Reszty nie ma sensu czytać do końca.
    potrzebne: HashSet<(u32, ZdjecieId)>,
    /// Zdjęcia z okolicy, których kształtu program nie zna. Zależy od nich układ listy.
    ksztalty: VecDeque<ZdjecieId>,
    /// Te już próbowaliśmy zmierzyć.
    zmierzone: HashSet<ZdjecieId>,
    /// Numer trwającego mierzenia, zero: żadne.
    mierzenie: u32,
    /// Ostatnio czytany PDF. Następne strony nie czekają już na nośnik.
    pdf: Option<(PathBuf, Arc<Vec<u8>>)>,
    pliki: Pliki,
}

/// Ostatnio przeczytane pliki, najnowsze na końcu.
#[derive(Default)]
struct Pliki {
    pliki: VecDeque<(PathBuf, Arc<Vec<u8>>)>,
    bajty: usize,
}

impl Pliki {
    fn daj(&self, plik: &Path) -> Option<Arc<Vec<u8>>> {
        self.pliki.iter().find(|(p, _)| p == plik).map(|(_, dane)| dane.clone())
    }

    fn dodaj(&mut self, plik: &Path, dane: Arc<Vec<u8>>) {
        if dane.len() > LIMIT_PLIKOW || self.daj(plik).is_some() {
            return;
        }
        self.bajty += dane.len();
        self.pliki.push_back((plik.into(), dane));
        while self.bajty > LIMIT_PLIKOW {
            self.bajty -= self.pliki.pop_front().map_or(0, |(_, dane)| dane.len());
        }
    }
}

impl Kolejka {
    /// Całe zdjęcia czekają na kształty okolicy: jedno z telefonu trwa tyle co piętnaście kształtów.
    fn nastepne(&mut self) -> Option<Zadanie> {
        let tylko_miniatury = self.mierzenie != 0 && !self.ksztalty.is_empty();
        let nr = self.zadania.iter().position(|z| !tylko_miniatury || z.poziom == Poziom::Miniatura)?;
        self.zadania.remove(nr)
    }

    fn pdf(&self, plik: &Path) -> Option<Arc<Vec<u8>>> {
        self.pdf.as_ref().filter(|(p, _)| p == plik).map(|(_, dane)| dane.clone())
    }
}

/// To, co program dowiedział się w tle o zdjęciach z listy.
#[derive(Default)]
pub struct Poznane {
    pub proporcje: Vec<(ZdjecieId, f32)>,
    pub strony: Vec<Strony>,
}

/// Plik PDF, który lista zna na razie z pierwszej strony.
pub struct Strony {
    pub plik: ZdjecieId,
    /// Proporcje stron od drugiej, najwyżej do [`NAJWIECEJ_STRON`].
    pub dalsze: Vec<f32>,
    /// Plik ma więcej stron, niż pokazujemy.
    pub uciety: bool,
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

/// Dla kopiowania zdjęć: co już jest w pamięci i kiedy nośnik nie jest potrzebny ekranowi.
#[derive(Clone)]
pub struct Przepustka(Arc<Wspolne>);

impl Przepustka {
    #[cfg(test)]
    pub fn dodaj(&self, plik: &Path, dane: Vec<u8>) {
        zablokuj(&self.0.kolejka).pliki.dodaj(plik, Arc::new(dane));
    }

    /// Przeczytany niedawno plik, o który pyta `potrzebny`. Ten dostaje też jego rozmiar.
    pub fn z_pamieci(&self, potrzebny: impl Fn(&Path, u64) -> bool) -> Option<(PathBuf, Arc<Vec<u8>>)> {
        // Kopia listy jest tania, a blokada nie może czekać na `potrzebny`.
        let pliki: Vec<_> = zablokuj(&self.0.kolejka).pliki.pliki.iter().cloned().collect();
        pliki.into_iter().find(|(plik, dane)| potrzebny(plik, dane.len() as u64))
    }

    /// Czeka, aż ekran przestanie czytać nośnik, i zajmuje go. `None`: nie doczekało się.
    ///
    /// Pendrive, karta i dysk czekają też, aż załaduje się cała lista. Kopiowanie w tym czasie
    /// opóźniało podglądy, a kopii prawie nie przybywało. Telefonowi to nie przeszkadza.
    pub fn wolny_nosnik(&self, najdluzej: Duration, telefon: bool) -> Option<MutexGuard<'_, ()>> {
        let koniec = Instant::now() + najdluzej;
        let mut kolejka = zablokuj(&self.0.kolejka);
        loop {
            let laduje = kolejka.mierzenie != 0 && (!telefon || !kolejka.ksztalty.is_empty());
            if !laduje && kolejka.zadania.is_empty() && kolejka.w_toku.is_empty() {
                drop(kolejka);
                return Some(zablokuj(&self.0.odczyt));
            }
            let zostalo = koniec.checked_duration_since(Instant::now())?.min(Duration::from_millis(5));
            kolejka = self.0.nowe.wait_timeout(kolejka, zostalo).unwrap_or_else(|e| e.into_inner()).0;
        }
    }
}

/// Co klient teraz ogląda: numery zdjęć i dłuższy bok każdego z nich w pikselach ekranu.
pub struct Widok<'a> {
    pub widoczne: &'a [(ZdjecieId, u32)],
    /// Tuż poza ekranem, w obie strony.
    pub zapas: &'a [(ZdjecieId, u32)],
    /// Lista jedzie szybko, wystarczą miniatury.
    pub szybko: bool,
    /// Całe zdjęcia czyta się długo, więc najpierw wszystkie miniatury.
    pub wolny: bool,
    /// Widoczne i sąsiednie zdjęcia o nieznanym kształcie, najpilniejsze pierwsze.
    pub ksztalty: Vec<ZdjecieId>,
}

/// Podgląd obrócony suwakiem albo odbity. GPUI rysuje obrazy tylko prosto, więc piksele
/// przekładamy sami.
struct Obrobiony {
    zrodlo: Arc<RenderImage>,
    obrobka: Obrobka,
    bok: u32,
    obraz: Arc<RenderImage>,
}

pub struct Podglady {
    wspolne: Arc<Wspolne>,
    sesja: u32,
    zegar: u64,
    gotowe: HashMap<ZdjecieId, Wpis>,
    /// Tylko te, które teraz widać.
    obrobione: HashMap<(ZdjecieId, Kanal), Obrobiony>,
    bajty: usize,
    bez_miniatury: HashSet<ZdjecieId>,
    uszkodzone: HashSet<ZdjecieId>,
    nieczytelne: HashSet<ZdjecieId>,
    mierzenie: u32,
}

impl Podglady {
    pub fn nowe() -> (Self, Receiver<Wynik>) {
        let wspolne = Arc::<Wspolne>::default();
        let (nadaj, odbierz) = async_channel::unbounded();
        let rdzenie = thread::available_parallelism().map_or(4, |n| n.get());
        for _ in 0..(rdzenie - 1).clamp(2, 6) {
            let (wspolne, nadaj) = (wspolne.clone(), nadaj.clone());
            let watek = thread::Builder::new().stack_size(STOS);
            watek.spawn(move || pracuj(&wspolne, &nadaj)).expect("wątek podglądów");
        }
        let puste = Self {
            wspolne,
            sesja: 0,
            zegar: 0,
            gotowe: HashMap::new(),
            obrobione: HashMap::new(),
            bajty: 0,
            bez_miniatury: HashSet::new(),
            uszkodzone: HashSet::new(),
            nieczytelne: HashSet::new(),
            mierzenie: 0,
        };
        (puste, odbierz)
    }

    pub fn przepustka(&self) -> Przepustka {
        Przepustka(self.wspolne.clone())
    }

    /// Nowy nośnik: stare podglądy i zadania przestają obowiązywać.
    pub fn zacznij_od_nowa(&mut self, window: &mut Window, cx: &mut App) {
        self.sesja += 1;
        *zablokuj(&self.wspolne.kolejka) = Kolejka::default();
        for (_, wpis) in self.gotowe.drain() {
            cx.drop_image(wpis.obraz, Some(window));
        }
        for (_, stary) in self.obrobione.drain() {
            cx.drop_image(stary.obraz, Some(window));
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

    pub fn obrobiony(&self, id: ZdjecieId, kanal: Kanal) -> Option<&Arc<RenderImage>> {
        self.obrobione.get(&(id, kanal)).map(|o| &o.obraz)
    }

    /// Raz na klatkę: przygotowuje obrócone i odbite zdjęcia, które zaraz będą narysowane, i
    /// zapomina resztę. Ostatnia liczba to dłuższy bok w pikselach ekranu.
    pub fn obrob(&mut self, widoczne: &[(ZdjecieId, Kanal, Obrobka, u32)], window: &mut Window, cx: &mut App) {
        let mut stare = std::mem::take(&mut self.obrobione);
        for &(id, kanal, obrobka, bok) in widoczne {
            let klucz = (id, kanal);
            let Some(zrodlo) = self.gotowe.get(&oryginal(id)).map(|w| &w.obraz) else { continue };
            let pasuje = |o: &Obrobiony| {
                let wystarczy = obrobka.kat == 0.0 || o.bok + o.bok / 12 >= bok;
                Arc::ptr_eq(&o.zrodlo, zrodlo) && o.obrobka == obrobka && wystarczy
            };
            // To samo zdjęcie może być na liście i w otwartym oknie.
            if self.obrobione.get(&klucz).is_some_and(pasuje) {
                continue;
            }
            if let Some(gotowy) = stare.remove(&klucz) {
                if pasuje(&gotowy) {
                    self.obrobione.insert(klucz, gotowy);
                    continue;
                }
                cx.drop_image(gotowy.obraz, Some(window));
            }
            let rozmiar = zrodlo.size(0);
            let Some(piksele) = zrodlo.as_bytes(0) else { continue };
            let rozmiar = (rozmiar.width.0 as u32, rozmiar.height.0 as u32);
            let (szer, wys, bgra) = obraz::obrobiony(piksele, rozmiar, obrobka, bok);
            let nowy = Obrobiony { zrodlo: zrodlo.clone(), obrobka, bok, obraz: do_rysowania(szer, wys, bgra) };
            if let Some(mniejszy) = self.obrobione.insert(klucz, nowy) {
                cx.drop_image(mniejszy.obraz, Some(window));
            }
        }
        for (_, zbedny) in stare {
            cx.drop_image(zbedny.obraz, Some(window));
        }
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

    /// Oddaje proporcję zdjęcia, jeśli podgląd ją pokazał.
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
                if self.gotowe.get(&wynik.id).is_some_and(|stary| stary.bok > wpis.bok) {
                    return proporcja;
                }
                self.bajty += wpis.bajty;
                if let Some(stary) = self.gotowe.insert(wynik.id, Wpis { uzyty: self.zegar, ..wpis }) {
                    self.bajty -= stary.bajty;
                    cx.drop_image(stary.obraz, Some(window));
                }
            }
            Ok(None) => _ = self.bez_miniatury.insert(wynik.id),
            Err(_) if wynik.poziom == Poziom::Miniatura => _ = self.bez_miniatury.insert(wynik.id),
            Err(Blad::Obraz(_)) => _ = self.uszkodzone.insert(wynik.id),
            Err(Blad::Odczyt(_)) => _ = self.nieczytelne.insert(wynik.id),
        }
        proporcja
    }

    /// Czyta w tle proporcje zdjęć i strony PDF, żeby układ był gotowy, zanim klient do nich dojedzie.
    /// Najpierw okolica tego, co widać (`Widok::ksztalty`), potem dalej w dół listy, na końcu
    /// to, co zostało nad nią. `oddaj` dostaje nowe proporcje i liczbę zdjęć, które jeszcze
    /// czekają. Kończy się, gdy `oddaj` zwróci `false`, zacznie się nowe mierzenie albo nośnik
    /// zniknie.
    pub fn mierz(
        &mut self,
        zdjecia: Vec<(ZdjecieId, PathBuf)>,
        oddaj: impl FnMut(Poznane, usize) -> bool + Send + 'static,
    ) {
        self.mierzenie += 1;
        let (nr, wspolne) = (self.mierzenie, self.wspolne.clone());
        {
            let mut kolejka = zablokuj(&wspolne.kolejka);
            kolejka.mierzenie = nr;
            kolejka.zmierzone.clear();
        }
        let praca = move || {
            zmierz(&wspolne, nr, &zdjecia, oddaj);
            let mut kolejka = zablokuj(&wspolne.kolejka);
            if kolejka.mierzenie == nr {
                kolejka.mierzenie = 0;
            }
            wspolne.nowe.notify_all();
        };
        thread::Builder::new().stack_size(STOS).spawn(praca).expect("wątek mierzenia");
    }

    /// Ustala, co przygotować: najpierw widoczne, potem zapas. Zastępuje całą poprzednią
    /// kolejkę, więc zdjęcia, które już zjechały z ekranu, nie zajmują wątków.
    pub fn zamow(&mut self, widok: Widok, pliki: &[Plik], window: &mut Window, cx: &mut App) {
        let Widok { widoczne, zapas, szybko, wolny, ksztalty } = widok;
        self.zegar += 1;
        let (mut zadania, mut na_koniec) = (VecDeque::new(), Vec::new());
        // Zdjęcie i jego kopie mają wspólny podgląd, więc plik czytamy raz.
        let mut zamowione = HashSet::new();
        for grupa in [widoczne, zapas] {
            let (mut miniatury, mut dokladne) = (Vec::new(), Vec::new());
            for &(id, potrzebny) in grupa.iter().filter(|&&(id, _)| zamowione.insert(id)) {
                let (bok_gotowego, jest) = match self.gotowe.get_mut(&id) {
                    Some(wpis) => {
                        wpis.uzyty = self.zegar;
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
                let maly = plik.rozmiar < MALY_PLIK && !obraz::ciezki(&plik.sciezka);
                let zadanie = |poziom| Zadanie { sesja: self.sesja, id, sciezka: plik.sciezka.clone(), poziom, bok };
                let miniatura = !maly && !self.bez_miniatury.contains(&id) && !nosniki::to_pdf(&plik.sciezka);
                if !jest && miniatura {
                    miniatury.push(zadanie(Poziom::Miniatura));
                }
                if !szybko || maly {
                    dokladne.push(zadanie(Poziom::Dokladny));
                }
            }
            zadania.extend(miniatury);
            if wolny { na_koniec.extend(dokladne) } else { zadania.extend(dokladne) }
        }
        zadania.extend(na_koniec);
        {
            let mut kolejka = zablokuj(&self.wspolne.kolejka);
            zadania.retain(|z| !kolejka.w_toku.contains(&(z.sesja, z.id, z.poziom)));
            kolejka.zadania = zadania;
            kolejka.ksztalty = ksztalty.into_iter().filter(|id| !kolejka.zmierzone.contains(id)).collect();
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

fn zmierz(
    wspolne: &Wspolne,
    nr: u32,
    zdjecia: &[(ZdjecieId, PathBuf)],
    mut oddaj: impl FnMut(Poznane, usize) -> bool,
) {
    const NARAZ: usize = 8;
    const CO_ILE: Duration = Duration::from_millis(150);
    /// Jeden zły plik się zdarza. Tyle z rzędu to już nośnik, który zniknął.
    const ZNIKNAL: usize = 20;
    let miejsca: HashMap<_, _> = zdjecia.iter().enumerate().map(|(i, (id, _))| (*id, i)).collect();
    let mut zostalo = vec![true; zdjecia.len()];
    let (mut ile_zostalo, mut dalej, mut bledy) = (zdjecia.len(), 0, 0);
    let (mut gotowe, mut ostatnio) = (Poznane::default(), Instant::now());
    while ile_zostalo > 0 && bledy < ZNIKNAL {
        let mut paczka: Vec<usize> = {
            let mut kolejka = zablokuj(&wspolne.kolejka);
            if kolejka.mierzenie != nr {
                return;
            }
            // Miniatura widocznego zdjęcia też mówi, jaki ma kształt.
            if kolejka.zadania.iter().any(|z| z.poziom == Poziom::Miniatura) {
                drop(kolejka);
                thread::sleep(Duration::from_millis(5));
                continue;
            }
            let ile = kolejka.ksztalty.len().min(NARAZ);
            let okolica: Vec<_> = kolejka.ksztalty.drain(..ile).collect();
            okolica.iter().filter_map(|id| miejsca.get(id).copied()).filter(|&i| zostalo[i]).collect()
        };
        let okolica = !paczka.is_empty();
        if !okolica {
            paczka = (dalej..zdjecia.len()).chain(0..dalej).filter(|&i| zostalo[i]).take(NARAZ).collect();
        }
        // PDF trzeba przeczytać cały, więc po nim od razu przychodzi kolej na podglądy.
        if let Some(nr) = paczka.iter().position(|&i| nosniki::to_pdf(&zdjecia[i].1)) {
            paczka.truncate(nr + 1);
        }
        dalej = paczka.last().map_or(0, |i| i + 1);
        {
            let _kolej = zablokuj(&wspolne.odczyt);
            for &i in &paczka {
                // Rząd na granicy ekranu należy do dwóch ekranów, a kopia ma plik oryginału, więc
                // to samo zdjęcie bywa w okolicy dwa razy. Liczy się raz.
                if !std::mem::replace(&mut zostalo[i], false) {
                    continue;
                }
                ile_zostalo -= 1;
                let (id, sciezka) = &zdjecia[i];
                let proporcja = if nosniki::to_pdf(sciezka) {
                    strony(wspolne, nr, sciezka, okolica).map(|(proporcje, razem)| {
                        let uciety = razem > proporcje.len();
                        gotowe.strony.push(Strony { plik: *id, dalsze: proporcje.iter().skip(1).copied().collect(), uciety });
                        proporcje.first().copied()
                    })
                } else {
                    nosniki::otworz(sciezka).map_err(Blad::from).and_then(obraz::proporcja)
                };
                match proporcja {
                    Ok(p) => {
                        bledy = 0;
                        gotowe.proporcje.extend(p.map(|p| (*id, p)));
                    }
                    Err(Blad::Odczyt(_)) => bledy += 1,
                    Err(Blad::Obraz(_)) => bledy = 0,
                }
            }
        }
        let okolica_gotowa = {
            let mut kolejka = zablokuj(&wspolne.kolejka);
            if kolejka.mierzenie != nr {
                return;
            }
            kolejka.zmierzone.extend(paczka.iter().map(|&i| zdjecia[i].0));
            okolica && kolejka.ksztalty.is_empty()
        };
        if okolica_gotowa {
            wspolne.nowe.notify_all();
        }
        // Bez przerwy ten wątek zabierałby blokadę odczytu podglądom.
        thread::sleep(Duration::from_millis(1));
        if okolica_gotowa || ostatnio.elapsed() >= CO_ILE {
            ostatnio = Instant::now();
            if !oddaj(std::mem::take(&mut gotowe), ile_zostalo) {
                return;
            }
        }
    }
    // Po zniknięciu nośnika nie ma na co czekać. Po jego powrocie zacznie się nowe mierzenie.
    oddaj(gotowe, 0);
}

/// Proporcje stron PDF i ile jest ich razem. Plik z okolicy zaraz przyda się podglądom, więc
/// zostaje w pamięci.
fn strony(wspolne: &Wspolne, nr: u32, plik: &Path, zapamietaj: bool) -> Result<(Vec<f32>, usize), Blad> {
    let gotowy = zablokuj(&wspolne.kolejka).pdf(plik);
    let dane = match gotowy {
        Some(dane) => dane,
        None => Arc::new(nosniki::wczytaj(plik)?),
    };
    {
        let mut kolejka = zablokuj(&wspolne.kolejka);
        if zapamietaj && kolejka.mierzenie == nr {
            kolejka.pdf = Some((plik.into(), dane.clone()));
        }
    }
    obraz::strony_pdf(dane, NAJWIECEJ_STRON)
}

fn pracuj(wspolne: &Wspolne, nadaj: &Sender<Wynik>) {
    loop {
        let zadanie = {
            let mut kolejka = zablokuj(&wspolne.kolejka);
            loop {
                if let Some(z) = kolejka.nastepne() {
                    kolejka.w_toku.insert((z.sesja, z.id, z.poziom));
                    break z;
                }
                kolejka = wspolne.nowe.wait(kolejka).unwrap_or_else(|e| e.into_inner());
            }
        };
        let obraz = wykonaj(wspolne, &zadanie);
        let Zadanie { sesja, id, poziom, .. } = zadanie;
        zablokuj(&wspolne.kolejka).w_toku.remove(&(sesja, id, poziom));
        if let Some(obraz) = obraz
            && nadaj.send_blocking(Wynik { sesja, id, poziom, obraz }).is_err()
        {
            return;
        }
    }
}

/// `None`: zdjęcie zjechało z ekranu, zanim przyszła jego kolej na odczyt.
fn wykonaj(wspolne: &Wspolne, z: &Zadanie) -> Option<Result<Option<Wpis>, Blad>> {
    let podglad = match z.poziom {
        Poziom::Miniatura => nosniki::otworz(&z.sciezka).map_err(Blad::from).and_then(obraz::szybki),
        Poziom::Dokladny => dokladny(wspolne, z)?.map(Some),
    };
    Some(podglad.map(|p| {
        p.map(|p| {
            // Miniatury z nowych telefonów bywają tak duże, że całe zdjęcie nic by nie poprawiło.
            let wystarczy = z.poziom == Poziom::Dokladny || p.szer.max(p.wys) >= z.bok;
            gotowy_wpis(p, if wystarczy { z.bok } else { 0 })
        })
    }))
}

fn dokladny(wspolne: &Wspolne, z: &Zadanie) -> Option<Result<Podglad, Blad>> {
    let (plik, strona) = nosniki::plik_i_strona(&z.sciezka);
    let pdf = nosniki::to_pdf(plik);
    let dane = {
        let _kolej = zablokuj(&wspolne.odczyt);
        let zapamietany = {
            let kolejka = zablokuj(&wspolne.kolejka);
            if !kolejka.potrzebne.contains(&(z.sesja, z.id)) {
                return None;
            }
            kolejka.pdf(plik).or_else(|| kolejka.pliki.daj(plik))
        };
        if obraz::wystarczy_kawalek(plik) {
            match nosniki::otworz(plik).map_err(Blad::from).and_then(|p| obraz::z_kawalka(p, z.bok)) {
                Ok(None) => {}
                Ok(Some(podglad)) => return Some(Ok(podglad)),
                Err(e) => return Some(Err(e)),
            }
        }
        match zapamietany {
            Some(dane) => dane,
            None => match nosniki::wczytaj(plik) {
                Ok(dane) => {
                    let dane = Arc::new(dane);
                    let mut kolejka = zablokuj(&wspolne.kolejka);
                    // Po zmianie nośnika nie może tu zostać nic po poprzednim kliencie.
                    if kolejka.w_toku.contains(&(z.sesja, z.id, z.poziom)) {
                        if pdf {
                            kolejka.pdf = Some((plik.into(), dane.clone()));
                        }
                        kolejka.pliki.dodaj(plik, dane.clone());
                    }
                    dane
                }
                Err(e) => return Some(Err(e.into())),
            },
        }
    };
    Some(obraz::dokladny(dane, strona, z.bok))
}

fn gotowy_wpis(p: Podglad, bok: u32) -> Wpis {
    let bajty = p.bgra.len();
    Wpis {
        obraz: do_rysowania(p.szer, p.wys, p.bgra),
        oryginal: p.oryginal,
        bok,
        bajty,
        uzyty: 0,
    }
}

fn do_rysowania(szer: u32, wys: u32, bgra: Vec<u8>) -> Arc<RenderImage> {
    // GPUI trzyma piksele jako BGRA, choć typ z biblioteki image nazywa się RGBA.
    let piksele = image::RgbaImage::from_raw(szer, wys, bgra).expect("rozmiar bufora podglądu");
    Arc::new(RenderImage::new(vec![image::Frame::new(piksele)]))
}

#[cfg(test)]
mod testy {
    use super::*;

    /// Mierzy `ile` zdjęć i oddaje numery w kolejności czytania oraz to, ile na końcu zostało.
    fn kolejno(nazwa: &str, ile: u32, sa: bool, okolica: &[ZdjecieId]) -> (Vec<ZdjecieId>, Vec<usize>) {
        let folder = std::env::temp_dir().join(format!("fotokiosk-{nazwa}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let zdjecia: Vec<_> = (0..ile).map(|id| (id, folder.join(format!("{id}.png")))).collect();
        if sa {
            zdjecia.iter().for_each(|(_, plik)| image::RgbaImage::new(3, 2).save(plik).unwrap());
        }
        let wspolne = Wspolne::default();
        {
            let mut kolejka = zablokuj(&wspolne.kolejka);
            (kolejka.mierzenie, kolejka.ksztalty) = (1, okolica.iter().copied().collect());
        }
        let (mut numery, mut zostalo) = (Vec::new(), Vec::new());
        zmierz(&wspolne, 1, &zdjecia, |znane, ile| {
            assert!(znane.proporcje.iter().all(|z| z.1 == 1.5));
            numery.extend(znane.proporcje.iter().map(|z| z.0));
            zostalo.push(ile);
            true
        });
        std::fs::remove_dir_all(&folder).unwrap();
        (numery, zostalo)
    }

    #[test]
    fn najpierw_okolica_potem_dalej_w_dol_a_na_koncu_poczatek() {
        let (numery, zostalo) = kolejno("okolica", 40, true, &[20, 21, 19]);
        assert_eq!(numery, [20, 21, 19].into_iter().chain(22..40).chain(0..19).collect::<Vec<_>>());
        // Okolica od razu trafia na ekran, a na końcu nic nie zostaje.
        assert_eq!((zostalo[0], *zostalo.last().unwrap()), (37, 0));
    }

    /// Rząd na granicy ekranu należy do dwóch ekranów naraz, a kopia ma plik oryginału.
    #[test]
    fn zdjecie_dwa_razy_w_okolicy_liczy_sie_raz() {
        let (numery, zostalo) = kolejno("powtorki", 20, true, &[5, 6, 7, 5, 6, 7, 8, 9]);
        assert_eq!(numery, [5, 6, 7, 8, 9].into_iter().chain(10..20).chain(0..5).collect::<Vec<_>>());
        assert_eq!((zostalo[0], *zostalo.last().unwrap()), (15, 0));
    }

    #[test]
    fn po_zniknieciu_nosnika_nie_czyta_bez_konca() {
        assert_eq!(kolejno("brak", 500, false, &[]), (vec![], vec![0]));
    }

    #[test]
    fn pdf_podaje_strony_i_zostaje_w_pamieci() {
        let pdf = Path::new(env!("CARGO_MANIFEST_DIR")).join(r"..\obraz\testy\dwie-strony.pdf");
        let wspolne = Wspolne::default();
        {
            let mut kolejka = zablokuj(&wspolne.kolejka);
            (kolejka.mierzenie, kolejka.ksztalty) = (1, [7].into());
        }
        let mut strony = Vec::new();
        zmierz(&wspolne, 1, &[(7, pdf.clone())], |znane, _| {
            strony.extend(znane.proporcje.iter().map(|z| (z.0, vec![z.1], false)));
            strony.extend(znane.strony.into_iter().map(|s| (s.plik, s.dalsze, s.uciety)));
            true
        });
        assert_eq!(strony, [(7, vec![1.5], false), (7, vec![0.5], false)]);
        assert!(zablokuj(&wspolne.kolejka).pdf(&pdf).is_some());

        // Druga strona bierze plik z pamięci, a po zmianie nośnika nic w niej nie zostaje.
        let sciezka = nosniki::strona_pdf(&pdf, 1);
        let zadanie = Zadanie { sesja: 1, id: 8, sciezka, poziom: Poziom::Dokladny, bok: 64 };
        assert!(wykonaj(&wspolne, &zadanie).is_none());
        zablokuj(&wspolne.kolejka).potrzebne.insert((1, 8));
        let wpis = wykonaj(&wspolne, &zadanie).unwrap().unwrap().unwrap();
        assert_eq!((wpis.proporcja(), wpis.bok), (0.5, 64));
        *zablokuj(&wspolne.kolejka) = Kolejka { potrzebne: [(1, 8)].into(), ..Kolejka::default() };
        wykonaj(&wspolne, &zadanie).unwrap().unwrap();
        assert!(zablokuj(&wspolne.kolejka).pdf.is_none());
    }

    #[test]
    fn cale_zdjecia_czekaja_na_ksztalty_ale_miniatury_nie() {
        let zadanie = |id, poziom| Zadanie { sesja: 1, id, sciezka: PathBuf::new(), poziom, bok: 0 };
        let mut k = Kolejka::default();
        k.zadania = [zadanie(1, Poziom::Dokladny), zadanie(2, Poziom::Miniatura)].into();
        (k.mierzenie, k.ksztalty) = (1, [9].into());
        assert_eq!(k.nastepne().map(|z| z.id), Some(2));
        assert!(k.nastepne().is_none());
        // Nikt już nie mierzy, więc nie ma na co czekać.
        k.mierzenie = 0;
        assert_eq!(k.nastepne().map(|z| z.id), Some(1));
    }

    /// Tej kolejności pilnują pomiary ze `STAN.md`: najpierw ekran, potem lista, na końcu kopie.
    #[test]
    fn kopiowanie_czeka_na_ekran_a_na_liste_tylko_z_pendrive() {
        let przepustka = Przepustka(Arc::default());
        let wolny = |telefon| przepustka.wolny_nosnik(Duration::ZERO, telefon).is_some();
        let kolejka = || zablokuj(&przepustka.0.kolejka);
        assert!(wolny(false) && wolny(true));
        // Lista się ładuje, a klient ma już wszystko, na co patrzy.
        kolejka().mierzenie = 1;
        assert!(!wolny(false) && wolny(true));
        // Ekran czeka na kształty zdjęć albo na podgląd.
        kolejka().ksztalty = [7].into();
        assert!(!wolny(true));
        (kolejka().mierzenie, kolejka().ksztalty) = (0, Default::default());
        kolejka().w_toku.insert((1, 7, Poziom::Dokladny));
        assert!(!wolny(false) && !wolny(true));
    }

    #[test]
    fn pliki_w_pamieci_maja_limit_i_znikaja_najstarsze() {
        let mut pliki = Pliki::default();
        let duzy = || Arc::new(vec![0; LIMIT_PLIKOW / 2]);
        ["a", "b", "b", "c"].into_iter().for_each(|p| pliki.dodaj(Path::new(p), duzy()));
        assert!(pliki.daj(Path::new("a")).is_none() && pliki.daj(Path::new("b")).is_some());
        assert_eq!((pliki.pliki.len(), pliki.bajty), (2, 2 * (LIMIT_PLIKOW / 2)));
        // Plik większy niż cała pamięć nie wypycha reszty.
        pliki.dodaj(Path::new("d"), Arc::new(vec![0; LIMIT_PLIKOW + 1]));
        assert_eq!(pliki.pliki.len(), 2);
    }
}
