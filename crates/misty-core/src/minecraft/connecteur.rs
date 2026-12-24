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
//! Mistly Client sur NeoForge : le mod est un mod Fabric, que Sinytra Connector (projet Modrinth
//! `connector`) fait tourner sur NeoForge, avec ses dépendances obligatoires (Forgified Fabric API,
//! et Launchpad depuis 26.1). Ça marche sur les versions de Minecraft où le mod a un jar Fabric et
//! où Connector existe pour NeoForge (1.21.1, 26.1.2, 26.2 au moment d'écrire ces lignes) :
//! `actualiser` lit ces versions sur Modrinth au démarrage, pour que de nouvelles versions de
//! Connector soient prises sans changer le launcher.
//!
//! Au lancement, `telecharger` prend la version la plus récente de Connector pour la version du
//! jeu et suit ses dépendances obligatoires, puis `preparer` les pose dans le dossier `mods` du
//! profil sous le nom `misty-dep-<fichier>` : le launcher reconnaît ainsi les siens, les met à jour
//! et les retire quand Mistly Client n'est plus voulu. Un mod que le joueur a déjà (même identifiant
//! de mod NeoForge, posé par lui ou par un modpack) n'est jamais doublé : le sien est gardé.

use crate::contenu::modrinth;
use crate::systeme::{download, journal, paths};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

/// Projet Modrinth de Sinytra Connector.
const PROJET: &str = "connector";
/// Loader Modrinth des fichiers voulus.
const LOADER: &str = "neoforge";
/// Début du nom des jars que le launcher pose dans `mods` (les siens, à mettre à jour ou retirer).
const PREFIXE: &str = "misty-dep-";

/// Versions de Minecraft où Connector existe pour NeoForge (None : pas encore lues).
static VERSIONS: RwLock<Option<Vec<String>>> = RwLock::new(None);

/// Dossier des jars téléchargés (un sous-dossier par version de Minecraft) et de la liste.
fn dossier() -> PathBuf {
    paths::data_dir().join("misty-client").join("connector")
}

fn versions() -> Vec<String> {
    if let Some(v) = VERSIONS.read().unwrap().as_ref() {
        return v.clone();
    }
    let v: Vec<String> = fs::read_to_string(dossier().join("versions.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    *VERSIONS.write().unwrap() = Some(v.clone());
    v
}

/// Connector existe-t-il pour NeoForge sur cette version de Minecraft ?
pub fn existe(version_mc: &str) -> bool {
    versions().iter().any(|v| v == version_mc)
}

/// Lit sur Modrinth les versions de Minecraft où Connector existe pour NeoForge (gardées pour
/// démarrer sans Internet).
pub async fn actualiser() -> anyhow::Result<()> {
    let liste = modrinth::versions(PROJET, Some(&[LOADER]), None).await?;
    let mut mc: Vec<String> = liste.into_iter().flat_map(|v| v.game_versions).collect();
    mc.sort();
    mc.dedup();
    fs::create_dir_all(dossier())?;
    fs::write(dossier().join("versions.json"), serde_json::to_string(&mc)?)?;
    *VERSIONS.write().unwrap() = Some(mc);
    Ok(())
}

/// Un projet ou une version précise à prendre sur Modrinth.
enum Cible {
    Projet(String),
    Version(String),
}

/// Connector et ses dépendances obligatoires pour cette version de Minecraft : le fichier
/// principal de la version la plus récente de chacun (une version stable si elle existe).
async fn resoudre(version_mc: &str) -> anyhow::Result<Vec<modrinth::FichierModrinth>> {
    let mut a_voir = vec![Cible::Projet(PROJET.to_string())];
    let mut vus = HashSet::new();
    let mut fichiers = Vec::new();
    while let Some(cible) = a_voir.pop() {
        let version = match cible {
            Cible::Projet(projet) => {
                // un projet est nommé par son identifiant ou son slug : les deux sont gardés
                if !vus.insert(projet.clone()) {
                    continue;
                }
                let liste = modrinth::versions(&projet, Some(&[LOADER]), Some(version_mc)).await?;
                let stable = liste.iter().position(|v| v.version_type == "release");
                liste.into_iter().nth(stable.unwrap_or(0)).ok_or_else(|| {
                    anyhow::anyhow!("{projet} : aucune version NeoForge pour {version_mc}")
                })?
            }
            Cible::Version(id) => modrinth::version(&id).await?,
        };
        // un projet déjà pris (sous un autre nom, ou par une version précise) n'est pris qu'une fois
        let deja = fichiers
            .iter()
            .any(|(projet, _)| *projet == version.project_id);
        if deja && !version.project_id.is_empty() {
            continue;
        }
        vus.insert(version.project_id.clone());
        let fichier = version
            .fichier_principal()
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("{} : pas de fichier", version.version_number))?;
        fichiers.push((version.project_id.clone(), fichier));
        for d in version
            .dependencies
            .iter()
            .filter(|d| d.dependency_type == "required")
        {
            match (&d.project_id, &d.version_id) {
                (Some(projet), _) => a_voir.push(Cible::Projet(projet.clone())),
                (None, Some(id)) => a_voir.push(Cible::Version(id.clone())),
                (None, None) => {}
            }
        }
    }
    Ok(fichiers.into_iter().map(|(_, f)| f).collect())
}

/// Les jars à poser avec Mistly Client sur un profil NeoForge de cette version : téléchargés la
/// première fois (et à chaque nouvelle version sur Modrinth). Sans Internet, ceux déjà
/// téléchargés servent encore.
pub async fn telecharger(version_mc: &str) -> anyhow::Result<Vec<PathBuf>> {
    let dossier = dossier().join(version_mc);
    let fichiers = match resoudre(version_mc).await {
        Ok(f) => f,
        Err(e) => {
            let presents = jars(&dossier);
            if presents.is_empty() {
                return Err(e);
            }
            journal::info(&format!(
                "Sinytra Connector non relu sur Modrinth ({e:#}) : ceux déjà téléchargés servent"
            ));
            return Ok(presents);
        }
    };
    let mut chemins = Vec::new();
    for f in &fichiers {
        let chemin = dossier.join(download::nom_fichier_sur(&f.filename));
        let sha1 = f.hashes.get("sha1").map(String::as_str);
        let intact = chemin.is_file()
            && sha1.is_none_or(|s| {
                download::sha1_fichier(&chemin).is_ok_and(|h| h.eq_ignore_ascii_case(s))
            });
        if !intact {
            journal::info(&format!(
                "Téléchargement de {} (Mistly Client sur NeoForge)",
                f.filename
            ));
            download::fichier(&f.url, &chemin, sha1).await?;
        }
        chemins.push(chemin);
    }
    // les anciennes versions ne servent plus
    for ancien in jars(&dossier) {
        if !chemins.contains(&ancien) {
            let _ = fs::remove_file(ancien);
        }
    }
    Ok(chemins)
}

/// Les jars d'un dossier.
fn jars(dossier: &Path) -> Vec<PathBuf> {
    let Ok(lecture) = fs::read_dir(dossier) else {
        return Vec::new();
    };
    lecture
        .flatten()
        .map(|f| f.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("jar")))
        .collect()
}

