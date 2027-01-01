//! Co klient zamówił. Kluczem jest zdjęcie i kanał, więc każdy format tego samego
//! zdjęcia ma własną liczbę sztuk i własny kadr, a zmiana formatów nic nie gubi.

use crate::{
    kadr::{Kadr, Kadrowanie, kladzie_poziomo},
    obrobka::{Obrobka, Obrot},
    produkty::{Grosze, Kanal, Produkt},
};
use std::{
    collections::BTreeMap,
    sync::atomic::{AtomicU64, Ordering},
};

/// Numer zdjęcia na liście nośnika. Nie zmienia się przy sortowaniu. Kopia ma numer oryginału,
/// a w najwyższym bajcie swój własny, więc plik i podgląd są wspólne, a zamówienie osobne.
pub type ZdjecieId = u32;

const KOPIA: ZdjecieId = 1 << 24;
/// Tyle razy klient może powielić jedno zdjęcie.
pub const NAJWIECEJ_KOPII: u32 = 99;

/// Zdjęcie, z którego powstała kopia. Oryginał zwraca siebie.
pub fn oryginal(id: ZdjecieId) -> ZdjecieId {
    id % KOPIA
}

/// Miejsce pliku na liście nośnika, to samo dla zdjęcia i jego kopii.
pub fn plik(id: ZdjecieId) -> usize {
    oryginal(id) as usize
}

/// Która to kopia. Zero: oryginał.
pub fn numer_kopii(id: ZdjecieId) -> u32 {
    id / KOPIA
}

pub fn kopia(id: ZdjecieId, numer: u32) -> ZdjecieId {
    oryginal(id) + numer * KOPIA
}

pub const NAJWIECEJ_FORMATOW: usize = 4;
/// Liczba sztuk musi się zmieścić w trzech cyfrach nazwy zdjęcia dla maszyny.
pub const NAJWIECEJ_SZTUK: u32 = 999;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pozycja {
    pub sztuki: u32,
    /// `None`: klient nie ruszył ramki, wysyłamy całe zdjęcie.
    pub kadr: Option<Kadr>,
    /// Całe zdjęcie z białymi paskami. Ramka czeka w `kadr`, aż klient to wyłączy.
    pub pelny: bool,
    /// Klient przestawił ramkę: na poziomym zdjęciu stoi pionowo albo odwrotnie. `kadr` jest
    /// wtedy zawsze podany, bo całego zdjęcia laborant wykadrowałby zwyczajnie.
    pub w_poprzek: bool,
    /// Ramka sprzed przestawienia. Wraca, jeśli klient od razu się rozmyśli.
    pub poprzedni: Option<Kadr>,
    /// Kadr bez proporcji odbitki. Liczy się tylko przy pełnym kadrze. `None`: całe zdjęcie.
    pub swobodny: Option<Kadr>,
    pub obrobka: Obrobka,
}

impl Pozycja {
    /// Szerokość / wysokość odbitki. Układa się tak jak zdjęcie, chyba że klient przestawił ramkę.
    pub fn odbitka(&self, produkt: &Produkt, zdjecie: f32) -> f32 {
        produkt.proporcja((zdjecie >= 1.0) != self.w_poprzek)
    }

    pub fn kadrowanie(&self) -> Kadrowanie {
        match self.kadr {
            _ if self.pelny => Kadrowanie::Pelny { w_poprzek: self.w_poprzek, kadr: self.swobodny },
            Some(kadr) => Kadrowanie::Wytnij(kadr),
            None => Kadrowanie::Cale,
        }
    }

    /// Klient zmienił coś poza liczbą sztuk, więc jest co cofać.
    pub fn zmieniona(&self) -> bool {
        self.kadrowanie() != Kadrowanie::Cale || self.obrobka != Obrobka::default()
    }

    pub fn obrot(&self, zdjecie: f32) -> Obrot {
        Obrot::nowy(zdjecie, self.obrobka.kat)
    }

    /// Ramka o proporcji odbitki i to, czy jest decyzją klienta. Na obróconym zdjęciu nigdy nie
    /// obejmuje pustych rogów.
    pub fn ramka(&self, produkt: &Produkt, zdjecie: f32) -> (Kadr, bool) {
        let kadr = self.kadr.unwrap_or_else(|| Kadr::domyslny(zdjecie, self.odbitka(produkt, zdjecie)));
        (kadr.dopasowany(&self.obrot(zdjecie)), self.kadr.is_some() || self.obrobka.kat != 0.0)
    }

