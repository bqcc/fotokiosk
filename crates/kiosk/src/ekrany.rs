//! Części ekranów: przyciski z działaniem, lista zdjęć, ścieżka folderów, pytania. Jak są
//! ułożone na ekranie, mówi `styl/panel.rs`.
//! Tu nie ma żadnych decyzji: stan zmienia `aplikacja`.

use crate::{
    aplikacja::{BRZEG_SUWAKA, Ekran, Kiosk, Okno, Przegladanie, SUWAK, UCHWYT_SUWAKA},
    czesci::*,
    dotyk::Faza,
    filtr::znak_grupy,
    ikony::{self, ikona},
    kafelki::Podpis,
    motyw::*,
    podglady::NAJWIECEJ_STRON,
    styl::{self, Stan},
};
use gpui::{
    Animation, AnimationExt, AnyElement, Bounds, Context, Div, FontWeight, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Render, ScrollEvent, SharedString, Window, canvas, div,
    ease_out_quint, prelude::*, px, relative, rgb, rgba,
};
use nosniki::{Nosnik, Rodzaj};
use rdzen::{
    Prostokat, daty,
    foldery::{Okruszek, okruszki},
    kolejnosc::{Wedlug, rozmiar_pliku},
    produkty::Kanal,
    siatka::WIELKOSCI,
    wybor::{Suma, ZdjecieId, numer_kopii, odmien, plik},
};
use std::{cell::Cell, collections::HashSet, path::PathBuf, rc::Rc, time::Duration};

pub fn zdjec(ile: usize) -> String {
    odmien(ile as u64, "zdjęcie", "zdjęcia", "zdjęć")
}

pub fn sztuk(ile: u32) -> String {
    odmien(ile.into(), "sztuka", "sztuki", "sztuk")
}

fn wlaczony(tak: bool) -> Wyglad {
    if tak { Wyglad::Glowny } else { Wyglad::Zwykly }
}

impl Render for Kiosk {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(pomiar) = &mut self.pomiar {
            pomiar.poczatek_rysowania();
        }
        cx.global::<Dotykane>().zapomnij_miejsca();
        self.pilnuj_zamowienia();
        let ekran = match self.ekran {
            Ekran::Start => self.start(window, cx),
            Ekran::Format => self.wybor_formatu(window, cx),
            Ekran::Zdjecia => self.lista_zdjec(window, cx),
            Ekran::Sprawdzanie => self.sprawdzanie_zamowienia(window, cx),
            Ekran::Powiekszenie => match self.aktywne() {
                Some(id) => self.powiekszenie(id, window, cx),
                None => {
                    self.ekran = self.ekran_listy();
                    match self.ekran {
                        Ekran::Sprawdzanie => self.sprawdzanie_zamowienia(window, cx),
                        _ => self.lista_zdjec(window, cx),
                    }
                }
            },
        };
        div()
            .relative()
            .size_full()
            .bg(rgb(TLO))
            .text_color(rgb(TEKST))
            .text_size(px(TRESC))
            .font_family(CZCIONKA)
            .child(ekran)
            .children(self.okno.map(|o| self.nakladka(o, cx)))
            .children(self.pomiar.is_some().then(|| {
                let kiosk = cx.entity();
                canvas(
                    |_, _, _| {},
                    move |_, _, _, cx| {
                        kiosk.update(cx, |k, _| k.pomiar.as_mut().map(|p| p.koniec_rysowania()));
                    },
                )
                .absolute()
            }))
    }
}

impl Kiosk {
    // ---- przyciski, które na każdym ekranie robią to samo

    pub fn przycisk_zakoncz(&self, cx: &mut Context<Self>) -> Przycisk {
        Przycisk::nowy("wroc", "Zakończ", Wyglad::Zwykly).ikona_przed(ikony::KRZYZYK).klik(cx.listener(
            |k, _, _, cx| {
                k.okno = Some(Okno::CzyZakonczyc);
                cx.notify();
            },
        ))
    }

    pub fn przycisk_formaty(&self, cx: &mut Context<Self>) -> Przycisk {
        Przycisk::nowy("formaty-wroc", "Formaty", Wyglad::Zwykly)
            .ikona_przed(ikony::LEWO)
            .klik(cx.listener(|k, _, _, cx| k.przejdz(Ekran::Format, cx)))
    }

    pub fn przycisk_do_zdjec(&self, cx: &mut Context<Self>) -> Przycisk {
        Przycisk::nowy("dalej", "Dalej: zdjęcia", Wyglad::Dalej)
            .ikona_po(ikony::PRAWO)
            .wylaczony(self.formaty.is_empty())
            .klik(cx.listener(|k, _, _, cx| {
                if k.formaty.is_empty() {
                    k.zwroc_uwage(cx);
                } else {
                    k.przejdz(Ekran::Zdjecia, cx);
                }
            }))
    }

    pub fn przycisk_do_sprawdzania(&self, suma: &Suma, cx: &mut Context<Self>) -> Przycisk {
        let nieczynne = suma.sztuki == 0 || self.przywracanie();
        self.przycisk_dalej("do-sprawdzania", nieczynne, Self::zacznij_sprawdzanie, cx)
    }

    pub fn przycisk_podsumowania(&self, suma: &Suma, cx: &mut Context<Self>) -> Przycisk {
        let otworz = |k: &mut Self, cx: &mut Context<Self>| {
            k.okno = Some(Okno::Podsumowanie);
            cx.notify();
        };
        self.przycisk_dalej("podsumowanie", suma.sztuki == 0, otworz, cx)
    }

