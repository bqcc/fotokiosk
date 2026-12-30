//! Podgląd rzeczywisty: odbitki narysowane w prawdziwej wielkości, jedna obok drugiej, od
//! najmniejszej. Nie mieszczą się naraz na ekranie, więc przesuwają się w poziomie.

use crate::Prostokat;

/// Ekran kiosku ma ok. 52,5 x 29,6 cm (zmierzył właściciel). To typowy panel 23,8 cala:
/// 527,04 x 296,46 mm i 1920 x 1080 pikseli.
pub const PIKSELE_NA_MM: f32 = 1920.0 / 527.04;

/// Przed pierwszą i za ostatnią odbitką.
const BRZEG: f32 = 40.0;
const ODSTEP: f32 = 28.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Tasma {
    /// We współrzędnych całej taśmy, w całych pikselach. Dolne krawędzie leżą na jednej linii,
    /// a odbitka wyższa od ekranu zaczyna się u góry i jej dołu nie widać.
    pub odbitki: Vec<Prostokat>,
    pub szerokosc: f32,
    okno: f32,
    /// Przewinięcia, przy których zatrzymują się przyciski.
    postoje: Vec<f32>,
}

impl Tasma {
    /// `wymiary`: dłuższy i krótszy bok każdej odbitki w pikselach. Odbitka stoi pionowo, jeśli
    /// tak się mieści, bo wtedy więcej ich widać naraz. Większe leżą.
    pub fn nowa(wymiary: &[(f32, f32)], szerokosc_okna: f32, wysokosc_okna: f32) -> Self {
        let mut x = BRZEG;
        let mut odbitki: Vec<_> = wymiary
            .iter()
            .map(|&(dluzszy, krotszy)| {
                let (szer, wys) = if dluzszy <= wysokosc_okna { (krotszy, dluzszy) } else { (dluzszy, krotszy) };
                let (szer, wys) = (szer.round(), wys.round());
                let pole = Prostokat { x, y: (wysokosc_okna - wys).max(0.0).floor(), szer, wys };
                x += szer + ODSTEP;
                pole
            })
            .collect();
        let zajete = x - ODSTEP + BRZEG;
        // Kilka małych odbitek stoi na środku ekranu.
        let luz = ((szerokosc_okna - zajete) / 2.0).floor().max(0.0);
        odbitki.iter_mut().for_each(|o| o.x += luz);

        let mut t = Self { odbitki, szerokosc: zajete.max(szerokosc_okna), okno: szerokosc_okna, postoje: vec![0.0] };
        // Każdy następny postój pokazuje na środku pierwszą odbitkę, której nie było widać w całości.
        let mut tu = 0.0;
        while let Some(i) = (0..t.odbitki.len()).find(|&i| t.odbitki[i].x + t.odbitki[i].szer > tu + t.okno) {
            let dalej = t.na_srodku(i);
            if dalej <= tu {
                break;
            }
            t.postoje.push(dalej);
            tu = dalej;
        }
        t
    }

    fn na_srodku(&self, i: usize) -> f32 {
        let o = self.odbitki[i];
        (o.x + o.szer / 2.0 - self.okno / 2.0).round().clamp(0.0, self.szerokosc - self.okno)
    }

    /// Dokąd jedzie przycisk „Większe”. `None`: większych już nie ma.
    pub fn wieksze(&self, przewiniecie: f32) -> Option<f32> {
        self.postoje.iter().copied().find(|&p| p > przewiniecie + 1.0)
    }

    pub fn mniejsze(&self, przewiniecie: f32) -> Option<f32> {
        self.postoje.iter().rev().copied().find(|&p| p < przewiniecie - 1.0)
    }

    pub fn widac_cala(&self, i: usize, przewiniecie: f32) -> bool {
        let o = self.odbitki[i];
        o.x >= przewiniecie && o.x + o.szer <= przewiniecie + self.okno
    }

    /// Przewinięcie, przy którym odbitkę widać na całą szerokość. Bez potrzeby nic się nie rusza.
    pub fn pokaz(&self, i: usize, przewiniecie: f32) -> f32 {
        if self.widac_cala(i, przewiniecie) { przewiniecie } else { self.na_srodku(i) }
    }
}

#[cfg(test)]
mod testy {
    use super::*;
    use crate::produkty;

