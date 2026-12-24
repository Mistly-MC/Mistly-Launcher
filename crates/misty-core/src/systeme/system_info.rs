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
//! Informations système : RAM, taille de dossier, ouverture de dossiers et de liens.

use std::path::Path;

/// RAM physique totale, en Mo.
#[cfg(windows)]
pub fn ram_totale_mo() -> u32 {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    // SAFETY : structure initialisée à zéro avec sa taille, comme l'exige l'API Windows.
    unsafe {
        let mut status: MEMORYSTATUSEX = std::mem::zeroed();
        status.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        if GlobalMemoryStatusEx(&mut status) == 0 {
            return 8192;
        }
        (status.ullTotalPhys / 1024 / 1024) as u32
    }
}

/// Ce que répond un petit programme du système (sans espaces autour) ; None s'il échoue.
#[cfg(target_os = "macos")]
fn reponse(programme: &str, args: &[&str]) -> Option<String> {
    let sortie = std::process::Command::new(programme)
        .args(args)
        .output()
        .ok()
        .filter(|s| s.status.success())?;
    Some(String::from_utf8_lossy(&sortie.stdout).trim().to_string())
}

/// macOS : `sysctl hw.memsize` (en octets), lu une fois ; 8 Go si illisible.
#[cfg(target_os = "macos")]
pub fn ram_totale_mo() -> u32 {
    static RAM: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *RAM.get_or_init(|| {
        reponse("/usr/sbin/sysctl", &["-n", "hw.memsize"])
            .and_then(|v| v.parse::<u64>().ok())
            .map(|octets| (octets / 1024 / 1024) as u32)
            .unwrap_or(8192)
    })
}

/// Linux : ligne « MemTotal » de /proc/meminfo (en ko), 8 Go si illisible.
#[cfg(not(any(windows, target_os = "macos")))]
pub fn ram_totale_mo() -> u32 {
    std::fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|t| {
            t.lines()
                .find_map(|l| l.strip_prefix("MemTotal:"))
                .and_then(|v| v.trim().trim_end_matches("kB").trim().parse::<u64>().ok())
        })
        .map(|ko| (ko / 1024) as u32)
        .unwrap_or(8192)
}

/// RAM maximale proposée : la RAM totale arrondie au Go supérieur, moins 1 Go pour le système.
pub fn ram_max_proposee_mo() -> u32 {
    let total_go = (ram_totale_mo() as f64 / 1024.0).ceil() as u32;
    total_go.saturating_sub(1).max(1) * 1024
}

/// Le launcher est-il en mode éco ? (pour ne rien demander à Windows quand rien ne change)
static ECO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Mode éco de Windows 11 (« mode efficacité » du gestionnaire des tâches) pour le launcher
/// lui-même : Windows le fait tourner à basse fréquence, sur les cœurs économes s'il y en a.
/// Demandé pendant une partie, quand on ne regarde pas le launcher : le processeur reste au jeu.
/// Sans effet sur les versions de Windows qui ne le connaissent pas.
#[cfg_attr(not(windows), allow(clippy::needless_return))]
pub fn mode_eco(actif: bool) {
    use std::sync::atomic::Ordering;
    if ECO.swap(actif, Ordering::SeqCst) == actif {
        return;
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Threading::{
            GetCurrentProcess, ProcessPowerThrottling, SetProcessInformation,
            PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
            PROCESS_POWER_THROTTLING_STATE,
        };
        let etat = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
            StateMask: if actif {
                PROCESS_POWER_THROTTLING_EXECUTION_SPEED
            } else {
                0
            },
        };
        // SAFETY : pseudo-handle du processus courant (toujours valide) et pointeur vers une
        // structure de la taille annoncée, comme l'exige l'API ; un refus de Windows est ignoré.
        unsafe {
            SetProcessInformation(
                GetCurrentProcess(),
                ProcessPowerThrottling,
                &etat as *const _ as *const core::ffi::c_void,
                std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
            );
        }
    }
}

