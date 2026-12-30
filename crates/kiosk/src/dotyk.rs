//! Prawdziwy dotyk w Windows. GPUI 0.3 widzi palec jako mysz, więc przejmujemy
//! WM_POINTER obok niego i sami przekazujemy palce do aplikacji.

use async_channel::Sender;
use std::{sync::OnceLock, time::Instant};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        Graphics::Gdi::ScreenToClient,
        UI::{
            Input::Pointer::{
                GetPointerInfo, GetPointerType, POINTER_FLAG_CANCELED, POINTER_FLAG_INCONTACT,
                POINTER_FLAG_PRIMARY, POINTER_INFO,
            },
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::{
                POINTER_INPUT_TYPE, PT_TOUCH, RegisterWindowMessageW, WM_NCDESTROY,
                WM_POINTERCAPTURECHANGED, WM_POINTERDOWN, WM_POINTERUP, WM_POINTERUPDATE,
            },
        },
    },
    core::w,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Faza {
    Nacisk,
    Ruch,
    Puszczenie,
    Anulowanie,
}

#[derive(Clone, Copy, Debug)]
pub struct Palec {
    pub id: u32,
    pub faza: Faza,
    /// Fizyczne piksele okna.
    pub x: f32,
    pub y: f32,
    pub czas: f64,
    /// Żaden inny palec nie dotyka teraz ekranu.
    pub pierwszy: bool,
}

/// Sekundy od uruchomienia programu. Wspólny zegar gestów i animacji.
pub fn teraz() -> f64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64()
}

const NASZ_NUMER: usize = 0xF070;

struct Podpiecie {
    kanal: Sender<Palec>,
    autoodtwarzanie: u32,
}

/// Wołać w wątku okna. Podpięcie znika razem z oknem.
pub fn podlacz(okno: HWND, kanal: Sender<Palec>) -> Result<(), String> {
    let autoodtwarzanie = unsafe { RegisterWindowMessageW(w!("QueryCancelAutoPlay")) };
    let dane = Box::into_raw(Box::new(Podpiecie { kanal, autoodtwarzanie }));
    if unsafe { SetWindowSubclass(okno, Some(wiadomosc), NASZ_NUMER, dane as usize) }.as_bool() {
        Ok(())
    } else {
        drop(unsafe { Box::from_raw(dane) });
        Err("nie udało się włączyć obsługi dotyku".into())
    }
}

/// Palec wysłany prosto do okna przez `palec`, z pominięciem Windows.
#[cfg(feature = "proby")]
fn wiadomosc_probna() -> u32 {
    static NUMER: OnceLock<u32> = OnceLock::new();
    *NUMER.get_or_init(|| unsafe { RegisterWindowMessageW(w!("Fotokiosk.ProbnyPalec")) })
}

/// Pokazuje okno pod innymi, żeby próba nie przeszkadzała komuś przy tym komputerze.
#[cfg(feature = "proby")]
pub fn pokaz_na_spodzie(okno: HWND) {
    use windows::Win32::UI::WindowsAndMessaging::*;
    let flagi = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
    _ = unsafe { SetWindowPos(okno, Some(HWND_BOTTOM), 0, 0, 0, 0, flagi) };
}

unsafe extern "system" fn wiadomosc(
    okno: HWND,
    rodzaj: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _numer: usize,
    dane: usize,
) -> LRESULT {
    let podpiecie = dane as *const Podpiecie;
    unsafe {
        match rodzaj {
            WM_POINTERDOWN | WM_POINTERUPDATE | WM_POINTERUP | WM_POINTERCAPTURECHANGED => {
                let id = (wparam.0 & 0xFFFF) as u32;
                let mut typ = POINTER_INPUT_TYPE::default();
                if GetPointerType(id, &mut typ).is_ok() && typ == PT_TOUCH {
                    if let Some(palec) = odczytaj(okno, rodzaj, id) {
                        // Aplikację budzi wątek GPUI; tutaj może być już zajęta.
                        _ = (*podpiecie).kanal.try_send(palec);
                    }
                    // Zero bez DefWindowProc: Windows nie udaje już tym palcem myszy.
                    return LRESULT(0);
                }
            }
            #[cfg(feature = "proby")]
            _ if rodzaj == wiadomosc_probna() => {
                let faza = match wparam.0 & 0xFF {
                    0 => Faza::Nacisk,
                    1 => Faza::Ruch,
                    _ => Faza::Puszczenie,
                };
                let id = (wparam.0 >> 8) as u32;
                let (x, y) = ((lparam.0 & 0xFFFF) as f32, (lparam.0 >> 16 & 0xFFFF) as f32);
                _ = (*podpiecie).kanal.try_send(Palec { id, faza, x, y, czas: teraz(), pierwszy: id == 0 });
                return LRESULT(0);
            }
            // Dopóki kiosk jest na wierzchu, Windows nie pokazuje okna autoodtwarzania.
            _ if rodzaj == (*podpiecie).autoodtwarzanie && rodzaj != 0 => return LRESULT(1),
            WM_NCDESTROY => {
                _ = RemoveWindowSubclass(okno, Some(wiadomosc), NASZ_NUMER);
                drop(Box::from_raw(podpiecie.cast_mut()));
            }
            _ => {}
        }
        DefSubclassProc(okno, rodzaj, wparam, lparam)
    }
}

unsafe fn odczytaj(okno: HWND, rodzaj: u32, id: u32) -> Option<Palec> {
    let mut dane = POINTER_INFO::default();
    let odczytane = unsafe { GetPointerInfo(id, &mut dane) }.is_ok();
    let flaga = |f| dane.pointerFlags.contains(f);
    let faza = match rodzaj {
        WM_POINTERCAPTURECHANGED => Faza::Anulowanie,
        _ if !odczytane => return None,
        _ if flaga(POINTER_FLAG_CANCELED) => Faza::Anulowanie,
        WM_POINTERDOWN => Faza::Nacisk,
        WM_POINTERUP => Faza::Puszczenie,
        _ if flaga(POINTER_FLAG_INCONTACT) => Faza::Ruch,
        // Palec nad ekranem, bez dotyku.
        _ => return None,
    };
    let mut punkt = dane.ptPixelLocation;
    unsafe { _ = ScreenToClient(okno, &mut punkt) };
    Some(Palec {
        id,
        faza,
        x: punkt.x as f32,
        y: punkt.y as f32,
        czas: teraz(),
        pierwszy: flaga(POINTER_FLAG_PRIMARY),
    })
}
