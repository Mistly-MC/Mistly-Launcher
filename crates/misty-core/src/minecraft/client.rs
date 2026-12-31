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
//! Misty Client : le mod de Misty (repo Mistly-MC/Mistly-Client), qui apporte en jeu le
//! menu principal Mistly, le HUD, le zoom, la luminosité maximale, le nuage Mistly devant les
//! joueurs Mistly (liste des joueurs et chat) et les cosmétiques Mistly.
//!
//! Le mod n'est pas dans l'exe : il est téléchargé depuis les releases GitHub de Misty-Client.
//! Chaque release publie un jar par version de Minecraft et `misty-client.json`, la liste de ces
//! jars avec les versions de Minecraft où chacun tourne (voir son workflow `release.yml`) : les
//! jars Fabric (`jars`), ceux qui demandent un Java plus récent que celui de Mojang pour leur
//! version (`newer_java` : la 1.16.5, lancée avec Java 17) et les jars Forge (`forge` : 1.7.10,
//! 1.8.9, 1.12.2, 1.20.1). Une version de Minecraft a au plus un jar par loader : la 1.20.1 en a un
//! Fabric et un Forge (`misty-client-forge-<v>+mc1.20.1.jar`) ; Fabric est celui par défaut. Au
//! démarrage, `actualiser` lit la dernière release (sur le site Mistly, qui la lit sur GitHub pour
//! tous les launchers et garde une copie des jars ; sur GitHub si le site ne répond pas) et garde
//! cette liste dans
//! `%LOCALAPPDATA%\Misty\misty-client\index.json` ; le jar d'une version n'est téléchargé qu'au
//! premier lancement qui en a besoin (`telecharger`), puis gardé à côté. Sans Internet, la liste
//! et les jars déjà téléchargés servent encore.
//!
//! Développement : `MISTY_CLIENT_DIR=<dossier du mod>` utilise les jars compilés de ce dossier
//! (`versions/<minecraft>/build/libs/` et `forge-<minecraft>/build/libs/`) au lieu de GitHub
//! (c'est ce que fait « Lancer Misty.cmd »).
//!
//! Deux façons de jouer avec : la section « Mistly Client » du choix de version (le mod avec le
//! loader de son jar, sur une des versions où il existe), et le réglage « Mistly Client en jeu »,
//! qui le pose dans le dossier `mods` des profils de ces versions qui ont ce loader. Il est retiré
//! partout ailleurs. Le jeu reçoit
//! le dossier de Misty (`-Dmisty.launcher.dir`) : le mod y lit `client.json`, où le launcher
//! écrit le cosmétique équipé.

use crate::minecraft::instances::Instance;
use crate::minecraft::loaders;
use crate::{
    systeme::download, systeme::http, systeme::journal, systeme::paths, systeme::reglages,
    systeme::reglages::CanalMaj,
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

/// Repo GitHub du mod (ses releases portent les jars).
pub const DEPOT: &str = "Mistly-MC/Mistly-Client";
/// Liste des jars publiée avec chaque release.
const MANIFESTE: &str = "misty-client.json";
/// Le site Mistly : la dernière release du mod, lue sur GitHub par le site pour tous les launchers
/// (l'API de GitHub n'accepte que 60 requêtes par heure et par adresse IP), et ses jars, copiés sur
/// le serveur (`/api/client/release`).
const SITE: &str = "https://mistly.cc";

/// Nom du mod dans le dossier `mods` : toujours le même, pour remplacer l'ancien à chaque mise à jour.
const FICHIER: &str = "misty-client.jar";

/// Cosmétiques Misty, tels que le mod et le site les nomment. Dans le dos : une cape ou des élytres.
pub const CAPE: &str = "misty_cape";
pub const ELYTRES: &str = "misty_elytra";
/// Cape des premiers joueurs (le site dit qui y a droit : `early()`).
pub const CAPE_EARLY: &str = "early_cape";
/// Cape de l'équipe Mistly, animée en jeu (le site dit qui y a droit : le badge staff).
pub const CAPE_TEAM: &str = "team_cape";
/// Cape du partenariat Shattered SMP, animée en jeu (le site la donne à qui rejoint
/// shatteredsmp.net avec Mistly Client).
pub const CAPE_SHATTERED: &str = "shattered_cape";
/// Sur la tête : un petit nuage.
pub const CLOUDLY: &str = "cloudly";

/// Styles du pseudo au-dessus de la tête (le tag) ; "" : le style classique.
pub const TAGS: &[&str] = &["nuage"];

const DOS: &[&str] = &[CAPE, ELYTRES, CAPE_EARLY, CAPE_TEAM, CAPE_SHATTERED];
/// Oreilles de lapin (modèle du site)
pub const OREILLES: &str = "bunny";
/// Bonnet de Noël (modèle du site)
pub const BONNET_NOEL: &str = "christmas_hat";
/// Chapeau de sorcière (modèle du site)
pub const CHAPEAU_SORCIERE: &str = "witch_hat";
/// Cornes de démon (choisies en jeu : le studio du launcher ne les montre pas encore)
pub const CORNES_DEMON: &str = "demon_horns";
/// Auréole (choisie en jeu, comme les cornes)
pub const AUREOLE: &str = "halo";
/// Lunettes noires au code vert (choisies en jeu, comme les cornes)
pub const LUNETTES_NOIRES: &str = "dark_shades";
/// Les chapeaux choisis en jeu seulement, que le studio garde tant qu'il n'en met pas un autre
pub const CHAPEAUX_DU_JEU: &[&str] = &[CORNES_DEMON, AUREOLE, LUNETTES_NOIRES];
const CHAPEAUX: &[&str] = &[
    CLOUDLY,
    OREILLES,
    BONNET_NOEL,
    CHAPEAU_SORCIERE,
    CORNES_DEMON,
    AUREOLE,
    LUNETTES_NOIRES,
];
/// Ailes de brume (modèle du site), portées avec ou sans cape
pub const AILES: &str = "mist_wings";
/// Ailes de démon (choisies en jeu, une seule couleur) : à la place des ailes de brume
pub const AILES_DEMON: &str = "demon_wings";
/// Ailes d'ange (choisies en jeu, une seule couleur) : à la place des ailes de brume
pub const AILES_ANGE: &str = "angel_wings";
/// Les autres modèles d'ailes que celles de brume (choisis en jeu)
const MODELES_AILES: &[&str] = &[AILES_DEMON, AILES_ANGE];
/// Minime : un mini toi assis sur une épaule (seulement en jeu)
pub const MINIME: &str = "minime";
/// Les couleurs des ailes que Mistly Client connaît (les préréglages du site)
const TEINTES: &[&str] = &[
    "misty", "crimson", "amethyst", "jade", "gold", "shadow", "snow",
];

// ───────────────────────── Les jars : liste, téléchargement ─────────────────────────

/// Un jar du mod.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Jar {
    /// nom du fichier : "misty-client-1.0.2+mc26.1.2.jar"
    pub fichier: String,
    /// versions de Minecraft où il tourne
    pub minecraft: Vec<String>,
    /// adresse de téléchargement ("" : jar local, en développement)
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub sha1: Option<String>,
    /// loader du jar (`loaders::FABRIC` ou `loaders::FORGE`) ; "" : Fabric (anciennes listes)
    #[serde(default)]
    pub loader: String,
    /// version de Java voulue, si le jeu doit tourner sur un Java plus récent que celui de Mojang
    /// pour cette version (17 pour la 1.16.5)
    #[serde(default)]
    pub java: Option<u32>,
    /// jar local (développement) : son chemin
    #[serde(skip)]
    pub local: Option<PathBuf>,
}

impl Jar {
    /// `loaders::FABRIC` ou `loaders::FORGE`
    pub fn loader(&self) -> &str {
        if self.loader.is_empty() {
            loaders::FABRIC
        } else {
            &self.loader
        }
    }
}

/// Les jars connus : ceux de la dernière release lue (ou du dossier de développement).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Index {
    /// tag de la release
    #[serde(default)]
    release: String,
    jars: Vec<Jar>,
}

static INDEX: RwLock<Option<Index>> = RwLock::new(None);

/// Dossier des jars téléchargés et de la liste.
fn dossier() -> PathBuf {
    paths::data_dir().join("misty-client")
}

/// Dossier du mod en développement (`MISTY_CLIENT_DIR`), s'il est donné.
fn dossier_dev() -> Option<PathBuf> {
    std::env::var("MISTY_CLIENT_DIR")
        .ok()
        .filter(|d| !d.trim().is_empty())
        .map(PathBuf::from)
}

fn index() -> Index {
    if let Some(i) = INDEX.read().unwrap().as_ref() {
        return i.clone();
    }
    let i = match dossier_dev() {
        Some(d) => index_local(&d),
        None => fs::read_to_string(dossier().join("index.json"))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default(),
    };
    *INDEX.write().unwrap() = Some(i.clone());
    i
}

