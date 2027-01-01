//! Układ zdjęć na ekranie. Każde zdjęcie zajmuje podobną powierzchnię, więc pionowe jest
//! wyższe od poziomego, a nie zmniejszone do jego wysokości. Równych rzędów nie ma: kolejne
//! zdjęcie trafia zawsze w najwyższe wolne miejsce, także pod niższe zdjęcie obok wyższego.
//! Dzięki temu kolejność z góry na dół zgadza się z kolejnością na liście.
//!
//! Lista jest podzielona na krótkie odcinki układane osobno. Poznanie proporcji jednego
//! zdjęcia zmienia tylko jego okolicę, a nie wszystko do końca listy.

use crate::{Prostokat, kadr::{Bok, Kadr, Uchwyt}};
use std::{
    ops::{Range, RangeInclusive},
    thread,
};

/// Między zdjęciami. Na kiosku 28 pikseli to 8 mm: palec trafia w jedno zdjęcie, a oko widzi,
/// do którego należy podpis.
pub const ODSTEP: f32 = 28.0;
/// Pasek pod zdjęciem na podpis i liczbę sztuk.
const PASEK: f32 = 68.0;
/// Od zdjęcia do liczby sztuk albo do panelu z narzędziami. Mieści się tu obwódka
/// zaznaczonego zdjęcia.
const POD_ZDJECIEM: f32 = 10.0;
/// Węższe zdjęcie dostaje pole tej szerokości, żeby zmieścił się podpis i liczba sztuk.
const NAJWEZSZE_POLE: f32 = 168.0;
/// Miejsce na nazwę grupy zdjęć, np. „Lipiec 2026”, i przycisk „Drukuj wszystkie”.
pub const NAGLOWEK_GRUPY: f32 = 80.0;
/// Szerokość i wysokość tego przycisku.
const DRUKUJ_WSZYSTKIE: (f32, f32) = (292.0, 60.0);
/// Tyle przycisk wystaje nad nazwę. Pod nim zostaje miejsce na chmurki i ptaszki zdjęć.
const DRUKUJ_NAD_NAZWA: f32 = 6.0;
/// Panel z narzędziami pod aktywnym zdjęciem. Razem z odstępem kończy się tam, gdzie może się
/// zaczynać zdjęcie poniżej.
const WYSOKOSC_PANELU: f32 = PASEK + ODSTEP - POD_ZDJECIEM;
/// Tyle zostaje między panelem a brzegiem listy.
const BRZEG_PANELU: f32 = 8.0;
/// O tyle bok zdjęcia może odbiegać od zamierzonego, żeby wypełnić szerokość ekranu.
const TOLERANCJA: RangeInclusive<f32> = 0.92..=1.18;
/// Ile kosztuje zmiana wielkości zdjęcia w porównaniu z pustym miejscem.
const WAGA_WIELKOSCI: f32 = 1.0;
/// Ile najlepszych układów sprawdzamy równolegle.
const WARIANTY: usize = 12;
/// Na tyle zdjęć naprzód szukamy takich, które razem wypełnią wolne miejsce.
const NAPRZOD: usize = 8;
/// Zdjęcia, których dół różni się najwyżej o tyle, kończą się równo. Bez tego jeden piksel z
/// zaokrąglenia decydował, gdzie idzie następne, i rząd nie szedł od lewej do prawej.
const WYROWNANIE: f32 = 4.0;
/// Narysowany róg ramki. Na kiosku 44 piksele to 1,2 cm.
const ROG: f32 = 44.0;
/// Palec łapie róg także tyle poza narysowanym.
const ZAPAS_ROGU: f32 = 16.0;
/// Tak daleko od boku kadru bez proporcji palec jeszcze go łapie.
const ZASIEG_BOKU: f32 = 36.0;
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

/// Co można zrobić z aktywnym zdjęciem.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Narzedzie {
    /// Sztuka mniej. Ostatnia usuwa zdjęcie z zamówienia.
    Mniej,
    /// Liczba sztuk. Dotknięcie pozwala ją wpisać.
    Sztuki,
    Wiecej,
    PelnyEkran,
    /// Ramka kadru z poziomu na pion albo odwrotnie. Zdjęcie się nie rusza.
    Obroc,
    PelnyKadr,
    Reset,
    /// Trzy kropki: rzadziej potrzebne rzeczy w osobnym menu.
    Opcje,
}