    /// Co przy pełnym kadrze trafi na odbitkę: całe obrócone zdjęcie razem z pustymi rogami albo
    /// jego kawałek.
    pub fn tresc(&self, zdjecie: f32) -> Kadr {
        let granice = self.obrot(zdjecie).granice();
        self.swobodny.map_or(granice, |k| k.w_granicach(granice))
    }

    /// Szerokość / wysokość białej kartki pod pełnym kadrem.
    pub fn kartka(&self, produkt: &Produkt, zdjecie: f32) -> f32 {
        let t = self.tresc(zdjecie);
        produkt.proporcja(kladzie_poziomo(f64::from(t.szer * zdjecie / t.wys)) != self.w_poprzek)
    }

    /// To samo zamówienie na innym papierze. Kadr klienta zostaje w swoim miejscu i dopasowuje
    /// się do nowej odbitki. `None`: do tego trzeba znać proporcje zdjęcia, a jeszcze ich nie ma.
    pub fn na_innym(&self, produkt: &Produkt, zdjecie: Option<f32>) -> Option<Pozycja> {
        let mut nowa = Pozycja { w_poprzek: self.w_poprzek, kadr: None, poprzedni: None, ..*self };
        if let Some(kadr) = self.kadr {
            let zdjecie = zdjecie?;
            let odbitka = nowa.odbitka(produkt, zdjecie);
            let kadr = kadr.przestawiony(zdjecie, odbitka);
            let nietknieta = !nowa.w_poprzek && kadr.jest_domyslny(zdjecie, odbitka);
            nowa.kadr = (!nietknieta).then_some(kadr);
        }
        Some(nowa)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Suma {
    pub zdjecia: usize,
    pub sztuki: u32,
    pub cena: Grosze,
}

#[derive(Clone, Default)]
pub struct Wybor {
    pozycje: BTreeMap<(ZdjecieId, Kanal), Pozycja>,
    wersja: u64,
}

impl Wybor {
    /// Inna po każdej zmianie, więc wystarczy porównać liczby, żeby wiedzieć, czy jest co
    /// zapisać. Nie powtarza się nawet wtedy, gdy klient cofnie zmiany i zrobi inne.
    pub fn wersja(&self) -> u64 {
        self.wersja
    }

    fn zmien(&mut self) -> &mut BTreeMap<(ZdjecieId, Kanal), Pozycja> {
        static OSTATNIA: AtomicU64 = AtomicU64::new(0);
        self.wersja = OSTATNIA.fetch_add(1, Ordering::Relaxed) + 1;
        &mut self.pozycje
    }

    pub fn pozycja(&self, zdjecie: ZdjecieId, kanal: Kanal) -> Option<&Pozycja> {
        self.pozycje.get(&(zdjecie, kanal))
    }

    /// Wszystkie formaty wybrane dla jednego zdjęcia.
    pub fn formaty_zdjecia(
        &self,
        zdjecie: ZdjecieId,
    ) -> impl Iterator<Item = (Kanal, &Pozycja)> + '_ {
        self.pozycje
            .range((zdjecie, 0)..=(zdjecie, Kanal::MAX))
            .map(|(&(_, kanal), p)| (kanal, p))
    }

    /// Dodaje lub odejmuje sztuki. Zero usuwa zaznaczenie.
    pub fn zmien_sztuki(&mut self, zdjecie: ZdjecieId, kanal: Kanal, zmiana: i32) {
        let teraz = self.pozycja(zdjecie, kanal).map_or(0, |p| p.sztuki);
        self.ustaw_sztuki(zdjecie, kanal, teraz.saturating_add_signed(zmiana));
    }

    /// Zero usuwa zaznaczenie.
    pub fn ustaw_sztuki(&mut self, zdjecie: ZdjecieId, kanal: Kanal, sztuki: u32) {
        let (klucz, sztuki) = ((zdjecie, kanal), sztuki.min(NAJWIECEJ_SZTUK));
        if sztuki == 0 {
            self.zmien().remove(&klucz);
        } else {
            self.zmien().entry(klucz).or_default().sztuki = sztuki;
        }
    }

    /// Drugie takie samo zdjęcie, żeby wykadrować je inaczej: jedna sztuka w tym formacie i ramka
    /// na środku. `None`, gdy kopii jest już za dużo.
    pub fn dodaj_kopie(&mut self, zdjecie: ZdjecieId, kanal: Kanal) -> Option<ZdjecieId> {
        let mut numery = (1..=NAJWIECEJ_KOPII).map(|numer| kopia(zdjecie, numer));
        let nowa = numery.find(|&k| self.formaty_zdjecia(k).next().is_none())?;
        self.ustaw_sztuki(nowa, kanal, 1);
        Some(nowa)
    }

    /// Kopie, od najniższych numerów. Kopia bez ani jednej sztuki przestaje istnieć.
    pub fn kopie(&self) -> impl Iterator<Item = ZdjecieId> + '_ {
        let mut poprzednia = 0;
        let zdjecia = self.pozycje.range((KOPIA, 0)..).map(|(&(id, _), _)| id);
        zdjecia.filter(move |&id| std::mem::replace(&mut poprzednia, id) != id)
    }

