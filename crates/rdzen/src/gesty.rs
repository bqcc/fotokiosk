//! Rozstrzyga, co znaczy ruch palca nad siatką zdjęć.
//!
//! Zasada właściciela zakładu: gdy lista się przewija, dotyk zdjęcia nigdy nie rusza
//! ramki. Gdy lista stoi, ruch po aktywnym zdjęciu przesuwa ramkę. Zdjęcie uaktywnia
//! stuknięcie albo krótkie przytrzymanie, nie samo przesunięcie.
//!
//! Czas podaje wołający, w sekundach, więc całość da się sprawdzić bez ekranu.

use crate::{kadr::Uchwyt, siatka::Narzedzie};
use std::collections::VecDeque;

/// Tyle pikseli palec może drgnąć i nadal jest to stuknięcie (ok. 3 mm na kiosku).
const LUZ: f32 = 12.0;
const LUZ_RAMKI: f32 = 6.0;
const PRZYTRZYMANIE: f64 = 0.35;
/// Tłumienie rozpędu: prędkość spada e razy w ciągu 1/TLUMIENIE sekundy.
const TLUMIENIE: f32 = 2.0;
const NAJSZYBCIEJ: f32 = 9000.0;
/// Poniżej tej prędkości (piksele na sekundę) lista po prostu stoi.
const NAJWOLNIEJ: f32 = 40.0;
const OKNO_PREDKOSCI: f64 = 0.1;
const PALEC_STANAL: f64 = 0.05;

/// Na co trafił palec w chwili dotknięcia. `nr` to miejsce na liście.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cel {
    Tlo,
    /// `ramka` mówi, za co palec złapałby kadr. `None` dla niezaznaczonego.
    Zdjecie { nr: usize, aktywne: bool, ramka: Option<Uchwyt> },
    /// Zdjęcie w trybie zaznaczania, bez kadrowania.
    Zaznaczane(usize),
    /// Przycisk pod aktywnym zdjęciem.
    Przycisk { nr: usize, co: Narzedzie },
    /// Coś, co można tylko stuknąć: folder nad zdjęciami albo odbitka na podglądzie rzeczywistym.
    Kafelek(usize),
    /// „Drukuj wszystkie” przy nazwie grupy zdjęć.
    DrukujWszystkie(usize),
    /// Uchwyt suwaka. Palec trafił tyle pikseli poniżej jego góry.
    Suwak(f32),
    /// Suwak obok uchwytu. Dotknięcie nic nie robi, więc lista nie skacze przez przypadek.
    ObokUchwytu,
    /// Podziałka do obracania zdjęcia.
    Podzialka,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Skutek {
    /// Zmiana przewinięcia listy w pikselach.
    Przewin(f32),
    Stukniecie(Cel),
    /// Przytrzymanie zaznaczonego zdjęcia.
    Uaktywnij(usize),
    /// Przytrzymanie w trybie zaznaczania: od tego zdjęcia zaczyna się zakres.
    PoczatekZakresu(usize),
    /// Ruch ramki w pikselach od poprzedniego zdarzenia.
    Ramka { nr: usize, uchwyt: Uchwyt, dx: f32, dy: f32 },
    /// Uchwyt suwaka przesunięty palcem: gdzie ma być jego góra, w pikselach od góry listy.
    Suwak(f32),
    /// Szczypanie: ile razy zmieniła się odległość palców od poprzedniego zdarzenia
    /// i punkt w połowie drogi między nimi.
    Skala { ile: f32, x: f32, y: f32 },
    /// Podziałka przesunięta w poziomie od poprzedniego zdarzenia.
    Podzialka(f32),
}

type Palec = u32;

