//! Układ zdjęć na ekranie. Każde zdjęcie zajmuje podobną powierzchnię, więc pionowe jest
//! wyższe od poziomego, a nie zmniejszone do jego wysokości. Równych rzędów nie ma: kolejne
//! zdjęcie trafia zawsze w najwyższe wolne miejsce, także pod niższe zdjęcie obok wyższego.
//! Dzięki temu kolejność z góry na dół zgadza się z kolejnością na liście.
//!
//! Lista jest podzielona na krótkie odcinki układane osobno. Poznanie proporcji jednego
//! zdjęcia zmienia tylko jego okolicę, a nie wszystko do końca listy.

use crate::{Prostokat, kadr::{Kadr, Uchwyt}};
use std::{
    ops::{Range, RangeInclusive},
    thread,
};

/// Między zdjęciami. Na kiosku 28 pikseli to 8 mm: palec trafia w jedno zdjęcie, a oko widzi,
/// do którego należą przyciski.
pub const ODSTEP: f32 = 28.0;
/// Pasek pod zdjęciem. Cała jego wysokość reaguje na palec: na kiosku 68 pikseli to 1,8 cm.
const PASEK: f32 = 68.0;
/// Średnica narysowanych przycisków − i +.
pub const PRZYCISK: f32 = 56.0;
/// Od zdjęcia do przycisków. Mieści się tu obwódka zaznaczonego zdjęcia.
const NAD_PRZYCISKIEM: f32 = 10.0;
/// Na szerokim zdjęciu przyciski zostają blisko siebie, pośrodku.
const NAJSZERSZY_PASEK: f32 = 300.0;
/// Tyle miejsca zajmują oba przyciski i liczba między nimi.
const NAJWEZSZE_POLE: f32 = 168.0;
/// O tyle bok zdjęcia może odbiegać od zamierzonego, żeby wypełnić szerokość ekranu.
const TOLERANCJA: RangeInclusive<f32> = 0.92..=1.18;
/// Ile kosztuje zmiana wielkości zdjęcia w porównaniu z pustym miejscem.
const WAGA_WIELKOSCI: f32 = 1.0;
/// Ile najlepszych układów sprawdzamy równolegle.
const WARIANTY: usize = 12;
/// Na tyle zdjęć naprzód szukamy takich, które razem wypełnią wolne miejsce.
const NAPRZOD: usize = 8;
/// Narysowany róg ramki. Na kiosku 44 piksele to 1,2 cm.
const ROG: f32 = 44.0;
/// Palec łapie róg także tyle poza narysowanym.
const ZAPAS_ROGU: f32 = 16.0;
/// Taką część krótszego boku ramki może zająć jeden róg. Reszta służy do przesuwania.
const NAJWIEKSZY_ROG: f32 = 0.38;
/// Róg łapie też tuż obok zdjęcia, bo tam zwykle leży krawędź ramki, a palec celuje w sam
/// jej wierzchołek. Sięga do sąsiedniego zdjęcia, ale nic mu nie zabiera.
const ROG_POZA_ZDJECIEM: f32 = ODSTEP;

/// Tyle zdjęć na każdy stopień wielkości ma odcinek układany osobno.
const ODCINEK: usize = 20;
/// Od tylu zmienionych odcinków opłaca się układać je w kilku wątkach.
const DUZO_ODCINKOW: usize = 4;

/// Zanim poznamy wymiary zdjęcia, zakładamy najczęstsze.
pub const NIEZNANA_PROPORCJA: f32 = 4.0 / 3.0;

/// Wielkość podglądów: ile poziomych zdjęć 4:3 mieści się obok siebie. Pionowych wchodzi więcej.
pub const WIELKOSCI: RangeInclusive<usize> = 1..=7;
/// Od tej wielkości zaczyna każdy klient.
pub const WIELKOSC_NA_START: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Czesc {
    Pole,
    Minus,
    Plus,
    /// Środek paska, między przyciskami.
    Liczba,
}

#[derive(Clone, Debug, Default)]
pub struct Siatka {
    /// Dla czego powstał ten układ: proporcje, szerokość, wysokość okna i wielkość.
    proporcje: Vec<f32>,
    dla: (f32, f32, usize),
    /// Górne krawędzie nigdy nie maleją, więc widoczne zdjęcia da się znaleźć bez
    /// przeglądania całej listy.
    pola: Vec<Prostokat>,
    /// Najniższy dół (razem z paskiem) wśród zdjęć od początku listy do tego.
    dol: Vec<f32>,
    wysokosc: f32,
}

/// Miejsce na liście, do którego można wrócić po zmianie układu.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kotwica {
    nr: usize,
    /// Część zdjęcia z paskiem, która wyszła nad górną krawędź.
    ulamek: f32,
}

impl Siatka {
    pub fn nowa(proporcje: &[f32], szerokosc: f32, wysokosc_okna: f32, wielkosc: usize) -> Self {
        Self::default().odswiezona(proporcje, szerokosc, wysokosc_okna, wielkosc, 0.0)
    }

