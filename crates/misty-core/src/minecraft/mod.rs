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
//! Installation et lancement de Minecraft (ce que faisait CmlLib.Core en C#).
//!
//! Organisation des fichiers (identique au .minecraft officiel) :
//!   %LOCALAPPDATA%\Misty\versions\<id>\<id>.json / .jar   versions installées
//!   %LOCALAPPDATA%\Misty\libraries\...                     bibliothèques Java (format Maven)
//!   %LOCALAPPDATA%\Misty\assets\indexes|objects            sons, langues, textures du jeu
//!   %LOCALAPPDATA%\Misty\runtime\<composant>\              Java fourni par Mojang
//! Le dossier de jeu (mods, options, mondes) est celui du profil, ou Misty lui-même en jeu rapide.

pub mod bedrock;
pub mod client;
pub mod connecteur;
pub mod erreur;
pub mod hotwire;
pub mod install;
pub mod instances;
pub mod java;
pub mod launch;
pub mod loaders;
pub mod optimisation;
pub mod tri;
pub mod version;

pub use erreur::InstallErreur;

use std::path::PathBuf;
use std::sync::Arc;

/// Nom du système dans les JSON de Mojang (règles « os », natives de l'ancien format).
pub const OS_MOJANG: &str = if cfg!(windows) {
    "windows"
} else if cfg!(target_os = "macos") {
    "osx"
} else {
    "linux"
};

/// Séparateur des chemins du classpath Java.
pub const SEPARATEUR_CLASSPATH: &str = if cfg!(windows) { ";" } else { ":" };

/// Extension des bibliothèques natives (LWJGL…) extraites avant le lancement.
pub const EXTENSION_NATIVE: &str = if cfg!(windows) {
    ".dll"
} else if cfg!(target_os = "macos") {
    ".dylib"
} else {
    ".so"
};

/// Avancement des téléchargements : (fichiers faits, total, nom du fichier en cours).
pub type FileProgress = Arc<dyn Fn(usize, usize, &str) + Send + Sync>;

/// Dossiers partagés de Minecraft.
#[derive(Clone, Debug)]
pub struct McDirs {
    pub root: PathBuf,
}

impl McDirs {
    pub fn misty() -> Self {
        McDirs {
            root: crate::systeme::paths::data_dir(),
        }
    }
    pub fn versions(&self) -> PathBuf {
        self.root.join("versions")
    }
    pub fn version_json(&self, id: &str) -> PathBuf {
        self.versions().join(id).join(format!("{id}.json"))
    }
    pub fn version_jar(&self, id: &str) -> PathBuf {
        self.versions().join(id).join(format!("{id}.jar"))
    }
    pub fn libraries(&self) -> PathBuf {
        self.root.join("libraries")
    }
    pub fn assets(&self) -> PathBuf {
        self.root.join("assets")
    }
    pub fn runtime(&self) -> PathBuf {
        self.root.join("runtime")
    }
    pub fn natives(&self, id: &str) -> PathBuf {
        self.versions().join(id).join("natives")
    }
}

/// "group:artifact:version[:classifier][@ext]" → "group/path/artifact/version/artifact-version[-classifier].ext"
pub fn maven_path(nom: &str) -> Option<String> {
    let (coords, ext) = match nom.split_once('@') {
        Some((c, e)) => (c, e),
        None => (nom, "jar"),
    };
    let parties: Vec<&str> = coords.split(':').collect();
    if parties.len() < 3 {
        return None;
    }
    let (groupe, artefact, version) = (parties[0].replace('.', "/"), parties[1], parties[2]);
    let classifieur = parties.get(3).map(|c| format!("-{c}")).unwrap_or_default();
    Some(format!(
        "{groupe}/{artefact}/{version}/{artefact}-{version}{classifieur}.{ext}"
    ))
}

/// Exécution d'une commande sans fenêtre de console.
pub fn sans_console(cmd: &mut std::process::Command) -> &mut std::process::Command {
    crate::systeme::system_info::avant_processus();
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd
}