    pub fn ustaw_kadr(&mut self, zdjecie: ZdjecieId, kanal: Kanal, kadr: Kadr) {
        if let Some(p) = self.zmien().get_mut(&(zdjecie, kanal)) {
            (p.kadr, p.poprzedni) = (Some(kadr), None);
        }
    }

    pub fn ustaw_pelny(&mut self, zdjecie: ZdjecieId, kanal: Kanal, pelny: bool) {
        if let Some(p) = self.zmien().get_mut(&(zdjecie, kanal)) {
            p.pelny = pelny;
        }
    }

    pub fn przelacz_pelny(&mut self, zdjecie: ZdjecieId, kanal: Kanal) {
        let pelny = self.pozycja(zdjecie, kanal).is_some_and(|p| p.pelny);
        self.ustaw_pelny(zdjecie, kanal, !pelny);
    }

    /// Kadr bez proporcji odbitki. `None`: znowu całe zdjęcie.
    pub fn ustaw_swobodny(&mut self, zdjecie: ZdjecieId, kanal: Kanal, kadr: Option<Kadr>) {
        if let Some(p) = self.zmien().get_mut(&(zdjecie, kanal)) {
            p.swobodny = kadr;
        }
    }

    /// To samo co [`Wybor::przestaw_ramke`], ale w kadrze bez proporcji.
    pub fn poloz_swobodny(&mut self, id: ZdjecieId, kanal: Kanal, zdjecie: f32) {
        if let Some(p) = self.zmien().get_mut(&(id, kanal)) {
            p.swobodny = Some(p.tresc(zdjecie).polozony(zdjecie, p.obrot(zdjecie).granice()));
        }
    }

    /// Obrót suwakiem. `zdjecie` to jego szerokość / wysokość.
    pub fn ustaw_kat(&mut self, id: ZdjecieId, kanal: Kanal, kat: f32, zdjecie: f32) {
        let Some(p) = self.zmien().get_mut(&(id, kanal)) else { return };
        p.obrobka.kat = kat;
        if kat == 0.0 {
            // Ramka mogła stać na rogu, którego proste zdjęcie już nie ma.
            let o = Obrot::nowy(zdjecie, 0.0);
            p.kadr = p.kadr.map(|k| k.dopasowany(&o));
            p.poprzedni = p.poprzedni.map(|k| k.dopasowany(&o));
            p.swobodny = p.swobodny.map(|k| k.w_granicach(o.granice()));
        }
    }

    /// Lustrzane odbicie tego, co klient widzi, razem z ramką i obrotem.
    pub fn odbij(&mut self, zdjecie: ZdjecieId, kanal: Kanal, poziomo: bool) {
        let Some(p) = self.zmien().get_mut(&(zdjecie, kanal)) else { return };
        let o = &mut p.obrobka;
        if poziomo { o.poziomo = !o.poziomo } else { o.pionowo = !o.pionowo }
        o.kat = 0.0 - o.kat;
        for kadr in [&mut p.kadr, &mut p.poprzedni, &mut p.swobodny] {
            *kadr = kadr.map(|k| k.odbity(poziomo));
        }
    }