    /// Układ dla podanych proporcji (szerokość / wysokość), w kolejności na ekranie.
    /// Odcinki, w których nic się nie zmieniło, przepisuje bez liczenia od nowa.
    /// `nad`: tyle miejsca nad pierwszym zdjęciem zajmują foldery.
    pub fn odswiezona(
        &self,
        proporcje: &[f32],
        szerokosc: f32,
        wysokosc_okna: f32,
        wielkosc: usize,
        nad: f32,
    ) -> Self {
        let wielkosc = wielkosc.clamp(*WIELKOSCI.start(), *WIELKOSCI.end());
        let w = Wymiary::nowe(szerokosc, wysokosc_okna, wielkosc);
        let ile = proporcje.len();
        let mut s = Self {
            proporcje: proporcje.to_vec(),
            dla: (szerokosc, wysokosc_okna, wielkosc),
            pola: Vec::with_capacity(ile),
            dol: Vec::with_capacity(ile),
            wysokosc: ODSTEP + nad,
        };
        if wielkosc == 1 {
            for &p in proporcje {
                let (szer, wys) = w.najwieksze(p);
                let x = ODSTEP + ((w.szerokosc - szer) / 2.0).round();
                s.dodaj(Prostokat { x, y: s.wysokosc, szer, wys });
            }
            return s;
        }
        let dlugosc = ODCINEK * wielkosc;
        let mut odcinki: Vec<_> = proporcje
            .chunks(dlugosc)
            .enumerate()
            .map(|(nr, odcinek)| {
                let zakres = nr * dlugosc..nr * dlugosc + odcinek.len();
                let ostatni = zakres.end == ile;
                let bez_zmian = self.dla == s.dla
                    && self.proporcje.get(zakres.clone()) == Some(odcinek)
                    && ostatni == (zakres.end == self.ile());
                Odcinek { proporcje: odcinek, zakres, ostatni, bez_zmian, nowe: Vec::new() }
            })
            .collect();
        policz_zmienione(&mut odcinki, &w);
        for odcinek in odcinki {
            let gora = s.wysokosc;
            if odcinek.bez_zmian {
                // Pierwsze zdjęcie odcinka zawsze leży na jego górnej krawędzi.
                let stara_gora = self.pola[odcinek.zakres.start].y;
                let stare = &self.pola[odcinek.zakres];
                stare.iter().for_each(|p| s.dodaj(Prostokat { y: p.y - stara_gora + gora, ..*p }));
            } else {
                odcinek.nowe.iter().for_each(|p| s.dodaj(Prostokat { x: p.x + ODSTEP, y: p.y + gora, ..*p }));
            }
        }
        s
    }

    /// Czy oba układy wyglądają na ekranie tak samo.
    pub fn wyglada_jak(&self, inna: &Self) -> bool {
        self.pola == inna.pola
    }

    fn dodaj(&mut self, pole: Prostokat) {
        let dol = (pole.y + pole.wys + PASEK).max(self.dol.last().copied().unwrap_or(0.0));
        self.pola.push(pole);
        self.dol.push(dol);
        self.wysokosc = dol + ODSTEP;
    }

    pub fn ile(&self) -> usize {
        self.pola.len()
    }

    pub fn wysokosc(&self) -> f32 {
        self.wysokosc
    }

    pub fn najdalej(&self, wysokosc_okna: f32) -> f32 {
        (self.wysokosc() - wysokosc_okna).max(0.0)
    }

    /// Zakres, w którym są wszystkie widoczne zdjęcia. Może zawierać kilka, które już wyszły
    /// nad górną krawędź; dokładnie odpowiada [`Siatka::widac`].
    pub fn widoczne(&self, przewiniecie: f32, wysokosc_okna: f32) -> Range<usize> {
        let od = self.dol.partition_point(|&d| d <= przewiniecie);
        let do_ = self.pola.partition_point(|p| p.y < przewiniecie + wysokosc_okna);
        od..do_.max(od)
    }

    pub fn widac(&self, i: usize, przewiniecie: f32, wysokosc_okna: f32) -> bool {
        let p = self.pola[i];
        p.y + p.wys + PASEK > przewiniecie && p.y < przewiniecie + wysokosc_okna
    }

    /// Pole na zdjęcie, we współrzędnych całej listy.
    pub fn pole(&self, i: usize) -> Prostokat {
        self.pola[i]
    }

    pub fn pasek(&self, i: usize) -> Prostokat {
        let pole = self.pole(i);
        let szer = pole.szer.min(NAJSZERSZY_PASEK);
        let x = pole.x + ((pole.szer - szer) / 2.0).round();
        Prostokat { x, y: pole.y + pole.wys, szer, wys: PASEK }
    }

    /// Miejsce na przyciski i liczbę sztuk, narysowane na pasku. − i + to jego końce.
    pub fn przyciski(&self, i: usize) -> Prostokat {
        let pasek = self.pasek(i);
        Prostokat { y: pasek.y + NAD_PRZYCISKIEM, wys: PRZYCISK, ..pasek }
    }

    pub fn traf(&self, x: f32, y: f32) -> Option<(usize, Czesc)> {
        // Zakres kończy się na zdjęciach zaczynających się nad palcem albo tuż pod nim.
        self.widoczne(y, 1.0).find_map(|i| {
            if self.pole(i).zawiera(x, y) {
                return Some((i, Czesc::Pole));
            }
            let pasek = self.pasek(i);
            pasek.zawiera(x, y).then(|| {
                let czesc = match x - pasek.x {
                    dx if dx < PASEK => Czesc::Minus,
                    dx if dx >= pasek.szer - PASEK => Czesc::Plus,
                    _ => Czesc::Liczba,
                };
                (i, czesc)
            })
        })
    }

