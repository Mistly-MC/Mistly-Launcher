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
//! Le pack d'optimisation posé avec Mistly Client (réglage « Pack d'optimisation », activé de
//! base) : sur Fabric, Sodium (le rendu), Iris (les shaders), Lithium (la logique du jeu),
//! FerriteCore (la mémoire), EntityCulling (les entités cachées ne sont plus dessinées),
//! ImmediatelyFast (l'interface) et ModernFix (le démarrage), plus leurs dépendances obligatoires
//! (Fabric API). Seulement des mods de performance, aucun qui change le jeu. Sur les anciennes
//! versions Forge (1.7.10, 1.8.9, 1.12.2), comme Lunar : OptiFine (le rendu), pris par le launcher
//! du joueur sur optifine.net (jamais redistribué), plus FoamFix (la mémoire), EntityCulling,
//! Phosphor (la lumière) et Ksyxis (le chargement des mondes) quand ils existent pour la version.
//! Un mod Forge qui demande un autre mod (un chargeur Mixin à part : UniMixins, MixinBooter) est
//! laissé de côté : il se heurterait au Mixin de Mistly Client. Les portages de Sodium de ces
//! versions (Angelica, Nothirium) aussi, pour la même raison.
//!
//! Chaque mod est pris sur Modrinth, dans sa version la plus récente pour la version du jeu (une
//! version stable si elle existe) ; un mod qui n'existe pas pour cette version est simplement
//! laissé de côté. Les jars sont posés dans `mods` sous le nom `mistly-opt-<fichier>` : le
//! launcher reconnaît ainsi les siens, les met à jour et les retire quand le pack n'est plus
//! voulu. Un profil qui a déjà ses propres mods d'optimisation (un modpack : Sodium, Embeddium,
//! OptiFine…) ne reçoit rien : les mélanger ferait planter le jeu.

use crate::contenu::modrinth;
use crate::minecraft::loaders;
use crate::systeme::{download, journal, paths};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Début du nom des jars que le launcher pose dans `mods`.
const PREFIXE: &str = "mistly-opt-";

/// Les projets Modrinth du pack sur Fabric.
const FABRIC: &[&str] = &[
    "sodium",
    "iris",
    "lithium",
    "ferrite-core",
    "entityculling",
    "immediatelyfast",
    "modernfix",
];
/// Les projets Modrinth du pack sur Forge (anciennes versions).
const FORGE: &[&str] = &["foamfix", "entityculling", "phosphorlegacyforge", "ksyxis"];

/// Mods qui font déjà ce travail : un profil qui en a un ne reçoit pas le pack (identifiants de
/// mod Fabric ou Forge).
const DEJA_OPTIMISE: &[&str] = &[
    "sodium",
    "embeddium",
    "rubidium",
    "magnesium",
    "iris",
    "oculus",
    "optifabric",
    "optifine",
    "canvas",
    "nvidium",
    "lithium",
    "radium",
    "ferritecore",
    "modernfix",
    "immediatelyfast",
    "entityculling",
    "angelica",
    "nothirium",
    "celeritas",
    "vintagium",
    "foamfix",
    "patcher",
];

/// Relu sur Modrinth au plus toutes les 12 heures : entre deux, les jars déjà téléchargés servent
/// (un lancement ne fait pas une dizaine de requêtes).
const RELECTURE: std::time::Duration = std::time::Duration::from_secs(12 * 3600);

/// Les projets du pack pour ce loader (`loaders::FABRIC` ou `loaders::FORGE`), aucun pour les autres.
fn projets(loader: &str) -> &'static [&'static str] {
    if loader.eq_ignore_ascii_case(loaders::FABRIC) {
        FABRIC
    } else if loader.eq_ignore_ascii_case(loaders::FORGE) {
        FORGE
    } else {
        &[]
    }
}

/// Le pack existe-t-il pour ce loader ?
pub fn existe(loader: &str) -> bool {
    !projets(loader).is_empty()
}

