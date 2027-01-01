//! Tryb zaznaczania: pasek nad listą i okna, w których klient zmienia wiele zdjęć naraz.
//! Zmiany widać od razu, a „Anuluj” przywraca zamówienie sprzed otwarcia okna.

use crate::{
    aplikacja::{Kiosk, Okno, SztukiDla},
    czesci::*,
    ekrany::{sztuk, zdjec},
    ikony::{self, ikona},
    motyw::*,
    styl,
};
use gpui::{Context, Div, FontWeight, SharedString, div, prelude::*, px, rgb};
use rdzen::{
    edycja::{self, Zmiana},
    produkty::{Grosze, Kanal, Produkt},
    wybor::{NAJWIECEJ_FORMATOW, NAJWIECEJ_SZTUK, Wybor, ZdjecieId, numer_kopii, odmien},
    zaznaczenie::Zakres,
};

/// Tyle miejsc na zdjęcia jest w oknie „Edytuj”. Gdy zdjęć jest więcej, ostatnie zajmuje „+5”.
pub const NA_PASKU: usize = 7;

#[derive(Default)]
pub struct Edycja {
    /// Zmiany dotyczą wszystkich formatów zamówienia, a nie tylko tego, na który klient wybiera.
    pub wszystkie: bool,
    /// Zdjęcia, których nie dało się zmienić, bo program jeszcze nie zna ich proporcji.
    pominiete: usize,
    pub inny: InnyFormat,
    /// Do „Anuluj”: zamówienie, formaty i numer formatu.
    przed: Option<(Wybor, Vec<Kanal>, usize)>,
}

#[derive(Default)]
pub struct InnyFormat {
    pub kanal: Option<Kanal>,
    /// Nowy format zastępuje obecny. Bez tego dochodzi obok niego.
    pub zamien: bool,
    /// `None` przy zamianie: tyle, ile było.
    pub sztuki: Option<u32>,
}

/// Pytanie po naciśnięciu „Drukuj wszystkie”.
#[derive(Default)]
pub struct DoDruku {
    /// Zdjęcia z chwili naciśnięcia. Lista może się jeszcze ładować, a klient zgadza się na
    /// liczbę, którą przeczytał.
    zdjecia: Vec<ZdjecieId>,
    /// Miesiąc albo folder.
    skad: SharedString,
    pub sztuki: u32,
}

/// Zaznaczone zdjęcia w edytowanych formatach.
struct Stan {
    zdjec: usize,
    /// Tyle z nich jest wybranych do druku.
    wybranych: usize,
    sztuk: u32,
    /// Wspólna liczba sztuk. `None`, gdy zdjęcia mają różne.
    po_ile: Option<u32>,
    pelne: bool,
}

impl Kiosk {
    fn zaznaczone(&self) -> Vec<ZdjecieId> {
        self.zaznaczenie.iter().flat_map(|z| z.zdjecia()).collect()
    }

    pub fn edytowane_formaty(&self) -> Vec<Kanal> {
        if self.edycja.wszystkie { self.formaty.clone() } else { vec![self.kanal()] }
    }

    /// Pierwsze z zaznaczonych zdjęć, najpierw te z listy.
    pub fn zdjecia_na_pasku(&self) -> Vec<ZdjecieId> {
        let Some(z) = &self.zaznaczenie else { return Vec::new() };
        let ile = if z.ile() > NA_PASKU { NA_PASKU - 1 } else { NA_PASKU };
        let mut zdjecia: Vec<_> = self.kolejnosc.iter().copied().filter(|&id| z.jest(id)).take(ile).collect();
        for id in z.zdjecia() {
            if zdjecia.len() >= ile {
                break;
            }
            if !zdjecia.contains(&id) {
                zdjecia.push(id);
            }
        }
        zdjecia
    }