#[derive(Default)]
enum Stan {
    #[default]
    Wolny,
    Nacisk { palec: Palec, cel: Cel, x: f32, y: f32, ost: (f32, f32), od: f64 },
    Przewijanie { palec: Palec, y: f32, probki: VecDeque<(f64, f32)> },
    Ramka { palec: Palec, nr: usize, uchwyt: Uchwyt, x: f32, y: f32 },
    Suwak { palec: Palec, chwyt: f32 },
    Podzialka { palec: Palec, x: f32 },
    Szczypanie { a: (Palec, f32, f32), b: (Palec, f32, f32) },
    /// Gest skończony, ale palec jeszcze leży na ekranie.
    CzekaNaPuszczenie { palec: Palec },
}

struct Rozped {
    predkosc: f32,
    od: f64,
    przebyte: f32,
}

#[derive(Default)]
pub struct Gesty {
    stan: Stan,
    rozped: Option<Rozped>,
}

impl Gesty {
    /// Palec dotknął ekranu. `pierwszy`: żaden inny palec go teraz nie dotyka.
    pub fn nacisk(&mut self, palec: Palec, x: f32, y: f32, czas: f64, cel: Cel, pierwszy: bool) {
        if pierwszy {
            // Gdyby system zgubił puszczenie poprzedniego palca, zaczynamy od nowa.
            self.stan = Stan::Wolny;
        }
        let jechala = self.rozped.take().is_some();
        match (&self.stan, cel) {
            (Stan::Wolny, Cel::Suwak(chwyt)) => self.stan = Stan::Suwak { palec, chwyt },
            (Stan::Wolny, Cel::ObokUchwytu) => self.stan = Stan::CzekaNaPuszczenie { palec },
            // Dotyk jadącej listy tylko ją łapie. Nie może stać się stuknięciem ani ruchem ramki.
            (Stan::Wolny, _) if jechala => {
                self.stan = Stan::Przewijanie { palec, y, probki: [(czas, y)].into() };
            }
            (Stan::Wolny, _) => {
                self.stan = Stan::Nacisk { palec, cel, x, y, ost: (x, y), od: czas };
            }
            (&Stan::Nacisk { palec: a, ost, .. }, _) if a != palec => {
                self.stan = Stan::Szczypanie { a: (a, ost.0, ost.1), b: (palec, x, y) };
            }
            // Drugi palec w trakcie przewijania lub kadrowania nic nie znaczy.
            _ => {}
        }
    }

    pub fn ruch(&mut self, p: Palec, x: f32, y: f32, czas: f64) -> Vec<Skutek> {
        let mut skutki = self.tik(czas);
        match &mut self.stan {
            Stan::Nacisk { palec, cel, x: x0, y: y0, ost, .. } if *palec == p => {
                *ost = (x, y);
                let (dx, dy) = (x - *x0, y - *y0);
                let droga = dx.hypot(dy);
                match *cel {
                    Cel::Zdjecie { nr, aktywne: true, ramka: Some(uchwyt) } => {
                        if droga > LUZ_RAMKI {
                            self.stan = Stan::Ramka { palec: p, nr, uchwyt, x, y };
                            skutki.push(Skutek::Ramka { nr, uchwyt, dx, dy });
                        }
                    }
                    Cel::Podzialka => {
                        // Próg się nie liczy do obrotu, żeby zdjęcie nie skoczyło na początku.
                        if droga > LUZ_RAMKI {
                            self.stan = Stan::Podzialka { palec: p, x };
                        }
                    }
                    _ if droga > LUZ => {
                        skutki.push(Skutek::Przewin(-dy));
                        self.stan = Stan::Przewijanie { palec: p, y, probki: [(czas, y)].into() };
                    }
                    _ => {}
                }
            }
            Stan::Przewijanie { palec, y: poprzednio, probki } if *palec == p => {
                if y != *poprzednio {
                    skutki.push(Skutek::Przewin(*poprzednio - y));
                    *poprzednio = y;
                    probki.push_back((czas, y));
                    while probki.len() > 2 && czas - probki[0].0 > OKNO_PREDKOSCI {
                        probki.pop_front();
                    }
                }
            }
            Stan::Ramka { palec, nr, uchwyt, x: px, y: py } if *palec == p => {
                let (dx, dy) = (x - *px, y - *py);
                if (dx, dy) != (0.0, 0.0) {
                    skutki.push(Skutek::Ramka { nr: *nr, uchwyt: *uchwyt, dx, dy });
                    (*px, *py) = (x, y);
                }
            }
            Stan::Suwak { palec, chwyt } if *palec == p => skutki.push(Skutek::Suwak(y - *chwyt)),
            Stan::Podzialka { palec, x: poprzednio } if *palec == p => {
                if x != *poprzednio {
                    skutki.push(Skutek::Podzialka(x - *poprzednio));
                    *poprzednio = x;
                }
            }
            Stan::Szczypanie { a, b } if a.0 == p || b.0 == p => {
                let odleglosc = |a: &(Palec, f32, f32), b: &(Palec, f32, f32)| {
                    (a.1 - b.1).hypot(a.2 - b.2).max(20.0)
                };
                let przed = odleglosc(a, b);
                if a.0 == p {
                    *a = (p, x, y);
                } else {
                    *b = (p, x, y);
                }
                let ile = odleglosc(a, b) / przed;
                skutki.push(Skutek::Skala { ile, x: (a.1 + b.1) / 2.0, y: (a.2 + b.2) / 2.0 });
            }
            _ => {}
        }
        skutki
    }

