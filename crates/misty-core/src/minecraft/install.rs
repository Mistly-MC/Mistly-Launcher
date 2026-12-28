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
//! Installation d'une version : JSON, jar du jeu, bibliothèques, natives, assets, Java.

use super::version::{self, FichierLib};
use super::{java, FileProgress, McDirs};
use crate::{systeme::download, systeme::http};
use futures::StreamExt;
use serde::Deserialize;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use tokio::sync::Mutex;

const MANIFEST_URL: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
const RESSOURCES_URL: &str = "https://resources.download.minecraft.net/";

#[derive(Deserialize, Clone)]
pub struct VersionManifest {
    pub id: String,
    #[serde(rename = "type")]
    pub type_: String,
    pub url: String,
    #[serde(default)]
    pub sha1: String,
    /// Date de sortie (« 2024-06-13T08:24:03+00:00 »)
    #[serde(default, rename = "releaseTime")]
    pub release_time: String,
}

#[derive(Deserialize)]
struct Manifest {
    versions: Vec<VersionManifest>,
}

/// Manifeste des versions de Mojang (gardé en mémoire après le premier chargement).
pub async fn manifeste() -> anyhow::Result<Vec<VersionManifest>> {
    static CACHE: Mutex<Option<Vec<VersionManifest>>> = Mutex::const_new(None);
    let mut cache = CACHE.lock().await;
    if let Some(v) = cache.as_ref() {
        return Ok(v.clone());
    }
    let m: Manifest = http::get_json(MANIFEST_URL).await?;
    *cache = Some(m.versions.clone());
    Ok(m.versions)
}

/// Versions des listes déroulantes (nouveau profil, nouveau pack) : les releases. Snapshots, bêtas et
/// alphas restent dans la fenêtre de choix de version, qui a ses propres filtres.
pub async fn versions_proposees() -> anyhow::Result<Vec<String>> {
    Ok(manifeste()
        .await?
        .into_iter()
        .filter(|v| v.type_ == "release")
        .map(|v| v.id)
        .collect())
}

/// Une version prête à être lancée.
pub struct VersionInstallee {
    pub id: String,
    pub json: Value,
    pub jar: PathBuf,
    pub java: PathBuf,
    /// Version de ce Java : celle que demande le jeu, ou la plus récente dont Mistly Client a
    /// besoin (17 au lieu de 8, de la 1.14.4 à la 1.16.5).
    pub java_majeure: u32,
    pub assets_index: String,
    /// Dossier des assets tel que l'attend le jeu (virtuel pour les très vieilles versions).
    pub game_assets: PathBuf,
    pub map_to_resources: bool,
    pub logging: Option<(String, PathBuf)>,
}

/// Télécharge le JSON d'une version vanilla s'il n'est pas déjà là, ou s'il a changé chez Mojang.
///
/// Mojang corrige parfois une version déjà sortie en changeant ses bibliothèques dans son JSON
/// (faille de sécurité dans une bibliothèque, par exemple) : le manifeste donne alors une autre
/// empreinte SHA-1. Un JSON déjà téléchargé est donc comparé au manifeste à chaque lancement, et
/// remplacé s'il ne correspond plus ; les nouvelles bibliothèques se téléchargent ensuite comme
/// les autres. Sans Internet, ou pour une version absente du manifeste (mod loaders), le JSON
/// local est gardé.
pub async fn assurer_json(dirs: &McDirs, id: &str) -> anyhow::Result<()> {
    let chemin = dirs.version_json(id);
    if chemin.exists() {
        // le jeu est déjà là : une connexion lente ne doit pas retarder le lancement
        let Ok(Ok(versions)) =
            tokio::time::timeout(std::time::Duration::from_secs(3), manifeste()).await
        else {
            return Ok(());
        };
        let Some(v) = versions.into_iter().find(|v| v.id == id) else {
            return Ok(());
        };
        if json_a_jour(&chemin, &v.sha1) {
            return Ok(());
        }
        crate::systeme::journal::info(&format!(
            "Le JSON de {id} a changé chez Mojang : nouveau téléchargement"
        ));
        return download::fichier(&v.url, &chemin, Some(&v.sha1)).await;
    }
    let Some(v) = manifeste().await?.into_iter().find(|v| v.id == id) else {
        anyhow::bail!(crate::minecraft::InstallErreur::VersionInconnue(
            id.to_string()
        ));
    };
    download::fichier(&v.url, &chemin, Some(&v.sha1)).await
}

