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
//! Java fourni par Mojang (le même que le launcher officiel), téléchargé à la demande.
//! Chaque version de Minecraft indique le composant voulu ("jre-legacy" = Java 8, "java-runtime-delta" = Java 21…).

use super::install::{telecharger_tout, Tache};
use super::{FileProgress, McDirs};
use crate::systeme::http;
use serde_json::Value;
use std::path::PathBuf;

const RUNTIMES_URL: &str =
    "https://piston-meta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json";

/// Plateforme dans le manifeste des runtimes Java de Mojang.
fn plateforme() -> &'static str {
    if cfg!(windows) {
        if cfg!(target_arch = "aarch64") {
            "windows-arm64"
        } else if cfg!(target_arch = "x86") {
            "windows-x86"
        } else {
            "windows-x64"
        }
    } else if cfg!(target_os = "macos") {
        if cfg!(target_arch = "aarch64") {
            "mac-os-arm64"
        } else {
            "mac-os"
        }
    } else if cfg!(target_arch = "x86") {
        "linux-i386"
    } else {
        "linux"
    }
}

/// Mac à puce Apple : les vieux Java de Mojang (Java 8, 16 et le 17 de la 1.18) n'existent que
/// pour Intel, et les versions du jeu d'avant la 1.19 n'ont que des bibliothèques Intel. macOS les
/// fait tourner avec Rosetta, comme avec le launcher officiel.
fn plateforme_de(composant: &str, intel: bool) -> &'static str {
    let vieux = matches!(
        composant,
        "jre-legacy" | "java-runtime-alpha" | "java-runtime-beta"
    );
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) && (intel || vieux) {
        "mac-os"
    } else {
        plateforme()
    }
}

/// Dossier « bin » d'un Java de Mojang : macOS le range dans un paquet « jre.bundle ».
const DOSSIER_BIN: &str = if cfg!(target_os = "macos") {
    "jre.bundle/Contents/Home/bin"
} else {
    "bin"
};

/// Java sans console qui lance le jeu : javaw.exe sous Windows, java ailleurs.
const JAVA_JEU: &str = if cfg!(windows) { "javaw.exe" } else { "java" };
/// Java avec console (outils en ligne de commande comme les installateurs).
const JAVA_CONSOLE: &str = if cfg!(windows) { "java.exe" } else { "java" };

/// Composant Java de Mojang d'une version majeure ("java-runtime-gamma" pour Java 17).
pub fn composant_pour(majeure: u32) -> &'static str {
    match majeure {
        0..=8 => "jre-legacy",
        9..=16 => "java-runtime-alpha",
        17 => "java-runtime-gamma",
        _ => "java-runtime-delta",
    }
}

/// Temps laissé à la liste des Java de Mojang quand le Java voulu est déjà installé.
const ATTENTE_SI_INSTALLE: std::time::Duration = std::time::Duration::from_secs(3);

/// La liste des Java de Mojang, lue une fois par démarrage du launcher : elle ne change presque
/// jamais, et chaque partie la redemandait.
async fn runtimes() -> anyhow::Result<Value> {
    static CACHE: tokio::sync::Mutex<Option<Value>> = tokio::sync::Mutex::const_new(None);
    let mut cache = CACHE.lock().await;
    if let Some(v) = cache.as_ref() {
        return Ok(v.clone());
    }
    let v: Value = http::get_json(RUNTIMES_URL).await?;
    *cache = Some(v.clone());
    Ok(v)
}

/// Chemin de javaw.exe pour ce composant (téléchargé si besoin).
pub async fn assurer(
    dirs: &McDirs,
    composant: &str,
    majeure: u32,
    progression: &FileProgress,
) -> anyhow::Result<PathBuf> {
    assurer_pour(dirs, composant, majeure, false, progression).await
}