/// Jars compilés d'un dossier du mod : `versions/<minecraft>/build/libs/misty-client-<v>+mc<mc>.jar`
/// (Fabric) et `legacy/forge-<minecraft>/build/libs/` (Forge ; `forge-<minecraft>/` à la racine avant)
/// (le plus récent par version), et les versions de Minecraft de chacun (`mod.mc_releases` de
/// `stonecutter.properties.toml`, sinon celle de son nom).
fn index_local(racine: &Path) -> Index {
    let toml = fs::read_to_string(racine.join("stonecutter.properties.toml")).unwrap_or_default();
    let releases = mc_releases(&toml);
    let javas = mc_java(&toml);
    // (version de Minecraft, loader) → (date, chemin) ; Fabric avant Forge pour une même version
    let mut jars: std::collections::BTreeMap<(String, bool), (std::time::SystemTime, PathBuf)> =
        Default::default();
    let mut libs: Vec<(PathBuf, &str)> = fs::read_dir(racine.join("versions"))
        .into_iter()
        .flatten()
        .flatten()
        // versions/1.20.1-forge/ : les mêmes sources compilées pour Forge
        .map(|v| {
            let forge = v.file_name().to_string_lossy().ends_with("-forge");
            let loader = if forge {
                loaders::FORGE
            } else {
                loaders::FABRIC
            };
            (v.path().join("build/libs"), loader)
        })
        .collect();
    // les jars Forge sont dans legacy/ (à la racine dans les anciens clones)
    libs.extend(
        [racine.to_path_buf(), racine.join("legacy")]
            .iter()
            .flat_map(|d| fs::read_dir(d).into_iter().flatten().flatten())
            .filter(|d| d.file_name().to_string_lossy().starts_with("forge-"))
            .map(|d| (d.path().join("build/libs"), loaders::FORGE)),
    );
    for (dossier_libs, loader) in libs {
        for f in fs::read_dir(dossier_libs).into_iter().flatten().flatten() {
            let nom = f.file_name().to_string_lossy().to_string();
            let Some(mc) = mc_du_nom(&nom) else { continue };
            let Ok(date) = f.metadata().and_then(|m| m.modified()) else {
                continue;
            };
            let cle = (mc, loader == loaders::FORGE);
            if jars.get(&cle).is_none_or(|(d, _)| date > *d) {
                jars.insert(cle, (date, f.path()));
            }
        }
    }
    let jars = jars
        .into_iter()
        .map(|((mc, forge), (_, chemin))| Jar {
            fichier: chemin
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default(),
            // la section du jar Forge : ["1.20.1-forge"]
            minecraft: forge
                .then(|| releases.get(&format!("{mc}-forge")))
                .flatten()
                .or_else(|| releases.get(&mc))
                .cloned()
                .unwrap_or_else(|| vec![mc.clone()]),
            url: String::new(),
            sha1: None,
            loader: if forge {
                loaders::FORGE
            } else {
                loaders::FABRIC
            }
            .to_string(),
            java: javas.get(&mc).copied(),
            local: Some(chemin),
        })
        .collect();
    Index {
        release: "dev".into(),
        jars,
    }
}

/// "misty-client-1.0.2+mc26.1.2.jar" → "26.1.2" (pas les jars de sources)
fn mc_du_nom(nom: &str) -> Option<String> {
    if nom.ends_with("-sources.jar") {
        return None;
    }
    nom.strip_prefix("misty-client-")?
        .strip_suffix(".jar")?
        .split_once("+mc")
        .map(|(_, mc)| mc.to_string())
}

/// `["26.1.2"]` puis `mod.mc_releases = ["26.1", "26.1.2"]` : version du jar → versions de Minecraft.
fn mc_releases(toml: &str) -> std::collections::HashMap<String, Vec<String>> {
    let mut liste = std::collections::HashMap::new();
    let mut section = None;
    for ligne in toml.lines().map(str::trim) {
        if let Some(nom) = ligne
            .strip_prefix("[\"")
            .and_then(|l| l.strip_suffix("\"]"))
        {
            section = Some(nom.to_string());
        } else if let (Some(nom), Some(valeur)) = (&section, ligne.strip_prefix("mod.mc_releases"))
        {
            let versions = valeur
                .split('"')
                .skip(1)
                .step_by(2)
                .map(str::to_string)
                .collect();
            liste.insert(nom.clone(), versions);
        }
    }
    liste
}

/// `mod.java = 17` d'une section : version du jar → Java voulu (la 1.16.5 tourne sur Java 17).
fn mc_java(toml: &str) -> std::collections::HashMap<String, u32> {
    let mut liste = std::collections::HashMap::new();
    let mut section = None;
    for ligne in toml.lines().map(str::trim) {
        if let Some(nom) = ligne
            .strip_prefix("[\"")
            .and_then(|l| l.strip_suffix("\"]"))
        {
            section = Some(nom.to_string());
        } else if let (Some(nom), Some(valeur)) = (&section, ligne.strip_prefix("mod.java")) {
            if let Ok(java) = valeur.trim().trim_start_matches('=').trim().parse() {
                liste.insert(nom.clone(), java);
            }
        }
    }
    liste
}

/// "1.21.11" < "26.1" < "26.1.2" < "26.3" (nombre par nombre)
fn ordre_versions(a: &str, b: &str) -> std::cmp::Ordering {
    let n = |v: &str| {
        v.split(['.', '-'])
            .map(|x| x.parse::<u64>().unwrap_or(0))
            .collect::<Vec<_>>()
    };
    n(a).cmp(&n(b))
}