    /// Róg ramki aktywnego zdjęcia `i` pod palcem. Sprawdzać przed `traf`, bo róg wystaje poza
    /// zdjęcie. Przyciski pod zdjęciem mają pierwszeństwo.
    pub fn rog(&self, i: usize, obraz: Prostokat, kadr: Kadr, x: f32, y: f32) -> Option<Uchwyt> {
        let rog = uchwyt(obraz, kadr, x, y).filter(|u| matches!(u, Uchwyt::Rog { .. }));
        rog.filter(|_| !self.przyciski(i).zawiera(x, y))
    }

    /// Zapamiętuje, co jest na górze ekranu.
    pub fn kotwica(&self, przewiniecie: f32) -> Option<Kotwica> {
        let nr = self.widoczne(przewiniecie, 1.0).start;
        (przewiniecie > 0.0 && nr < self.ile()).then(|| {
            let p = self.pole(nr);
            Kotwica { nr, ulamek: (przewiniecie - p.y) / (p.wys + PASEK) }
        })
    }

    /// Przewinięcie, przy którym to samo zdjęcie jest znowu na górze.
    pub fn przewiniecie_do(&self, k: Kotwica) -> f32 {
        if k.nr >= self.ile() {
            return self.wysokosc;
        }
        let p = self.pole(k.nr);
        p.y + k.ulamek * (p.wys + PASEK)
    }

    /// Przewinięcie, przy którym zdjęcie `i` zaczyna się w odległości `gora` od początku
    /// ekranu, ale w całości się na nim mieści.
    pub fn przewiniecie_z_calym(&self, i: usize, gora: f32, wysokosc_okna: f32) -> f32 {
        let p = self.pole(i);
        let najnizej = (wysokosc_okna - p.wys - PASEK).max(ODSTEP);
        p.y - gora.clamp(ODSTEP, najnizej)
    }
}

struct Wymiary {
    /// Miejsce na zdjęcia i odstępy między nimi.
    szerokosc: f32,
    /// Najwyższe zdjęcie, które razem z przyciskami mieści się na ekranie.
    najwyzsze: f32,
    /// Powierzchnia każdego zdjęcia.
    pole: f32,
}

impl Wymiary {
    fn nowe(szerokosc: f32, wysokosc_okna: f32, wielkosc: usize) -> Self {
        let szerokosc = (szerokosc - 2.0 * ODSTEP).max(NAJWEZSZE_POLE).floor();
        let n = wielkosc as f32;
        let poziome = (szerokosc - ODSTEP * (n - 1.0)) / n;
        Self {
            szerokosc,
            najwyzsze: (wysokosc_okna - PASEK - 2.0 * ODSTEP).max(100.0).floor(),
            pole: poziome * poziome / NIEZNANA_PROPORCJA,
        }
    }

    /// Największe pole mieszczące się na ekranie, w całych pikselach.
    fn najwieksze(&self, proporcja: f32) -> (f32, f32) {
        let p = proporcja_pola(proporcja);
        let szer = (self.najwyzsze * p).min(self.szerokosc);
        (szer.max(NAJWEZSZE_POLE).round(), (szer / p).round())
    }

    fn zamierzone(&self, proporcja: f32) -> Zamierzone {
        let p = proporcja_pola(proporcja);
        let zdjecie = (self.pole * p).sqrt().min(self.najwyzsze * p).min(self.szerokosc);
        // Zdjęcie węższe niż przyciski dostaje pole szersze od siebie.
        let (szer, wys) = (zdjecie.max(NAJWEZSZE_POLE), zdjecie / p);
        Zamierzone { szer, wys, najszersze: (szer * self.najwyzsze / wys).min(self.szerokosc).round() }
    }
}

/// Pole na zdjęcie, zanim dopasuje się do wolnego miejsca.
struct Zamierzone {
    szer: f32,
    wys: f32,
    /// Szersze nie zmieściłoby się na ekranie.
    najszersze: f32,
}

fn proporcja_pola(proporcja: f32) -> f32 {
    proporcja.clamp(0.05, 8.0)
}

/// Część listy układana niezależnie od reszty.
struct Odcinek<'a> {
    proporcje: &'a [f32],
    zakres: Range<usize>,
    ostatni: bool,
    /// Wystarczy przepisać go z poprzedniego układu.
    bez_zmian: bool,
    nowe: Vec<Prostokat>,
}

/// Zmiana wielkości zdjęć układa całą listę. Przy 5000 zdjęć w jednym wątku gubiłoby to
/// kilka klatek, a odcinki od siebie nie zależą, więc dzielą się nimi wszystkie rdzenie.
fn policz_zmienione(odcinki: &mut [Odcinek], w: &Wymiary) {
    let policz = |o: &mut Odcinek| o.nowe = uloz(o.proporcje, w, o.ostatni);
    let mut zmienione: Vec<_> = odcinki.iter_mut().filter(|o| !o.bez_zmian).collect();
    if zmienione.len() < DUZO_ODCINKOW {
        zmienione.into_iter().for_each(policz);
        return;
    }
    let watki = thread::available_parallelism().map_or(4, |n| n.get());
    let na_watek = zmienione.len().div_ceil(watki);
    thread::scope(|s| {
        for grupa in zmienione.chunks_mut(na_watek) {
            s.spawn(move || grupa.iter_mut().for_each(|o| policz(o)));
        }
    });
}

