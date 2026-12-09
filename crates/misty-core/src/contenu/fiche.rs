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
//! Fiche d'un contenu installé (le panneau qui s'ouvre au clic sur un mod d'un profil) : ce que
//! dit le fichier lui-même (`fabric.mod.json`, `quilt.mod.json`, `META-INF/mods.toml` ou
//! `pack.mcmeta`), hors ligne, puis complété par Modrinth ou CurseForge quand le contenu y est
//! connu (description, téléchargements, catégories, page).

use super::catalogue::CURSEFORGE;
use super::content::ContenuMeta;
use super::{curseforge, modrinth};
use crate::systeme::http;
use serde::Deserialize;
use std::io::Read;
use std::path::Path;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct FicheContenu {
    pub titre: String,
    pub description: String,
    pub auteurs: Vec<String>,
    pub version: String,
    /// Téléchargements sur sa plateforme (None : inconnu)
    pub telechargements: Option<i64>,
    pub categories: Vec<String>,
    /// Page du contenu (Modrinth, CurseForge, ou le site indiqué par le mod)
    pub page: Option<String>,
}

/// Ce que dit le fichier (jar d'un mod, zip d'un pack). Rien de lisible : une fiche vide.
pub fn locale(chemin: &Path) -> FicheContenu {
    let Ok(fichier) = std::fs::File::open(chemin) else {
        return FicheContenu::default();
    };
    let Ok(mut zip) = zip::ZipArchive::new(std::io::BufReader::new(fichier)) else {
        return FicheContenu::default();
    };
    let mut texte = |nom: &str| -> Option<String> {
        let mut f = zip.by_name(nom).ok()?;
        let mut s = String::new();
        // un fichier de métadonnées n'a pas besoin de plus
        f.by_ref().take(256 * 1024).read_to_string(&mut s).ok()?;
        Some(s)
    };
    if let Some(f) = texte("fabric.mod.json").and_then(|t| depuis_fabric(&t)) {
        return f;
    }
    if let Some(f) = texte("quilt.mod.json").and_then(|t| depuis_quilt(&t)) {
        return f;
    }
    if let Some(f) = texte("META-INF/neoforge.mods.toml")
        .or_else(|| texte("META-INF/mods.toml"))
        .map(|t| depuis_toml(&t))
    {
        return f;
    }
    texte("pack.mcmeta")
        .and_then(|t| depuis_pack(&t))
        .unwrap_or_default()
}

fn chaine(v: &serde_json::Value) -> String {
    v.as_str().unwrap_or_default().trim().to_string()
}