/// Dossier des jars téléchargés pour une version de Minecraft et un loader.
fn dossier(version_mc: &str, loader: &str) -> PathBuf {
    paths::data_dir()
        .join("misty-client")
        .join("optimisation")
        .join(format!("{}-{version_mc}", loader.to_ascii_lowercase()))
}

/// Les fichiers du pack pour cette version : le fichier principal de chaque mod qui existe pour
/// elle, et ceux de leurs dépendances obligatoires.
async fn resoudre(
    version_mc: &str,
    loader: &str,
) -> anyhow::Result<Vec<modrinth::FichierModrinth>> {
    let loader_modrinth = loader.to_ascii_lowercase();
    let mut a_voir: Vec<String> = projets(loader)
        .iter()
        .rev()
        .map(|p| p.to_string())
        .collect();
    let mut vus = HashSet::new();
    let mut choisies: Vec<modrinth::VersionModrinth> = Vec::new();
    while let Some(projet) = a_voir.pop() {
        if !vus.insert(projet.clone()) {
            continue;
        }
        let liste =
            modrinth::versions(&projet, Some(&[&loader_modrinth]), Some(version_mc)).await?;
        let stable = liste.iter().position(|v| v.version_type == "release");
        // pas de version de ce mod pour cette version du jeu : il est laissé de côté
        let Some(version) = liste.into_iter().nth(stable.unwrap_or(0)) else {
            continue;
        };
        // Forge : un mod qui en demande un autre (un chargeur Mixin à part) est laissé de côté
        let forge = loader.eq_ignore_ascii_case(loaders::FORGE);
        if forge
            && version
                .dependencies
                .iter()
                .any(|d| d.dependency_type == "required")
        {
            continue;
        }
        if choisies.iter().any(|v| v.project_id == version.project_id)
            || version.fichier_principal().is_none()
        {
            continue;
        }
        vus.insert(version.project_id.clone());
        let dependances: Vec<String> = version
            .dependencies
            .iter()
            .filter(|d| d.dependency_type == "required")
            .filter_map(|d| d.project_id.clone())
            .collect();
        choisies.push(version);
        a_voir.extend(dependances);
    }
    accorder(&mut choisies).await;
    Ok(choisies
        .iter()
        .filter_map(|v| v.fichier_principal().cloned())
        .collect())
}

/// Un mod du pack qui exige une version précise d'un autre (Iris et « sa » version de Sodium) :
/// c'est elle qui est prise, pas la plus récente, sinon Fabric refuse de lancer le jeu
/// (« Sodium 0.9.4 is incompatible with Iris 1.11.4 »).
async fn accorder(choisies: &mut [modrinth::VersionModrinth]) {
    // quelques tours : une version remplacée peut à son tour en exiger une autre
    for _ in 0..4 {
        let exigees: Vec<String> = choisies
            .iter()
            .flat_map(|v| v.dependencies.iter())
            .filter(|d| d.dependency_type == "required")
            .filter_map(|d| d.version_id.clone())
            .filter(|id| !choisies.iter().any(|v| v.id == *id))
            .collect();
        let mut change = false;
        for id in exigees {
            let Ok(exigee) = modrinth::version(&id).await else {
                continue;
            };
            if exigee.fichier_principal().is_none() {
                continue;
            }
            if let Some(place) = choisies
                .iter_mut()
                .find(|v| v.project_id == exigee.project_id && v.id != exigee.id)
            {
                journal::info(&format!(
                    "Pack d'optimisation : {} {} au lieu de {} (version demandée par un autre mod du pack)",
                    exigee.project_id, exigee.version_number, place.version_number
                ));
                *place = exigee;
                change = true;
            }
        }
        if !change {
            break;
        }
    }
}