/// Le JSON local correspond-il à l'empreinte du manifeste ? (Sans empreinte connue : oui.)
fn json_a_jour(chemin: &Path, sha1_attendu: &str) -> bool {
    sha1_attendu.is_empty()
        || download::sha1_fichier(chemin).is_ok_and(|h| h.eq_ignore_ascii_case(sha1_attendu))
}

/// Installe tout ce qu'il faut pour lancer `id` (déjà présent : vérification rapide).
/// Étapes de `installer`, dans l'ordre de l'écran « Launching » : Java, version du jeu (jar),
/// bibliothèques, sons et textures, puis (menés par le launcher) Mistly Client, le pack
/// d'optimisation et le lancement.
pub const ETAPE_JAVA: u8 = 1;
pub const ETAPE_VERSION: u8 = 2;
pub const ETAPE_BIBLIOTHEQUES: u8 = 3;
pub const ETAPE_ASSETS: u8 = 4;
pub const ETAPE_CLIENT: u8 = 5;
pub const ETAPE_OPTIMISATION: u8 = 6;
pub const ETAPE_LANCEMENT: u8 = 7;
static ETAPE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// L'étape en cours de la dernière installation (voir `ETAPE_JAVA`…), 0 avant la première.
pub fn etape() -> u8 {
    ETAPE.load(Ordering::Relaxed)
}

/// Une installation commence : le loader et le JSON de la version comptent dans « version du jeu ».
pub fn commencer() {
    ETAPE.store(ETAPE_VERSION, Ordering::Relaxed);
}

/// Le launcher passe à une étape d'après l'installation (`ETAPE_CLIENT`…) : un téléchargement
/// suivi ensuite (Java pour Mistly Client) ne fait pas revenir l'écran en arrière.
pub fn passer_a(etape: u8) {
    ETAPE.store(etape, Ordering::Relaxed);
}