    fn stan_edycji(&self) -> Stan {
        let formaty = self.edytowane_formaty();
        let zaznaczone = self.zaznaczone();
        let mut stan = Stan { zdjec: zaznaczone.len(), wybranych: 0, sztuk: 0, po_ile: None, pelne: true };
        let mut liczby = Vec::new();
        for id in zaznaczone {
            let mut wybrane = false;
            for &kanal in &formaty {
                let pozycja = self.wybor.pozycja(id, kanal);
                let sztuki = pozycja.map_or(0, |p| p.sztuki);
                wybrane |= pozycja.is_some();
                stan.sztuk += sztuki;
                stan.pelne &= pozycja.is_none_or(|p| p.pelny);
                // We wszystkich formatach naraz liczą się tylko te, w których zdjęcie jest zamówione.
                if (pozycja.is_some() || formaty.len() == 1) && !liczby.contains(&sztuki) {
                    liczby.push(sztuki);
                }
            }
            stan.wybranych += usize::from(wybrane);
        }
        stan.po_ile = if let [jedna] = liczby[..] { Some(jedna) } else { None };
        stan.pelne &= stan.wybranych > 0;
        stan
    }

    // ---- zmiany

    pub fn otworz_edycje(&mut self, cx: &mut Context<Self>) {
        self.edycja = Edycja { przed: Some((self.wybor.clone(), self.formaty.clone(), self.format)), ..Edycja::default() };
        self.okno = Some(Okno::Edycja);
        cx.notify();
    }

    pub fn porzuc_edycje(&mut self) {
        if let Some((wybor, formaty, format)) = self.edycja.przed.take() {
            (self.wybor, self.formaty, self.format) = (wybor, formaty, format);
        }
    }

    pub fn zatwierdz_edycje(&mut self) {
        self.edycja.przed = None;
        self.okno = None;
        self.uporzadkuj_kopie();
    }

    /// Kopie, z których klient zrezygnował, znikają z listy i z zaznaczenia.
    fn uporzadkuj_kopie(&mut self) {
        let mut zaznaczenie = self.zaznaczenie.take();
        if let Some(z) = &mut zaznaczenie {
            z.zachowaj(|id| numer_kopii(id) == 0 || self.zamowione(id));
        }
        self.zaznaczenie = zaznaczenie;
        self.posortuj();
    }

    pub fn zmien_zaznaczone(&mut self, zmiana: Zmiana) {
        let zdjecia = self.zaznaczone();
        let papiery: Vec<_> = self.edytowane_formaty().into_iter().map(|k| self.produkt(k).clone()).collect();
        let mut wybor = std::mem::take(&mut self.wybor);
        self.edycja.pominiete = edycja::zmien(&mut wybor, &zdjecia, &papiery, zmiana, |id| self.poznana_proporcja(id));
        self.wybor = wybor;
    }

    fn zmien(&mut self, zmiana: Zmiana, cx: &mut Context<Self>) {
        self.zmien_zaznaczone(zmiana);
        cx.notify();
    }

    fn otworz_inny_format(&mut self, cx: &mut Context<Self>) {
        self.edycja.pominiete = 0;
        self.edycja.inny = InnyFormat { sztuki: Some(1), ..InnyFormat::default() };
        self.okno = Some(Okno::InnyFormat);
        cx.notify();
    }

    fn ustaw_zamiane(&mut self, zamien: bool, cx: &mut Context<Self>) {
        // Przy zamianie zwykle ma zostać tyle sztuk, ile było.
        self.edycja.inny.sztuki = (!zamien).then_some(1);
        self.edycja.inny.zamien = zamien;
        self.edycja.inny.kanal = self.edycja.inny.kanal.filter(|k| self.dostepne_papiery().contains(k));
        cx.notify();
    }

