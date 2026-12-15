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
//! Gestion du stockage : liste ce qui peut être supprimé sans perdre de données personnelles.
//!
//! Tout ce qui est listé ici se télécharge ou se régénère (versions, bibliothèques, ressources, Java,
//! caches, journaux). Les données personnelles (mondes, captures…) sont montrées sans être
//! supprimables, sauf un profil entier, qu'on supprime ici comme depuis la page Profils. Le reste
//! du dossier (« Autres ») est listé pour savoir ce que c'est.

use crate::{systeme::loc, systeme::paths, systeme::system_info};
use std::path::{Path, PathBuf};

/// Une ligne de la liste : un groupe (niveau 0) ou un élément d'un groupe (niveau 1).
#[derive(Clone, Debug)]
pub struct Ligne {
    /// Identifiant (chemin relatif au dossier de données, ou `@residus`)
    pub cle: String,
    pub nom: String,
    pub taille: u64,
    pub niveau: u8,
    /// Groupe dont on peut afficher le détail
    pub depliable: bool,
    /// Reste d'une installation incomplète
    pub reste: bool,
    /// Donnée personnelle : affichée mais jamais supprimable
    pub protege: bool,
    /// Ce que c'est (détail d'« Autres », d'un profil…), déjà traduit ; vide sinon
    pub info: String,
}

/// Groupes supprimables : (dossier, détail par sous-dossier ?).
const GROUPES: &[(&str, bool)] = &[
    ("versions", true),
    ("libraries", false),
    ("assets", true),
    ("runtime", true),
    ("downloads", false),
    ("cache", false),
    ("webview", false),
];

/// Données personnelles : montrées pour information, jamais supprimables.
const PERSONNELLES: &[&str] = &[
    "game",
    "instances",
    "saves",
    "mymods",
    "resourcepacks",
    "resources",
    "screenshots",
    "templates",
    "local",
    "backups",
];

const RESIDUS: &str = "@residus";

fn racine() -> PathBuf {
    paths::data_dir()
}

fn sous_dossiers(dossier: &Path) -> Vec<(String, PathBuf)> {
    let Ok(entrees) = std::fs::read_dir(dossier) else {
        return Vec::new();
    };
    entrees
        .flatten()
        .filter(|e| e.metadata().map(|m| m.is_dir()).unwrap_or(false))
        .map(|e| (e.file_name().to_string_lossy().to_string(), e.path()))
        .collect()
}

/// Fichiers « résidus » à la racine : journaux de plantage Java, captures de debug, etc.
fn residus_racine() -> Vec<(String, u64)> {
    let Ok(entrees) = std::fs::read_dir(racine()) else {
        return Vec::new();
    };
    entrees
        .flatten()
        .filter_map(|e| {
            let meta = e.metadata().ok()?;
            let nom = e.file_name().to_string_lossy().to_string();
            let bas = nom.to_lowercase();
            let residu = meta.is_file()
                && (bas.starts_with("hs_err_pid")
                    || bas.starts_with("debug.")
                    || bas.ends_with(".tmp")
                    || bas.ends_with(".log"));
            residu.then_some((nom, meta.len()))
        })
        .collect()
}

/// Une version est complète si son fichier .json existe (le .jar manque pour les loaders qui héritent d'une autre version).
fn version_incomplete(dossier: &Path, id: &str) -> bool {
    !dossier.join(format!("{id}.json")).exists()
}

