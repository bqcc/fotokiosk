//! Przeglądanie nośnika folder po folderze, jak w Eksploratorze Windows: najpierw podfoldery,
//! pod nimi zdjęcia, które leżą bezpośrednio w otwartym folderze. Folderów bez zdjęć nie widać.

use crate::{Prostokat, siatka::ODSTEP, wybor::ZdjecieId};
use std::{
    collections::HashMap,
    ffi::{OsStr, OsString},
    ops::Range,
    path::Path,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    pub nazwa: OsString,
    /// Razem ze zdjęciami w podfolderach.
    pub zdjecia: usize,
    /// Zdjęcie, które wystaje z narysowanego folderu.
    pub okladka: ZdjecieId,
}

/// Co widać w otwartym folderze.
#[derive(Clone, Debug, Default)]
pub struct Zawartosc {
    pub foldery: Vec<Folder>,
    pub zdjecia: Vec<ZdjecieId>,
    /// Dla każdego zdjęcia z nośnika: w którym z `foldery` leży, choćby głębiej.
    gdzie: Vec<Option<usize>>,
}

impl Zawartosc {
    /// `sciezki` wszystkich zdjęć, względem nośnika, w kolejności numerów. Zdjęć, których nie
    /// przepuszcza `widac`, jakby nie było. `otwarty`: nazwy kolejnych folderów od nośnika do
    /// tego, który widać. Zdjęcia są w kolejności numerów.
    pub fn nowa<'a>(
        sciezki: impl Iterator<Item = &'a Path>,
        widac: impl Fn(ZdjecieId) -> bool,
        otwarty: &[OsString],
    ) -> Self {
        let mut foldery: Vec<Folder> = Vec::new();
        let mut numery: HashMap<&OsStr, usize> = HashMap::new();
        let mut zdjecia = Vec::new();
        let mut gdzie = Vec::new();
        for (id, sciezka) in sciezki.enumerate() {
            let id = id as ZdjecieId;
            let mut czesci = sciezka.iter();
            gdzie.push(None);
            if !widac(id) || !otwarty.iter().all(|nazwa| czesci.next() == Some(nazwa)) {
                continue;
            }
            let Some(nazwa) = czesci.next() else { continue };
            if czesci.next().is_none() {
                zdjecia.push(id);
                continue;
            }
            let nr = *numery.entry(nazwa).or_insert_with(|| {
                foldery.push(Folder { nazwa: nazwa.to_owned(), zdjecia: 0, okladka: id });
                foldery.len() - 1
            });
            foldery[nr].zdjecia += 1;
            gdzie[id as usize] = Some(nr);
        }

        let mut kolejnosc: Vec<_> = (0..foldery.len()).collect();
        kolejnosc.sort_by_cached_key(|&nr| klucz_nazwy(&foldery[nr].nazwa));
        let mut miejsce = vec![0; foldery.len()];
        kolejnosc.iter().enumerate().for_each(|(nowe, &stare)| miejsce[stare] = nowe);
        gdzie.iter_mut().flatten().for_each(|nr| *nr = miejsce[*nr]);
        Self {
            foldery: kolejnosc.into_iter().map(|nr| foldery[nr].clone()).collect(),
            zdjecia,
            gdzie,
        }
    }

    /// Ile z podanych zdjęć jest w każdym z folderów.
    pub fn policz(&self, zdjecia: impl Iterator<Item = ZdjecieId>) -> Vec<usize> {
        let mut ile = vec![0; self.foldery.len()];
        for nr in zdjecia.filter_map(|id| *self.gdzie.get(id as usize)?) {
            ile[nr] += 1;
        }
        ile
    }
}

/// Kolejność nazw, jakiej spodziewa się człowiek: „Dzień 2” przed „Dzień 10”, „Ślub” obok
/// „Spacer”, a wielkość liter bez znaczenia.
pub fn klucz_nazwy(nazwa: &OsStr) -> (Vec<Znak>, OsString) {
    let mut znaki = Vec::new();
    for c in nazwa.to_string_lossy().chars().flat_map(char::to_lowercase) {
        match (c.to_digit(10), znaki.last_mut()) {
            (Some(cyfra), Some(Znak::Liczba(l))) => *l = l.saturating_mul(10).saturating_add(cyfra.into()),
            (Some(cyfra), _) => znaki.push(Znak::Liczba(cyfra.into())),
            _ => znaki.push(match c {
                'ą' => Znak::Litera('a', 1),
                'ć' => Znak::Litera('c', 1),
                'ę' => Znak::Litera('e', 1),
                'ł' => Znak::Litera('l', 1),
                'ń' => Znak::Litera('n', 1),
                'ó' => Znak::Litera('o', 1),
                'ś' => Znak::Litera('s', 1),
                'ź' => Znak::Litera('z', 1),
                'ż' => Znak::Litera('z', 2),
                c => Znak::Litera(c, 0),
            }),
        }
    }
    (znaki, nazwa.to_owned())
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub enum Znak {
    Liczba(u128),
    Litera(char, u8),
}

/// Jedno miejsce na ścieżce nad zdjęciami. Poziom 0 to sam nośnik.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Okruszek {
    Poziom(usize),
    /// Pominięte poziomy. Dotknięcie otwiera najgłębszy z nich.
    Wielokropek(usize),
}