/// Au démarrage : lit la dernière release du mod sur GitHub et garde sa liste de jars. Renvoie
/// vrai si la liste a changé (l'interface doit alors se mettre à jour). En développement
/// (`MISTY_CLIENT_DIR`), rien à lire.
pub async fn actualiser() -> anyhow::Result<bool> {
    if dossier_dev().is_some() {
        return Ok(false);
    }
    *DERNIERE_LECTURE.lock().unwrap() = Some(std::time::Instant::now());
    // la dernière release du canal choisi (Paramètres → À propos → Mises à jour de Mistly Client)
    let canal = reglages::lire().canal_client();
    let lue = match release_du_site(canal).await {
        Ok(r) => Ok(r),
        Err(e) => {
            journal::info(&format!(
                "Mistly Client : site injoignable ({e}), lecture sur GitHub"
            ));
            release_de_github(canal).await
        }
    };
    // pas encore de build de développement : la dernière bêta sert
    let ReleaseLue { tag, doc, urls } = match lue {
        Ok(r) => r,
        Err(e) if canal == CanalMaj::Dev => {
            journal::info(&format!(
                "Mistly Client : pas de build de développement ({e:#}), dernière bêta"
            ));
            match release_du_site(CanalMaj::Beta).await {
                Ok(r) => r,
                Err(_) => release_de_github(CanalMaj::Beta).await?,
            }
        }
        Err(e) => return Err(e),
    };
    // « dev-latest » : la version du build, lue dans sa liste de jars (1.0.45-dev.12)
    let tag = if tag == TAG_DEV {
        doc["version"].as_str().unwrap_or(TAG_DEV).to_string()
    } else {
        tag
    };
    let url_de = |nom: &str| urls.get(nom).cloned();
    let mut jars: Vec<Jar> = Vec::new();
    // "jars" : Fabric ; "newer_java" : Fabric sur un Java plus récent ("java") ; "forge" : Forge
    for (liste, loader) in [
        ("jars", loaders::FABRIC),
        ("newer_java", loaders::FABRIC),
        ("forge", loaders::FORGE),
    ] {
        for j in doc[liste].as_array().into_iter().flatten() {
            let fichier = j["file"].as_str().unwrap_or_default().to_string();
            let minecraft: Vec<String> = j["minecraft"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect();
            // seulement les jars vraiment publiés avec la release
            let Some(url) = url_de(&fichier) else {
                continue;
            };
            if minecraft.is_empty() || mc_du_nom(&fichier).is_none() {
                continue;
            }
            // une version de Minecraft n'a qu'un jar par loader : le premier lu
            if jars.iter().any(|autre| {
                autre.loader() == loader && autre.minecraft.iter().any(|m| minecraft.contains(m))
            }) {
                continue;
            }
            jars.push(Jar {
                fichier,
                minecraft,
                url,
                sha1: j["sha1"].as_str().map(str::to_string),
                loader: loader.to_string(),
                java: j["java"].as_u64().map(|v| v as u32),
                local: None,
            });
        }
    }
    anyhow::ensure!(
        !jars.is_empty(),
        "{DEPOT} {tag} : aucun jar dans {MANIFESTE}"
    );
    let nouveau = Index { release: tag, jars };
    let texte = serde_json::to_string_pretty(&nouveau)?;
    let chemin = dossier().join("index.json");
    let change = fs::read_to_string(&chemin).ok().as_deref() != Some(texte.as_str());
    if change {
        fs::create_dir_all(dossier())?;
        fs::write(&chemin, &texte)?;
        journal::info(&format!(
            "Mistly Client {} : {}",
            nouveau.release,
            nouveau
                .jars
                .iter()
                .map(|j| j.fichier.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ));
        // les jars des anciennes releases ne servent plus
        for f in fs::read_dir(dossier()).into_iter().flatten().flatten() {
            let nom = f.file_name().to_string_lossy().to_string();
            if nom.ends_with(".jar") && !nouveau.jars.iter().any(|j| j.fichier == nom) {
                let _ = fs::remove_file(f.path());
            }
        }
    }
    *PUBLIEE.write().unwrap() = Some(nouveau.release.clone());
    *INDEX.write().unwrap() = Some(nouveau);
    Ok(change)
}

/// Une release du mod : son tag, sa liste de jars (`misty-client.json`) et l'URL de chaque fichier.
struct ReleaseLue {
    tag: String,
    doc: serde_json::Value,
    urls: std::collections::HashMap<String, String>,
}

/// La dernière release, telle que le site Mistly la garde (`/api/client/release`) : les jars déjà
/// copiés sur le site y sont téléchargés, les autres chez GitHub.
async fn release_du_site(canal: CanalMaj) -> anyhow::Result<ReleaseLue> {
    let doc: serde_json::Value = http::get_json(&format!(
        "{SITE}/api/client/release{}",
        match canal {
            CanalMaj::Principal => "",
            CanalMaj::Beta => "?pre=true",
            CanalMaj::Dev => "?channel=dev",
        }
    ))
    .await?;
    let lue = release_du_site_depuis(&doc)?;
    // un site d'avant le canal dev renvoie la dernière release : on la veut seulement en bêta
    anyhow::ensure!(
        (canal == CanalMaj::Dev) == (lue.tag == TAG_DEV),
        "le site n'a pas renvoyé le canal demandé"
    );
    Ok(lue)
}

/// Tag de la release du build de développement de Mistly Client (dernier `main`), refaite à
/// chaque push par son workflow `dev-build.yml`.
const TAG_DEV: &str = "dev-latest";

fn release_du_site_depuis(doc: &serde_json::Value) -> anyhow::Result<ReleaseLue> {
    let tag = doc["tag"].as_str().unwrap_or_default().to_string();
    anyhow::ensure!(!tag.is_empty(), "pas de release");
    let urls = doc["files"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(nom, f)| {
            let url = f["url"].as_str()?;
            // seulement le site ou GitHub (« https://mistly.cc.autre.com » n'est pas le site)
            (url.starts_with(&format!("{SITE}/")) || url.starts_with("https://github.com/"))
                .then(|| (nom.clone(), url.to_string()))
        })
        .collect();
    anyhow::ensure!(doc["manifest"].is_object(), "pas de {MANIFESTE}");
    // une liste d'une autre release (copie périmée sur le site) : ses jars ne seraient pas trouvés
    // (le build de développement garde son tag, sa liste a la version du build)
    let version = doc["manifest"]["version"].as_str().unwrap_or_default();
    anyhow::ensure!(
        version.is_empty() || tag == TAG_DEV || version == tag.trim_start_matches('v'),
        "{MANIFESTE} de la {version} pour la release {tag}"
    );
    Ok(ReleaseLue {
        tag,
        doc: doc["manifest"].clone(),
        urls,
    })
}

/// La dernière release, lue directement sur GitHub (le site ne répond pas).
async fn release_de_github(canal: CanalMaj) -> anyhow::Result<ReleaseLue> {
    let liste: Vec<serde_json::Value> = http::get_json(&format!(
        "https://api.github.com/repos/{DEPOT}/releases?per_page=20"
    ))
    .await?;
    let release = derniere_release_complete(&liste, canal)
        .ok_or_else(|| anyhow::anyhow!("{DEPOT} : aucune release publiée"))?;
    let tag = release["tag_name"].as_str().unwrap_or_default().to_string();
    let urls: std::collections::HashMap<String, String> = release["assets"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| {
            Some((
                a["name"].as_str()?.to_string(),
                a["browser_download_url"].as_str()?.to_string(),
            ))
        })
        .collect();
    let manifeste = urls
        .get(MANIFESTE)
        .ok_or_else(|| anyhow::anyhow!("{DEPOT} {tag} : pas de {MANIFESTE}"))?;
    let doc: serde_json::Value = http::get_json(manifeste).await?;
    Ok(ReleaseLue { tag, doc, urls })
}

/// La plus récente des releases publiées qui a déjà sa liste de jars : une release vient d'être
/// publiée et son workflow n'a pas fini d'y joindre les jars (une dizaine de minutes), la
/// précédente sert encore.
fn derniere_release_complete(
    liste: &[serde_json::Value],
    canal: CanalMaj,
) -> Option<&serde_json::Value> {
    let pre = canal != CanalMaj::Principal;
    liste
        .iter()
        .filter(|r| !r["draft"].as_bool().unwrap_or(false))
        .filter(|r| pre || !r["prerelease"].as_bool().unwrap_or(false))
        // le build de développement seulement sur son canal, et rien d'autre sur celui-là
        .filter(|r| (r["tag_name"].as_str() == Some(TAG_DEV)) == (canal == CanalMaj::Dev))
        .find(|r| {
            r["assets"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|a| a["name"].as_str() == Some(MANIFESTE))
        })
}

/// La dernière release du mod lue sur GitHub pendant cette session (None : pas encore lue, ou
/// GitHub injoignable).
static PUBLIEE: RwLock<Option<String>> = RwLock::new(None);

/// La version de Mistly Client que le launcher utilise (tag de la release : "1.0.21"), "" si
/// aucune n'a encore été lue.
pub fn version() -> String {
    index().release
}

/// La dernière version publiée sur GitHub, si elle a été lue pendant cette session.
pub fn version_publiee() -> Option<String> {
    PUBLIEE.read().unwrap().clone()
}

/// Met Mistly Client à jour tout de suite, sans attendre une partie : relit la dernière release
/// sur GitHub et télécharge le mod pour les versions de Minecraft déjà jouées avec lui, et pour la
/// plus récente. Les profils reçoivent le nouveau jar à leur prochain lancement (`preparer`).
/// Renvoie la version maintenant utilisée.
pub async fn mettre_a_jour() -> anyhow::Result<String> {
    // versions de Minecraft dont le jar est déjà sur le disque, avant la mise à jour
    let jouees: Vec<String> = index()
        .jars
        .iter()
        .filter(|j| chemin(j).is_file())
        .flat_map(|j| j.minecraft.clone())
        .collect();
    actualiser().await?;
    let mut voulues: Vec<String> = jouees.into_iter().filter(|v| existe(v)).collect();
    let plus_recente = derniere();
    if !plus_recente.is_empty() {
        voulues.push(plus_recente);
    }
    let mut faits: Vec<String> = Vec::new();
    for v in voulues {
        let Some(jar) = jar_pour(&v) else { continue };
        if faits.contains(&jar.fichier) {
            continue;
        }
        faits.push(jar.fichier.clone());
        telecharger(&v, jar.loader()).await?;
    }
    Ok(version())
}

/// Quand la release a été lue pour la dernière fois.
static DERNIERE_LECTURE: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);

/// Avant une partie : relit la release si la dernière lecture date de plus de 30 minutes (le
/// launcher peut rester ouvert des jours, une nouvelle version du mod doit quand même arriver).
/// Renvoie vrai si la liste des jars a changé.
pub async fn actualiser_si_ancien() -> bool {
    let ancienne = DERNIERE_LECTURE
        .lock()
        .unwrap()
        .is_none_or(|t| t.elapsed() > std::time::Duration::from_secs(30 * 60));
    if !ancienne {
        return false;
    }
    match tokio::time::timeout(std::time::Duration::from_secs(10), actualiser()).await {
        Ok(Ok(change)) => change,
        Ok(Err(e)) => {
            journal::info(&format!("Mistly Client : release non relue ({e:#})"));
            false
        }
        Err(_) => false,
    }
}

/// Le jar du mod pour cette version de Minecraft : celui par défaut (Fabric quand il y en a un).
fn jar_pour(version_mc: &str) -> Option<Jar> {
    index()
        .jars
        .into_iter()
        .find(|j| j.minecraft.iter().any(|m| m == version_mc))
}

/// Le jar du mod pour un profil de ce loader : le sien (Fabric, ou Forge), le jar Fabric sur
/// NeoForge (Sinytra Connector, voir `via_connecteur`), sinon celui par défaut.
fn jar_du_loader(version_mc: &str, mode: &str) -> Option<Jar> {
    let voulu = if mode == loaders::NEOFORGE {
        loaders::FABRIC
    } else {
        mode
    };
    index()
        .jars
        .into_iter()
        .find(|j| j.loader() == voulu && j.minecraft.iter().any(|m| m == version_mc))
        .or_else(|| jar_pour(version_mc))
}

/// Un jar de ce loader existe-t-il pour cette version ?
fn a_un_jar(version_mc: &str, mode: &str) -> bool {
    index()
        .jars
        .iter()
        .any(|j| j.loader() == mode && j.minecraft.iter().any(|m| m == version_mc))
}

/// Jeu rapide Forge : Mistly Client dans un dossier à part, chargé avec `--mods` (Forge de
/// launchwrapper : 1.7.10, 1.8.9, 1.12.2). Le Forge de la 1.20.1 n'a pas cette option : le mod va
/// dans le dossier `mods` du jeu, comme sur un profil.
pub fn forge_a_part(version_mc: &str) -> bool {
    a_un_jar(version_mc, loaders::FORGE) && ordre_versions(version_mc, "1.13").is_lt()
}

/// Chemin du jar sur le disque (téléchargé ou non).
fn chemin(jar: &Jar) -> PathBuf {
    jar.local
        .clone()
        .unwrap_or_else(|| dossier().join(&jar.fichier))
}

/// Le jar de cette version, téléchargé s'il ne l'est pas encore. Renvoie son chemin.
///
/// Le build de développement remplace ses jars à chaque push : une liste lue juste avant donne des
/// liens qui n'existent plus. Le téléchargement raté, la release est relue et le jar demandé à
/// nouveau, une fois.
pub async fn telecharger(version_mc: &str, mode: &str) -> anyhow::Result<PathBuf> {
    match telecharger_une_fois(version_mc, mode).await {
        Ok(chemin) => Ok(chemin),
        Err(e) => {
            let avant = index().release;
            match tokio::time::timeout(std::time::Duration::from_secs(10), actualiser()).await {
                Ok(Ok(_)) if index().release != avant => {
                    journal::info(&format!(
                        "Mistly Client : {avant} n'est plus publiée, essai avec la {}",
                        index().release
                    ));
                    telecharger_une_fois(version_mc, mode).await
                }
                _ => Err(e),
            }
        }
    }
}

async fn telecharger_une_fois(version_mc: &str, mode: &str) -> anyhow::Result<PathBuf> {
    let jar = jar_du_loader(version_mc, mode).ok_or_else(|| {
        crate::minecraft::InstallErreur::ClientIndisponible(version_mc.to_string())
    })?;
    let chemin = chemin(&jar);
    if jar.local.is_some() {
        return Ok(chemin);
    }
    // déjà téléchargé : gardé s'il est intact (même SHA-1 que celui de la release)
    if chemin.is_file() {
        let attendu = jar.sha1.clone();
        let c = chemin.clone();
        let intact = tokio::task::spawn_blocking(move || match attendu {
            Some(sha1) => download::sha1_fichier(&c).is_ok_and(|h| h.eq_ignore_ascii_case(&sha1)),
            None => true,
        })
        .await
        .unwrap_or(false);
        if intact {
            return Ok(chemin);
        }
        journal::info(&format!(
            "Mistly Client : {} ne correspond plus à la release, nouveau téléchargement",
            jar.fichier
        ));
    }
    journal::info(&format!(
        "Téléchargement de Mistly Client : {}",
        jar.fichier
    ));
    if let Err(e) = download::fichier(&jar.url, &chemin, jar.sha1.as_deref()).await {
        // le site ne répond plus : le même jar chez GitHub (même SHA-1)
        // le build de développement est sous son tag à lui, pas sous sa version (1.0.47-dev.18)
        let release = index().release;
        let tag = if release.contains("-dev.") {
            TAG_DEV
        } else {
            release.as_str()
        };
        let secours = url_github(tag, &jar.fichier);
        if jar.url == secours {
            return Err(e);
        }
        journal::info(&format!(
            "Mistly Client : {} non téléchargé sur le site ({e:#}), essai sur GitHub",
            jar.fichier
        ));
        download::fichier(&secours, &chemin, jar.sha1.as_deref()).await?;
    }
    Ok(chemin)
}

/// Un fichier d'une release du mod chez GitHub (`+` est écrit %2B dans ces liens).
fn url_github(tag: &str, fichier: &str) -> String {
    format!(
        "https://github.com/{DEPOT}/releases/download/{tag}/{}",
        fichier.replace('+', "%2B")
    )
}

/// Le jar de cette version et de ce loader s'il est déjà sur le disque.
fn jar_sur_disque(version_mc: &str, mode: &str) -> Option<Vec<u8>> {
    fs::read(chemin(&jar_du_loader(version_mc, mode)?)).ok()
}

/// Le mod existe-t-il (pour au moins une version) ?
pub fn disponible() -> bool {
    !index().jars.is_empty()
}

/// Les versions de Minecraft où Misty Client existe, de la plus ancienne à la plus récente.
pub fn versions() -> Vec<String> {
    let mut v: Vec<String> = index().jars.into_iter().flat_map(|j| j.minecraft).collect();
    v.sort_by(|a, b| ordre_versions(a, b));
    v.dedup();
    v
}

/// La version de Minecraft la plus récente où Misty Client existe ("" sans mod).
pub fn derniere() -> String {
    versions().pop().unwrap_or_default()
}

/// Misty Client existe-t-il pour cette version de Minecraft ?
pub fn existe(version_mc: &str) -> bool {
    jar_pour(version_mc).is_some()
}

/// Les versions du mod en une ligne, pour l'affichage ("1.21.11, 26.1, 26.3").
pub fn versions_texte() -> String {
    versions().join(", ")
}

/// Case « Misty Client » cochée de base dans les profils Fabric (Options → Dépannage, activé de
/// base). Vaut aussi pour le jeu rapide en Fabric.
pub fn active() -> bool {
    reglages::lire().misty_client
}

/// Misty Client voulu dans ce profil : sa case, ou le réglage par défaut s'il n'y a pas touché.
pub fn voulu(instance: &Instance) -> bool {
    instance
        .misty_client
        .unwrap_or_else(|| voulu_de_base(&instance.version_mc, &instance.loader))
}

/// Misty Client voulu sans choix du joueur : le réglage « Mistly Client en jeu », sauf sur
/// NeoForge, où il demande Sinytra Connector (un modpack NeoForge ne le reçoit que si on coche sa
/// case).
pub fn voulu_de_base(version_mc: &str, mode: &str) -> bool {
    active() && !via_connecteur(version_mc, mode)
}

/// Le mod tourne-t-il sur ce profil ? (sur une version de Minecraft où il existe, avec le loader
/// de son jar : Fabric, ou Forge pour 1.7.10, 1.8.9 et 1.12.2 ; ou NeoForge avec Sinytra
/// Connector, voir `via_connecteur`)
pub fn compatible(version_mc: &str, mode: &str) -> bool {
    a_un_jar(version_mc, mode) || via_connecteur(version_mc, mode)
}

/// Sur ce profil NeoForge, le jar Fabric du mod tourne-t-il avec Sinytra Connector (versions où
/// Connector existe pour NeoForge : `connecteur::existe`) ?
pub fn via_connecteur(version_mc: &str, mode: &str) -> bool {
    mode == loaders::NEOFORGE
        && a_un_jar(version_mc, loaders::FABRIC)
        && crate::minecraft::connecteur::existe(version_mc)
}

/// Le loader du jar de cette version (`loaders::FABRIC` ou `loaders::FORGE`) : celui que lance la
/// section « Mistly Client ». Fabric si le mod n'existe pas pour cette version.
pub fn loader(version_mc: &str) -> String {
    jar_pour(version_mc)
        .map(|j| j.loader().to_string())
        .unwrap_or_else(|| loaders::FABRIC.to_string())
}

/// Version de Java voulue par le mod sur ce profil, quand elle est plus récente que celle de
/// Mojang pour cette version (17 pour la 1.16.5). None : le Java de Mojang.
pub fn java_requis(version_mc: &str, mode: &str) -> Option<u32> {
    jar_du_loader(version_mc, mode)
        .filter(|j| j.loader() == mode)
        .and_then(|j| j.java)
}

/// Version d'un jar de Misty Client, lue dans son fabric.mod.json ("1.0.0+mc26.2"), ou dans le
/// mcmod.info d'un jar Forge (rendue sous la même forme). None : ce n'est pas Misty Client.
fn version_du_jar(contenu: impl std::io::Read + std::io::Seek) -> Option<String> {
    let mut zip = zip::ZipArchive::new(contenu).ok()?;
    if let Some(json) = json_du_zip(&mut zip, "fabric.mod.json") {
        return (json["id"].as_str() == Some("misty-client"))
            .then(|| json["version"].as_str().unwrap_or_default().to_string());
    }
    // Forge 1.20.1 : META-INF/mods.toml, modId = "mistlyclient", version = "1.0.49+mc1.20.1"
    if let Some(toml) = texte_du_zip(&mut zip, "META-INF/mods.toml") {
        let valeur = |cle: &str| {
            toml.lines().find_map(|l| {
                let (k, v) = l.split_once('=')?;
                (k.trim() == cle).then(|| v.trim().trim_matches('"').to_string())
            })
        };
        return (valeur("modId").as_deref() == Some("mistlyclient"))
            .then(|| valeur("version"))
            .flatten();
    }
    // Forge : [{"modid": "mistlyclient", "version": "1.0.28", "mcversion": "1.8.9", ...}]
    let json = json_du_zip(&mut zip, "mcmod.info")?;
    let info = json.as_array()?.first()?;
    (info["modid"].as_str() == Some("mistlyclient")).then(|| {
        format!(
            "{}+mc{}",
            info["version"].as_str().unwrap_or_default(),
            info["mcversion"].as_str().unwrap_or_default()
        )
    })
}

/// Un fichier JSON d'un jar.
fn json_du_zip<R: std::io::Read + std::io::Seek>(
    zip: &mut zip::ZipArchive<R>,
    nom: &str,
) -> Option<serde_json::Value> {
    serde_json::from_str(&texte_du_zip(zip, nom)?).ok()
}

/// Un fichier texte d'un jar.
fn texte_du_zip<R: std::io::Read + std::io::Seek>(
    zip: &mut zip::ZipArchive<R>,
    nom: &str,
) -> Option<String> {
    let mut fichier = zip.by_name(nom).ok()?;
    let mut texte = String::new();
    std::io::Read::read_to_string(&mut fichier, &mut texte).ok()?;
    Some(texte)
}

/// "1.0.0+mc26.2" → ("1.0.0", "26.2")
fn decouper(version: &str) -> (&str, &str) {
    version.split_once("+mc").unwrap_or((version, ""))
}

/// Le jar du mod pour cette version et son nom de fichier avec la version
/// ("misty-client-1.0.0+mc26.2.jar"), pour l'export d'un profil. Il doit déjà être téléchargé
/// (`telecharger`).
pub fn jar_a_exporter(version_mc: &str, mode: &str) -> Option<(String, Vec<u8>)> {
    let jar = jar_sur_disque(version_mc, mode)?;
    let version = version_du_jar(std::io::Cursor::new(&jar)).unwrap_or_default();
    let forge = jar_du_loader(version_mc, mode).is_some_and(|j| j.loader() == loaders::FORGE);
    let nom = if forge {
        "misty-client-forge"
    } else {
        "misty-client"
    };
    Some((format!("{nom}-{version}.jar"), jar))
}

/// Les jars de Misty Client d'un dossier `mods`, avec leur version : quel que soit leur nom (un
/// modpack exporté les nomme avec leur version, d'anciens launchers « misty-client.jar »).
pub fn jars_presents(mods: &Path) -> Vec<(std::path::PathBuf, String)> {
    let Ok(lecture) = fs::read_dir(mods) else {
        return Vec::new();
    };
    lecture
        .flatten()
        .map(|f| f.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("jar")))
        .filter_map(|p| {
            let version = version_du_fichier(&p)?;
            Some((p, version))
        })
        .collect()
}