pub async fn installer(
    dirs: &McDirs,
    id: &str,
    progression: FileProgress,
) -> Result<VersionInstallee, crate::minecraft::InstallErreur> {
    // JSON de la version et de ses parents
    let mut courant = id.to_string();
    loop {
        assurer_json(dirs, &courant).await?;
        let json = version::lire(dirs, &courant)?;
        match json.get("inheritsFrom").and_then(Value::as_str) {
            Some(parent) => courant = parent.to_string(),
            None => break,
        }
    }
    let json = version::fusionner(dirs, id)?;
    let vanilla = version::id_vanilla(&json);

    // Java d'abord (première étape de l'écran « Launching »)
    ETAPE.store(ETAPE_JAVA, Ordering::Relaxed);
    let (composant, majeure) = version::java_requis(&json);
    let intel = version::macos_intel(&json);
    let java = java::assurer_pour(dirs, &composant, majeure, intel, &progression).await?;

    ETAPE.store(ETAPE_VERSION, Ordering::Relaxed);
    let mut fichiers: Vec<Tache> = Vec::new();

    // Jar du jeu : celui de la version vanilla
    let jar_vanilla = dirs.version_jar(&vanilla);
    if let Some(client) = json.get("downloads").and_then(|d| d.get("client")) {
        if let Some(url) = client.get("url").and_then(Value::as_str) {
            fichiers.push(Tache {
                chemin: jar_vanilla.clone(),
                url: url.to_string(),
                sha1: client
                    .get("sha1")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                taille: client.get("size").and_then(Value::as_u64),
            });
        }
    }

    // Bibliothèques (après le jar et la configuration des logs)
    let libs = version::bibliotheques(dirs, &json);
    let mut bibliotheques: Vec<Tache> = Vec::new();
    for lib in &libs {
        match &lib.url {
            Some(url) => bibliotheques.push(Tache {
                chemin: lib.chemin.clone(),
                url: url.clone(),
                sha1: lib.sha1.clone(),
                taille: lib.taille,
            }),
            None if !lib.chemin.exists() => {
                return Err(crate::minecraft::InstallErreur::BibliothequeManquante(
                    lib.chemin.clone(),
                ));
            }
            None => {}
        }
    }

    // Configuration des logs (corrige aussi la faille Log4Shell)
    let mut logging = None;
    if let Some(client) = json.get("logging").and_then(|l| l.get("client")) {
        let fichier = &client["file"];
        if let (Some(idf), Some(url), Some(arg)) = (
            fichier["id"].as_str(),
            fichier["url"].as_str(),
            client["argument"].as_str(),
        ) {
            let chemin = dirs.assets().join("log_configs").join(idf);
            fichiers.push(Tache {
                chemin: chemin.clone(),
                url: url.to_string(),
                sha1: fichier["sha1"].as_str().map(str::to_string),
                taille: None,
            });
            logging = Some((arg.to_string(), chemin));
        }
    }

    telecharger_tout(fichiers, &progression).await?;
    ETAPE.store(ETAPE_BIBLIOTHEQUES, Ordering::Relaxed);
    telecharger_tout(bibliotheques, &progression).await?;

    // Assets (sons et textures)
    ETAPE.store(ETAPE_ASSETS, Ordering::Relaxed);
    let (assets_index, game_assets, map_to_resources) =
        installer_assets(dirs, &json, &progression).await?;
    // la suite (Mistly Client, pack d'optimisation, lancement) est menée par le launcher
    ETAPE.store(ETAPE_CLIENT, Ordering::Relaxed);

    // Jar à mettre dans le classpath : versions/<id>/<id>.jar (copie du jar vanilla pour les loaders,
    // Forge 1.17+ s'attend à ce nom), ou celui indiqué par "jar" (anciens Forge)
    let jar = match json.get("jar").and_then(Value::as_str) {
        Some(j) => dirs.version_jar(j),
        None => {
            let propre = dirs.version_jar(id);
            if propre != jar_vanilla && !propre.exists() && jar_vanilla.exists() {
                if let Some(parent) = propre.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::copy(&jar_vanilla, &propre)?;
            }
            if propre.exists() {
                propre
            } else {
                jar_vanilla
            }
        }
    };

    Ok(VersionInstallee {
        id: id.to_string(),
        json,
        jar,
        java,
        java_majeure: majeure,
        assets_index,
        game_assets,
        map_to_resources,
        logging,
    })
}

/// Extrait les bibliothèques natives (DLL, .so) dans `dossier`.
pub fn extraire_natives(libs: &[FichierLib], dossier: &Path) -> anyhow::Result<()> {
    std::fs::create_dir_all(dossier)?;
    for lib in libs.iter().filter(|l| l.natif) {
        let Ok(f) = std::fs::File::open(&lib.chemin) else {
            continue;
        };
        let Ok(mut zip) = zip::ZipArchive::new(f) else {
            continue;
        };
        for i in 0..zip.len() {
            let mut entree = zip.by_index(i)?;
            // chemin nettoyé par zip (pas de "..", ni de chemin absolu, ni de "\\" sous Windows) :
            // un jar ne peut rien écrire hors du dossier des natives
            let Some(relatif) = entree.enclosed_name() else {
                continue;
            };
            let nom = relatif.to_string_lossy().replace('\\', "/");
            if entree.is_dir()
                || nom.starts_with("META-INF")
                || lib.exclure.iter().any(|e| nom.starts_with(e.as_str()))
            {
                continue;
            }
            let destination = if lib.natif_seul {
                // Ancien format : les fichiers sont à la racine du jar
                dossier.join(&relatif)
            } else {
                // Nouveau format : seulement les natives (DLL, .so), rangées par architecture ("windows/x64/...") → on aplatit
                let n = nom.to_lowercase();
                let autre_arch = if cfg!(target_arch = "x86_64") {
                    n.contains("/arm64/") || n.contains("/x86/")
                } else {
                    // Mac à puce Apple : LWJGL range ses natives Intel dans « macos/x64/ »
                    cfg!(target_arch = "aarch64") && (n.contains("/x64/") || n.contains("/x86/"))
                };
                if !n.ends_with(super::EXTENSION_NATIVE) || autre_arch {
                    continue;
                }
                let Some(fichier) = relatif.file_name() else {
                    continue;
                };
                dossier.join(fichier)
            };
            if let Some(parent) = destination.parent() {
                std::fs::create_dir_all(parent)?;
            }
            // DLL déjà utilisée (jeu ouvert) : on garde l'existante
            if let Ok(mut sortie) = std::fs::File::create(&destination) {
                std::io::copy(&mut entree, &mut sortie)?;
            }
        }
    }
    Ok(())
}

