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

//! Taille de l'interface (Paramètres → Apparence) : une fenêtre plus petite pour les petits
//! écrans. Slint lit `SLINT_SCALE_FACTOR` une seule fois, à la création de la fenêtre : le
//! réglage s'applique donc au démarrage (le joueur relance le launcher après l'avoir changé).

/// À appeler dans `main`, avant la création de la fenêtre.
pub fn preparer() {
    // Édition 2021 : appelé avant tout autre fil qui lirait l'environnement.
    // Une valeur héritée d'un Mistly précédent (relance, mise à jour) est recalculée : le
    // réglage a pu changer. Une valeur donnée à la main (développement, captures) est gardée.
    if std::env::var_os(MARQUE).is_some() {
        std::env::remove_var("SLINT_SCALE_FACTOR");
        std::env::remove_var(MARQUE);
    } else if std::env::var_os("SLINT_SCALE_FACTOR").is_some() {
        return;
    }
    let taille = misty_core::systeme::reglages::lire().taille_interface;
    if taille >= 100 {
        return;
    }
    let facteur = echelle_systeme() * taille as f32 / 100.0;
    std::env::set_var("SLINT_SCALE_FACTOR", format!("{facteur:.3}"));
    std::env::set_var(MARQUE, "1");
}

/// SLINT_SCALE_FACTOR vient de ce réglage (et pas du joueur ou d'un développeur).
const MARQUE: &str = "MISTY_ECHELLE_AUTO";

/// L'échelle de Windows (125 %, 150 %…) : SLINT_SCALE_FACTOR la remplace, il faut donc la
/// multiplier par la taille choisie.
#[cfg(windows)]
fn echelle_systeme() -> f32 {
    use windows_sys::Win32::UI::HiDpi::{
        GetDpiForSystem, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    };
    // SAFETY : appels sans pointeur ; winit refait le même réglage ensuite (sans effet)
    let dpi = unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        GetDpiForSystem()
    };
    if dpi == 0 {
        1.0
    } else {
        dpi as f32 / 96.0
    }
}

#[cfg(not(windows))]
fn echelle_systeme() -> f32 {
    ["WINIT_X11_SCALE_FACTOR", "GDK_SCALE"]
        .iter()
        .filter_map(|v| std::env::var(v).ok()?.trim().parse::<f32>().ok())
        .find(|f| f.is_finite() && *f > 0.0)
        .unwrap_or(1.0)
}

/// Relance le launcher (pour appliquer la nouvelle taille) : la nouvelle instance attend la
/// fermeture de celle-ci, comme après une mise à jour.
pub fn relancer() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let mut commande = std::process::Command::new(&exe);
    commande.arg(misty_core::systeme::instance::ARG_APRES_MAJ);
    if let Some(dossier) = exe.parent() {
        commande.current_dir(dossier);
    }
    match commande.spawn() {
        Ok(_) => {
            let _ = slint::quit_event_loop();
        }
        Err(e) => misty_core::systeme::journal::erreur(&format!("Relance impossible : {e}")),
    }
}