    /// Nieczynne „Dalej” wyróżnia podpowiedź, zamiast nic nie robić.
    fn przycisk_dalej(
        &self,
        id: &'static str,
        nieczynne: bool,
        dalej: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> Przycisk {
        Przycisk::nowy(id, "Dalej", Wyglad::Dalej).ikona_po(ikony::PRAWO).wylaczony(nieczynne).klik(cx.listener(
            move |k, _, _, cx| {
                if nieczynne {
                    k.zwroc_uwage(cx);
                } else {
                    dalej(k, cx);
                }
            },
        ))
    }

    pub fn przycisk_do_listy(&self, cx: &mut Context<Self>) -> Przycisk {
        Przycisk::nowy("sprawdzanie-wroc", "Wróć do zdjęć", Wyglad::Zwykly)
            .ikona_przed(ikony::LEWO)
            .klik(cx.listener(|k, _, _, cx| k.wroc_do_zdjec(cx)))
    }

    /// Jest tylko wtedy, gdy klient coś usunął przy sprawdzaniu.
    pub fn przycisk_cofnij(&self, cx: &mut Context<Self>) -> Option<Przycisk> {
        self.sprawdzanie.as_ref()?.usuniete.ostatnie()?;
        let przycisk = Przycisk::nowy("cofnij-usuniecie", "Cofnij usunięcie", Wyglad::Zwykly).ikona_przed(ikony::RESET);
        Some(przycisk.klik(cx.listener(|k, _, _, cx| k.cofnij_usuniecie(cx))))
    }

    /// Odbitki na którym papierze widać przy sprawdzaniu, z liczbą zdjęć. Przy jednym nie ma
    /// czego wybierać. `sumy`: po jednej na każdy wybrany format.
    pub fn zakladki_sprawdzania(&self, sumy: &[Suma], cx: &mut Context<Self>) -> Option<Div> {
        let teraz = self.sprawdzanie.as_ref()?.tylko;
        let widok = |napis: String, tylko: Option<Kanal>, ile: usize, cx: &mut Context<Self>| {
            let wybrana = tylko == teraz;
            zakladka(format!("sprawdz{}", tylko.unwrap_or_default()), None, napis, wybrana, cx)
                .child(liczba_na_zakladce(ile, wybrana))
                .on_click(cx.listener(move |k, _, _, cx| k.sprawdzaj_tylko(tylko, cx)))
        };
        (self.formaty.len() > 1).then(|| {
            let wszystkie = widok("Wszystkie".into(), None, sumy.iter().map(|s| s.zdjecia).sum(), cx);
            let formaty = self.formaty.iter().zip(sumy);
            styl::grupa().child(wszystkie).children(
                formaty.map(|(&kanal, suma)| widok(self.nazwa_wsrod_wybranych(kanal).0, Some(kanal), suma.zdjecia, cx)),
            )
        })
    }

    pub fn zakladki_przegladania(&self, cx: &mut Context<Self>) -> Div {
        let widok = |id: &'static str, napis: &'static str, p: Przegladanie, cx: &mut Context<Self>| {
            zakladka(id, None, napis, self.przegladanie == p, cx)
                .on_click(cx.listener(move |k, _, _, cx| k.ustaw_przegladanie(p, cx)))
        };
        styl::grupa()
            .child(widok("wszystkie", "Wszystkie", Przegladanie::Wszystkie, cx))
            .child(widok("foldery", "Foldery", Przegladanie::Foldery, cx))
    }

    pub fn przycisk_sortowania(&self, cx: &mut Context<Self>) -> Przycisk {
        Przycisk::nowy("sortuj", "Sortuj", Wyglad::Zwykly)
            .ikona_przed(ikony::SORTUJ)
            .wysokosc(64.0)
            .szerokosc(160.0)
            .klik(cx.listener(|k, _, _, cx| {
                k.okno = Some(Okno::Kolejnosc);
                cx.notify();
            }))
    }

    /// Z włączonym filtrem wyróżniony, żeby klient nie myślał, że część zdjęć zniknęła.
    pub fn przycisk_filtru(&self, cx: &mut Context<Self>) -> Przycisk {
        Przycisk::nowy("filtruj", "Filtruj", wlaczony(self.filtr.ma_zakres()))
            .ikona_przed(ikony::FILTR)
            .wysokosc(64.0)
            .szerokosc(160.0)
            .pismo(TRESC)
            .klik(cx.listener(|k, _, _, cx| k.otworz_filtr(cx)))
    }

    /// Grupa zdjęć z telefonu. Sam znak: po wyborze zmienia się na znak grupy.
    pub fn przycisk_grup(&self, cx: &mut Context<Self>) -> Option<Przycisk> {
        (self.zrodlo.is_some() || !self.grupy_zdjec().is_empty()).then(|| {
            Przycisk::nowy("grupy", "", wlaczony(self.zrodlo.is_some()))
                .ikona_przed(znak_grupy(self.zrodlo))
                .wysokosc(64.0)
                .szerokosc(68.0)
                .klik(cx.listener(|k, _, _, cx| {
                    k.okno = Some(Okno::Zrodlo);
                    cx.notify();
                }))
        })
    }

    /// Wejście do trybu zaznaczania i wyjście z niego, zawsze w tym samym miejscu.
    pub fn przycisk_zaznaczania(&self, cx: &mut Context<Self>) -> Przycisk {
        let (napis, znak, wyglad) = match self.zaznaczenie {
            Some(_) => ("Gotowe", ikony::PTASZEK, Wyglad::NaZaznaczaniu),
            None => ("Zaznacz", ikony::ZAZNACZ, Wyglad::Zwykly),
        };
        Przycisk::nowy("zaznacz", napis, wyglad)
            .ikona_przed(znak)
            .wysokosc(64.0)
            .szerokosc(176.0)
            .klik(cx.listener(|k, _, _, cx| k.przelacz_zaznaczanie(cx)))
    }

    pub fn przyciski_wielkosci(&self, wysokosc: f32, cx: &mut Context<Self>) -> Div {
        let teraz = self.wielkosc;
        let wielkosc = |id: &'static str, znak: &'static str, nowe: usize, cx: &mut Context<Self>| {
            Przycisk::nowy(id, "", Wyglad::Zwykly)
                .ikona_przed(znak)
                .wysokosc(wysokosc)
                .szerokosc(68.0)
                .wylaczony(!WIELKOSCI.contains(&nowe))
                .klik(cx.listener(move |k, _, _, cx| {
                    k.ustaw_wielkosc(nowe, None);
                    cx.notify();
                }))
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(12.0))
            .child(wielkosc("mniejsze", ikony::LUPA_MINUS, teraz + 1, cx))
            .child(wielkosc("wieksze", ikony::LUPA_PLUS, teraz - 1, cx))
    }

    /// Który z wybranych formatów dostaje następne wybrane zdjęcie.
    pub fn zakladki_formatow(&self, cx: &mut Context<Self>) -> Div {
        styl::grupa().children(self.formaty.iter().enumerate().map(|(i, &kanal)| {
            let produkt = self.produkt(kanal);
            let wybrany = i == self.format;
            let sztuki = self.wybor.suma(std::slice::from_ref(produkt)).sztuki;
            zakladka(format!("f{kanal}"), wybrany.then_some(ikony::PTASZEK), produkt.nazwa_krotsza(), wybrany, cx)
                .children((sztuki > 0).then(|| liczba_na_zakladce(sztuki as usize, wybrany)))
                .on_click(cx.listener(move |k, _, _, cx| {
                    k.format = i;
                    cx.notify();
                }))
        }))
    }

    /// Droga od nośnika do otwartego folderu. Dotknięcie każdego miejsca wraca do niego.
    pub fn sciezka(&self, cx: &mut Context<Self>) -> Div {
        let poziom = self.otwarty.len();
        let mut droga = div().flex_1().min_w_0().flex().items_center().gap(px(6.0));
        for (nr, okruszek) in okruszki(poziom).into_iter().enumerate() {
            let (dokad, znak, napis) = match okruszek {
                Okruszek::Poziom(0) => {
                    let nosnik = self.nosnik.as_ref();
                    (0, nosnik.map(|n| ikona_nosnika(n.rodzaj)), nosnik.map(|n| opis_nosnika(n).0).unwrap_or_default())
                }
                Okruszek::Poziom(p) => (p, None, self.otwarty[p - 1].to_string_lossy().into_owned()),
                Okruszek::Wielokropek(p) => (p, None, "…".into()),
            };
            let tutaj = dokad == poziom;
            let znak = znak.or(tutaj.then_some(ikony::FOLDER));
            let id: SharedString = format!("sciezka{dokad}").into();
            let skorka = styl::przycisk(Wyglad::Zwykly, if wcisniety(&id, cx) { Stan::Wcisniety } else { Stan::Zwykly });
            let kolor = if tutaj { TEKST } else { skorka.kolor };
            droga = droga
                .when(nr > 0, |d| d.child(ikona(ikony::WGLAB, 26.0, TEKST_DRUGI)))
                .child(
                    div()
                        .id(id.clone())
                        .relative()
                        .min_w(px(64.0))
                        .max_w(px(420.0))
                        // Długie nazwy skracają się po równo, ale początek drogi zawsze widać.
                        .when(dokad == 0, |d| d.flex_none().max_w(px(330.0)))
                        .h(px(56.0))
                        .px(px(if tutaj { 8.0 } else { 18.0 }))
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(px(12.0))
                        .rounded(px(styl::promien_przycisku(56.0)))
                        .map(|d| if tutaj { d.text_color(rgb(TEKST)) } else { ubierz(d, skorka) })
                        .font_weight(if tutaj { FontWeight::BOLD } else { FontWeight::SEMIBOLD })
                        .children(znak.map(|z| ikona(z, 28.0, if tutaj { ZNAK } else { kolor })))
                        .child(div().min_w_0().truncate().child(napis))
                        .when(!tutaj, |d| {
                            d.child(miejsce(id, false))
                                .on_click(cx.listener(move |k, _, _, cx| k.wroc_do_folderu(dokad, cx)))
                        }),
                );
        }
        droga
    }

    pub fn przycisk_folder_wyzej(&self, cx: &mut Context<Self>) -> Option<Przycisk> {
        let poziom = self.otwarty.len();
        (poziom > 0).then(|| {
            Przycisk::nowy("folder-wyzej", "Folder wyżej", Wyglad::Zwykly)
                .ikona_przed(ikony::GORA)
                .wysokosc(56.0)
                .klik(cx.listener(move |k, _, _, cx| k.wroc_do_folderu(poziom - 1, cx)))
        })
    }

    // ---- napisy

    pub fn ile_zdjec(&self) -> String {
        let wszystkie = self.zdjecia.len();
        if !self.lista_gotowa {
            format!("szukam: {wszystkie}")
        } else if self.ekran == Ekran::Zdjecia
            && let Some(gotowe) = self.ladowanie()
        {
            format!("ładuję: {gotowe} z {wszystkie}")
        } else if self.ekran == Ekran::Zdjecia && (self.filtr.ma_zakres() || self.zrodlo.is_some()) {
            format!("{} z {wszystkie} {}", self.ile_po_filtrze(), if wszystkie == 1 { "zdjęcia" } else { "zdjęć" })
        } else {
            zdjec(wszystkie)
        }
    }

    /// Ostatnie słowo o liczbie: „3 zdjęcia, 5 sztuk”.
    pub fn opis_sumy(suma: &Suma) -> String {
        format!("{}, {}", zdjec(suma.zdjecia), sztuk(suma.sztuki))
    }

    /// Co klient może teraz zrobić na liście zdjęć.
    pub fn wskazowka_zdjec(&self, suma: &Suma) -> (&'static str, &'static str) {
        let pusto = suma.sztuki == 0;
        let sa_foldery = !self.zawartosc.foldery.is_empty();
        if self.kolejnosc.is_empty() && sa_foldery {
            (ikony::FOLDER, "Dotknij folderu, żeby zobaczyć, co w nim jest")
        } else if self.przywracanie() {
            (ikony::ZEGAR, "Szukam zdjęć z odłożonego zlecenia. Poczekaj chwilę")
        } else if pusto && sa_foldery {
            (ikony::PALEC, "Otwórz folder albo dotknij zdjęcia, które chcesz wydrukować")
        } else if self.kolejnosc.is_empty() {
            (ikony::INFORMACJA, "Zdjęcia pojawią się tutaj")
        } else if pusto && self.ladowanie().is_some() {
            (ikony::PALEC, "Możesz już wybierać. Reszta zdjęć jeszcze się ładuje")
        } else if pusto {
            (ikony::PALEC, "Dotknij zdjęcia, które chcesz wydrukować")
        } else {
            let dalej = (ikony::PALEC, "Dotknij następnego zdjęcia albo naciśnij Dalej");
            self.wskazowka_aktywnego().unwrap_or(dalej)
        }
    }

    /// Co można zrobić ze zdjęciem, które ma teraz narzędzia.
    fn wskazowka_aktywnego(&self) -> Option<(&'static str, &'static str)> {
        let id = self.aktywne()?;
        let pozycja = self.pozycja(id)?;
        if pozycja.pelny {
            let napis = match pozycja.swobodny {
                Some(_) => "Cały wycięty kawałek zmieści się na odbitce, z białymi paskami",
                None => "Całe zdjęcie zmieści się na odbitce, z białymi paskami",
            };
            return Some((ikony::PELNY_KADR, napis));
        }
        self.kadr(id, self.kanal()).map(|_| (ikony::RUCH, "Przesuń ramkę palcem, żeby zmienić kadr"))
    }

    /// Co klient może zrobić przy sprawdzaniu. Ostatnio usunięte zdjęcie stoi obok „Cofnij”.
    pub fn wskazowka_sprawdzania(&self, suma: &Suma) -> (&'static str, String) {
        let usuniete = self.sprawdzanie.as_ref().and_then(|s| s.usuniete.ostatnie());
        let (znak, napis) = if let Some(aktywne) = self.wskazowka_aktywnego() {
            aktywne
        } else if let Some((id, kanal)) = usuniete {
            let papier = self.nazwa_wsrod_wybranych(kanal).0;
            let nazwa = self.nazwa_pliku(id);
            let skrocona = match nazwa.char_indices().nth(NAJDLUZSZA_NAZWA) {
                Some((koniec, _)) => format!("{}…", &nazwa[..koniec]),
                None => nazwa,
            };
            return (ikony::KOSZ, format!("Usunięto {skrocona} z {papier}"));
        } else if suma.sztuki == 0 {
            (ikony::INFORMACJA, "Nie ma już zdjęć do druku. Wróć do zdjęć i wybierz inne")
        } else if self.kolejnosc.is_empty() {
            (ikony::INFORMACJA, "Na tym papierze nie ma zdjęć. Reszta zamówienia jest we Wszystkie")
        } else {
            (ikony::PALEC, "Dotknij zdjęcia, żeby je poprawić, albo naciśnij Dalej")
        };
        (znak, napis.into())
    }

    pub fn z_telefonu(&self) -> bool {
        #[cfg(feature = "proby")]
        if nosniki::hamulec::profil_z_ustawien().is_some_and(|p| p.telefon) {
            return true;
        }
        self.nosnik.as_ref().is_some_and(|n| n.rodzaj == Rodzaj::Telefon)
    }

    pub fn klopot_z_nosnikiem(&self) -> Option<String> {
        if !self.odlaczony {
            let rada = if self.z_telefonu() {
                "Nie można odczytać telefonu. Odblokuj go i podłącz jeszcze raz."
            } else {
                "Nie można odczytać nośnika. Wyjmij go i podłącz jeszcze raz."
            };
            return self.blad_listy.is_some().then(|| rada.into());
        }
        let (co, rada) = if self.z_telefonu() {
            ("Telefon nie odpowiada.", "Odblokuj go i sprawdź kabel")
        } else {
            ("Nośnik został odłączony.", "Podłącz go ponownie")
        };
        Some(match self.bez_nosnika {
            (_, 0) => format!("{co} {rada}."),
            (zapisane, wszystkie) if zapisane == wszystkie => {
                format!("{co} Wybrane zdjęcia są zapisane, możesz dokończyć zlecenie.")
            }
            (zapisane, wszystkie) => format!("{co} {rada}. Zapisane zdjęcia: {zapisane} z {wszystkie}."),
        })
    }

    pub fn komunikat(&self) -> Option<String> {
        if let Some(klopot) = self.klopot_z_nosnikiem() {
            return Some(klopot);
        }
        if self.brakuje() > 0 {
            return Some(format!("Na nośniku nie ma już części zdjęć z odłożonego zlecenia: {}", self.brakuje()));
        }
        self.ucieto_pdf.then(|| format!("Z pliku PDF widać najwyżej {NAJWIECEJ_STRON} pierwszych stron"))
    }

    /// To, wg czego ułożone są zdjęcia, i nazwa pliku.
    pub fn podpis(&self, id: ZdjecieId) -> Podpis {
        let gora = match self.kolejnosc_zdjec().wedlug {
            Wedlug::Data => self.dzien(id).map(daty::krotko),
            Wedlug::Rozmiar => Some(rozmiar_pliku(self.zdjecia[plik(id)].rozmiar)),
            Wedlug::Nazwa => None,
        };
        let nazwa = match numer_kopii(id) {
            0 => self.nazwa_pliku(id),
            nr => format!("{} (kopia {nr})", self.nazwa_pliku(id)),
        };
        Podpis { gora: gora.map(Into::into), nazwa: nazwa.into() }
    }

    fn nazwa_pliku(&self, id: ZdjecieId) -> String {
        nosniki::nazwa(&self.zdjecia[plik(id)].sciezka)
    }

    /// Dokąd dojechał suwak: pełna data, nazwa albo rozmiar pliku.
    fn dymek(&self, id: ZdjecieId) -> String {
        match self.kolejnosc_zdjec().wedlug {
            Wedlug::Data => self.dzien(id).map(daty::slownie).unwrap_or_default(),
            Wedlug::Nazwa => self.nazwa_pliku(id),
            Wedlug::Rozmiar => rozmiar_pliku(self.zdjecia[plik(id)].rozmiar),
        }
    }

    // ---- lista zdjęć

    /// Wszystko, co leży na zdjęciach: dotyk, suwak i napis, gdy nic nie ma. Same zdjęcia rysuje
    /// `kafelki`.
    pub fn pole_zdjec(&self, pierwsze: usize, cx: &mut Context<Self>) -> Div {
        let pusto = self.kolejnosc.is_empty() && self.zawartosc.foldery.is_empty();
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(self.wejscie(self.pole_listy.clone(), cx))
            .children(self.suwak(pierwsze))
            .children(pusto.then(|| self.pusta_lista()))
    }

    fn pusta_lista(&self) -> Div {
        let tekst = if self.sprawdzanie.is_some() {
            "Nie ma tu zdjęć do druku"
        } else if !self.lista_gotowa {
            "Szukam zdjęć…"
        } else if self.filtr.ma_zakres() {
            "Nie ma zdjęć z tych dni"
        } else {
            "Nie ma tu zdjęć do pokazania"
        };
        div()
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(24.0))
            .child(kolo(ikony::ZDJECIA, 120.0, WYBRANE_JASNE, ZNAK))
            .child(div().text_size(px(NAGLOWEK)).text_color(rgb(TEKST_DRUGI)).child(tekst))
    }