// ───────────────────────── Assets ─────────────────────────

async fn installer_assets(
    dirs: &McDirs,
    json: &Value,
    progression: &FileProgress,
) -> anyhow::Result<(String, PathBuf, bool)> {
    let Some(index) = json.get("assetIndex") else {
        return Ok(("legacy".into(), dirs.assets(), false));
    };
    let id = index["id"].as_str().unwrap_or("legacy").to_string();
    let chemin_index = dirs.assets().join("indexes").join(format!("{id}.json"));
    // Mojang corrige parfois l'index d'une version déjà sortie, sous le même nom : un index déjà là
    // est comparé à l'empreinte, sinon de nouveaux sons et textures manquaient en jeu
    let present = chemin_index.exists();
    if !present || !json_a_jour(&chemin_index, index["sha1"].as_str().unwrap_or_default()) {
        if let Some(url) = index["url"].as_str() {
            let recu = download::fichier(url, &chemin_index, index["sha1"].as_str()).await;
            match recu {
                // sans Internet, l'index d'avant sert encore
                Err(e) if present && chemin_index.exists() => crate::systeme::journal::info(
                    &format!("Index des sons et textures non mis à jour ({e:#})"),
                ),
                r => r?,
            }
        }
    }
    let contenu: Value = serde_json::from_str(&std::fs::read_to_string(&chemin_index)?)?;
    let virtuel = contenu
        .get("virtual")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let map_to_resources = contenu
        .get("map_to_resources")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let objets = contenu
        .get("objects")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let mut taches = Vec::new();
    for objet in objets.values() {
        let Some(hash) = objet["hash"].as_str() else {
            continue;
        };
        let Some(prefixe) = hash.get(..2) else {
            continue;
        };
        taches.push(Tache {
            chemin: dirs.assets().join("objects").join(prefixe).join(hash),
            url: format!("{RESSOURCES_URL}{prefixe}/{hash}"),
            sha1: Some(hash.to_string()),
            taille: objet["size"].as_u64(),
        });
    }
    telecharger_tout(taches, progression).await?;

    // Très vieilles versions : les assets sont attendus sous leur vrai nom
    let mut game_assets = dirs.assets();
    if virtuel || map_to_resources {
        let dossier = dirs.assets().join("virtual").join(&id);
        for (nom, objet) in &objets {
            let Some(hash) = objet["hash"].as_str() else {
                continue;
            };
            let destination = dossier.join(nom);
            if !destination.exists() {
                if let Some(parent) = destination.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                let _ = std::fs::copy(
                    dirs.assets().join("objects").join(&hash[..2]).join(hash),
                    &destination,
                );
            }
        }
        game_assets = dossier;
    }
    Ok((id, game_assets, map_to_resources))
}

/// Copie les assets dans <jeu>/resources (versions d'avant 1.6).
pub fn copier_resources(assets_virtuels: &Path, dossier_jeu: &Path) {
    fn copier(source: &Path, destination: &Path) {
        let Ok(entrees) = std::fs::read_dir(source) else {
            return;
        };
        for e in entrees.flatten() {
            let cible = destination.join(e.file_name());
            if e.path().is_dir() {
                copier(&e.path(), &cible);
            } else if !cible.exists() {
                let _ = std::fs::create_dir_all(destination);
                let _ = std::fs::copy(e.path(), &cible);
            }
        }
    }
    copier(assets_virtuels, &dossier_jeu.join("resources"));
}

