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
//! Un seul Mistly à la fois : lancé une deuxième fois (raccourci, menu Démarrer) alors qu'il tourne
//! déjà, même caché dans la zone de notification, le nouveau demande au premier de montrer sa
//! fenêtre, puis se ferme.
//!
//! - Windows : un événement nommé de la session (`Local\…`). Il existe déjà : un autre Mistly
//!   tourne, on le réveille (`SetEvent`) ; le premier attend l'événement sur un fil à lui.
//! - Linux : une socket Unix dans le dossier de données ; s'y connecter réveille le premier.
//!
//! Après une mise à jour, la nouvelle version démarre alors que l'ancienne se ferme : elle reçoit
//! [`ARG_APRES_MAJ`] et attend que l'ancienne soit partie au lieu de la réveiller.

use std::sync::Arc;
use std::time::{Duration, Instant};

/// Ce qu'il faut faire quand un autre lancement demande la fenêtre.
type Montrer = Arc<dyn Fn() + Send + Sync>;

/// Argument de la nouvelle version lancée par la mise à jour.
pub const ARG_APRES_MAJ: &str = "--apres-maj";

/// Attente maximale de la fermeture de l'ancienne version, après une mise à jour.
const ATTENTE_MAJ: Duration = Duration::from_secs(20);

/// Prend la place de l'instance unique. `montrer` est appelé (sur un autre fil) chaque fois qu'un
/// autre lancement le demande. false : un autre Mistly tourne déjà et vient d'être réveillé ; il
/// faut quitter.
pub fn premiere(montrer: impl Fn() + Send + Sync + 'static) -> bool {
    // réveillé par `mistly://sync` (id.mistly.cc) : la synchronisation part aussitôt
    let montrer: Montrer = Arc::new(move || {
        if std::fs::remove_file(marque_synchro()).is_ok() {
            crate::auth::synchro::reveiller();
        }
        montrer();
    });
    if demande_synchro() {
        crate::auth::synchro::reveiller();
    }
    let apres_maj = std::env::args().any(|a| a == ARG_APRES_MAJ);
    let debut = Instant::now();
    loop {
        match prendre(&montrer) {
            Prise::Libre | Prise::Impossible => return true,
            Prise::Occupee if apres_maj && debut.elapsed() < ATTENTE_MAJ => {
                std::thread::sleep(Duration::from_millis(250));
            }
            Prise::Occupee => {
                if demande_synchro() {
                    let _ = std::fs::write(marque_synchro(), b"");
                }
                reveiller();
                return false;
            }
        }
    }
}

/// Lancé par le lien `mistly://sync` (bouton « Synchroniser » d'id.mistly.cc). Le reste du lien
/// n'est jamais lu.
fn demande_synchro() -> bool {
    std::env::args()
        .skip(1)
        .any(|a| a.to_ascii_lowercase().starts_with("mistly://sync"))
}

/// Laissée par un second lancement `mistly://sync` pour le Mistly qui tourne déjà.
fn marque_synchro() -> std::path::PathBuf {
    super::paths::data_dir().join("mistid-sync-now")
}

enum Prise {
    /// cette instance est la seule
    Libre,
    /// un autre Mistly tourne
    Occupee,
    /// le système refuse (on démarre quand même : mieux vaut deux fenêtres qu'aucune)
    Impossible,
}

#[cfg(windows)]
const NOM: &str = "Local\\MistlyLauncher.Instance";

#[cfg(windows)]
fn nom_large() -> Vec<u16> {
    NOM.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
fn prendre(montrer: &Montrer) -> Prise {
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject, INFINITE};
    let nom = nom_large();
    // SAFETY : nom terminé par un zéro, valable le temps de l'appel
    let evenement = unsafe { CreateEventW(std::ptr::null(), 0, 0, nom.as_ptr()) };
    if evenement.is_null() {
        return Prise::Impossible;
    }
    // SAFETY : lit l'erreur du dernier appel, sur ce fil
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        // SAFETY : poignée valide, rendue tout de suite (sinon l'événement survit à l'autre Mistly)
        unsafe { CloseHandle(evenement) };
        return Prise::Occupee;
    }
    // la poignée reste ouverte tant que Mistly tourne : c'est elle qui fait l'instance unique
    let poignee = evenement as usize;
    let montrer = montrer.clone();
    let _ = std::thread::Builder::new()
        .name("instance".into())
        .spawn(move || loop {
            // SAFETY : la poignée n'est jamais fermée (elle vit jusqu'à la fin du processus)
            if unsafe { WaitForSingleObject(poignee as _, INFINITE) } != 0 {
                return;
            }
            montrer();
        });
    Prise::Libre
}

#[cfg(windows)]
fn reveiller() {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenEventW, SetEvent, EVENT_MODIFY_STATE};
    use windows_sys::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY};
    let nom = nom_large();
    // SAFETY : appels Win32 simples ; la poignée ouverte est refermée
    unsafe {
        // ce lancement vient d'un clic : il peut laisser l'autre Mistly passer au premier plan
        AllowSetForegroundWindow(ASFW_ANY);
        let evenement = OpenEventW(EVENT_MODIFY_STATE, 0, nom.as_ptr());
        if !evenement.is_null() {
            SetEvent(evenement);
            CloseHandle(evenement);
        }
    }
}

#[cfg(not(windows))]
fn socket() -> std::path::PathBuf {
    super::paths::data_dir().join("instance.sock")
}

#[cfg(not(windows))]
fn prendre(montrer: &Montrer) -> Prise {
    use std::os::unix::net::{UnixListener, UnixStream};
    let chemin = socket();
    if UnixStream::connect(&chemin).is_ok() {
        return Prise::Occupee;
    }
    // personne n'écoute : un reste d'un Mistly arrêté net
    let _ = std::fs::remove_file(&chemin);
    let Ok(ecoute) = UnixListener::bind(&chemin) else {
        return Prise::Impossible;
    };
    let montrer = montrer.clone();
    let _ = std::thread::Builder::new()
        .name("instance".into())
        .spawn(move || {
            for connexion in ecoute.incoming() {
                if connexion.is_ok() {
                    montrer();
                }
            }
        });
    Prise::Libre
}

#[cfg(not(windows))]
fn reveiller() {
    let _ = std::os::unix::net::UnixStream::connect(socket());
}