/// Odcinek dolnej krawędzi ułożonych już zdjęć: od `x` na szerokość `szer` wolne jest
/// wszystko poniżej `y`. Szerokość obejmuje odstęp po prawej.
#[derive(Clone, Copy, PartialEq)]
struct Prog {
    x: f32,
    szer: f32,
    y: f32,
}

/// Jeden ze sprawdzanych układów.
struct Wariant {
    koszt: f32,
    progi: Vec<Prog>,
    /// Ostatnie zdjęcie tego układu na wspólnej liście kroków.
    krok: usize,
}

/// Możliwe miejsce następnego zdjęcia: na progu `nr` wariantu `z`.
struct Miejsce {
    koszt: f32,
    z: usize,
    nr: usize,
    pole: Prostokat,
}

/// Układa zdjęcia od współrzędnych (0, 0), w całych pikselach. Prowadzi równolegle kilka
/// najlepszych układów, bo wybór dobry dla jednego zdjęcia bywa zły dla następnych.
fn uloz(zdjecia: &[f32], w: &Wymiary, ostatni_odcinek: bool) -> Vec<Prostokat> {
    let zamierzone: Vec<_> = zdjecia.iter().map(|&p| w.zamierzone(p)).collect();
    // Każdy krok pamięta poprzedni, więc warianty nie kopiują całych układów.
    let mut kroki = vec![(0, Prostokat::default())];
    let caly = Prog { x: 0.0, szer: w.szerokosc + ODSTEP, y: 0.0 };
    let mut warianty = vec![Wariant { koszt: 0.0, progi: vec![caly], krok: 0 }];
    let mut miejsca: Vec<Miejsce> = Vec::new();
    for (i, zdjecie) in zamierzone.iter().enumerate() {
        miejsca.clear();
        // Droższe możliwości nie mają szans wejść do najlepszych, więc szybko odpadają.
        let mut granica = f32::INFINITY;
        let mut z = 0;
        while z < warianty.len() {
            let nr = najwyzszy_prog(&warianty[z].progi);
            let prog = warianty[z].progi[nr];
            for szer in szerokosci(prog.szer, &zamierzone[i..]).into_iter().flatten() {
                let skala = szer / zdjecie.szer;
                let wys = (zdjecie.wys * skala).min(w.najwyzsze).round();
                let koszt = warianty[z].koszt + WAGA_WIELKOSCI * skala.ln().powi(2);
                if koszt < granica {
                    miejsca.push(Miejsce { koszt, z, nr, pole: Prostokat { x: prog.x, y: prog.y, szer, wys } });
                }
            }
            if miejsca.len() >= 4 * WARIANTY {
                // Zapas, bo część możliwości okaże się tym samym układem.
                let (_, ostatnie, _) = miejsca.select_nth_unstable_by(2 * WARIANTY, |a, b| a.koszt.total_cmp(&b.koszt));
                granica = ostatnie.koszt;
                miejsca.truncate(2 * WARIANTY);
            }
            // Druga możliwość: to miejsce zostaje puste, a zdjęcie idzie niżej. Dopisany
            // wariant sprawdzi ta sama pętla.
            let Wariant { koszt, krok, .. } = warianty[z];
            if let Some((poziom, strata)) = zasypanie(&warianty[z].progi, nr)
                && koszt + strata / w.pole < granica
            {
                let progi = polacz(warianty[z].progi.iter().enumerate().map(|(i, p)| if i == nr { Prog { y: poziom, ..*p } } else { *p }));
                warianty.push(Wariant { koszt: koszt + strata / w.pole, progi, krok });
            }
            z += 1;
        }
        miejsca.sort_by(|a, b| a.koszt.total_cmp(&b.koszt));
        let mut nowe: Vec<Wariant> = Vec::with_capacity(WARIANTY);
        for &Miejsce { koszt, z, nr, pole } in &miejsca {
            let progi = postaw(&warianty[z].progi, nr, pole);
            if !nowe.iter().any(|inny| inny.progi == progi) {
                kroki.push((warianty[z].krok, pole));
                nowe.push(Wariant { koszt, progi, krok: kroki.len() - 1 });
                if nowe.len() == WARIANTY {
                    break;
                }
            }
        }
        warianty = nowe;
    }
    let razem = |wariant: &Wariant| {
        // Następny odcinek zaczyna się od równej linii. Koniec listy może być nierówny.
        let dol = wariant.progi.iter().map(|p| p.y).fold(0.0, f32::max);
        let puste: f32 = wariant.progi.iter().map(|p| (dol - p.y) * p.szer).sum();
        wariant.koszt + if ostatni_odcinek { 0.0 } else { puste / w.pole }
    };
    let najlepszy = warianty.iter().min_by(|a, b| razem(a).total_cmp(&razem(b)));
    let mut krok = najlepszy.map_or(0, |w| w.krok);
    let mut pola = Vec::with_capacity(zdjecia.len());
    while krok > 0 {
        pola.push(kroki[krok].1);
        krok = kroki[krok].0;
    }
    pola.reverse();
    pola
}

