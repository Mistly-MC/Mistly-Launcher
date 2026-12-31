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
//! Hotwire, le mod d'Irene (Moonshee) qui ajoute, retire et met à jour des mods pendant la partie :
//! une option du joueur (réglage « Hotwire », désactivé de base), sur Fabric avec Mistly Client.
//!
//! Sa licence interdit son usage aux clients Minecraft sans accord écrit. Mistly Launcher a cet
//! accord (30 décembre 2026), pour lui seul et à ces conditions, à respecter dans tout changement :
//! - le jar officiel, sans modification, pris sur Modrinth sur l'ordinateur du joueur ;
//! - jamais joint à Mistly (repo, releases, site) ;
//! - le joueur le sait : jamais activé à sa place ;
//! - le crédit et les liens restent visibles à côté de l'interrupteur.
//!
//! Tout autre usage demande un nouvel accord, et ce code ne s'inspire pas du sien.

use crate::contenu::modrinth;
use crate::minecraft::loaders;
use crate::minecraft::optimisation::{self, Epinglees};
use crate::systeme::{download, journal, paths};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Son projet Modrinth.
const PROJET: &str = "irenehotwire";
pub const PAGE_MODRINTH: &str = "https://modrinth.com/mod/irenehotwire";
pub const PAGE_GITHUB: &str = "https://github.com/dearIrene/hotwire-public";
/// Début du nom des jars que le launcher pose pour lui dans `mods`.
const PREFIXE: &str = "mistly-hotwire-";

/// Dossier des jars téléchargés pour une version de Minecraft.
fn dossier(version_mc: &str) -> PathBuf {
    paths::data_dir()
        .join("misty-client")
        .join("hotwire")
        .join(version_mc.replace(['/', '\\'], "_"))
}

/// Le jar de Hotwire pour cette version, puis ceux de ses dépendances obligatoires (Fabric API).
/// Vide : il n'existe pas pour elle. Sans Internet, ceux déjà téléchargés servent encore.
pub async fn telecharger(version_mc: &str, loader: &str) -> anyhow::Result<Vec<PathBuf>> {
    if !loader.eq_ignore_ascii_case(loaders::FABRIC) {
        return Ok(Vec::new());
    }
    let dossier = dossier(version_mc);
    let presents = optimisation::jars(&dossier);
    let fichiers = match resoudre(version_mc).await {
        Ok(f) => f,
        Err(e) if presents.is_empty() => return Err(e),
        Err(e) => {
            journal::info(&format!(
                "Hotwire non relu sur Modrinth ({e:#}) : celui déjà téléchargé sert"
            ));
            return Ok(presents);
        }
    };
    let mut chemins = Vec::new();
    for f in &fichiers {
        // le jar officiel et rien d'autre : sans empreinte à vérifier, il n'est pas pris
        let Some(sha1) = f.hashes.get("sha1") else {
            anyhow::bail!("{} : pas d'empreinte sur Modrinth", f.filename);
        };
        let chemin = dossier.join(download::nom_fichier_sur(&f.filename));
        let intact =
            download::sha1_fichier(&chemin).is_ok_and(|h| h.eq_ignore_ascii_case(sha1.as_str()));
        if !intact {
            journal::info(&format!("Téléchargement de {} (Hotwire)", f.filename));
            download::fichier(&f.url, &chemin, Some(sha1)).await?;
        }
        chemins.push(chemin);
    }
    for ancien in presents {
        if !chemins.contains(&ancien) {
            let _ = fs::remove_file(ancien);
        }
    }
    Ok(chemins)
}