/// Analyse le dossier de données (long : à appeler hors du fil de l'interface).
pub fn analyser() -> Vec<Ligne> {
    let r = racine();
    let mut lignes = Vec::new();

    for (nom, detail) in GROUPES {
        let dossier = r.join(nom);
        if !dossier.exists() {
            continue;
        }
        let mut enfants = Vec::new();
        if *detail {
            for (sous, chemin) in sous_dossiers(&dossier) {
                if sous.starts_with('.') {
                    continue; // dossier interne de Misty (non listé)
                }
                let reste = *nom == "versions" && version_incomplete(&chemin, &sous);
                enfants.push(Ligne {
                    cle: format!("{nom}/{sous}"),
                    nom: sous,
                    taille: system_info::taille_dossier(&chemin),
                    niveau: 1,
                    depliable: false,
                    reste,
                    protege: false,
                    info: String::new(),
                });
            }
            enfants.sort_by(|a, b| b.reste.cmp(&a.reste).then(b.taille.cmp(&a.taille)));
        }
        let taille = if enfants.is_empty() {
            system_info::taille_dossier(&dossier)
        } else {
            enfants.iter().map(|e| e.taille).sum()
        };
        lignes.push(Ligne {
            cle: nom.to_string(),
            nom: nom.to_string(),
            taille,
            niveau: 0,
            depliable: !enfants.is_empty(),
            reste: enfants.iter().any(|e| e.reste),
            protege: false,
            info: String::new(),
        });
        lignes.extend(enfants);
    }

    // Résidus : journaux, rapports de plantage, fichiers de debug
    let mut enfants = Vec::new();
    for dossier in JOURNAUX {
        let chemin = r.join(dossier);
        if chemin.exists() {
            enfants.push(Ligne {
                cle: dossier.into(),
                nom: dossier.into(),
                taille: system_info::taille_dossier(&chemin),
                niveau: 1,
                depliable: false,
                reste: false,
                protege: false,
                info: String::new(),
            });
        }
    }
    for (nom, taille) in residus_racine() {
        enfants.push(Ligne {
            cle: nom.clone(),
            nom,
            taille,
            niveau: 1,
            depliable: false,
            reste: true,
            protege: false,
            info: String::new(),
        });
    }
    if !enfants.is_empty() {
        enfants.sort_by_key(|e| std::cmp::Reverse(e.taille));
        lignes.push(Ligne {
            cle: RESIDUS.into(),
            nom: RESIDUS.into(),
            taille: enfants.iter().map(|e| e.taille).sum(),
            niveau: 0,
            depliable: true,
            reste: false,
            protege: false,
            info: String::new(),
        });
        lignes.extend(enfants);
    }

    // Données personnelles : chaque profil (supprimable, comme depuis la page Profils) et les
    // dossiers du jeu, montrés pour information
    let mut enfants = Vec::new();
    for (id, chemin) in sous_dossiers(&r.join("instances")) {
        let nom = nom_profil(&chemin).unwrap_or_else(|| id.clone());
        enfants.push(Ligne {
            cle: format!("instances/{id}"),
            nom,
            taille: system_info::taille_dossier(&chemin),
            niveau: 1,
            depliable: false,
            reste: false,
            protege: false,
            info: loc::t("Stock_Profil"),
        });
    }
    enfants.sort_by_key(|e| std::cmp::Reverse(e.taille));
    for d in PERSONNELLES.iter().filter(|d| **d != "instances") {
        let chemin = r.join(d);
        if chemin.is_dir() {
            enfants.push(Ligne {
                cle: d.to_string(),
                nom: d.to_string(),
                taille: system_info::taille_dossier(&chemin),
                niveau: 1,
                depliable: false,
                reste: false,
                protege: true,
                info: description(d),
            });
        }
    }
    lignes.push(Ligne {
        cle: "@perso".into(),
        nom: "@perso".into(),
        taille: enfants.iter().map(|e| e.taille).sum(),
        niveau: 0,
        depliable: !enfants.is_empty(),
        reste: false,
        protege: true,
        info: String::new(),
    });
    lignes.extend(enfants);

    // Autres : tout le reste du dossier (fichiers du launcher, de Mistly Client…), pour savoir
    // ce que c'est ; rien n'y est supprimable
    let connus: Vec<&str> = GROUPES
        .iter()
        .map(|(g, _)| *g)
        .chain(PERSONNELLES.iter().copied())
        .chain(["logs", "crash-reports"])
        .collect();
    let residus: Vec<String> = residus_racine().into_iter().map(|(n, _)| n).collect();
    let mut enfants = Vec::new();
    if let Ok(entrees) = std::fs::read_dir(&r) {
        for e in entrees.flatten() {
            let nom = e.file_name().to_string_lossy().to_string();
            if connus.contains(&nom.as_str()) || residus.contains(&nom) {
                continue;
            }
            let chemin = e.path();
            let taille = if chemin.is_dir() {
                system_info::taille_dossier(&chemin)
            } else {
                e.metadata().map(|m| m.len()).unwrap_or(0)
            };
            enfants.push(Ligne {
                cle: format!("@autre/{nom}"),
                info: description(&nom),
                nom,
                taille,
                niveau: 1,
                depliable: false,
                reste: false,
                protege: true,
            });
        }
    }
    if !enfants.is_empty() {
        enfants.sort_by_key(|e| std::cmp::Reverse(e.taille));
        lignes.push(Ligne {
            cle: "@autres".into(),
            nom: "@autres".into(),
            taille: enfants.iter().map(|e| e.taille).sum(),
            niveau: 0,
            depliable: true,
            reste: false,
            protege: true,
            info: String::new(),
        });
        lignes.extend(enfants);
    }
    lignes
}