/// Ścieżka do folderu na poziomie `poziom`. Długa traci środek: zostaje nośnik, od którego
/// klient zaczął, i trzy ostatnie foldery.
pub fn okruszki(poziom: usize) -> Vec<Okruszek> {
    const KONIEC: usize = 3;
    if poziom <= KONIEC + 1 {
        return (0..=poziom).map(Okruszek::Poziom).collect();
    }
    let koniec = poziom + 1 - KONIEC;
    let poczatek = [Okruszek::Poziom(0), Okruszek::Wielokropek(koniec - 1)];
    poczatek.into_iter().chain((koniec..=poziom).map(Okruszek::Poziom)).collect()
}

/// Wysokość kafelka: rysunek folderu, dwie linie nazwy i liczba zdjęć.
const WYSOKOSC: f32 = 240.0;
const NAJWEZSZY: f32 = 252.0;

/// Równe rzędy folderów na górze listy, w tych samych współrzędnych co zdjęcia pod nimi.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Kafle {
    ile: usize,
    w_rzedzie: usize,
    szer: f32,
}

impl Kafle {
    /// `szerokosc`: taka sama jak dla `Siatka`.
    pub fn nowe(ile: usize, szerokosc: f32) -> Self {
        let miejsce = szerokosc - ODSTEP;
        let w_rzedzie = (miejsce / (NAJWEZSZY + ODSTEP)).floor().max(1.0);
        Self { ile, w_rzedzie: w_rzedzie as usize, szer: (miejsce / w_rzedzie - ODSTEP).floor() }
    }

    /// Tyle miejsca zajmują nad zdjęciami.
    pub fn wysokosc(&self) -> f32 {
        self.ile.div_ceil(self.w_rzedzie.max(1)) as f32 * (WYSOKOSC + ODSTEP)
    }

    pub fn pole(&self, i: usize) -> Prostokat {
        let (rzad, kolumna) = (i / self.w_rzedzie, i % self.w_rzedzie);
        Prostokat {
            x: ODSTEP + kolumna as f32 * (self.szer + ODSTEP),
            y: ODSTEP + rzad as f32 * (WYSOKOSC + ODSTEP),
            szer: self.szer,
            wys: WYSOKOSC,
        }
    }

    pub fn widoczne(&self, przewiniecie: f32, wysokosc_okna: f32) -> Range<usize> {
        if self.ile == 0 {
            return 0..0;
        }
        let rzad = |y: f32| (y / (WYSOKOSC + ODSTEP)).max(0.0);
        let od = rzad(przewiniecie - ODSTEP).floor() as usize * self.w_rzedzie;
        let do_ = rzad(przewiniecie + wysokosc_okna - ODSTEP).ceil() as usize * self.w_rzedzie;
        od.min(self.ile)..do_.min(self.ile)
    }

    pub fn traf(&self, x: f32, y: f32) -> Option<usize> {
        self.widoczne(y, 1.0).find(|&i| self.pole(i).zawiera(x, y))
    }
}

#[cfg(test)]
mod testy {
    use super::*;

    fn zawartosc(sciezki: &[&str], otwarty: &[&str]) -> Zawartosc {
        let otwarty: Vec<_> = otwarty.iter().map(OsString::from).collect();
        Zawartosc::nowa(sciezki.iter().map(Path::new), |_| true, &otwarty)
    }

    fn nazwy(z: &Zawartosc) -> Vec<(&str, usize, ZdjecieId)> {
        z.foldery.iter().map(|f| (f.nazwa.to_str().unwrap(), f.zdjecia, f.okladka)).collect()
    }

    const NOSNIK: [&str; 8] = [
        "luzem.jpg",
        "Wakacje/Dzień 10/a.jpg",
        "Wakacje/Dzień 2/b.jpg",
        "Wakacje/Dzień 2/głębiej/c.jpg",
        "Wakacje/plan 12.jpg",
        "Wakacje/plan 3.jpg",
        "Wakacje 2/d.jpg",
        "DCIM/100/e.jpg",
    ];