    /// Z powrotem zdjęcie takie jak na nośniku, a na nim ramka proponowana przez program.
    pub fn zresetuj_kadr(&mut self, zdjecie: ZdjecieId, kanal: Kanal) {
        if let Some(p) = self.zmien().get_mut(&(zdjecie, kanal)) {
            *p = Pozycja { sztuki: p.sztuki, ..Pozycja::default() };
        }
    }

    /// Przestawia ramkę z poziomu na pion albo odwrotnie. Zdjęcie się nie rusza. `zdjecie` to
    /// jego szerokość / wysokość.
    pub fn przestaw_ramke(&mut self, id: ZdjecieId, produkt: &Produkt, zdjecie: f32) {
        let Some(p) = self.zmien().get_mut(&(id, produkt.kanal)) else { return };
        let teraz = p.kadr.unwrap_or_else(|| Kadr::domyslny(zdjecie, p.odbitka(produkt, zdjecie)));
        p.w_poprzek = !p.w_poprzek;
        let odbitka = p.odbitka(produkt, zdjecie);
        let nowy = p.poprzedni.unwrap_or_else(|| teraz.przestawiony(zdjecie, odbitka));
        // Zwyczajnie ułożona ramka na środku to znowu „klient niczego nie ustawił”.
        let nietknieta = !p.w_poprzek && nowy.jest_domyslny(zdjecie, odbitka);
        (p.poprzedni, p.kadr) = (p.kadr, (!nietknieta).then_some(nowy));
    }

    pub fn pozycje(&self) -> impl Iterator<Item = (ZdjecieId, Kanal, &Pozycja)> + '_ {
        self.pozycje.iter().map(|(&(zdjecie, kanal), p)| (zdjecie, kanal, p))
    }

    /// Przywraca wcześniej zapisaną pozycję.
    pub fn wstaw(&mut self, zdjecie: ZdjecieId, kanal: Kanal, pozycja: Pozycja) {
        self.zmien().insert((zdjecie, kanal), pozycja);
    }

    pub fn wyczysc(&mut self) {
        self.zmien().clear();
    }

    /// Zdjęcia i kopie zamówione w jednym formacie, każda kopia za swoim oryginałem.
    pub fn zdjecia_na(&self, kanal: Kanal) -> Vec<ZdjecieId> {
        let mut zdjecia: Vec<_> = self.pozycje.keys().filter(|k| k.1 == kanal).map(|k| k.0).collect();
        zdjecia.sort_by_key(|&id| (oryginal(id), id));
        zdjecia
    }

    /// Suma każdego z formatów osobno, policzona za jednym razem.
    pub fn sumy(&self, formaty: &[Produkt]) -> Vec<Suma> {
        let mut sumy = vec![Suma::default(); formaty.len()];
        for (&(_, kanal), p) in &self.pozycje {
            let Some(nr) = formaty.iter().position(|f| f.kanal == kanal) else { continue };
            sumy[nr].zdjecia += 1;
            sumy[nr].sztuki += p.sztuki;
            sumy[nr].cena.0 += formaty[nr].cena.0 * u64::from(p.sztuki);
        }
        sumy
    }

    /// Suma dla wybranych formatów. Pozycje w formacie, z którego klient zrezygnował,
    /// czekają w pamięci, ale nie są liczone.
    pub fn suma(&self, formaty: &[Produkt]) -> Suma {
        let mut suma = Suma::default();
        let mut poprzednie = None;
        for (&(zdjecie, kanal), p) in &self.pozycje {
            let Some(produkt) = formaty.iter().find(|f| f.kanal == kanal) else { continue };
            suma.sztuki += p.sztuki;
            suma.cena.0 += produkt.cena.0 * u64::from(p.sztuki);
            if poprzednie.replace(zdjecie) != Some(zdjecie) {
                suma.zdjecia += 1;
            }
        }
        suma
    }
}

/// „1 zdjęcie”, „3 zdjęcia”, „12 zdjęć”.
pub fn odmien(ile: u64, jedno: &str, kilka: &str, wiele: &str) -> String {
    let slowo = match (ile, ile % 10, ile % 100) {
        (1, ..) => jedno,
        (_, 2..=4, d) if !(12..=14).contains(&d) => kilka,
        _ => wiele,
    };
    format!("{ile} {slowo}")
}

