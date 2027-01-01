//! Pomiar szybkości: `--pomiar plik.txt`. Sam otwiera folder z `--folder`, a bez niego
//! pierwszy podłączony telefon, przewija listę i zapisuje wyniki.

use crate::{
    aplikacja::{Ekran, Kiosk},
    dotyk::teraz,
};
use gpui::Context;
use std::path::PathBuf;
use windows::Win32::System::{
    ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
    Threading::GetCurrentProcess,
};

/// Przejazdy: ekran, wielkość zdjęć i prędkość w pikselach na sekundę. Pierwszy to zwykłe
/// oglądanie, drugi rysuje najwięcej zdjęć naraz, trzeci to mocne machnięcie palcem. Dwa
/// ostatnie: sprawdzanie zamówienia, w którym są wszystkie zdjęcia, każde na dwóch papierach.
const PRZEJAZDY: [(Ekran, usize, f32); 5] = [
    (Ekran::Zdjecia, 3, 2000.0),
    (Ekran::Zdjecia, 7, 2000.0),
    (Ekran::Zdjecia, 7, 8000.0),
    (Ekran::Sprawdzanie, 3, 2000.0),
    (Ekran::Sprawdzanie, 7, 2000.0),
];
const PRZEWIJANIE: f64 = 8.0;

enum Krok {
    /// Nic jeszcze nie jest otwarte.
    Czeka,
    Lista,
    PierwszyEkran { od: f64, miniatury: Option<f64> },
    Przewijanie(Przejazd),
    Koniec,
}

struct Przejazd {
    nr: usize,
    od: f64,
    poprzednia: f64,
    /// Odstępy między klatkami w milisekundach.
    klatki: Vec<f64>,
    /// Ile z każdej klatki zajęło jej przygotowanie w wątku ekranu.
    praca: Vec<f64>,
    puste: usize,
    kafelki: usize,
    /// Ile razy i ile zdjęć zmieniło miejsce na oczach klienta.
    przestawienia: (usize, usize),
}

impl Przejazd {
    fn nowy(nr: usize, czas: f64) -> Self {
        Self { nr, od: czas, poprzednia: czas, klatki: Vec::new(), praca: Vec::new(), puste: 0, kafelki: 0, przestawienia: (0, 0) }
    }
}

pub struct Pomiar {
    plik: PathBuf,
    start: f64,
    poczatek_klatki: f64,
    krok: Krok,
    raport: String,
    /// Inny pomiar: klient na niby i kopiowanie zdjęć.
    #[cfg(feature = "proby")]
    pub scenariusz: Option<crate::pomiar_kopii::Scenariusz>,
}

fn rozklad(ms: &mut [f64]) -> String {
    ms.sort_by(f64::total_cmp);
    let procent = |p: usize| ms.get(ms.len().saturating_sub(1) * p / 100).copied().unwrap_or(0.0);
    format!(
        "połowa do {:.1} ms, 95% do {:.1} ms, 99% do {:.1} ms, najdłuższa {:.1} ms",
        procent(50),
        procent(95),
        procent(99),
        procent(100),
    )
}

impl Pomiar {
    pub fn nowy(plik: PathBuf) -> Self {
        Self {
            plik,
            start: 0.0,
            poczatek_klatki: 0.0,
            krok: Krok::Czeka,
            raport: String::new(),
            #[cfg(feature = "proby")]
            scenariusz: None,
        }
    }

    pub fn zacznij(&mut self) {
        self.start = teraz();
        self.krok = Krok::Lista;
    }

    pub fn czeka(&self) -> bool {
        matches!(self.krok, Krok::Czeka)
    }

    /// Lista ułożyła się od nowa i tyle zdjęć widocznych na ekranie zmieniło miejsce.
    pub fn przestawienie(&mut self, zdjec: usize) {
        if let Krok::Przewijanie(p) = &mut self.krok
            && zdjec > 0
        {
            p.przestawienia.0 += 1;
            p.przestawienia.1 += zdjec;
        }
    }

    fn zapisz(&mut self, nazwa: &str, wartosc: impl std::fmt::Display) {
        self.raport += &format!("{nazwa}: {wartosc}\n");
    }

    pub fn lista(&mut self, zdjec: usize) {
        let ms = (teraz() - self.start) * 1000.0;
        self.zapisz("zdjęcia na liście", zdjec);
        self.zapisz("cała lista [ms]", format!("{ms:.0}"));
        self.krok = Krok::PierwszyEkran { od: teraz(), miniatury: None };
    }

    pub fn poczatek_rysowania(&mut self) {
        self.poczatek_klatki = teraz();
    }

    /// Wszystko już narysowane, zostało tylko oddanie klatki karcie graficznej.
    pub fn koniec_rysowania(&mut self) {
        if let Krok::Przewijanie(p) = &mut self.krok {
            p.praca.push((teraz() - self.poczatek_klatki) * 1000.0);
        }
    }

    /// Zwykły pomiar zamawia tysiące zdjęć na niby. Ich kopie zajęłyby kilkanaście gigabajtów.
    pub fn z_kopiami(&self) -> bool {
        #[cfg(feature = "proby")]
        return self.scenariusz.is_some();
        #[cfg(not(feature = "proby"))]
        false
    }