/// Narzędzia od lewej i szerokość miejsca, w którym każde reaguje na palec. Panel ma zawsze tę
/// samą szerokość, więc przy małych zdjęciach zachodzi na sąsiednie.
const NARZEDZIA: [(Narzedzie, f32); 8] = [
    (Narzedzie::PelnyEkran, 76.0),
    (Narzedzie::Obroc, 96.0),
    (Narzedzie::Mniej, 70.0),
    (Narzedzie::Sztuki, 86.0),
    (Narzedzie::Wiecej, 70.0),
    (Narzedzie::PelnyKadr, 122.0),
    (Narzedzie::Reset, 84.0),
    (Narzedzie::Opcje, 70.0),
];

/// Od lewej krawędzi panelu do środka liczby sztuk.
fn do_sztuk() -> f32 {
    let przed: f32 = NARZEDZIA.iter().take_while(|(co, _)| *co != Narzedzie::Sztuki).map(|(_, szer)| szer).sum();
    let sztuki = NARZEDZIA.iter().find(|(co, _)| *co == Narzedzie::Sztuki).map_or(0.0, |(_, szer)| *szer);
    przed + sztuki / 2.0
}

/// Panel z narzędziami, we współrzędnych całej listy.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Panel {
    pub pole: Prostokat,
}

impl Panel {
    /// Narzędzia i ich miejsca. Stykają się, więc palec między dwoma zawsze trafia w jedno z nich.
    pub fn narzedzia(self) -> impl Iterator<Item = (Narzedzie, Prostokat)> {
        let mut x = self.pole.x;
        NARZEDZIA.into_iter().map(move |(narzedzie, szer)| {
            x += szer;
            (narzedzie, Prostokat { x: x - szer, szer, ..self.pole })
        })
    }

    pub fn traf(self, x: f32, y: f32) -> Option<Narzedzie> {
        self.narzedzia().find(|(_, pole)| pole.zawiera(x, y)).map(|(narzedzie, _)| narzedzie)
    }
}

