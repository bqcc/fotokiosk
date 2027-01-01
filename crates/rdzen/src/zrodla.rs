//! Skąd jest zdjęcie w telefonie: z aparatu, z WhatsAppa, z pobranych plików. Poznajemy to po
//! nazwach folderów, które Android i aplikacje tworzą same.

use std::path::Path;

/// W takiej kolejności klient widzi je w oknie.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Zrodlo {
    Aparat,
    WhatsApp,
    Messenger,
    Pobrane,
    Zrzuty,
    Facebook,
    Instagram,
    Snapchat,
    Telegram,
    Signal,
    Viber,
    Bluetooth,
    /// Foldery, których nie znamy, np. albumy założone przez klienta.
    Inne,
}

/// Początki nazw folderów. Telegram stoi przed Messengerem, bo jego folder to
/// `org.telegram.messenger`.
const FOLDERY: [(&str, Zrodlo); 26] = [
    ("whatsapp", Zrodlo::WhatsApp),
    ("com.whatsapp", Zrodlo::WhatsApp),
    ("telegram", Zrodlo::Telegram),
    ("org.telegram", Zrodlo::Telegram),
    ("messenger", Zrodlo::Messenger),
    ("com.facebook.orca", Zrodlo::Messenger),
    ("facebook", Zrodlo::Facebook),
    ("com.facebook.katana", Zrodlo::Facebook),
    ("instagram", Zrodlo::Instagram),
    ("com.instagram", Zrodlo::Instagram),
    ("snapchat", Zrodlo::Snapchat),
    ("com.snapchat", Zrodlo::Snapchat),
    ("signal", Zrodlo::Signal),
    ("org.thoughtcrime.securesms", Zrodlo::Signal),
    ("viber", Zrodlo::Viber),
    ("com.viber", Zrodlo::Viber),
    ("screenshot", Zrodlo::Zrzuty),
    ("screen capture", Zrodlo::Zrzuty),
    ("zrzuty ekranu", Zrodlo::Zrzuty),
    ("download", Zrodlo::Pobrane),
    ("pobrane", Zrodlo::Pobrane),
    ("bluetooth", Zrodlo::Bluetooth),
    ("camera", Zrodlo::Aparat),
    ("aparat", Zrodlo::Aparat),
    ("opencamera", Zrodlo::Aparat),
    // Wszystko inne w DCIM też zrobił aparat: `100ANDRO`, `100MEDIA`, panoramy, serie.
    ("dcim", Zrodlo::Aparat),
];

impl Zrodlo {
    /// `sciezka` zdjęcia od głównego folderu telefonu. Liczy się folder najbliżej zdjęcia, więc
    /// `DCIM/Facebook` to Facebook, a nie aparat.
    pub fn ze_sciezki(sciezka: &Path) -> Self {
        let foldery = sciezka.parent().into_iter().flat_map(|f| f.iter().rev());
        foldery
            .filter_map(|folder| {
                let folder = folder.to_string_lossy().to_lowercase();
                FOLDERY.iter().find(|(poczatek, _)| folder.starts_with(poczatek)).map(|&(_, zrodlo)| zrodlo)
            })
            .next()
            .unwrap_or(Self::Inne)
    }

    pub fn nazwa(self) -> &'static str {
        match self {
            Self::Aparat => "Aparat",
            Self::WhatsApp => "WhatsApp",
            Self::Messenger => "Messenger",
            Self::Pobrane => "Pobrane",
            Self::Zrzuty => "Zrzuty ekranu",
            Self::Facebook => "Facebook",
            Self::Instagram => "Instagram",
            Self::Snapchat => "Snapchat",
            Self::Telegram => "Telegram",
            Self::Signal => "Signal",
            Self::Viber => "Viber",
            Self::Bluetooth => "Bluetooth",
            Self::Inne => "Pozostałe",
        }
    }
}

#[cfg(test)]
mod testy {
    use super::{Zrodlo::*, *};

    #[test]
    fn zrodlo_wedlug_folderu_najblizej_zdjecia() {
        for (sciezka, zrodlo) in [
            (r"Pamięć wewnętrzna\DCIM\Camera\IMG_1.jpg", Aparat),
            (r"Karta SD\DCIM\100MEDIA\IMAG0001.jpg", Aparat),
            (r"Pamięć\DCIM\a.jpg", Aparat),
            (r"Pamięć\DCIM\Screenshots\a.png", Zrzuty),
            (r"Pamięć\Pictures\Screenshots\a.png", Zrzuty),
            (r"Pamięć\DCIM\Facebook\FB_IMG_1.jpg", Facebook),
            (r"Pamięć\Android\media\com.whatsapp\WhatsApp\Media\WhatsApp Images\Sent\a.jpg", WhatsApp),
            (r"Pamięć\WhatsApp\Media\WhatsApp Images\a.jpg", WhatsApp),
            (r"Pamięć\Android\media\com.whatsapp.w4b\Media\a.jpg", WhatsApp),
            (r"Pamięć\Pictures\Messenger\received_1.jpeg", Messenger),
            (r"Pamięć\Android\media\org.telegram.messenger\a.jpg", Telegram),
            (r"Pamięć\Pictures\Telegram\a.jpg", Telegram),
            (r"Pamięć\Pictures\Instagram\a.jpg", Instagram),
            (r"Pamięć\Pictures\Viber\a.jpg", Viber),
            (r"Pamięć\Pictures\Signal\a.jpg", Signal),
            (r"Pamięć\Download\a.jpg", Pobrane),
            (r"Pamięć\Download\wakacje\a.jpg", Pobrane),
            (r"Pamięć\Pictures\Wakacje\a.jpg", Inne),
            // Liczą się foldery, a nie nazwa zdjęcia.
            (r"Pamięć\Pictures\whatsapp.jpg", Inne),
            ("a.jpg", Inne),
        ] {
            assert_eq!(Zrodlo::ze_sciezki(Path::new(sciezka)), zrodlo, "{sciezka}");
        }
    }
}