    pub fn puszczenie(&mut self, p: Palec, x: f32, y: f32, czas: f64) -> Vec<Skutek> {
        let mut skutki = self.ruch(p, x, y, czas);
        match &self.stan {
            Stan::Nacisk { palec, cel, .. } if *palec == p => {
                skutki.push(Skutek::Stukniecie(*cel));
                self.stan = Stan::Wolny;
            }
            Stan::Przewijanie { palec, probki, .. } if *palec == p => {
                let (pierwsza, ostatnia) = (probki[0], probki[probki.len() - 1]);
                let trwalo = ostatnia.0 - pierwsza.0;
                if czas - ostatnia.0 <= PALEC_STANAL && trwalo > 0.001 {
                    let predkosc = (pierwsza.1 - ostatnia.1) / trwalo as f32;
                    if predkosc.abs() > NAJWOLNIEJ {
                        let predkosc = predkosc.clamp(-NAJSZYBCIEJ, NAJSZYBCIEJ);
                        self.rozped = Some(Rozped { predkosc, od: czas, przebyte: 0.0 });
                    }
                }
                self.stan = Stan::Wolny;
            }
            _ => self.zapomnij(p),
        }
        skutki
    }

    /// System odebrał palec (np. dłoń na ekranie). Bez stuknięcia i bez rozpędu.
    pub fn anulowanie(&mut self, p: Palec) {
        match self.stan {
            Stan::Nacisk { palec, .. } | Stan::Przewijanie { palec, .. } if palec == p => {
                self.stan = Stan::Wolny;
            }
            _ => self.zapomnij(p),
        }
    }

    fn zapomnij(&mut self, p: Palec) {
        match self.stan {
            Stan::Ramka { palec, .. }
            | Stan::Suwak { palec, .. }
            | Stan::Podzialka { palec, .. }
            | Stan::CzekaNaPuszczenie { palec }
                if palec == p =>
            {
                self.stan = Stan::Wolny;
            }
            Stan::Szczypanie { a, b } if a.0 == p || b.0 == p => {
                let zostal = if a.0 == p { b.0 } else { a.0 };
                self.stan = Stan::CzekaNaPuszczenie { palec: zostal };
            }
            _ => {}
        }
    }

