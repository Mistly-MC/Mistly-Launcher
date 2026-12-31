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
use std::collections::{HashMap, HashSet};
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
    let mut epinglees = HashMap::new();
    while let Some(projet) = a_voir.pop() {
        if !vus.insert(projet.clone()) {
            continue;
        }
        let liste =
            modrinth::versions(&projet, Some(&[&loader_modrinth]), Some(version_mc)).await?;
        // pas de version de ce mod pour cette version du jeu : il est laissé de côté
        let Some(version) = choisir(liste, version_mc, &mut epinglees).await else {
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
    accorder(&mut choisies, &epinglees);
    Ok(choisies
        .iter()
        .filter_map(|v| v.fichier_principal().cloned())
        .collect())
}

/// Les versions épinglées déjà lues (identifiant → version, `None` si illisible).
pub(super) type Epinglees = HashMap<String, Option<modrinth::VersionModrinth>>;

/// La version d'un mod à prendre pour cette version du jeu, parmi celles que Modrinth donne (de
/// la plus récente à la plus ancienne) : une version stable si elle existe, et dont chaque
/// dépendance épinglée (Iris demande « sa » version de Sodium) existe aussi pour cette version du
/// jeu. Iris 1.11.4 se dit compatible avec 26.1, mais il exige Sodium 0.9.2, qui ne l'est
/// qu'avec 26.1.2 : c'est alors Iris 1.10.9 (et Sodium 0.8.9) qui est pris.
pub(super) async fn choisir(
    liste: Vec<modrinth::VersionModrinth>,
    version_mc: &str,
    epinglees: &mut Epinglees,
) -> Option<modrinth::VersionModrinth> {
    let mut ordre: Vec<modrinth::VersionModrinth> = liste
        .iter()
        .filter(|v| v.version_type == "release")
        .cloned()
        .collect();
    ordre.extend(liste.into_iter().filter(|v| v.version_type != "release"));
    // quelques essais au plus : chaque essai peut lire une version sur Modrinth
    for version in ordre.into_iter().take(8) {
        let mut accord = true;
        for id in version
            .dependencies
            .iter()
            .filter(|d| d.dependency_type == "required")
            .filter_map(|d| d.version_id.clone())
        {
            if !epinglees.contains_key(&id) {
                let lue = modrinth::version(&id).await.ok();
                epinglees.insert(id.clone(), lue);
            }
            let convient = epinglees
                .get(&id)
                .and_then(Option::as_ref)
                .is_some_and(|e| {
                    e.fichier_principal().is_some()
                        && e.game_versions.iter().any(|g| g == version_mc)
                });
            if !convient {
                accord = false;
                break;
            }
        }
        if accord {
            return Some(version);
        } else {
            journal::info(&format!(
                "Pack d'optimisation : {} {} laissé de côté (il exige une version d'un autre mod qui n'existe pas pour {version_mc})",
                version.project_id, version.version_number
            ));
        }
    }
    None
}

/// Un mod du pack qui exige une version précise d'un autre (Iris et « sa » version de Sodium) :
/// c'est elle qui est prise, pas la plus récente, sinon Fabric refuse de lancer le jeu
/// (« Sodium 0.9.4 is incompatible with Iris 1.11.4 »). `choisir` a déjà vérifié qu'elle existe
/// pour cette version du jeu.
fn accorder(choisies: &mut [modrinth::VersionModrinth], epinglees: &Epinglees) {
    let exigees: Vec<modrinth::VersionModrinth> = choisies
        .iter()
        .flat_map(|v| v.dependencies.iter())
        .filter(|d| d.dependency_type == "required")
        .filter_map(|d| d.version_id.as_ref())
        .filter_map(|id| epinglees.get(id).cloned().flatten())
        .collect();
    for exigee in exigees {
        if let Some(place) = choisies
            .iter_mut()
            .find(|v| v.project_id == exigee.project_id && v.id != exigee.id)
        {
            journal::info(&format!(
                "Pack d'optimisation : {} {} au lieu de {} (version demandée par un autre mod du pack)",
                exigee.project_id, exigee.version_number, place.version_number
            ));
            *place = exigee;
        }
    }
}

/// Les jars du pack pour un profil de cette version et de ce loader : téléchargés la première
/// fois, puis relus sur Modrinth toutes les 12 heures. Sans Internet, ceux déjà téléchargés
/// servent encore.
pub async fn telecharger(version_mc: &str, loader: &str) -> anyhow::Result<Vec<PathBuf>> {
    let dossier = dossier(version_mc, loader);
    // « .lu-4 » : relu tout de suite chez ceux qui ont un pack d'avant l'accord des versions (Iris et
    // Sodium sur 1.20 et 1.20.5), ou d'avant le choix des versions
    // épinglées pour cette version du jeu (Sodium 0.9.2 de 26.1.2 posé sur 26.1)
    let marque = dossier.join(".lu-4");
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
        let chemin = dossier.join(download::nom_fichier_sur(&f.filename));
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
    // Fabric : ce que chaque jar exige des autres (Iris 1.6.9 veut Sodium 0.5.3 exactement), que
    // Modrinth ne dit pas toujours
    if loader.eq_ignore_ascii_case(loaders::FABRIC) {
        accorder_fabric(version_mc, &dossier, &mut chemins).await;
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

/// Ce qu'un jar Fabric dit de lui dans `fabric.mod.json` : son identifiant, sa version, et les
/// versions qu'il exige des autres mods (identifiant → une des contraintes).
pub(super) struct ModFabric {
    pub(super) id: String,
    version: String,
    pub(super) exige: Vec<(String, Vec<String>)>,
}

pub(super) fn lire_fabric(jar: &Path) -> Option<ModFabric> {
    let mut zip = zip::ZipArchive::new(fs::File::open(jar).ok()?).ok()?;
    ModFabric::du_json(&lire_json_fabric(&mut zip)?)
}

/// Le `fabric.mod.json` d'un jar.
pub(super) fn lire_json_fabric<R: std::io::Read + std::io::Seek>(
    zip: &mut zip::ZipArchive<R>,
) -> Option<serde_json::Value> {
    let mut texte = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("fabric.mod.json").ok()?, &mut texte).ok()?;
    // des fabric.mod.json ont des retours à la ligne dans leurs textes, que Fabric accepte
    let texte: String = texte
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    serde_json::from_str(&texte).ok()
}

impl ModFabric {
    pub(super) fn du_json(json: &serde_json::Value) -> Option<ModFabric> {
        let exige = json["depends"]
            .as_object()
            .map(|d| {
                d.iter()
                    .map(|(id, v)| {
                        let contraintes = match v {
                            serde_json::Value::String(s) => vec![s.clone()],
                            serde_json::Value::Array(a) => a
                                .iter()
                                .filter_map(|x| x.as_str().map(str::to_string))
                                .collect(),
                            _ => Vec::new(),
                        };
                        (id.clone(), contraintes)
                    })
                    .collect()
            })
            .unwrap_or_default();
        Some(ModFabric {
            id: json["id"].as_str()?.to_string(),
            version: json["version"].as_str()?.to_string(),
            exige,
        })
    }
}

/// Les nombres d'une version (« 0.5.11+mc1.20.6 » → [0, 5, 11]) ; None si elle n'en commence pas.
fn nombres(version: &str) -> Option<Vec<u64>> {
    let coeur = version.split(['+', '-']).next()?;
    let n: Vec<u64> = coeur.split('.').map_while(|p| p.parse().ok()).collect();
    (!n.is_empty()).then_some(n)
}

fn comparer(a: &[u64], b: &[u64]) -> std::cmp::Ordering {
    let n = a.len().max(b.len());
    let lire = |v: &[u64], i: usize| v.get(i).copied().unwrap_or(0);
    (0..n)
        .map(|i| lire(a, i).cmp(&lire(b, i)))
        .find(|o| o.is_ne())
        .unwrap_or(std::cmp::Ordering::Equal)
}

/// `version` respecte-t-elle une contrainte de Fabric (« 0.5.3 », « >=0.5 <0.6 », « ~26.1 »,
/// « 0.8.x », « 0.5.9 || 0.5.11 ») ? None : forme inconnue (on ne refuse alors rien).
pub(super) fn satisfait(version: &str, contrainte: &str) -> Option<bool> {
    let v = nombres(version)?;
    let mut resultat = false;
    for alternative in contrainte.split("||") {
        let mut toutes = true;
        for partie in alternative.split_whitespace() {
            let partie = partie.trim_matches(['[', ']']);
            if partie.is_empty() || partie == "*" {
                continue;
            }
            let (op, reste) = [">=", "<=", ">", "<", "=", "~", "^"]
                .iter()
                .find_map(|op| partie.strip_prefix(op).map(|r| (*op, r)))
                .unwrap_or(("", partie));
            let reste = reste.trim_end_matches('-');
            let joker = reste.split('.').any(|p| matches!(p, "x" | "X" | "*"));
            let borne = nombres(reste)?;
            let ordre = comparer(&v, &borne);
            let ok = match op {
                _ if joker => v.len() >= borne.len() && v[..borne.len()] == borne[..],
                ">=" => ordre.is_ge(),
                "<=" => ordre.is_le(),
                ">" => ordre.is_gt(),
                "<" => ordre.is_lt(),
                "~" => {
                    let mut haut = borne[..borne.len().min(2)].to_vec();
                    if haut.len() == 1 {
                        haut[0] += 1;
                    } else {
                        haut[1] += 1;
                    }
                    ordre.is_ge() && comparer(&v, &haut).is_lt()
                }
                "^" => {
                    let haut = if borne[0] > 0 {
                        vec![borne[0] + 1]
                    } else {
                        vec![0, borne.get(1).copied().unwrap_or(0) + 1]
                    };
                    ordre.is_ge() && comparer(&v, &haut).is_lt()
                }
                _ => ordre.is_eq(),
            };
            toutes &= ok;
        }
        resultat |= toutes;
    }
    Some(resultat)
}

/// Une exigence d'un jar du pack qu'un autre jar du pack ne respecte pas : (le jar qui exige,
/// ses contraintes, le jar exigé).
fn conflit(mods: &[(PathBuf, ModFabric)]) -> Option<(PathBuf, Vec<String>, PathBuf)> {
    for (chemin, m) in mods {
        for (id, contraintes) in &m.exige {
            let Some((autre, a)) = mods.iter().find(|(_, a)| &a.id == id) else {
                continue;
            };
            let refuse = !contraintes.is_empty()
                && contraintes
                    .iter()
                    .all(|c| satisfait(&a.version, c) == Some(false));
            if refuse {
                return Some((chemin.clone(), contraintes.clone(), autre.clone()));
            }
        }
    }
    None
}

/// Accorde les jars Fabric du pack entre eux : un mod qui exige une autre version d'un mod du pack
/// (Iris 1.6.9 et Sodium 0.5.3 sur 1.20) reçoit cette version, prise sur Modrinth pour cette
/// version du jeu ; s'il n'y en a pas, c'est lui qui est laissé de côté. Le jeu démarre toujours.
async fn accorder_fabric(version_mc: &str, dossier: &Path, chemins: &mut Vec<PathBuf>) {
    for _ in 0..4 {
        let mods: Vec<(PathBuf, ModFabric)> = chemins
            .iter()
            .filter_map(|c| lire_fabric(c).map(|m| (c.clone(), m)))
            .collect();
        let Some((exigeant, contraintes, exige)) = conflit(&mods) else {
            return;
        };
        match remplacer(version_mc, dossier, &exige, &contraintes).await {
            Some(nouveau) => {
                journal::info(&format!(
                    "Pack d'optimisation : {} remplacé par {} (exigé par {})",
                    nom(&exige),
                    nom(&nouveau),
                    nom(&exigeant)
                ));
                let _ = fs::remove_file(&exige);
                chemins.retain(|c| c != &exige);
                chemins.push(nouveau);
            }
            None => {
                journal::info(&format!(
                    "Pack d'optimisation : {} laissé de côté ({} n'existe pas dans la version qu'il exige pour {version_mc})",
                    nom(&exigeant),
                    nom(&exige)
                ));
                let _ = fs::remove_file(&exigeant);
                chemins.retain(|c| c != &exigeant);
            }
        }
    }
}

fn nom(chemin: &Path) -> String {
    chemin
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Une version du mod de `jar` (même projet Modrinth, pour cette version du jeu) qui respecte une
/// des contraintes : téléchargée dans `dossier`.
async fn remplacer(
    version_mc: &str,
    dossier: &Path,
    jar: &Path,
    contraintes: &[String],
) -> Option<PathBuf> {
    let sha1 = download::sha1_fichier(jar).ok()?;
    let projet = modrinth::versions_par_hash(std::slice::from_ref(&sha1))
        .await
        .ok()?
        .into_values()
        .next()?
        .project_id;
    let liste = modrinth::versions(&projet, Some(&["fabric"]), Some(version_mc))
        .await
        .ok()?;
    for version in liste.iter().take(20) {
        let Some(f) = version.fichier_principal() else {
            continue;
        };
        let essai = dossier.join(format!(".essai-{}", download::nom_fichier_sur(&f.filename)));
        let sha1 = f.hashes.get("sha1").map(String::as_str);
        if download::fichier(&f.url, &essai, sha1).await.is_err() {
            let _ = fs::remove_file(&essai);
            continue;
        }
        let convient = lire_fabric(&essai).is_some_and(|m| {
            contraintes
                .iter()
                .any(|c| satisfait(&m.version, c) != Some(false))
        });
        if convient {
            let final_ = dossier.join(download::nom_fichier_sur(&f.filename));
            if fs::rename(&essai, &final_).is_ok() {
                return Some(final_);
            }
        }
        let _ = fs::remove_file(&essai);
    }
    None
}

/// Les jars d'un dossier.
pub(super) fn jars(dossier: &Path) -> Vec<PathBuf> {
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
pub(super) fn mod_ids(chemin: &Path) -> Vec<String> {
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
/// et un pack d'une autre version de Minecraft empêcherait le jeu de démarrer.
///
/// Le pack est posé dans `<dossier_pack>/mods` ; les mods du joueur sont lus dans
/// `<dossier_joueur>/mods` (le même dossier, sauf au jeu rapide Fabric : `client::dossier_a_part`),
/// sans ceux que Fabric ignorera (`ecartes`, voir `tri`).
pub fn preparer(
    dossier_pack: &Path,
    dossier_joueur: &Path,
    voulu: bool,
    jars_voulus: Option<&[PathBuf]>,
    ecartes: &[PathBuf],
) -> Pose {
    let mods = dossier_pack.join("mods");
    let notres: Vec<PathBuf> = jars(&mods).into_iter().filter(|p| est_notre(p)).collect();
    let du_joueur: Vec<PathBuf> = jars(&dossier_joueur.join("mods"))
        .into_iter()
        .filter(|p| !est_notre(p) && !ecartes.contains(p))
        .collect();
    let mut bloques = Vec::new();
    let mut retirer = |liste: &[PathBuf]| {
        for chemin in liste {
            journal::info(&format!(
                "Retiré (pack d'optimisation) : {}",
                chemin.display()
            ));
            retirer_jar(chemin, &mut bloques);
        }
    };
    if !voulu {
        retirer(&notres);
        return Pose { mods: 0, bloques };
    }
    if let Some(mod_du_joueur) = deja_optimise(&du_joueur) {
        if !notres.is_empty() {
            journal::info(&format!(
                "Pack d'optimisation retiré : ce profil a déjà le sien ({mod_du_joueur})"
            ));
        }
        retirer(&notres);
        return Pose { mods: 0, bloques };
    }
    let Some(jars_voulus) = jars_voulus else {
        retirer(&notres);
        return Pose { mods: 0, bloques };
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
            retirer_jar(&ancien, &mut bloques);
        }
    }
    Pose {
        mods: gardes.len(),
        bloques,
    }
}

/// Ce que `preparer` a fait.
#[derive(Debug, Default)]
pub struct Pose {
    /// mods du pack en place
    pub mods: usize,
    /// jars du pack qui devaient partir mais sont restés : sous Windows, une autre partie encore
    /// ouverte (dans le même dossier, avant une mise à jour du launcher…) les garde ouverts. Le jeu
    /// chargerait alors deux packs, dont un d'une autre version de Minecraft, et ne démarrerait pas.
    pub bloques: Vec<PathBuf>,
}

/// Retire un jar du pack ; s'il est encore là après (fichier ouvert par une partie), il va dans
/// `bloques`.
pub(super) fn retirer_jar(chemin: &Path, bloques: &mut Vec<PathBuf>) {
    if let Err(e) = fs::remove_file(chemin) {
        if chemin.exists() {
            journal::info(&format!("{} non retiré : {e}", chemin.display()));
            bloques.push(chemin.to_path_buf());
        }
    }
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
            preparer(&jeu, &jeu, true, Some(&[sodium.clone(), api.clone()]), &[]).mods,
            1
        );
        assert!(jeu.join("mods/mistly-opt-sodium-1.jar").is_file());
        assert!(!jeu.join("mods/mistly-opt-fabric-api-1.jar").exists());
        assert!(jeu.join("mods/fabric-api-perso.jar").is_file());

        // réglage coupé : les siens partent, ceux du joueur restent
        assert_eq!(preparer(&jeu, &jeu, false, None, &[]).mods, 0);
        assert!(!jeu.join("mods/mistly-opt-sodium-1.jar").exists());
        assert!(jeu.join("mods/fabric-api-perso.jar").is_file());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn sans_telechargement_le_pack_d_une_autre_version_part() {
        let (base, source, jeu) = dossiers("autre-version");
        let sodium = source.join("sodium-1.21.1.jar");
        jar_fabric(&sodium, "sodium");
        preparer(&jeu, &jeu, true, Some(&[sodium]), &[]);
        assert!(jeu.join("mods/mistly-opt-sodium-1.21.1.jar").is_file());
        // une autre version, sans Internet ni pack déjà téléchargé : le jeu démarre sans pack
        assert_eq!(preparer(&jeu, &jeu, true, None, &[]).mods, 0);
        assert!(!jeu.join("mods/mistly-opt-sodium-1.21.1.jar").exists());
        let _ = fs::remove_dir_all(&base);
    }

    /// Une partie encore ouverte (sous Windows, le jeu garde ses jars ouverts sans permettre de les
    /// supprimer) : le pack de l'autre version reste, et `preparer` le dit.
    #[cfg(windows)]
    #[test]
    fn pack_d_une_partie_encore_ouverte() {
        use std::os::windows::fs::OpenOptionsExt;
        let (base, source, jeu) = dossiers("ouvert");
        let ancien = source.join("sodium-1.21.11.jar");
        let nouveau = source.join("sodium-26.4.jar");
        jar_fabric(&ancien, "sodium");
        jar_fabric(&nouveau, "sodium");
        preparer(&jeu, &jeu, true, Some(std::slice::from_ref(&ancien)), &[]);
        let pose = jeu.join("mods/mistly-opt-sodium-1.21.11.jar");
        // ouvert comme le fait Java : lecture partagée, suppression refusée
        let garde = fs::OpenOptions::new()
            .read(true)
            .share_mode(1) // FILE_SHARE_READ
            .open(&pose)
            .unwrap();
        let r = preparer(&jeu, &jeu, true, Some(std::slice::from_ref(&nouveau)), &[]);
        assert_eq!(r.bloques, vec![pose.clone()]);
        drop(garde);
        // la partie fermée : il part au lancement suivant
        let r = preparer(&jeu, &jeu, true, Some(&[nouveau]), &[]);
        assert!(r.bloques.is_empty());
        assert!(!pose.exists());
        let _ = fs::remove_dir_all(&base);
    }

    /// Jeu rapide Fabric : le pack va dans le dossier à part de la version, les mods du joueur
    /// restent lus dans le dossier mods partagé (pas de doublon), et rien n'est posé dans celui-ci.
    #[test]
    fn pack_dans_un_dossier_a_part() {
        let (base, source, jeu) = dossiers("a-part");
        let a_part = base.join("a-part-26.4");
        let sodium = source.join("sodium-26.4.jar");
        let api = source.join("fabric-api-26.4.jar");
        jar_fabric(&sodium, "sodium");
        jar_fabric(&api, "fabric-api");
        jar_fabric(&jeu.join("mods/fabric-api-perso.jar"), "fabric-api");
        let r = preparer(&a_part, &jeu, true, Some(&[sodium, api]), &[]);
        assert_eq!(r.mods, 1);
        assert!(a_part.join("mods/mistly-opt-sodium-26.4.jar").is_file());
        assert!(!a_part.join("mods/mistly-opt-fabric-api-26.4.jar").exists());
        assert_eq!(jars(&jeu.join("mods")).len(), 1);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn rien_sur_un_profil_deja_optimise() {
        let (base, source, jeu) = dossiers("modpack");
        let iris = source.join("iris-1.jar");
        jar_fabric(&iris, "iris");
        // posé avant, puis le modpack a reçu son propre Embeddium
        preparer(&jeu, &jeu, true, Some(std::slice::from_ref(&iris)), &[]);
        assert!(jeu.join("mods/mistly-opt-iris-1.jar").is_file());
        jar_fabric(&jeu.join("mods/embeddium.jar"), "embeddium");
        preparer(&jeu, &jeu, true, Some(std::slice::from_ref(&iris)), &[]);
        assert!(!jeu.join("mods/mistly-opt-iris-1.jar").exists());
        assert!(jeu.join("mods/embeddium.jar").is_file());

        // OptiFine, reconnu à son nom
        fs::remove_file(jeu.join("mods/embeddium.jar")).unwrap();
        fs::write(jeu.join("mods/OptiFine_1.8.9_HD_U_M5.jar"), b"pas un zip").unwrap();
        preparer(&jeu, &jeu, true, Some(&[iris]), &[]);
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

    #[test]
    fn contraintes_de_fabric() {
        assert_eq!(satisfait("0.5.3+mc1.20.1", "0.5.3"), Some(true));
        assert_eq!(satisfait("0.4.10+build.27", "0.5.3"), Some(false));
        assert_eq!(satisfait("0.5.8+mc1.20.6", "0.5.9 || 0.5.11"), Some(false));
        assert_eq!(
            satisfait("0.5.11+mc1.20.6", "[0.5.9 || 0.5.11]"),
            Some(true)
        );
        assert_eq!(satisfait("0.8.9", "0.8.x"), Some(true));
        assert_eq!(satisfait("0.9.2", "0.8.x"), Some(false));
        assert_eq!(satisfait("26.1.1", "~26.1"), Some(true));
        assert_eq!(satisfait("26.2", "~26.1-"), Some(false));
        assert_eq!(satisfait("0.5.4", ">=0.5 <0.6"), Some(true));
        assert_eq!(satisfait("1.2.0", "^1.1"), Some(true));
        assert_eq!(satisfait("2.0.0", "^1.1"), Some(false));
        assert_eq!(satisfait("0.5.3", "*"), Some(true));
        assert_eq!(satisfait("abc", "1.0"), None);
    }

    /// Modrinth : le pack Fabric de chaque version de Minecraft de Mistly Client (misty-client.json
    /// de la release 1.0.44). Sur 26.1 et 26.1.1, aucun jar fait pour 26.1.2 seulement : Iris 1.11
    /// y demande Sodium 0.9.2, qui refuse de démarrer sur 26.1 (journal du joueur, décembre 2026).
    #[tokio::test]
    #[ignore = "Internet (Modrinth)"]
    async fn pack_de_chaque_version() {
        let mut ratees = Vec::new();
        for v in [
            "1.18.2", "1.19.4", "1.20", "1.20.1", "1.20.3", "1.20.4", "1.20.5", "1.20.6", "1.21.1",
            "1.21.8", "1.21.11", "26.1", "26.1.1", "26.1.2", "26.2", "26.3", "26.4",
        ] {
            match resoudre(v, loaders::FABRIC).await {
                Ok(f) => {
                    let noms: Vec<_> = f.iter().map(|f| f.filename.clone()).collect();
                    println!("{v} : {noms:?}");
                    // Lithium, Fabric API… portent « 26.1.2 » dans leur nom mais acceptent ~26.1 ;
                    // Sodium et Iris de 26.1.2 non
                    let de_26_1_2 = |n: &String| {
                        (n.starts_with("sodium") || n.starts_with("iris")) && n.contains("mc26.1.2")
                    };
                    if matches!(v, "26.1" | "26.1.1") && noms.iter().any(de_26_1_2) {
                        ratees.push(format!("{v} : jar de 26.1.2 ({noms:?})"));
                    }
                }
                Err(e) => ratees.push(format!("{v} : {e:#}")),
            }
        }
        assert!(ratees.is_empty(), "{ratees:#?}");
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
