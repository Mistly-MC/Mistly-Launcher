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
//! Tous les chemins utilisés par le launcher.

use std::path::PathBuf;

/// Nom de l'exe du launcher : Misty.exe sous Windows, Misty ailleurs. Attendu par la mise à jour
/// automatique et le lanceur fixe : ne pas le renommer.
pub const NOM_EXE: &str = if cfg!(windows) { "Misty.exe" } else { "Misty" };

/// Dossier de données : %LOCALAPPDATA%\Mistly (contient aussi le .minecraft), celui du contexte
/// (voir `systeme::contexte`, et `Contexte::dossier_par_defaut` pour MISTY_DATA_DIR).
pub fn data_dir() -> PathBuf {
    crate::systeme::contexte::actuel().dossier.clone()
}

/// Dossier du jeu rapide et de la section Mistly Client (mondes, options, mods, captures…) :
/// `game` dans le dossier de données. Les profils ont chacun le leur (`instances/<id>`).
pub fn dossier_jeu() -> PathBuf {
    data_dir().join(DOSSIER_JEU)
}

const DOSSIER_JEU: &str = "game";

/// Ce que le jeu (et ses mods) écrit dans son dossier : avant 0.5, le jeu rapide tournait à la
/// racine du dossier de données, mélangé aux fichiers du launcher. `ranger_dossier_jeu` les
/// déplace dans `game`. Seulement ces noms : un fichier du launcher déplacé serait perdu pour lui.
const DU_JEU: &[&str] = &[
    // Minecraft
    "saves",
    "screenshots",
    "resourcepacks",
    "texturepacks",
    "shaderpacks",
    "server-resource-packs",
    "crash-reports",
    "debug",
    "data",
    "packs",
    "options.txt",
    "optionsof.txt",
    "optionsshaders.txt",
    "servers.dat",
    "servers.dat_old",
    "hotbar.nbt",
    "usercache.json",
    "usernamecache.json",
    "realms_persistence.json",
    "command_history.txt",
    "debug-profile.json",
    "launcher_profiles.json",
    // loaders et mods
    "mods",
    "config",
    "defaultconfigs",
    ".fabric",
    ".mixin.out",
    "mistly-splash",
    "clips",
    "emotes",
    "schematics",
    "journeymap",
    "XaeroWorldMap",
    "XaeroWaypoints",
    "xaero",
    "replay_recordings",
    "kubejs",
    // le partage des serveurs et des options (`contenu::partage`)
    ".misty-partage",
    ".misty-officiel",
];

/// Range le dossier de données : ce que le jeu y avait écrit (voir `DU_JEU`) part dans `game`,
/// et ses journaux (`logs/latest.log`…) dans `game/logs` ; ceux du launcher (`logs/misty`)
/// restent. Un élément qui existe déjà dans `game`, ou qu'un jeu encore ouvert garde verrouillé,
/// reste où il est (essayé de nouveau au prochain démarrage). Renvoie le nombre d'éléments rangés.
pub fn ranger_dossier_jeu() -> usize {
    let racine = data_dir();
    let jeu = racine.join(DOSSIER_JEU);
    let a_ranger: Vec<&str> = DU_JEU
        .iter()
        .copied()
        .filter(|n| racine.join(n).symlink_metadata().is_ok() && !jeu.join(n).exists())
        .collect();
    let journaux: Vec<PathBuf> = std::fs::read_dir(racine.join("logs"))
        .map(|d| {
            d.flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file())
                .collect()
        })
        .unwrap_or_default();
    if a_ranger.is_empty() && journaux.is_empty() {
        return 0;
    }
    if std::fs::create_dir_all(&jeu).is_err() {
        return 0;
    }
    let mut ranges = 0;
    for nom in a_ranger {
        if std::fs::rename(racine.join(nom), jeu.join(nom)).is_ok() {
            ranges += 1;
        }
    }
    if !journaux.is_empty() && std::fs::create_dir_all(jeu.join("logs")).is_ok() {
        for fichier in journaux {
            let Some(nom) = fichier.file_name() else {
                continue;
            };
            let cible = jeu.join("logs").join(nom);
            if !cible.exists() && std::fs::rename(&fichier, &cible).is_ok() {
                ranges += 1;
            }
        }
    }
    ranges
}

pub fn profiles_file() -> PathBuf {
    data_dir().join("listpseudo.txt")
}

/// Ancien dossier de données (avant 0.2.3.9.5), migré au démarrage.
pub const LEGACY_DATA_DIR: &str = r"C:\TEXT\";

/// Chemin de l'exécutable en cours.
pub fn app_exe() -> PathBuf {
    std::env::current_exe().unwrap_or_else(|_| PathBuf::from(NOM_EXE))
}

/// Dossier de l'exécutable.
pub fn app_dir() -> PathBuf {
    app_exe()
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Icône personnalisée optionnelle posée à côté de l'exe.
pub fn custom_icon() -> PathBuf {
    app_dir().join("Icon.ico")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::systeme::contexte;
    use std::fs;

    #[test]
    fn range_le_jeu_sans_toucher_au_launcher() {
        let d = std::env::temp_dir().join(format!("misty-ranger-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("saves/Monde")).unwrap();
        fs::create_dir_all(d.join("logs/misty")).unwrap();
        fs::create_dir_all(d.join("versions/1.21")).unwrap();
        fs::write(d.join("options.txt"), b"fov:70").unwrap();
        fs::write(d.join("reglages.json"), b"{}").unwrap();
        fs::write(d.join("logs/latest.log"), b"jeu").unwrap();
        fs::write(d.join("logs/misty/launcher.log"), b"launcher").unwrap();
        // déjà dans game : la copie de la racine reste où elle est
        fs::create_dir_all(d.join("game")).unwrap();
        fs::write(d.join("servers.dat"), b"ancien").unwrap();
        fs::write(d.join("game/servers.dat"), b"nouveau").unwrap();
        let _garde = contexte::pour_test(&d);
        assert_eq!(dossier_jeu(), d.join("game"));
        assert_eq!(ranger_dossier_jeu(), 3);
        assert!(d.join("game/saves/Monde").is_dir());
        assert!(d.join("game/options.txt").is_file());
        assert!(d.join("game/logs/latest.log").is_file());
        assert!(d.join("logs/misty/launcher.log").is_file());
        assert!(d.join("reglages.json").is_file());
        assert!(d.join("versions/1.21").is_dir());
        assert_eq!(fs::read(d.join("game/servers.dat")).unwrap(), b"nouveau");
        assert!(d.join("servers.dat").is_file());
        // rien de plus la deuxième fois
        assert_eq!(ranger_dossier_jeu(), 0);
        let _ = fs::remove_dir_all(&d);
    }
}