async fn resoudre(version_mc: &str) -> anyhow::Result<Vec<modrinth::FichierModrinth>> {
    let mut a_voir = vec![PROJET.to_string()];
    let mut vus = HashSet::new();
    let mut fichiers = Vec::new();
    let mut epinglees = Epinglees::new();
    while let Some(projet) = a_voir.pop() {
        if !vus.insert(projet.clone()) {
            continue;
        }
        let liste = modrinth::versions(&projet, Some(&["fabric"]), Some(version_mc)).await?;
        let choisie = optimisation::choisir(liste, version_mc, &mut epinglees).await;
        let fichier = choisie
            .as_ref()
            .and_then(|v| v.fichier_principal().cloned());
        // lui ou une de ses dépendances n'existe pas pour cette version : rien n'est posé
        let (Some(version), Some(fichier)) = (choisie, fichier) else {
            return Ok(Vec::new());
        };
        fichiers.push(fichier);
        a_voir.extend(
            version
                .dependencies
                .into_iter()
                .filter(|d| d.dependency_type == "required")
                .filter_map(|d| d.project_id),
        );
    }
    Ok(fichiers)
}

/// Un de ces jars demande-t-il un Fabric Loader plus récent que celui de la partie ? Fabric
/// refuserait de lancer le jeu.
fn loader_trop_ancien(jars: &[PathBuf], loader: &str) -> bool {
    jars.iter()
        .filter_map(|j| optimisation::lire_fabric(j))
        .flat_map(|m| m.exige)
        .filter(|(id, _)| id == "fabricloader")
        .any(|(_, c)| {
            !c.is_empty()
                && c.iter()
                    .all(|c| optimisation::satisfait(loader, c) == Some(false))
        })
}