    /// Papiery, które zaznaczone zdjęcia mogą teraz dostać.
    fn dostepne_papiery(&self) -> Vec<Kanal> {
        let (zdjecia, zrodla) = (self.zaznaczone(), self.edytowane_formaty());
        let InnyFormat { zamien, sztuki, .. } = self.edycja.inny;
        let mozna = |nowy: &&Produkt| {
            let zmiana = edycja::InnyFormat { zdjecia: &zdjecia, zrodla: &zrodla, nowy, zamien, sztuki };
            // Do papieru, który klient właśnie edytuje, sztuki dodaje się w poprzednim oknie.
            zrodla[..] != [nowy.kanal] && zmiana.zmiesci_sie(&self.wybor, &self.formaty)
        };
        self.produkty.iter().filter(mozna).map(|p| p.kanal).collect()
    }

    /// Zaznaczone zdjęcia dostają format wybrany w oknie.
    pub fn zmien_format_zaznaczonych(&mut self) {
        let InnyFormat { kanal: Some(kanal), zamien, sztuki } = self.edycja.inny else { return };
        let (zdjecia, zrodla) = (self.zaznaczone(), self.edytowane_formaty());
        let zmiana =
            edycja::InnyFormat { zdjecia: &zdjecia, zrodla: &zrodla, nowy: self.produkt(kanal), zamien, sztuki };
        let po = zmiana.zastosuj(&self.wybor, &self.formaty, |id| self.poznana_proporcja(id));
        self.okno = Some(Okno::Edycja);
        // Zdjęcia bez znanych proporcji mogły zatrzymać stary format, więc nowy się nie mieści.
        let Some(po) = po else {
            self.edycja.pominiete = zdjecia.len();
            return;
        };
        self.format = po.formaty.iter().position(|&k| k == kanal).unwrap_or(0);
        self.edycja.pominiete = po.pominiete;
        self.edycja.wszystkie = false;
        (self.wybor, self.formaty) = (po.wybor, po.formaty);
    }

    // ---- „Drukuj wszystkie”

    pub fn zapytaj_o_druk(&mut self, zdjecia: Vec<ZdjecieId>, skad: SharedString) {
        if !zdjecia.is_empty() {
            self.do_druku = DoDruku { zdjecia, skad, sztuki: 1 };
            self.okno = Some(Okno::DrukujWszystkie);
        }
    }

    /// Każde zdjęcie dostaje tyle sztuk, ile klient wpisał w oknie. Ustawione kadry zostają.
    pub fn drukuj_wszystkie(&mut self) {
        let (DoDruku { zdjecia, sztuki, .. }, kanal) = (std::mem::take(&mut self.do_druku), self.kanal());
        for id in zdjecia {
            self.wybor.ustaw_sztuki(id, kanal, sztuki);
        }
        self.okno = None;
    }

