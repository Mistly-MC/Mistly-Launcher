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
//! Galerie : les captures d'écran (F2) du jeu rapide et de tous les profils, de la plus récente à
//! la plus ancienne, avec des miniatures petites (la page n'en garde que quelques dizaines).

use crate::minecraft::instances;
use crate::systeme::paths;
use image::RgbaImage;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Une capture d'écran.
#[derive(Clone, Debug)]
pub struct Capture {
    pub chemin: PathBuf,
    /// Le profil qui l'a prise (vide : le jeu rapide, dossier « game »)
    pub profil: String,
    /// Id du profil (vide : le jeu rapide), pour filtrer
    pub profil_id: String,
    pub date: SystemTime,
}

/// Les dossiers de captures : (id du profil, nom du profil, dossier). Le jeu rapide d'abord.
pub fn dossiers() -> Vec<(String, String, PathBuf)> {
    let mut d = vec![(
        String::new(),
        String::new(),
        paths::dossier_jeu().join("screenshots"),
    )];
    for i in instances::lister() {
        d.push((i.id.clone(), i.nom.clone(), i.dossier().join("screenshots")));
    }
    d
}

fn est_une_image(chemin: &Path) -> bool {
    chemin
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg"))
}

/// Toutes les captures, de la plus récente à la plus ancienne.
pub fn lister() -> Vec<Capture> {
    let mut captures = Vec::new();
    let mut vus = std::collections::HashSet::new();
    for (id, nom, dossier) in dossiers() {
        // un profil qui joue dans le dossier du jeu rapide : ses captures une seule fois
        let Ok(reel) = dossier.canonicalize() else {
            continue;
        };
        if !vus.insert(reel) {
            continue;
        }
        let Ok(entrees) = std::fs::read_dir(&dossier) else {
            continue;
        };
        for entree in entrees.flatten() {
            let chemin = entree.path();
            let Ok(meta) = entree.metadata() else {
                continue;
            };
            if !meta.is_file() || !est_une_image(&chemin) {
                continue;
            }
            captures.push(Capture {
                chemin,
                profil: nom.clone(),
                profil_id: id.clone(),
                date: meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
            });
        }
    }
    captures.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| a.chemin.cmp(&b.chemin)));
    captures
}

/// L'image réduite à `largeur` × `hauteur` au plus (proportions gardées).
pub fn charger(chemin: &Path, largeur: u32, hauteur: u32) -> Option<RgbaImage> {
    let img = image::ImageReader::open(chemin)
        .ok()?
        .with_guessed_format()
        .ok()?
        .decode()
        .ok()?;
    let img = if img.width() > largeur || img.height() > hauteur {
        img.thumbnail(largeur, hauteur)
    } else {
        img
    };
    Some(img.to_rgba8())
}

/// Le fond choisi dans la galerie : une copie, pour qu'il reste si la capture est supprimée.
fn chemin_fond_perso() -> PathBuf {
    paths::data_dir().join("fond-perso.png")
}

/// Fait de la capture `chemin` le fond du launcher (réduite à 1920 × 1080 au plus : 8 Mo en mémoire).
pub fn definir_fond(chemin: &Path) -> anyhow::Result<()> {
    let img = charger(chemin, 1920, 1080).ok_or_else(|| anyhow::anyhow!("image illisible"))?;
    img.save(chemin_fond_perso())?;
    crate::systeme::reglages::modifier(|r| r.fond_perso = true);
    Ok(())
}

/// Revient aux images du launcher.
pub fn retirer_fond() {
    crate::systeme::reglages::modifier(|r| r.fond_perso = false);
    let _ = std::fs::remove_file(chemin_fond_perso());
}

/// Le fond choisi dans la galerie, s'il y en a un (prêt pour l'interface).
pub fn fond_perso() -> Option<RgbaImage> {
    if !crate::systeme::reglages::lire().fond_perso {
        return None;
    }
    charger(&chemin_fond_perso(), 1920, 1080)
}

/// Supprime une capture de la galerie (jamais un autre fichier : le chemin doit en être une).
pub fn supprimer(chemin: &Path) -> std::io::Result<()> {
    let connue = lister().iter().any(|c| c.chemin == chemin);
    if !connue {
        return Err(std::io::Error::other("pas une capture de la galerie"));
    }
    std::fs::remove_file(chemin)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::systeme::contexte;

    #[test]
    fn captures_du_jeu_et_des_profils() {
        let d = std::env::temp_dir().join(format!("misty-galerie-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let _garde = contexte::pour_test(&d);
        let jeu = paths::dossier_jeu().join("screenshots");
        std::fs::create_dir_all(&jeu).unwrap();
        image::RgbaImage::new(40, 20)
            .save(jeu.join("2026-12-15_08.36.49.png"))
            .unwrap();
        std::fs::write(jeu.join("notes.txt"), "pas une image").unwrap();
        let profil = instances::dossier("survie");
        std::fs::create_dir_all(profil.join("screenshots")).unwrap();
        std::fs::write(
            profil.join("instance.json"),
            r#"{"Nom":"Survie","VersionMc":"1.21.4"}"#,
        )
        .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        image::RgbaImage::new(40, 20)
            .save(profil.join("screenshots").join("b.png"))
            .unwrap();

        let c = lister();
        assert_eq!(c.len(), 2, "{c:?}");
        // la plus récente d'abord
        assert_eq!(c[0].profil, "Survie");
        assert_eq!(c[0].profil_id, "survie");
        assert!(c[1].profil.is_empty());
        let mini = charger(&c[1].chemin, 10, 10).unwrap();
        assert_eq!((mini.width(), mini.height()), (10, 5));

        // jamais un fichier hors de la galerie
        assert!(supprimer(&jeu.join("notes.txt")).is_err());
        assert!(supprimer(&c[0].chemin).is_ok());
        assert_eq!(lister().len(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }
}
