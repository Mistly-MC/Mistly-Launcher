//  ███╗   ███╗██╗███████╗████████╗██╗     ██╗   ██╗
//  ████╗ ████║██║██╔════╝╚══██╔══╝██║     ╚██╗ ██╔╝
//  ██╔████╔██║██║███████╗   ██║   ██║      ╚████╔╝
//  ██║╚██╔╝██║██║╚════██║   ██║   ██║       ╚██╔╝
//  ██║ ╚═╝ ██║██║███████║   ██║   ███████╗   ██║
//  ╚═╝     ╚═╝╚═╝╚══════╝   ╚═╝   ╚══════╝   ╚═╝
//
//  Mistly Launcher · https://mistly.cc
//  Code : https://github.com/Mistly-MC/Mistly-Launcher
//  Discord : https://discord.gg/rdQJUgvUh3
//  Misty License 1.0 : free to use, modify and share, not to sell (LICENSE.txt)
//
//! Minecraft Bedrock Edition (la version du Microsoft Store ou de l'application Xbox, Windows
//! seulement).
//!
//! Mistly ne l'installe pas et ne la modifie pas. Le jeu est une application empaquetée (AppX ou,
//! depuis 2023, GDK), installée sur n'importe quel disque (`D:\XboxGames`…) : on la reconnaît à
//! son paquet enregistré pour l'utilisateur, ou au protocole `minecraft:`, et on la lance par son
//! identifiant d'application (`shell:AppsFolder\…!App`), comme le menu Démarrer, quel que soit le
//! disque.

/// Bedrock peut exister sur ce système (Windows).
pub const PRISE_EN_CHARGE: bool = cfg!(windows);

/// Familles de paquets de Bedrock : la version normale, puis la preview.
#[cfg_attr(not(windows), allow(dead_code))]
const FAMILLES: [&str; 2] = [
    "Microsoft.MinecraftUWP_8wekyb3d8bbwe",
    "Microsoft.MinecraftWindowsBeta_8wekyb3d8bbwe",
];

/// La famille de paquet de Bedrock installée pour cet utilisateur, s'il y en a une.
#[cfg(windows)]
fn famille_installee() -> Option<&'static str> {
    use winreg::enums::{HKEY_CLASSES_ROOT, HKEY_CURRENT_USER};
    // paquets de l'utilisateur (« Microsoft.MinecraftUWP_1.21.x_x64__8wekyb3d8bbwe »)
    let depot = winreg::RegKey::predef(HKEY_CURRENT_USER).open_subkey(
        r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages",
    );
    let paquets: Vec<String> = depot
        .map(|d| d.enum_keys().filter_map(Result::ok).collect())
        .unwrap_or_default();
    for famille in FAMILLES {
        let (nom, editeur) = famille.split_once('_').unwrap_or((famille, ""));
        if paquets
            .iter()
            .any(|p| p.starts_with(&format!("{nom}_")) && p.ends_with(editeur))
        {
            return Some(famille);
        }
    }
    // sinon, le protocole `minecraft:` (enregistré par le jeu, quelle que soit sa forme)
    winreg::RegKey::predef(HKEY_CLASSES_ROOT)
        .open_subkey("minecraft")
        .is_ok()
        .then_some(FAMILLES[0])
}

/// Bedrock est installé (pour cet utilisateur).
#[cfg(windows)]
pub fn installe() -> bool {
    famille_installee().is_some()
}

/// Hors Windows, Bedrock n'existe pas en version PC.
#[cfg(not(windows))]
pub fn installe() -> bool {
    false
}

/// Lance Bedrock (s'il est installé). Renvoie false s'il ne l'est pas.
#[cfg(windows)]
pub fn lancer() -> bool {
    let Some(famille) = famille_installee() else {
        return false;
    };
    crate::systeme::system_info::avant_processus();
    // l'identifiant d'application marche quel que soit le disque d'installation ; le protocole
    // `minecraft:` en secours
    let lance = std::process::Command::new("explorer.exe")
        .arg(format!("shell:AppsFolder\\{famille}!App"))
        .spawn()
        .is_ok();
    if !lance {
        crate::systeme::system_info::ouvrir("minecraft:");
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
    fn hors_windows_rien() {
        if !super::PRISE_EN_CHARGE {
            assert!(!super::installe());
            assert!(!super::lancer());
        }
    }
}