#[cfg(test)]
mod testy {
    use super::*;

    fn produkt(kanal: Kanal, cena: u64) -> Produkt {
        Produkt {
            kanal,
            format: "10x15".into(),
            papier: "mat".into(),
            biala_ramka: false,
            cena: Grosze(cena),
            dluzszy_mm: 152.0,
            krotszy_mm: 100.0,
            tiraz: 1,
            jakosc_jpg: 90,
        }
    }

    #[test]
    fn sztuki_cena_i_wiele_formatow() {
        let formaty = [produkt(204, 100), produkt(206, 180)];
        let mut w = Wybor::default();
        w.zmien_sztuki(7, 204, 1);
        w.zmien_sztuki(7, 204, 1);
        w.zmien_sztuki(7, 206, 1);
        w.zmien_sztuki(9, 204, 1);
        assert_eq!(w.suma(&formaty), Suma { zdjecia: 2, sztuki: 4, cena: Grosze(480) });
        assert_eq!(w.formaty_zdjecia(7).count(), 2);
        // Rezygnacja z formatu nie kasuje wyboru, tylko go nie liczy.
        assert_eq!(w.suma(&formaty[..1]).sztuki, 3);
        w.zmien_sztuki(9, 204, -1);
        assert!(w.pozycja(9, 204).is_none());
        w.zmien_sztuki(9, 204, -1);
        assert_eq!(w.suma(&formaty).zdjecia, 1);
    }

    #[test]
    fn wersja_zmienia_sie_z_kazda_zmiana_i_nigdy_nie_wraca() {
        let mut w = Wybor::default();
        let mut znane = vec![w.wersja()];
        let mut nowa = |w: &Wybor| {
            assert!(!znane.contains(&w.wersja()));
            znane.push(w.wersja());
        };
        w.zmien_sztuki(7, 204, 1);
        nowa(&w);
        // Klient wraca do stanu sprzed zmiany i robi inną.
        let przed = w.clone();
        w.ustaw_sztuki(7, 204, 5);
        nowa(&w);
        w = przed;
        w.ustaw_pelny(7, 204, true);
        nowa(&w);
        w.odbij(7, 204, true);
        nowa(&w);
        w.wyczysc();
        nowa(&w);
    }

    #[test]
    fn kazdy_format_osobno() {
        let formaty = [produkt(204, 100), produkt(206, 180), produkt(208, 220)];
        let mut w = Wybor::default();
        w.ustaw_sztuki(7, 204, 2);
        w.ustaw_sztuki(7, 206, 1);
        w.ustaw_sztuki(3, 206, 1);
        w.ustaw_sztuki(9, 206, 3);
        // Format, z którego klient zrezygnował.
        w.ustaw_sztuki(9, 999, 3);
        let kopia = w.dodaj_kopie(7, 206).unwrap();
        assert_eq!(w.zdjecia_na(206), [3, 7, kopia, 9]);
        assert!(w.zdjecia_na(208).is_empty());
        let sumy = w.sumy(&formaty);
        for (suma, format) in sumy.iter().zip(&formaty) {
            assert_eq!(*suma, w.suma(std::slice::from_ref(format)));
        }
        assert_eq!(sumy.iter().map(|s| s.cena.0).sum::<u64>(), w.suma(&formaty).cena.0);
    }

    #[test]
    fn kadr_jest_osobny_dla_formatu_i_przezywa_zmiane_sztuk() {
        let mut w = Wybor::default();
        w.zmien_sztuki(1, 204, 1);
        w.zmien_sztuki(1, 206, 1);
        let k = Kadr { x: 0.1, y: 0.0, szer: 0.5, wys: 0.5 };
        w.ustaw_kadr(1, 204, k);
        w.zmien_sztuki(1, 204, 5);
        assert_eq!(w.pozycja(1, 204).unwrap().kadr, Some(k));
        assert_eq!(w.pozycja(1, 206).unwrap().kadr, None);
    }

