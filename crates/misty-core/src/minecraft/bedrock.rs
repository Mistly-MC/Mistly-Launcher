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
//! Minecraft Bedrock Edition (la version du Microsoft Store ou de l'application Xbox, Windows
//! seulement).
//!
//! Mistly ne l'installe pas et ne la modifie pas. Le jeu est une application empaquetée (AppX ou,
//! depuis 2023, GDK), installée sur n'importe quel disque (`D:\XboxGames`…) : on la reconnaît à
//! son paquet enregistré pour l'utilisateur, ou au protocole `minecraft:`, et on la lance par son
//! identifiant d'application (`shell:AppsFolder\…!App`, ou `!Game` pour la version GDK), comme le menu Démarrer, quel que soit le
//! disque.

/// Bedrock peut exister sur ce système (Windows).
pub const PRISE_EN_CHARGE: bool = cfg!(windows);

/// Familles de paquets de Bedrock : la version normale, puis la preview.
#[cfg_attr(not(windows), allow(dead_code))]
const FAMILLES: [&str; 2] = [
    "Microsoft.MinecraftUWP_8wekyb3d8bbwe",
    "Microsoft.MinecraftWindowsBeta_8wekyb3d8bbwe",
];

/// Bedrock trouvé sur ce PC : comment le lancer.
#[cfg(windows)]
enum Installation {
    /// Identifiant d'application (AUMID), « famille!App » (AppX) ou « famille!Game » (GDK)
    Application(String),
    /// Seulement le protocole `minecraft:` (paquet introuvable dans le registre)
    Protocole,
}

#[cfg(windows)]
const DEPOT_PAQUETS: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages";

/// Bedrock installé pour cet utilisateur, s'il l'est. Sans `avec_application`, seulement la
/// détection (rapide) ; avec, l'identifiant d'application aussi (peut lancer PowerShell : jamais
/// sur le thread de l'interface).
#[cfg(windows)]
fn installation(avec_application: bool) -> Option<Installation> {
    use winreg::enums::{HKEY_CLASSES_ROOT, HKEY_CURRENT_USER};
    // paquets de l'utilisateur (« Microsoft.MinecraftUWP_1.21.x_x64__8wekyb3d8bbwe »)
    let depot = winreg::RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(DEPOT_PAQUETS)
        .ok();
    let paquets: Vec<String> = depot
        .as_ref()
        .map(|d| d.enum_keys().filter_map(Result::ok).collect())
        .unwrap_or_default();
    for famille in FAMILLES {
        let (nom, editeur) = famille.split_once('_').unwrap_or((famille, ""));
        let Some(paquet) = paquets
            .iter()
            .find(|p| p.starts_with(&format!("{nom}_")) && p.ends_with(editeur))
        else {
            continue;
        };
        // les sous-clés du paquet sont ses applications : « App » pour l'ancienne version (AppX),
        // « Game » pour la version GDK (Xbox app). Un mauvais identifiant ouvrirait l'explorateur
        // sur Documents.
        if !avec_application {
            return Some(Installation::Protocole);
        }
        let applications: Vec<String> = depot
            .as_ref()
            .and_then(|d| d.open_subkey(paquet).ok())
            .map(|k| k.enum_keys().filter_map(Result::ok).collect())
            .unwrap_or_default();
        let app = choisir_application(&applications)
            .map(str::to_string)
            .or_else(|| application_du_menu_demarrer(famille));
        return Some(match app {
            Some(app) => Installation::Application(format!("{famille}!{app}")),
            None => Installation::Protocole,
        });
    }
    // sinon, le protocole `minecraft:` (enregistré par le jeu, quelle que soit sa forme)
    winreg::RegKey::predef(HKEY_CLASSES_ROOT)
        .open_subkey("minecraft")
        .is_ok()
        .then_some(Installation::Protocole)
}

/// L'identifiant d'application du jeu parmi les sous-clés de son paquet.
#[cfg_attr(not(windows), allow(dead_code))]
fn choisir_application(applications: &[String]) -> Option<&str> {
    ["Game", "App"]
        .into_iter()
        .find(|a| applications.iter().any(|x| x == a))
        .or_else(|| {
            applications
                .iter()
                .map(String::as_str)
                .find(|a| a.chars().all(|c| c.is_ascii_alphanumeric() || c == '.'))
        })
}

/// En secours : l'identifiant donné par le menu Démarrer (`Get-StartApps`), « famille!Xxx ».
#[cfg(windows)]
fn application_du_menu_demarrer(famille: &str) -> Option<String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let sortie = std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Get-StartApps | ForEach-Object { $_.AppID }",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    String::from_utf8_lossy(&sortie.stdout)
        .lines()
        .map(str::trim)
        .find_map(|l| l.strip_prefix(&format!("{famille}!")).map(str::to_string))
}

/// Bedrock est installé (pour cet utilisateur). Lit le registre : à appeler hors du thread de
/// l'interface.
#[cfg(windows)]
pub fn installe() -> bool {
    installation(false).is_some()
}

/// Hors Windows, Bedrock n'existe pas en version PC.
#[cfg(not(windows))]
pub fn installe() -> bool {
    false
}

/// Lance Bedrock (s'il est installé). Renvoie false s'il ne l'est pas. Bloquant (registre,
/// PowerShell la première fois) : à appeler hors du thread de l'interface.
#[cfg(windows)]
pub fn lancer() -> bool {
    // l'identifiant ne change pas pendant que le launcher tourne : cherché une seule fois
    static AUMID: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    if !installe() {
        return false;
    }
    let installation = match AUMID.get_or_init(|| match installation(true) {
        Some(Installation::Application(a)) => Some(a),
        _ => None,
    }) {
        Some(a) => Installation::Application(a.clone()),
        None => Installation::Protocole,
    };
    crate::systeme::system_info::avant_processus();
    match installation {
        // l'identifiant d'application marche quel que soit le disque d'installation
        Installation::Application(aumid) => {
            crate::systeme::journal::info(&format!("Bedrock : lancement de {aumid}"));
            let lance = std::process::Command::new("explorer.exe")
                .arg(format!("shell:AppsFolder\\{aumid}"))
                .spawn()
                .is_ok();
            if !lance {
                crate::systeme::system_info::ouvrir("minecraft:");
            }
        }
        Installation::Protocole => {
            crate::systeme::journal::info("Bedrock : lancement par le protocole minecraft:");
            crate::systeme::system_info::ouvrir("minecraft:");
        }
    }
    true
}

/// Hors Windows, rien à lancer.
#[cfg(not(windows))]
pub fn lancer() -> bool {
    false
}

#[cfg(test)]
mod tests {
    #[test]
    fn identifiant_de_l_application() {
        let v = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(super::choisir_application(&v(&["Game"])), Some("Game"));
        assert_eq!(super::choisir_application(&v(&["App"])), Some("App"));
        assert_eq!(
            super::choisir_application(&v(&["Minecraft"])),
            Some("Minecraft")
        );
        assert_eq!(super::choisir_application(&[]), None);
    }

    #[test]
    fn hors_windows_rien() {
        if !super::PRISE_EN_CHARGE {
            assert!(!super::installe());
            assert!(!super::lancer());
        }
    }
}