    /// Upływ czasu: rozpęd listy i przytrzymanie palca. Wołać co klatkę, gdy [`Self::trwa`].
    pub fn tik(&mut self, czas: f64) -> Vec<Skutek> {
        let mut skutki = Vec::new();
        if let Some(r) = &mut self.rozped {
            let zanik = (-TLUMIENIE * (czas - r.od).max(0.0) as f32).exp();
            let droga = r.predkosc / TLUMIENIE * (1.0 - zanik);
            skutki.push(Skutek::Przewin(droga - r.przebyte));
            r.przebyte = droga;
            if (r.predkosc * zanik).abs() < NAJWOLNIEJ {
                self.rozped = None;
            }
        }
        if let Stan::Nacisk {
            palec,
            cel: Cel::Zdjecie { nr, aktywne: false, ramka: Some(uchwyt) },
            ost: (x, y),
            od,
            ..
        } = self.stan
            && czas - od >= PRZYTRZYMANIE
        {
            self.stan = Stan::Ramka { palec, nr, uchwyt, x, y };
            skutki.push(Skutek::Uaktywnij(nr));
        }
        if let Stan::Nacisk { palec, cel: Cel::Zaznaczane(nr), od, .. } = self.stan
            && czas - od >= PRZYTRZYMANIE
        {
            // Puszczenie nie może już odznaczyć tego zdjęcia.
            self.stan = Stan::CzekaNaPuszczenie { palec };
            skutki.push(Skutek::PoczatekZakresu(nr));
        }
        skutki
    }

    /// Czy trzeba wołać [`Self::tik`] w następnej klatce.
    pub fn trwa(&self) -> bool {
        self.rozped.is_some()
            || matches!(
                self.stan,
                Stan::Nacisk { cel: Cel::Zdjecie { aktywne: false, ramka: Some(_), .. } | Cel::Zaznaczane(_), .. }
            )
    }

    /// Lista jedzie, pod palcem albo rozpędem.
    pub fn przewija(&self) -> bool {
        self.rozped.is_some() || matches!(self.stan, Stan::Przewijanie { .. } | Stan::Suwak { .. })
    }

    /// Palec jest na liście albo lista jeszcze jedzie.
    pub fn zajete(&self) -> bool {
        self.rozped.is_some() || !matches!(self.stan, Stan::Wolny)
    }

    /// Palec trzyma zdjęcie albo jego ramkę, więc nic nie może się pod nim przesunąć.
    pub fn trzyma(&self) -> bool {
        matches!(self.stan, Stan::Nacisk { .. } | Stan::Ramka { .. })
    }

    /// Na czym leży palec, który jeszcze nie przewija ani nie kadruje.
    pub fn nacisniety(&self) -> Option<Cel> {
        match self.stan {
            Stan::Nacisk { cel, .. } => Some(cel),
            _ => None,
        }
    }

    /// Numer zdjęcia, którego ramkę właśnie trzyma palec.
    pub fn kadrowane(&self) -> Option<usize> {
        match self.stan {
            Stan::Ramka { nr, .. } => Some(nr),
            _ => None,
        }
    }

    /// Palec przesuwa podziałkę.
    pub fn obraca(&self) -> bool {
        matches!(self.stan, Stan::Podzialka { .. })
    }

    /// Lista dojechała do końca.
    pub fn zatrzymaj_rozped(&mut self) {
        self.rozped = None;
    }
}

#[cfg(test)]
mod testy {
    use super::*;

    const NIEZAZNACZONE: Cel = Cel::Zdjecie { nr: 3, aktywne: false, ramka: None };
    const ZAZNACZONE: Cel = Cel::Zdjecie { nr: 3, aktywne: false, ramka: Some(Uchwyt::Srodek) };
    const AKTYWNE: Cel = Cel::Zdjecie { nr: 3, aktywne: true, ramka: Some(Uchwyt::Srodek) };

    fn przewiniecie(skutki: &[Skutek]) -> f32 {
        skutki.iter().map(|s| if let Skutek::Przewin(d) = s { *d } else { 0.0 }).sum()
    }

    fn sa_tylko_przewijaniem(skutki: &[Skutek]) -> bool {
        skutki.iter().all(|s| matches!(s, Skutek::Przewin(_)))
    }