/// Progi po postawieniu zdjęcia z lewej strony progu `nr`.
fn postaw(progi: &[Prog], nr: usize, pole: Prostokat) -> Vec<Prog> {
    let prog = progi[nr];
    let szer = pole.szer + ODSTEP;
    let zajety = Prog { x: prog.x, szer, y: pole.y + pole.wys + PASEK + ODSTEP };
    let reszta = Prog { x: prog.x + szer, szer: prog.szer - szer, y: prog.y };
    polacz(progi[..nr].iter().copied().chain([zajety, reszta]).chain(progi[nr + 1..].iter().copied()))
}

/// Równe sąsiednie progi to jedno szersze miejsce, a próg bez szerokości znika.
fn polacz(progi: impl Iterator<Item = Prog>) -> Vec<Prog> {
    let mut nowe: Vec<Prog> = Vec::with_capacity(16);
    for p in progi.filter(|p| p.szer > 0.0) {
        match nowe.last_mut() {
            Some(ostatni) if ostatni.y == p.y => ostatni.szer += p.szer,
            _ => nowe.push(p),
        }
    }
    nowe
}

fn najwyzszy_prog(progi: &[Prog]) -> usize {
    (0..progi.len()).min_by(|&a, &b| progi[a].y.total_cmp(&progi[b].y)).unwrap_or(0)
}

/// Szerokości warte sprawdzenia dla pierwszego ze `zdjecia` w wolnym miejscu: zamierzona
/// oraz takie, przy których ono i kilka następnych razem wypełnią to miejsce co do piksela.
fn szerokosci(miejsce: f32, zdjecia: &[Zamierzone]) -> [Option<f32>; NAPRZOD + 1] {
    let mut wynik = [None; NAPRZOD + 1];
    let pierwsze = &zdjecia[0];
    if pierwsze.szer.round() + ODSTEP <= miejsce {
        wynik[NAPRZOD] = Some(pierwsze.szer.round());
    }
    let (mut suma, mut wolne) = (0.0, miejsce);
    for (k, zdjecie) in zdjecia.iter().take(NAPRZOD).enumerate() {
        suma += zdjecie.szer;
        wolne -= ODSTEP;
        let skala = wolne / suma;
        if skala < *TOLERANCJA.start() {
            break;
        }
        let szer = (pierwsze.szer * skala).round();
        if skala <= *TOLERANCJA.end() && (NAJWEZSZE_POLE..=pierwsze.najszersze).contains(&szer) {
            wynik[k] = Some(szer);
        }
    }
    wynik
}

/// Poziom niższego z sąsiadów, do którego trzeba zostawić puste miejsce nad progiem, i jego
/// powierzchnia. `None`, gdy próg jest już tylko jeden.
fn zasypanie(progi: &[Prog], nr: usize) -> Option<(f32, f32)> {
    let sasiedzi = [nr.checked_sub(1), Some(nr + 1)];
    let poziomy = sasiedzi.into_iter().flatten().filter_map(|i| progi.get(i)).map(|p| p.y);
    let poziom = poziomy.min_by(f32::total_cmp)?;
    Some((poziom, (poziom - progi[nr].y) * progi[nr].szer))
}

/// Miejsce zdjęcia w jego polu.
pub fn obraz_w_polu(pole: Prostokat, proporcja: f32) -> Prostokat {
    let dokladnie = pole.wpisz(proporcja);
    // Pole ma zaokrąglone boki, więc zdjęcie prawie zawsze wypełnia je z dokładnością do piksela.
    if pole.szer - dokladnie.szer < 2.0 && pole.wys - dokladnie.wys < 2.0 { pole } else { dokladnie }
}

/// Miejsce kadru na ekranie, gdy zdjęcie zajmuje `obraz`.
pub fn ramka_na_ekranie(obraz: Prostokat, kadr: Kadr) -> Prostokat {
    Prostokat {
        x: obraz.x + kadr.x * obraz.szer,
        y: obraz.y + kadr.y * obraz.wys,
        szer: kadr.szer * obraz.szer,
        wys: kadr.wys * obraz.wys,
    }
}

/// Bok kwadratu w rogu ramki. W małej ramce rogi się zmniejszają, żeby został środek do przesuwania.
pub fn bok_rogu(ramka: Prostokat) -> f32 {
    ROG.min(ramka.szer.min(ramka.wys) * 0.3).round()
}

/// Za co łapie palec. `None`: poza zdjęciem, więc to tło.
pub fn uchwyt(obraz: Prostokat, kadr: Kadr, x: f32, y: f32) -> Option<Uchwyt> {
    let r = ramka_na_ekranie(obraz, kadr);
    let zasieg = (bok_rogu(r) + ZAPAS_ROGU).min(r.szer.min(r.wys) * NAJWIEKSZY_ROG);
    let (prawy, dolny) = (x > r.x + r.szer / 2.0, y > r.y + r.wys / 2.0);
    let rog_x = if prawy { r.x + r.szer } else { r.x };
    let rog_y = if dolny { r.y + r.wys } else { r.y };
    let blisko = obraz.powieksz(ROG_POZA_ZDJECIEM).zawiera(x, y);
    if blisko && (x - rog_x).abs() <= zasieg && (y - rog_y).abs() <= zasieg {
        Some(Uchwyt::Rog { prawy, dolny })
    } else {
        obraz.zawiera(x, y).then_some(Uchwyt::Srodek)
    }
}

