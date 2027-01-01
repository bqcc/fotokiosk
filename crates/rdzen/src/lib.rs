//! Reguły kiosku bez ekranu, dysku i sieci: produkty, ceny, kadr, wybór klienta,
//! układ zdjęć i rozstrzyganie gestów. Nic tu nie zależy od biblioteki ekranów,
//! więc zmiana GPUI na inną nie rusza tego kodu.

pub mod chmurki;
pub mod daty;
pub mod edycja;
pub mod foldery;
pub mod gesty;
pub mod kadr;
pub mod klawiatura;
pub mod kolejnosc;
pub mod naciskanie;
pub mod obrobka;
pub mod produkty;
pub mod siatka;
pub mod sprawdzanie;
pub mod tasma;
pub mod wybor;
pub mod zaznaczenie;
pub mod zrodla;

/// Prostokąt w pikselach ekranu.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Prostokat {
    pub x: f32,
    pub y: f32,
    pub szer: f32,
    pub wys: f32,
}

impl Prostokat {
    pub fn zawiera(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.szer && y >= self.y && y < self.y + self.wys
    }

    /// Większy o `o` z każdej strony.
    pub fn powieksz(&self, o: f32) -> Prostokat {
        Prostokat { x: self.x - o, y: self.y - o, szer: self.szer + 2.0 * o, wys: self.wys + 2.0 * o }
    }

    /// Największy prostokąt o podanej proporcji (szerokość / wysokość), wyśrodkowany w tym.
    pub fn wpisz(&self, proporcja: f32) -> Prostokat {
        let (szer, wys) = if self.szer / self.wys > proporcja {
            (self.wys * proporcja, self.wys)
        } else {
            (self.szer, self.szer / proporcja)
        };
        Prostokat {
            x: self.x + (self.szer - szer) / 2.0,
            y: self.y + (self.wys - wys) / 2.0,
            szer,
            wys,
        }
    }

    /// Krawędzie na całych pikselach ekranu o podanej skali Windows. Prostokąty o wspólnej
    /// krawędzi nadal się stykają, czego nie daje osobne zaokrąglenie położenia i rozmiaru.
    pub fn zaokraglij(&self, skala: f32) -> Prostokat {
        let z = |v: f32| (v * skala).round() / skala;
        let (x, y) = (z(self.x), z(self.y));
        Prostokat { x, y, szer: z(self.x + self.szer) - x, wys: z(self.y + self.wys) - y }
    }
}