/// Pour le fil qui l'appelle : priorité au-dessus de la normale, et jamais ralenti par le mode
/// éco du launcher (Windows le laisse à pleine vitesse). Pour les fils qui vident la sortie du jeu :
/// le jeu attendrait s'ils tardaient. Sans effet hors Windows.
pub fn fil_prioritaire() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Threading::{
            GetCurrentThread, SetThreadInformation, SetThreadPriority, ThreadPowerThrottling,
            THREAD_POWER_THROTTLING_CURRENT_VERSION, THREAD_POWER_THROTTLING_EXECUTION_SPEED,
            THREAD_POWER_THROTTLING_STATE, THREAD_PRIORITY_ABOVE_NORMAL,
        };
        let etat = THREAD_POWER_THROTTLING_STATE {
            Version: THREAD_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: THREAD_POWER_THROTTLING_EXECUTION_SPEED,
            StateMask: 0,
        };
        // SAFETY : pseudo-handle du fil courant (toujours valide) et pointeur vers une structure
        // de la taille annoncée ; un refus de Windows est ignoré.
        unsafe {
            SetThreadInformation(
                GetCurrentThread(),
                ThreadPowerThrottling,
                &etat as *const _ as *const core::ffi::c_void,
                std::mem::size_of::<THREAD_POWER_THROTTLING_STATE>() as u32,
            );
            SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
        }
    }
}

/// À appeler juste avant de lancer un autre programme (le jeu, un éditeur…) : le launcher quitte
/// le mode éco, pour que le nouveau processus ne risque pas d'en hériter.
pub fn avant_processus() {
    mode_eco(false);
}

/// Rend au système la mémoire que le launcher n'utilise pas en ce moment. Appelé quand une partie
/// démarre (la mémoire va au jeu) et quand le launcher reste en arrière-plan.
///
/// Sous Windows, on ne vide plus la mémoire de travail (`SetProcessWorkingSetSize(-1, -1)`) : tout
/// le launcher (code, polices, images) partait alors de la mémoire vive, souvent jusque sur le disque
/// pendant qu'un jeu la remplissait, et il fallait tout relire au retour sur la fenêtre ou pendant
/// le chargement du jeu (fenêtre figée, « Mistly Launcher ne répond pas »). On baisse plutôt la
/// priorité de ses pages : Windows les reprend en premier s'il manque de mémoire, et seulement dans
/// ce cas. `memoire_normale` la remet quand on revient sur le launcher.
pub fn liberer_memoire() {
    // Linux (glibc) : les blocs libérés restent au processus tant qu'on ne les rend pas
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        extern "C" {
            fn malloc_trim(garde: usize) -> i32;
        }
        // SAFETY : fonction de la glibc sans prérequis, sûre à appeler à tout moment
        unsafe {
            malloc_trim(0);
        }
    }
    #[cfg(windows)]
    priorite_memoire(false);
}

/// Le launcher est de nouveau regardé : ses pages reprennent la priorité normale.
pub fn memoire_normale() {
    #[cfg(windows)]
    priorite_memoire(true);
}

/// Priorité des pages mémoire du launcher : normale, ou basse (reprises en premier par Windows).
#[cfg(windows)]
fn priorite_memoire(normale: bool) {
    use std::sync::atomic::{AtomicBool, Ordering};
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, ProcessMemoryPriority, SetProcessInformation,
        MEMORY_PRIORITY_INFORMATION, MEMORY_PRIORITY_LOW, MEMORY_PRIORITY_NORMAL,
    };
    static BASSE: AtomicBool = AtomicBool::new(false);
    if BASSE.swap(!normale, Ordering::SeqCst) == !normale {
        return;
    }
    let info = MEMORY_PRIORITY_INFORMATION {
        MemoryPriority: if normale {
            MEMORY_PRIORITY_NORMAL
        } else {
            MEMORY_PRIORITY_LOW
        },
    };
    // SAFETY : pseudo-handle du processus courant (toujours valide) et pointeur vers une structure
    // de la taille annoncée, comme l'exige l'API ; un refus de Windows est ignoré.
    unsafe {
        SetProcessInformation(
            GetCurrentProcess(),
            ProcessMemoryPriority,
            &info as *const _ as *const core::ffi::c_void,
            std::mem::size_of::<MEMORY_PRIORITY_INFORMATION>() as u32,
        );
    }
}

