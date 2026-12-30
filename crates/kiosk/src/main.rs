#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod aplikacja;
mod czesci;
mod dotyk;
mod ekrany;
mod formaty;
mod ikony;
mod kafelki;
mod motyw;
mod odlozone;
mod podglady;
mod pomiar;

use aplikacja::{Ekran, Kiosk, Wiadomosc};
use czesci::Dotykane;
use gpui::{AnyWindowHandle, App, AsyncApp, Bounds, WindowBounds, WindowOptions, prelude::*, px, size};
use nosniki::Nosnik;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use rdzen::produkty::{self, Produkt};
use std::path::PathBuf;
use windows::Win32::Foundation::HWND;

#[derive(Default)]
struct Ustawienia {
    w_oknie: bool,
    rozmiar: Option<(f32, f32)>,
    foldery: Vec<PathBuf>,
    pomiar: Option<PathBuf>,
}

fn ustawienia() -> Result<Ustawienia, String> {
    let mut u = Ustawienia::default();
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
            _ => return Err(format!("Nieznany argument: {}", a.to_string_lossy())),
        }
    }
    Ok(u)
}

/// Folder danych programu, wspólny dla wszystkich kont Windows.
fn folder_danych() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("ProgramData")?).join("Fotokiosk"))
}

/// Lista produktów z pierwszego miejsca, w którym leży folder `konfiguracja`.
fn wczytaj_produkty() -> Result<Vec<Produkt>, String> {
    let program = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.to_path_buf()));
    let folder = [folder_danych(), program, std::env::current_dir().ok()]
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
    let przygotowane = ustawienia().and_then(|u| Ok((u, wczytaj_produkty()?)));
    let (ustawienia, produkty) = match przygotowane {
        Ok(p) => p,
        Err(e) => return pokaz_blad(&e),
    };
    gpui_platform::application().with_assets(ikony::Zasoby).run(move |cx: &mut App| {
        cx.set_global(Dotykane::default());
        // Alt+F4 kończy program. Blokada wyjścia należy do etapu wdrożenia.
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        cx.spawn(async move |cx| {
            if let Err(e) = uruchom(ustawienia, produkty, cx).await {
                pokaz_blad(&e);
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });
}

async fn uruchom(u: Ustawienia, produkty: Vec<Produkt>, cx: &mut AsyncApp) -> Result<(), String> {
    let (podglady, gotowe_podglady) = podglady::Podglady::nowe();
    let (nadaj, wiadomosci) = async_channel::unbounded();
    let pomiar = u.pomiar.map(pomiar::Pomiar::nowy);
    let odlozone = folder_danych().unwrap_or_else(std::env::temp_dir).join("odlozone");
    let do_sprzatania = odlozone.clone();
    std::thread::spawn(move || {
        loop {
            odlozone::posprzataj(&do_sprzatania);
            std::thread::sleep(std::time::Duration::from_secs(600));
        }
    });

    let (szer, wys) = u.rozmiar.unwrap_or((1600.0, 900.0));
    let ramka = cx.update(|cx| Bounds::centered(None, size(px(szer), px(wys)), cx));
    let opcje = WindowOptions {
        window_bounds: Some(if u.w_oknie {
            WindowBounds::Windowed(ramka)
        } else {
            WindowBounds::Fullscreen(ramka)
        }),
        // Kiosk ma działać tak samo płynnie, gdy okno chwilowo nie jest aktywne.
        inactive_frame_interval: None,
        ..Default::default()
    };
    let do_aplikacji = nadaj.clone();
    let otwieranie = cx.update(|cx| {
        cx.open_window(opcje, |window, cx| {
            window.set_window_title("Fotokiosk");
            cx.new(|_| Kiosk::nowy(produkty, podglady, do_aplikacji, odlozone, pomiar))
        })
    });
    let okno = otwieranie.await.map_err(|e| e.to_string())?;

    let (palce_nadaj, palce) = async_channel::unbounded();
    okno.update(cx, |kiosk, window, cx| {
        let uchwyt = HasWindowHandle::window_handle(window).map_err(|e| e.to_string())?;
        let RawWindowHandle::Win32(uchwyt) = uchwyt.as_raw() else {
            return Err("nieznany rodzaj okna".to_string());
        };
        dotyk::podlacz(HWND(uchwyt.hwnd.get() as *mut _), palce_nadaj)?;

        kiosk.nosniki = u.foldery.into_iter().map(Nosnik::folder).collect();
        if kiosk.pomiar.is_some() {
            let folder = kiosk.nosniki.first().cloned().ok_or("Pomiar wymaga --folder")?;
            kiosk.pomiar.as_mut().unwrap().zacznij();
            kiosk.otworz(folder, window, cx);
            let pierwszy = kiosk.produkty.iter().find(|p| p.format == "10x15").unwrap_or(&kiosk.produkty[0]);
            kiosk.formaty = vec![pierwszy.kanal];
            kiosk.ekran = Ekran::Zdjecia;
        }
        Ok(())
    })
    .map_err(|e| e.to_string())??;

    nosniki::obserwuj(move |zmiana| nadaj.send_blocking(Wiadomosc::Nosniki(zmiana)).is_ok());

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
