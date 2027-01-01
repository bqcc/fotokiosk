//! Zdjęcie obrócone o dowolny kąt: każdy piksel wyniku szuka swojego miejsca w źródle.

use super::*;
use rdzen::obrobka::{Obrobka, Obrot};
use std::thread;

/// Co jest tam, gdzie obrócone zdjęcie już się skończyło.
#[derive(Clone, Copy, PartialEq)]
pub enum Poza {
    Przezroczyste,
    Biale,
    /// Wynik leży cały na zdjęciu. Krawędź nie może zblednąć przez zaokrąglenie.
    Nic,
}

/// Środek piksela (0, 0) wyniku w pikselach źródła i krok do następnego w prawo i w dół.
#[derive(Clone, Copy, Debug)]
pub struct Skos {
    pub wynik: (u32, u32),
    pub start: (f64, f64),
    pub w_prawo: (f64, f64),
    pub w_dol: (f64, f64),
}

/// Od tylu pikseli opłaca się dzielić pracę na wątki.
const DUZO: usize = 200_000;

impl Skos {
    /// `gdzie`: punkt wyniku (0..1) -> piksel źródła. Musi zachowywać proste i odległości.
    pub fn nowy(wynik: (u32, u32), gdzie: impl Fn(f64, f64) -> (f64, f64)) -> Self {
        let piksel = |x: f64, y: f64| gdzie(x / f64::from(wynik.0), y / f64::from(wynik.1));
        let (start, prawo, dol) = (piksel(0.5, 0.5), piksel(1.5, 0.5), piksel(0.5, 1.5));
        Self {
            wynik,
            start,
            w_prawo: (prawo.0 - start.0, prawo.1 - start.1),
            w_dol: (dol.0 - start.0, dol.1 - start.1),
        }
    }

    /// `dokladnie`: wolniejszy filtr, do druku. Źródło powinno mieć podobną gęstość co wynik.
    pub fn zrob(&self, piksele: &[u8], (szer, wys): (u32, u32), poza: Poza, dokladnie: bool) -> Vec<u8> {
        let (s, w) = (self.wynik.0 as usize, self.wynik.1 as usize);
        let mut wynik = vec![0; s * w * 4];
        let zrodlo = Zrodlo { piksele: piksele.as_chunks().0, szer: szer as usize, wys: wys as usize };
        let krok = self.w_prawo.0.hypot(self.w_prawo.1) as f32;
        let wiersze = |od: usize, cel: &mut [u8]| {
            for (nr, wiersz) in cel.chunks_exact_mut(s * 4).enumerate() {
                let y = (od + nr) as f64;
                let (x0, y0) = (self.start.0 + y * self.w_dol.0, self.start.1 + y * self.w_dol.1);
                for (i, p) in wiersz.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    let (x, y) = ((x0 + i as f64 * self.w_prawo.0) as f32, (y0 + i as f64 * self.w_prawo.1) as f32);
                    let krycie = match poza {
                        Poza::Nic => 1.0,
                        _ => zrodlo.krycie(x, y, krok),
                    };
                    if krycie <= 0.0 {
                        *p = if poza == Poza::Biale { [255; 4] } else { [0; 4] };
                        continue;
                    }
                    let kolor = if dokladnie { zrodlo.dokladnie(x - 0.5, y - 0.5) } else { zrodlo.szybko(x - 0.5, y - 0.5) };
                    *p = match poza {
                        Poza::Nic => kolor.map(|k| (k + 0.5) as u8),
                        Poza::Biale => kolor.map(|k| (255.0 + (k - 255.0) * krycie + 0.5) as u8),
                        Poza::Przezroczyste => kolor.map(|k| (k + 0.5) as u8),
                    };
                    p[3] = if poza == Poza::Przezroczyste { (krycie * 255.0 + 0.5) as u8 } else { 255 };
                }
            }
        };
        let watki = if s * w < DUZO { 1 } else { thread::available_parallelism().map_or(2, |n| n.get()).min(8) };
        let na_watek = w.div_ceil(watki).max(1);
        if watki == 1 {
            wiersze(0, &mut wynik);
        } else {
            thread::scope(|t| {
                for (nr, czesc) in wynik.chunks_mut(na_watek * s * 4).enumerate() {
                    let wiersze = &wiersze;
                    t.spawn(move || wiersze(nr * na_watek, czesc));
                }
            });
        }
        wynik
    }
}