/// `version_du_jar` d'un fichier, gardée en mémoire tant que sa taille et sa date ne changent pas :
/// un modpack a des centaines de jars, et chaque lancement en lisait l'index plusieurs fois.
fn version_du_fichier(chemin: &Path) -> Option<String> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    type Cache = HashMap<PathBuf, (u64, std::time::SystemTime, Option<String>)>;
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    let meta = fs::metadata(chemin).ok()?;
    let cle = (meta.len(), meta.modified().ok()?);
    let cache = CACHE.get_or_init(Default::default);
    if let Some((taille, date, version)) = cache.lock().ok()?.get(chemin) {
        if (*taille, *date) == cle {
            return version.clone();
        }
    }
    let version = version_du_jar(fs::File::open(chemin).ok()?);
    if let Ok(mut c) = cache.lock() {
        // borné : des milliers de jars au plus, tous profils confondus
        if c.len() >= 20_000 {
            c.clear();
        }
        c.insert(chemin.to_path_buf(), (cle.0, cle.1, version.clone()));
    }
    version
}

/// Les jars de Misty Client désactivés (`.jar.disabled`) d'un dossier `mods`.
fn jars_desactives(mods: &Path) -> Vec<std::path::PathBuf> {
    let Ok(lecture) = fs::read_dir(mods) else {
        return Vec::new();
    };
    lecture
        .flatten()
        .map(|f| f.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.to_ascii_lowercase().ends_with(".jar.disabled"))
        })
        .filter(|p| version_du_fichier(p).is_some())
        .collect()
}

