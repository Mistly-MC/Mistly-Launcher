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
//! Création / suppression du raccourci (choisi dans les options) vers Misty : le lanceur fixe une
//! fois installé (voir lanceur.rs), sinon l'exe courant.
//!
//! Windows : « Mistly.lnk ». Linux : « mistly.desktop », plus l'entrée du menu des applications
//! (`~/.local/share/applications/mistly.desktop`). macOS : un lien « Mistly Launcher » vers
//! l'application.

use std::path::Path;

const NOM_RACCOURCI: &str = if cfg!(windows) {
    "Mistly.lnk"
} else if cfg!(target_os = "macos") {
    "Mistly Launcher"
} else {
    "mistly.desktop"
};
/// Nom d'avant (l'app s'appelait Misty) : retiré avec le nouveau
const ANCIEN_NOM: &str = if cfg!(windows) {
    "Misty.lnk"
} else {
    "misty.desktop"
};

#[cfg(windows)]
pub fn creer(dossier: &Path) -> anyhow::Result<()> {
    if dossier.as_os_str().is_empty() {
        return Ok(());
    }
    supprimer(dossier);

    let mut lnk = mslnk::ShellLink::new(crate::systeme::lanceur::cible())
        .map_err(|e| anyhow::anyhow!("{e:?}"))?;
    lnk.set_working_dir(
        crate::systeme::lanceur::cible()
            .parent()
            .map(|d| d.to_string_lossy().to_string()),
    );
    lnk.set_icon_location(Some(
        crate::systeme::lanceur::icone()
            .to_string_lossy()
            .to_string(),
    ));
    lnk.create_lnk(dossier.join(NOM_RACCOURCI))
        .map_err(|e| anyhow::anyhow!("{e:?}"))?;
    Ok(())
}

#[cfg(target_os = "macos")]
pub fn creer(dossier: &Path) -> anyhow::Result<()> {
    if dossier.as_os_str().is_empty() {
        return Ok(());
    }
    supprimer(dossier);
    let cible =
        crate::systeme::lanceur::application().unwrap_or_else(crate::systeme::lanceur::cible);
    std::os::unix::fs::symlink(cible, dossier.join(NOM_RACCOURCI))?;
    Ok(())
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn creer(dossier: &Path) -> anyhow::Result<()> {
    if dossier.as_os_str().is_empty() {
        return Ok(());
    }
    supprimer(dossier);
    ecrire_entree(&dossier.join(NOM_RACCOURCI))
}

/// Contenu d'un fichier .desktop qui lance Misty (freedesktop.org).
pub fn entree_bureau() -> String {
    let cible = crate::systeme::lanceur::cible();
    // icône livrée à côté de l'exe de la version (remise à jour après chaque mise à jour)
    let icone = crate::systeme::paths::app_dir().join("icone.png");
    format!(
        "[Desktop Entry]\nType=Application\nName=Mistly Launcher\nComment=Minecraft launcher\n\
         Exec=\"{}\"\nPath={}\nIcon={}\nTerminal=false\nCategories=Game;\nStartupWMClass=Misty\n",
        cible.display(),
        cible
            .parent()
            .map(|d| d.display().to_string())
            .unwrap_or_default(),
        icone.display()
    )
}

/// Écrit un fichier .desktop, exécutable (sinon les bureaux refusent de le lancer).
#[cfg(not(any(windows, target_os = "macos")))]
fn ecrire_entree(chemin: &Path) -> anyhow::Result<()> {
    if let Some(parent) = chemin.parent() {
        std::fs::create_dir_all(parent)?;
    }
    crate::systeme::fichiers::ecrire_atomique(chemin, entree_bureau())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(chemin, std::fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}

/// Linux : l'entrée du menu des applications, quand Misty est installé (dossiers « Misty-… »).
pub fn menu_applications() {
    #[cfg(not(any(windows, target_os = "macos")))]
    if crate::systeme::lanceur::racine().is_some() {
        if let Some(dossier) = dirs::data_local_dir().map(|d| d.join("applications")) {
            let _ = ecrire_entree(&dossier.join(NOM_RACCOURCI));
        }
    }
}

/// Le protocole `mistly:` (bouton « Ouvrir Mistly Launcher » d'id.mistly.cc) : il ouvre le
/// launcher, ou montre la fenêtre de celui qui tourne déjà (voir `instance.rs`). L'adresse reçue
/// n'est jamais lue : elle ne peut rien demander d'autre au launcher. Installé seulement (le
/// lanceur fixe), pour ne jamais viser un exe de développement.
#[cfg(not(target_os = "macos"))]
pub fn protocole() {
    if crate::systeme::lanceur::racine().is_none() {
        return;
    }
    let cible = crate::systeme::lanceur::cible();
    #[cfg(windows)]
    {
        use winreg::enums::HKEY_CURRENT_USER;
        let commande = format!("\"{}\" \"%1\"", cible.display());
        let ecrire = || -> std::io::Result<()> {
            let racine = winreg::RegKey::predef(HKEY_CURRENT_USER);
            let (cle, _) = racine.create_subkey(r"Software\Classes\mistly")?;
            cle.set_value("", &"URL:Mistly Launcher")?;
            cle.set_value("URL Protocol", &"")?;
            let (icone, _) = cle.create_subkey("DefaultIcon")?;
            icone.set_value("", &format!("\"{}\",0", cible.display()))?;
            let (ouvrir, _) = cle.create_subkey(r"shell\open\command")?;
            // déjà à jour : rien à écrire
            if ouvrir.get_value::<String, _>("").ok().as_deref() != Some(commande.as_str()) {
                ouvrir.set_value("", &commande)?;
            }
            Ok(())
        };
        if let Err(e) = ecrire() {
            crate::systeme::journal::info(&format!("mistly: protocol not registered: {e}"));
        }
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let Some(dossier) = dirs::data_local_dir().map(|d| d.join("applications")) else {
            return;
        };
        let entree = format!(
            "[Desktop Entry]\nType=Application\nName=Mistly Launcher\nExec=\"{}\" %u\nNoDisplay=true\nTerminal=false\nMimeType=x-scheme-handler/mistly;\n",
            cible.display()
        );
        let chemin = dossier.join("mistly-url.desktop");
        if std::fs::read_to_string(&chemin).ok().as_deref() == Some(entree.as_str()) {
            return;
        }
        if std::fs::create_dir_all(&dossier).is_err()
            || crate::systeme::fichiers::ecrire_atomique(&chemin, entree).is_err()
        {
            return;
        }
        let _ = std::process::Command::new("xdg-mime")
            .args(["default", "mistly-url.desktop", "x-scheme-handler/mistly"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }
}

/// macOS : `mistly:` est déclaré dans l'Info.plist de l'application (scripts/build-macos.sh).
#[cfg(target_os = "macos")]
pub fn protocole() {}

pub fn supprimer(dossier: &Path) {
    if dossier.as_os_str().is_empty() {
        return;
    }
    for nom in [NOM_RACCOURCI, ANCIEN_NOM] {
        let chemin = dossier.join(nom);
        // symlink_metadata : un lien dont la cible a disparu compte aussi
        if chemin.symlink_metadata().is_ok_and(|m| !m.is_dir()) {
            let _ = std::fs::remove_file(chemin);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn entree_bureau_valide() {
        let e = super::entree_bureau();
        assert!(e.starts_with("[Desktop Entry]\n"));
        assert!(e.contains("\nType=Application\n") && e.contains("\nExec=\""));
        assert!(e.contains("Name=Mistly Launcher"));
    }
}