    /// Niewidoczna warstwa: zapamiętuje w `pole` miejsce listy i zbiera ruchy myszy.
    pub fn wejscie(&self, pole: Rc<Cell<Bounds<Pixels>>>, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let kiosk = cx.entity();
        canvas(
            {
                let kiosk = kiosk.clone();
                move |miejsce: Bounds<Pixels>, _, cx| {
                    if pole.replace(miejsce) != miejsce {
                        // Pierwsza klatka albo zmiana okna: układ trzeba policzyć jeszcze raz.
                        kiosk.update(cx, |_, cx| cx.defer(move |cx| cx.refresh_windows()));
                    }
                }
            },
            move |miejsce, _, window, _| {
                let k = kiosk.clone();
                window.on_mouse_event(move |e: &MouseDownEvent, faza, _, cx| {
                    if faza.bubble() && e.button == MouseButton::Left && miejsce.contains(&e.position) {
                        k.update(cx, |k, cx| k.mysz(Faza::Nacisk, e.position.x, e.position.y, cx));
                    }
                });
                let k = kiosk.clone();
                window.on_mouse_event(move |e: &MouseMoveEvent, faza, _, cx| {
                    if faza.bubble() && e.pressed_button == Some(MouseButton::Left) {
                        k.update(cx, |k, cx| k.mysz(Faza::Ruch, e.position.x, e.position.y, cx));
                    }
                });
                let k = kiosk.clone();
                window.on_mouse_event(move |e: &MouseUpEvent, faza, _, cx| {
                    if faza.bubble() && e.button == MouseButton::Left {
                        k.update(cx, |k, cx| k.mysz(Faza::Puszczenie, e.position.x, e.position.y, cx));
                    }
                });
                window.on_mouse_event(move |e: &ScrollEvent, faza, window, cx| {
                    if faza.bubble() && miejsce.contains(&e.position) {
                        let dy = e.delta.pixel_delta(window.line_height()).y;
                        kiosk.update(cx, |k, cx| k.okno.is_none().then(|| k.kolko(f32::from(dy) * 3.0, cx)));
                    }
                });
            },
        )
        .absolute()
        .inset_0()
    }