/// `authors` de Fabric : des noms, ou des objets `{ "name": … }`
fn noms(v: &serde_json::Value) -> Vec<String> {
    v.as_array()
        .map(|l| {
            l.iter()
                .filter_map(|a| a.as_str().or_else(|| a["name"].as_str()))
                .map(|n| n.trim().to_string())
                .filter(|n| !n.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

fn depuis_fabric(texte: &str) -> Option<FicheContenu> {
    let j: serde_json::Value = serde_json::from_str(texte).ok()?;
    Some(FicheContenu {
        titre: chaine(&j["name"]),
        description: chaine(&j["description"]),
        auteurs: noms(&j["authors"]),
        version: chaine(&j["version"]),
        page: Some(chaine(&j["contact"]["homepage"])).filter(|p| p.starts_with("http")),
        ..Default::default()
    })
}

fn depuis_quilt(texte: &str) -> Option<FicheContenu> {
    let j: serde_json::Value = serde_json::from_str(texte).ok()?;
    let q = &j["quilt_loader"];
    let m = &q["metadata"];
    let auteurs = m["contributors"]
        .as_object()
        .map(|o| o.keys().cloned().collect())
        .unwrap_or_default();
    Some(FicheContenu {
        titre: chaine(&m["name"]),
        description: chaine(&m["description"]),
        auteurs,
        version: chaine(&q["version"]),
        page: Some(chaine(&m["contact"]["homepage"])).filter(|p| p.starts_with("http")),
        ..Default::default()
    })
}

/// `mods.toml` (Forge, NeoForge) : le premier `[[mods]]`, lu simplement (clé = "valeur", et les
/// descriptions sur plusieurs lignes entre ''' ''').
fn depuis_toml(texte: &str) -> FicheContenu {
    let mut f = FicheContenu::default();
    let mut dans_mods = false;
    let mut lignes = texte.lines();
    while let Some(ligne) = lignes.next() {
        let l = ligne.trim();
        if l.starts_with("[[") {
            if dans_mods {
                break;
            }
            dans_mods = l == "[[mods]]";
            continue;
        }
        let Some((cle, valeur)) = l.split_once('=') else {
            continue;
        };
        let cle = cle.trim();
        let mut valeur = valeur.trim().to_string();
        if let Some(debut) = valeur.strip_prefix("'''") {
            let mut tout = debut.to_string();
            while !tout.contains("'''") {
                let Some(suite) = lignes.next() else { break };
                tout.push('\n');
                tout.push_str(suite);
            }
            valeur = tout.split("'''").next().unwrap_or_default().to_string();
        } else {
            valeur = valeur.trim_matches('"').trim_matches('\'').to_string();
        }
        let valeur = valeur.trim().to_string();
        match cle {
            "authors" if f.auteurs.is_empty() => {
                f.auteurs = valeur
                    .split(',')
                    .map(|a| a.trim().to_string())
                    .filter(|a| !a.is_empty())
                    .collect()
            }
            "displayURL" if dans_mods && valeur.starts_with("http") => f.page = Some(valeur),
            "displayName" if dans_mods => f.titre = valeur,
            "description" if dans_mods => f.description = valeur,
            // ${file.jarVersion} : remplacé au chargement, ne veut rien dire ici
            "version" if dans_mods && !valeur.starts_with("${") => f.version = valeur,
            _ => {}
        }
    }
    f
}

fn depuis_pack(texte: &str) -> Option<FicheContenu> {
    let j: serde_json::Value = serde_json::from_str(texte).ok()?;
    let d = &j["pack"]["description"];
    // texte simple, ou composant de texte Minecraft (morceaux avec "text")
    let description = match d {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Array(l) => l
            .iter()
            .map(|x| {
                x.as_str()
                    .unwrap_or_else(|| x["text"].as_str().unwrap_or_default())
            })
            .collect(),
        _ => d["text"].as_str().unwrap_or_default().to_string(),
    };
    Some(FicheContenu {
        description: sans_codes_couleur(&description).trim().to_string(),
        ..Default::default()
    })
}

/// « §aVert » → « Vert »
fn sans_codes_couleur(s: &str) -> String {
    let mut sortie = String::with_capacity(s.len());
    let mut c = s.chars();
    while let Some(x) = c.next() {
        if x == '§' {
            c.next();
        } else {
            sortie.push(x);
        }
    }
    sortie
}

#[derive(Deserialize)]
struct ProjetModrinth {
    #[serde(default)]
    title: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    downloads: i64,
    #[serde(default)]
    categories: Vec<String>,
    #[serde(default)]
    slug: String,
    #[serde(default)]
    project_type: String,
}

/// Complète la fiche avec la plateforme d'où vient le contenu. Hors ligne : la fiche locale.
pub async fn completer(mut f: FicheContenu, meta: &ContenuMeta) -> FicheContenu {
    let Some(id) = meta.project_id.as_deref().filter(|i| !i.is_empty()) else {
        return f;
    };
    if meta.source() == CURSEFORGE {
        let Ok(numero) = id.parse::<i64>() else {
            return f;
        };
        if let Ok(Some(m)) = curseforge::mods(&[numero])
            .await
            .map(|l| l.into_iter().next())
        {
            if f.titre.is_empty() {
                f.titre = m.name;
            }
            if !m.summary.trim().is_empty() {
                f.description = m.summary.trim().to_string();
            }
            if f.auteurs.is_empty() {
                f.auteurs = m.authors.into_iter().map(|a| a.name).collect();
            }
            f.telechargements = Some(m.download_count as i64);
            f.categories = m.categories.into_iter().map(|c| c.name).collect();
            if let Some(p) = m.links.and_then(|l| l.website_url) {
                f.page = Some(p);
            }
        }
        return f;
    }
    let url = format!("{}project/{}", modrinth::BASE, urlencoding::encode(id));
    if let Ok(p) = http::get_json::<ProjetModrinth>(&url).await {
        if f.titre.is_empty() {
            f.titre = p.title;
        }
        if !p.description.trim().is_empty() {
            f.description = p.description.trim().to_string();
        }
        f.telechargements = Some(p.downloads);
        f.categories = p.categories;
        if !p.slug.is_empty() {
            let type_ = if p.project_type.is_empty() {
                "mod"
            } else {
                &p.project_type
            };
            f.page = Some(format!("https://modrinth.com/{type_}/{}", p.slug));
        }
    }
    f
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fabric() {
        let f = depuis_fabric(r#"{"name":"Sodium","description":"Rendu plus rapide","version":"0.6.0","authors":["JellySquid",{"name":"IMS"}],"contact":{"homepage":"https://modrinth.com/mod/sodium"}}"#).unwrap();
        assert_eq!(f.titre, "Sodium");
        assert_eq!(f.auteurs, ["JellySquid", "IMS"]);
        assert_eq!(f.page.as_deref(), Some("https://modrinth.com/mod/sodium"));
    }

    #[test]
    fn toml() {
        let f = depuis_toml("modLoader=\"javafml\"\nauthors=\"A, B\"\n[[mods]]\nmodId=\"x\"\nversion=\"${file.jarVersion}\"\ndisplayName=\"Mon Mod\"\ndescription='''\nLigne 1\nLigne 2\n'''\n[[dependencies.x]]\ndisplayName=\"autre\"");
        assert_eq!(f.titre, "Mon Mod");
        assert_eq!(f.description, "Ligne 1\nLigne 2");
        assert_eq!(f.auteurs, ["A", "B"]);
        assert_eq!(f.version, "");
    }

    #[test]
    fn pack() {
        let f = depuis_pack(
            r#"{"pack":{"pack_format":34,"description":[{"text":"§bFaithful "},"32x"]}}"#,
        )
        .unwrap();
        assert_eq!(f.description, "Faithful 32x");
    }
}
