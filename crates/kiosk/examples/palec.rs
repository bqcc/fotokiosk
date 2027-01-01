//! Udaje palce na oknie Fotokiosku i robi zrzuty tego okna. Do prób bez ekranu dotykowego.
//!
//! cargo run --example palec -- "stuknij 300 400" "przesun 900 700 900 300 200" "zrzut a.png"
//!
//! Współrzędne w pikselach wnętrza okna, czas w milisekundach. Przed każdym dotknięciem
//! sprawdza, czy pod palcem naprawdę jest Fotokiosk, więc nie dotknie innego programu.
//!
//! Tryb cichy (zmienna FOTOKIOSK_CICHO=1, program zbudowany z `--features proby`): palce idą
//! wiadomościami prosto do okna, które może leżeć pod innymi. Nic nie zabiera ekranu.
//! Gdy takich programów działa kilka, `FOTOKIOSK_PROCES` wybiera jeden po numerze procesu.

use std::{thread::sleep, time::{Duration, Instant}};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, POINT, RECT, WPARAM},
        Graphics::Gdi::{
            BI_RGB, BITMAPINFO, BITMAPINFOHEADER, ClientToScreen, CreateCompatibleBitmap,
            CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits,
            ReleaseDC, SelectObject,
        },
        Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow},
        UI::{
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext},
            Input::Pointer::*,
            WindowsAndMessaging::*,
        },
    },
    core::w,
};

struct Okno {
    okno: HWND,
    /// Numer wiadomości trybu cichego.
    cicho: Option<u32>,
}

impl Okno {
    fn dotyk(&self, palce: &[(u32, f32, f32)], flagi: POINTER_FLAGS) {
        if let Some(wiadomosc) = self.cicho {
            let faza = match () {
                _ if flagi.contains(POINTER_FLAG_DOWN) => 0,
                _ if flagi.contains(POINTER_FLAG_UP) => 2,
                _ => 1,
            };
            for &(id, x, y) in palce {
                let polozenie = LPARAM(((y.max(0.0) as isize) << 16) | (x.max(0.0) as isize & 0xFFFF));
                let palec = WPARAM(faza | (id as usize) << 8);
                unsafe { PostMessageW(Some(self.okno), wiadomosc, palec, polozenie) }.unwrap();
            }
            return;
        }
        let kontakty: Vec<_> = palce
            .iter()
            .map(|&(id, x, y)| {
                let mut p = POINT { x: x as i32, y: y as i32 };
                unsafe {
                    _ = ClientToScreen(self.okno, &mut p);
                    if flagi.contains(POINTER_FLAG_DOWN) {
                        let pod_palcem = GetAncestor(WindowFromPoint(p), GA_ROOT);
                        assert_eq!(pod_palcem, self.okno, "pod palcem jest inne okno, przerywam");
                    }
                }
                POINTER_TOUCH_INFO {
                    pointerInfo: POINTER_INFO {
                        pointerType: PT_TOUCH,
                        pointerId: id,
                        pointerFlags: flagi,
                        ptPixelLocation: p,
                        ..Default::default()
                    },
                    touchMask: TOUCH_MASK_CONTACTAREA,
                    rcContact: RECT { left: p.x - 4, top: p.y - 4, right: p.x + 4, bottom: p.y + 4 },
                    ..Default::default()
                }
            })
            .collect();
        unsafe { InjectTouchInput(&kontakty) }.expect("InjectTouchInput");
    }

    /// Ruch palców po liniach prostych, z krokiem co 8 ms jak w prawdziwym ekranie.
    fn ruch(&self, tory: &[[f32; 4]], ms: u64, przytrzymaj: u64, na_koncu: u64) {
        let gdzie = |t: f32| -> Vec<_> {
            tory.iter()
                .enumerate()
                .map(|(i, &[x0, y0, x1, y1])| (i as u32, x0 + (x1 - x0) * t, y0 + (y1 - y0) * t))
                .collect()
        };
        let w_dotyku = POINTER_FLAG_INRANGE | POINTER_FLAG_INCONTACT;
        self.dotyk(&gdzie(0.0), w_dotyku | POINTER_FLAG_DOWN);
        let lez = |t: f32, ms: u64| {
            let start = Instant::now();
            while start.elapsed() < Duration::from_millis(ms) {
                sleep(Duration::from_millis(8));
                self.dotyk(&gdzie(t), w_dotyku | POINTER_FLAG_UPDATE);
            }
        };
        lez(0.0, przytrzymaj);
        let start = Instant::now();
        loop {
            let t = (start.elapsed().as_secs_f32() * 1000.0 / ms.max(1) as f32).min(1.0);
            self.dotyk(&gdzie(t), w_dotyku | POINTER_FLAG_UPDATE);
            if t >= 1.0 {
                break;
            }
            sleep(Duration::from_millis(8));
        }
        lez(1.0, na_koncu);
        self.dotyk(&gdzie(1.0), POINTER_FLAG_UP);
    }