    fn suwak(&self, wskazane: usize) -> Option<Div> {
        let y = self.uchwyt_suwaka()?;
        let przewija = self.gesty.przewija();
        // W trakcie jazdy przez tysiące zdjęć widać, dokąd się dojechało.
        let wsrod_zdjec = self.przewiniecie >= self.kafle.wysokosc();
        let wskazane = self.kolejnosc.get(wskazane).filter(|_| przewija && wsrod_zdjec);
        let podpis = wskazane.map(|&id| self.dymek(id));
        Some(
            div()
                .absolute()
                .right_0()
                .top_0()
                .bottom_0()
                .w(px(SUWAK))
                .child(
                    div()
                        .absolute()
                        .right(px(27.0))
                        .top(px(BRZEG_SUWAKA))
                        .bottom(px(BRZEG_SUWAKA))
                        .w(px(10.0))
                        .rounded_full()
                        .bg(rgba(styl::SUWAK_TOR)),
                )
                .child(
                    div()
                        .absolute()
                        .right(px(8.0))
                        .top(px(y))
                        .w(px(48.0))
                        .h(px(UCHWYT_SUWAKA))
                        .rounded(px(styl::promien_przycisku(48.0)))
                        .bg(rgb(if przewija { styl::SUWAK_WCISNIETY } else { styl::SUWAK_UCHWYT }))
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_between()
                        .py(px(14.0))
                        .child(ikona(ikony::GORA, 28.0, styl::SUWAK_ZNAK))
                        .child(ikona(ikony::DOL, 28.0, styl::SUWAK_ZNAK)),
                )
                .children(podpis.filter(|p| !p.is_empty()).map(|p| {
                    div()
                        .absolute()
                        .right(px(SUWAK + 8.0))
                        .top(px(y + UCHWYT_SUWAKA / 2.0 - 34.0))
                        .h(px(68.0))
                        .px(px(28.0))
                        .flex()
                        .items_center()
                        .whitespace_nowrap()
                        .rounded(px(styl::promien_przycisku(68.0)))
                        .bg(rgb(styl::DYMEK.0))
                        .text_color(rgb(styl::DYMEK.1))
                        .text_size(px(DUZE))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(p)
                })),
        )
    }

