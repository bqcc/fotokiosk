//! Pomiar szybkości: `--pomiar plik.txt` razem z `--folder`. Sam otwiera folder,
//! przewija listę i zapisuje wyniki. Ten sam pomiar uruchomimy na kiosku.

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

const PREDKOSC: f32 = 2000.0;
const PRZEWIJANIE: f64 = 12.0;

enum Krok {
    Lista,
    PierwszyEkran { od: f64, miniatury: Option<f64> },
    Przewijanie { od: f64, poprzednia: f64, klatki: Vec<f64>, puste: usize, kafelki: usize },
    Koniec,
}

pub struct Pomiar {
    plik: PathBuf,
    start: f64,
    krok: Krok,
    raport: String,
}

impl Pomiar {
    pub fn nowy(plik: PathBuf) -> Self {
        Self { plik, start: 0.0, krok: Krok::Lista, raport: String::new() }
    }

    pub fn zacznij(&mut self) {
        self.start = teraz();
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

    pub fn klatka(&mut self, k: &mut Kiosk, czas: f64, cx: &mut Context<Kiosk>) {
        if k.ekran != Ekran::Zdjecia {
            return;
        }
        let widoczne = k.siatka.widoczne(k.przewiniecie, k.wysokosc_listy());
        let na_ekranie = &k.kolejnosc[widoczne];
        if na_ekranie.is_empty() {
            // Pierwsza klatka: miejsce listy w oknie nie jest jeszcze znane.
            return;
        }
        match &mut self.krok {
            Krok::Lista | Krok::Koniec => {}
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
                    self.krok = Krok::Przewijanie {
                        od: czas,
                        poprzednia: czas,
                        klatki: Vec::new(),
                        puste: 0,
                        kafelki: 0,
                    };
                }
            }
            Krok::Przewijanie { od, poprzednia, klatki, puste, kafelki } => {
                let dt = czas - *poprzednia;
                *poprzednia = czas;
                klatki.push(dt * 1000.0);
                *kafelki += na_ekranie.len();
                *puste += na_ekranie
                    .iter()
                    .filter(|&&id| k.podglady.daj(id).is_none() && !k.podglady.uszkodzone(id))
                    .count();
                let koniec = czas - *od > PRZEWIJANIE;
                k.przewiniecie += PREDKOSC * dt as f32;
                if !koniec {
                    return;
                }
                klatki.sort_by(f64::total_cmp);
                let procent = |p: usize| klatki[(klatki.len() - 1) * p / 100];
                let klatki_txt = format!(
                    "{} klatek, połowa do {:.1} ms, 95% do {:.1} ms, 99% do {:.1} ms, najdłuższa {:.1} ms",
                    klatki.len(),
                    procent(50),
                    procent(95),
                    procent(99),
                    procent(100),
                );
                // Przy 60 Hz klatka trwa 16,7 ms, więc powyżej 25 ms ekran pokazał ją dwa razy.
                let zgubione = klatki.iter().filter(|&&ms| ms > 25.0).count();
                let puste = format!("{:.2}%", *puste as f64 / *kafelki as f64 * 100.0);
                self.zapisz(&format!("przewijanie {PREDKOSC} px/s przez {PRZEWIJANIE} s"), klatki_txt);
                self.zapisz("klatki dłuższe niż 25 ms", zgubione);
                self.zapisz("kafelki bez żadnego podglądu", puste);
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

fn pamiec() -> usize {
    let mut dane = PROCESS_MEMORY_COUNTERS::default();
    let rozmiar = size_of_val(&dane) as u32;
    unsafe { _ = GetProcessMemoryInfo(GetCurrentProcess(), &mut dane, rozmiar) };
    dane.PeakWorkingSetSize
}