/// Avant de lancer le jeu, après le pack d'optimisation : pose `voulus` (voir `telecharger`) dans
/// `<dossier_mistly>/mods`, et retire ce que le launcher y avait posé d'autre. Un mod déjà là (celui
/// du joueur, ou Fabric API du pack) n'est pas doublé. `loader` : la version de Fabric Loader de la
/// partie ; `ecartes` : les mods du joueur que Fabric ignorera (`tri`). Renvoie les jars qui n'ont pas pu partir (gardés par une autre partie).
pub fn preparer(
    dossier_mistly: &Path,
    dossier_joueur: &Path,
    voulus: &[PathBuf],
    loader: Option<&str>,
    ecartes: &[PathBuf],
) -> Vec<PathBuf> {
    let mods = dossier_mistly.join("mods");
    let est_notre = |p: &Path| {
        p.file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with(PREFIXE))
    };
    let trop_ancien = loader.is_some_and(|l| loader_trop_ancien(voulus, l));
    if trop_ancien {
        journal::info("Hotwire non posé : le Fabric Loader de ce profil est trop ancien pour lui");
    }
    let voulus = if trop_ancien { &[] } else { voulus };
    let (notres, mut autres): (Vec<_>, Vec<_>) = optimisation::jars(&mods)
        .into_iter()
        .partition(|p| est_notre(p));
    if dossier_joueur != dossier_mistly {
        autres.extend(optimisation::jars(&dossier_joueur.join("mods")));
        autres.retain(|p| !ecartes.contains(p));
    }
    let deja: HashSet<String> = if voulus.is_empty() {
        HashSet::new()
    } else {
        autres
            .iter()
            .flat_map(|p| optimisation::mod_ids(p))
            .collect()
    };
    let mut gardes = Vec::new();
    for jar in voulus {
        let Some(nom) = jar.file_name() else {
            continue;
        };
        if optimisation::mod_ids(jar)
            .iter()
            .any(|id| deja.contains(id))
        {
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
    let mut bloques = Vec::new();
    for ancien in notres.iter().filter(|p| !gardes.contains(p)) {
        optimisation::retirer_jar(ancien, &mut bloques);
    }
    bloques
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jar(chemin: &Path, json: &str) -> PathBuf {
        fs::create_dir_all(chemin.parent().unwrap()).unwrap();
        let mut zip = zip::ZipWriter::new(fs::File::create(chemin).unwrap());
        zip.start_file("fabric.mod.json", zip::write::SimpleFileOptions::default())
            .unwrap();
        std::io::Write::write_all(&mut zip, json.as_bytes()).unwrap();
        zip.finish().unwrap();
        chemin.to_path_buf()
    }

    fn noms(dossier: &Path) -> Vec<String> {
        let mut n: Vec<String> = optimisation::jars(&dossier.join("mods"))
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        n.sort();
        n
    }

    #[test]
    fn desactive_de_base() {
        assert!(!crate::systeme::reglages::Reglages::default().hotwire);
        assert!(
            !serde_json::from_str::<crate::systeme::reglages::Reglages>("{}")
                .unwrap()
                .hotwire
        );
    }

    #[test]
    fn pose_sans_doubler_puis_retire() {
        let base = std::env::temp_dir().join(format!("misty-hotwire-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let hotwire = jar(
            &base.join("source/hotwire-1.jar"),
            r#"{"id":"hotwire","version":"1","depends":{"fabricloader":">=0.19.3"}}"#,
        );
        let api = jar(
            &base.join("source/fabric-api-1.jar"),
            r#"{"id":"fabric-api","version":"1"}"#,
        );
        let voulus = [hotwire.clone(), api];
        let (a_part, jeu) = (base.join("a-part"), base.join("jeu"));

        // seul : avec Fabric API, à côté des mods du joueur sans y toucher
        assert!(preparer(&a_part, &jeu, &voulus, Some("0.19.3"), &[]).is_empty());
        assert_eq!(
            noms(&a_part),
            [
                "mistly-hotwire-fabric-api-1.jar",
                "mistly-hotwire-hotwire-1.jar"
            ]
        );
        // le jar posé est exactement celui de Modrinth
        assert_eq!(
            fs::read(a_part.join("mods/mistly-hotwire-hotwire-1.jar")).unwrap(),
            fs::read(&hotwire).unwrap()
        );
        // Fabric API est venue avec le pack : la nôtre part
        jar(
            &a_part.join("mods/mistly-opt-fabric-api-1.jar"),
            r#"{"id":"fabric-api","version":"1"}"#,
        );
        preparer(&a_part, &jeu, &voulus, Some("0.19.3"), &[]);
        assert_eq!(
            noms(&a_part),
            [
                "mistly-hotwire-hotwire-1.jar",
                "mistly-opt-fabric-api-1.jar"
            ]
        );
        // un profil dont le Fabric Loader est trop ancien : rien
        preparer(&a_part, &jeu, &voulus, Some("0.16.10"), &[]);
        assert_eq!(noms(&a_part), ["mistly-opt-fabric-api-1.jar"]);
        // le joueur a déjà Hotwire : le sien reste seul
        jar(
            &jeu.join("mods/hotwire.jar"),
            r#"{"id":"hotwire","version":"1"}"#,
        );
        preparer(&a_part, &jeu, &voulus, None, &[]);
        assert_eq!(noms(&a_part), ["mistly-opt-fabric-api-1.jar"]);
        // réglage coupé : les nôtres partent, le sien reste
        fs::remove_file(jeu.join("mods/hotwire.jar")).unwrap();
        preparer(&a_part, &jeu, &voulus, None, &[]);
        assert_eq!(noms(&a_part).len(), 2);
        preparer(&a_part, &jeu, &[], None, &[]);
        assert_eq!(noms(&a_part), ["mistly-opt-fabric-api-1.jar"]);
        let _ = fs::remove_dir_all(&base);
    }

    /// Modrinth : le jar officiel et Fabric API sur les versions de Hotwire, rien sur les autres.
    #[tokio::test]
    #[ignore = "Internet (Modrinth)"]
    async fn telecharge_de_modrinth() {
        let d = std::env::temp_dir().join(format!("misty-hotwire-net-{}", std::process::id()));
        let _garde = crate::systeme::contexte::pour_test(&d);
        for version in ["1.21.1", "1.21.11", "26.4.1"] {
            let jars = telecharger(version, loaders::FABRIC).await.unwrap();
            let ids: Vec<String> = jars.iter().flat_map(|j| optimisation::mod_ids(j)).collect();
            println!("{version} : {jars:?}");
            assert_eq!(ids, ["hotwire", "fabric-api"], "{version}");
        }
        assert!(telecharger("1.20.1", loaders::FABRIC)
            .await
            .unwrap()
            .is_empty());
        assert!(telecharger("1.8.9", loaders::FORGE)
            .await
            .unwrap()
            .is_empty());
        let _ = fs::remove_dir_all(&d);
    }
}