    /// Szybki ruch w górę zakończony rozpędem. Zwraca czas puszczenia.
    fn machniecie(g: &mut Gesty, cel: Cel) -> f64 {
        g.nacisk(1, 100.0, 800.0, 0.0, cel, true);
        for i in 1..=10 {
            g.ruch(1, 100.0, 800.0 - 30.0 * i as f32, i as f64 * 0.01);
        }
        g.puszczenie(1, 100.0, 500.0, 0.105);
        assert!(g.przewija());
        0.105
    }

    #[test]
    fn stukniecie_mimo_drgniecia_palca() {
        let mut g = Gesty::default();
        g.nacisk(1, 100.0, 100.0, 0.0, NIEZAZNACZONE, true);
        assert_eq!(g.nacisniety(), Some(NIEZAZNACZONE));
        assert!(g.ruch(1, 105.0, 94.0, 0.05).is_empty());
        assert_eq!(g.puszczenie(1, 105.0, 94.0, 0.1), [Skutek::Stukniecie(NIEZAZNACZONE)]);
        assert!(!g.trwa());
        assert_eq!(g.nacisniety(), None);
    }

    #[test]
    fn dlugie_stukniecie_w_niezaznaczone_tez_zaznacza() {
        let mut g = Gesty::default();
        g.nacisk(1, 100.0, 100.0, 0.0, NIEZAZNACZONE, true);
        assert!(g.tik(1.0).is_empty());
        assert_eq!(g.puszczenie(1, 100.0, 100.0, 1.2), [Skutek::Stukniecie(NIEZAZNACZONE)]);
    }

    #[test]
    fn ruch_po_nieaktywnym_zdjeciu_przewija_bez_straty_drogi() {
        for cel in [Cel::Tlo, NIEZAZNACZONE, ZAZNACZONE, Cel::Przycisk { nr: 3, co: Narzedzie::Wiecej }] {
            let mut g = Gesty::default();
            g.nacisk(1, 100.0, 500.0, 0.0, cel, true);
            let mut s = Vec::new();
            for i in 1..=20 {
                s.extend(g.ruch(1, 100.0, 500.0 - 5.0 * i as f32, i as f64 * 0.01));
            }
            assert!(sa_tylko_przewijaniem(&s), "{cel:?}");
            assert!((przewiniecie(&s) - 100.0).abs() < 1e-3);
            // Palec stanął przed puszczeniem, więc lista nie odjeżdża.
            assert!(g.puszczenie(1, 100.0, 400.0, 0.5).is_empty());
            assert!(!g.trwa());
        }
    }

    #[test]
    fn ruch_po_aktywnym_przesuwa_ramke_gdy_lista_stoi() {
        let mut g = Gesty::default();
        g.nacisk(1, 100.0, 100.0, 0.0, AKTYWNE, true);
        let mut droga = 0.0;
        for i in 1..=10 {
            for s in g.ruch(1, 100.0, 100.0 + 4.0 * i as f32, i as f64 * 0.01) {
                let Skutek::Ramka { nr: 3, dy, .. } = s else { panic!("{s:?}") };
                droga += dy;
            }
        }
        assert_eq!(droga, 40.0);
        assert_eq!(g.kadrowane(), Some(3));
        assert!(g.puszczenie(1, 100.0, 140.0, 0.11).is_empty());
        assert!(!g.trwa());
    }

    #[test]
    fn dotyk_jadacej_listy_nie_rusza_ramki_nawet_aktywnego_zdjecia() {
        let mut g = Gesty::default();
        let t = machniecie(&mut g, Cel::Tlo);
        assert!(przewiniecie(&g.tik(t + 0.1)) > 100.0);
        // Dotknięcie zatrzymuje listę, a ruch tym samym palcem dalej przewija.
        g.nacisk(2, 100.0, 300.0, t + 0.2, AKTYWNE, true);
        assert!(g.tik(t + 0.9).is_empty());
        let s = g.ruch(2, 100.0, 340.0, t + 1.0);
        assert_eq!(s, [Skutek::Przewin(-40.0)]);
        assert!(g.puszczenie(2, 100.0, 340.0, t + 2.0).is_empty());
        // Dopiero następne dotknięcie, przy stojącej liście, przesuwa ramkę.
        g.nacisk(3, 100.0, 300.0, t + 3.0, AKTYWNE, true);
        assert!(matches!(g.ruch(3, 100.0, 340.0, t + 3.1)[..], [Skutek::Ramka { dy: 40.0, .. }]));
    }

