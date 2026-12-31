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
//! Les mods d'une autre version de Minecraft, au jeu rapide Fabric. Le dossier `mods` du joueur y sert
//! à toutes les versions : un mod fait pour 26.4 suffit à empêcher 26.3 de démarrer (« Incompatible
//! mods found! »). Le launcher demande à Fabric de les ignorer pour cette partie seulement
//! (`-Dfabric.debug.disableModIds`) : les fichiers ne bougent pas, une partie d'une autre version, même
//! ouverte en même temps, les charge normalement.

use super::optimisation::{jars, lire_json_fabric, satisfait, ModFabric};
use std::collections::HashSet;
use std::io::{Cursor, Read, Seek};
use std::path::{Path, PathBuf};

/// Jars dans les jars (Fabric en charge à plusieurs niveaux) : au-delà, on ne regarde plus.
const NIVEAUX: u8 = 3;

/// Un jar et ce qu'il apporte : son mod, et les identifiants qu'il fournit (`provides`, jars inclus).
struct Lu {
    chemin: PathBuf,
    module: ModFabric,
    fournis: HashSet<String>,
}

/// Les jars de `<dossier_joueur>/mods` faits pour une autre version de Minecraft que `version`.
/// Seulement quand c'est sûr : contrainte lisible, et version publiée (pas une snapshot, dont
/// l'ordre n'est pas celui de ses chiffres).
pub fn autre_version(dossier_joueur: &Path, version: &str) -> Vec<PathBuf> {
    if !version.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return Vec::new();
    }
    jars(&dossier_joueur.join("mods"))
        .into_iter()
        .filter(|p| {
            super::optimisation::lire_fabric(p).is_some_and(|m| {
                m.exige.iter().any(|(id, contraintes)| {
                    id == "minecraft"
                        && !contraintes.is_empty()
                        && contraintes
                            .iter()
                            .all(|c| satisfait(version, c) == Some(false))
                })
            })
        })
        .collect()
}

/// Les identifiants que Fabric doit ignorer pour que les jars `ecartes` ne comptent pas : les leurs,
/// et ceux des mods qui ne tiennent que par eux (une extension d'un mod écarté). Un identifiant
/// qu'un autre jar apporte aussi (le même mod pour la bonne version, Fabric API du pack) n'y est
/// pas : Fabric prend de lui-même celui qui va, et l'ignorer les enlèverait tous les deux.
/// `dossier_mistly` : où sont Mistly Client et son pack, déjà en place.
pub fn a_ignorer(ecartes: &[PathBuf], dossier_joueur: &Path, dossier_mistly: &Path) -> Vec<String> {
    if ecartes.is_empty() {
        return Vec::new();
    }
    let mut chemins = jars(&dossier_joueur.join("mods"));
    if dossier_mistly != dossier_joueur {
        chemins.extend(jars(&dossier_mistly.join("mods")));
    }
    let (mut hors, mut restent): (Vec<Lu>, Vec<Lu>) = chemins
        .into_iter()
        .filter_map(lire)
        .partition(|l| ecartes.contains(&l.chemin));
    loop {
        let la: HashSet<&String> = restent.iter().flat_map(|l| &l.fournis).collect();
        let perdus: HashSet<&String> = hors
            .iter()
            .flat_map(|l| &l.fournis)
            .filter(|id| !la.contains(id))
            .collect();
        let Some(i) = restent
            .iter()
            .position(|l| l.module.exige.iter().any(|(id, _)| perdus.contains(id)))
        else {
            break;
        };
        hors.push(restent.remove(i));
    }
    let la: HashSet<&String> = restent.iter().flat_map(|l| &l.fournis).collect();
    let mut ids: Vec<String> = hors
        .iter()
        .map(|l| &l.module.id)
        .filter(|id| !la.contains(id))
        .cloned()
        .collect();
    ids.sort();
    ids.dedup();
    ids
}

fn lire(chemin: PathBuf) -> Option<Lu> {
    let mut fournis = HashSet::new();
    let module = ouvrir(std::fs::File::open(&chemin).ok()?, &mut fournis, NIVEAUX)?;
    Some(Lu {
        chemin,
        module,
        fournis,
    })
}

