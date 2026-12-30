//! Kadr jako ułamki zdjęcia, obróconego już zgodnie z zapisem aparatu: 0..1 w poziomie i w pionie.

/// Co ma się znaleźć na odbitce.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Kadrowanie {
    /// Klient niczego nie ustawił: wysyłamy całe zdjęcie, a kadruje laborant.
    #[default]
    Cale,
    Wytnij(Kadr),
    /// Całe zdjęcie na odbitce, z białymi paskami po dwóch stronach. `w_poprzek`: poziome
    /// zdjęcie leży na pionowej odbitce albo pionowe na poziomej.
    Pelny { w_poprzek: bool },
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
}

/// Ramka nie może być mniejsza niż ta część największej możliwej.
const NAJMNIEJSZA: f32 = 0.25;

impl Kadr {
    /// Czy cały leży w zdjęciu. Dla kadru wczytanego z pliku.
    pub fn poprawny(&self) -> bool {
        const LUZ: f32 = 1e-3;
        let os = |od: f32, ile: f32| od >= -LUZ && ile > 0.0 && od + ile <= 1.0 + LUZ;
        os(self.x, self.szer) && os(self.y, self.wys)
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

    /// Czy to ramka proponowana przez program, z dokładnością do zaokrągleń.
    pub fn jest_domyslny(self, proporcja_zdjecia: f32, proporcja_odbitki: f32) -> bool {
        let d = Self::domyslny(proporcja_zdjecia, proporcja_odbitki);
        let blisko = |a: f32, b: f32| (a - b).abs() < 1e-4;
        blisko(self.x, d.x) && blisko(self.y, d.y) && blisko(self.szer, d.szer) && blisko(self.wys, d.wys)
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
        }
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