    #[test]
    fn zatrzymanie_listy_palcem_nie_zaznacza() {
        let mut g = Gesty::default();
        let t = machniecie(&mut g, NIEZAZNACZONE);
        g.nacisk(2, 100.0, 300.0, t + 0.2, NIEZAZNACZONE, true);
        assert!(g.puszczenie(2, 100.0, 300.0, t + 0.3).is_empty());
        assert!(!g.trwa());
    }

    #[test]
    fn drugi_palec_w_trakcie_przewijania_nic_nie_zmienia() {
        let mut g = Gesty::default();
        g.nacisk(1, 100.0, 500.0, 0.0, Cel::Tlo, true);
        g.ruch(1, 100.0, 450.0, 0.01);
        g.nacisk(2, 700.0, 300.0, 0.02, AKTYWNE, false);
        assert!(g.ruch(2, 700.0, 380.0, 0.03).is_empty());
        assert!(g.puszczenie(2, 700.0, 380.0, 0.04).is_empty());
        assert_eq!(g.ruch(1, 100.0, 440.0, 0.05), [Skutek::Przewin(10.0)]);
    }

    #[test]
    fn przytrzymanie_uaktywnia_i_od_razu_przesuwa_ramke() {
        let mut g = Gesty::default();
        g.nacisk(1, 100.0, 100.0, 0.0, ZAZNACZONE, true);
        assert!(g.trwa());
        assert!(g.tik(0.2).is_empty());
        assert_eq!(g.tik(0.36), [Skutek::Uaktywnij(3)]);
        assert!(matches!(g.ruch(1, 100.0, 103.0, 0.4)[..], [Skutek::Ramka { dy: 3.0, .. }]));
        assert!(g.puszczenie(1, 100.0, 103.0, 0.5).is_empty());
    }

    #[test]
    fn tryb_zaznaczania() {
        const CEL: Cel = Cel::Zaznaczane(3);
        let mut g = Gesty::default();
        g.nacisk(1, 100.0, 100.0, 0.0, CEL, true);
        assert_eq!(g.puszczenie(1, 105.0, 100.0, 0.1), [Skutek::Stukniecie(CEL)]);
        // Przytrzymanie zaczyna zakres, a puszczenie nie jest już stuknięciem.
        g.nacisk(1, 100.0, 100.0, 1.0, CEL, true);
        assert!(g.trwa() && g.tik(1.2).is_empty());
        assert_eq!(g.tik(1.36), [Skutek::PoczatekZakresu(3)]);
        assert!(g.ruch(1, 100.0, 300.0, 1.5).is_empty());
        assert!(g.puszczenie(1, 100.0, 300.0, 1.6).is_empty() && !g.trwa());
        // Ruch przewija jak zawsze.
        g.nacisk(1, 100.0, 100.0, 2.0, CEL, true);
        assert_eq!(g.ruch(1, 100.0, 60.0, 2.1), [Skutek::Przewin(40.0)]);
    }

    #[test]
    fn rozped_zwalnia_i_konczy_sie_niezaleznie_od_liczby_klatek() {
        let droga = |klatka: f64| {
            let mut g = Gesty::default();
            let mut t = machniecie(&mut g, Cel::Tlo);
            let mut razem = 0.0;
            while g.trwa() {
                t += klatka;
                razem += przewiniecie(&g.tik(t));
                assert!(t < 10.0);
            }
            razem
        };
        let (szybko, wolno) = (droga(1.0 / 144.0), droga(1.0 / 20.0));
        assert!(szybko > 1000.0);
        assert!((szybko - wolno).abs() < 5.0, "{szybko} {wolno}");
    }