/// Jeu rapide Fabric, ou Forge d'une version de Mistly Client (1.7.10, 1.8.9, 1.12.2) : Mistly
/// Client et le pack d'optimisation de cette version de Minecraft vont dans `<ce dossier>/mods`, que
/// le jeu charge en plus du dossier `mods` du joueur (`-Dfabric.addMods`, ou `--mods` pour Forge :
/// voir `launch::Options::mods_en_plus`). Le dossier `mods` du jeu rapide sert
/// à toutes les versions : avec ces jars dedans, deux versions ouvertes en même temps (1.20.1 et
/// 26.4) se gênaient, la partie ouverte gardant les siens (Windows ne supprime pas un fichier ouvert).
/// Pas de nom commençant par un point : Fabric ignore les chemins cachés.
pub fn dossier_a_part(version_mc: &str) -> PathBuf {
    let nom: String = version_mc
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+') {
                c
            } else {
                '_'
            }
        })
        .collect();
    paths::data_dir()
        .join("misty-client")
        .join("jeu-rapide")
        .join(nom.trim_start_matches('.'))
}

/// Retire de `mods` tous les jars de Mistly Client (actifs ou désactivés). Renvoie ceux qui sont
/// restés (ouverts par une partie en cours).
pub fn retirer_tous(mods: &Path) -> Vec<PathBuf> {
    let mut restes = Vec::new();
    let jars = jars_presents(mods)
        .into_iter()
        .map(|(p, _)| p)
        .chain(jars_desactives(mods));
    for chemin in jars {
        journal::info(&format!(
            "Mistly Client retiré du dossier mods partagé : {}",
            chemin.display()
        ));
        if let Err(e) = fs::remove_file(&chemin) {
            if chemin.exists() {
                journal::info(&format!("{} non retiré : {e}", chemin.display()));
                restes.push(chemin);
            }
        }
    }
    restes
}

/// Désactive (`.jar.disabled`) les jars du mod d'un dossier `mods`, sans les supprimer.
fn desactiver_tous(mods: &Path) {
    for (chemin, _) in jars_presents(mods) {
        let cible = desactive(&chemin);
        let _ = fs::remove_file(&cible);
        if let Err(e) = fs::rename(&chemin, &cible) {
            journal::info(&format!(
                "Misty Client non désactivé ({}) : {e}",
                chemin.display()
            ));
        }
    }
}

/// Le plus ancien Fabric Loader que demande un jar du mod (`depends.fabricloader` de son
/// `fabric.mod.json`, ">=0.15.0" → "0.15.0"). None : un jar Forge, ou qui n'en dit rien.
fn loader_min_du_jar(contenu: &[u8]) -> Option<String> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(contenu)).ok()?;
    let json = json_du_zip(&mut zip, "fabric.mod.json")?;
    let dependance = &json["depends"]["fabricloader"];
    let texte = dependance
        .as_str()
        .or_else(|| dependance.as_array()?.first()?.as_str())?;
    let version = texte.trim().strip_prefix(">=")?.trim();
    (!version.is_empty()).then(|| version.to_string())
}

/// Sur un profil Fabric dont la version de Fabric Loader est fixée (modpack), la version que
/// demande ce jar quand celle du profil est plus ancienne (le jeu ne démarrerait pas avec).
fn loader_trop_ancien(jar: &[u8], mode: &str, loader_version: Option<&str>) -> Option<String> {
    if mode != loaders::FABRIC {
        return None;
    }
    let profil = loader_version.map(str::trim).filter(|v| !v.is_empty())?;
    let min = loader_min_du_jar(jar)?;
    crate::systeme::update::comparer_versions(profil, &min)
        .is_lt()
        .then_some(min)
}

/// `x.jar` → `x.jar.disabled`
fn desactive(chemin: &Path) -> std::path::PathBuf {
    let mut nom = chemin.as_os_str().to_os_string();
    nom.push(".disabled");
    std::path::PathBuf::from(nom)
}

/// Avant de lancer le jeu : pose le mod dans `mods` (ou le met à jour) si `voulu` et que le profil
/// le supporte, sinon le désactive (`.jar.disabled`) sans le supprimer : un modpack Forge,
/// NeoForge ou Quilt le garde, et il revient tout seul si le profil repasse sur Fabric (un mod
/// d'une autre version de Minecraft empêcherait le jeu de démarrer). `notre` : le jar de cette version (téléchargé avant, voir `telecharger`) ; sans lui,
/// le jar déjà dans `mods` reste s'il est pour cette version. Les jars du mod déjà là sont
/// comparés au nôtre : les anciens (ou ceux d'une autre version de Minecraft) sont supprimés, pour
/// qu'il n'en reste jamais qu'un ; un plus récent que le nôtre (modpack exporté plus tard) est gardé.
/// `loader_version` : la version de Fabric Loader que le profil fixe (modpack), None : la plus
/// récente. Plus ancienne que celle que demande le jar, le mod est désactivé au lieu d'être posé :
/// Fabric refuserait de lancer le jeu.
pub fn preparer(
    dossier_jeu: &Path,
    version_mc: &str,
    mode: &str,
    voulu: bool,
    notre: Option<&[u8]>,
    loader_version: Option<&str>,
) {
    let mods = dossier_jeu.join("mods");
    if !(voulu && compatible(version_mc, mode)) {
        desactiver_tous(&mods);
        return;
    }
    // le Fabric Loader du profil est trop ancien pour notre jar (ou, sans lui, pour celui déjà là)
    let a_verifier = notre.map(<[u8]>::to_vec).or_else(|| {
        jars_presents(&mods)
            .into_iter()
            .find_map(|(chemin, _)| fs::read(chemin).ok())
    });
    if let Some(min) = a_verifier
        .as_deref()
        .and_then(|jar| loader_trop_ancien(jar, mode, loader_version))
    {
        journal::info(&format!(
            "Mistly Client désactivé : ce profil utilise Fabric Loader {}, le mod demande {min} ou plus récent",
            loader_version.unwrap_or_default()
        ));
        desactiver_tous(&mods);
        return;
    }
    // désactivé avant (profil incompatible, ou case décochée) : il revient, puis est comparé au nôtre
    for chemin in jars_desactives(&mods) {
        let actif = chemin.with_extension("");
        if !actif.exists() {
            let _ = fs::rename(&chemin, &actif);
        } else {
            let _ = fs::remove_file(&chemin);
        }
    }
    let presents = jars_presents(&mods);
    let Some(notre) = notre else {
        // pas de jar (téléchargement impossible) : on garde celui de cette version s'il y en a un
        for (chemin, v) in &presents {
            if !decouper(v).1.is_empty()
                && !jar_du_loader(version_mc, mode)
                    .is_some_and(|j| mc_du_nom(&j.fichier).as_deref() == Some(decouper(v).1))
            {
                let _ = fs::remove_file(chemin);
            }
        }
        return;
    };
    let version = version_du_jar(std::io::Cursor::new(notre)).unwrap_or_default();
    let (numero, mc) = decouper(&version);

    // le plus récent des jars déjà là, s'il est pour cette version de Minecraft et plus récent que le nôtre
    let garde = presents
        .iter()
        .filter(|(_, v)| {
            decouper(v).1 == mc
                && crate::systeme::update::comparer_versions(decouper(v).0, numero).is_gt()
        })
        .max_by(|a, b| {
            crate::systeme::update::comparer_versions(decouper(&a.1).0, decouper(&b.1).0)
        })
        .map(|(p, _)| p.clone());
    let chemin = garde.clone().unwrap_or_else(|| mods.join(FICHIER));
    for (autre, v) in &presents {
        if *autre != chemin {
            journal::info(&format!(
                "Ancien Misty Client retiré : {} ({v})",
                autre.display()
            ));
            let _ = fs::remove_file(autre);
        }
    }
    if garde.is_some() || fs::read(&chemin).is_ok_and(|actuel| actuel == notre) {
        return;
    }
    let ecrit = fs::create_dir_all(&mods).and_then(|_| fs::write(&chemin, notre));
    if let Err(e) = ecrit {
        journal::info(&format!(
            "Misty Client non installé dans {} : {e}",
            chemin.display()
        ));
    }
}

/// La garde-robe du jeu (Misty Client) écrit son choix dans `client.json` avec `"from": "game"` :
/// le launcher le reprend au lieu d'écrire le sien par-dessus.
pub fn reprendre_du_jeu() {
    let Ok(texte) = fs::read_to_string(paths::data_dir().join("client.json")) else {
        return;
    };
    // déjà pris en compte (ou écrit par le launcher lui-même) : le choix fait depuis dans le
    // launcher ne doit pas être remplacé par celui du jeu
    {
        let mut deja = DEJA_LU.lock().unwrap();
        if *deja == texte {
            return;
        }
        deja.clone_from(&texte);
    }
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&texte) else {
        return;
    };
    if json["from"].as_str() != Some("game") {
        return;
    }
    let choix = json["cosmetic"].as_str().unwrap_or("");
    if (choix.is_empty() || DOS.contains(&choix)) && choix != reglages::lire().cosmetique {
        reglages::modifier(|r| r.cosmetique = choix.to_string());
        journal::info(&format!(
            "Cosmétique choisi en jeu : {}",
            if choix.is_empty() { "aucun" } else { choix }
        ));
    }
    let tag = json["tag"].as_str().unwrap_or("");
    if (tag.is_empty() || TAGS.contains(&tag)) && tag != reglages::lire().tag {
        reglages::modifier(|r| r.tag = tag.to_string());
    }
    let chapeau = json["hat"].as_str().unwrap_or("");
    if (chapeau.is_empty() || CHAPEAUX.contains(&chapeau)) && chapeau != reglages::lire().chapeau {
        reglages::modifier(|r| r.chapeau = chapeau.to_string());
        journal::info(&format!(
            "Chapeau choisi en jeu : {}",
            if chapeau.is_empty() { "aucun" } else { chapeau }
        ));
    }
    // un Mistly Client plus ancien n'écrit que le dos et le chapeau
    if json.get("wings").is_some() || json.get("pet").is_some() {
        prendre_extras(&json);
    }
    let at = json["at"].as_u64().unwrap_or(0);
    let attente = json["pending"].as_bool().unwrap_or(false);
    let r = reglages::lire();
    if at != r.tenue_at || attente != r.tenue_en_attente {
        reglages::modifier(|r| {
            r.tenue_at = at;
            r.tenue_en_attente = attente;
        });
    }
}

