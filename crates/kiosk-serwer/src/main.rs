//! Wydaje maszynie Noritsu zlecenia zapisane przez kiosk. Osobny program, więc działa dalej,
//! gdy okno kiosku się zamknie. Nie ma domyślnego portu ani adresu: uruchomiony przypadkiem
//! niczego nie wyśle do druku.

use maszyna::Serwer;
use std::{
    net::Ipv4Addr,
    path::{Path, PathBuf},
    process::ExitCode,
    thread,
    time::{Duration, Instant},
};
use zlecenia::{Dziennik, Licznik, Magazyn, Szablon, plik_konta, plik_licznika};

const POMOC: &str = "\
Wydawanie zleceń maszynie:
  kiosk-serwer --port <port> --maszyna <adres IP>

Przygotowanie kiosku, jednorazowo:
  kiosk-serwer --ustaw-konto <order.xml z archiwum SPC>
  kiosk-serwer --ustaw-licznik <ostatni numer użyty przez SPC>

Wszędzie można dodać --dane <folder>. Domyślnie to %ProgramData%\\Fotokiosk.";

/// SPC trzyma archiwum tyle samo.
const ARCHIWUM: Duration = Duration::from_secs(14 * 24 * 3600);
/// Po takim czasie bez pytań wiadomo, że zlecenia nie wychodzą.
const CISZA: Duration = Duration::from_secs(120);

enum Zadanie {
    Pracuj { port: u16, maszyna: Ipv4Addr },
    Konto(PathBuf),
    Licznik(u16),
}

fn main() -> ExitCode {
    let wynik = argumenty(std::env::args().skip(1)).and_then(|(zadanie, dane)| match zadanie {
        Zadanie::Pracuj { port, maszyna } => pracuj(&dane, port, maszyna),
        Zadanie::Konto(xml) => ustaw_konto(&dane, &xml),
        Zadanie::Licznik(ostatni) => ustaw_licznik(&dane, ostatni),
    });
    match wynik {
        Ok(tekst) => {
            println!("{tekst}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn argumenty(mut a: impl Iterator<Item = String>) -> Result<(Zadanie, PathBuf), String> {
    let (mut dane, mut port, mut maszyna, mut konto, mut licznik) = (None, None, None, None, None);
    while let Some(nazwa) = a.next() {
        let wartosc = a.next().ok_or_else(|| POMOC.to_string())?;
        let zla = || format!("Zła wartość {nazwa}: {wartosc}");
        match nazwa.as_str() {
            "--dane" => dane = Some(PathBuf::from(wartosc)),
            "--port" => port = Some(wartosc.parse().map_err(|_| zla())?),
            "--maszyna" => maszyna = Some(wartosc.parse().map_err(|_| zla())?),
            "--ustaw-konto" => konto = Some(PathBuf::from(wartosc)),
            "--ustaw-licznik" => licznik = Some(wartosc.parse().map_err(|_| zla())?),
            _ => return Err(format!("Nieznany argument: {nazwa}\n\n{POMOC}")),
        }
    }
    let zadanie = match (port, maszyna, konto, licznik) {
        (Some(port), Some(maszyna), None, None) => Zadanie::Pracuj { port, maszyna },
        (None, None, Some(xml), None) => Zadanie::Konto(xml),
        (None, None, None, Some(ostatni)) => Zadanie::Licznik(ostatni),
        _ => return Err(POMOC.into()),
    };
    let domyslny = || Some(PathBuf::from(std::env::var_os("ProgramData")?).join("Fotokiosk"));
    Ok((zadanie, dane.or_else(domyslny).ok_or("Brak zmiennej ProgramData, podaj --dane")?))
}

fn pracuj(dane: &Path, port: u16, maszyna: Ipv4Addr) -> Result<String, String> {
    let dziennik = Dziennik::nowy(dane, true);
    let otworz = || {
        let magazyn = Magazyn::otworz(dane, dziennik.clone())
            .map_err(|e| format!("Nie można otworzyć folderu {}: {e}", dane.display()))?;
        Serwer::otworz(magazyn, maszyna, port, dziennik.clone())
    };
    let serwer = otworz().inspect_err(|e| dziennik.zapisz(e))?;
    dziennik.zapisz(format!("Serwer działa: port {port}, maszyna {maszyna}, folder {}", dane.display()));
    thread::scope(|s| {
        s.spawn(|| pilnuj(&serwer, &dziennik));
        serwer.pracuj()
    })
}

/// Sprząta archiwum i zapisuje, kiedy maszyna przestaje i znów zaczyna pytać.
fn pilnuj(serwer: &Serwer, dziennik: &Dziennik) {
    let (mut sprzatanie, mut milczy) = (None::<Instant>, false);
    loop {
        if sprzatanie.is_none_or(|kiedy| kiedy.elapsed() > Duration::from_secs(3600)) {
            sprzatanie = Some(Instant::now());
            serwer.magazyn().posprzataj_archiwum(ARCHIWUM);
        }
        if milczy != (serwer.cisza() > CISZA) {
            milczy = !milczy;
            dziennik.zapisz(if milczy {
                "UWAGA: maszyna nie pyta o zlecenia od dwóch minut. Zlecenia nie wychodzą"
            } else {
                "Maszyna znów pyta o zlecenia"
            });
        }
        thread::sleep(Duration::from_secs(5));
    }
}

fn ustaw_konto(dane: &Path, xml: &Path) -> Result<String, String> {
    let tekst = std::fs::read_to_string(xml).map_err(|e| format!("Nie można odczytać {}: {e}", xml.display()))?;
    let szablon = Szablon::ze_zlecenia_spc(&tekst)?;
    folder(dane)?;
    szablon.zapisz(&plik_konta(dane))?;
    Ok(format!("Konto zapisane w {}. Uruchom kiosk ponownie.", dane.display()))
}

fn ustaw_licznik(dane: &Path, ostatni: u16) -> Result<String, String> {
    folder(dane)?;
    Licznik::nowy(plik_licznika(dane)).ustaw(ostatni)?;
    Ok(format!("Licznik ustawiony. Następne zlecenie dostanie numer {:03}.", ostatni % 999 + 1))
}

fn folder(dane: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dane).map_err(|e| format!("Nie można utworzyć {}: {e}", dane.display()))
}

#[cfg(test)]
mod testy {
    use super::*;

    fn arg(tekst: &str) -> Result<(Zadanie, PathBuf), String> {
        argumenty(tekst.split_whitespace().map(String::from))
    }

    #[test]
    fn bez_portu_i_adresu_nic_sie_nie_uruchamia() {
        for zle in [
            "",
            "--port 10690",
            "--maszyna 127.0.0.1",
            "--port 10690 --maszyna",
            "--port 99999 --maszyna 127.0.0.1",
            "--port 10690 --maszyna MASZYNA",
            "--port 10690 --maszyna 127.0.0.1 --ustaw-licznik 5",
            "--ustaw-licznik 5 --ustaw-konto a.xml",
            "--cos x",
        ] {
            assert!(arg(zle).is_err(), "{zle}");
        }
        let (zadanie, dane) = arg("--port 10690 --maszyna 127.0.0.1 --dane C:\\x").unwrap();
        assert!(matches!(zadanie, Zadanie::Pracuj { port: 10690, maszyna: Ipv4Addr::LOCALHOST }));
        assert_eq!(dane, Path::new("C:\\x"));
        assert!(arg("--ustaw-licznik 655").unwrap().1.ends_with("Fotokiosk"));
    }
}