    #[test]
    fn pelny_kadr_i_reset() {
        let mut w = Wybor::default();
        w.zmien_sztuki(1, 204, 1);
        w.zmien_sztuki(1, 206, 1);
        let k = Kadr { x: 0.0, y: 0.0, szer: 0.5, wys: 0.25 };
        w.ustaw_kadr(1, 204, k);
        let co = |w: &Wybor, kanal| w.pozycja(1, kanal).unwrap().kadrowanie();
        // Wyłączony pełny kadr oddaje wcześniejszą ramkę. Inne formaty go nie widzą.
        w.przelacz_pelny(1, 204);
        assert_eq!((co(&w, 204), co(&w, 206)), (Kadrowanie::Pelny { w_poprzek: false, kadr: None }, Kadrowanie::Cale));
        w.przelacz_pelny(1, 204);
        assert_eq!(co(&w, 204), Kadrowanie::Wytnij(k));
        w.przelacz_pelny(1, 204);
        w.zresetuj_kadr(1, 204);
        assert_eq!(co(&w, 204), Kadrowanie::Cale);
    }

    #[test]
    fn przestawienie_ramki() {
        let (a, b) = (produkt(204, 100), produkt(206, 180));
        for zdjecie in [4.0 / 3.0, 0.75, 1.0] {
            let mut w = Wybor::default();
            w.zmien_sztuki(1, 204, 3);
            w.zmien_sztuki(1, 206, 1);
            let co = |w: &Wybor, kanal| w.pozycja(1, kanal).unwrap().kadrowanie();
            let proporcja = |k: Kadr| k.szer * zdjecie / k.wys;

            // Nietknięta ramka staje w poprzek zdjęcia, a jej kadr wysyłamy, bo to już decyzja klienta.
            w.przestaw_ramke(1, &a, zdjecie);
            let Kadrowanie::Wytnij(k) = co(&w, 204) else { panic!("{:?}", co(&w, 204)) };
            assert_eq!(proporcja(k) >= 1.0, zdjecie < 1.0);
            assert!((proporcja(k) / a.proporcja(zdjecie < 1.0) - 1.0).abs() < 1e-3);
            assert_eq!((co(&w, 206), w.pozycja(1, 204).unwrap().sztuki), (Kadrowanie::Cale, 3));
            // Drugi raz: znowu nietknięta.
            w.przestaw_ramke(1, &a, zdjecie);
            assert_eq!(co(&w, 204), Kadrowanie::Cale);

            // Ramka ustawiona palcem wraca dokładnie tam, gdzie była.
            let palcem = Kadr::domyslny(zdjecie, a.proporcja(zdjecie >= 1.0));
            let palcem = Kadr { x: 0.0, y: 0.0, szer: palcem.szer * 0.6, wys: palcem.wys * 0.6 };
            w.ustaw_kadr(1, 204, palcem);
            w.przestaw_ramke(1, &a, zdjecie);
            w.przestaw_ramke(1, &a, zdjecie);
            assert_eq!(co(&w, 204), Kadrowanie::Wytnij(palcem));

            // Pełny kadr przestawia białą kartkę. Reset wraca do początku.
            w.przelacz_pelny(1, 206);
            w.przestaw_ramke(1, &b, zdjecie);
            assert_eq!(co(&w, 206), Kadrowanie::Pelny { w_poprzek: true, kadr: None });
            w.zresetuj_kadr(1, 206);
            assert_eq!(w.pozycja(1, 206), Some(&Pozycja { sztuki: 1, ..Pozycja::default() }));
        }
    }