#[cfg(test)]
mod testy {
    use super::*;

    const SZER: f32 = 1856.0;
    const WYS: f32 = 888.0;

    /// Mieszanka jak na telefonie: poziome, pionowe, panoramy, zrzuty ekranu, kwadraty.
    fn mieszanka(ile: usize) -> Vec<f32> {
        let rodzaje = [1.3333, 0.75, 0.75, 1.5, 0.5625, 1.3333, 0.75, 1.0, 1.7778, 0.75, 0.46, 1.3333, 5.0];
        let mut los = 7u32;
        (0..ile)
            .map(|_| {
                los = los.wrapping_mul(1664525).wrapping_add(1013904223);
                rodzaje[(los >> 16) as usize % rodzaje.len()]
            })
            .collect()
    }

    #[test]
    fn trafienie_zgadza_sie_z_rysunkiem() {
        for wielkosc in WIELKOSCI {
            let s = Siatka::nowa(&mieszanka(5003), SZER, WYS, wielkosc);
            assert_eq!(s.ile(), 5003);
            for i in 0..5003 {
                let (p, b) = (s.pole(i), s.pasek(i));
                assert_eq!(s.traf(p.x, p.y), Some((i, Czesc::Pole)));
                assert_eq!(s.traf(p.x + p.szer - 1.0, p.y + p.wys - 1.0), Some((i, Czesc::Pole)));
                assert_eq!(s.traf(b.x + 5.0, b.y + 30.0), Some((i, Czesc::Minus)));
                assert_eq!(s.traf(b.x + b.szer - 5.0, b.y + 30.0), Some((i, Czesc::Plus)));
                assert_eq!(s.traf(b.x + b.szer / 2.0, b.y + 30.0), Some((i, Czesc::Liczba)));
                assert_eq!(s.traf(p.x - 5.0, p.y + 5.0), None);
                assert_eq!(s.traf(p.x + 5.0, p.y - 5.0), None);
            }
            assert_eq!(s.traf(SZER / 2.0, s.wysokosc() + 5.0), None);
        }
    }

    #[test]
    fn caly_narysowany_przycisk_reaguje_na_palec() {
        let s = Siatka::nowa(&mieszanka(300), SZER, WYS, 7);
        for i in 0..s.ile() {
            let (r, pasek) = (s.przyciski(i), s.pasek(i));
            assert!(r.y >= pasek.y && r.y + r.wys <= pasek.y + pasek.wys);
            // Między przyciskami zostaje miejsce na liczbę sztuk.
            assert!(r.szer >= 2.0 * PRZYCISK + 40.0, "{r:?}");
            for y in [r.y, r.y + PRZYCISK - 1.0] {
                for dx in [0.0, PRZYCISK - 1.0] {
                    assert_eq!(s.traf(r.x + dx, y), Some((i, Czesc::Minus)));
                    assert_eq!(s.traf(r.x + r.szer - 1.0 - dx, y), Some((i, Czesc::Plus)));
                }
            }
        }
    }

    /// Pionowe zdjęcie jest obróconym poziomym, a nie poziomym zmniejszonym do jego wysokości.
    #[test]
    fn pionowe_i_poziome_maja_te_sama_wielkosc() {
        for (wielkosc, dlugi) in [(3, 581.0), (4, 429.0), (5, 338.0), (7, 233.0)] {
            let proporcje: Vec<_> = mieszanka(2000).iter().map(|&p| if p < 1.0 { 0.75 } else { 4.0 / 3.0 }).collect();
            let s = Siatka::nowa(&proporcje, SZER, WYS, wielkosc);
            for (i, &p) in proporcje.iter().enumerate() {
                let pole = s.pole(i);
                let bok = if p < 1.0 { pole.wys } else { pole.szer };
                assert!((0.91..1.19).contains(&(bok / dlugi)), "{wielkosc} {i} {pole:?}");
            }
        }
    }

    #[test]
    fn uklad_nie_naklada_zdjec_i_nie_zostawia_duzych_dziur() {
        let telefon: Vec<_> = mieszanka(3000).into_iter().filter(|&p| p < 2.0).collect();
        for (proporcje, najmniej) in [(telefon, 0.84), (mieszanka(3000), 0.82)] {
            for wielkosc in 2..=7 {
                let s = Siatka::nowa(&proporcje, SZER, WYS, wielkosc);
                let w = Wymiary::nowe(SZER, WYS, wielkosc);
                let mut zajete = 0.0;
                assert_eq!(s.ile(), proporcje.len());
                for (i, &proporcja) in proporcje.iter().enumerate() {
                    let p = s.pole(i);
                    assert!(p.x >= ODSTEP && p.x + p.szer <= SZER - ODSTEP, "{wielkosc} {i} {p:?}");
                    assert!(p.wys + PASEK + 2.0 * ODSTEP <= WYS && p.szer >= NAJWEZSZE_POLE, "{wielkosc} {i} {p:?}");
                    assert_eq!((p.x.fract(), p.y.fract(), p.szer.fract(), p.wys.fract()), (0.0, 0.0, 0.0, 0.0));
                    // Im dalej na liście, tym niżej na ekranie.
                    assert!(i == 0 || p.y >= s.pole(i - 1).y);
                    for j in i + 1..s.ile().min(i + 60) {
                        let q = s.pole(j);
                        let obok = q.x >= p.x + p.szer + ODSTEP || p.x >= q.x + q.szer + ODSTEP;
                        let nizej = q.y >= p.y + p.wys + PASEK + ODSTEP;
                        assert!(obok || nizej, "{wielkosc} {i} {p:?} {j} {q:?}");
                    }
                    let z = w.zamierzone(proporcja);
                    assert!((0.91..1.19).contains(&(p.szer / z.szer)), "{wielkosc} {i} {p:?}");
                    zajete += (p.szer + ODSTEP) * (p.wys + PASEK + ODSTEP);
                }
                let wypelnienie = zajete / (w.szerokosc + ODSTEP) / s.wysokosc();
                assert!(wypelnienie > najmniej, "{wielkosc}: {wypelnienie}");
            }
        }
    }