/// Taille totale d'un dossier en octets (0 s'il n'existe pas).
pub fn taille_dossier(dossier: &Path) -> u64 {
    let Ok(entrees) = std::fs::read_dir(dossier) else {
        return 0;
    };
    let mut total = 0;
    for entree in entrees.flatten() {
        let Ok(meta) = entree.metadata() else {
            continue;
        };
        if meta.is_dir() {
            total += taille_dossier(&entree.path());
        } else {
            total += meta.len();
        }
    }
    total
}

/// Copie un texte dans le presse-papiers, en arrière-plan. Windows : clip.exe (lit l'UTF-16 avec
/// BOM sans abîmer les accents) ; macOS : pbcopy ; Linux : wl-copy (Wayland), sinon xclip ou xsel (X11).
pub fn copier_texte(texte: &str) {
    let texte = texte.to_string();
    std::thread::spawn(move || {
        use std::io::Write;
        #[cfg(windows)]
        let essais: Vec<(&str, Vec<&str>)> = vec![("clip", vec![])];
        #[cfg(target_os = "macos")]
        let essais: Vec<(&str, Vec<&str>)> = vec![("/usr/bin/pbcopy", vec![])];
        #[cfg(not(any(windows, target_os = "macos")))]
        let essais: Vec<(&str, Vec<&str>)> = vec![
            ("wl-copy", vec![]),
            ("xclip", vec!["-selection", "clipboard"]),
            ("xsel", vec!["--clipboard", "--input"]),
        ];
        #[cfg(windows)]
        let octets = {
            let mut o = vec![0xFF, 0xFE];
            for u in texte.encode_utf16() {
                o.extend_from_slice(&u.to_le_bytes());
            }
            o
        };
        #[cfg(not(windows))]
        let octets = texte.into_bytes();
        for (programme, args) in essais {
            let mut cmd = std::process::Command::new(programme);
            cmd.args(args).stdin(std::process::Stdio::piped());
            // une app macOS n'a pas de langue dans son environnement : pbcopy lirait mal les accents
            #[cfg(target_os = "macos")]
            cmd.env("LC_CTYPE", "UTF-8");
            crate::minecraft::sans_console(&mut cmd);
            let Ok(mut enfant) = cmd.spawn() else {
                continue;
            };
            if let Some(mut entree) = enfant.stdin.take() {
                let _ = entree.write_all(&octets);
            }
            let _ = enfant.wait();
            return;
        }
    });
}

/// Ouvre un dossier dans l'explorateur (le crée s'il n'existe pas).
pub fn ouvrir_dossier(dossier: &Path) {
    let _ = std::fs::create_dir_all(dossier);
    #[cfg(windows)]
    let _ = std::process::Command::new("explorer.exe")
        .arg(dossier)
        .spawn();
    // gestionnaire de fichiers par défaut (xdg-open)
    #[cfg(not(windows))]
    let _ = open::that_detached(dossier);
}

/// Ouvre l'explorateur (ou le Finder) avec un fichier sélectionné ; Linux : son dossier.
pub fn montrer_fichier(fichier: &Path) {
    #[cfg(windows)]
    let _ = std::process::Command::new("explorer.exe")
        .arg(format!("/select,{}", fichier.display()))
        .spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("/usr/bin/open")
        .arg("-R")
        .arg(fichier)
        .spawn();
    #[cfg(not(any(windows, target_os = "macos")))]
    if let Some(dossier) = fichier.parent() {
        let _ = open::that_detached(dossier);
    }
}

/// Ouvre une URL (ou un fichier) avec l'application par défaut.
pub fn ouvrir(cible: &str) {
    avant_processus();
    let _ = open::that_detached(cible);
}