    pub fn okno_druku(&self, cx: &mut Context<Self>) -> Div {
        let DoDruku { zdjecia, skad, sztuki } = &self.do_druku;
        let (ile, produkt) = (zdjecia.len(), self.produkt(self.kanal()));
        let pytanie = match ile {
            1 => format!("Wydrukować 1 zdjęcie w\u{a0}formacie {}?", produkt.nazwa()),
            _ => format!("Wydrukować wszystkie {} w\u{a0}formacie {}?", zdjec(ile), produkt.nazwa()),
        };
        let wybrane = zdjecia.iter().filter(|&&id| self.wybor.pozycja(id, produkt.kanal).is_some()).count();
        let razem = ile as u64 * u64::from(*sztuki);
        let licznik = self.wybor_sztuk(
            sztuki.to_string(),
            (*sztuki <= 1, false),
            cx,
            |k, cx| {
                k.do_druku.sztuki = (k.do_druku.sztuki - 1).max(1);
                cx.notify();
            },
            |k, cx| {
                k.otworz_sztuki(SztukiDla::Wszystkich, k.do_druku.sztuki);
                cx.notify();
            },
            |k, cx| {
                k.do_druku.sztuki = (k.do_druku.sztuki + 1).min(NAJWIECEJ_SZTUK);
                cx.notify();
            },
        );
        let suma = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .items_end()
            .child(div().text_color(rgb(NA_ARKUSZU_DRUGI)).child(format!("Razem {}", odmien(razem, "sztuka", "sztuki", "sztuk"))))
            .child(
                div()
                    .text_size(px(48.0))
                    .line_height(px(60.0))
                    .font_weight(styl::WAGA_TYTULU)
                    .child(Grosze(produkt.cena.0 * razem).to_string()),
            );
        styl::arkusz()
            .w(px(1000.0))
            .p(px(48.0))
            .flex()
            .flex_col()
            .gap(px(32.0))
            .text_color(rgb(NA_ARKUSZU))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(24.0))
                    .child(kolo(ikony::DRUKUJ, 80.0, styl::ARKUSZ_AKCENT_JASNY, styl::ARKUSZ_AKCENT))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(tytul(pytanie))
                            .child(div().text_color(rgb(NA_ARKUSZU_DRUGI)).truncate().child(skad.clone())),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(px(32.0))
                    .child(
                        div()
                            .flex_none()
                            .w(px(470.0))
                            .flex()
                            .flex_col()
                            .gap(px(16.0))
                            .child(etykieta("Sztuk każdego zdjęcia"))
                            .child(licznik),
                    )
                    .child(suma),
            )
            .child(
                div()
                    .line_height(px(34.0))
                    .text_color(rgb(NA_ARKUSZU_DRUGI))
                    .child("Zdjęcia dołączą do zamówienia. Przed wysłaniem możesz je jeszcze zmienić.")
                    .children((wybrane > 0).then(|| {
                        div().child(format!("Wybrane już wcześniej ({wybrane}) też dostaną tę liczbę sztuk."))
                    })),
            )
            .child(self.dolne_przyciski("druk", "Anuluj", "Drukuj wszystkie".into(), false, cx))
    }

    // ---- pasek nad listą

    /// Cały pasek ma kolor zaznaczania, żeby nikt nie pomylił tego trybu z wybieraniem do druku.
    pub fn pasek_zaznaczania(&self, cx: &mut Context<Self>) -> Option<Div> {
        let z = self.zaznaczenie.as_ref()?;
        let wybrane = self.wybor.suma(&self.wybrane_produkty()).zdjecia;
        let napis = match (z.zakres(), z.ile()) {
            (Zakres::Poczatek, _) => "Wskaż pierwsze".to_string(),
            (Zakres::Koniec(_), _) => "Wskaż ostatnie".to_string(),
            (_, 0) => "Zaznaczanie zdjęć".to_string(),
            (_, ile) => format!("Zaznaczono: {ile}"),
        };
        let (zakres, puste) = (z.zakres() != Zakres::Nie, z.ile() == 0);
        let przycisk = |id: &'static str, znak, napis: &'static str, wyglad| {
            Przycisk::nowy(id, napis, wyglad).ikona_przed(znak).wysokosc(60.0)
        };
        let zwykly = Wyglad::NaZaznaczaniu;
        let pasek = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(12.0))
            .h(px(80.0))
            .pl(px(32.0))
            .pr(px(16.0))
            .bg(rgb(styl::ZAZNACZENIE))
            .text_color(rgb(styl::NA_ZAZNACZENIU))
            .child(ikona(ikony::ZAZNACZ, 34.0, styl::NA_ZAZNACZENIU))
            .child(div().flex_1().min_w_0().truncate().text_size(px(DUZE)).font_weight(FontWeight::BOLD).child(napis))
            .child(
                przycisk("od-do", ikony::ZAKRES, "Od – do", if zakres { Wyglad::Zwykly } else { zwykly }).klik(cx.listener(
                    |k, _, _, cx| {
                        k.zaznaczenie.iter_mut().for_each(|z| z.przelacz_zakres());
                        cx.notify();
                    },
                )),
            )
            .child(
                przycisk("zaznacz-wybrane", ikony::PTASZEK, "Zaznacz wszystkie wybrane", zwykly)
                    .wylaczony(wybrane == 0)
                    .klik(cx.listener(|k, _, _, cx| k.zaznacz_wybrane(cx))),
            )
            .child(przycisk("odznacz", ikony::KRZYZYK, "Odznacz", zwykly).wylaczony(puste).klik(cx.listener(
                |k, _, _, cx| {
                    k.zaznaczenie.iter_mut().for_each(|z| z.wyczysc());
                    cx.notify();
                },
            )))
            .child(
                // Jaśnieje po zaznaczeniu pierwszego zdjęcia. Miejsca nie zmienia, żeby pod palcem
                // nie znalazł się nagle inny przycisk.
                przycisk("edytuj", ikony::EDYTUJ, "Edytuj", if puste { zwykly } else { Wyglad::Zwykly })
                    .wylaczony(puste)
                    .klik(cx.listener(move |k, _, _, cx| {
                        if !puste {
                            k.otworz_edycje(cx);
                        }
                    })),
            );
        Some(pasek)
    }

    pub fn wskazowka_zaznaczania(&self) -> Option<(&'static str, &'static str)> {
        let z = self.zaznaczenie.as_ref()?;
        Some(match (z.zakres(), z.ile()) {
            (Zakres::Poczatek, _) => (ikony::ZAKRES, "Dotknij pierwszego zdjęcia, które chcesz zaznaczyć"),
            (Zakres::Koniec(_), _) => (ikony::ZAKRES, "Dotknij ostatniego. Zaznaczą się też wszystkie pomiędzy"),
            (_, 0) => (ikony::PALEC, "Dotknij zdjęć do zmiany. Przytrzymaj jedno, żeby zaznaczyć zakres"),
            _ => (ikony::EDYTUJ, "Dotknij następnych zdjęć albo naciśnij Edytuj"),
        })
    }

    // ---- okna

    /// Na którym papierze klient zmienia zdjęcia. Przy jednym nie ma czego wybierać.
    fn zakladki_edycji(&self, cx: &mut Context<Self>) -> Option<Div> {
        let formaty = self.formaty.iter().enumerate().map(|(i, &kanal)| {
            let wybrany = !self.edycja.wszystkie && i == self.format;
            zakladka(format!("edycja-f{kanal}"), None, self.produkt(kanal).nazwa_krotsza(), wybrany, cx).on_click(cx.listener(
                move |k, _, _, cx| {
                    (k.format, k.edycja.wszystkie) = (i, false);
                    cx.notify();
                },
            ))
        });
        (self.formaty.len() > 1).then(|| {
            let wszystkie = zakladka("edycja-wszystkie", None, "Wszystkie", self.edycja.wszystkie, cx).on_click(cx.listener(
                |k, _, _, cx| {
                    k.edycja.wszystkie = true;
                    cx.notify();
                },
            ));
            div().flex().child(styl::grupa().children(formaty).child(wszystkie))
        })
    }

    pub fn okno_edycji(&self, cx: &mut Context<Self>) -> Div {
        let stan = self.stan_edycji();
        let zadne = stan.wybranych == 0;
        let opis = if zadne {
            "Do druku: jeszcze żadne".to_string()
        } else {
            format!("Do druku: {} z {}, {}", stan.wybranych, stan.zdjec, sztuk(stan.sztuk))
        };
        let naglowek = div()
            .flex()
            .items_center()
            .gap(px(20.0))
            .child(kolo(ikony::EDYTUJ, 72.0, styl::ZAZNACZENIE_JASNE, styl::ZAZNACZENIE))
            .child(tytul(format!("Zmień {}", zdjec(stan.zdjec))))
            .child(div().flex_none().text_color(rgb(NA_ARKUSZU_DRUGI)).child(opis));
        let narzedzie = |id: &'static str, znak, napis: &'static str, wyglad, wylaczony: bool, zmiana, cx: &mut Context<Self>| {
            Przycisk::nowy(id, napis, wyglad).ikona_przed(znak).wysokosc(80.0).pismo(TRESC).rozciagniety().wylaczony(wylaczony).klik(
                cx.listener(move |k, _, _, cx| {
                    if !wylaczony {
                        k.zmien(zmiana, cx);
                    }
                }),
            )
        };
        let (znak_pelnego, wyglad_pelnego) =
            if stan.pelne { (ikony::PTASZEK, Wyglad::Glowny) } else { (ikony::PELNY_KADR, Wyglad::Arkusz) };
        let po_ile = match stan.po_ile {
            Some(ile) => ile.to_string(),
            None => if zadne { "0" } else { "różnie" }.to_string(),
        };
        let bez_sztuk = self.edycja.wszystkie && zadne;
        let sztuki = self.wybor_sztuk(
            po_ile,
            (stan.po_ile == Some(1) || zadne, bez_sztuk),
            cx,
            |k, cx| k.zmien(Zmiana::Mniej, cx),
            |k, cx| {
                let teraz = k.stan_edycji().po_ile.unwrap_or(1).max(1);
                k.otworz_sztuki(SztukiDla::Zaznaczonych, teraz);
                cx.notify();
            },
            |k, cx| k.zmien(Zmiana::Wiecej, cx),
        );
        let rzad = || div().flex().gap(px(16.0));
        let przyciski = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(
                rzad()
                    .child(narzedzie(
                        "edycja-do-druku",
                        ikony::PTASZEK,
                        "Wybierz do druku",
                        Wyglad::Arkusz,
                        stan.wybranych == stan.zdjec && !self.edycja.wszystkie,
                        Zmiana::DoDruku,
                        cx,
                    ))
                    .child(narzedzie("edycja-usun", ikony::KOSZ, "Usuń z druku", Wyglad::Arkusz, zadne, Zmiana::Usun, cx)),
            )
            .child(
                rzad()
                    .child(narzedzie("edycja-obroc", ikony::OBROT, "Obróć ramkę", Wyglad::Arkusz, zadne, Zmiana::Obroc, cx))
                    .child(narzedzie(
                        "edycja-pelny",
                        znak_pelnego,
                        "Pełny kadr",
                        wyglad_pelnego,
                        zadne,
                        Zmiana::PelnyKadr(!stan.pelne),
                        cx,
                    )),
            )
            .child(
                rzad()
                    .child(narzedzie(
                        "edycja-odbij-poziomo",
                        ikony::ODBIJ_POZIOMO,
                        "Odbij w poziomie",
                        Wyglad::Arkusz,
                        zadne,
                        Zmiana::Odbij { poziomo: true },
                        cx,
                    ))
                    .child(narzedzie(
                        "edycja-odbij-pionowo",
                        ikony::ODBIJ_PIONOWO,
                        "Odbij w pionie",
                        Wyglad::Arkusz,
                        zadne,
                        Zmiana::Odbij { poziomo: false },
                        cx,
                    )),
            );
        styl::arkusz()
            .w(px(1400.0))
            .p(px(36.0))
            .flex()
            .flex_col()
            .gap(px(24.0))
            .text_color(rgb(NA_ARKUSZU))
            .child(naglowek)
            .children(self.zakladki_edycji(cx))
            .child(self.pasek_miniatur(stan.zdjec))
            .child(
                div()
                    .flex()
                    .gap(px(40.0))
                    .child(div().flex_none().w(px(470.0)).flex().flex_col().gap(px(16.0)).child(etykieta("Sztuk każdego zdjęcia")).child(sztuki))
                    .child(przyciski),
            )
            .child(
                div().flex().child(
                    Przycisk::nowy("edycja-inny-format", "Inny format: dodaj albo zamień", Wyglad::Arkusz)
                        .ikona_przed(ikony::PLUS)
                        .ikona_po(ikony::PRAWO)
                        .wysokosc(80.0)
                        .rozciagniety()
                        .klik(cx.listener(|k, _, _, cx| k.otworz_inny_format(cx))),
                ),
            )
            .children((self.edycja.pominiete > 0).then(|| {
                ostrzezenie(format!(
                    "Bez zmian: {}. Program jeszcze je wczytuje, spróbuj za chwilę.",
                    zdjec(self.edycja.pominiete)
                ))
            }))
            .child(self.dolne_przyciski("edycja", "Anuluj zmiany", "Gotowe".into(), false, cx))
    }

    pub fn okno_innego_formatu(&self, cx: &mut Context<Self>) -> Div {
        let InnyFormat { kanal, zamien, sztuki } = self.edycja.inny;
        let stan = self.stan_edycji();
        let obecny = if self.edycja.wszystkie { "wszystkie formaty".into() } else { self.produkt(self.kanal()).nazwa_krotsza() };
        let sposob = |id: &'static str, napis: String, opis: &'static str, ten: bool, wylaczony: bool, cx: &mut Context<Self>| {
            let id: SharedString = id.into();
            let wybrany = zamien == ten;
            let (tlo, obrys, ptaszek, drugi) = styl::kolko_papieru(wybrany, wylaczony);
            let pod_palcem = styl::papier(wybrany, wylaczony, true).tlo;
            ubierz(div().id(id.clone()), styl::papier(wybrany, wylaczony, wcisniety(&id, cx)))
                .relative()
                .flex()
                .items_center()
                .gap(px(16.0))
                .h(px(104.0))
                .px(px(18.0))
                .rounded(px(PROMIEN))
                .active(move |s| s.bg(pod_palcem))
                .child(kolko_wyboru(wybrany, tlo, obrys, ptaszek))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().line_height(px(32.0)).font_weight(FontWeight::SEMIBOLD).truncate().child(napis))
                        .child(div().text_size(px(DROBNE)).line_height(px(30.0)).text_color(rgb(drugi)).truncate().child(opis)),
                )
                .child(miejsce(id, false))
                .on_click(cx.listener(move |k, _, _, cx| {
                    if !wylaczony {
                        k.ustaw_zamiane(ten, cx);
                    }
                }))
        };
        let po_ile = sztuki.map_or("jak teraz".into(), |s| s.to_string());
        let po_ile = self.wybor_sztuk(
            po_ile,
            (sztuki.is_none() || sztuki == Some(1) && !zamien, false),
            cx,
            |k, cx| {
                let s = &mut k.edycja.inny.sztuki;
                *s = s.map(|s| s - 1).filter(|&s| s > 0);
                cx.notify();
            },
            |k, cx| {
                k.otworz_sztuki(SztukiDla::InnegoFormatu, k.edycja.inny.sztuki.unwrap_or(1));
                cx.notify();
            },
            |k, cx| {
                let s = &mut k.edycja.inny.sztuki;
                *s = Some((s.unwrap_or(0) + 1).min(NAJWIECEJ_SZTUK));
                cx.notify();
            },
        );
        let za_duzo = self.formaty.len() == NAJWIECEJ_FORMATOW;
        let prawa = div()
            .flex_none()
            .w(px(470.0))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(sposob("inny-dodaj", "Dodaj format".into(), "Dodatkowe odbitki, obecne zostają", false, false, cx))
            .child(sposob(
                "inny-zamien",
                format!("Zamień {obecny}"),
                "Nowe odbitki zamiast obecnych",
                true,
                stan.wybranych == 0,
                cx,
            ))
            .child(etykieta("Sztuk każdego zdjęcia").mt(px(16.0)))
            .child(po_ile)
            .children(za_duzo.then(|| {
                let napis = format!("Zamówienie ma już {NAJWIECEJ_FORMATOW} formaty, więc szarych nie da się wybrać.");
                div().mt(px(8.0)).line_height(px(34.0)).text_color(rgb(NA_ARKUSZU_DRUGI)).child(napis)
            }));
        let ile = if zamien { stan.wybranych } else { stan.zdjec };
        let napis = match kanal {
            None => "Wybierz papier".to_string(),
            Some(_) if zamien => format!("Zamień: {}", zdjec(ile)),
            Some(_) => format!("Dodaj {}", odmien(u64::from(sztuki.unwrap_or(1)) * ile as u64, "odbitkę", "odbitki", "odbitek")),
        };
        let tabela = self.tabela_dla_zaznaczonych(kanal, &self.dostepne_papiery(), cx);
        styl::arkusz()
            .w(px(1840.0))
            .p(px(36.0))
            .flex()
            .flex_col()
            .gap(px(24.0))
            .text_color(rgb(NA_ARKUSZU))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(20.0))
                    .child(kolo(ikony::EDYTUJ, 72.0, styl::ZAZNACZENIE_JASNE, styl::ZAZNACZENIE))
                    .child(tytul(format!("Inny format dla {}", zdjec_dopelniacz(stan.zdjec)))),
            )
            .child(div().flex().gap(px(36.0)).child(tabela.flex_1().min_w_0()).child(prawa))
            .child(self.dolne_przyciski("inny", "Wróć", napis, kanal.is_none(), cx))
    }

    /// Minus, liczba, którą można wpisać, i plus. `wylaczone`: sam minus i wszystko.
    fn wybor_sztuk(
        &self,
        ile: String,
        (minus_wylaczony, wylaczone): (bool, bool),
        cx: &mut Context<Self>,
        mniej: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        wpisz: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        wiecej: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> Div {
        let minus_wylaczony = minus_wylaczony || wylaczone;
        let przycisk = |id: &'static str| Przycisk::nowy(id, "", Wyglad::Arkusz).wysokosc(80.0).szerokosc(110.0);
        let pismo = if ile.parse::<u32>().is_ok() { 40.0 } else { DUZE };
        div()
            .flex()
            .gap(px(12.0))
            .child(przycisk("sztuki-mniej").ikona_przed(ikony::MINUS).wylaczony(minus_wylaczony).klik(cx.listener(
                move |k, _, _, cx| {
                    if !minus_wylaczony {
                        mniej(k, cx);
                    }
                },
            )))
            .child(
                Przycisk::nowy("sztuki-wpisz", ile, Wyglad::Arkusz)
                    .wysokosc(80.0)
                    .pismo(pismo)
                    .rozciagniety()
                    .wylaczony(wylaczone)
                    .klik(cx.listener(move |k, _, _, cx| {
                        if !wylaczone {
                            wpisz(k, cx);
                        }
                    })),
            )
            .child(przycisk("sztuki-wiecej").ikona_przed(ikony::PLUS).wylaczony(wylaczone).klik(cx.listener(
                move |k, _, _, cx| {
                    if !wylaczone {
                        wiecej(k, cx);
                    }
                },
            )))
    }

    fn dolne_przyciski(&self, id: &str, zostan: &'static str, dalej: String, wylaczony: bool, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .gap(px(20.0))
            .child(
                Przycisk::nowy(format!("{id}-zostan"), zostan, Wyglad::Arkusz)
                    .wysokosc(88.0)
                    .rozciagniety()
                    .klik(cx.listener(|k, _, _, cx| k.okno_zostan(cx))),
            )
            .child(
                Przycisk::nowy(format!("{id}-dalej"), dalej, Wyglad::Glowny)
                    .wysokosc(88.0)
                    .rozciagniety()
                    .wylaczony(wylaczony)
                    .klik(cx.listener(move |k, _, window, cx| {
                        if !wylaczony {
                            k.okno_dalej(window, cx);
                        }
                    })),
            )
    }
}

fn tytul(napis: String) -> Div {
    div().flex_1().min_w_0().text_size(px(TYTUL)).line_height(px(52.0)).font_weight(styl::WAGA_TYTULU).child(napis)
}

fn etykieta(napis: &'static str) -> Div {
    div().text_size(px(DUZE)).font_weight(FontWeight::BOLD).child(napis)
}

/// „dla 1 zdjęcia”, „dla 12 zdjęć”.
fn zdjec_dopelniacz(ile: usize) -> String {
    format!("{ile} {}", if ile == 1 { "zdjęcia" } else { "zdjęć" })
}