    // ---- pytania

    /// Okno nad przyciemnionym ekranem.
    fn nakladka(&self, okno: Okno, cx: &mut Context<Self>) -> AnyElement {
        let karta = match okno {
            Okno::Opcje | Okno::OpcjeEdycji => return self.menu_opcji(okno, cx).into_any_element(),
            Okno::Filtr => self.okno_filtru(cx),
            Okno::Zrodlo => self.okno_grup(cx),
            Okno::Kolejnosc => self.okno_kolejnosci(cx),
            Okno::Sztuki => self.okno_sztuk(cx),
            Okno::Edycja => self.okno_edycji(cx),
            Okno::InnyFormat => self.okno_innego_formatu(cx),
            Okno::DrukujWszystkie => self.okno_druku(cx),
            _ => self.okno_pytania(okno, cx),
        };
        // Krótkie pojawienie się: widać, że to nowe okno nad ekranem, a nie inny ekran.
        let wejscie = Animation::new(Duration::from_millis(180)).with_easing(ease_out_quint());
        div()
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(styl::ZASLONA))
            .child(
                zaslon_przyciski(),
            )
            .child(karta.with_animation(("okno", okno as usize), wejscie, |karta, t| {
                karta.opacity(t).mt(px((1.0 - t) * 48.0))
            }))
            .into_any_element()
    }

    /// Menu przy trzech kropkach: na liście pod aktywnym zdjęciem, na pełnym ekranie nad stopką.
    /// Reszta ekranu zostaje jasna, a dotknięcie poza menu je zamyka.
    fn menu_opcji(&self, okno: Okno, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        const SZER: f32 = 440.0;
        const WIERSZ: f32 = 100.0;
        const BRZEGI: f32 = 22.0;
        const ODSTEP: f32 = 14.0;
        let kropki = match okno {
            Okno::OpcjeEdycji => {
                let b = self.pole_kropek.get();
                Prostokat { x: b.left().into(), y: b.top().into(), szer: b.size.width.into(), wys: b.size.height.into() }
            }
            _ => self.miejsce_opcji().unwrap_or_default(),
        };
        let prawo = (kropki.x + kropki.szer).max(SZER + ODSTEP);
        let pozycja = |id: &'static str, znak: &'static str, napis: &'static str, opis: &'static str, cx: &mut Context<Self>| {
            let id: SharedString = id.into();
            let skorka = |wcisnieta: bool| if wcisnieta { ARKUSZ_WCISNIETY } else { ARKUSZ };
            div()
                .id(id.clone())
                .relative()
                .flex()
                .items_center()
                .gap(px(20.0))
                .h(px(WIERSZ))
                .px(px(20.0))
                .rounded(px(PROMIEN))
                .bg(rgb(skorka(wcisniety(&id, cx))))
                .active(move |s| s.bg(rgb(skorka(true))))
                .child(ikona(znak, 40.0, ZNAK))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().text_size(px(DUZE)).line_height(px(36.0)).font_weight(FontWeight::SEMIBOLD).child(napis))
                        .child(div().text_size(px(DROBNE)).line_height(px(28.0)).text_color(rgb(NA_ARKUSZU_DRUGI)).child(opis)),
                )
                .child(miejsce(id, false))
        };
        let odbij = |id, znak, napis, opis, poziomo: bool, cx: &mut Context<Self>| {
            pozycja(id, znak, napis, opis, cx).on_click(cx.listener(move |k, _, _, cx| k.odbij_aktywne(poziomo, cx)))
        };
        let pozycje = match okno {
            Okno::OpcjeEdycji => vec![
                odbij("opcje-odbij-poziomo", ikony::ODBIJ_POZIOMO, "Odbij w poziomie", "Zamień lewą stronę z prawą", true, cx),
                odbij("opcje-odbij-pionowo", ikony::ODBIJ_PIONOWO, "Odbij w pionie", "Zamień górę z dołem", false, cx),
            ],
            _ => vec![
                pozycja("opcje-duplikuj", ikony::DUPLIKAT, "Duplikuj", "To samo zdjęcie z inną ramką", cx)
                    .on_click(cx.listener(|k, _, _, cx| k.duplikuj(cx))),
            ],
        };
        let wysokosc = BRZEGI + WIERSZ * pozycje.len() as f32;
        let menu = styl::arkusz()
            .absolute()
            .left(px(prawo - SZER))
            .w(px(SZER))
            .p(px(10.0))
            .border_1()
            .border_color(rgb(ARKUSZ_LINIA))
            .text_color(rgb(NA_ARKUSZU))
            .occlude()
            .children(pozycje);
        // Nad narzędziami jest zdjęcie, więc menu otwiera się pod nimi, jeśli tylko ma tam miejsce.
        let pod = kropki.y + kropki.wys + ODSTEP;
        let menu = if pod + wysokosc < 1080.0 { menu.top(px(pod)) } else { menu.top(px(kropki.y - ODSTEP - wysokosc)) };
        div()
            .id("opcje-zaslona")
            .absolute()
            .inset_0()
            .occlude()
            .child(zaslon_przyciski())
            .child(miejsce("opcje-zaslona".into(), false))
            .on_click(cx.listener(|k, _, _, cx| k.okno_zostan(cx)))
            .child(menu)
    }

    fn okno_pytania(&self, okno: Okno, cx: &mut Context<Self>) -> Div {
        let p = self.pytanie(okno);
        let (tlo_znaku, kolor_znaku) = match p.dalej {
            Some((_, Wyglad::Grozny)) => (CZERWONY_JASNY, CZERWONY),
            _ => (styl::ARKUSZ_AKCENT_JASNY, styl::ARKUSZ_AKCENT),
        };
        styl::arkusz()
            .w(px(960.0))
            .p(px(48.0))
            .flex()
            .flex_col()
            .gap(px(28.0))
            .text_color(rgb(NA_ARKUSZU))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(24.0))
                    .child(kolo(p.znak, 80.0, tlo_znaku, kolor_znaku))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(TYTUL))
                                    .line_height(px(52.0))
                                    .font_weight(styl::WAGA_TYTULU)
                                    .child(p.tytul),
                            )
                            .children((okno == Okno::Podsumowanie).then(|| {
                                div()
                                    .text_color(rgb(NA_ARKUSZU_DRUGI))
                                    .child("Sprawdź liczbę sztuk i cenę")
                            })),
                    ),
            )
            .children((okno == Okno::Wyslane).then(|| {
                // Ten numer klient podaje przy odbiorze.
                div()
                    .py(px(20.0))
                    .rounded(px(PROMIEN))
                    .bg(rgb(styl::ARKUSZ_AKCENT_JASNY))
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(div().text_color(rgb(NA_ARKUSZU_DRUGI)).child("Numer zlecenia"))
                    .child(
                        div()
                            .text_size(px(POWITANIE + 24.0))
                            .line_height(px(124.0))
                            .font_weight(styl::WAGA_TYTULU)
                            .child(format!("{:03}", self.numer_zlecenia)),
                    )
            }))
            .children((!p.tresc.is_empty()).then(|| {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .text_size(px(DUZE))
                    .line_height(px(40.0))
                    .children(p.tresc.into_iter().map(|t| div().child(t)))
            }))
            .children((okno == Okno::Podsumowanie).then(|| self.rachunek()))
            .children((okno == Okno::Wysylanie).then(|| pasek_postepu(self.postep)))
            .child(
                div()
                    .flex()
                    .gap(px(20.0))
                    .mt(px(12.0))
                    .children(p.zostan.map(|napis| {
                        Przycisk::nowy(format!("zostan{}", okno as usize), napis, Wyglad::Arkusz)
                            .wysokosc(88.0)
                            .rozciagniety()
                            .klik(cx.listener(|k, _, _, cx| k.okno_zostan(cx)))
                    }))
                    .children(p.dalej.map(|(napis, wyglad)| {
                        Przycisk::nowy(format!("dalej{}", okno as usize), napis, wyglad)
                            .wysokosc(88.0)
                            .rozciagniety()
                            .klik(cx.listener(|k, _, window, cx| k.okno_dalej(window, cx)))
                    })),
            )
    }

    fn pytanie(&self, okno: Okno) -> Pytanie {
        let suma = self.wybor.suma(&self.wybrane_produkty());
        let obecne = format!("{}, {}", zdjec(suma.zdjecia), sztuk(suma.sztuki));
        match okno {
            Okno::CzyZakonczyc => Pytanie {
                znak: ikony::WYJSCIE,
                tytul: "Zakończyć i wrócić na początek?",
                tresc: if suma.sztuki > 0 {
                    vec![format!("Twój wybór ({obecne}) zostanie skasowany.")]
                } else {
                    Vec::new()
                },
                zostan: Some("Zostaję"),
                dalej: Some(("Zakończ", Wyglad::Grozny)),
            },
            Okno::NieOdlozono => Pytanie {
                znak: ikony::UWAGA,
                tytul: "Nie udało się odłożyć zlecenia",
                tresc: vec![format!("Nowe zlecenie skasuje obecne: {obecne}.")],
                zostan: Some("Zostaję przy obecnym"),
                dalej: Some(("Skasuj i zacznij nowe", Wyglad::Grozny)),
            },
            Okno::NoweZlecenie => {
                let nazwa = self.czeka.as_ref().map(|n| opis_nosnika(n).0).unwrap_or_default();
                let mut tresc = vec![format!("Podłączono: {nazwa}")];
                if suma.sztuki > 0 {
                    tresc.push(format!("Obecne zlecenie ({obecne}) poczeka 24 godziny."));
                    tresc.push("Wróci po podłączeniu tego samego nośnika.".into());
                }
                Pytanie {
                    znak: self.czeka.as_ref().map_or(ikony::PENDRIVE, |n| ikona_nosnika(n.rodzaj)),
                    tytul: "Zacząć nowe zlecenie?",
                    tresc,
                    zostan: Some("Zostaję przy obecnym"),
                    dalej: Some(("Nowe zlecenie", Wyglad::Glowny)),
                }
            }
            Okno::Przywrocic => {
                let mut tresc = Vec::new();
                if let Some((zlecenie, minelo)) = &self.odlozone {
                    let zdjecia: HashSet<_> = zlecenie.pozycje.iter().map(|p| &p.plik).collect();
                    let sztuki = zlecenie.pozycje.iter().map(|p| p.pozycja.sztuki).sum();
                    tresc.push(format!("Z tego nośnika wybrano wcześniej {}, {}.", zdjec(zdjecia.len()), sztuk(sztuki)));
                    let minuty = minelo.as_secs() / 60;
                    tresc.push(match minuty {
                        0 => "Odłożono przed chwilą.".into(),
                        1..60 => format!("Odłożono {minuty} min temu."),
                        _ => format!("Odłożono {} godz. temu.", minuty / 60),
                    });
                }
                Pytanie {
                    znak: ikony::ZEGAR,
                    tytul: "Wrócić do odłożonego zlecenia?",
                    tresc,
                    zostan: Some("Zacznij od nowa"),
                    dalej: Some(("Wróć do zlecenia", Wyglad::Glowny)),
                }
            }
            Okno::Podsumowanie => Pytanie {
                znak: ikony::LISTA,
                tytul: "Podsumowanie",
                tresc: Vec::new(),
                zostan: Some("Wróć do sprawdzania"),
                dalej: Some(match self.wysylka {
                    Some(_) => ("Wyślij zlecenie", Wyglad::Dalej),
                    None => ("Zakończ próbę", Wyglad::Glowny),
                }),
            },
            Okno::BrakujeZdjec => {
                let (zapisane, wszystkie) = self.bez_nosnika;
                let telefon = self.z_telefonu();
                let mut tresc = vec![format!("Zapisane zdjęcia: {zapisane} z {wszystkie}.")];
                if zapisane > 0 {
                    let bez = if telefon { "telefonu" } else { "nośnika" };
                    tresc.push(format!("Bez {bez} możesz zamówić tylko zapisane."));
                }
                Pytanie {
                    znak: if telefon { ikony::TELEFON } else { ikony::PENDRIVE },
                    tytul: if telefon { "Podłącz ponownie telefon" } else { "Podłącz ponownie nośnik" },
                    tresc,
                    zostan: Some("Wróć do sprawdzania"),
                    dalej: (zapisane > 0).then_some(("Usuń brakujące", Wyglad::Grozny)),
                }
            }
            Okno::Wysylanie => Pytanie {
                znak: ikony::ZDJECIA,
                tytul: "Przygotowuję zdjęcia",
                tresc: match self.bez_nosnika {
                    _ if self.odlaczony => vec![],
                    (zapisane, wszystkie) if zapisane == wszystkie => vec!["Możesz już odłączyć nośnik.".into()],
                    _ => vec!["Nie odłączaj nośnika.".into()],
                },
                zostan: Some(if self.przerywanie() { "Przerywam…" } else { "Przerwij" }),
                dalej: None,
            },
            Okno::Wyslane => Pytanie {
                znak: ikony::PTASZEK,
                tytul: "Zlecenie przekazane do realizacji",
                tresc: std::iter::once(format!("Razem: {obecne}, {}", suma.cena))
                    .chain((!self.odlaczony).then(|| "Możesz odłączyć nośnik.".into()))
                    .collect(),
                zostan: None,
                dalej: Some(("Zakończ", Wyglad::Dalej)),
            },
            Okno::NieWyslano => self.niepowodzenie(),
            Okno::ZapisacZmiany => Pytanie {
                znak: ikony::EDYTUJ,
                tytul: "Zapisać zmiany zdjęcia?",
                tresc: vec!["Zmiany dotyczą tylko odbitki. Zdjęcie na Twoim nośniku zostaje takie, jakie było.".into()],
                zostan: Some("Porzuć zmiany"),
                dalej: Some(("Zapisz zmiany", Wyglad::Glowny)),
            },
            Okno::Filtr
            | Okno::Zrodlo
            | Okno::Kolejnosc
            | Okno::Sztuki
            | Okno::Opcje
            | Okno::OpcjeEdycji
            | Okno::Edycja
            | Okno::InnyFormat
            | Okno::DrukujWszystkie => unreachable!("mają własny wygląd"),
        }
    }

    fn niepowodzenie(&self) -> Pytanie {
        let zostaje = "Zlecenie nie zostało wysłane. Twój wybór zostaje.";
        let zle = self.zle_zdjecia();
        let (tytul, tresc, dalej) = if !zle.is_empty() {
            let mut tresc = vec![zostaje.into(), "Uszkodzone pliki:".into()];
            let nazwa = |p: &PathBuf| match nosniki::plik_i_strona(p) {
                (plik, 0) => plik.file_name().unwrap_or_default().to_string_lossy().into_owned(),
                _ => nosniki::nazwa(p),
            };
            tresc.extend(zle.iter().take(NAJWIECEJ_NAZW).map(nazwa));
            if zle.len() > NAJWIECEJ_NAZW {
                tresc.push(format!("i jeszcze {}", zdjec(zle.len() - NAJWIECEJ_NAZW)));
            }
            ("Tych zdjęć nie da się wydrukować", tresc, ("Usuń je z zamówienia", Wyglad::Grozny))
        } else if self.niepowodzenie == Some(zlecenia::Blad::Nosnik) {
            let (tytul, rada) = if self.z_telefonu() {
                ("Nie mogę odczytać telefonu", "Odblokuj telefon, sprawdź kabel i spróbuj ponownie.")
            } else {
                ("Nie mogę odczytać nośnika", "Podłącz ten sam nośnik jeszcze raz i spróbuj ponownie.")
            };
            let tresc = vec![zostaje.into(), rada.into()];
            (tytul, tresc, ("Spróbuj ponownie", Wyglad::Glowny))
        } else {
            let tresc = vec![zostaje.into(), "Spróbuj ponownie. Jeśli to nie pomoże, poproś obsługę.".into()];
            ("Nie udało się wysłać zlecenia", tresc, ("Spróbuj ponownie", Wyglad::Glowny))
        };
        Pytanie { znak: ikony::UWAGA, tytul, tresc, zostan: Some("Wróć do sprawdzania"), dalej: Some(dalej) }
    }

    /// Zamówienie wiersz po wierszu, na dole cena razem.
    fn rachunek(&self) -> Div {
        let produkty = self.wybrane_produkty();
        let suma = self.wybor.suma(&produkty);
        let wiersz = |nazwa: String, sztuki: u32, cena: String| {
            div()
                .flex()
                .items_center()
                .gap(px(24.0))
                .py(px(14.0))
                .child(div().flex_1().min_w_0().truncate().child(nazwa))
                .child(div().flex_none().w(px(200.0)).text_right().child(sztuk(sztuki)))
                .child(div().flex_none().w(px(180.0)).text_right().child(cena))
        };
        let pozycje = produkty
            .iter()
            .map(|p| (p, self.wybor.suma(std::slice::from_ref(p))))
            .filter(|(_, s)| s.sztuki > 0)
            .map(|(p, s)| wiersz(p.nazwa(), s.sztuki, s.cena.to_string()).border_b_1().border_color(rgb(ARKUSZ_LINIA)));
        div()
            .flex()
            .flex_col()
            .text_size(px(DUZE))
            .children(pozycje)
            .child(
                wiersz("Razem".into(), suma.sztuki, suma.cena.to_string())
                    .text_size(px(36.0))
                    .font_weight(FontWeight::BOLD),
            )
            .children(self.wysylka.is_none().then(|| {
                ostrzezenie("To wersja próbna. Zlecenie nie trafi do druku.").mt(px(12.0))
            }))
    }
}