    #[test]
    fn zdjecia_sa_wieksze_niz_w_kwadratach() {
        // Pierwszy układ na kiosku: kwadrat 446 pikseli, więc poziome 4:3 miało 446 x 335.
        let poziome = Siatka::nowa(&[4.0 / 3.0; 100], SZER, WYS, WIELKOSC_NA_START).pole(0);
        assert!(poziome.szer > 570.0 && poziome.wys > 430.0, "{poziome:?}");
        let pionowe = Siatka::nowa(&[0.75; 100], SZER, WYS, WIELKOSC_NA_START).pole(0);
        assert!(pionowe.szer > 420.0 && pionowe.wys > 560.0, "{pionowe:?}");
        // Gdy wszystkie zdjęcia są takie same, dwa sąsiednie stopnie mogą dać ten sam układ,
        // ale trzy już nie. Program przeskakuje taki pusty stopień.
        for proporcja in [4.0 / 3.0, 0.75, 1.5, 0.5625] {
            let wys = |w| Siatka::nowa(&[proporcja; 500], SZER, WYS, w).pole(0).wys;
            for w in 1..7 {
                assert!(wys(w) >= wys(w + 1), "{proporcja} {w}: {} {}", wys(w), wys(w + 1));
                assert!(w == 6 || wys(w) > wys(w + 2), "{proporcja} {w}");
            }
        }
        // Jedno zdjęcie na ekran zajmuje całą wysokość oprócz paska i odstępów.
        assert_eq!(Siatka::nowa(&[0.75; 9], SZER, WYS, 1).pole(4).wys, WYS - PASEK - 2.0 * ODSTEP);
        // Dwa zdjęcia na całym nośniku nie rozciągają się na szerokość ekranu.
        let trzecia_czesc = ((SZER - 4.0 * ODSTEP) / 3.0).round();
        assert_eq!(Siatka::nowa(&[4.0 / 3.0; 2], SZER, WYS, 3).pole(1).szer, trzecia_czesc);
    }

    #[test]
    fn widoczne_obejmuja_kazdy_kafelek_na_ekranie() {
        let s = Siatka::nowa(&mieszanka(5003), SZER, WYS, 3);
        for przewiniecie in [0.0, 13.0, 380.0, 5000.5, s.najdalej(WYS)] {
            let zakres = s.widoczne(przewiniecie, WYS);
            assert!(zakres.len() <= 24, "{zakres:?}");
            for i in 0..5003 {
                let (gora, dol) = (s.pole(i).y, s.pasek(i).y + PASEK);
                let widac = dol > przewiniecie && gora < przewiniecie + WYS;
                assert_eq!(s.widac(i, przewiniecie, WYS), widac, "{i} {przewiniecie}");
                assert!(!widac || zakres.contains(&i), "{i} {przewiniecie}");
            }
        }
        let pusta = Siatka::nowa(&[], SZER, WYS, 3);
        assert_eq!(pusta.widoczne(0.0, WYS), 0..0);
        assert_eq!((pusta.traf(50.0, 50.0), pusta.kotwica(10.0)), (None, None));
        assert_eq!(Siatka::default().widoczne(0.0, WYS), 0..0);
        // Lista skróciła się pod palcem.
        assert!(Siatka::nowa(&[1.0; 3], SZER, WYS, 3).widoczne(9000.0, WYS).is_empty());
    }

    #[test]
    fn poznanie_proporcji_zmienia_tylko_okolice_i_nie_przesuwa_ekranu() {
        let nieznane = vec![NIEZNANA_PROPORCJA; 2000];
        let mut znane = nieznane.clone();
        znane[..300].copy_from_slice(&mieszanka(300));
        let (przed, po) = (Siatka::nowa(&nieznane, SZER, WYS, 3), Siatka::nowa(&znane, SZER, WYS, 3));
        let przewiniecie = przed.pole(1000).y + 100.0;
        let nowe = po.przewiniecie_do(przed.kotwica(przewiniecie).unwrap());
        for i in przed.widoczne(przewiniecie, WYS) {
            let (a, b) = (przed.pole(i), po.pole(i));
            assert!((a.y - przewiniecie - (b.y - nowe)).abs() < 0.01);
            assert_eq!((a.x, a.szer, a.wys), (b.x, b.szer, b.wys));
        }
        assert_ne!(przewiniecie, nowe);
        // Przepisane odcinki są takie same jak policzone od nowa, także po skróceniu listy.
        assert!(przed.odswiezona(&znane, SZER, WYS, 3, 0.0).wyglada_jak(&po));
        assert!(po.odswiezona(&znane[..1000], SZER, WYS, 3, 0.0).wyglada_jak(&Siatka::nowa(&znane[..1000], SZER, WYS, 3)));
        assert!(po.odswiezona(&znane, SZER, WYS, 4, 0.0).wyglada_jak(&Siatka::nowa(&znane, SZER, WYS, 4)));
    }