/// Dossiers des journaux et des rapports de plantage (ceux du jeu rapide, et ceux d'avant son
/// dossier `game`, à la racine).
const JOURNAUX: [&str; 4] = ["logs", "crash-reports", "game/logs", "game/crash-reports"];

/// Le nom d'un profil, lu dans son `instance.json`.
fn nom_profil(dossier: &Path) -> Option<String> {
    let texte = std::fs::read_to_string(dossier.join("instance.json")).ok()?;
    let json: serde_json::Value = serde_json::from_str(&texte).ok()?;
    json["Nom"]
        .as_str()
        .filter(|n| !n.trim().is_empty())
        .map(str::to_string)
}

/// Ce qu'est un élément du dossier de données, traduit (vide s'il n'est pas connu).
fn description(nom: &str) -> String {
    let cle = match nom {
        "game" => "Stock_D_game",
        "saves" => "Stock_D_saves",
        "screenshots" => "Stock_D_screenshots",
        "resourcepacks" | "resources" => "Stock_D_resourcepacks",
        "mymods" => "Stock_D_mymods",
        "templates" | "backups" | "local" => "Stock_D_sauvegardes",
        "misty-client" => "Stock_D_mistyclient",
        "horizon" => "Stock_D_horizon",
        "skins" => "Stock_D_skins",
        "amis" | "amis.json" | "amis-activite.json" => "Stock_D_amis",
        "connector" => "Stock_D_connector",
        n if n.ends_with(".json")
            || n.ends_with(".txt")
            || n.starts_with('.')
            || n == "presence-id" =>
        {
            "Stock_D_reglages"
        }
        _ => return String::new(),
    };
    loc::t(cle)
}

/// Groupe d'une clé (« versions/1.20.1 » → « versions ») : sert à choisir le message d'avertissement.
pub fn groupe_de(cle: &str) -> String {
    let premier = cle.split('/').next().unwrap_or(cle);
    if premier == "instances" && cle.contains('/') {
        return "instances".into();
    }
    if cle == RESIDUS
        || premier == "logs"
        || premier == "crash-reports"
        || !GROUPES.iter().any(|(g, _)| *g == premier)
    {
        return "residus".into();
    }
    premier.to_string()
}

/// Supprime un élément listé par `analyser`. Refuse tout ce qui n'est pas dans la liste blanche.
/// Vide un dossier de journaux, sauf `logs/misty` : le journal du launcher, en cours d'écriture.
fn vider_journaux(racine: &std::path::Path, cle: &str) -> std::io::Result<()> {
    let dossier = racine.join(cle);
    if cle != "logs" {
        return std::fs::remove_dir_all(dossier);
    }
    for entree in std::fs::read_dir(&dossier)?.flatten() {
        if entree.file_name() == "misty" {
            continue;
        }
        let chemin = entree.path();
        let _ = if chemin.is_dir() {
            std::fs::remove_dir_all(chemin)
        } else {
            std::fs::remove_file(chemin)
        };
    }
    Ok(())
}