/// Les ailes et le Minime d'une tenue (celle du jeu ou celle gardée par le site) dans les réglages.
fn prendre_extras(json: &serde_json::Value) {
    let texte = |cle: &str| json[cle].as_str().unwrap_or("").to_string();
    let ailes_id = texte("wings");
    let modele = if MODELES_AILES.contains(&ailes_id.as_str()) {
        ailes_id.clone()
    } else {
        String::new()
    };
    let ailes = !modele.is_empty() || ailes_id == AILES;
    let teinte = texte("wingsTint");
    let familier = texte("pet") == MINIME;
    let droite = texte("petSide") == "right";
    let skin = pseudo_familier(&texte("petSkin"));
    let r = reglages::lire();
    let teinte_change = TEINTES.contains(&teinte.as_str()) && teinte != r.ailes_teinte;
    if ailes != r.ailes_brume
        || (ailes && modele != r.ailes_modele)
        || teinte_change
        || familier != r.familier
        || droite != r.familier_droite
        || skin != r.familier_skin
    {
        reglages::modifier(|r| {
            r.ailes_brume = ailes;
            if ailes {
                r.ailes_modele = modele;
            }
            if teinte_change {
                // une autre couleur choisie en jeu : celles du préréglage, pas les couleurs libres
                r.ailes_teinte = teinte;
                r.ailes_membrane.clear();
                r.ailes_os.clear();
            }
            r.familier = familier;
            r.familier_droite = droite;
            r.familier_skin = skin;
        });
    }
}

/// Un pseudo Minecraft (1 à 16 lettres, chiffres ou _), sinon "".
fn pseudo_familier(nom: &str) -> String {
    let ok = (1..=16).contains(&nom.len())
        && nom.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    if ok {
        nom.to_string()
    } else {
        String::new()
    }
}

/// Le dernier `client.json` pris en compte : écrit par le launcher, ou repris du jeu une fois.
static DEJA_LU: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// Toute la tenue, comme le site Mistly et Mistly Client la nomment.
pub fn corps_tenue() -> serde_json::Value {
    let r = reglages::lire();
    let valide = |v: &str, liste: &[&str]| {
        if liste.contains(&v) {
            v.to_string()
        } else {
            String::new()
        }
    };
    let teinte = if TEINTES.contains(&r.ailes_teinte.as_str()) {
        r.ailes_teinte.as_str()
    } else {
        TEINTES[0]
    };
    serde_json::json!({
        "cosmetic": valide(&r.cosmetique, DOS),
        "hat": valide(&r.chapeau, CHAPEAUX),
        "wings": if !r.ailes_brume {
            ""
        } else {
            MODELES_AILES
                .iter()
                .find(|m| **m == r.ailes_modele)
                .copied()
                .unwrap_or(AILES)
        },
        "wingsTint": teinte,
        "pet": if r.familier { MINIME } else { "" },
        "petSide": if r.familier_droite { "right" } else { "left" },
        "petSkin": pseudo_familier(&r.familier_skin),
    })
}

/// La tenue a changé dans le launcher : le mod la voit tout de suite, le site la garde bientôt.
pub fn tenue_changee() {
    reglages::modifier(|r| r.tenue_en_attente = true);
    ecrire_lien();
    REVEIL_TENUE.notify_one();
}

static REVEIL_TENUE: tokio::sync::Notify = tokio::sync::Notify::const_new();

/// Attend la prochaine synchronisation de la tenue : au plus `max`, ou tout de suite quand elle change.
pub async fn attendre_tenue(max: std::time::Duration) {
    let _ = tokio::time::timeout(max, REVEIL_TENUE.notified()).await;
}

/// Prend la tenue gardée par le site (choisie sur un autre PC) : le launcher et le mod la portent.
fn appliquer_tenue(tenue: &serde_json::Value) {
    let texte = |cle: &str| tenue[cle].as_str().unwrap_or("").to_string();
    let dos = texte("cosmetic");
    let chapeau = texte("hat");
    reglages::modifier(|r| {
        r.cosmetique = if DOS.contains(&dos.as_str()) {
            dos
        } else {
            String::new()
        };
        r.chapeau = if CHAPEAUX.contains(&chapeau.as_str()) {
            chapeau
        } else {
            String::new()
        };
        r.tenue_at = tenue["at"].as_u64().unwrap_or(0);
        r.tenue_en_attente = false;
    });
    prendre_extras(tenue);
    ecrire_lien();
}

/// Synchronise la tenue avec le site Mistly : la sienne si elle est plus récente (choisie sur un
/// autre PC), sinon celle d'ici, si le site ne l'a pas encore. Some(true) : la tenue d'ici a
/// changé (l'interface doit la remontrer). None : pas de jeton (compte hors ligne, réseau coupé).
pub async fn synchroniser_tenue() -> Option<bool> {
    use crate::social::reseau;
    reprendre_du_jeu();
    let r = reseau::requete(|_| http::client().get(format!("{}/outfit", reseau::API)))
        .await
        .ok()??;
    if !r.status().is_success() {
        return Some(false);
    }
    let v: serde_json::Value = r.json().await.ok()?;
    let en_attente = reglages::lire().tenue_en_attente;
    let gardee = &v["outfit"];
    if !en_attente && gardee.is_object() {
        if gardee["at"].as_u64().unwrap_or(0) > reglages::lire().tenue_at {
            appliquer_tenue(gardee);
            journal::info("Tenue reprise du site Mistly (choisie sur un autre PC)");
            return Some(true);
        }
        return Some(false);
    }
    // à garder : choisie ici (ou en jeu), ou le site n'en a pas encore pour ce compte
    let corps = corps_tenue();
    let r = reseau::requete(|_| {
        http::client()
            .post(format!("{}/outfit", reseau::API))
            .json(&corps)
    })
    .await
    .ok()??;
    if r.status().is_success() {
        let v: serde_json::Value = r.json().await.ok()?;
        let at = v["outfit"]["at"].as_u64().unwrap_or(0);
        // changée pendant l'envoi : encore à garder
        let encore = corps_tenue() != corps;
        reglages::modifier(|r| {
            r.tenue_at = at;
            r.tenue_en_attente = encore;
        });
        ecrire_lien();
    }
    Some(false)
}

/// Cosmétique Misty porté dans le dos ("" : aucun).
pub fn cosmetique() -> String {
    reprendre_du_jeu();
    let c = reglages::lire().cosmetique;
    if DOS.contains(&c.as_str()) {
        c
    } else {
        String::new()
    }
}

/// Chapeau Misty porté ("" : aucun).
pub fn chapeau() -> String {
    reprendre_du_jeu();
    let c = reglages::lire().chapeau;
    if CHAPEAUX.contains(&c.as_str()) {
        c
    } else {
        String::new()
    }
}

/// Style du pseudo au-dessus de la tête ("" : classique).
pub fn tag() -> String {
    reprendre_du_jeu();
    let t = reglages::lire().tag;
    if TAGS.contains(&t.as_str()) {
        t
    } else {
        String::new()
    }
}

/// Change le style du pseudo (le mod le voit tout de suite, même en pleine partie).
pub fn equiper_tag(tag: &str) {
    let tag = if TAGS.contains(&tag) { tag } else { "" };
    if tag != reglages::lire().tag {
        reglages::modifier(|r| r.tag = tag.to_string());
    }
    ecrire_lien();
}

/// Met (ou enlève : "") le chapeau Misty.
pub fn equiper_chapeau(chapeau: &str) {
    if chapeau != reglages::lire().chapeau {
        reglages::modifier(|r| r.chapeau = chapeau.to_string());
        tenue_changee();
    }
    ecrire_lien();
}

/// Ce que le site dit des cosmétiques Mistly pour un compte.
#[derive(Clone, Debug, Default)]
pub struct Permis {
    /// Ceux que ce compte peut porter (cosmétiques pour tous, cape early player, ceux donnés
    /// depuis le tableau de bord ; aucun pour un compte banni) : les autres sont verrouillés
    pub permis: Vec<String>,
    /// Ceux que l'équipe Mistly a désactivés : ils ne sont plus proposés ni montrés
    pub desactives: Vec<String>,
}