    /// Miejsce na odbitki na kiosku: ekran bez belek i pola z papierami.
    const OKNO: (f32, f32) = (1920.0, 770.0);

    fn prawdziwa() -> (Vec<String>, Tasma) {
        let p = produkty::wczytaj(
            include_str!("../../../konfiguracja/produkty-spc.csv"),
            include_str!("../../../konfiguracja/kanaly.csv"),
        );
        let p = p.unwrap();
        let formaty = produkty::formaty(&p);
        let wymiary: Vec<_> = formaty
            .iter()
            .map(|f| (f.produkty[0].dluzszy_mm * PIKSELE_NA_MM, f.produkty[0].krotszy_mm * PIKSELE_NA_MM))
            .collect();
        (formaty.iter().map(|f| f.nazwa.to_string()).collect(), Tasma::nowa(&wymiary, OKNO.0, OKNO.1))
    }

    #[test]
    fn centymetr_na_ekranie_to_centymetr() {
        // 10x15 z zakładu ma 152 x 100 mm.
        let (nazwy, t) = prawdziwa();
        let o = t.odbitki[nazwy.iter().position(|n| n == "10x15").unwrap()];
        let cm = |piksele: f32| piksele / 1920.0 * 52.7;
        assert!((cm(o.szer) - 10.0).abs() < 0.05 && (cm(o.wys) - 15.2).abs() < 0.05, "{o:?}");
        // Pomiar właściciela, 52,5 x 29,6 cm, zgadza się z panelem 23,8 cala.
        assert!((1920.0 / PIKSELE_NA_MM - 525.0).abs() < 3.0 && (1080.0 / PIKSELE_NA_MM - 296.0).abs() < 3.0);
    }

    #[test]
    fn na_poczatku_widac_cztery_najmniejsze_i_kawalek_nastepnej() {
        let (nazwy, t) = prawdziwa();
        let cale: Vec<_> = (0..nazwy.len()).filter(|&i| t.widac_cala(i, 0.0)).map(|i| nazwy[i].as_str()).collect();
        assert_eq!(cale, ["9x13", "10x15", "13x18", "15x21"]);
        assert!(t.odbitki[4].x < OKNO.0 - 30.0, "nie widać, że jest coś dalej");
        for (o, nazwa) in t.odbitki.iter().zip(&nazwy) {
            let wystaje = o.y + o.wys > OKNO.1;
            assert_eq!(wystaje, nazwa.starts_with("30x"), "{nazwa} {o:?}");
            assert!(wystaje || o.y + o.wys == OKNO.1);
            assert!(o.y >= 0.0);
        }
    }

    #[test]
    fn przyciski_dochodza_do_kazdej_odbitki_i_wracaja() {
        let (_, t) = prawdziwa();
        let (mut tu, mut widziane) = (0.0, vec![false; t.odbitki.len()]);
        let mut zapisz = |tu| (0..t.odbitki.len()).filter(|&i| t.widac_cala(i, tu)).for_each(|i| widziane[i] = true);
        zapisz(tu);
        while let Some(dalej) = t.wieksze(tu) {
            assert!(dalej > tu && dalej <= t.szerokosc - OKNO.0);
            tu = dalej;
            zapisz(tu);
        }
        assert!(widziane.iter().all(|&w| w), "{widziane:?}");
        while let Some(wstecz) = t.mniejsze(tu) {
            assert!(wstecz < tu);
            tu = wstecz;
        }
        assert_eq!(tu, 0.0);
        // Dotknięta odbitka, której widać kawałek, wjeżdża cała. Widoczna stoi w miejscu.
        assert_eq!(t.pokaz(1, 0.0), 0.0);
        assert!(t.widac_cala(4, t.pokaz(4, 0.0)));
    }

    #[test]
    fn kilka_malych_stoi_na_srodku() {
        let t = Tasma::nowa(&[(400.0, 300.0), (500.0, 360.0)], 1920.0, 766.0);
        assert_eq!((t.wieksze(0.0), t.mniejsze(0.0), t.szerokosc), (None, None, 1920.0));
        let ostatnia = t.odbitki[1];
        assert!((t.odbitki[0].x - (1920.0 - ostatnia.x - ostatnia.szer)).abs() <= 1.0);
        let pusta = Tasma::nowa(&[], 1920.0, 766.0);
        assert_eq!((pusta.wieksze(0.0), pusta.szerokosc), (None, 1920.0));
    }
}