/// Ouvre une adresse venue d'Internet (news, liste des serveurs, pages CurseForge…) dans le
/// navigateur, seulement si c'est un lien http(s) : un « lien » `file:`, un chemin ou un
/// programme ne sont jamais ouverts (ils pourraient lancer un fichier de l'ordinateur).
pub fn ouvrir_lien(url: &str) {
    if lien_web(url) {
        ouvrir(url);
    } else {
        crate::systeme::journal::info(&format!("Link not opened (not http/https): {url}"));
    }
}

pub fn lien_web(url: &str) -> bool {
    reqwest::Url::parse(url.trim())
        .is_ok_and(|u| matches!(u.scheme(), "http" | "https") && u.host_str().is_some())
}

/// Windows est en mode sombre pour les applications (Paramètres → Personnalisation → Couleurs).
#[cfg(windows)]
pub fn windows_sombre() -> bool {
    use winreg::enums::HKEY_CURRENT_USER;
    winreg::RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .and_then(|c| c.get_value::<u32, _>("AppsUseLightTheme"))
        .is_ok_and(|clair| clair == 0)
}

/// macOS : la clé n'existe qu'en mode sombre (Réglages Système → Apparence).
#[cfg(target_os = "macos")]
pub fn windows_sombre() -> bool {
    reponse("/usr/bin/defaults", &["read", "-g", "AppleInterfaceStyle"])
        .is_some_and(|s| s == "Dark")
}

/// Linux : le thème sombre de GNOME (et des bureaux qui suivent ce réglage).
#[cfg(not(any(windows, target_os = "macos")))]
pub fn windows_sombre() -> bool {
    std::process::Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "color-scheme"])
        .output()
        .is_ok_and(|s| String::from_utf8_lossy(&s.stdout).contains("dark"))
}

/// Version de Windows, comme « Windows 10.0.19045 » (lue dans le registre).
#[cfg(windows)]
pub fn version_windows() -> String {
    use winreg::enums::HKEY_LOCAL_MACHINE;
    let Ok(cle) = winreg::RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")
    else {
        return "Windows".into();
    };
    let majeure: u32 = cle.get_value("CurrentMajorVersionNumber").unwrap_or(10);
    let mineure: u32 = cle.get_value("CurrentMinorVersionNumber").unwrap_or(0);
    let build: String = cle.get_value("CurrentBuild").unwrap_or_default();
    if build.is_empty() {
        format!("Windows {majeure}.{mineure}")
    } else {
        format!("Windows {majeure}.{mineure}.{build}")
    }
}

/// macOS : comme « macOS 15.2 ».
#[cfg(target_os = "macos")]
pub fn version_windows() -> String {
    match reponse("/usr/bin/sw_vers", &["-productVersion"]) {
        Some(v) => format!("macOS {v}"),
        None => "macOS".into(),
    }
}

/// Linux : le nom de la distribution (PRETTY_NAME de /etc/os-release), comme « Ubuntu 24.04 LTS ».
#[cfg(not(any(windows, target_os = "macos")))]
pub fn version_windows() -> String {
    std::fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|t| {
            t.lines()
                .find_map(|l| l.strip_prefix("PRETTY_NAME="))
                .map(|v| v.trim_matches('"').to_string())
        })
        .unwrap_or_else(|| std::env::consts::OS.to_string())
}

#[cfg(test)]
mod tests_liens {
    #[test]
    fn seulement_le_web() {
        assert!(super::lien_web(
            "https://www.curseforge.com/minecraft/mc-mods/x/download/1"
        ));
        assert!(super::lien_web("http://example.com"));
        assert!(!super::lien_web("file:///C:/Windows/System32/calc.exe"));
        assert!(!super::lien_web("C:\\Windows\\System32\\calc.exe"));
        assert!(!super::lien_web("ms-settings:"));
        assert!(!super::lien_web("javascript:alert(1)"));
    }
}