/// Przycisk „Drukuj wszystkie” na prawym końcu miejsca na nazwę grupy.
pub fn drukuj_wszystkie(nazwa: Prostokat) -> Prostokat {
    let (szer, wys) = DRUKUJ_WSZYSTKIE;
    Prostokat { x: nazwa.x + nazwa.szer - szer, y: nazwa.y - DRUKUJ_NAD_NAZWA, szer, wys }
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
    /// Części listy ułożone osobno i czy każda z nich może się kończyć nierówno.
    odcinki: Vec<(Range<usize>, bool)>,
    /// Górna krawędź nazwy każdej grupy.
    nazwy_grup: Vec<f32>,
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
        Self::default().odswiezona(proporcje, &[], szerokosc, wysokosc_okna, wielkosc, 0.0)
    }

    /// Układ dla podanych proporcji (szerokość / wysokość), w kolejności na ekranie.
    /// Odcinki, w których nic się nie zmieniło, przepisuje bez liczenia od nowa.
    /// `grupy`: numery zdjęć, od których zaczynają się kolejne grupy z nazwą. Pierwsza to zero.
    /// Puste, gdy lista nie jest podzielona. `nad`: tyle miejsca nad pierwszym zdjęciem zajmują
    /// foldery.
    pub fn odswiezona(
        &self,
        proporcje: &[f32],
        grupy: &[usize],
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
            odcinki: Vec::new(),
            nazwy_grup: Vec::with_capacity(grupy.len()),
            wysokosc: ODSTEP + nad,
        };
        let poczatki = if grupy.is_empty() { &[0][..] } else { grupy };
        for (nr, &od) in poczatki.iter().enumerate() {
            let koniec = poczatki.get(nr + 1).copied().unwrap_or(ile);
            for start in (od..koniec).step_by(ODCINEK * wielkosc) {
                let stop = (start + ODCINEK * wielkosc).min(koniec);
                s.odcinki.push((start..stop, stop == koniec));
            }
        }
        let mut odcinki: Vec<_> = s
            .odcinki
            .iter()
            .map(|(zakres, ostatni)| Odcinek {
                proporcje: &proporcje[zakres.clone()],
                zakres: zakres.clone(),
                ostatni: *ostatni,
                bez_zmian: self.dla == s.dla && self.ma_odcinek(zakres, *ostatni, proporcje),
                nowe: Vec::new(),
            })
            .collect();
        policz_zmienione(&mut odcinki, &w, wielkosc == 1);
        let mut grupy = grupy.iter().peekable();
        for odcinek in odcinki {
            // Od jednego zdjęcia mogą się zaczynać dwie nazwy: folder i pierwszy miesiąc w nim.
            while grupy.next_if_eq(&&odcinek.zakres.start).is_some() {
                s.nazwy_grup.push(s.wysokosc);
                s.wysokosc += NAGLOWEK_GRUPY;
            }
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

    /// Czy ten układ ma już taki sam odcinek z takimi samymi zdjęciami.
    fn ma_odcinek(&self, zakres: &Range<usize>, ostatni: bool, proporcje: &[f32]) -> bool {
        let nr = self.odcinki.binary_search_by_key(&zakres.start, |(z, _)| z.start);
        nr.is_ok_and(|nr| self.odcinki[nr] == (zakres.clone(), ostatni))
            && self.proporcje[zakres.clone()] == proporcje[zakres.clone()]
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

    /// Pasek pod zdjęciem, tej samej szerokości.
    pub fn pasek(&self, i: usize) -> Prostokat {
        let pole = self.pole(i);
        Prostokat { y: pole.y + pole.wys, wys: PASEK, ..pole }
    }

    /// Miejsce na liczbę sztuk w pasku pod zaznaczonym zdjęciem.
    pub fn sztuki(&self, i: usize) -> Prostokat {
        let pasek = self.pasek(i);
        Prostokat { y: pasek.y + POD_ZDJECIEM, wys: PASEK - 1.6 * POD_ZDJECIEM, ..pasek }
    }

    /// Panel z narzędziami zdjęcia `i`. Gdy dół zdjęcia jest poza ekranem, panel zatrzymuje się
    /// przy dolnej krawędzi listy, żeby zawsze było go widać. Liczba sztuk stoi pośrodku zdjęcia,
    /// chyba że panel nie zmieściłby się wtedy na ekranie.
    pub fn panel(&self, i: usize, przewiniecie: f32, wysokosc_okna: f32) -> Panel {
        let pole = self.pole(i);
        let szer: f32 = NARZEDZIA.iter().map(|(_, szer)| szer).sum();
        let najdalej = (self.dla.0 - szer - BRZEG_PANELU).max(BRZEG_PANELU);
        let x = (pole.x + pole.szer / 2.0 - do_sztuk()).round().clamp(BRZEG_PANELU, najdalej);
        let najnizej = przewiniecie + wysokosc_okna - WYSOKOSC_PANELU - BRZEG_PANELU;
        let y = (pole.y + pole.wys + POD_ZDJECIEM).min(najnizej).max(pole.y);
        Panel { pole: Prostokat { x, y, szer, wys: WYSOKOSC_PANELU } }
    }

    /// Numery widocznych grup i miejsca na ich nazwy.
    pub fn nazwy_grup(&self, przewiniecie: f32, wysokosc_okna: f32) -> impl Iterator<Item = (usize, Prostokat)> {
        let pole = |&y: &f32| Prostokat { x: ODSTEP, y, szer: self.dla.0 - 2.0 * ODSTEP, wys: NAGLOWEK_GRUPY };
        let widac = move |p: &Prostokat| {
            p.y + p.wys > przewiniecie && p.y - DRUKUJ_NAD_NAZWA < przewiniecie + wysokosc_okna
        };
        self.nazwy_grup.iter().map(pole).enumerate().filter(move |(_, p)| widac(p))
    }

    /// Grupa, której przycisk „Drukuj wszystkie” jest pod palcem.
    pub fn traf_drukuj(&self, x: f32, y: f32) -> Option<usize> {
        let pod_palcem = |(_, nazwa): &(usize, Prostokat)| drukuj_wszystkie(*nazwa).powieksz(6.0).zawiera(x, y);
        self.nazwy_grup(y - NAGLOWEK_GRUPY, 2.0 * NAGLOWEK_GRUPY).find(pod_palcem).map(|(nr, _)| nr)
    }

    /// Zdjęcie pod palcem. Pasek z podpisem też do niego należy.
    pub fn traf(&self, x: f32, y: f32) -> Option<usize> {
        // Zakres kończy się na zdjęciach zaczynających się nad palcem albo tuż pod nim.
        self.widoczne(y, 1.0).find(|&i| self.pole(i).zawiera(x, y) || self.pasek(i).zawiera(x, y))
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

    /// Najbliższe przewinięcie, przy którym widać całe zdjęcie `i` i jego narzędzia. Bez zmian,
    /// gdy już je widać.
    pub fn przewiniecie_z_narzedziami(&self, i: usize, przewiniecie: f32, wysokosc_okna: f32) -> f32 {
        let p = self.pole(i);
        let gora = p.y - ODSTEP;
        let dol = p.y + p.wys + POD_ZDJECIEM + WYSOKOSC_PANELU + BRZEG_PANELU - wysokosc_okna;
        przewiniecie.max(dol).min(gora).clamp(0.0, self.najdalej(wysokosc_okna))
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
fn policz_zmienione(odcinki: &mut [Odcinek], w: &Wymiary, po_jednym: bool) {
    let policz = |o: &mut Odcinek| {
        o.nowe = if po_jednym { uloz_po_jednym(o.proporcje, w) } else { uloz(o.proporcje, w, o.ostatni) };
    };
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

/// Jedno zdjęcie na ekran, pośrodku. Współrzędne jak w [`uloz`].
fn uloz_po_jednym(zdjecia: &[f32], w: &Wymiary) -> Vec<Prostokat> {
    let mut y = 0.0;
    let miejsce = |&proporcja: &f32| {
        let (szer, wys) = w.najwieksze(proporcja);
        let pole = Prostokat { x: ((w.szerokosc - szer) / 2.0).round(), y, szer, wys };
        y += wys + PASEK + ODSTEP;
        pole
    };
    zdjecia.iter().map(miejsce).collect()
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
                let wys = wyrownana(&warianty[z].progi, prog.y, (zdjecie.wys * skala).min(w.najwyzsze).round(), w.najwyzsze);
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

/// Wysokość, przy której dół zdjęcia zrówna się z sąsiednimi, jeśli brakuje do tego kilku pikseli.
fn wyrownana(progi: &[Prog], y: f32, wys: f32, najwyzsze: f32) -> f32 {
    let rowne = progi.iter().map(|p| p.y - y - PASEK - ODSTEP);
    let bliskie = rowne.filter(|&r| (r - wys).abs() <= WYROWNANIE && r <= najwyzsze);
    bliskie.min_by(|a, b| (a - wys).abs().total_cmp(&(b - wys).abs())).unwrap_or(wys)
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

/// Odwrotnie: miejsce całego zdjęcia, gdy `kadr` ma zająć `ramka`.
pub fn zdjecie_pod_ramka(ramka: Prostokat, kadr: Kadr) -> Prostokat {
    let (szer, wys) = (ramka.szer / kadr.szer, ramka.wys / kadr.wys);
    Prostokat { x: ramka.x - kadr.x * szer, y: ramka.y - kadr.y * wys, szer, wys }
}

/// Bok kwadratu w rogu ramki. W małej ramce rogi się zmniejszają, żeby został środek do przesuwania.
pub fn bok_rogu(ramka: Prostokat) -> f32 {
    ROG.min(ramka.szer.min(ramka.wys) * 0.3).round()
}

/// Za co łapie palec. `None`: poza zdjęciem, więc to tło. `calosc`: tyle zajmuje zdjęcie razem
/// z obrotem, a bez obrotu to samo co `obraz`.
pub fn uchwyt(obraz: Prostokat, calosc: Prostokat, kadr: Kadr, x: f32, y: f32) -> Option<Uchwyt> {
    let r = ramka_na_ekranie(obraz, kadr);
    let zasieg = (bok_rogu(r) + ZAPAS_ROGU).min(r.szer.min(r.wys) * NAJWIEKSZY_ROG);
    let (prawy, dolny) = (x > r.x + r.szer / 2.0, y > r.y + r.wys / 2.0);
    let rog_x = if prawy { r.x + r.szer } else { r.x };
    let rog_y = if dolny { r.y + r.wys } else { r.y };
    let blisko = calosc.powieksz(ROG_POZA_ZDJECIEM).zawiera(x, y);
    if blisko && (x - rog_x).abs() <= zasieg && (y - rog_y).abs() <= zasieg {
        Some(Uchwyt::Rog { prawy, dolny })
    } else {
        calosc.zawiera(x, y).then_some(Uchwyt::Srodek)
    }
}

/// To samo w kadrze bez proporcji. Tam łapią też całe boki.
pub fn uchwyt_dowolny(obraz: Prostokat, calosc: Prostokat, kadr: Kadr, x: f32, y: f32) -> Option<Uchwyt> {
    let u = uchwyt(obraz, calosc, kadr, x, y);
    if matches!(u, Some(Uchwyt::Rog { .. })) {
        return u;
    }
    let r = ramka_na_ekranie(obraz, kadr);
    let przy = |os: f32, bok: f32| (os - bok).abs();
    let wzdluz = |os: f32, od: f32, ile: f32| (od..=od + ile).contains(&os);
    let boki = [
        (Bok::Lewy, przy(x, r.x), wzdluz(y, r.y, r.wys), r.szer),
        (Bok::Prawy, przy(x, r.x + r.szer), wzdluz(y, r.y, r.wys), r.szer),
        (Bok::Gorny, przy(y, r.y), wzdluz(x, r.x, r.szer), r.wys),
        (Bok::Dolny, przy(y, r.y + r.wys), wzdluz(x, r.x, r.szer), r.wys),
    ];
    let trafione = boki.into_iter().filter(|&(_, droga, obok, w_glab)| obok && droga <= ZASIEG_BOKU.min(w_glab * NAJWIEKSZY_ROG));
    trafione.min_by(|a, b| a.1.total_cmp(&b.1)).map(|b| Uchwyt::Bok(b.0)).or(u)
}

/// Róg ramki aktywnego zdjęcia pod palcem. Sprawdzać przed zdjęciami, bo róg wystaje poza swoje.
pub fn rog(obraz: Prostokat, calosc: Prostokat, kadr: Kadr, x: f32, y: f32) -> Option<Uchwyt> {
    uchwyt(obraz, calosc, kadr, x, y).filter(|u| matches!(u, Uchwyt::Rog { .. }))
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
    fn boki_lapia_tylko_w_kadrze_bez_proporcji() {
        let obraz = Prostokat { x: 100.0, y: 100.0, szer: 800.0, wys: 600.0 };
        let kadr = Kadr { x: 0.25, y: 0.25, szer: 0.5, wys: 0.5 };
        let u = |x, y| uchwyt_dowolny(obraz, obraz, kadr, x, y);
        assert_eq!(zdjecie_pod_ramka(ramka_na_ekranie(obraz, kadr), kadr), obraz);
        assert_eq!(u(300.0, 250.0), Some(Uchwyt::Rog { prawy: false, dolny: false }));
        assert_eq!(u(320.0, 400.0), Some(Uchwyt::Bok(Bok::Lewy)));
        assert_eq!(u(680.0, 400.0), Some(Uchwyt::Bok(Bok::Prawy)));
        assert_eq!(u(500.0, 230.0), Some(Uchwyt::Bok(Bok::Gorny)));
        assert_eq!(u(500.0, 570.0), Some(Uchwyt::Bok(Bok::Dolny)));
        assert_eq!((u(500.0, 400.0), u(150.0, 400.0)), (Some(Uchwyt::Srodek), Some(Uchwyt::Srodek)));
        assert_eq!(u(50.0, 400.0), None);
        assert_eq!(uchwyt(obraz, obraz, kadr, 320.0, 400.0), Some(Uchwyt::Srodek));
        // Wąski pasek nadal da się przesunąć w całości.
        let pasek = Kadr { szer: 0.1, ..kadr };
        assert_eq!(uchwyt_dowolny(obraz, obraz, pasek, 340.0, 400.0), Some(Uchwyt::Srodek));
    }

    #[test]
    fn trafienie_zgadza_sie_z_rysunkiem() {
        for wielkosc in WIELKOSCI {
            let s = Siatka::nowa(&mieszanka(5003), SZER, WYS, wielkosc);
            assert_eq!(s.ile(), 5003);
            for i in 0..5003 {
                let (p, b) = (s.pole(i), s.pasek(i));
                assert_eq!(s.traf(p.x, p.y), Some(i));
                assert_eq!(s.traf(p.x + p.szer - 1.0, p.y + p.wys - 1.0), Some(i));
                assert_eq!(s.traf(b.x + 5.0, b.y + 30.0), Some(i));
                assert_eq!(s.traf(b.x + b.szer - 5.0, b.y + b.wys - 1.0), Some(i));
                assert_eq!(s.traf(p.x - 5.0, p.y + 5.0), None);
                assert_eq!(s.traf(p.x + 5.0, p.y - 5.0), None);
            }
            assert_eq!(s.traf(SZER / 2.0, s.wysokosc() + 5.0), None);
        }
    }

    #[test]
    fn panel_z_narzedziami_miesci_sie_na_ekranie_i_reaguje_na_palec() {
        for wielkosc in WIELKOSCI {
            let s = Siatka::nowa(&mieszanka(300), SZER, WYS, wielkosc);
            for i in 0..s.ile() {
                let zdjecie = s.pole(i);
                // Całe zdjęcie na ekranie: panel jest tuż pod nim i nie sięga następnego.
                let gora = zdjecie.y - ODSTEP;
                let panel = s.panel(i, gora, WYS);
                assert_eq!(panel.pole.y, zdjecie.y + zdjecie.wys + POD_ZDJECIEM.min(WYS - ODSTEP - zdjecie.wys - WYSOKOSC_PANELU - BRZEG_PANELU));
                assert!(panel.pole.x >= 0.0 && panel.pole.x + panel.pole.szer <= SZER, "{panel:?}");
                let mut x = panel.pole.x;
                for (narzedzie, pole) in panel.narzedzia() {
                    assert_eq!(pole.x, x);
                    // Na kiosku 70 pikseli to 1,9 cm.
                    assert!(pole.szer >= 70.0 && pole.wys >= 70.0);
                    for (px, py) in [(pole.x, pole.y), (pole.x + pole.szer - 1.0, pole.y + pole.wys - 1.0)] {
                        assert_eq!(panel.traf(px, py), Some(narzedzie));
                    }
                    if narzedzie == Narzedzie::Sztuki {
                        let przy_brzegu = panel.pole.x == BRZEG_PANELU || panel.pole.x + panel.pole.szer == SZER - BRZEG_PANELU;
                        let obok = (pole.x + pole.szer / 2.0 - zdjecie.x - zdjecie.szer / 2.0).abs();
                        assert!(przy_brzegu || obok <= 0.5, "{obok}");
                    }
                    x += pole.szer;
                }
                assert_eq!(x, panel.pole.x + panel.pole.szer);
                assert_eq!(panel.traf(panel.pole.x - 1.0, panel.pole.y + 5.0), None);
                // Widać tylko górę zdjęcia: panel czeka przy dolnej krawędzi ekranu.
                let gora = zdjecie.y + 120.0 - WYS;
                let panel = s.panel(i, gora, WYS).pole;
                assert!(panel.y >= zdjecie.y && panel.y + panel.wys <= gora + WYS, "{panel:?}");
            }
        }
    }

    /// Pionowe zdjęcie jest obróconym poziomym, a nie poziomym zmniejszonym do jego wysokości.
    #[test]
    fn dotkniete_zdjecie_wjezdza_cale_na_ekran() {
        for wielkosc in WIELKOSCI {
            let s = Siatka::nowa(&mieszanka(300), SZER, WYS, wielkosc);
            for i in 0..s.ile() {
                let p = s.pole(i);
                for start in [p.y - WYS + 10.0, p.y - 100.0, p.y + p.wys - 10.0] {
                    let start = start.clamp(0.0, s.najdalej(WYS));
                    let cel = s.przewiniecie_z_narzedziami(i, start, WYS);
                    assert!(cel <= p.y && p.y + p.wys <= cel + WYS, "{i}: {cel} {p:?}");
                    let panel = s.panel(i, cel, WYS).pole;
                    assert!(panel.y >= cel && panel.y + panel.wys <= cel + WYS);
                    // Drugie wywołanie niczego już nie rusza.
                    assert_eq!(s.przewiniecie_z_narzedziami(i, cel, WYS), cel);
                }
            }
        }
    }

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
    fn takie_same_zdjecia_ida_rzedami_od_lewej_do_prawej() {
        for proporcja in [4.0 / 3.0, 1.5] {
            for (szer, wielkosc) in (2..=6).flat_map(|w| [(SZER, w), (1400.0, w), (1840.0, w)]) {
                let s = Siatka::nowa(&[proporcja; 60], szer, WYS, wielkosc);
                for i in 1..60 {
                    let (a, b) = (s.pole(i - 1), s.pole(i));
                    assert!(if b.y == a.y { b.x > a.x } else { b.x == ODSTEP }, "{proporcja} {szer} {wielkosc} {i}: {a:?} {b:?}");
                }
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
        assert!(przed.odswiezona(&znane, &[], SZER, WYS, 3, 0.0).wyglada_jak(&po));
        assert!(po.odswiezona(&znane[..1000], &[], SZER, WYS, 3, 0.0).wyglada_jak(&Siatka::nowa(&znane[..1000], SZER, WYS, 3)));
        assert!(po.odswiezona(&znane, &[], SZER, WYS, 4, 0.0).wyglada_jak(&Siatka::nowa(&znane, SZER, WYS, 4)));
    }

    #[test]
    fn foldery_nad_zdjeciami_tylko_je_obnizaja() {
        let p = mieszanka(400);
        let (bez, z) = (Siatka::nowa(&p, SZER, WYS, 3), Siatka::default().odswiezona(&p, &[], SZER, WYS, 3, 500.0));
        for i in 0..p.len() {
            assert_eq!(z.pole(i), Prostokat { y: bez.pole(i).y + 500.0, ..bez.pole(i) });
        }
        // Folder na górze zniknął albo doszedł: odcinki przepisane, tylko niżej.
        assert!(bez.odswiezona(&p, &[], SZER, WYS, 3, 500.0).wyglada_jak(&z));
        // Sam folder z podfolderami, bez zdjęć.
        let puste = Siatka::default().odswiezona(&[], &[], SZER, WYS, 3, 2000.0);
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
        let u = |x, y| uchwyt(obraz, obraz, kadr, x, y);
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
        assert_eq!(uchwyt(obraz, obraz, maly, 145.0, 140.0), Some(Uchwyt::Srodek));
        assert_eq!(uchwyt(obraz, obraz, maly, 138.0, 140.0), Some(Uchwyt::Srodek));
    }

    #[test]
    fn rog_nie_zabiera_calego_sasiada() {
        let caly = Kadr { x: 0.0, y: 0.0, szer: 1.0, wys: 1.0 };
        let s = Siatka::nowa(&mieszanka(300), SZER, WYS, 7);
        for i in 0..s.ile() {
            let p = s.pole(i);
            // Dokładnie w wierzchołku i po obu jego stronach.
            for d in [-12.0, 0.0, 30.0] {
                assert_eq!(rog(p, p, caly, p.x + d, p.y + d), Some(Uchwyt::Rog { prawy: false, dolny: false }), "{i} {d}");
            }
            assert_eq!(rog(p, p, caly, p.x - ODSTEP - 10.0, p.y), None);
            assert_eq!(rog(p, p, caly, p.x + p.szer / 2.0, p.y + p.wys / 2.0), None);
        }
    }

    #[test]
    fn folder_i_jego_pierwszy_miesiac_maja_osobne_nazwy() {
        let p = mieszanka(60);
        let s = Siatka::default().odswiezona(&p, &[0, 0, 25], SZER, WYS, 3, 0.0);
        let nazwy: Vec<_> = s.nazwy_grup(0.0, s.wysokosc()).collect();
        assert_eq!(nazwy.iter().map(|(nr, _)| *nr).collect::<Vec<_>>(), [0, 1, 2]);
        assert_eq!(nazwy[1].1.y, nazwy[0].1.y + NAGLOWEK_GRUPY);
        assert_eq!(s.pole(0).y, nazwy[1].1.y + NAGLOWEK_GRUPY);
        assert_eq!((s.ile(), s.pole(25).y), (60, nazwy[2].1.y + NAGLOWEK_GRUPY));
    }

    #[test]
    fn drukuj_wszystkie_trafia_w_swoja_grupe() {
        let p = mieszanka(60);
        let s = Siatka::default().odswiezona(&p, &[0, 0, 25], SZER, WYS, 3, 0.0);
        for (nr, nazwa) in s.nazwy_grup(0.0, s.wysokosc()) {
            let przycisk = drukuj_wszystkie(nazwa);
            assert!(przycisk.x > nazwa.x && przycisk.x + przycisk.szer == nazwa.x + nazwa.szer);
            assert!(przycisk.y > 0.0 && przycisk.y + przycisk.wys < nazwa.y + nazwa.wys);
            for (x, y) in [(2.0, 2.0), (przycisk.szer - 2.0, przycisk.wys - 2.0)] {
                assert_eq!(s.traf_drukuj(przycisk.x + x, przycisk.y + y), Some(nr));
                // Zdjęcia ani ich podpisy nie sięgają pod przycisk.
                assert_eq!(s.traf(przycisk.x + x, przycisk.y + y), None);
            }
            assert_eq!(s.traf_drukuj(przycisk.x - 20.0, przycisk.y + 30.0), None);
            assert_eq!(s.traf_drukuj(przycisk.x + 20.0, s.pole(if nr == 2 { 25 } else { 0 }).y + NAGLOWEK_GRUPY + 1.0), None);
        }
    }

    #[test]
    fn grupy_maja_nazwy_i_nie_mieszaja_zdjec() {
        let p = mieszanka(700);
        // Grupa z jednym zdjęciem, dłuższa niż odcinek i zwykła.
        let grupy = [0, 1, 400];
        for wielkosc in WIELKOSCI {
            let s = Siatka::default().odswiezona(&p, &grupy, SZER, WYS, wielkosc, 0.0);
            let nazwy: Vec<_> = s.nazwy_grup(0.0, s.wysokosc()).collect();
            assert_eq!(nazwy.iter().map(|(nr, _)| *nr).collect::<Vec<_>>(), [0, 1, 2]);
            for (&(nr, nazwa), &od) in nazwy.iter().zip(&grupy) {
                // Wszystko z poprzedniej grupy kończy się nad nazwą, a następna zaczyna się pod nią.
                assert!((0..od).all(|i| s.pasek(i).y + PASEK + ODSTEP <= nazwa.y), "{wielkosc} {nr}");
                assert_eq!(s.pole(od).y, nazwa.y + NAGLOWEK_GRUPY);
                assert_eq!(s.traf(nazwa.x + 5.0, nazwa.y + 5.0), None);
            }
            // Na ekranie widać tylko nazwy, które się na nim mieszczą.
            let y = nazwy[2].1.y;
            assert_eq!(s.nazwy_grup(y + NAGLOWEK_GRUPY, WYS).count(), 0);
            assert_eq!(s.nazwy_grup(y + 10.0, WYS).map(|(nr, _)| nr).collect::<Vec<_>>(), [2]);

            // Poznanie proporcji w ostatniej grupie nie rusza poprzednich, a wynik jest taki sam
            // jak policzony od nowa.
            let mut inne = p.clone();
            inne[650] = 2.0;
            let nowa = s.odswiezona(&inne, &grupy, SZER, WYS, wielkosc, 0.0);
            assert!(nowa.wyglada_jak(&Siatka::default().odswiezona(&inne, &grupy, SZER, WYS, wielkosc, 0.0)));
            assert!((0..400).all(|i| nowa.pole(i) == s.pole(i)));
            // Inny podział tych samych zdjęć układa je od nowa.
            let podzial = [0, 300];
            let inaczej = s.odswiezona(&p, &podzial, SZER, WYS, wielkosc, 0.0);
            assert!(inaczej.wyglada_jak(&Siatka::default().odswiezona(&p, &podzial, SZER, WYS, wielkosc, 0.0)));
        }
    }
}
