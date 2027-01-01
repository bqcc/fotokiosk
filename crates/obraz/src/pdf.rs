//! Strony PDF. Każda jest osobnym zdjęciem, rysowanym od razu w potrzebnej wielkości.

use crate::{Blad, NAJWIECEJ_PAMIECI, Obraz, wada};
use hayro::{
    PixmapSettings, RenderCache, RenderSettings, hayro_interpret::InterpreterSettings, hayro_syntax::Pdf, render,
    vello_cpu::color::palette::css::WHITE,
};
use std::sync::Arc;

/// Nagłówek bywa poprzedzony śmieciami, ale musi być w pierwszym kilobajcie.
pub fn rozpoznaj(poczatek: &[u8]) -> bool {
    memchr::memmem::find(&poczatek[..poczatek.len().min(1024)], b"%PDF-").is_some()
}

fn otworz(dane: Arc<Vec<u8>>) -> Result<Pdf, Blad> {
    Pdf::new(dane).map_err(|e| wada(format!("pdf: {e}")))
}

/// Proporcje kolejnych stron, najwyżej `ile`, i liczba wszystkich.
pub fn strony(dane: Arc<Vec<u8>>, ile: usize) -> Result<(Vec<f32>, usize), Blad> {
    let pdf = otworz(dane)?;
    let strony = pdf.pages();
    let proporcje = strony.iter().take(ile).map(|s| s.render_dimensions()).map(|(szer, wys)| szer / wys).collect();
    Ok((proporcje, strony.len()))
}

/// Strona numer `nr`, licząc od zera, na białym tle. `skala` dostaje jej wymiary i mówi, ile
/// razy ją powiększyć.
pub fn strona(dane: Arc<Vec<u8>>, nr: usize, skala: impl FnOnce(f32, f32) -> f32) -> Result<Obraz, Blad> {
    let pdf = otworz(dane)?;
    let strona = pdf.pages().get(nr).ok_or_else(|| wada("pdf: nie ma takiej strony"))?;
    let (szer, wys) = strona.render_dimensions();
    let skala = skala(szer, wys);
    // Biblioteka ucina ułamki piksela, a bardzo wąska strona nie może zniknąć.
    let piksele = [szer, wys].map(|b| (b * skala).round().clamp(1.0, 65_535.0));
    if f64::from(piksele[0]) * f64::from(piksele[1]) * 4.0 > NAJWIECEJ_PAMIECI as f64 {
        return Err(wada("strona jest za duża"));
    }
    let (x_scale, y_scale) = ((piksele[0] + 0.01) / szer, (piksele[1] + 0.01) / wys);
    let ustawienia = PixmapSettings { x_scale, y_scale, bg_color: WHITE };
    let gotowa = render(strona, &RenderCache::new(), &InterpreterSettings::default(), &RenderSettings::default(), &ustawienia);
    let (szer, wys) = (gotowa.width().into(), gotowa.height().into());
    Ok(Obraz { szer, wys, piksele: gotowa.data_as_u8_slice().to_vec() })
}