/// Un jar posé par le launcher (son nom commence par `misty-dep-`) ?
fn est_notre(chemin: &Path) -> bool {
    chemin
        .file_name()
        .is_some_and(|n| n.to_string_lossy().starts_with(PREFIXE))
}

/// Identifiants des mods NeoForge (ou Forge) d'un jar : les `modId` de ses tables `[[mods]]`
/// (pas ceux de ses dépendances).
fn mod_ids(chemin: &Path) -> Vec<String> {
    let Ok(f) = fs::File::open(chemin) else {
        return Vec::new();
    };
    let Ok(mut zip) = zip::ZipArchive::new(f) else {
        return Vec::new();
    };
    let mut texte = String::new();
    for nom in ["META-INF/neoforge.mods.toml", "META-INF/mods.toml"] {
        if let Ok(mut entree) = zip.by_name(nom) {
            let _ = std::io::Read::read_to_string(&mut entree, &mut texte);
            break;
        }
    }
    ids_du_toml(&texte)
}

pub(crate) fn ids_du_toml(texte: &str) -> Vec<String> {
    let mut ids = Vec::new();
    let mut dans_mods = false;
    for ligne in texte.lines().map(str::trim) {
        if ligne.starts_with('[') {
            dans_mods = ligne == "[[mods]]";
        } else if dans_mods {
            if let Some((cle, valeur)) = ligne.split_once('=') {
                if cle.trim() == "modId" {
                    let id = valeur.trim().trim_matches('"').trim_matches('\'');
                    ids.push(id.to_string());
                }
            }
        }
    }
    ids
}