    /// Przeciągnięcie myszą. Wiadomości idą prosto do okna, kursor na ekranie się nie rusza.
    fn mysz(&self, [x0, y0, x1, y1]: [f32; 4]) {
        let wyslij = |rodzaj, klawisze, x: f32, y: f32| unsafe {
            let polozenie = LPARAM(((y as isize) << 16) | (x as isize & 0xFFFF));
            PostMessageW(Some(self.okno), rodzaj, WPARAM(klawisze), polozenie).unwrap();
            sleep(Duration::from_millis(12));
        };
        const LEWY: usize = 1;
        wyslij(WM_LBUTTONDOWN, LEWY, x0, y0);
        if (x0, y0) != (x1, y1) {
            for i in 1..=20 {
                let t = i as f32 / 20.0;
                wyslij(WM_MOUSEMOVE, LEWY, x0 + (x1 - x0) * t, y0 + (y1 - y0) * t);
            }
            sleep(Duration::from_millis(150));
        }
        wyslij(WM_LBUTTONUP, 0, x1, y1);
    }

    fn zrzut(&self) -> image::RgbaImage {
        unsafe {
            let mut r = RECT::default();
            GetClientRect(self.okno, &mut r).unwrap();
            let ekran = GetDC(None);
            let dc = CreateCompatibleDC(Some(ekran));
            let bitmapa = CreateCompatibleBitmap(ekran, r.right, r.bottom);
            let stara = SelectObject(dc, bitmapa.into());
            // PW_CLIENTONLY | PW_RENDERFULLCONTENT: samo wnętrze okna, także rysowane przez kartę.
            assert!(PrintWindow(self.okno, dc, PRINT_WINDOW_FLAGS(3)).as_bool());
            SelectObject(dc, stara);
            let mut opis = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: r.right,
                    biHeight: -r.bottom,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut piksele = vec![0u8; (r.right * r.bottom * 4) as usize];
            let bufor = Some(piksele.as_mut_ptr().cast());
            GetDIBits(dc, bitmapa, 0, r.bottom as u32, bufor, &mut opis, DIB_RGB_COLORS);
            _ = DeleteObject(bitmapa.into());
            _ = DeleteDC(dc);
            ReleaseDC(None, ekran);
            for p in piksele.as_chunks_mut::<4>().0 {
                p.swap(0, 2);
                p[3] = 255;
            }
            image::RgbaImage::from_raw(r.right as u32, r.bottom as u32, piksele).unwrap()
        }
    }
}

fn main() {
    unsafe {
        _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        // Próba w trybie cichym ma inny tytuł, więc nie pomyli się z kioskiem, którego ktoś używa.
        let cicho = std::env::var_os("FOTOKIOSK_CICHO").is_some();
        let tytul = if cicho { w!("Fotokiosk próba") } else { w!("Fotokiosk") };
        let proces = std::env::var("FOTOKIOSK_PROCES").ok().and_then(|p| p.parse::<u32>().ok());
        let mut okna = Vec::new();
        while let Ok(okno) = FindWindowExW(None, okna.last().copied(), None, tytul) {
            okna.push(okno);
        }
        okna.retain(|&okno| {
            let mut czyje = 0;
            GetWindowThreadProcessId(okno, Some(&mut czyje));
            proces.is_none_or(|p| p == czyje)
        });
        // Drugie okno może należeć do kogoś, kto właśnie używa programu.
        let [okno] = okna[..] else { panic!("okien Fotokiosku ma być jedno, a jest {}", okna.len()) };
        let cicho = cicho.then(|| RegisterWindowMessageW(w!("Fotokiosk.ProbnyPalec")));
        let okno = Okno { okno, cicho };
        if cicho.is_none() {
            InitializeTouchInjection(2, TOUCH_FEEDBACK_NONE).unwrap();
        }
        for polecenie in std::env::args().skip(1) {
            let czesci: Vec<_> = polecenie.split_whitespace().collect();
            let n: Vec<f32> = czesci[1..].iter().filter_map(|c| c.parse().ok()).collect();
            match (czesci[0], &n[..]) {
                ("stuknij", &[x, y]) => okno.ruch(&[[x, y, x, y]], 0, 60, 0),
                // Puszczone w ruchu, więc lista odjeżdża rozpędem.
                ("machnij", &[x0, y0, x1, y1, ms]) => okno.ruch(&[[x0, y0, x1, y1]], ms as u64, 0, 0),
                // Palec staje przed puszczeniem.
                ("przesun", &[x0, y0, x1, y1, ms]) => okno.ruch(&[[x0, y0, x1, y1]], ms as u64, 0, 150),
                ("przytrzymaj", &[x0, y0, x1, y1, ms]) => okno.ruch(&[[x0, y0, x1, y1]], ms as u64, 500, 150),
                ("szczypnij", &[x, y, od, do_, ms]) => {
                    okno.ruch(&[[x - od, y, x - do_, y], [x + od, y, x + do_, y]], ms as u64, 30, 100)
                }
                ("mysz", &[x0, y0, x1, y1]) => okno.mysz([x0, y0, x1, y1]),
                ("czekaj", &[ms]) => sleep(Duration::from_millis(ms as u64)),
                ("zrzut", _) => okno.zrzut().save(czesci[1]).unwrap(),
                // Wycinek powiększony bez wygładzania, żeby było widać pojedyncze piksele.
                ("lupa", &[x, y, szer, wys, razy]) => {
                    let [x, y, szer, wys, razy] = [x, y, szer, wys, razy].map(|v| v as u32);
                    let wycinek = image::imageops::crop_imm(&okno.zrzut(), x, y, szer, wys).to_image();
                    let filtr = image::imageops::FilterType::Nearest;
                    image::imageops::resize(&wycinek, szer * razy, wys * razy, filtr).save(czesci[6]).unwrap();
                }
                _ => panic!("nie rozumiem: {polecenie}"),
            }
        }
    }
}