    #[test]
    fn foldery_i_zdjecia_otwartego_folderu() {
        let z = zawartosc(&NOSNIK, &[]);
        assert_eq!(nazwy(&z), [("DCIM", 1, 7), ("Wakacje", 5, 1), ("Wakacje 2", 1, 6)]);
        assert_eq!(z.zdjecia, [0]);
        // Zaznaczone zdjęcia liczą się w folderze, choćby leżały głębiej.
        assert_eq!(z.policz([0, 3, 5, 7].into_iter()), [1, 2, 0]);

        let z = zawartosc(&NOSNIK, &["Wakacje"]);
        assert_eq!(nazwy(&z), [("Dzień 2", 2, 2), ("Dzień 10", 1, 1)]);
        assert_eq!(z.zdjecia, [4, 5]);
        assert_eq!(z.policz([0, 3, 5, 7].into_iter()), [1, 0]);

        let z = zawartosc(&NOSNIK, &["Wakacje", "Dzień 10"]);
        assert!(z.foldery.is_empty());
        assert_eq!(z.zdjecia, [1]);
        let z = zawartosc(&[], &[]);
        assert!(z.foldery.is_empty() && z.zdjecia.is_empty());
    }

    #[test]
    fn filtr_ukrywa_takze_foldery() {
        let widac = |id| [2, 3, 5].contains(&id);
        let z = Zawartosc::nowa(NOSNIK.iter().map(Path::new), widac, &[]);
        assert_eq!(nazwy(&z), [("Wakacje", 3, 2)]);
        assert!(z.zdjecia.is_empty());
        assert_eq!(z.policz([1, 2, 5, 7].into_iter()), [2]);
        let z = Zawartosc::nowa(NOSNIK.iter().map(Path::new), widac, &["Wakacje".into()]);
        assert_eq!((nazwy(&z), z.zdjecia.clone()), (vec![("Dzień 2", 2, 2)], vec![5]));
    }

    #[test]
    fn kolejnosc_nazw_jak_w_eksploratorze() {
        let mut nazwy = ["zoo", "Żaba", "Źródło", "ślub", "spacer", "Szkoła", "IMG_100", "img_20", "2026", "łódka", "lato"];
        nazwy.sort_by_cached_key(|n| klucz_nazwy(OsStr::new(n)));
        assert_eq!(nazwy, ["2026", "img_20", "IMG_100", "lato", "łódka", "spacer", "Szkoła", "ślub", "zoo", "Źródło", "Żaba"]);
    }

    #[test]
    fn dluga_sciezka_traci_srodek() {
        use Okruszek::*;
        assert_eq!(okruszki(0), [Poziom(0)]);
        assert_eq!(okruszki(2), [Poziom(0), Poziom(1), Poziom(2)]);
        // Pięć miejsc wystarcza do poziomu 4, więc wielokropek zawsze zastępuje więcej niż jeden.
        assert_eq!(okruszki(4), [Poziom(0), Poziom(1), Poziom(2), Poziom(3), Poziom(4)]);
        assert_eq!(okruszki(5), [Poziom(0), Wielokropek(2), Poziom(3), Poziom(4), Poziom(5)]);
        assert_eq!(okruszki(9), [Poziom(0), Wielokropek(6), Poziom(7), Poziom(8), Poziom(9)]);
    }

    #[test]
    fn palec_trafia_w_kafelek_ktory_widac() {
        let k = Kafle::nowe(20, 1856.0);
        for i in 0..20 {
            let p = k.pole(i);
            assert!(p.x >= ODSTEP && p.x + p.szer <= 1856.0 - ODSTEP && p.szer >= NAJWEZSZY, "{p:?}");
            assert_eq!(k.traf(p.x, p.y), Some(i));
            assert_eq!(k.traf(p.x + p.szer - 1.0, p.y + p.wys - 1.0), Some(i));
            assert_eq!(k.traf(p.x - 5.0, p.y + 5.0), None);
            for przewiniecie in [0.0, 100.0, 300.0, 900.0] {
                let widac = p.y + p.wys > przewiniecie && p.y < przewiniecie + 700.0;
                assert!(!widac || k.widoczne(przewiniecie, 700.0).contains(&i), "{i} {przewiniecie}");
            }
        }
        // Pod ostatnim rzędem zaczynają się zdjęcia.
        assert_eq!(k.pole(19).y + WYSOKOSC, k.wysokosc());
        assert_eq!(k.traf(40.0, k.wysokosc() + ODSTEP + 5.0), None);
        for puste in [Kafle::default(), Kafle::nowe(0, 1856.0)] {
            assert_eq!((puste.wysokosc(), puste.traf(50.0, 50.0)), (0.0, None));
        }
    }
}