/// Avant de lancer le jeu : pose Connector et ses dépendances (`jars`, voir `telecharger`) dans
/// `mods` si `voulu` (Mistly Client voulu sur un profil NeoForge où Connector existe), sinon retire
/// ceux que le launcher y avait posés. Un mod que le joueur a déjà n'est pas doublé. Sans `jars`
/// (téléchargement impossible), ceux déjà posés restent.
pub fn preparer(dossier_jeu: &Path, voulu: bool, jars_voulus: Option<&[PathBuf]>) {
    let mods = dossier_jeu.join("mods");
    let presents = jars(&mods);
    let (notres, du_joueur): (Vec<PathBuf>, Vec<PathBuf>) =
        presents.into_iter().partition(|p| est_notre(p));
    if !voulu {
        for chemin in notres {
            journal::info(&format!(
                "Retiré (Mistly Client sur NeoForge) : {}",
                chemin.display()
            ));
            let _ = fs::remove_file(chemin);
        }
        return;
    }
    let Some(jars_voulus) = jars_voulus else {
        return;
    };
    // les mods du joueur : on ne pose pas un deuxième Connector, Fabric API ou Launchpad
    let ids_du_joueur: HashSet<String> = du_joueur.iter().flat_map(|p| mod_ids(p)).collect();
    let mut gardes = Vec::new();
    for jar in jars_voulus {
        let Some(nom) = jar.file_name() else {
            continue;
        };
        if mod_ids(jar).iter().any(|id| ids_du_joueur.contains(id)) {
            continue;
        }
        let cible = mods.join(format!("{PREFIXE}{}", nom.to_string_lossy()));
        if !cible.is_file() {
            let copie = fs::create_dir_all(&mods).and_then(|_| fs::copy(jar, &cible));
            if let Err(e) = copie {
                journal::info(&format!("{} non posé : {e}", cible.display()));
                continue;
            }
        }
        gardes.push(cible);
    }
    for ancien in notres {
        if !gardes.contains(&ancien) {
            let _ = fs::remove_file(ancien);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_des_mods_seulement() {
        let toml = r#"
modLoader = "javafml"
[[mods]]
modId="connector"
version="3.1.0"
[[dependencies.connector]]
    modId="launchpad"
    type="required"
[[dependencies.connector]]
    modId = "neoforge"
"#;
        assert_eq!(ids_du_toml(toml), vec!["connector".to_string()]);
    }

    #[test]
    fn preparer_ne_double_pas_et_retire_les_siens() {
        let base = std::env::temp_dir().join(format!("misty-connecteur-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let source = base.join("source");
        let jeu = base.join("jeu");
        fs::create_dir_all(&source).unwrap();
        fs::create_dir_all(jeu.join("mods")).unwrap();
        let jar = |chemin: &Path, id: &str| {
            let mut zip = zip::ZipWriter::new(fs::File::create(chemin).unwrap());
            zip.start_file(
                "META-INF/neoforge.mods.toml",
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
            std::io::Write::write_all(&mut zip, format!("[[mods]]\nmodId=\"{id}\"\n").as_bytes())
                .unwrap();
            zip.finish().unwrap();
        };
        let connector = source.join("connector-1.jar");
        let launchpad = source.join("launchpad-1.jar");
        jar(&connector, "connector");
        jar(&launchpad, "launchpad");
        // le joueur a déjà son Launchpad
        jar(&jeu.join("mods/launchpad-perso.jar"), "launchpad");

        let voulus = vec![connector.clone(), launchpad.clone()];
        preparer(&jeu, true, Some(&voulus));
        assert!(jeu.join("mods/misty-dep-connector-1.jar").is_file());
        assert!(!jeu.join("mods/misty-dep-launchpad-1.jar").exists());
        assert!(jeu.join("mods/launchpad-perso.jar").is_file());

        // plus voulu : les siens partent, celui du joueur reste
        preparer(&jeu, false, None);
        assert!(!jeu.join("mods/misty-dep-connector-1.jar").exists());
        assert!(jeu.join("mods/launchpad-perso.jar").is_file());
        let _ = fs::remove_dir_all(&base);
    }

    /// Modrinth : Connector et ses dépendances obligatoires pour chaque version où il existe.
    #[tokio::test]
    #[ignore = "Internet (Modrinth)"]
    async fn resout_connector_et_ses_dependances() {
        for (version, attendus) in [
            ("1.21.1", &["connector", "forgified-fabric-api"][..]),
            (
                "26.1.2",
                &["connector", "forgified-fabric-api", "launchpad"][..],
            ),
            (
                "26.2",
                &["connector", "forgified-fabric-api", "launchpad"][..],
            ),
        ] {
            let noms: Vec<String> = resoudre(version)
                .await
                .unwrap()
                .into_iter()
                .map(|f| f.filename)
                .collect();
            println!("{version} : {noms:?}");
            assert_eq!(noms.len(), attendus.len(), "{version} : {noms:?}");
            for a in attendus {
                assert!(
                    noms.iter().any(|n| n.starts_with(a)),
                    "{version} : {a} manque"
                );
            }
        }
    }
}