    #[test]
    fn foldery_nad_zdjeciami_tylko_je_obnizaja() {
        let p = mieszanka(400);
        let (bez, z) = (Siatka::nowa(&p, SZER, WYS, 3), Siatka::default().odswiezona(&p, SZER, WYS, 3, 500.0));
        for i in 0..p.len() {
            assert_eq!(z.pole(i), Prostokat { y: bez.pole(i).y + 500.0, ..bez.pole(i) });
        }
        // Folder na górze zniknął albo doszedł: odcinki przepisane, tylko niżej.
        assert!(bez.odswiezona(&p, SZER, WYS, 3, 500.0).wyglada_jak(&z));
        // Sam folder z podfolderami, bez zdjęć.
        let puste = Siatka::default().odswiezona(&[], SZER, WYS, 3, 2000.0);
        assert_eq!((puste.najdalej(WYS), puste.kotwica(300.0)), (2000.0 + ODSTEP - WYS, None));
    }

    #[test]
    fn powiekszone_zdjecie_miesci_sie_na_ekranie() {
        let p = mieszanka(500);
        for w in 1..7 {
            let (stara, nowa) = (Siatka::nowa(&p, SZER, WYS, w + 1), Siatka::nowa(&p, SZER, WYS, w));
            for i in [0, 3, 250, 499] {
                for gora in [-200.0, 20.0, 700.0] {
                    assert!(stara.pole(i).y >= 0.0);
                    let gdzie = nowa.pole(i).y - nowa.przewiniecie_z_calym(i, gora, WYS);
                    assert!(gdzie >= ODSTEP && gdzie + nowa.pole(i).wys + PASEK <= WYS, "{w} {i} {gdzie}");
                }
            }
        }
    }

    #[test]
    fn rog_i_srodek_ramki() {
        let obraz = Prostokat { x: 100.0, y: 100.0, szer: 300.0, wys: 200.0 };
        let kadr = Kadr { x: 0.0, y: 0.0, szer: 1.0, wys: 0.8 };
        let u = |x, y| uchwyt(obraz, kadr, x, y);
        assert_eq!(u(395.0, 255.0), Some(Uchwyt::Rog { prawy: true, dolny: true }));
        // Cały narysowany kwadrat w rogu działa jak róg.
        let bok = bok_rogu(ramka_na_ekranie(obraz, kadr));
        assert_eq!(bok, 44.0);
        assert_eq!(u(100.0 + bok, 260.0 - bok), Some(Uchwyt::Rog { prawy: false, dolny: true }));
        assert_eq!(u(95.0, 95.0), Some(Uchwyt::Rog { prawy: false, dolny: false }));
        assert_eq!(u(250.0, 180.0), Some(Uchwyt::Srodek));
        assert_eq!(u(250.0, 290.0), Some(Uchwyt::Srodek));
        assert_eq!(u(250.0, 320.0), None);
        // Tuż poza rogiem i tuż poza zdjęciem też łapie, dalej już nie.
        assert_eq!(u(100.0 + bok + 15.0, 100.0 + bok + 12.0), Some(Uchwyt::Rog { prawy: false, dolny: false }));
        assert_eq!(u(80.0, 80.0), Some(Uchwyt::Rog { prawy: false, dolny: false }));
        assert_eq!(u(70.0, 110.0), None);
        // W małej ramce rogi nie zabierają środka: zostaje ćwierć boku na przesuwanie.
        let maly = Kadr { x: 0.0, y: 0.0, szer: 0.3, wys: 0.4 };
        assert_eq!(uchwyt(obraz, maly, 145.0, 140.0), Some(Uchwyt::Srodek));
        assert_eq!(uchwyt(obraz, maly, 138.0, 140.0), Some(Uchwyt::Srodek));
    }

    #[test]
    fn rog_nie_zabiera_przyciskow_ani_calego_sasiada() {
        let caly = Kadr { x: 0.0, y: 0.0, szer: 1.0, wys: 1.0 };
        let s = Siatka::nowa(&mieszanka(300), SZER, WYS, 7);
        for i in 0..s.ile() {
            let (p, b) = (s.pole(i), s.przyciski(i));
            let rog = |x, y| s.rog(i, p, caly, x, y);
            for x in [b.x, b.x + b.szer - 1.0] {
                for y in [b.y, b.y + b.wys - 1.0] {
                    assert_eq!(rog(x, y), None, "{i}");
                }
            }
            // Dokładnie w wierzchołku i po obu jego stronach.
            for d in [-12.0, 0.0, 30.0] {
                assert_eq!(rog(p.x + d, p.y + d), Some(Uchwyt::Rog { prawy: false, dolny: false }), "{i} {d}");
            }
            assert_eq!(rog(p.x - ODSTEP - 10.0, p.y), None);
            assert_eq!(rog(p.x + p.szer / 2.0, p.y + p.wys / 2.0), None);
        }
    }
}
