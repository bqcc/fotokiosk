//! Kadr jako ułamki zdjęcia, obróconego już zgodnie z zapisem aparatu: 0..1 w poziomie i w pionie.
//! Gdy klient obrócił zdjęcie suwakiem, ramka stoi nadal prosto. Opis jest w [`crate::obrobka`].

use crate::obrobka::Obrot;

/// Co ma się znaleźć na odbitce.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Kadrowanie {
    /// Klient niczego nie ustawił: wysyłamy całe zdjęcie, a kadruje laborant.
    #[default]
    Cale,
    Wytnij(Kadr),
    /// Całe zdjęcie na odbitce, z białymi paskami po dwóch stronach. `w_poprzek`: poziome
    /// zdjęcie leży na pionowej odbitce albo pionowe na poziomej. `kadr`: zamiast całego zdjęcia
    /// ten jego kawałek, o dowolnej proporcji.
    Pelny { w_poprzek: bool, kadr: Option<Kadr> },
}

/// Czy to, co ma leżeć całe na odbitce, kładzie ją poziomo. Ekran i plik do druku liczą tę
/// proporcję osobno, więc kwadrat nie może zależeć od ostatniej cyfry.
pub fn kladzie_poziomo(proporcja: f64) -> bool {
    proporcja > 0.999
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kadr {
    pub x: f32,
    pub y: f32,
    pub szer: f32,
    pub wys: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Uchwyt {
    /// Przesuwa całą ramkę.
    Srodek,
    /// Zmienia wielkość. `prawy` i `dolny` mówią, za który róg trzyma palec.
    Rog { prawy: bool, dolny: bool },
    /// Przesuwa jeden bok. Tylko w kadrze bez proporcji.
    Bok(Bok),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bok {
    Lewy,
    Prawy,
    Gorny,
    Dolny,
}

/// Ramka nie może być mniejsza niż ta część największej możliwej.
const NAJMNIEJSZA: f32 = 0.25;
/// Najkrótszy bok kadru bez proporcji, jako część boku zdjęcia.
const NAJKROTSZY: f32 = 0.1;
/// Dalej od zdjęcia nie sięgnie żadna ramka, także przy obróconym.
const NAJDALEJ: f32 = 10.0;

impl Kadr {
    /// Czy cały leży w zdjęciu. Dla kadru wczytanego z pliku.
    pub fn poprawny(&self) -> bool {
        const LUZ: f32 = 1e-3;
        let os = |od: f32, ile: f32| od >= -LUZ && ile > 0.0 && od + ile <= 1.0 + LUZ;
        os(self.x, self.szer) && os(self.y, self.wys)
    }

    /// To samo dla kadru obróconego zdjęcia. Dokładne miejsce ustala dopiero [`Kadr::dopasowany`].
    pub fn sensowny(&self) -> bool {
        [self.x, self.y, self.szer, self.wys].iter().all(|v| v.abs() <= NAJDALEJ) && self.szer > 0.0 && self.wys > 0.0
    }

    /// Ten sam kawałek na zdjęciu odbitym w lustrze.
    pub fn odbity(self, poziomo: bool) -> Self {
        if poziomo { Self { x: 1.0 - self.x - self.szer, ..self } } else { Self { y: 1.0 - self.y - self.wys, ..self } }
    }

    /// Kadr w całości na obróconym zdjęciu, bez pustych rogów. Jeśli trzeba, mniejszy i
    /// przesunięty, ale zawsze o tej samej proporcji.
    pub fn dopasowany(self, o: &Obrot) -> Self {
        /// Mniejsza różnica to zaokrąglenie, a nie powód, żeby ruszyć ramkę klienta.
        const LUZ: f64 = 1e-6;
        let (szer, wys) = (f64::from(self.szer), f64::from(self.wys));
        let (a, b) = o.zasieg(szer, wys);
        let skala = (1.0 / a).min(1.0 / b).min(1.0);
        let srodek = (f64::from(self.x) + szer / 2.0 - 0.5, f64::from(self.y) + wys / 2.0 - 0.5);
        let na_zdjeciu = o.wzdluz_zdjecia(srodek.0, srodek.1);
        let os = |gdzie: f64, ile: f64| {
            let wolne = (0.5 - ile * skala / 2.0).max(0.0);
            gdzie.clamp(-wolne, wolne)
        };
        let nowy = (os(na_zdjeciu.0, a), os(na_zdjeciu.1, b));
        if skala > 1.0 - LUZ && (nowy.0 - na_zdjeciu.0).abs() < LUZ && (nowy.1 - na_zdjeciu.1).abs() < LUZ {
            return self;
        }
        let (x, y) = o.na_ekranie(nowy.0, nowy.1);
        let (szer, wys) = (szer * skala, wys * skala);
        Self {
            x: (x + 0.5 - szer / 2.0) as f32,
            y: (y + 0.5 - wys / 2.0) as f32,
            szer: szer as f32,
            wys: wys as f32,
        }
    }

    /// Kadr w podanych granicach: najpierw przesunięty, a gdy jest od nich większy, przycięty.
    pub fn w_granicach(self, g: Kadr) -> Self {
        let os = |od: f32, ile: f32, g_od: f32, g_ile: f32| {
            let ile = ile.min(g_ile);
            (od.min(g_od + g_ile - ile).max(g_od), ile)
        };
        let ((x, szer), (y, wys)) = (os(self.x, self.szer, g.x, g.szer), os(self.y, self.wys, g.y, g.wys));
        Self { x, y, szer, wys }
    }

    /// Największy kadr o proporcji odbitki, pośrodku zdjęcia.
    pub fn domyslny(proporcja_zdjecia: f32, proporcja_odbitki: f32) -> Self {
        let (szer, wys) = if proporcja_zdjecia > proporcja_odbitki {
            (proporcja_odbitki / proporcja_zdjecia, 1.0)
        } else {
            (1.0, proporcja_zdjecia / proporcja_odbitki)
        };
        Self { x: (1.0 - szer) / 2.0, y: (1.0 - wys) / 2.0, szer, wys }
    }

    /// Ramka przestawiona z poziomu na pion albo odwrotnie: `proporcja_odbitki` jest już ta nowa.
    /// Zostaje w tym samym miejscu i zajmuje taką samą część największej możliwej ramki.
    pub fn przestawiony(self, proporcja_zdjecia: f32, proporcja_odbitki: f32) -> Self {
        // Większy bok największej możliwej ramki to zawsze 1.
        let skala = self.szer.max(self.wys);
        let najwiekszy = Self::domyslny(proporcja_zdjecia, proporcja_odbitki);
        let (szer, wys) = (najwiekszy.szer * skala, najwiekszy.wys * skala);
        let os = |od: f32, stary: f32, nowy: f32| (od + (stary - nowy) / 2.0).min(1.0 - nowy).max(0.0);
        Self { x: os(self.x, self.szer, szer), y: os(self.y, self.wys, wys), szer, wys }
    }

    /// Kadr bez proporcji położony na bok wokół swojego środka. Gdy się nie mieści w
    /// `granice`, jest mniejszy, ale o tej samej proporcji.
    pub fn polozony(self, proporcja_zdjecia: f32, granice: Self) -> Self {
        let (szer, wys) = (self.wys / proporcja_zdjecia, self.szer * proporcja_zdjecia);
        let skala = (granice.szer / szer).min(granice.wys / wys).min(1.0);
        let (szer, wys) = (szer * skala, wys * skala);
        let (x, y) = (self.x + (self.szer - szer) / 2.0, self.y + (self.wys - wys) / 2.0);
        Self { x, y, szer, wys }.w_granicach(granice)
    }

    /// Czy to ramka proponowana przez program, z dokładnością do zaokrągleń.
    pub fn jest_domyslny(self, proporcja_zdjecia: f32, proporcja_odbitki: f32) -> bool {
        self.prawie(Self::domyslny(proporcja_zdjecia, proporcja_odbitki))
    }

    /// Ruch palca o `dx`, `dy` (ułamki zdjęcia). Ramka zachowuje proporcję
    /// i nigdy nie wychodzi poza zdjęcie.
    pub fn przeciagnij(self, uchwyt: Uchwyt, dx: f32, dy: f32) -> Self {
        match uchwyt {
            Uchwyt::Srodek => Self {
                x: (self.x + dx).clamp(0.0, 1.0 - self.szer),
                y: (self.y + dy).clamp(0.0, 1.0 - self.wys),
                ..self
            },
            Uchwyt::Rog { prawy, dolny } => {
                // Przeciwległy róg stoi w miejscu.
                let stale_x = if prawy { self.x } else { self.x + self.szer };
                let stale_y = if dolny { self.y } else { self.y + self.wys };
                let miejsce_x = if prawy { 1.0 - stale_x } else { stale_x };
                let miejsce_y = if dolny { 1.0 - stale_y } else { stale_y };
                let na_zewnatrz_x = if prawy { dx } else { -dx };
                let na_zewnatrz_y = if dolny { dy } else { -dy };
                // Średnia z obu osi: róg idzie za palcem także przy ruchu tylko w jednej.
                let skala = 1.0 + (na_zewnatrz_x / self.szer + na_zewnatrz_y / self.wys) / 2.0;
                let najwieksza = (miejsce_x / self.szer).min(miejsce_y / self.wys);
                // Większy bok największej możliwej ramki to zawsze 1.
                let najmniejsza = (NAJMNIEJSZA / self.szer.max(self.wys)).min(najwieksza);
                let skala = skala.clamp(najmniejsza, najwieksza);
                if skala == 1.0 {
                    // Bez tego zaokrąglenia udawałyby ruch, którego klient nie zrobił.
                    return self;
                }
                let (szer, wys) = (self.szer * skala, self.wys * skala);
                Self {
                    x: if prawy { stale_x } else { stale_x - szer }.max(0.0),
                    y: if dolny { stale_y } else { stale_y - wys }.max(0.0),
                    szer,
                    wys,
                }
            }
            Uchwyt::Bok(_) => self,
        }
    }

    /// To samo na zdjęciu obróconym suwakiem: ramka zatrzymuje się na jego krawędziach. Jest już
    /// do niego dopasowana.
    pub fn przeciagnij_na_obroconym(self, uchwyt: Uchwyt, dx: f32, dy: f32, o: &Obrot) -> Self {
        if o.prosto() {
            return self.przeciagnij(uchwyt, dx, dy);
        }
        match uchwyt {
            Uchwyt::Srodek => Self { x: self.x + dx, y: self.y + dy, ..self }.dopasowany(o),
            Uchwyt::Rog { prawy, dolny } => {
                let (szer, wys) = (f64::from(self.szer), f64::from(self.wys));
                let (w_prawo, w_dol) = (if prawy { 1.0 } else { -1.0 }, if dolny { 1.0 } else { -1.0 });
                // Przeciwległy róg stoi w miejscu, a od niego rosną dwa boki.
                let stale_x = f64::from(self.x) + if prawy { 0.0 } else { szer };
                let stale_y = f64::from(self.y) + if dolny { 0.0 } else { wys };
                let stale = o.na_zdjeciu(stale_x, stale_y);
                let (bok_x, bok_y) = (szer * w_prawo, wys * w_dol);
                let do_rogow = [(bok_x, 0.0), (0.0, bok_y), (bok_x, bok_y)].map(|(x, y)| o.wzdluz_zdjecia(x, y));
                // Ile razy można wydłużyć bok, zanim jego koniec dojdzie do krawędzi zdjęcia.
                let os = |od: f64, ile: f64| match ile {
                    i if i > 0.0 => (1.0 - od).max(0.0) / i,
                    i if i < 0.0 => od.max(0.0) / -i,
                    _ => f64::INFINITY,
                };
                let najwieksza = do_rogow.iter().map(|r| os(stale.0, r.0).min(os(stale.1, r.1))).fold(f64::INFINITY, f64::min);
                let najmniejsza = (f64::from(NAJMNIEJSZA) / szer.max(wys)).min(najwieksza);
                let skala = 1.0 + (f64::from(dx) / bok_x + f64::from(dy) / bok_y) / 2.0;
                let skala = skala.max(najmniejsza).min(najwieksza);
                let (szer, wys) = (szer * skala, wys * skala);
                let nowy = Self {
                    x: (if prawy { stale_x } else { stale_x - szer }) as f32,
                    y: (if dolny { stale_y } else { stale_y - wys }) as f32,
                    szer: szer as f32,
                    wys: wys as f32,
                };
                nowy.dopasowany(o)
            }
            Uchwyt::Bok(_) => self,
        }
    }

    /// Ruch ramki, która nie trzyma żadnej proporcji. Może wyjść na białe rogi obróconego
    /// zdjęcia, ale nie poza `granice`.
    pub fn przeciagnij_dowolnie(self, uchwyt: Uchwyt, dx: f32, dy: f32, granice: Kadr) -> Self {
        let k = self.w_granicach(granice);
        let (lewy, prawy, gorny, dolny) = match uchwyt {
            Uchwyt::Srodek => return Self { x: k.x + dx, y: k.y + dy, ..k }.w_granicach(granice),
            Uchwyt::Rog { prawy, dolny } => (!prawy, prawy, !dolny, dolny),
            Uchwyt::Bok(b) => (b == Bok::Lewy, b == Bok::Prawy, b == Bok::Gorny, b == Bok::Dolny),
        };
        let os = |(od, ile): (f32, f32), blizszy: bool, dalszy: bool, ruch: f32, (g_od, g_ile): (f32, f32)| {
            let najmniej = NAJKROTSZY.min(ile);
            if blizszy {
                let koniec = od + ile;
                let od = (od + ruch).min(koniec - najmniej).max(g_od);
                (od, koniec - od)
            } else if dalszy {
                (od, (ile + ruch).min(g_od + g_ile - od).max(najmniej))
            } else {
                (od, ile)
            }
        };
        let (x, szer) = os((k.x, k.szer), lewy, prawy, dx, (granice.x, granice.szer));
        let (y, wys) = os((k.y, k.wys), gorny, dolny, dy, (granice.y, granice.wys));
        Self { x, y, szer, wys }
    }

    /// Ten sam kadr z dokładnością do zaokrągleń.
    pub fn prawie(self, inny: Kadr) -> bool {
        let blisko = |a: f32, b: f32| (a - b).abs() < 1e-4;
        blisko(self.x, inny.x) && blisko(self.y, inny.y) && blisko(self.szer, inny.szer) && blisko(self.wys, inny.wys)
    }
}

#[cfg(test)]
mod testy {
    use super::*;

    const ROGI: [Uchwyt; 4] = [
        Uchwyt::Rog { prawy: false, dolny: false },
        Uchwyt::Rog { prawy: true, dolny: false },
        Uchwyt::Rog { prawy: false, dolny: true },
        Uchwyt::Rog { prawy: true, dolny: true },
    ];

    fn sprawdz(k: Kadr, zdjecie: f32, odbitka: f32) {
        let e = 1e-4;
        assert!(k.x >= -e && k.y >= -e && k.x + k.szer <= 1.0 + e && k.y + k.wys <= 1.0 + e, "{k:?}");
        let proporcja = k.szer * zdjecie / k.wys;
        assert!((proporcja / odbitka - 1.0).abs() < 1e-3, "{k:?} {proporcja}");
        assert!(k.szer.max(k.wys) >= NAJMNIEJSZA - e, "{k:?}");
    }

    #[test]
    fn telefon_4_3_na_10x15_traci_gore_i_dol() {
        let k = Kadr::domyslny(4.0 / 3.0, 152.0 / 100.0);
        assert_eq!((k.x, k.szer), (0.0, 1.0));
        assert!((k.wys - 0.877).abs() < 0.001);
        // W poziomie nie ma gdzie przesunąć, w pionie zatrzymuje się na krawędzi.
        let p = k.przeciagnij(Uchwyt::Srodek, 0.5, 0.5);
        assert_eq!(p.x, 0.0);
        assert!((p.y + p.wys - 1.0).abs() < 1e-6);
    }

    #[test]
    fn ruch_w_strone_bez_miejsca_nie_zmienia_kadru() {
        // Na tym opiera się „klient nie ruszył ramki, wysyłamy całe zdjęcie”.
        for zdjecie in [0.75, 4.0 / 3.0, 1.0, 0.6667, 1.7778] {
            for odbitka in [1.0 / 1.52, 1.52, 1.348, 0.7417] {
                let k = Kadr::domyslny(zdjecie, odbitka);
                let (dx, dy) = if k.szer == 1.0 { (0.3, 0.0) } else { (0.0, -0.3) };
                assert_eq!(k.przeciagnij(Uchwyt::Srodek, dx, dy), k, "{zdjecie} {odbitka}");
                for rog in ROGI {
                    assert_eq!(k.przeciagnij(rog, 0.0, 0.0), k, "{zdjecie} {odbitka}");
                }
            }
        }
    }

    #[test]
    fn kazdy_ruch_zostawia_poprawny_kadr() {
        for zdjecie in [4.0 / 3.0, 0.75, 1.0, 3.0, 0.3, 1.52] {
            for odbitka in [1.52, 1.0 / 1.52, 1.348, 1.0] {
                let mut k = Kadr::domyslny(zdjecie, odbitka);
                sprawdz(k, zdjecie, odbitka);
                let mut los = 12345u32;
                for i in 0..2000 {
                    let mut l = || {
                        los = los.wrapping_mul(1664525).wrapping_add(1013904223);
                        (los >> 16) as f32 / 65535.0 - 0.5
                    };
                    let uchwyt = if i % 3 == 0 { Uchwyt::Srodek } else { ROGI[i % 4] };
                    k = k.przeciagnij(uchwyt, l(), l());
                    sprawdz(k, zdjecie, odbitka);
                }
            }
        }
    }

    /// Wszystkie rogi ramki leżą na obróconym zdjęciu, więc na odbitce nie ma pustych miejsc.
    fn na_zdjeciu(k: Kadr, o: &Obrot) -> bool {
        let (x, y, szer, wys) = (f64::from(k.x), f64::from(k.y), f64::from(k.szer), f64::from(k.wys));
        [(x, y), (x + szer, y), (x, y + wys), (x + szer, y + wys)].into_iter().all(|(x, y)| {
            let (a, b) = o.na_zdjeciu(x, y);
            let os = |v: f64| (-1e-4..=1.0 + 1e-4).contains(&v);
            os(a) && os(b)
        })
    }

    #[test]
    fn ramka_na_obroconym_zdjeciu_nie_ma_pustych_rogow() {
        for zdjecie in [4.0 / 3.0, 0.75, 1.0, 3.0, 0.3] {
            for odbitka in [1.52, 1.0 / 1.52, 1.0] {
                for kat in [0.0, 0.3, -3.0, 12.5, -30.0, 45.0] {
                    let o = Obrot::nowy(zdjecie, kat);
                    let proporcja = |k: Kadr| assert!((k.szer * zdjecie / k.wys / odbitka - 1.0).abs() < 1e-3, "{k:?}");
                    let domyslny = Kadr::domyslny(zdjecie, odbitka);
                    let mut k = domyslny.dopasowany(&o);
                    assert!(na_zdjeciu(k, &o), "{zdjecie} {odbitka} {kat}: {k:?}");
                    assert_eq!(kat == 0.0, k == domyslny);
                    // Drugie dopasowanie niczego już nie rusza.
                    assert_eq!(k.dopasowany(&o), k);
                    let mut los = 12345u32;
                    for i in 0..500 {
                        let mut l = || {
                            los = los.wrapping_mul(1664525).wrapping_add(1013904223);
                            (los >> 16) as f32 / 65535.0 - 0.5
                        };
                        let uchwyt = if i % 3 == 0 { Uchwyt::Srodek } else { ROGI[i % 4] };
                        k = k.przeciagnij_na_obroconym(uchwyt, l(), l(), &o);
                        assert!(na_zdjeciu(k, &o), "{zdjecie} {odbitka} {kat} {uchwyt:?}: {k:?}");
                        proporcja(k);
                        assert!(k.szer > 0.01 && k.wys > 0.01);
                    }
                }
            }
        }
    }

    #[test]
    fn rog_na_obroconym_zostawia_przeciwlegly_w_miejscu() {
        let o = Obrot::nowy(1.5, 10.0);
        let k = Kadr { x: 0.3, y: 0.3, szer: 0.3, wys: 0.3 };
        assert_eq!(k.dopasowany(&o), k);
        let m = k.przeciagnij_na_obroconym(ROGI[3], 0.1, 0.1, &o);
        assert!((m.x - 0.3).abs() < 1e-6 && (m.y - 0.3).abs() < 1e-6 && (m.szer - 0.4).abs() < 1e-5, "{m:?}");
        let m = k.przeciagnij_na_obroconym(ROGI[0], 0.05, 0.05, &o);
        assert!((m.x + m.szer - 0.6).abs() < 1e-5 && (m.szer - 0.25).abs() < 1e-5, "{m:?}");
    }

    #[test]
    fn kadr_bez_proporcji() {
        let g = Kadr { x: 0.0, y: 0.0, szer: 1.0, wys: 1.0 };
        // Bok rusza tylko siebie.
        let k = g.przeciagnij_dowolnie(Uchwyt::Bok(Bok::Lewy), 0.3, 0.9, g);
        assert!(k.prawie(Kadr { x: 0.3, szer: 0.7, ..g }), "{k:?}");
        let k = k.przeciagnij_dowolnie(Uchwyt::Bok(Bok::Dolny), 0.3, -0.5, g);
        assert!(k.prawie(Kadr { x: 0.3, y: 0.0, szer: 0.7, wys: 0.5 }), "{k:?}");
        // Róg rusza dwa boki, każdy po swojemu. Środek przesuwa całą ramkę do krawędzi.
        let k = k.przeciagnij_dowolnie(ROGI[3], -0.2, 0.1, g);
        assert!(k.prawie(Kadr { x: 0.3, y: 0.0, szer: 0.5, wys: 0.6 }), "{k:?}");
        let k = k.przeciagnij_dowolnie(Uchwyt::Srodek, -2.0, 2.0, g);
        assert!(k.prawie(Kadr { x: 0.0, y: 0.4, szer: 0.5, wys: 0.6 }), "{k:?}");

        for kat in [0.0, 15.0, -45.0] {
            let g = Obrot::nowy(0.75, kat).granice();
            let (mut k, mut los) = (g, 99u32);
            for i in 0..2000 {
                let mut l = || {
                    los = los.wrapping_mul(1664525).wrapping_add(1013904223);
                    (los >> 16) as f32 / 65535.0 - 0.5
                };
                let boki = [Bok::Lewy, Bok::Prawy, Bok::Gorny, Bok::Dolny];
                let uchwyt = [Uchwyt::Srodek, ROGI[i % 4], Uchwyt::Bok(boki[i / 4 % 4])][i % 3];
                k = k.przeciagnij_dowolnie(uchwyt, l(), l(), g);
                assert!(k.w_granicach(g).prawie(k) && k.sensowny(), "{k:?}");
                assert!(k.szer >= NAJKROTSZY - 1e-4 && k.wys >= NAJKROTSZY - 1e-4, "{k:?}");
            }
        }
        // Położony na bok zachowuje wielkość na odbitce, a większy od zdjęcia się zmniejsza.
        let k = Kadr { x: 0.2, y: 0.3, szer: 0.4, wys: 0.2 }.polozony(2.0, g);
        assert!(k.prawie(Kadr { x: 0.35, y: 0.0, szer: 0.1, wys: 0.8 }), "{k:?}");
        assert!(g.polozony(2.0, g).prawie(Kadr { x: 0.375, y: 0.0, szer: 0.25, wys: 1.0 }));
        // Po zmniejszeniu kąta ramka wraca na zdjęcie, a nie znika.
        let daleko = Kadr { x: 1.1, y: -0.3, szer: 0.2, wys: 0.2 };
        assert!(daleko.w_granicach(g).prawie(Kadr { x: 0.8, y: 0.0, szer: 0.2, wys: 0.2 }));
    }

    #[test]
    fn odbicie_kadru() {
        let k = Kadr { x: 0.1, y: 0.2, szer: 0.3, wys: 0.4 };
        assert!(k.odbity(true).prawie(Kadr { x: 0.6, ..k }) && k.odbity(false).prawie(Kadr { y: 0.4, ..k }));
        // Lustro zamienia też kierunek obrotu: ramka dalej obejmuje to samo.
        let (o, w_lustrze) = (Obrot::nowy(1.5, 20.0), Obrot::nowy(1.5, -20.0));
        let duzy = Kadr { x: 0.0, y: 0.1, szer: 0.9, wys: 0.9 };
        assert!(duzy.dopasowany(&o).odbity(true).prawie(duzy.odbity(true).dopasowany(&w_lustrze)));
        assert!(!Kadr { x: f32::NAN, ..k }.sensowny() && !Kadr { szer: 0.0, ..k }.sensowny());
    }

    #[test]
    fn przestawiona_ramka_zostaje_na_swoim_miejscu() {
        for zdjecie in [4.0 / 3.0, 0.75, 1.0, 1.52, 3.0] {
            for odbitka in [1.52, 1.348] {
                // Największa ramka zostaje największa, w obie strony.
                let (poziomo, pionowo) = (Kadr::domyslny(zdjecie, odbitka), Kadr::domyslny(zdjecie, 1.0 / odbitka));
                assert!(poziomo.przestawiony(zdjecie, 1.0 / odbitka).jest_domyslny(zdjecie, 1.0 / odbitka));
                assert!(pionowo.przestawiony(zdjecie, odbitka).jest_domyslny(zdjecie, odbitka));

                // Mała ramka nadal obejmuje to samo miejsce, a przy krawędzi nie wychodzi poza zdjęcie.
                let mala = poziomo.przeciagnij(ROGI[3], -0.6, -0.6);
                let na_srodku = Kadr { x: 0.5 - mala.szer / 2.0, y: 0.5 - mala.wys / 2.0, ..mala };
                let po = na_srodku.przestawiony(zdjecie, 1.0 / odbitka);
                sprawdz(po, zdjecie, 1.0 / odbitka);
                assert!((po.x + po.szer / 2.0 - 0.5).abs() < 1e-5 && (po.y + po.wys / 2.0 - 0.5).abs() < 1e-5);
                for (dx, dy) in [(-1.0, -1.0), (1.0, 1.0), (1.0, -1.0)] {
                    let w_rogu = mala.przeciagnij(Uchwyt::Srodek, dx, dy);
                    sprawdz(w_rogu.przestawiony(zdjecie, 1.0 / odbitka), zdjecie, 1.0 / odbitka);
                }
            }
        }
    }

    #[test]
    fn rog_zostawia_przeciwlegly_w_miejscu() {
        let k = Kadr { x: 0.2, y: 0.2, szer: 0.6, wys: 0.6 };
        let m = k.przeciagnij(ROGI[3], -0.1, -0.1);
        assert_eq!((m.x, m.y), (0.2, 0.2));
        assert!((m.szer - 0.5).abs() < 1e-5);
        let m = k.przeciagnij(ROGI[0], 0.1, 0.1);
        assert!((m.x + m.szer - 0.8).abs() < 1e-5 && (m.szer - 0.5).abs() < 1e-5);
    }
}