// ───────────────────────── Téléchargements en parallèle ─────────────────────────

pub struct Tache {
    pub chemin: PathBuf,
    pub url: String,
    pub sha1: Option<String>,
    pub taille: Option<u64>,
}

/// Fichier déjà présent et de la bonne taille ?
fn deja_la(t: &Tache) -> bool {
    match std::fs::metadata(&t.chemin) {
        Ok(m) => t.taille.is_none_or(|taille| m.len() == taille),
        Err(_) => false,
    }
}

/// Les fichiers manquants, chacun une seule fois : le même son a souvent plusieurs noms dans l'index
/// et un loader redemande des bibliothèques du jeu. Deux téléchargements du même fichier en même
/// temps écrivaient dans le même `.part`, et l'un des deux échouait.
fn a_telecharger(taches: Vec<Tache>) -> Vec<Tache> {
    let mut vus = std::collections::HashSet::new();
    taches
        .into_iter()
        .filter(|t| vus.insert(t.chemin.clone()) && !deja_la(t))
        .collect()
}

/// Télécharge les fichiers manquants, 16 à la fois, en signalant l'avancement.
pub async fn telecharger_tout(
    taches: Vec<Tache>,
    progression: &FileProgress,
) -> anyhow::Result<()> {
    let manquants = a_telecharger(taches);
    let total = manquants.len();
    if total == 0 {
        return Ok(());
    }
    let faits = Arc::new(AtomicUsize::new(0));
    let mut flux = futures::stream::iter(manquants.into_iter().map(|t| {
        let faits = faits.clone();
        let progression = progression.clone();
        async move {
            // Deux essais : les gros téléchargements ont parfois des coupures
            let mut resultat = download::fichier(&t.url, &t.chemin, t.sha1.as_deref()).await;
            if resultat.is_err() {
                resultat = download::fichier(&t.url, &t.chemin, t.sha1.as_deref()).await;
            }
            resultat.map_err(|e| crate::minecraft::InstallErreur::Telechargement {
                url: t.url.clone(),
                detail: e.to_string(),
            })?;
            let n = faits.fetch_add(1, Ordering::SeqCst) + 1;
            let nom = t
                .chemin
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            progression(n, total, &nom);
            Ok::<(), anyhow::Error>(())
        }
    }))
    .buffer_unordered(crate::systeme::reglages::lire().telechargements);
    while let Some(r) = flux.next().await {
        r?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{a_telecharger, json_a_jour, Tache};

    #[test]
    fn un_fichier_demande_deux_fois_est_pris_une_fois() {
        let tache = |nom: &str| Tache {
            chemin: std::env::temp_dir().join("misty-jamais-cree").join(nom),
            url: String::new(),
            sha1: None,
            taille: None,
        };
        let restants = a_telecharger(vec![tache("a"), tache("b"), tache("a")]);
        assert_eq!(restants.len(), 2);
    }

    #[test]
    fn json_compare_a_l_empreinte_du_manifeste() {
        let dossier =
            std::env::temp_dir().join(format!("misty-json-a-jour-{}", std::process::id()));
        std::fs::create_dir_all(&dossier).unwrap();
        let chemin = dossier.join("1.21.json");
        std::fs::write(&chemin, b"abc").unwrap();
        // SHA-1 de « abc »
        assert!(json_a_jour(
            &chemin,
            "a9993e364706816aba3e25717850c26c9cd0d89d"
        ));
        assert!(json_a_jour(
            &chemin,
            "A9993E364706816ABA3E25717850C26C9CD0D89D"
        ));
        // Mojang a changé le JSON : il faut le retélécharger
        assert!(!json_a_jour(
            &chemin,
            "0000000000000000000000000000000000000000"
        ));
        // empreinte inconnue : on garde le fichier local
        assert!(json_a_jour(&chemin, ""));
        let _ = std::fs::remove_dir_all(&dossier);
    }
}