struct Zrodlo<'a> {
    piksele: &'a [[u8; 4]],
    szer: usize,
    wys: usize,
}

impl Zrodlo<'_> {
    /// Jaka część piksela wyniku leży na zdjęciu. Dzięki temu krawędź jest gładka.
    fn krycie(&self, x: f32, y: f32, krok: f32) -> f32 {
        let os = |gdzie: f32, bok: usize| (gdzie.min(bok as f32 - gdzie) / krok + 0.5).clamp(0.0, 1.0);
        os(x, self.szer) * os(y, self.wys)
    }

    fn punkt(&self, x: isize, y: isize) -> [f32; 4] {
        let os = |v: isize, bok: usize| v.clamp(0, bok as isize - 1) as usize;
        self.piksele[os(y, self.wys) * self.szer + os(x, self.szer)].map(f32::from)
    }

    fn szybko(&self, x: f32, y: f32) -> [f32; 4] {
        let (x0, y0) = (x.floor(), y.floor());
        let (u, v) = (x - x0, y - y0);
        let (x0, y0) = (x0 as isize, y0 as isize);
        let [a, b] = [self.punkt(x0, y0), self.punkt(x0 + 1, y0)];
        let [c, d] = [self.punkt(x0, y0 + 1), self.punkt(x0 + 1, y0 + 1)];
        std::array::from_fn(|i| {
            let (gora, dol) = (a[i] + (b[i] - a[i]) * u, c[i] + (d[i] - c[i]) * u);
            gora + (dol - gora) * v
        })
    }

    /// Catmull-Rom z szesnastu sąsiadów: ostrzejszy niż zwykła średnia z czterech.
    fn dokladnie(&self, x: f32, y: f32) -> [f32; 4] {
        let wagi = |t: f32| {
            let (t2, t3) = (t * t, t * t * t);
            [
                -0.5 * t3 + t2 - 0.5 * t,
                1.5 * t3 - 2.5 * t2 + 1.0,
                -1.5 * t3 + 2.0 * t2 + 0.5 * t,
                0.5 * t3 - 0.5 * t2,
            ]
        };
        let (x0, y0) = (x.floor(), y.floor());
        let (w_x, w_y) = (wagi(x - x0), wagi(y - y0));
        let mut suma = [0.0; 4];
        for (j, wy) in w_y.into_iter().enumerate() {
            for (i, wx) in w_x.into_iter().enumerate() {
                let p = self.punkt(x0 as isize + i as isize - 1, y0 as isize + j as isize - 1);
                for k in 0..4 {
                    suma[k] += p[k] * wx * wy;
                }
            }
        }
        suma.map(|k| k.clamp(0.0, 255.0))
    }
}

/// Podgląd zdjęcia po odbiciach i obrocie suwakiem: tyle, ile zajmuje obrócone zdjęcie, z
/// przezroczystymi rogami. Dłuższy bok ma najwyżej `bok` pikseli.
pub fn obrobiony(piksele: &[u8], (szer, wys): (u32, u32), o: Obrobka, bok: u32) -> (u32, u32, Vec<u8>) {
    // Szybki filtr bierze cztery sąsiednie piksele, więc z dużo większego zdjęcia gubiłby szczegóły.
    if o.kat != 0.0 && szer.max(wys) > 2 * bok.max(1) {
        let caly = Obraz { szer, wys, piksele: piksele.to_vec() };
        if let Ok(maly) = caly.zmniejsz(bok.max(1)) {
            return obrobiony(&maly.piksele, (maly.szer, maly.wys), o, bok);
        }
    }
    let (s, w) = (f64::from(szer), f64::from(wys));
    if o.kat == 0.0 {
        let obraz = Obraz { szer, wys, piksele: piksele.to_vec() }.odbity(o.poziomo, o.pionowo);
        return (szer, wys, obraz.piksele);
    }
    let obrot = Obrot::nowy((s / w) as f32, o.kat);
    let g = obrot.granice();
    let (g_szer, g_wys) = (f64::from(g.szer) * s, f64::from(g.wys) * w);
    let skala = (f64::from(bok) / g_szer.max(g_wys)).min(1.0);
    let wynik = [g_szer, g_wys].map(|v| (v * skala).round().max(1.0) as u32);
    let skos = Skos::nowy((wynik[0], wynik[1]), |x, y| {
        let (a, b) = obrot.na_zdjeciu(f64::from(g.x) + x * f64::from(g.szer), f64::from(g.y) + y * f64::from(g.wys));
        // Obrót był ostatni, więc pod nim szukamy miejsca w zdjęciu sprzed odbicia.
        (if o.poziomo { 1.0 - a } else { a } * s, if o.pionowo { 1.0 - b } else { b } * w)
    });
    (wynik[0], wynik[1], skos.zrob(piksele, (szer, wys), Poza::Przezroczyste, false))
}