/// Les jars du pack pour un profil de cette version et de ce loader : téléchargés la première
/// fois, puis relus sur Modrinth toutes les 12 heures. Sans Internet, ceux déjà téléchargés
/// servent encore.
pub async fn telecharger(version_mc: &str, loader: &str) -> anyhow::Result<Vec<PathBuf>> {
    let dossier = dossier(version_mc, loader);
    // « .lu-2 » : relu tout de suite chez ceux qui ont un pack d'avant l'accord des versions
    let marque = dossier.join(".lu-2");
    let presents = jars(&dossier);
    let recent = fs::metadata(&marque)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|d| d.elapsed().ok())
        .is_some_and(|age| age < RELECTURE);
    if recent && !presents.is_empty() {
        return Ok(presents);
    }
    let fichiers = match resoudre(version_mc, loader).await {
        Ok(f) => f,
        Err(e) => {
            if presents.is_empty() {
                return Err(e);
            }
            journal::info(&format!(
                "Pack d'optimisation non relu sur Modrinth ({e:#}) : celui déjà téléchargé sert"
            ));
            return Ok(presents);
        }
    };
    let mut chemins = Vec::new();
    for f in &fichiers {
        let chemin = dossier.join(&f.filename);
        let sha1 = f.hashes.get("sha1").map(String::as_str);
        let intact = chemin.is_file()
            && sha1.is_none_or(|s| {
                download::sha1_fichier(&chemin).is_ok_and(|h| h.eq_ignore_ascii_case(s))
            });
        if !intact {
            journal::info(&format!(
                "Téléchargement de {} (pack d'optimisation)",
                f.filename
            ));
            download::fichier(&f.url, &chemin, sha1).await?;
        }
        chemins.push(chemin);
    }
    // Forge : OptiFine, pris sur optifine.net (sans lui, le reste du pack sert quand même)
    if loader.eq_ignore_ascii_case(loaders::FORGE) {
        match loaders::optifine::jar_forge(version_mc, &dossier).await {
            Ok(chemin) => chemins.push(chemin),
            Err(e) => {
                journal::info(&format!(
                    "OptiFine non ajouté au pack d'optimisation : {e:#}"
                ));
                // celui déjà téléchargé sert encore
                chemins.extend(presents.iter().filter(|p| est_optifine(p)).cloned());
            }
        }
    }
    for ancien in presents {
        if !chemins.contains(&ancien) {
            let _ = fs::remove_file(ancien);
        }
    }
    fs::create_dir_all(&dossier)?;
    let _ = fs::write(&marque, b"");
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

/// Le jar d'OptiFine (reconnu à son nom : il n'a pas d'identifiant de mod partout) ?
fn est_optifine(chemin: &Path) -> bool {
    chemin.file_name().is_some_and(|n| {
        n.to_string_lossy()
            .to_ascii_lowercase()
            .contains("optifine")
    })
}

/// Un jar posé par le launcher pour le pack ?
fn est_notre(chemin: &Path) -> bool {
    chemin
        .file_name()
        .is_some_and(|n| n.to_string_lossy().starts_with(PREFIXE))
}

/// Identifiants des mods d'un jar : `id` de `fabric.mod.json`, `modid` de `mcmod.info` (Forge
/// 1.7.10 à 1.12.2), `modId` des tables `[[mods]]` de `mods.toml`.
fn mod_ids(chemin: &Path) -> Vec<String> {
    let Ok(f) = fs::File::open(chemin) else {
        return Vec::new();
    };
    let Ok(mut zip) = zip::ZipArchive::new(f) else {
        return Vec::new();
    };
    let mut lire = |nom: &str| -> Option<String> {
        let mut entree = zip.by_name(nom).ok()?;
        let mut texte = String::new();
        std::io::Read::read_to_string(&mut entree, &mut texte).ok()?;
        Some(texte)
    };
    let mut ids = Vec::new();
    if let Some(json) =
        lire("fabric.mod.json").and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
    {
        ids.extend(json["id"].as_str().map(str::to_string));
    }
    if let Some(json) =
        lire("mcmod.info").and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
    {
        // une liste, ou { "modList": [...] } (format 2)
        let liste = json
            .as_array()
            .or_else(|| json["modList"].as_array())
            .cloned()
            .unwrap_or_default();
        ids.extend(
            liste
                .iter()
                .filter_map(|m| m["modid"].as_str().map(str::to_string)),
        );
    }
    for nom in ["META-INF/neoforge.mods.toml", "META-INF/mods.toml"] {
        if let Some(toml) = lire(nom) {
            ids.extend(crate::minecraft::connecteur::ids_du_toml(&toml));
        }
    }
    ids.into_iter().map(|i| i.to_ascii_lowercase()).collect()
}