    #[test]
    fn obrot_i_kadr_bez_proporcji() {
        let a = produkt(204, 100);
        for zdjecie in [4.0 / 3.0, 0.75] {
            let mut w = Wybor::default();
            w.zmien_sztuki(1, 204, 1);
            let p = |w: &Wybor| *w.pozycja(1, 204).unwrap();
            let nietknieta = p(&w).ramka(&a, zdjecie);
            assert!(!p(&w).zmieniona() && !nietknieta.1);
            // Obrót zmniejsza ramkę, żeby nie objęła pustych rogów, a powrót do zera ją oddaje.
            w.ustaw_kat(1, 204, 10.0, zdjecie);
            let (ramka, klienta) = p(&w).ramka(&a, zdjecie);
            assert!(klienta && ramka.szer < nietknieta.0.szer && p(&w).zmieniona());
            w.ustaw_kat(1, 204, 0.0, zdjecie);
            assert_eq!((p(&w).ramka(&a, zdjecie), p(&w).zmieniona()), (nietknieta, false));

            // Pełny kadr: obrócone zdjęcie zajmuje więcej miejsca, bo dochodzą białe rogi.
            w.przelacz_pelny(1, 204);
            assert_eq!(p(&w).tresc(zdjecie), Kadr { x: 0.0, y: 0.0, szer: 1.0, wys: 1.0 });
            assert_eq!(p(&w).kartka(&a, zdjecie), a.proporcja(zdjecie > 1.0));
            w.ustaw_kat(1, 204, 10.0, zdjecie);
            let t = p(&w).tresc(zdjecie);
            assert!(t.szer > 1.0 && t.wys > 1.0 && t.x < 0.0 && t.y < 0.0);
            // Wąski kawałek układa kartkę po swojemu, a nie tak jak całe zdjęcie.
            let pasek = Kadr { x: 0.1, y: 0.4, szer: 0.8, wys: 0.1 };
            w.ustaw_swobodny(1, 204, Some(pasek));
            assert_eq!((p(&w).tresc(zdjecie), p(&w).kartka(&a, zdjecie)), (pasek, a.proporcja(true)));
            assert_eq!(p(&w).kadrowanie(), Kadrowanie::Pelny { w_poprzek: false, kadr: Some(pasek) });
            // Bez pełnego kadru wraca ramka papieru, a kawałek czeka.
            w.przelacz_pelny(1, 204);
            assert_eq!(p(&w).kadrowanie(), Kadrowanie::Cale);

            // Ramka z rogu obróconego zdjęcia po wyprostowaniu nie może zostać poza nim.
            w.ustaw_kadr(1, 204, Kadr { x: -0.1, y: 0.4, szer: 0.2, wys: 0.2 });
            w.ustaw_swobodny(1, 204, Some(Kadr { x: 0.3, y: -0.2, szer: 0.2, wys: 0.1 }));
            w.ustaw_kat(1, 204, 0.0, zdjecie);
            assert!(p(&w).kadr.unwrap().poprawny() && p(&w).swobodny.unwrap().poprawny());
            w.ustaw_kat(1, 204, 5.0, zdjecie);
            w.zresetuj_kadr(1, 204);
            assert_eq!(p(&w), Pozycja { sztuki: 1, ..Pozycja::default() });
        }
    }

    #[test]
    fn odbicie_zmienia_to_co_widac() {
        let mut w = Wybor::default();
        w.zmien_sztuki(1, 204, 1);
        w.odbij(1, 204, true);
        assert_eq!(w.pozycja(1, 204).unwrap().obrobka, Obrobka { poziomo: true, ..Obrobka::default() });
        w.ustaw_kat(1, 204, 7.0, 1.5);
        let k = Kadr { x: 0.25, y: 0.25, szer: 0.25, wys: 0.25 };
        w.ustaw_kadr(1, 204, k);
        let przed = *w.pozycja(1, 204).unwrap();
        w.odbij(1, 204, false);
        let p = *w.pozycja(1, 204).unwrap();
        assert_eq!(p.obrobka, Obrobka { kat: -7.0, poziomo: true, pionowo: true });
        assert_eq!(p.kadr, Some(Kadr { y: 0.5, ..k }));
        // Drugie takie samo odbicie wraca do początku.
        w.odbij(1, 204, false);
        assert_eq!(*w.pozycja(1, 204).unwrap(), przed);
    }