/// Przyciski spod okna nie mogą reagować na palec.
fn zaslon_przyciski() -> impl IntoElement {
    canvas(|_, _, cx| cx.global::<Dotykane>().zapomnij_miejsca(), |_, _, _, _| {}).absolute().inset_0()
}

/// Tyle znaków nazwy pliku mieści się w podpowiedzi obok przycisku.
const NAJDLUZSZA_NAZWA: usize = 24;

/// Liczba w kółku na końcu zakładki.
fn liczba_na_zakladce(ile: usize, wybrana: bool) -> Div {
    let (tlo, kolor) = if wybrana { (NA_WYBRANYM, WYBRANE) } else { (WYBRANE_JASNE, ZNAK) };
    div()
        .min_w(px(40.0))
        .px(px(10.0))
        .rounded_full()
        .text_center()
        .bg(rgb(tlo))
        .text_color(rgb(kolor))
        .child(ile.to_string())
}

/// Tyle nazw złych zdjęć mieści się w oknie.
const NAJWIECEJ_NAZW: usize = 6;

fn pasek_postepu((gotowe, wszystkie): (usize, usize)) -> Div {
    let czesc = gotowe as f32 / wszystkie.max(1) as f32;
    div()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(
            div()
                .h(px(28.0))
                .rounded_full()
                .overflow_hidden()
                .bg(rgb(styl::ARKUSZ_AKCENT_JASNY))
                .child(div().h_full().w(relative(czesc)).rounded_full().bg(rgb(styl::ARKUSZ_AKCENT))),
        )
        .child(div().text_color(rgb(NA_ARKUSZU_DRUGI)).child(format!("{gotowe} z {wszystkie}")))
}