/// Comme `assurer`. `intel` : le jeu n'a que des bibliothèques Intel pour macOS
/// (`version::macos_intel`), il lui faut un Java Intel même sur une puce Apple.
pub async fn assurer_pour(
    dirs: &McDirs,
    composant: &str,
    majeure: u32,
    intel: bool,
    progression: &FileProgress,
) -> anyhow::Result<PathBuf> {
    let plateforme = plateforme_de(composant, intel);
    // Même organisation que la version C# : runtime\windows-x64\<composant>
    let dossier = dirs.runtime().join(plateforme).join(composant);
    let javaw = dossier.join(DOSSIER_BIN).join(JAVA_JEU);
    let marqueur = dossier.join(".misty-version");

    // Java déjà là : une connexion lente ne doit pas retarder le lancement (le client HTTP attend
    // jusqu'à une minute sans réponse) ; on garde alors le Java installé
    let liste = if javaw.exists() {
        match tokio::time::timeout(ATTENTE_SI_INSTALLE, runtimes()).await {
            Ok(r) => r,
            Err(_) => return Ok(javaw),
        }
    } else {
        runtimes().await
    };
    let tous: Value = match liste {
        Ok(v) => v,
        // Hors-ligne : on garde le Java déjà installé
        Err(e) if javaw.exists() => {
            let _ = e;
            return Ok(javaw);
        }
        Err(e) => return Err(e),
    };

    // Composant indisponible pour cette plateforme : on prend un Java de version proche
    let mut entree = tous[plateforme][composant]
        .as_array()
        .and_then(|a| a.first())
        .cloned();
    if entree.is_none() {
        let secours = composant_pour(majeure);
        entree = tous[plateforme][secours]
            .as_array()
            .and_then(|a| a.first())
            .cloned();
    }
    let Some(entree) = entree else {
        anyhow::bail!(crate::minecraft::InstallErreur::JavaIndisponible {
            majeure,
            plateforme,
        })
    };
    let url_manifeste = entree["manifest"]["url"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let sha1_manifeste = entree["manifest"]["sha1"]
        .as_str()
        .unwrap_or_default()
        .to_string();

    // Déjà installé et à jour. Le marqueur dit que chaque fichier a été vérifié (SHA-1) : un ancien
    // marqueur (le SHA-1 du manifeste seul, avant 0.3.9) fait revérifier le runtime, car une mise à
    // jour de Mojang ne remplaçait alors que les fichiers qui avaient changé de taille
    let attendu = marqueur_verifie(&sha1_manifeste);
    if javaw.exists()
        && std::fs::read_to_string(&marqueur).ok().as_deref() == Some(attendu.as_str())
    {
        return Ok(javaw);
    }

    let manifeste: Value = http::get_json(&url_manifeste).await?;
    let mut taches = Vec::new();
    // fichiers à rendre exécutables (bin/java…) et liens symboliques, hors Windows
    let mut executables = Vec::new();
    let mut liens = Vec::new();
    for (chemin, fichier) in manifeste["files"].as_object().into_iter().flatten() {
        let destination = if cfg!(windows) {
            dossier.join(chemin.replace('/', "\\"))
        } else {
            dossier.join(chemin)
        };
        match fichier["type"].as_str() {
            Some("directory") => {
                std::fs::create_dir_all(&destination)?;
            }
            Some("file") => {
                let raw = &fichier["downloads"]["raw"];
                if let Some(url) = raw["url"].as_str() {
                    if fichier["executable"].as_bool() == Some(true) {
                        executables.push(destination.clone());
                    }
                    taches.push(Tache {
                        chemin: destination,
                        url: url.to_string(),
                        sha1: raw["sha1"].as_str().map(str::to_string),
                        taille: raw["size"].as_u64(),
                    });
                }
            }
            // liens symboliques : inutiles sous Windows
            Some("link") => {
                if let Some(cible) = fichier["target"].as_str() {
                    liens.push((destination, cible.to_string()));
                }
            }
            _ => {}
        }
    }
    // Mise à jour du runtime : un fichier déjà là mais dont le contenu a changé (même taille) est
    // supprimé pour être retéléchargé. Sinon, l'ancien management.dll restait à côté du nouveau
    // jvm.dll, et Java ne pouvait plus le charger.
    let (taches, tout_remplace) = tokio::task::spawn_blocking(move || {
        let mut tout_remplace = true;
        for t in &taches {
            let Some(sha1) = &t.sha1 else { continue };
            if t.chemin.exists()
                && !crate::systeme::download::sha1_fichier(&t.chemin)
                    .is_ok_and(|h| h.eq_ignore_ascii_case(sha1))
            {
                // un fichier utilisé par une partie en cours ne peut pas être remplacé : on revérifiera
                tout_remplace &= std::fs::remove_file(&t.chemin).is_ok();
            }
        }
        (taches, tout_remplace)
    })
    .await?;
    telecharger_tout(taches, progression).await?;
    preparer_unix(&executables, &liens);
    if tout_remplace {
        std::fs::write(&marqueur, &attendu)?;
    }

    if !javaw.exists() {
        anyhow::bail!(crate::minecraft::InstallErreur::JavaIncomplet(
            composant.to_string()
        ));
    }
    Ok(javaw)
}

/// Contenu du marqueur d'un runtime vérifié fichier par fichier, pour ce manifeste.
fn marqueur_verifie(sha1_manifeste: &str) -> String {
    format!("{sha1_manifeste} sha1")
}

/// Hors Windows : rend exécutables les fichiers marqués comme tels (bin/java…) et crée les liens
/// symboliques du runtime.
#[cfg(unix)]
fn preparer_unix(executables: &[PathBuf], liens: &[(PathBuf, String)]) {
    use std::os::unix::fs::PermissionsExt;
    for f in executables {
        let _ = std::fs::set_permissions(f, std::fs::Permissions::from_mode(0o755));
    }
    for (lien, cible) in liens {
        if lien.symlink_metadata().is_err() {
            if let Some(parent) = lien.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::os::unix::fs::symlink(cible, lien);
        }
    }
}

#[cfg(not(unix))]
fn preparer_unix(_executables: &[PathBuf], _liens: &[(PathBuf, String)]) {}

/// Java avec console à côté de celui du jeu (pour les outils en ligne de commande comme les
/// installateurs) : java.exe à côté de javaw.exe sous Windows, le même ailleurs.
pub fn java_console(javaw: &std::path::Path) -> PathBuf {
    let java = javaw.with_file_name(JAVA_CONSOLE);
    if java.exists() {
        java
    } else {
        javaw.to_path_buf()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    /// Internet et le dossier Misty : installe (ou répare) Java 25, puis vérifie chaque fichier
    /// avec le manifeste de Mojang.
    #[tokio::test]
    #[ignore]
    async fn java_25_complet() {
        let dirs = McDirs::misty();
        let progression: FileProgress = Arc::new(|_, _, _| {});
        let javaw = assurer(&dirs, "java-runtime-epsilon", 25, &progression)
            .await
            .unwrap();
        let dossier = javaw.parent().unwrap().parent().unwrap().to_path_buf();
        let tous: Value = http::get_json(RUNTIMES_URL).await.unwrap();
        let manifeste: Value = http::get_json(
            tous[plateforme()]["java-runtime-epsilon"][0]["manifest"]["url"]
                .as_str()
                .unwrap(),
        )
        .await
        .unwrap();
        let mut differents = Vec::new();
        for (chemin, fichier) in manifeste["files"].as_object().unwrap() {
            if let Some(sha1) = fichier["downloads"]["raw"]["sha1"].as_str() {
                let local = dossier.join(chemin.replace('/', "\\"));
                if !crate::systeme::download::sha1_fichier(&local)
                    .is_ok_and(|h| h.eq_ignore_ascii_case(sha1))
                {
                    differents.push(chemin.clone());
                }
            }
        }
        assert!(
            differents.is_empty(),
            "fichiers différents du manifeste : {differents:?}"
        );
    }
}