pub fn supprimer(cle: &str) -> std::io::Result<()> {
    let r = racine();
    if cle == RESIDUS {
        for (nom, _) in residus_racine() {
            let _ = std::fs::remove_file(r.join(nom));
        }
        for d in JOURNAUX {
            let _ = vider_journaux(&r, d);
        }
        return Ok(());
    }
    // un dossier de journaux du jeu rapide
    if JOURNAUX.contains(&cle) {
        return vider_journaux(&r, cle);
    }
    if cle.is_empty()
        || cle.contains("..")
        || cle.contains('\\')
        || cle.starts_with('/')
        || cle.split('/').count() > 2
    {
        return Err(std::io::Error::other("clé invalide"));
    }
    let premier = cle.split('/').next().unwrap_or("");
    // un profil entier (avec son instance.json : rien d'autre dans `instances`)
    if premier == "instances" {
        let chemin = r.join(cle);
        if cle.split('/').count() != 2 || !chemin.join("instance.json").is_file() {
            return Err(std::io::Error::other("suppression non autorisée"));
        }
        return std::fs::remove_dir_all(chemin);
    }
    let autorise = GROUPES.iter().any(|(g, _)| *g == premier)
        || (matches!(premier, "logs" | "crash-reports") && !cle.contains('/'))
        || residus_racine().iter().any(|(n, _)| n == cle);
    if !autorise {
        return Err(std::io::Error::other("suppression non autorisée"));
    }
    let chemin = r.join(cle);
    if chemin.is_dir() {
        std::fs::remove_dir_all(&chemin)?;
        if cle.contains('/') {
            // dossier parent laissé vide : on le retire aussi pour ne pas laisser de reste
            if let Some(parent) = chemin.parent() {
                let _ = std::fs::remove_dir(parent);
            }
        }
    } else if chemin.exists() {
        std::fs::remove_file(&chemin)?;
    }
    Ok(())
}

/// Catégories du graphique de stockage des options : (clé, dossiers du dossier de données).
/// La clé donne le nom affiché (`Stock_Part_<clé>`) ; tout le reste va dans « other ».
const PARTS: &[(&str, &[&str])] = &[
    ("versions", &["versions"]),
    ("assets", &["assets"]),
    ("libraries", &["libraries"]),
    (
        "instances",
        &["instances", "game", "mymods", "resourcepacks", "saves"],
    ),
    ("java", &["runtime"]),
    ("screenshots", &["screenshots"]),
];

/// Répartition du dossier de données par catégorie, en octets (graphique des options), de la plus
/// grosse à la plus petite, « other » (le reste du dossier) à la fin. Long : hors du fil de
/// l'interface.
pub fn repartition() -> Vec<(String, u64)> {
    let r = racine();
    let total = system_info::taille_dossier(&r);
    repartition_dans(&r, total)
}

fn repartition_dans(r: &Path, total: u64) -> Vec<(String, u64)> {
    let mut parts: Vec<(String, u64)> = PARTS
        .iter()
        .map(|(cle, dossiers)| {
            let taille = dossiers
                .iter()
                .map(|d| r.join(d))
                .filter(|d| d.exists())
                .map(|d| system_info::taille_dossier(&d))
                .sum();
            (cle.to_string(), taille)
        })
        .filter(|(_, t)| *t > 0)
        .collect();
    parts.sort_by_key(|p| std::cmp::Reverse(p.1));
    let comptes: u64 = parts.iter().map(|(_, t)| t).sum();
    let reste = total.saturating_sub(comptes);
    if reste > 0 {
        parts.push(("other".to_string(), reste));
    }
    parts
}

#[cfg(test)]
mod tests {
    #[test]
    fn repartition_triee_avec_le_reste() {
        let d = std::env::temp_dir().join(format!("misty-repartition-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("versions")).unwrap();
        std::fs::create_dir_all(d.join("assets")).unwrap();
        std::fs::write(d.join("versions/a.jar"), vec![0u8; 300]).unwrap();
        std::fs::write(d.join("assets/b"), vec![0u8; 500]).unwrap();
        let parts = super::repartition_dans(&d, 1000);
        assert_eq!(
            parts,
            vec![
                ("assets".to_string(), 500),
                ("versions".to_string(), 300),
                ("other".to_string(), 200)
            ]
        );
        let _ = std::fs::remove_dir_all(&d);
    }
}