/// Le profil a-t-il déjà ses propres mods d'optimisation (un modpack) ? OptiFine n'a pas toujours
/// d'identifiant : son nom de fichier suffit.
fn deja_optimise(du_joueur: &[PathBuf]) -> Option<String> {
    du_joueur.iter().find_map(|p| {
        let nom = p
            .file_name()
            .map(|n| n.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if nom.contains("optifine") {
            return Some(nom);
        }
        mod_ids(p)
            .into_iter()
            .find(|id| DEJA_OPTIMISE.contains(&id.as_str()))
    })
}

/// Avant de lancer le jeu : pose le pack (`jars_voulus`, voir `telecharger`) dans `mods` si
/// `voulu` (Mistly Client sur ce profil et le réglage activé), sinon retire ceux que le launcher y
/// avait posés. Rien n'est posé sur un profil qui a déjà ses mods d'optimisation, et un mod que le
/// joueur a déjà (Fabric API…) n'est pas doublé. Sans `jars_voulus` (téléchargement impossible),
/// ceux déjà posés sont retirés aussi : le dossier `mods` du jeu rapide sert à toutes les versions,
/// et un pack d'une autre version de Minecraft empêcherait le jeu de démarrer. Renvoie le nombre
/// de mods du pack en place.
pub fn preparer(dossier_jeu: &Path, voulu: bool, jars_voulus: Option<&[PathBuf]>) -> usize {
    let mods = dossier_jeu.join("mods");
    let (notres, du_joueur): (Vec<PathBuf>, Vec<PathBuf>) =
        jars(&mods).into_iter().partition(|p| est_notre(p));
    let retirer = |liste: &[PathBuf]| {
        for chemin in liste {
            journal::info(&format!(
                "Retiré (pack d'optimisation) : {}",
                chemin.display()
            ));
            let _ = fs::remove_file(chemin);
        }
    };
    if !voulu {
        retirer(&notres);
        return 0;
    }
    if let Some(mod_du_joueur) = deja_optimise(&du_joueur) {
        if !notres.is_empty() {
            journal::info(&format!(
                "Pack d'optimisation retiré : ce profil a déjà le sien ({mod_du_joueur})"
            ));
        }
        retirer(&notres);
        return 0;
    }
    let Some(jars_voulus) = jars_voulus else {
        retirer(&notres);
        return 0;
    };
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
    gardes.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jar_fabric(chemin: &Path, id: &str) {
        let mut zip = zip::ZipWriter::new(fs::File::create(chemin).unwrap());
        zip.start_file("fabric.mod.json", zip::write::SimpleFileOptions::default())
            .unwrap();
        std::io::Write::write_all(&mut zip, format!("{{\"id\":\"{id}\"}}").as_bytes()).unwrap();
        zip.finish().unwrap();
    }

    fn dossiers(nom: &str) -> (PathBuf, PathBuf, PathBuf) {
        let base = std::env::temp_dir().join(format!("misty-opti-{nom}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let source = base.join("source");
        let jeu = base.join("jeu");
        fs::create_dir_all(&source).unwrap();
        fs::create_dir_all(jeu.join("mods")).unwrap();
        (base, source, jeu)
    }

    #[test]
    fn pose_sans_doubler_puis_retire() {
        let (base, source, jeu) = dossiers("pose");
        let sodium = source.join("sodium-1.jar");
        let api = source.join("fabric-api-1.jar");
        jar_fabric(&sodium, "sodium");
        jar_fabric(&api, "fabric-api");
        // le joueur a déjà sa Fabric API
        jar_fabric(&jeu.join("mods/fabric-api-perso.jar"), "fabric-api");

        assert_eq!(
            preparer(&jeu, true, Some(&[sodium.clone(), api.clone()])),
            1
        );
        assert!(jeu.join("mods/mistly-opt-sodium-1.jar").is_file());
        assert!(!jeu.join("mods/mistly-opt-fabric-api-1.jar").exists());
        assert!(jeu.join("mods/fabric-api-perso.jar").is_file());

        // réglage coupé : les siens partent, ceux du joueur restent
        assert_eq!(preparer(&jeu, false, None), 0);
        assert!(!jeu.join("mods/mistly-opt-sodium-1.jar").exists());
        assert!(jeu.join("mods/fabric-api-perso.jar").is_file());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn sans_telechargement_le_pack_d_une_autre_version_part() {
        let (base, source, jeu) = dossiers("autre-version");
        let sodium = source.join("sodium-1.21.1.jar");
        jar_fabric(&sodium, "sodium");
        preparer(&jeu, true, Some(&[sodium]));
        assert!(jeu.join("mods/mistly-opt-sodium-1.21.1.jar").is_file());
        // une autre version, sans Internet ni pack déjà téléchargé : le jeu démarre sans pack
        assert_eq!(preparer(&jeu, true, None), 0);
        assert!(!jeu.join("mods/mistly-opt-sodium-1.21.1.jar").exists());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn rien_sur_un_profil_deja_optimise() {
        let (base, source, jeu) = dossiers("modpack");
        let iris = source.join("iris-1.jar");
        jar_fabric(&iris, "iris");
        // posé avant, puis le modpack a reçu son propre Embeddium
        preparer(&jeu, true, Some(std::slice::from_ref(&iris)));
        assert!(jeu.join("mods/mistly-opt-iris-1.jar").is_file());
        jar_fabric(&jeu.join("mods/embeddium.jar"), "embeddium");
        preparer(&jeu, true, Some(std::slice::from_ref(&iris)));
        assert!(!jeu.join("mods/mistly-opt-iris-1.jar").exists());
        assert!(jeu.join("mods/embeddium.jar").is_file());

        // OptiFine, reconnu à son nom
        fs::remove_file(jeu.join("mods/embeddium.jar")).unwrap();
        fs::write(jeu.join("mods/OptiFine_1.8.9_HD_U_M5.jar"), b"pas un zip").unwrap();
        preparer(&jeu, true, Some(&[iris]));
        assert!(!jeu.join("mods/mistly-opt-iris-1.jar").exists());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn ids_forge_de_mcmod_info() {
        let (base, _, jeu) = dossiers("forge");
        let chemin = jeu.join("mods/foamfix.jar");
        let mut zip = zip::ZipWriter::new(fs::File::create(&chemin).unwrap());
        zip.start_file("mcmod.info", zip::write::SimpleFileOptions::default())
            .unwrap();
        std::io::Write::write_all(
            &mut zip,
            br#"{"modListVersion":2,"modList":[{"modid":"FoamFix"}]}"#,
        )
        .unwrap();
        zip.finish().unwrap();
        assert_eq!(mod_ids(&chemin), vec!["foamfix".to_string()]);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn pack_par_loader() {
        assert!(existe(loaders::FABRIC));
        assert!(existe(loaders::FORGE));
        assert!(!existe("NeoForge"));
    }

    /// Modrinth : le pack Fabric d'une version récente et celui de Forge 1.8.9.
    #[tokio::test]
    #[ignore = "Internet (Modrinth)"]
    async fn resout_le_pack() {
        let noms: Vec<String> = resoudre("26.2", loaders::FABRIC)
            .await
            .unwrap()
            .into_iter()
            .map(|f| f.filename)
            .collect();
        println!("26.2 : {noms:?}");
        for attendu in [
            "sodium",
            "iris",
            "lithium",
            "ferritecore",
            "entityculling",
            "immediatelyfast",
            "fabric-api",
        ] {
            assert!(
                noms.iter()
                    .any(|n| n.to_ascii_lowercase().contains(attendu)),
                "{attendu} manque : {noms:?}"
            );
        }
        let forge = resoudre("1.8.9", loaders::FORGE).await.unwrap();
        println!(
            "1.8.9 : {:?}",
            forge.iter().map(|f| &f.filename).collect::<Vec<_>>()
        );
        assert_eq!(forge.len(), 1);
    }
}
