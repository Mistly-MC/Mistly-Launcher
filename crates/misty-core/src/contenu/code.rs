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
//! Codes de partage de modpack : un profil devient un code de 8 caractères, valable 24 heures,
//! qu'un ami saisit dans « Importer » pour recevoir le même profil (comme les codes CurseForge).
//!
//! Le site (Mistly-Web `packs.rs`) ne garde qu'un petit fichier JSON, jamais les mods : la liste
//! des fichiers au format de `modrinth.index.json`, chacun avec son adresse sur Modrinth ou sur
//! CurseForge (retrouvé par son SHA-1 ou son empreinte). Un fichier introuvable sur les deux
//! (mod personnel, fichier qu'un auteur CurseForge refuse aux applications tierces) ne peut pas
//! être partagé : il est listé dans `unavailable`, et celui qui importe voit qu'il manque.

use crate::contenu::{curseforge, export, modpack, modrinth};
use crate::minecraft::instances::Instance;
use crate::systeme::http;
use crate::Progress;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// L'API des codes sur le site.
pub const API: &str = "https://mistly.cc/api/packs";
/// Alphabet des codes : sans 0/O ni 1/I/L, pour les recopier sans erreur.
const ALPHABET: &str = "23456789ABCDEFGHJKMNPQRSTUVWXYZ";
/// Dossiers partagés : le contenu qu'on retrouve sur Modrinth et CurseForge.
const DOSSIERS: &[&str] = &["mods", "resourcepacks", "shaderpacks"];

/// Un fichier qui ne peut pas être partagé.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Indisponible {
    pub path: String,
}

/// Le code créé, et ce qui n'a pas pu y entrer.
pub struct Partage {
    pub code: String,
    pub indisponibles: Vec<String>,
}

/// Un code bien formé : 8 caractères de `ALPHABET` (casse, espaces et tirets ignorés).
pub fn normaliser(code: &str) -> Option<String> {
    let c: String = code
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .collect::<String>()
        .to_ascii_uppercase();
    (c.len() == 8 && c.chars().all(|x| ALPHABET.contains(x))).then_some(c)
}

/// Les fichiers à partager du profil : chemin relatif (`mods/x.jar`) et chemin complet.
fn fichiers(racine: &Path) -> Vec<(String, std::path::PathBuf)> {
    let mut liste = Vec::new();
    for d in DOSSIERS {
        let Ok(entrees) = std::fs::read_dir(racine.join(d)) else {
            continue;
        };
        for e in entrees.flatten() {
            let nom = e.file_name().to_string_lossy().to_string();
            let min = nom.to_ascii_lowercase();
            // Misty Client : le launcher qui importe met le sien
            if !(min.ends_with(".jar") || min.ends_with(".zip")) || min.starts_with("misty-client")
            {
                continue;
            }
            if e.path().is_file() {
                liste.push((format!("{d}/{nom}"), e.path()));
            }
        }
    }
    liste.sort();
    liste
}

/// Construit la description du profil (index .mrpack + fichiers indisponibles).
pub async fn decrire(instance: &Instance) -> anyhow::Result<(serde_json::Value, Vec<String>)> {
    let racine = instance.dossier();
    let liste = fichiers(&racine);
    // (chemin, sha1, sha512, taille, empreinte CurseForge)
    let empreintes = tokio::task::spawn_blocking(move || {
        liste
            .into_iter()
            .filter_map(|(rel, f)| {
                use sha2::Digest;
                let octets = std::fs::read(&f).ok()?;
                let sha1 = hex::encode(sha1::Sha1::digest(&octets));
                let sha512 = hex::encode(sha2::Sha512::digest(&octets));
                let cf = curseforge::empreinte(&f).ok();
                Some((rel, sha1, sha512, octets.len() as u64, cf))
            })
            .collect::<Vec<_>>()
    })
    .await?;

    let sha1: Vec<String> = empreintes.iter().map(|e| e.1.clone()).collect();
    let sur_modrinth = modrinth::versions_par_hash(&sha1).await?;
    let pas_sur_modrinth: Vec<u32> = empreintes
        .iter()
        .filter(|e| !sur_modrinth.contains_key(&e.1))
        .filter_map(|e| e.4)
        .collect();
    let sur_curseforge: Vec<curseforge::CorrespondanceCF> =
        if !pas_sur_modrinth.is_empty() && curseforge::disponible() {
            curseforge::empreintes(&pas_sur_modrinth)
                .await
                .unwrap_or_default()
        } else {
            Vec::new()
        };

    let mut files = Vec::new();
    let mut indisponibles = Vec::new();
    for (rel, sha1, sha512, taille, cf) in empreintes {
        let url = sur_modrinth
            .get(&sha1)
            .and_then(|v| {
                v.files
                    .iter()
                    .find(|f| f.hashes.get("sha1") == Some(&sha1))
                    .map(|f| f.url.clone())
            })
            .or_else(|| {
                let cf = cf? as i64;
                sur_curseforge
                    .iter()
                    .find(|t| t.file.file_fingerprint == cf)
                    .and_then(|t| t.file.download_url.clone())
            })
            .filter(|u| modpack::source_de_confiance(u));
        match url {
            Some(url) => files.push(serde_json::json!({
                "path": rel,
                "hashes": { "sha1": sha1, "sha512": sha512 },
                "downloads": [url],
                "fileSize": taille,
            })),
            None => indisponibles.push(rel),
        }
    }

    let mut dependances = serde_json::Map::new();
    dependances.insert("minecraft".into(), instance.version_mc.clone().into());
    if let Some(cle) = export::cle_loader(&instance.loader) {
        let version =
            export::version_loader(instance).ok_or(crate::contenu::ContenuErreur::JamaisLance)?;
        dependances.insert(cle.into(), version.into());
    }
    let pack = serde_json::json!({
        "formatVersion": 1,
        "game": "minecraft",
        "versionId": "1",
        "name": instance.nom,
        "files": files,
        "dependencies": dependances,
        "unavailable": indisponibles.iter().map(|p| Indisponible { path: p.clone() }).collect::<Vec<_>>(),
    });
    Ok((pack, indisponibles))
}