    #[test]
    fn szczypanie_i_powrot_do_normy() {
        let mut g = Gesty::default();
        g.nacisk(1, 100.0, 100.0, 0.0, AKTYWNE, true);
        g.nacisk(2, 200.0, 100.0, 0.05, Cel::Tlo, false);
        assert_eq!(g.ruch(2, 300.0, 100.0, 0.1), [Skutek::Skala { ile: 2.0, x: 200.0, y: 100.0 }]);
        let po = g.puszczenie(1, 100.0, 100.0, 0.2);
        assert!(po.iter().all(|s| matches!(s, Skutek::Skala { ile: 1.0, .. })));
        // Palec, który został, nie zaczyna przewijać ani kadrować.
        assert!(g.ruch(2, 300.0, 400.0, 0.3).is_empty());
        assert!(g.puszczenie(2, 300.0, 400.0, 0.4).is_empty());
        g.nacisk(3, 100.0, 100.0, 1.0, NIEZAZNACZONE, true);
        assert_eq!(g.puszczenie(3, 100.0, 100.0, 1.1), [Skutek::Stukniecie(NIEZAZNACZONE)]);
    }

    #[test]
    fn zgubione_puszczenie_i_anulowanie_nie_blokuja_ekranu() {
        let mut g = Gesty::default();
        g.nacisk(1, 100.0, 100.0, 0.0, AKTYWNE, true);
        g.ruch(1, 100.0, 200.0, 0.1);
        g.nacisk(2, 100.0, 100.0, 5.0, NIEZAZNACZONE, true);
        assert_eq!(g.puszczenie(2, 100.0, 100.0, 5.1), [Skutek::Stukniecie(NIEZAZNACZONE)]);
        g.nacisk(4, 100.0, 100.0, 6.0, NIEZAZNACZONE, true);
        g.anulowanie(4);
        assert!(g.puszczenie(4, 100.0, 100.0, 6.1).is_empty());
    }

    #[test]
    fn podzialka_idzie_za_palcem_bez_rozpedu() {
        let mut g = Gesty::default();
        g.nacisk(1, 500.0, 800.0, 0.0, Cel::Podzialka, true);
        assert!(g.ruch(1, 503.0, 800.0, 0.01).is_empty() && !g.obraca());
        assert!(g.ruch(1, 510.0, 802.0, 0.02).is_empty() && g.obraca());
        assert_eq!(g.ruch(1, 540.0, 700.0, 0.03), [Skutek::Podzialka(30.0)]);
        assert_eq!(g.puszczenie(1, 535.0, 700.0, 0.04), [Skutek::Podzialka(-5.0)]);
        assert!(!g.trwa() && !g.obraca() && !g.przewija());
    }

    #[test]
    fn suwak_rusza_tylko_uchwyt_i_tylko_przesuniety() {
        let mut g = Gesty::default();
        let t = machniecie(&mut g, Cel::Tlo);
        // Złapany w trakcie rozpędu, 30 pikseli poniżej swojej góry. Samo dotknięcie nic nie rusza.
        g.nacisk(2, 1900.0, 300.0, t + 0.1, Cel::Suwak(30.0), true);
        assert!(g.przewija() && g.tik(t + 0.15).is_empty());
        assert_eq!(g.ruch(2, 1900.0, 320.0, t + 0.2), [Skutek::Suwak(290.0)]);
        assert!(!g.puszczenie(2, 1900.0, 320.0, t + 0.3).iter().any(|s| matches!(s, Skutek::Stukniecie(_))));
        assert!(!g.trwa());

        // Obok uchwytu nie działa ani stuknięcie, ani przeciągnięcie.
        g.nacisk(3, 1900.0, 900.0, t + 1.0, Cel::ObokUchwytu, true);
        assert!(g.ruch(3, 1900.0, 500.0, t + 1.1).is_empty() && !g.przewija());
        assert!(g.puszczenie(3, 1900.0, 500.0, t + 1.2).is_empty() && !g.zajete());
    }
}
