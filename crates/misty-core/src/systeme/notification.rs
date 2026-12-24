//  ███╗   ███╗██╗███████╗████████╗██╗     ██╗   ██╗
//  ████╗ ████║██║██╔════╝╚══██╔══╝██║     ╚██╗ ██╔╝
//  ██╔████╔██║██║███████╗   ██║   ██║      ╚████╔╝
//  ██║╚██╔╝██║██║╚════██║   ██║   ██║       ╚██╔╝
//  ██║ ╚═╝ ██║██║███████║   ██║   ███████╗   ██║
//  ╚═╝     ╚═╝╚═╝╚══════╝   ╚═╝   ╚══════╝   ╚═╝
//
//  Mistly Launcher · https://mistly.cc
//  Code : https://github.com/Mistly-MC/Mistly-Launcher
//  Discord : https://discord.mistly.cc
//  Contact : hi@mistly.cc
//  Misty License 1.0 : free to use, modify and share, not to sell (LICENSE.txt)
//
//! Notification Windows (toast) : un titre et un texte, au nom de l'application (son AUMID, celui
//! des raccourcis). macOS : une notification de `osascript`. Linux : rien.
//!
//! Windows n'affiche la notification d'une application de bureau que s'il connaît son AUMID : par
//! un raccourci du menu Démarrer qui le porte, ou par sa clé dans
//! `HKCU\Software\Classes\AppUserModelId`. Sans raccourci (exe lancé à la main, raccourci
//! supprimé), la notification se perdait sans erreur : la clé est donc écrite avant chaque envoi.
//! Un clic sur la notification lance le raccourci, qui montre le Mistly déjà ouvert (instance
//! unique).

/// Affiche une notification ; une erreur (notifications coupées, Windows trop ancien) est ignorée.
pub fn afficher(titre: &str, texte: &str) {
    #[cfg(windows)]
    {
        if let Err(e) = toast(titre, texte) {
            crate::systeme::journal::info(&format!("Notification impossible : {e}"));
        }
    }
    #[cfg(target_os = "macos")]
    {
        // titre et texte passés en arguments : jamais lus comme du code AppleScript
        let _ = std::process::Command::new("/usr/bin/osascript")
            .args(["-e", "on run argv"])
            .args([
                "-e",
                "display notification (item 2 of argv) with title (item 1 of argv)",
            ])
            .args(["-e", "end run", "--", titre, texte])
            .spawn();
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    let _ = (titre, texte);
}

#[cfg(windows)]
fn toast(titre: &str, texte: &str) -> windows::core::Result<()> {
    use windows::core::HSTRING;
    use windows::Data::Xml::Dom::XmlDocument;
    use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
    let echapper = |t: &str| {
        t.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    };
    let xml = format!(
        "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual></toast>",
        echapper(titre),
        echapper(texte)
    );
    enregistrer();
    let doc = XmlDocument::new()?;
    doc.LoadXml(&HSTRING::from(xml))?;
    let notification = ToastNotification::CreateToastNotification(&doc)?;
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(super::lanceur::AUMID))?
        .Show(&notification)
}

/// Nom affiché par Windows au-dessus des notifications de Mistly.
#[cfg(windows)]
fn enregistrer() {
    use winreg::enums::HKEY_CURRENT_USER;
    let chemin = format!(r"Software\Classes\AppUserModelId\{}", super::lanceur::AUMID);
    if let Ok((cle, _)) = winreg::RegKey::predef(HKEY_CURRENT_USER).create_subkey(chemin) {
        let _ = cle.set_value("DisplayName", &"Mistly Launcher");
    }
}
