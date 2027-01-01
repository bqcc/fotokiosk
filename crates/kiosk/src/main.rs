#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod aplikacja;
mod czesci;
mod dotyk;
mod edycja;
mod ekrany;
mod filtr;
mod formaty;
mod ikony;
mod kafelki;
mod klawiatura;
mod kopie;
mod motyw;
mod odlozone;
mod podglady;
mod pomiar;
#[cfg(feature = "proby")]
mod pomiar_kopii;
mod styl;

use aplikacja::{Kiosk, Wiadomosc};
use czesci::Dotykane;
use gpui::{AnyWindowHandle, App, AsyncApp, Bounds, WindowBounds, WindowOptions, prelude::*, px, size};
use nosniki::Nosnik;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use rdzen::produkty::{self, Produkt};
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::HWND;
use zlecenia::Wysylka;

#[derive(Default)]
struct Ustawienia {
    w_oknie: bool,
    rozmiar: Option<(f32, f32)>,
    foldery: Vec<PathBuf>,
    pomiar: Option<PathBuf>,
    #[cfg(feature = "proby")]
    pomiar_kopii: bool,
    /// Folder danych programu, wspólny dla wszystkich kont Windows.
    dane: PathBuf,
    /// Na ekranie większym niż w kiosku: okno wielkości ekranu kiosku zamiast całego ekranu.
    pokaz: bool,
}

/// Gdy taki folder leży obok programu, dwukrotne kliknięcie uruchamia pokaz.
const ZDJECIA_POKAZOWE: &str = "Zdjęcia pokazowe";

/// Pokaz ma własny folder danych, więc nigdy nie skorzysta z ustawień wysyłania z kiosku.
fn pokaz() -> Option<Ustawienia> {
    let obok = std::env::current_exe().ok()?.parent()?.to_path_buf();
    let zdjecia = obok.join(ZDJECIA_POKAZOWE);
    let dane = obok.join("dane-probne");
    zdjecia.is_dir().then(|| Ustawienia { foldery: vec![zdjecia], dane, pokaz: true, ..Default::default() })
}

fn ustawienia() -> Result<Ustawienia, String> {
    if std::env::args_os().len() == 1
        && let Some(u) = pokaz()
    {
        return Ok(u);
    }
    let dane = std::env::var_os("ProgramData").map_or_else(std::env::temp_dir, PathBuf::from).join("Fotokiosk");
    let mut u = Ustawienia { dane, ..Default::default() };
    let mut argumenty = std::env::args_os().skip(1);
    while let Some(a) = argumenty.next() {
        let mut wartosc = || argumenty.next().map(PathBuf::from).ok_or("Brak wartości po argumencie");
        match a.to_str() {
            Some("--okno") => u.w_oknie = true,
            // Wnętrze okna, np. 1920x1080 jak na kiosku.
            Some("--rozmiar") => {
                let tekst = wartosc()?.to_string_lossy().into_owned();
                let liczby = tekst.split_once('x').and_then(|(s, w)| Some((s.parse().ok()?, w.parse().ok()?)));
                u.rozmiar = Some(liczby.ok_or(format!("Zły rozmiar okna: {tekst}"))?);
                u.w_oknie = true;
            }
            Some("--folder") => u.foldery.push(wartosc()?),
            Some("--pomiar") => u.pomiar = Some(wartosc()?),
            #[cfg(feature = "proby")]
            Some("--pomiar-kopii") => {
                u.pomiar = Some(wartosc()?);
                u.pomiar_kopii = true;
            }
            Some("--dane") => u.dane = wartosc()?,
            _ => return Err(format!("Nieznany argument: {}", a.to_string_lossy())),
        }
    }
    Ok(u)
}

/// Lista produktów z pierwszego miejsca, w którym leży folder `konfiguracja`.
fn wczytaj_produkty(dane: &Path) -> Result<Vec<Produkt>, String> {
    let program = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.to_path_buf()));
    let folder = [Some(dane.into()), program, std::env::current_dir().ok()]
        .into_iter()
        .flatten()
        .map(|p| p.join("konfiguracja"))
        .find(|p| p.is_dir())
        .ok_or("Nie ma folderu „konfiguracja” z listą produktów.")?;
    let czytaj = |nazwa: &str| {
        let plik = folder.join(nazwa);
        std::fs::read_to_string(&plik).map_err(|e| format!("{}: {e}", plik.display()))
    };
    produkty::wczytaj(&czytaj("produkty-spc.csv")?, &czytaj("kanaly.csv")?)
}