    #[test]
    fn kopia_ma_wlasne_zamowienie() {
        let mut w = Wybor::default();
        w.ustaw_sztuki(7, 204, 5);
        w.ustaw_kadr(7, 204, Kadr { x: 0.1, y: 0.0, szer: 0.5, wys: 0.5 });
        let (a, b) = (w.dodaj_kopie(7, 204).unwrap(), w.dodaj_kopie(7, 204).unwrap());
        assert_eq!([a, b].map(|k| (plik(k), numer_kopii(k))), [(7, 1), (7, 2)]);
        assert_eq!((plik(7), numer_kopii(7), kopia(b, 1)), (7, 0, a));
        // Jedna sztuka i ramka od początku, a oryginał się nie zmienia.
        assert_eq!(w.pozycja(a, 204), Some(&Pozycja { sztuki: 1, ..Pozycja::default() }));
        assert_eq!(w.pozycja(7, 204).unwrap().sztuki, 5);
        let suma = w.suma(&[produkt(204, 100)]);
        assert_eq!((suma.zdjecia, suma.sztuki), (3, 7));

        // Kopia kopii to następna kopia tego samego pliku, a zwolniony numer wraca.
        w.ustaw_sztuki(a, 206, 1);
        assert_eq!(w.kopie().collect::<Vec<_>>(), [a, b]);
        w.ustaw_sztuki(a, 204, 0);
        assert_eq!(w.kopie().collect::<Vec<_>>(), [a, b]);
        w.ustaw_sztuki(a, 206, 0);
        assert_eq!(w.kopie().collect::<Vec<_>>(), [b]);
        assert_eq!(w.dodaj_kopie(b, 204), Some(a));
        for _ in 2..NAJWIECEJ_KOPII {
            assert!(w.dodaj_kopie(7, 204).is_some());
        }
        assert_eq!(w.dodaj_kopie(7, 204), None);
    }

    #[test]
    fn zamowienie_przeniesione_na_inny_papier() {
        let z = produkt(204, 100);
        let na = Produkt { dluzszy_mm: 178.0, krotszy_mm: 127.0, ..produkt(206, 180) };
        for zdjecie in [4.0 / 3.0, 0.75] {
            let nietkniete = Pozycja { sztuki: 3, pelny: true, ..Pozycja::default() };
            assert_eq!(nietkniete.na_innym(&na, None), Some(nietkniete));

            let mut w = Wybor::default();
            w.ustaw_sztuki(1, 204, 2);
            let d = Kadr::domyslny(zdjecie, z.proporcja(zdjecie >= 1.0));
            w.ustaw_kadr(1, 204, Kadr { x: 0.05, y: 0.1, szer: d.szer * 0.5, wys: d.wys * 0.5 });
            for w_poprzek in [false, true] {
                let p = *w.pozycja(1, 204).unwrap();
                assert_eq!((p.w_poprzek, p.na_innym(&na, None)), (w_poprzek, None));
                let nowa = p.na_innym(&na, Some(zdjecie)).unwrap();
                let (stary, k) = (p.kadr.unwrap(), nowa.kadr.unwrap());
                assert!(k.poprawny() && (nowa.sztuki, nowa.w_poprzek) == (2, w_poprzek));
                let proporcja = k.szer * zdjecie / k.wys;
                assert!((proporcja / nowa.odbitka(&na, zdjecie) - 1.0).abs() < 1e-3);
                // Ramka obejmuje to samo miejsce na zdjęciu.
                assert!((k.x + k.szer / 2.0 - stary.x - stary.szer / 2.0).abs() < 0.05, "{stary:?} {k:?}");
                // Taki sam rozmiar papieru: ta sama ramka.
                let ta_sama = p.na_innym(&z, Some(zdjecie)).unwrap().kadr.unwrap();
                assert!((ta_sama.x - stary.x).abs() + (ta_sama.szer - stary.szer).abs() < 1e-4);
                w.przestaw_ramke(1, &z, zdjecie);
            }
        }
    }

    #[test]
    fn wpisana_liczba_sztuk() {
        let mut w = Wybor::default();
        w.ustaw_sztuki(1, 204, 25);
        assert_eq!(w.pozycja(1, 204).unwrap().sztuki, 25);
        w.ustaw_sztuki(1, 204, 5000);
        assert_eq!(w.pozycja(1, 204).unwrap().sztuki, NAJWIECEJ_SZTUK);
        w.ustaw_sztuki(1, 204, 0);
        assert!(w.pozycja(1, 204).is_none());
    }

    #[test]
    fn odmiana() {
        let o = |n| odmien(n, "zdjęcie", "zdjęcia", "zdjęć");
        assert_eq!(o(1), "1 zdjęcie");
        assert_eq!(o(3), "3 zdjęcia");
        assert_eq!(o(12), "12 zdjęć");
        assert_eq!(o(21), "21 zdjęć");
        assert_eq!(o(24), "24 zdjęcia");
        assert_eq!(o(0), "0 zdjęć");
    }
}
