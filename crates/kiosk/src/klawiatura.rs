//! Klawiatura ekranowa na ekranie i okno, w którym klient wpisuje liczbę sztuk. Co robi każdy
//! klawisz, wie `rdzen::klawiatura`.

use crate::{
    aplikacja::{Kiosk, Okno, SztukiDla},
    czesci::{Przycisk, Wyglad},
    ikony,
    motyw::*,
    styl,
};
use gpui::{Context, Div, FontWeight, div, img, prelude::*, px, rgb};
use rdzen::{klawiatura::Klawisz, wybor::NAJWIECEJ_SZTUK};

const ODSTEP: f32 = 12.0;

impl Kiosk {
    /// Klawisze pola, do którego klient teraz pisze: same cyfry albo cała klawiatura z literami,
    /// zależnie od tego, jak powstało. `szer` i `wys` to rozmiar zwykłego klawisza.
    fn klawisze(&self, szer: f32, wys: f32, cx: &mut Context<Self>) -> Div {
        let rzedy = self.klawiatura.rzedy().into_iter().map(|rzad| {
            div().flex().justify_center().gap(px(ODSTEP)).children(rzad.into_iter().map(|(klawisz, ile)| {
                let (napis, znak) = match klawisz {
                    Klawisz::Znak(' ') => ("spacja".to_string(), None),
                    Klawisz::Znak(c) => (c.to_string(), None),
                    Klawisz::Wyczysc => ("Wyczyść".to_string(), None),
                    Klawisz::Cofnij => (String::new(), Some(ikony::COFNIJ)),
                    Klawisz::Shift => (String::new(), Some(ikony::SHIFT)),
                };
                let wlaczony = klawisz == Klawisz::Shift && self.klawiatura.shift();
                let pismo = if napis.chars().count() == 1 { (wys * 0.44).round() } else { TRESC };
                Przycisk::nowy(format!("klawisz{klawisz:?}"), napis, if wlaczony { Wyglad::Glowny } else { Wyglad::Arkusz })
                    .map(|p| if let Some(znak) = znak { p.ikona_przed(znak) } else { p })
                    .pismo(pismo)
                    .szerokosc(ile * szer + (ile - 1.0) * ODSTEP)
                    .wysokosc(wys)
                    .klik(cx.listener(move |k, _, _, cx| {
                        k.klawiatura.nacisnij(klawisz);
                        cx.notify();
                    }))
            }))
        });
        div().flex().flex_none().flex_col().gap(px(ODSTEP)).children(rzedy)
    }

    pub fn okno_sztuk(&self, cx: &mut Context<Self>) -> Div {
        let sztuki = self.klawiatura.liczba();
        let jedno = self.aktywne().filter(|_| self.sztuki_dla == SztukiDla::Aktywnego);
        let zdjecie = jedno.and_then(|id| self.widok_zdjecia(id, self.kanal()));
        let czego = match self.sztuki_dla {
            SztukiDla::Aktywnego => format!("Na papierze {}", self.produkt(self.kanal()).nazwa()),
            SztukiDla::Zaznaczonych | SztukiDla::InnegoFormatu => "Tyle samo dla każdego zaznaczonego zdjęcia".into(),
            SztukiDla::Wszystkich => "Tyle samo dla każdego zdjęcia".into(),
        };
        let pole = div()
            .h(px(112.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(PROMIEN))
            .border_4()
            .border_color(rgb(styl::ARKUSZ_AKCENT))
            .child(
                div()
                    .px(px(14.0))
                    .rounded(px(6.0))
                    // Zaznaczona liczba: pierwsza cyfra ją zastąpi.
                    .when(self.klawiatura.nietknieta(), |d| d.bg(rgb(styl::ARKUSZ_AKCENT_JASNY)))
                    .text_size(px(72.0))
                    .line_height(px(84.0))
                    .font_weight(FontWeight::BOLD)
                    .child(self.klawiatura.tekst().to_string()),
            );
        let lewa = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .justify_between()
            .gap(px(20.0))
            .child(
                div()
                    .child(div().text_size(px(TYTUL)).line_height(px(52.0)).font_weight(styl::WAGA_TYTULU).child("Ile sztuk?"))
                    .child(
                        div()
                            .line_height(px(34.0))
                            .text_color(rgb(NA_ARKUSZU_DRUGI))
                            .child(czego),
                    ),
            )
            .child(
                div().h(px(170.0)).flex().items_center().justify_center().children(zdjecie.map(|(obraz, proporcja)| {
                    let wys = (400.0 / proporcja).min(170.0);
                    img(obraz).flex_none().w(px(wys * proporcja)).h(px(wys)).rounded(px(styl::ROG_ZDJECIA))
                })),
            )
            .child(pole);
        // Nowy format bez ani jednej sztuki nie ma sensu, a z zamówienia jeszcze nie ma czego
        // usunąć. Tak samo przy „Drukuj wszystkie”.
        let dopiero_dochodza = matches!(self.sztuki_dla, SztukiDla::InnegoFormatu | SztukiDla::Wszystkich);
        let wylaczone = sztuki.is_none() || sztuki == Some(0) && dopiero_dochodza;
        let (napis, wyglad) = match sztuki {
            Some(0) if !wylaczone => ("Usuń z zamówienia", Wyglad::Grozny),
            _ => ("Gotowe", Wyglad::Glowny),
        };
        styl::arkusz()
            .w(px(1000.0))
            .p(px(40.0))
            .flex()
            .flex_col()
            .gap(px(32.0))
            .text_color(rgb(NA_ARKUSZU))
            .child(div().flex().gap(px(40.0)).child(lewa).child(self.klawisze(150.0, 88.0, cx)))
            .child(
                div()
                    .flex()
                    .gap(px(20.0))
                    .child(
                        Przycisk::nowy("sztuki-anuluj", "Anuluj", Wyglad::Arkusz)
                            .wysokosc(88.0)
                            .rozciagniety()
                            .klik(cx.listener(|k, _, _, cx| k.okno_zostan(cx))),
                    )
                    .child(
                        Przycisk::nowy("sztuki-gotowe", napis, wyglad)
                            .wysokosc(88.0)
                            .rozciagniety()
                            .wylaczony(wylaczone)
                            .klik(cx.listener(move |k, _, window, cx| {
                                debug_assert_eq!(k.okno, Some(Okno::Sztuki));
                                if !wylaczone {
                                    k.okno_dalej(window, cx);
                                }
                            })),
                    ),
            )
    }
}

// Pole na liczbę sztuk ma trzy znaki, tyle co największa liczba.
const _: () = assert!(NAJWIECEJ_SZTUK == 999);