/// Les cosmétiques Mistly de ce compte, d'après le site. None : le site n'a pas répondu.
pub async fn cosmetiques_permis(uuid: &str) -> Option<Permis> {
    let url = format!("https://mistly.cc/api/client/cosmetics/{uuid}");
    let v = crate::systeme::http::get_json::<serde_json::Value>(&url)
        .await
        .ok()?;
    let liste = |cle: &str| -> Vec<String> {
        v[cle]
            .as_array()
            .map(|l| {
                l.iter()
                    .filter_map(|c| c.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    };
    v["cosmetics"].as_array()?;
    Some(Permis {
        permis: liste("cosmetics"),
        desactives: liste("disabled"),
    })
}

/// Équipe un cosmétique Misty (ou aucun) : il est gardé d'une session à l'autre et le mod le
/// voit tout de suite, même en pleine partie.
pub fn equiper(cosmetique: &str) {
    if cosmetique != reglages::lire().cosmetique {
        reglages::modifier(|r| r.cosmetique = cosmetique.to_string());
        tenue_changee();
    }
    ecrire_lien();
}

/// Écrit `client.json` (lu par le mod) dans le dossier de Misty : toute la tenue, le tag, et
/// où en est sa synchronisation avec le site.
pub fn ecrire_lien() {
    let mut json = corps_tenue();
    let r = reglages::lire();
    json["tag"] = if TAGS.contains(&r.tag.as_str()) {
        r.tag.clone()
    } else {
        String::new()
    }
    .into();
    json["at"] = r.tenue_at.into();
    json["pending"] = r.tenue_en_attente.into();
    let contenu = json.to_string();
    let chemin = paths::data_dir().join("client.json");
    DEJA_LU.lock().unwrap().clone_from(&contenu);
    if fs::read_to_string(&chemin).is_ok_and(|actuel| actuel == contenu) {
        return;
    }
    let _ = crate::systeme::fichiers::ecrire_atomique(chemin, contenu);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_lue_sur_le_site() {
        let doc = serde_json::json!({
            "tag": "1.0.41",
            "prerelease": false,
            "manifest": { "version": "1.0.41", "jars": [] },
            "files": {
                "a.jar": { "url": "https://mistly.cc/download/client/a.jar", "size": 3 },
                "b.jar": { "url": "https://github.com/Mistly-MC/Mistly-Client/releases/download/1.0.41/b.jar" },
                // une URL ailleurs n'est jamais suivie
                "c.jar": { "url": "https://exemple.com/c.jar" },
                "d.jar": { "url": "https://mistly.cc.exemple.com/d.jar" }
            }
        });
        let r = release_du_site_depuis(&doc).unwrap();
        assert_eq!(r.tag, "1.0.41");
        assert_eq!(r.doc["version"], "1.0.41");
        assert_eq!(r.urls.len(), 2);
        assert!(r.urls["a.jar"].starts_with(SITE));
        assert!(!r.urls.contains_key("c.jar"));
        assert!(!r.urls.contains_key("d.jar"));
        // le site sans release (503) : on passe à GitHub
        assert!(release_du_site_depuis(&serde_json::json!({ "error": "unavailable" })).is_err());
    }

    #[test]
    fn jar_de_secours_chez_github() {
        assert_eq!(
            url_github("1.0.42", "misty-client-1.0.42+mc1.12.2.jar"),
            "https://github.com/Mistly-MC/Mistly-Client/releases/download/1.0.42/misty-client-1.0.42%2Bmc1.12.2.jar"
        );
    }

    #[test]
    fn release_sans_ses_jars_sautee() {
        let liste = vec![
            // le build de développement : seulement sur son canal
            serde_json::json!({ "tag_name": "dev-latest", "prerelease": true,
                "assets": [{ "name": "misty-client.json" }] }),
            // publiée à l'instant : son workflow n'a pas encore joint les jars
            serde_json::json!({ "tag_name": "1.0.43", "assets": [] }),
            serde_json::json!({ "tag_name": "1.0.43-beta.1", "prerelease": true,
                "assets": [{ "name": "misty-client.json" }] }),
            serde_json::json!({ "tag_name": "1.0.42", "assets": [{ "name": "misty-client.json" }] }),
        ];
        assert_eq!(
            derniere_release_complete(&liste, CanalMaj::Principal).unwrap()["tag_name"],
            "1.0.42"
        );
        assert_eq!(
            derniere_release_complete(&liste, CanalMaj::Beta).unwrap()["tag_name"],
            "1.0.43-beta.1"
        );
        assert_eq!(
            derniere_release_complete(&liste, CanalMaj::Dev).unwrap()["tag_name"],
            "dev-latest"
        );
        assert!(derniere_release_complete(&liste[1..2], CanalMaj::Principal).is_none());
    }

    /// Un faux jar de Misty Client (juste son fabric.mod.json).
    fn faux_jar(version: &str) -> Vec<u8> {
        use std::io::Write;
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        zip.start_file("fabric.mod.json", zip::write::SimpleFileOptions::default())
            .unwrap();
        write!(zip, r#"{{"id": "misty-client", "version": "{version}"}}"#).unwrap();
        zip.finish().unwrap().into_inner()
    }

    /// Une liste de jars comme celle d'une release : 26.1.2 tourne aussi sur 26.1 et 26.1.1, la
    /// 1.16.5 sur Java 17, la 1.8.9 avec Forge.
    fn index_test() {
        let jar = |fichier: &str, mc: &[&str]| Jar {
            fichier: fichier.into(),
            minecraft: mc.iter().map(|m| m.to_string()).collect(),
            url: String::new(),
            sha1: None,
            loader: String::new(),
            java: None,
            local: None,
        };
        *INDEX.write().unwrap() = Some(Index {
            release: "test".into(),
            jars: vec![
                jar("misty-client-1.0.0+mc26.3.jar", &["26.3"]),
                jar(
                    "misty-client-1.0.0+mc26.1.2.jar",
                    &["26.1", "26.1.1", "26.1.2"],
                ),
                jar("misty-client-1.0.0+mc1.21.11.jar", &["1.21.11"]),
                Jar {
                    java: Some(17),
                    loader: loaders::FABRIC.into(),
                    ..jar("misty-client-1.0.0+mc1.16.5.jar", &["1.16.5"])
                },
                Jar {
                    loader: loaders::FORGE.into(),
                    ..jar("misty-client-1.0.0+mc1.8.9.jar", &["1.8.9"])
                },
            ],
        });
    }

    #[test]
    fn profils_compatibles() {
        index_test();
        assert_eq!(
            versions(),
            ["1.8.9", "1.16.5", "1.21.11", "26.1", "26.1.1", "26.1.2", "26.3"]
        );
        assert_eq!(derniere(), "26.3");
        for mc in versions().into_iter().filter(|m| m != "1.8.9") {
            assert!(compatible(&mc, loaders::FABRIC));
            assert!(!compatible(&mc, loaders::VANILLA));
            assert!(!compatible(&mc, loaders::FORGE));
            assert_eq!(loader(&mc), loaders::FABRIC);
        }
        // Forge : seulement dans un profil Forge, et la section Mistly Client le lance avec Forge
        assert!(compatible("1.8.9", loaders::FORGE));
        assert!(!compatible("1.8.9", loaders::FABRIC));
        assert_eq!(loader("1.8.9"), loaders::FORGE);
        // la 1.16.5 demande Java 17, les autres le Java de Mojang
        assert_eq!(java_requis("1.16.5", loaders::FABRIC), Some(17));
        assert_eq!(java_requis("1.16.5", loaders::VANILLA), None);
        assert_eq!(java_requis("26.3", loaders::FABRIC), None);
        assert!(!compatible("0.0.1", loaders::FABRIC));
        assert_eq!(
            jar_pour("26.1.1").unwrap().fichier,
            "misty-client-1.0.0+mc26.1.2.jar"
        );
    }

    #[test]
    fn tenue_partagee_avec_le_jeu() {
        let d = std::env::temp_dir().join(format!("misty-tenue-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        {
            let _garde = crate::systeme::contexte::pour_test(&d);
            std::fs::create_dir_all(&d).unwrap();
            equiper(CAPE);
            equiper_chapeau(CLOUDLY);
            let lien: serde_json::Value =
                serde_json::from_str(&fs::read_to_string(d.join("client.json")).unwrap()).unwrap();
            assert_eq!(lien["cosmetic"], CAPE);
            assert_eq!(lien["hat"], CLOUDLY);
            assert_eq!(lien["pending"], true);

            // la garde-robe du jeu change toute la tenue
            fs::write(
                d.join("client.json"),
                r#"{"cosmetic":"","hat":"witch_hat","wings":"mist_wings","wingsTint":"jade","pet":"minime","petSide":"right","petSkin":"Notch","at":5,"pending":true,"from":"game"}"#,
            )
            .unwrap();
            assert_eq!(chapeau(), CHAPEAU_SORCIERE);
            assert_eq!(cosmetique(), "");
            let r = reglages::lire();
            assert!(r.ailes_brume && r.familier && r.familier_droite);
            assert_eq!(
                (r.ailes_teinte.as_str(), r.familier_skin.as_str()),
                ("jade", "Notch")
            );

            // puis le launcher : son choix reste, même si le jeu a écrit en dernier
            equiper_chapeau(BONNET_NOEL);
            assert_eq!(chapeau(), BONNET_NOEL);
            let corps = corps_tenue();
            assert_eq!(corps["hat"], BONNET_NOEL);
            assert_eq!(corps["wings"], AILES);
            assert_eq!(corps["pet"], MINIME);

            // les cornes et les ailes de démon choisies en jeu sont gardées et renvoyées telles quelles
            fs::write(
                d.join("client.json"),
                r#"{"cosmetic":"","hat":"demon_horns","wings":"demon_wings","wingsTint":"","pet":"","at":6,"pending":true,"from":"game"}"#,
            )
            .unwrap();
            assert_eq!(chapeau(), CORNES_DEMON);
            let r = reglages::lire();
            assert!(r.ailes_brume && r.ailes_modele == AILES_DEMON);
            let corps = corps_tenue();
            assert_eq!(corps["hat"], CORNES_DEMON);
            assert_eq!(corps["wings"], AILES_DEMON);

            // de même pour l'auréole et les ailes d'ange
            fs::write(
                d.join("client.json"),
                r#"{"cosmetic":"","hat":"halo","wings":"angel_wings","wingsTint":"","pet":"","at":7,"pending":true,"from":"game"}"#,
            )
            .unwrap();
            assert_eq!(chapeau(), AUREOLE);
            assert_eq!(reglages::lire().ailes_modele, AILES_ANGE);
            let corps = corps_tenue();
            assert_eq!(corps["hat"], AUREOLE);
            assert_eq!(corps["wings"], AILES_ANGE);
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn noms_et_versions_du_mod() {
        assert_eq!(
            mc_du_nom("misty-client-1.0.2+mc26.1.2.jar").as_deref(),
            Some("26.1.2")
        );
        assert_eq!(mc_du_nom("misty-client-1.0.2+mc26.1.2-sources.jar"), None);
        assert_eq!(mc_du_nom("autre.jar"), None);
        let toml = "mod.version = \"1\"\n[\"26.1.2\"]\nmod.mc_releases = [\"26.1\", \"26.1.2\"]\n[\"26.3\"]\nmod.mc_releases = [\"26.3\"]\n";
        let r = mc_releases(toml);
        assert_eq!(r["26.1.2"], ["26.1", "26.1.2"]);
        assert_eq!(r["26.3"], ["26.3"]);
        let j = mc_java("[\"1.16.5\"]\nmod.java = 17\n[\"26.3\"]\nmod.mc_releases = [\"26.3\"]\n");
        assert_eq!(j.get("1.16.5"), Some(&17));
        assert_eq!(j.get("26.3"), None);
    }

    /// Un jar Forge du mod se reconnaît à son mcmod.info, avec la même forme de version.
    #[test]
    fn version_d_un_jar_forge() {
        use std::io::Write;
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        zip.start_file("mcmod.info", zip::write::SimpleFileOptions::default())
            .unwrap();
        write!(
            zip,
            r#"[{{"modid": "mistlyclient", "version": "1.0.28", "mcversion": "1.8.9"}}]"#
        )
        .unwrap();
        let jar = zip.finish().unwrap().into_inner();
        assert_eq!(
            version_du_jar(std::io::Cursor::new(jar)).as_deref(),
            Some("1.0.28+mc1.8.9")
        );
    }

    /// Le jar Forge 1.20.1 se reconnaît à son META-INF/mods.toml.
    #[test]
    fn version_d_un_jar_forge_mods_toml() {
        use std::io::Write;
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        zip.start_file(
            "META-INF/mods.toml",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        write!(
            zip,
            "modLoader = \"javafml\"\n[[mods]]\nmodId = \"mistlyclient\"\nversion = \"1.0.49+mc1.20.1\"\n"
        )
        .unwrap();
        let jar = zip.finish().unwrap().into_inner();
        assert_eq!(
            version_du_jar(std::io::Cursor::new(jar)).as_deref(),
            Some("1.0.49+mc1.20.1")
        );
        // le nom du jar Forge donne aussi sa version de Minecraft
        assert_eq!(
            mc_du_nom("misty-client-forge-1.0.49+mc1.20.1.jar").as_deref(),
            Some("1.20.1")
        );
    }

    /// Développement : les jars compilés du clone Mistly-Client à côté du launcher (s'il est compilé).
    #[test]
    fn jars_locaux() {
        let racine = Path::new("../../../Mistly-Client");
        if !racine.join("versions").is_dir() {
            return;
        }
        let index = index_local(racine);
        if index.jars.is_empty() {
            return;
        }
        let j = index
            .jars
            .iter()
            .find(|j| j.fichier.contains("+mc26.1.2"))
            .expect("jar 26.1.2");
        assert!(j.minecraft.iter().any(|m| m == "26.1"), "{:?}", j.minecraft);
        assert!(j.local.as_ref().is_some_and(|p| p.is_file()));
    }

    /// Le site donne la liste d'une autre release (copie périmée) : refusée, GitHub prend le relais.
    #[test]
    fn liste_perimee_du_site_refusee() {
        let doc = |version: &str| serde_json::json!({ "tag": "1.0.44", "manifest": { "version": version, "jars": [] }, "files": {} });
        assert!(release_du_site_depuis(&doc("1.0.41")).is_err());
        assert!(release_du_site_depuis(&doc("1.0.44")).is_ok());
    }

    /// Les anciens jars du mod (autre nom, autre version de Minecraft) sont retirés, un seul reste.
    #[test]
    fn un_seul_jar_du_mod() {
        index_test();
        let mc = "26.3";
        let notre = faux_jar("1.0.0+mc26.3");
        let dossier = std::env::temp_dir().join(format!("misty-test-mods-{}", std::process::id()));
        let mods = dossier.join("mods");
        let _ = fs::remove_dir_all(&dossier);
        fs::create_dir_all(&mods).unwrap();
        fs::write(
            mods.join("misty-client-0.0.1+mc26.3.jar"),
            faux_jar("0.0.1+mc26.3"),
        )
        .unwrap();
        fs::write(mods.join("ancien.jar"), faux_jar("9.9.9+mc0.0")).unwrap();
        fs::write(mods.join("autre-mod.jar"), b"pas un zip").unwrap();
        preparer(&dossier, mc, loaders::FABRIC, true, Some(&notre), None);
        let restants = jars_presents(&mods);
        assert_eq!(restants.len(), 1, "{restants:?}");
        assert_eq!(restants[0].0, mods.join(FICHIER));
        assert!(mods.join("autre-mod.jar").exists());
        // téléchargement impossible : celui de cette version reste, celui d'une autre version part
        fs::write(mods.join("vieux.jar"), faux_jar("0.0.1+mc26.1.2")).unwrap();
        preparer(&dossier, mc, loaders::FABRIC, true, None, None);
        let restants = jars_presents(&mods);
        assert_eq!(restants.len(), 1, "{restants:?}");
        assert_eq!(restants[0].0, mods.join(FICHIER));
        // décoché : plus aucun actif, mais gardé désactivé
        preparer(&dossier, mc, loaders::FABRIC, false, Some(&notre), None);
        assert!(jars_presents(&mods).is_empty());
        assert!(mods.join(format!("{FICHIER}.disabled")).exists());
        // profil Forge (modpack) : toujours là, désactivé
        preparer(&dossier, mc, loaders::FORGE, true, Some(&notre), None);
        assert!(mods.join(format!("{FICHIER}.disabled")).exists());
        // de nouveau sur Fabric : il revient
        preparer(&dossier, mc, loaders::FABRIC, true, Some(&notre), None);
        assert_eq!(jars_presents(&mods).len(), 1);
        assert!(!mods.join(format!("{FICHIER}.disabled")).exists());
        // un plus récent que le nôtre est gardé
        fs::write(mods.join("recent.jar"), faux_jar("99.0.0+mc26.3")).unwrap();
        preparer(&dossier, mc, loaders::FABRIC, true, Some(&notre), None);
        let restants = jars_presents(&mods);
        assert_eq!(restants.len(), 1);
        assert_eq!(restants[0].0, mods.join("recent.jar"));
        let _ = fs::remove_dir_all(&dossier);
    }

    /// Un modpack qui fixe un Fabric Loader plus ancien que celui que demande le jar : le mod est
    /// désactivé (le jeu démarre sans lui) au lieu d'être posé ; assez récent, il est posé.
    #[test]
    fn loader_du_profil_trop_ancien() {
        use std::io::Write;
        index_test();
        let mc = "26.3";
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        zip.start_file("fabric.mod.json", zip::write::SimpleFileOptions::default())
            .unwrap();
        write!(
            zip,
            r#"{{"id": "misty-client", "version": "1.0.0+mc26.3", "depends": {{"fabricloader": ">=0.15.11"}}}}"#
        )
        .unwrap();
        let notre = zip.finish().unwrap().into_inner();
        assert_eq!(loader_min_du_jar(&notre).as_deref(), Some("0.15.11"));
        assert_eq!(loader_min_du_jar(&faux_jar("1.0.0+mc26.3")), None);

        let dossier =
            std::env::temp_dir().join(format!("misty-test-loader-{}", std::process::id()));
        let mods = dossier.join("mods");
        let _ = fs::remove_dir_all(&dossier);
        fs::create_dir_all(&mods).unwrap();
        // 0.15.10 < 0.15.11 : pas posé
        preparer(
            &dossier,
            mc,
            loaders::FABRIC,
            true,
            Some(&notre),
            Some("0.15.10"),
        );
        assert!(jars_presents(&mods).is_empty());
        // assez récent, ou la version la plus récente (None) : posé
        preparer(
            &dossier,
            mc,
            loaders::FABRIC,
            true,
            Some(&notre),
            Some("0.15.11"),
        );
        assert_eq!(jars_presents(&mods).len(), 1);
        preparer(&dossier, mc, loaders::FABRIC, true, Some(&notre), None);
        assert_eq!(jars_presents(&mods).len(), 1);
        // déjà là, puis le modpack repasse sur un loader trop ancien (sans téléchargement) : désactivé
        preparer(&dossier, mc, loaders::FABRIC, true, None, Some("0.14.21"));
        assert!(jars_presents(&mods).is_empty());
        assert!(mods.join(format!("{FICHIER}.disabled")).exists());
        let _ = fs::remove_dir_all(&dossier);
    }

    /// La dernière release de Misty-Client sur GitHub a bien sa liste de jars (Internet).
    #[tokio::test]
    #[ignore]
    async fn release_github() {
        if dossier_dev().is_some() {
            return;
        }
        actualiser().await.unwrap();
        assert!(disponible());
        let mc = derniere();
        let chemin = telecharger(&mc, &loader(&mc)).await.unwrap();
        assert!(version_du_jar(fs::File::open(chemin).unwrap()).is_some());
        // les jars Forge et ceux qui demandent un Java plus récent sont lus aussi
        if let Some(forge) = index()
            .jars
            .into_iter()
            .find(|j| j.loader() == loaders::FORGE)
        {
            let mc = forge.minecraft[0].clone();
            assert!(compatible(&mc, loaders::FORGE));
            let chemin = telecharger(&mc, loaders::FORGE).await.unwrap();
            let version = version_du_jar(fs::File::open(chemin).unwrap()).unwrap();
            assert_eq!(decouper(&version).1, mc);
        }
        if let Some(recent) = index().jars.into_iter().find(|j| j.java.is_some()) {
            assert_eq!(
                java_requis(&recent.minecraft[0], loaders::FABRIC),
                recent.java
            );
        }
    }

    /// La cape du mod est celle que le launcher dessine dans l'onglet Skin : mêmes pixels.
    #[test]
    fn cape_du_mod_identique() {
        let mod_ = image::load_from_memory(include_bytes!(
            "../../../../misty-client/src/main/resources/assets/misty/textures/cape/misty.png"
        ))
        .unwrap()
        .to_rgba8();
        let launcher = image::load_from_memory(crate::media::skins::texture_misty())
            .unwrap()
            .to_rgba8();
        assert!(mod_ == launcher, "misty-client : textures/cape/misty.png n'est plus la texture de skins::texture_misty()");
    }
}