fn main() {
    let przygotuj = || -> Result<_, String> {
        let u = ustawienia()?;
        let produkty = wczytaj_produkty(&u.dane)?;
        // Bez tej biblioteki każde zdjęcie z iPhone'a wyglądałoby na uszkodzone.
        obraz::sprawdz_heif()?;
        let wysylka = if u.pomiar.is_none() { Wysylka::otworz(&u.dane)? } else { None };
        Ok((u, produkty, wysylka))
    };
    let (ustawienia, produkty, wysylka) = match przygotuj() {
        Ok(p) => p,
        Err(e) => return pokaz_blad(&e),
    };
    gpui_platform::application().with_assets(ikony::Zasoby).run(move |cx: &mut App| {
        cx.set_global(Dotykane::default());
        let czcionki = styl::CZCIONKI.iter().map(|&c| std::borrow::Cow::Borrowed(c)).collect();
        if let Err(e) = cx.text_system().add_fonts(czcionki) {
            eprintln!("Czcionki: {e}");
        }
        // Alt+F4 kończy program. Blokada wyjścia należy do etapu wdrożenia.
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        cx.spawn(async move |cx| {
            if let Err(e) = uruchom(ustawienia, produkty, wysylka, cx).await {
                pokaz_blad(&e);
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });
}

async fn uruchom(
    u: Ustawienia,
    produkty: Vec<Produkt>,
    wysylka: Option<Wysylka>,
    cx: &mut AsyncApp,
) -> Result<(), String> {
    let (podglady, gotowe_podglady) = podglady::Podglady::nowe();
    let (nadaj, wiadomosci) = async_channel::unbounded();
    #[cfg(feature = "proby")]
    let scenariusz = u.pomiar.clone().filter(|_| u.pomiar_kopii).map(pomiar_kopii::Scenariusz::nowy);
    let pomiar = u.pomiar.map(pomiar::Pomiar::nowy);
    #[cfg(feature = "proby")]
    let pomiar = pomiar.map(|mut p| {
        p.scenariusz = scenariusz;
        p
    });
    let odlozone = u.dane.join("odlozone");
    odlozone::po_awarii(&odlozone);
    let o_kopii: async_channel::Sender<Wiadomosc> = nadaj.clone();
    let skopiowano = move || _ = o_kopii.send_blocking(Wiadomosc::Skopiowano);
    let kopie = kopie::Kopie::nowe(u.dane.join("kopie"), odlozone.clone(), podglady.przepustka(), skopiowano);
    let (do_sprzatania, zbedne_kopie) = (odlozone.clone(), kopie.clone());
    std::thread::spawn(move || {
        loop {
            odlozone::posprzataj(&do_sprzatania);
            zbedne_kopie.posprzataj();
            std::thread::sleep(std::time::Duration::from_secs(600));
        }
    });

    let (szer, wys) = u.rozmiar.unwrap_or(if u.pokaz { (1920.0, 1080.0) } else { (1600.0, 900.0) });
    let (ramka, w_oknie) = cx.update(|cx| {
        let ekran = cx.primary_display().map(|e| e.bounds().size);
        let wiekszy = ekran.is_some_and(|e| e.width > px(1920.0) && e.height > px(1120.0));
        (Bounds::centered(None, size(px(szer), px(wys)), cx), u.w_oknie || u.pokaz && wiekszy)
    });
    let opcje = WindowOptions {
        window_bounds: Some(if w_oknie {
            WindowBounds::Windowed(ramka)
        } else {
            WindowBounds::Fullscreen(ramka)
        }),
        // Kiosk ma działać tak samo płynnie, gdy okno chwilowo nie jest aktywne.
        inactive_frame_interval: None,
        focus: cfg!(not(feature = "proby")),
        ..Default::default()
    };
    let do_aplikacji = nadaj.clone();
    let otwieranie = cx.update(|cx| {
        cx.open_window(opcje, |window, cx| {
            window.set_window_title(if cfg!(feature = "proby") { "Fotokiosk próba" } else { "Fotokiosk" });
            cx.new(|_| Kiosk::nowy(produkty, podglady, do_aplikacji, odlozone, kopie, wysylka, pomiar))
        })
    });
    let okno = otwieranie.await.map_err(|e| e.to_string())?;

    let (palce_nadaj, palce) = async_channel::unbounded();
    okno.update(cx, |kiosk, window, cx| {
        let uchwyt = HasWindowHandle::window_handle(window).map_err(|e| e.to_string())?;
        let RawWindowHandle::Win32(uchwyt) = uchwyt.as_raw() else {
            return Err("nieznany rodzaj okna".to_string());
        };
        let uchwyt = HWND(uchwyt.hwnd.get() as *mut _);
        dotyk::podlacz(uchwyt, palce_nadaj)?;
        #[cfg(feature = "proby")]
        dotyk::pokaz_na_spodzie(uchwyt);

        kiosk.nosniki = u.foldery.into_iter().map(Nosnik::folder).collect();
        if kiosk.pomiar.is_some() {
            // Bez folderu pomiar zacznie się na pierwszym podłączonym telefonie.
            if let Some(folder) = kiosk.nosniki.first().cloned() {
                kiosk.zacznij_pomiar(folder, window, cx);
            }
        }
        Ok(())
    })
    .map_err(|e| e.to_string())??;

    // W próbie można nie pokazywać nośników, które ktoś ma akurat podłączone.
    if cfg!(not(feature = "proby")) || std::env::var_os("FOTOKIOSK_BEZ_NOSNIKOW").is_none() {
        nosniki::obserwuj(move |zmiana| nadaj.send_blocking(Wiadomosc::Nosniki(zmiana)).is_ok());
    }

    // Dwa źródła wiadomości, jedna droga do aplikacji. Podglądy idą paczkami, żeby
    // kilkanaście gotowych naraz oznaczało jedno rysowanie.
    cx.spawn(async move |cx| {
        while let Ok(w) = wiadomosci.recv().await {
            if okno.update(cx, |kiosk, window, cx| kiosk.wiadomosc(w, window, cx)).is_err() {
                return;
            }
        }
    })
    .detach();
    cx.spawn(async move |cx| {
        while let Ok(pierwszy) = gotowe_podglady.recv().await {
            let wynik = okno.update(cx, |kiosk, window, cx| {
                kiosk.wiadomosc(Wiadomosc::Podglad(pierwszy), window, cx);
                while let Ok(nastepny) = gotowe_podglady.try_recv() {
                    kiosk.wiadomosc(Wiadomosc::Podglad(nastepny), window, cx);
                }
            });
            if wynik.is_err() {
                return;
            }
        }
    })
    .detach();

    let dowolne: AnyWindowHandle = okno.into();
    cx.spawn(async move |cx| {
        while let Ok(palec) = palce.recv().await {
            // Poza listą zdjęć palec należy do przycisków, a czego one nie chcą, dostaje GPUI.
            let do_gpui = okno.update(cx, |kiosk, window, cx| {
                let skala = window.scale_factor();
                if kiosk.palec(palec, skala, cx) {
                    return Vec::new();
                }
                cx.notify();
                cx.global::<Dotykane>().clone().palec(palec, skala)
            });
            let Ok(do_gpui) = do_gpui else { return };
            for zdarzenie in do_gpui {
                let wynik = dowolne.update(cx, |_, window, cx| window.dispatch_event(zdarzenie, cx));
                if wynik.is_err() {
                    return;
                }
            }
        }
    })
    .detach();
    cx.update(|cx| cx.activate(true));
    Ok(())
}

fn pokaz_blad(tekst: &str) {
    use windows::{
        Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW},
        core::{HSTRING, w},
    };
    eprintln!("{tekst}");
    unsafe { MessageBoxW(None, &HSTRING::from(tekst), w!("Fotokiosk"), MB_ICONERROR) };
}