struct Pytanie {
    znak: &'static str,
    tytul: &'static str,
    tresc: Vec<String>,
    /// Lewy przycisk. Zwykle nic nie zmienia.
    zostan: Option<&'static str>,
    dalej: Option<(&'static str, Wyglad)>,
}

/// Co można podłączyć.
pub const NOSNIKI: [(&str, &str); 4] = [
    (ikony::TELEFON, "Telefon z kablem USB"),
    (ikony::PENDRIVE, "Pendrive"),
    (ikony::KARTA, "Karta pamięci"),
    (ikony::DYSK, "Dysk USB"),
];

pub fn ikona_nosnika(rodzaj: Rodzaj) -> &'static str {
    match rodzaj {
        Rodzaj::Wymienny => ikony::PENDRIVE,
        Rodzaj::DyskUsb => ikony::DYSK,
        Rodzaj::Plyta => ikony::PLYTA,
        Rodzaj::Telefon => ikony::TELEFON,
        Rodzaj::Folder => ikony::FOLDER,
    }
}

pub fn opis_nosnika(n: &Nosnik) -> (String, String) {
    let rodzaj = match n.rodzaj {
        Rodzaj::Wymienny => "Pendrive lub karta",
        Rodzaj::DyskUsb => "Dysk USB",
        Rodzaj::Plyta => "Płyta",
        Rodzaj::Telefon => "Telefon lub aparat",
        Rodzaj::Folder => "Folder do prób",
    };
    let tytul = if n.nazwa.is_empty() { rodzaj.to_string() } else { n.nazwa.clone() };
    let mut opis = rodzaj.to_string();
    if n.pojemnosc > 0 {
        opis += &format!(", {:.0} GB", (n.pojemnosc as f64 / 1e9).max(1.0));
    }
    (tytul, opis)
}
