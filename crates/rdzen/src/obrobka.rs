//! Obrót zdjęcia suwakiem i odbicia w lustrze. Najpierw odbicie, potem obrót wokół środka zdjęcia.
//!
//! Ramka kadru się nie obraca: stoi prosto, a zdjęcie obraca się pod nią. Jej współrzędne to
//! nadal ułamki zdjęcia ułożonego prosto. Rogi obróconego zdjęcia sięgają dalej, więc i ramka
//! może wtedy wyjść poza 0..1.

use crate::kadr::Kadr;

/// Dalej zdjęcie przestawia się na bok, a do tego służy obrót ramki.
pub const NAJWIEKSZY_KAT: f32 = 45.0;
/// Tak blisko zera zdjęcie samo staje prosto, bo palec nie trafi w nie co do dziesiątej stopnia.
const PRZY_ZERZE: f32 = 0.3;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Obrobka {
    /// Stopnie, zgodnie z ruchem wskazówek zegara.
    pub kat: f32,
    /// Lewa strona zamieniona z prawą.
    pub poziomo: bool,
    /// Góra zamieniona z dołem.
    pub pionowo: bool,
}

impl Obrobka {
    /// Dla obróbki wczytanej z pliku.
    pub fn poprawna(&self) -> bool {
        self.kat.abs() <= NAJWIEKSZY_KAT
    }
}

/// Kąt z suwaka: co dziesiątą stopnia, z przyciąganiem do zera.
pub fn kat_z_suwaka(kat: f32) -> f32 {
    if kat.abs() < PRZY_ZERZE { 0.0 } else { (kat.clamp(-NAJWIEKSZY_KAT, NAJWIEKSZY_KAT) * 10.0).round() / 10.0 }
}

/// Zdjęcie o znanej proporcji, obrócone o podany kąt. Jednostką jest jego wysokość.
#[derive(Clone, Copy, Debug)]
pub struct Obrot {
    pub proporcja: f64,
    pub sin: f64,
    pub cos: f64,
}

impl Obrot {
    /// `proporcja`: szerokość / wysokość zdjęcia ułożonego prosto.
    pub fn nowy(proporcja: f32, kat: f32) -> Self {
        let (sin, cos) = f64::from(kat).to_radians().sin_cos();
        Self { proporcja: proporcja.into(), sin, cos }
    }

    pub fn prosto(&self) -> bool {
        self.sin == 0.0
    }

    /// Przesunięcie na ekranie -> to samo przesunięcie wzdłuż boków zdjęcia. Ułamki jego boków.
    pub fn wzdluz_zdjecia(&self, dx: f64, dy: f64) -> (f64, f64) {
        let (x, y) = (dx * self.proporcja, dy);
        ((self.cos * x + self.sin * y) / self.proporcja, self.cos * y - self.sin * x)
    }

    /// Przesunięcie wzdłuż boków zdjęcia -> to samo przesunięcie na ekranie.
    pub fn na_ekranie(&self, dx: f64, dy: f64) -> (f64, f64) {
        let (x, y) = (dx * self.proporcja, dy);
        ((self.cos * x - self.sin * y) / self.proporcja, self.cos * y + self.sin * x)
    }

    /// Punkt ekranu -> miejsce na zdjęciu. Poza 0..1 nie ma już zdjęcia.
    pub fn na_zdjeciu(&self, x: f64, y: f64) -> (f64, f64) {
        let (a, b) = self.wzdluz_zdjecia(x - 0.5, y - 0.5);
        (a + 0.5, b + 0.5)
    }

    /// Tyle zajmuje wzdłuż boków zdjęcia prosta ramka o takich bokach.
    pub fn zasieg(&self, szer: f64, wys: f64) -> (f64, f64) {
        let (p, s, c) = (self.proporcja, self.sin.abs(), self.cos);
        (szer * c + wys * s / p, szer * p * s + wys * c)
    }

    /// Najmniejsza prosta ramka, w której mieści się całe obrócone zdjęcie.
    pub fn granice(&self) -> Kadr {
        // Z tej samej zależności: prosta ramka widziana ze zdjęcia i zdjęcie widziane z ekranu.
        let (szer, wys) = self.zasieg(1.0, 1.0);
        let (szer, wys) = (szer as f32, wys as f32);
        Kadr { x: 0.5 - szer / 2.0, y: 0.5 - wys / 2.0, szer, wys }
    }
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn kat_z_suwaka_co_dziesiata_z_przyciaganiem() {
        assert_eq!([0.29, -0.2, 0.34, -7.77, 80.0, -80.0].map(kat_z_suwaka), [0.0, 0.0, 0.3, -7.8, 45.0, -45.0]);
        assert!(!Obrobka { kat: f32::NAN, ..Obrobka::default() }.poprawna());
        assert!(!Obrobka { kat: 45.1, ..Obrobka::default() }.poprawna());
    }

    #[test]
    fn obrot_jest_zgodny_z_ruchem_wskazowek() {
        // Prawy środek zdjęcia obróconego o 30 stopni w prawo jest na ekranie niżej niż środek.
        let o = Obrot::nowy(1.5, 30.0);
        let (x, y) = o.na_ekranie(0.5, 0.0);
        assert!(x > 0.0 && y > 0.0);
        let (a, b) = o.na_zdjeciu(x + 0.5, y + 0.5);
        assert!((a - 1.0).abs() < 1e-9 && (b - 0.5).abs() < 1e-9);
    }

    #[test]
    fn granice_obejmuja_wszystkie_rogi() {
        for proporcja in [1.5, 0.75, 1.0, 3.0] {
            for kat in [-45.0, -10.0, 0.0, 0.3, 20.0, 45.0] {
                let o = Obrot::nowy(proporcja, kat);
                let g = o.granice();
                let rogi = [(-0.5, -0.5), (0.5, -0.5), (-0.5, 0.5), (0.5, 0.5)].map(|(a, b)| o.na_ekranie(a, b));
                let najdalej = |os: fn(&(f64, f64)) -> f64| rogi.iter().map(os).fold(0.0, f64::max) as f32;
                assert!((najdalej(|r| r.0) - g.szer / 2.0).abs() < 1e-5, "{proporcja} {kat}");
                assert!((najdalej(|r| r.1) - g.wys / 2.0).abs() < 1e-5, "{proporcja} {kat}");
            }
            assert_eq!(Obrot::nowy(proporcja, 0.0).granice(), Kadr { x: 0.0, y: 0.0, szer: 1.0, wys: 1.0 });
        }
    }
}