#[derive(Deserialize)]
struct ReponseCreation {
    code: String,
}

/// Crée un code pour le profil (envoie sa description au site).
pub async fn creer(instance: &Instance) -> anyhow::Result<Partage> {
    let (pack, indisponibles) = decrire(instance).await?;
    let reponse = http::client()
        .post(API)
        .json(&pack)
        .send()
        .await?
        .error_for_status()?;
    let r: ReponseCreation = reponse.json().await?;
    let code = normaliser(&r.code).ok_or_else(|| anyhow::anyhow!("bad code from the site"))?;
    Ok(Partage {
        code,
        indisponibles,
    })
}

/// Importe le profil d'un code : un nouveau profil, avec les fichiers indisponibles listés dans
/// le résultat.
pub async fn importer(code: &str, progression: Progress) -> anyhow::Result<modpack::Resultat> {
    let code = normaliser(code).ok_or(crate::contenu::ContenuErreur::CodeInvalide)?;
    progression(crate::systeme::loc::t("Progres_Modpack"));
    let reponse = http::client().get(format!("{API}/{code}")).send().await?;
    if reponse.status() == reqwest::StatusCode::NOT_FOUND {
        anyhow::bail!(crate::contenu::ContenuErreur::CodeInconnu);
    }
    let pack: serde_json::Value = reponse.error_for_status()?.json().await?;
    let indisponibles: Vec<String> = pack["unavailable"]
        .as_array()
        .map(|l| {
            l.iter()
                .filter_map(|x| x["path"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let nom = pack["name"].as_str().unwrap_or("").to_string();
    let mut r = modpack::importer_index(&pack, &nom, progression).await?;
    for p in indisponibles {
        if !r.indisponibles.contains(&p) {
            r.indisponibles.push(p);
        }
    }
    Ok(r)
}

/// Nom lisible d'un chemin du pack (`mods/sodium-0.6.jar` → `sodium-0.6.jar`).
pub fn nom_fichier(chemin: &str) -> &str {
    chemin.rsplit('/').next().unwrap_or(chemin)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes() {
        assert_eq!(normaliser("ab3k-7mnp").as_deref(), Some("AB3K7MNP"));
        assert_eq!(normaliser(" AB3K 7MNP ").as_deref(), Some("AB3K7MNP"));
        assert!(normaliser("AB3K7MN").is_none()); // trop court
        assert!(normaliser("AB3K7MN0").is_none()); // 0 n'existe pas
        assert!(normaliser("AB3K7MNPQ").is_none());
    }

    #[test]
    fn sources() {
        assert!(modpack::source_de_confiance(
            "https://cdn.modrinth.com/data/AANobbMI/versions/x/sodium.jar"
        ));
        assert!(modpack::source_de_confiance(
            "https://edge.forgecdn.net/files/1/2/x.jar"
        ));
        assert!(!modpack::source_de_confiance(
            "http://cdn.modrinth.com/data/x.jar"
        ));
        assert!(!modpack::source_de_confiance(
            "https://cdn.modrinth.com.evil.example/x.jar"
        ));
        assert!(!modpack::source_de_confiance("https://example.com/x.jar"));
    }

    #[test]
    fn liste_les_fichiers_a_partager() {
        let d = std::env::temp_dir().join(format!("misty-code-{}", std::process::id()));
        std::fs::create_dir_all(d.join("mods")).unwrap();
        std::fs::create_dir_all(d.join("config")).unwrap();
        std::fs::write(d.join("mods/a.jar"), b"a").unwrap();
        std::fs::write(d.join("mods/misty-client-1.0+mc1.21.jar"), b"m").unwrap();
        std::fs::write(d.join("mods/notes.txt"), b"n").unwrap();
        std::fs::write(d.join("config/b.jar"), b"b").unwrap();
        let l: Vec<String> = fichiers(&d).into_iter().map(|x| x.0).collect();
        assert_eq!(l, vec!["mods/a.jar".to_string()]);
        let _ = std::fs::remove_dir_all(&d);
    }
}