    pub fn klatka(&mut self, k: &mut Kiosk, czas: f64, cx: &mut Context<Kiosk>) {
        if !matches!(k.ekran, Ekran::Zdjecia | Ekran::Sprawdzanie) {
            return;
        }
        #[cfg(feature = "proby")]
        if let Some(s) = &mut self.scenariusz {
            return s.klatka(k, czas, cx);
        }
        let widoczne = k.siatka.widoczne(k.przewiniecie, k.wysokosc_listy());
        let na_ekranie = &k.kolejnosc[widoczne];
        if na_ekranie.is_empty() {
            // Pierwsza klatka: miejsce listy w oknie nie jest jeszcze znane.
            return;
        }
        match &mut self.krok {
            Krok::Czeka | Krok::Lista | Krok::Koniec => {}
            Krok::PierwszyEkran { od, miniatury } => {
                let od = *od;
                let ms = (czas - od) * 1000.0;
                if miniatury.is_none()
                    && na_ekranie.iter().all(|&id| k.podglady.daj(id).is_some() || k.podglady.uszkodzone(id))
                {
                    *miniatury = Some(ms);
                }
                if na_ekranie.iter().all(|&id| k.podglady.dokladny_gotowy(id)) {
                    let mini = miniatury.unwrap_or(ms);
                    let ile = na_ekranie.len();
                    self.zapisz("kafelki na ekranie", ile);
                    self.zapisz("pierwszy ekran, cokolwiek widać [ms]", format!("{mini:.0}"));
                    self.zapisz("pierwszy ekran, ostro [ms]", format!("{ms:.0}"));
                    // Co trzecie zdjęcie zaznaczone, żeby rysować też ramki i przyciski.
                    for &id in k.kolejnosc.iter().step_by(3) {
                        k.wybor.zmien_sztuki(id, k.formaty[0], 1);
                    }
                    self.krok = Krok::Przewijanie(Przejazd::nowy(0, czas));
                }
            }
            Krok::Przewijanie(p) => {
                let dt = czas - p.poprzednia;
                p.poprzednia = czas;
                p.klatki.push(dt * 1000.0);
                p.kafelki += na_ekranie.len();
                p.puste += na_ekranie
                    .iter()
                    .filter(|&&id| k.podglady.daj(id).is_none() && !k.podglady.uszkodzone(id))
                    .count();
                let (ekran, wielkosc, predkosc) = PRZEJAZDY[p.nr];
                k.przewiniecie += predkosc * dt as f32;
                if czas - p.od <= PRZEWIJANIE {
                    return;
                }
                let nastepny = p.nr + 1;
                let ile = p.klatki.len();
                // Przy 60 Hz klatka trwa 16,7 ms, więc powyżej 25 ms ekran pokazał ją dwa razy.
                let zgubione = p.klatki.iter().filter(|&&ms| ms > 25.0).count();
                let naraz = p.kafelki / ile;
                let puste = p.puste as f64 / p.kafelki as f64 * 100.0;
                let (razy, zdjec) = p.przestawienia;
                let (klatki, praca) = (rozklad(&mut p.klatki), rozklad(&mut p.praca));
                self.raport += &format!("\n{ekran:?}, wielkość {wielkosc}, {predkosc} px/s przez {PRZEWIJANIE} s\n");
                self.zapisz("  zdjęcia naraz na ekranie, średnio", naraz);
                self.zapisz("  odstępy klatek", format!("{ile} klatek, {klatki}"));
                self.zapisz("  klatki dłuższe niż 25 ms", zgubione);
                self.zapisz("  praca wątku ekranu na klatkę", praca);
                self.zapisz("  kafelki bez żadnego podglądu", format!("{puste:.2}%"));
                self.zapisz("  przestawienia widocznych zdjęć", format!("{razy} razy, razem {zdjec} zdjęć"));
                let poznane = k.proporcje.iter().filter(|&&p| p != 0.0).count();
                self.zapisz("  poznane kształty zdjęć", format!("{poznane} po {:.0} s od otwarcia", czas - self.start));
                if let Some(&(ekran, wielkosc, _)) = PRZEJAZDY.get(nastepny) {
                    if ekran != k.ekran {
                        zamow_wszystko(k);
                        let od = teraz();
                        k.zacznij_sprawdzanie(cx);
                        let (odbitki, ms) = (k.kolejnosc.len(), (teraz() - od) * 1000.0);
                        self.zapisz("\notwarcie sprawdzania [ms]", format!("{ms:.1}, odbitek: {odbitki}"));
                    }
                    k.ustaw_wielkosc(wielkosc, None);
                    self.krok = Krok::Przewijanie(Przejazd::nowy(nastepny, teraz()));
                    return;
                }
                self.raport += "\n";
                self.zapisz("podglądy w pamięci [MB]", k.podglady.bajty() >> 20);
                self.zapisz("pamięć programu, najwięcej [MB]", pamiec() >> 20);
                if let Err(e) = std::fs::write(&self.plik, &self.raport) {
                    eprintln!("Nie zapisano pomiaru: {e}");
                }
                self.krok = Krok::Koniec;
                cx.quit();
            }
        }
    }
}

fn zamow_wszystko(k: &mut Kiosk) {
    let drugi = k.produkty.iter().map(|p| p.kanal).find(|kanal| !k.formaty.contains(kanal));
    k.formaty.extend(drugi);
    for id in 0..k.zdjecia.len() as u32 {
        k.formaty.iter().for_each(|&kanal| k.wybor.ustaw_sztuki(id, kanal, 1));
    }
}

fn pamiec() -> usize {
    let mut dane = PROCESS_MEMORY_COUNTERS::default();
    let rozmiar = size_of_val(&dane) as u32;
    unsafe { _ = GetProcessMemoryInfo(GetCurrentProcess(), &mut dane, rozmiar) };
    dane.PeakWorkingSetSize
}