#[cfg(test)]
mod testy {
    use super::*;

    /// Lewa górna ćwiartka czerwona, reszta szara.
    fn zdjecie(szer: u32, wys: u32) -> Vec<u8> {
        let piksel = |i: u32| if i % szer < szer / 2 && i / szer < wys / 2 { [0, 0, 200, 255] } else { [90, 90, 90, 255] };
        (0..szer * wys).flat_map(piksel).collect()
    }

    fn punkt((s, w, p): &(u32, u32, Vec<u8>), x: f32, y: f32) -> [u8; 4] {
        let (x, y) = ((x * *s as f32) as usize, (y * *w as f32) as usize);
        p.as_chunks().0[y * *s as usize + x]
    }

    #[test]
    fn same_odbicia_nie_zmieniaja_pikseli() {
        let z = zdjecie(60, 40);
        let odbij = |poziomo, pionowo| obrobiony(&z, (60, 40), Obrobka { kat: 0.0, poziomo, pionowo }, 10);
        const CZERWONY: [u8; 4] = [0, 0, 200, 255];
        for (poziomo, pionowo, x, y) in [(false, false, 0.25, 0.25), (true, false, 0.75, 0.25), (false, true, 0.25, 0.75), (true, true, 0.75, 0.75)] {
            let o = odbij(poziomo, pionowo);
            assert_eq!((o.0, o.1, punkt(&o, x, y)), (60, 40, CZERWONY));
            assert_eq!(punkt(&o, 1.0 - x, 1.0 - y), [90, 90, 90, 255]);
        }
    }

    #[test]
    fn obrocone_zdjecie_ma_przezroczyste_rogi_i_gladka_krawedz() {
        let z = zdjecie(600, 400);
        for (poziomo, kat) in [(false, 30.0f32), (false, -30.0), (true, 30.0), (false, 45.0)] {
            let obrobka = Obrobka { kat, poziomo, pionowo: false };
            let o = obrobiony(&z, (600, 400), obrobka, 5000);
            let (sin, cos) = kat.to_radians().abs().sin_cos();
            assert!((o.0 as f32 - (600.0 * cos + 400.0 * sin)).abs() <= 1.0 && (o.1 as f32 - (600.0 * sin + 400.0 * cos)).abs() <= 1.0);
            for (x, y) in [(0.01, 0.01), (0.99, 0.01), (0.01, 0.99), (0.99, 0.99)] {
                assert_eq!(punkt(&o, x, y)[3], 0, "{kat}");
            }
            assert_eq!(punkt(&o, 0.5, 0.5)[3], 255);
            // Środek czerwonej ćwiartki, ręcznie obrócony wokół środka.
            let (dx, dy) = (if poziomo { 150.0 } else { -150.0 }, -100.0f32);
            let (sin, cos) = kat.to_radians().sin_cos();
            let (x, y) = (cos * dx - sin * dy, sin * dx + cos * dy);
            assert_eq!(punkt(&o, 0.5 + x / o.0 as f32, 0.5 + y / o.1 as f32), [0, 0, 200, 255], "{kat} {poziomo}");
            let krawedz = o.2.as_chunks::<4>().0.iter().filter(|p| !matches!(p[3], 0 | 255));
            // Kolor na krawędzi jest pełny, blednie tylko krycie.
            assert!(krawedz.clone().count() > 500 && krawedz.clone().all(|p| p[2] >= 90));
        }
        let maly = obrobiony(&z, (600, 400), Obrobka { kat: 10.0, ..Obrobka::default() }, 200);
        assert_eq!((maly.0, maly.0 > maly.1), (200, true));
    }
}