/// Lit un jar et ceux qu'il contient ; leurs identifiants vont dans `fournis`.
fn ouvrir(jar: impl Read + Seek, fournis: &mut HashSet<String>, niveaux: u8) -> Option<ModFabric> {
    let mut zip = zip::ZipArchive::new(jar).ok()?;
    let json = lire_json_fabric(&mut zip)?;
    let module = ModFabric::du_json(&json)?;
    fournis.insert(module.id.clone());
    let textes = |cle: &str| json[cle].as_array().cloned().unwrap_or_default();
    fournis.extend(
        textes("provides")
            .iter()
            .filter_map(|p| p.as_str().map(str::to_string)),
    );
    if niveaux > 0 {
        for nom in textes("jars").iter().filter_map(|j| j["file"].as_str()) {
            let mut octets = Vec::new();
            let lu = zip
                .by_name(nom)
                .ok()
                .and_then(|mut e| e.read_to_end(&mut octets).ok());
            if lu.is_some() {
                ouvrir(Cursor::new(octets), fournis, niveaux - 1);
            }
        }
    }
    Some(module)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn octets(json: &str, dedans: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let o = zip::write::SimpleFileOptions::default();
        z.start_file("fabric.mod.json", o).unwrap();
        z.write_all(json.as_bytes()).unwrap();
        for (nom, contenu) in dedans {
            z.start_file(*nom, o).unwrap();
            z.write_all(contenu).unwrap();
        }
        z.finish().unwrap().into_inner()
    }

    fn module(id: &str, exige: &str) -> String {
        format!(r#"{{"id":"{id}","version":"1.0.0","depends":{{{exige}}}}}"#)
    }

    /// Un dossier du joueur et celui de Mistly, vides.
    fn dossiers(nom: &str) -> (PathBuf, PathBuf) {
        let base = std::env::temp_dir().join(format!("misty-tri-{nom}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (joueur, mistly) = (base.join("jeu"), base.join("mistly"));
        for d in [&joueur, &mistly] {
            std::fs::create_dir_all(d.join("mods")).unwrap();
        }
        (joueur, mistly)
    }

    fn pose(dossier: &Path, nom: &str, contenu: Vec<u8>) -> PathBuf {
        let p = dossier.join("mods").join(nom);
        std::fs::write(&p, contenu).unwrap();
        p
    }

    #[test]
    fn mod_d_une_autre_version_ignore_puis_repris() {
        let (joueur, mistly) = dossiers("version");
        let port = pose(
            &joueur,
            "port.jar",
            octets(
                &module("forgeconfigapiport", r#""minecraft":"~26.4-""#),
                &[],
            ),
        );
        pose(
            &joueur,
            "libre.jar",
            octets(&module("libre", r#""minecraft":["26.2","26.3"]"#), &[]),
        );
        // forme inconnue, ou rien de dit : laissés à Fabric
        pose(
            &joueur,
            "etrange.jar",
            octets(&module("etrange", r#""minecraft":"(26.4,27)""#), &[]),
        );
        pose(&joueur, "muet.jar", octets(&module("muet", ""), &[]));
        let ecartes = autre_version(&joueur, "26.3");
        assert_eq!(ecartes, std::slice::from_ref(&port));
        assert_eq!(
            a_ignorer(&ecartes, &joueur, &mistly),
            ["forgeconfigapiport"]
        );
        assert!(port.is_file(), "le fichier du joueur ne bouge pas");
        let ecartes = autre_version(&joueur, "26.4.1");
        assert!(!ecartes.contains(&port));
        assert!(autre_version(&joueur, "26.5-snapshot-2").is_empty());
        let _ = std::fs::remove_dir_all(joueur.parent().unwrap());
    }

    #[test]
    fn extension_d_un_mod_ignore() {
        let (joueur, mistly) = dossiers("extension");
        let base = pose(
            &joueur,
            "base.jar",
            octets(&module("base", r#""minecraft":"26.4""#), &[]),
        );
        pose(
            &joueur,
            "extension.jar",
            octets(&module("extension", r#""base":"*""#), &[]),
        );
        pose(
            &joueur,
            "suite.jar",
            octets(&module("suite", r#""extension":"*""#), &[]),
        );
        pose(&joueur, "autre.jar", octets(&module("autre", ""), &[]));
        assert_eq!(
            a_ignorer(&[base], &joueur, &mistly),
            ["base", "extension", "suite"]
        );
        assert!(a_ignorer(&[], &joueur, &mistly).is_empty());
        let _ = std::fs::remove_dir_all(joueur.parent().unwrap());
    }

    #[test]
    fn meme_mod_ailleurs_pas_ignore() {
        let (joueur, mistly) = dossiers("double");
        let api = pose(
            &joueur,
            "api-26.4.jar",
            octets(&module("fabric-api", r#""minecraft":"26.4""#), &[]),
        );
        let conf = pose(
            &joueur,
            "conf-26.4.jar",
            octets(&module("conf", r#""minecraft":"26.4""#), &[]),
        );
        // Fabric API de la bonne version dans le pack, conf dans un autre mod
        pose(&mistly, "api.jar", octets(&module("fabric-api", ""), &[]));
        let dedans = octets(&module("conf", ""), &[]);
        pose(
            &joueur,
            "sac.jar",
            octets(
                r#"{"id":"sac","version":"1.0.0","depends":{"conf":"*","fabric-api":"*"},"jars":[{"file":"META-INF/jars/conf.jar"}]}"#,
                &[("META-INF/jars/conf.jar", dedans)],
            ),
        );
        assert!(a_ignorer(&[api, conf], &joueur, &mistly).is_empty());
        let _ = std::fs::remove_dir_all(joueur.parent().unwrap());
    }
}
