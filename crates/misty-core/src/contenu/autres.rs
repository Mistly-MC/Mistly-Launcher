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
//! Les modpacks déjà installés dans les autres launchers (CurseForge, Modrinth, Prism Launcher,
//! PolyMC, MultiMC, ATLauncher, GDLauncher) : les trouver, puis en copier un dans un nouveau profil.
//!
//! Les dossiers des autres launchers sont seulement lus. Ce qu'on ne comprend pas (fichier abîmé,
//! format d'une version future) est ignoré : le reste de la liste s'affiche quand même.

use super::ContenuErreur;
use crate::minecraft::instances::{self, Instance};
use crate::minecraft::loaders;
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

pub const CURSEFORGE: &str = "CurseForge";
pub const MODRINTH: &str = "Modrinth";

/// Un modpack trouvé dans un autre launcher.
#[derive(Clone, Debug, PartialEq)]
pub struct Trouve {
    pub launcher: &'static str,
    pub nom: String,
    pub version_mc: String,
    /// Voir les constantes de minecraft::loaders
    pub loader: &'static str,
    pub loader_version: Option<String>,
    /// Le dossier du jeu (celui qui contient mods, config, saves…)
    pub dossier: PathBuf,
    pub icone: Option<PathBuf>,
    pub icone_url: Option<String>,
    pub mods: usize,
    pub lien: Option<Lien>,
    /// Un profil de Mistly a déjà ce nom, cette version et ce loader
    pub deja: bool,
}

/// Le modpack publié d'où vient l'instance : son profil pourra être mis à jour.
#[derive(Clone, Debug, PartialEq)]
pub struct Lien {
    /// « modrinth » ou « curseforge », comme dans instance.json
    pub source: &'static str,
    pub projet: String,
    pub version_id: Option<String>,
    pub version: Option<String>,
}

/// Où chercher. Les tests en donnent d'autres.
pub struct Lieux {
    pub maison: PathBuf,
    /// %APPDATA% sous Windows, ~/.local/share sous Linux, ~/Library/Application Support sous macOS
    pub donnees: PathBuf,
    pub documents: Option<PathBuf>,
}

impl Lieux {
    pub fn du_systeme() -> Option<Self> {
        Some(Self {
            maison: dirs::home_dir()?,
            donnees: dirs::data_dir()?,
            documents: dirs::document_dir(),
        })
    }
}

/// Tous les modpacks des autres launchers, triés par launcher puis par nom. Lit le disque : à
/// appeler hors du thread de l'interface.
pub fn chercher() -> Vec<Trouve> {
    let Some(lieux) = Lieux::du_systeme() else {
        return Vec::new();
    };
    let profils = instances::lister();
    let mut liste = chercher_dans(&lieux);
    for t in &mut liste {
        t.deja = profils
            .iter()
            .any(|p| p.nom == t.nom && p.version_mc == t.version_mc && p.loader == t.loader);
    }
    liste
}

pub fn chercher_dans(lieux: &Lieux) -> Vec<Trouve> {
    let mut liste = curseforge(lieux);
    liste.extend(modrinth(lieux));
    liste.extend(famille_multimc(lieux));
    liste.extend(atlauncher(lieux));
    liste.extend(gdlauncher(lieux));
    // le même dossier peut être trouvé par deux chemins (dossier personnalisé égal à celui d'office)
    let mut vus = std::collections::HashSet::new();
    liste.retain(|t| vus.insert(fs::canonicalize(&t.dossier).unwrap_or(t.dossier.clone())));
    liste.sort_by_cached_key(|t| (t.launcher, t.nom.to_lowercase()));
    liste
}

// ───────────────────────── Lecture ─────────────────────────

fn lire_json(chemin: &Path) -> Option<Value> {
    let texte = fs::read_to_string(chemin).ok()?;
    serde_json::from_str(texte.trim_start_matches('\u{feff}')).ok()
}

fn sous_dossiers(racine: &Path) -> Vec<PathBuf> {
    fs::read_dir(racine)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect()
}

/// Texte ou nombre (les identifiants sont l'un ou l'autre selon le launcher). Vide et 0 : aucun.
fn texte(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.trim().to_string()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
    .filter(|s| !s.is_empty() && s != "0")
}

/// Le loader sous son nom de Mistly. None : loader inconnu, le profil ne marcherait pas.
fn loader(nom: &str) -> Option<&'static str> {
    match nom.to_lowercase().as_str() {
        "" | "vanilla" => Some(loaders::VANILLA),
        "forge" => Some(loaders::FORGE),
        "neoforge" => Some(loaders::NEOFORGE),
        "fabric" => Some(loaders::FABRIC),
        "quilt" => Some(loaders::QUILT),
        _ => None,
    }
}

/// « 1.20.1-47.2.0 » ou « 0.15.0-1.20.1 » : la version du loader seule.
fn version_seule(version: &str, mc: &str) -> Option<String> {
    let v = version.trim();
    let v = v.strip_prefix(&format!("{mc}-")).unwrap_or(v);
    let v = v.strip_suffix(&format!("-{mc}")).unwrap_or(v);
    Some(v.to_string()).filter(|v| !v.is_empty())
}

fn compter_mods(dossier: &Path) -> usize {
    fs::read_dir(dossier.join("mods"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            e.path()
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("jar"))
        })
        .count()
}

/// Une adresse d'icône ne sert que si elle est en https.
fn adresse(v: &Value) -> Option<String> {
    texte(v).filter(|u| u.starts_with("https://"))
}

/// Une instance complète, ou None s'il manque l'essentiel (dossier, version).
fn trouve(
    launcher: &'static str,
    nom: String,
    version_mc: String,
    (loader, loader_version): (&'static str, Option<String>),
    dossier: PathBuf,
) -> Option<Trouve> {
    if version_mc.is_empty() || !dossier.is_dir() {
        return None;
    }
    let nom = if nom.trim().is_empty() {
        dossier.file_name()?.to_string_lossy().to_string()
    } else {
        nom.trim().chars().take(64).collect()
    };
    Some(Trouve {
        launcher,
        nom,
        version_mc,
        loader,
        loader_version,
        mods: compter_mods(&dossier),
        dossier,
        icone: None,
        icone_url: None,
        lien: None,
        deja: false,
    })
}

// ───────────────────────── CurseForge ─────────────────────────

fn curseforge(lieux: &Lieux) -> Vec<Trouve> {
    let mut racines = vec![lieux.maison.join("curseforge/minecraft")];
    if let Some(d) = &lieux.documents {
        racines.push(d.join("curseforge/minecraft"));
    }
    // dossier choisi par le joueur dans l'application
    if let Some(v) = lire_json(&lieux.donnees.join("CurseForge/storage.json")) {
        dossiers_curseforge(&v, &mut racines);
    }
    racines
        .iter()
        .flat_map(|r| sous_dossiers(&r.join("Instances")))
        .filter_map(|d| instance_curseforge(&d))
        .collect()
}

/// `minecraftRoot`, où qu'il soit : les réglages de l'application sont du JSON rangé dans du JSON.
fn dossiers_curseforge(v: &Value, sortie: &mut Vec<PathBuf>) {
    match v {
        Value::Object(o) => {
            for (cle, valeur) in o {
                if let ("minecraftRoot", Some(chemin)) = (cle.as_str(), valeur.as_str()) {
                    sortie.push(PathBuf::from(chemin));
                } else {
                    dossiers_curseforge(valeur, sortie);
                }
            }
        }
        Value::String(s) if s.contains("minecraftRoot") => {
            if let Ok(dedans) = serde_json::from_str::<Value>(s) {
                dossiers_curseforge(&dedans, sortie);
            }
        }
        _ => {}
    }
}

fn instance_curseforge(dossier: &Path) -> Option<Trouve> {
    let v = lire_json(&dossier.join("minecraftinstance.json"))?;
    let mc = texte(&v["gameVersion"]).or_else(|| texte(&v["baseModLoader"]["minecraftVersion"]))?;
    let complet = texte(&v["baseModLoader"]["name"]).unwrap_or_default();
    let (nom_loader, version) = complet.split_once('-').unwrap_or((&complet, ""));
    let mut t = trouve(
        CURSEFORGE,
        texte(&v["name"]).unwrap_or_default(),
        mc.clone(),
        (loader(nom_loader)?, version_seule(version, &mc)),
        dossier.to_path_buf(),
    )?;
    let pack = &v["installedModpack"];
    t.icone = texte(&v["profileImagePath"])
        .map(PathBuf::from)
        .filter(|p| p.is_file());
    t.icone_url = adresse(&pack["thumbnailUrl"]);
    t.lien = texte(&v["projectID"])
        .or_else(|| texte(&pack["addonID"]))
        .map(|projet| Lien {
            source: "curseforge",
            projet,
            version_id: texte(&v["fileID"]).or_else(|| texte(&pack["installedFile"]["id"])),
            version: texte(&pack["installedFile"]["displayName"]),
        });
    Some(t)
}

// ───────────────────────── Modrinth ─────────────────────────

fn modrinth(lieux: &Lieux) -> Vec<Trouve> {
    ["ModrinthApp", "com.modrinth.theseus"]
        .iter()
        .map(|n| lieux.donnees.join(n))
        .filter(|r| r.join("app.db").is_file())
        .flat_map(|r| {
            base_modrinth(&r).unwrap_or_else(|e| {
                eprintln!("Import : base de Modrinth illisible ({e})");
                Vec::new()
            })
        })
        .collect()
}

/// Ouvre la base sans pouvoir y écrire, même quand l'application est ouverte.
fn ouvrir_base(chemin: &Path) -> rusqlite::Result<rusqlite::Connection> {
    let base = rusqlite::Connection::open_with_flags(
        chemin,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    base.busy_timeout(std::time::Duration::from_secs(2))?;
    Ok(base)
}

fn base_modrinth(racine: &Path) -> rusqlite::Result<Vec<Trouve>> {
    let base = ouvrir_base(&racine.join("app.db"))?;
    let a_table = |nom: &str| {
        base.query_row(
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1",
            [nom],
            |_| Ok(()),
        )
        .is_ok()
    };
    // dossier choisi par le joueur dans l'application
    let racine = base
        .query_row("SELECT custom_dir FROM settings", [], |l| {
            l.get::<_, Option<String>>(0)
        })
        .ok()
        .flatten()
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| racine.to_path_buf());
    // la table a changé de nom et de forme : l'actuelle, puis celle d'avant
    let requete = if a_table("instances") && a_table("instance_content_sets") {
        "SELECT i.path, i.name, i.icon_path, s.game_version, s.loader, s.loader_version,
                l.modrinth_project_id, l.modrinth_version_id
         FROM instances i
         JOIN instance_content_sets s ON s.id = i.applied_content_set_id
         LEFT JOIN instance_links l ON l.instance_id = i.id"
    } else if a_table("profiles") {
        "SELECT path, name, icon_path, game_version, mod_loader, mod_loader_version,
                linked_project_id, linked_version_id
         FROM profiles"
    } else {
        return Ok(Vec::new());
    };
    let mut requete = base.prepare(requete)?;
    let lignes = requete.query_map([], |l| {
        let t = |i: usize| l.get::<_, Option<String>>(i).map(|v| v.unwrap_or_default());
        Ok([t(0)?, t(1)?, t(2)?, t(3)?, t(4)?, t(5)?, t(6)?, t(7)?])
    })?;
    let mut liste = Vec::new();
    for ligne in lignes {
        let [chemin, nom, icone, mc, nom_loader, version, projet, version_id] = ligne?;
        // le chemin est un nom de dossier : jamais ailleurs que dans « profiles »
        let Ok(dossier) = super::modpack::chemin_sur(&racine.join("profiles"), &chemin) else {
            continue;
        };
        let Some(loader) = loader(&nom_loader).filter(|_| !chemin.is_empty()) else {
            continue;
        };
        let version = version_seule(&version, &mc);
        let Some(mut t) = trouve(MODRINTH, nom, mc, (loader, version), dossier) else {
            continue;
        };
        t.icone = Some(PathBuf::from(icone)).filter(|p| p.is_file());
        t.lien = Some(projet).filter(|p| !p.is_empty()).map(|projet| Lien {
            source: "modrinth",
            projet,
            version_id: Some(version_id).filter(|v| !v.is_empty()),
            version: None,
        });
        liste.push(t);
    }
    Ok(liste)
}

// ───────────────────────── Prism Launcher, PolyMC, MultiMC ─────────────────────────

fn famille_multimc(lieux: &Lieux) -> Vec<Trouve> {
    let flatpak = lieux
        .maison
        .join(".var/app/org.prismlauncher.PrismLauncher/data/PrismLauncher");
    let endroits = [
        (
            "Prism Launcher",
            "prismlauncher.cfg",
            lieux.donnees.join("PrismLauncher"),
        ),
        ("Prism Launcher", "prismlauncher.cfg", flatpak),
        ("PolyMC", "polymc.cfg", lieux.donnees.join("PolyMC")),
        ("MultiMC", "multimc.cfg", lieux.donnees.join("MultiMC")),
        ("MultiMC", "multimc.cfg", lieux.donnees.join("multimc")),
    ];
    let mut liste = Vec::new();
    for (launcher, reglages, racine) in endroits {
        let reglages = lire_cfg(&racine.join(reglages));
        // relatif au dossier du launcher, ou absolu
        let dossier = |cle: &str, defaut: &str| {
            racine.join(reglages.get(cle).map(String::as_str).unwrap_or(defaut))
        };
        let icones = dossier("IconsDir", "icons");
        for d in sous_dossiers(&dossier("InstanceDir", "instances")) {
            liste.extend(instance_multimc(launcher, &d, &icones));
        }
    }
    liste
}

/// Fichier « clé=valeur » (les lignes de section sont ignorées).
fn lire_cfg(chemin: &Path) -> HashMap<String, String> {
    fs::read_to_string(chemin)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once('='))
        .map(|(c, v)| (c.trim().to_string(), v.trim().trim_matches('"').to_string()))
        .filter(|(_, v)| !v.is_empty())
        .collect()
}

fn instance_multimc(launcher: &'static str, dossier: &Path, icones: &Path) -> Option<Trouve> {
    let cfg = lire_cfg(&dossier.join("instance.cfg"));
    let pack = lire_json(&dossier.join("mmc-pack.json"))?;
    let composants = pack["components"].as_array()?;
    let version = |uid: &str| {
        composants
            .iter()
            .find(|c| c["uid"] == uid)
            .and_then(|c| texte(&c["version"]))
    };
    let mc = version("net.minecraft")?;
    let loader = [
        ("net.fabricmc.fabric-loader", loaders::FABRIC),
        ("org.quiltmc.quilt-loader", loaders::QUILT),
        ("net.neoforged", loaders::NEOFORGE),
        ("net.minecraftforge", loaders::FORGE),
    ]
    .into_iter()
    .find_map(|(uid, nom)| version(uid).map(|v| (nom, Some(v))))
    .unwrap_or((loaders::VANILLA, None));
    let jeu = ["minecraft", ".minecraft"]
        .iter()
        .map(|n| dossier.join(n))
        .find(|p| p.is_dir())?;
    let nom = cfg.get("name").cloned().unwrap_or_else(|| {
        dossier
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string()
    });
    let mut t = trouve(launcher, nom, mc, loader, jeu)?;
    t.icone = cfg.get("iconKey").and_then(|cle| {
        ["png", "jpg", "jpeg", "webp"]
            .iter()
            .map(|x| icones.join(format!("{cle}.{x}")))
            .find(|p| p.is_file())
    });
    let source = match cfg.get("ManagedPackType").map(String::as_str) {
        Some("modrinth") => Some("modrinth"),
        Some("flame") => Some("curseforge"),
        _ => None,
    };
    t.lien = source
        .zip(cfg.get("ManagedPackID"))
        .map(|(source, projet)| Lien {
            source,
            projet: projet.clone(),
            version_id: cfg.get("ManagedPackVersionID").cloned(),
            version: cfg.get("ManagedPackVersionName").cloned(),
        });
    Some(t)
}

// ───────────────────────── ATLauncher, GDLauncher ─────────────────────────

fn atlauncher(lieux: &Lieux) -> Vec<Trouve> {
    ["ATLauncher", "atlauncher"]
        .iter()
        .flat_map(|n| sous_dossiers(&lieux.donnees.join(n).join("instances")))
        .filter_map(|d| {
            let v = lire_json(&d.join("instance.json"))?;
            let infos = &v["launcher"];
            let mc = texte(&v["id"])?;
            let nom_loader = texte(&infos["loaderVersion"]["type"]).unwrap_or_default();
            let version = texte(&infos["loaderVersion"]["version"]).unwrap_or_default();
            let version = version_seule(&version, &mc);
            let nom = texte(&infos["name"]).unwrap_or_default();
            let mut t = trouve("ATLauncher", nom, mc, (loader(&nom_loader)?, version), d)?;
            t.icone = Some(t.dossier.join("instance.png")).filter(|p| p.is_file());
            Some(t)
        })
        .collect()
}

fn gdlauncher(lieux: &Lieux) -> Vec<Trouve> {
    sous_dossiers(&lieux.donnees.join("gdlauncher_carbon/data/instances"))
        .into_iter()
        .filter_map(|d| {
            let v = lire_json(&d.join("instance.json"))?;
            let jeu = &v["game_configuration"]["version"];
            let mc = texte(&jeu["release"])?;
            let l = &jeu["modloaders"][0];
            let nom_loader = texte(&l["type"]).unwrap_or_default();
            let version = version_seule(&texte(&l["version"]).unwrap_or_default(), &mc);
            let nom = texte(&v["name"]).unwrap_or_default();
            trouve(
                "GDLauncher",
                nom,
                mc,
                (loader(&nom_loader)?, version),
                d.join("instance"),
            )
        })
        .collect()
}

// ───────────────────────── Copie ─────────────────────────

/// À la racine du jeu, ce qui n'a pas à être copié : journaux, caches refaits au lancement, et les
/// fichiers des launchers (ceux de Mistly sont écrits par Mistly).
const IGNORES: &[&str] = &[
    "logs",
    "crash-reports",
    ".mixin.out",
    ".fabric",
    ".cache",
    "instance.json",
    "instance.png",
    "icon.png",
    "minecraftinstance.json",
    "misty-contenu.json",
    "misty-modpack.json",
];

/// Copie ce modpack dans un nouveau profil. `avancement` reçoit la part faite (0 à 1). Bloquant :
/// à appeler hors du thread de l'interface. Si la copie échoue ou qu'`arret` passe à vrai, le
/// profil commencé est supprimé.
pub fn importer(
    t: &Trouve,
    avancement: &dyn Fn(f32),
    arret: &AtomicBool,
) -> anyhow::Result<Instance> {
    let mut instance = instances::creer(&t.nom, &t.version_mc, t.loader, t.loader_version.clone())?;
    let resultat = (|| {
        let fichiers = lister_fichiers(&t.dossier)?;
        let total = fichiers.iter().map(|(_, o)| o).sum::<u64>().max(1);
        let mut fait = 0;
        for (relatif, octets) in &fichiers {
            if arret.load(Ordering::Relaxed) {
                anyhow::bail!(super::modpack::ANNULEE);
            }
            let vers = instance.dossier().join(relatif);
            if let Some(parent) = vers.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(t.dossier.join(relatif), &vers).map_err(|e| {
                ContenuErreur::Telechargement {
                    chemin: relatif.display().to_string(),
                    detail: format!("\n{e}"),
                }
            })?;
            fait += octets;
            avancement(fait as f32 / total as f32);
        }
        // sans icône, le profil prend celle du modpack en ligne, ou celle d'office
        if let Some(icone) = &t.icone {
            let _ = copier_icone(icone, &instance.chemin_icone());
        }
        instance.icone_url = t.icone_url.clone();
        if let Some(lien) = &t.lien {
            instance.modpack_source = Some(lien.source.into());
            instance.modpack_project_id = Some(lien.projet.clone());
            instance.modpack_version_id = lien.version_id.clone();
            instance.modpack_version = lien.version.clone();
        }
        instances::sauver(&instance)
    })();
    if let Err(e) = resultat {
        let _ = instances::supprimer(&instance);
        return Err(e);
    }
    Ok(instance)
}

/// L'icône, réécrite en PNG de 256 px au plus.
fn copier_icone(source: &Path, destination: &Path) -> anyhow::Result<()> {
    let image = image::ImageReader::open(source)?
        .with_guessed_format()?
        .decode()?;
    let image = if image.width().max(image.height()) > 256 {
        image.thumbnail(256, 256)
    } else {
        image
    };
    image.save_with_format(destination, image::ImageFormat::Png)?;
    Ok(())
}

/// Les fichiers à copier (chemin relatif, taille).
fn lister_fichiers(racine: &Path) -> std::io::Result<Vec<(PathBuf, u64)>> {
    let mut fichiers = Vec::new();
    let mut a_lire = vec![PathBuf::new()];
    while let Some(relatif) = a_lire.pop() {
        for entree in fs::read_dir(racine.join(&relatif))? {
            let entree = entree?;
            let nom = entree.file_name();
            let a_la_racine = relatif.as_os_str().is_empty();
            if a_la_racine
                && IGNORES
                    .iter()
                    .any(|i| nom.to_string_lossy().eq_ignore_ascii_case(i))
            {
                continue;
            }
            // un lien : suivi seulement à la racine (mondes ou packs partagés entre instances) ;
            // plus loin, il pourrait tourner en rond
            if entree.file_type()?.is_symlink() && !a_la_racine {
                continue;
            }
            // lien cassé : rien à copier
            let Ok(infos) = fs::metadata(entree.path()) else {
                continue;
            };
            let chemin = relatif.join(nom);
            if infos.is_dir() {
                a_lire.push(chemin);
            } else if infos.is_file() {
                fichiers.push((chemin, infos.len()));
            }
        }
    }
    Ok(fichiers)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::systeme::contexte;

    struct Dossier(PathBuf);
    impl Dossier {
        fn nouveau() -> Self {
            let d = std::env::temp_dir()
                .join(format!("misty-autres-{}", uuid::Uuid::new_v4().simple()));
            fs::create_dir_all(&d).unwrap();
            Self(d)
        }
        fn ecrire(&self, chemin: &str, texte: &str) {
            let p = self.0.join(chemin);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, texte).unwrap();
        }
        fn lieux(&self) -> Lieux {
            Lieux {
                maison: self.0.join("maison"),
                donnees: self.0.join("donnees"),
                documents: None,
            }
        }
    }
    impl Drop for Dossier {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn curseforge_dossier_d_office_et_choisi() {
        let d = Dossier::nouveau();
        let base = "maison/curseforge/minecraft/Instances/Pack";
        d.ecrire(
            &format!("{base}/minecraftinstance.json"),
            r#"{"name":"Mon pack","gameVersion":"1.19.2","projectID":123,"fileID":456,
                "baseModLoader":{"name":"fabric-0.14.9-1.19.2"},
                "installedModpack":{"thumbnailUrl":"https://exemple.test/i.png"}}"#,
        );
        d.ecrire(&format!("{base}/mods/a.jar"), "a");
        d.ecrire(&format!("{base}/mods/b.jar.disabled"), "b");
        // le dossier choisi, écrit comme le fait l'application : du JSON dans du JSON
        let ailleurs = d.0.join("ailleurs");
        let dedans = serde_json::json!({ "minecraftRoot": ailleurs }).to_string();
        d.ecrire(
            "donnees/CurseForge/storage.json",
            &serde_json::json!({ "minecraft-settings": dedans }).to_string(),
        );
        d.ecrire(
            "ailleurs/Instances/Vide/minecraftinstance.json",
            r#"{"name":"À moi","gameVersion":"1.21","projectID":0,"baseModLoader":null}"#,
        );
        d.ecrire("ailleurs/Instances/Casse/minecraftinstance.json", "{");
        let l = chercher_dans(&d.lieux());
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].nom, "Mon pack");
        assert_eq!(l[0].loader, loaders::FABRIC);
        assert_eq!(l[0].loader_version.as_deref(), Some("0.14.9"));
        assert_eq!(l[0].mods, 1);
        let lien = l[0].lien.as_ref().unwrap();
        assert_eq!((lien.source, lien.projet.as_str()), ("curseforge", "123"));
        assert_eq!(lien.version_id.as_deref(), Some("456"));
        assert_eq!(
            (l[1].nom.as_str(), l[1].loader),
            ("À moi", loaders::VANILLA)
        );
        assert!(l[1].lien.is_none() && l[1].loader_version.is_none());
    }

    #[test]
    fn modrinth_nouvelle_et_ancienne_base() {
        let d = Dossier::nouveau();
        d.ecrire("donnees/ModrinthApp/profiles/Pack (1)/mods/a.jar", "a");
        d.ecrire(
            "donnees/com.modrinth.theseus/profiles/Vieux/options.txt",
            "",
        );
        let base = rusqlite::Connection::open(d.0.join("donnees/ModrinthApp/app.db")).unwrap();
        base.execute_batch(
            "CREATE TABLE settings (custom_dir TEXT);
             INSERT INTO settings VALUES (NULL);
             CREATE TABLE instances (id TEXT, path TEXT, name TEXT, icon_path TEXT, applied_content_set_id TEXT);
             CREATE TABLE instance_content_sets (id TEXT, game_version TEXT, loader TEXT, loader_version TEXT);
             CREATE TABLE instance_links (instance_id TEXT, modrinth_project_id TEXT, modrinth_version_id TEXT);
             INSERT INTO instances VALUES ('i', 'Pack (1)', 'Pack', NULL, 's'), ('j', '../../dehors', 'Dehors', NULL, 's');
             INSERT INTO instance_content_sets VALUES ('s', '26.4', 'fabric', '0.20.1');
             INSERT INTO instance_links VALUES ('i', 'proj', 'ver');",
        )
        .unwrap();
        let vieille =
            rusqlite::Connection::open(d.0.join("donnees/com.modrinth.theseus/app.db")).unwrap();
        vieille
            .execute_batch(
                "CREATE TABLE profiles (path TEXT, name TEXT, icon_path TEXT, game_version TEXT, mod_loader TEXT,
                    mod_loader_version TEXT, linked_project_id TEXT, linked_version_id TEXT);
                 INSERT INTO profiles VALUES ('Vieux', 'Vieux', NULL, '1.20.1', 'vanilla', NULL, NULL, NULL);",
            )
            .unwrap();
        fs::create_dir_all(d.0.join("dehors")).unwrap();
        let l = chercher_dans(&d.lieux());
        let noms: Vec<_> = l.iter().map(|t| t.nom.as_str()).collect();
        assert_eq!(noms, ["Pack", "Vieux"]);
        assert_eq!(l[0].loader_version.as_deref(), Some("0.20.1"));
        assert_eq!(l[0].lien.as_ref().unwrap().projet, "proj");
        assert!(l[1].lien.is_none());
    }

    #[test]
    fn prism_atlauncher_gdlauncher() {
        let d = Dossier::nouveau();
        let prism = "donnees/PrismLauncher";
        d.ecrire(
            &format!("{prism}/prismlauncher.cfg"),
            "[General]\nInstanceDir=mes instances\n",
        );
        let i = format!("{prism}/mes instances/x");
        d.ecrire(
            &format!("{i}/instance.cfg"),
            "[General]\nname=\"Chez Prism\"\niconKey=logo\nManagedPackType=flame\nManagedPackID=42\n",
        );
        d.ecrire(
            &format!("{i}/mmc-pack.json"),
            r#"{"components":[{"uid":"net.minecraft","version":"1.21.1"},{"uid":"net.neoforged","version":"21.1.90"}]}"#,
        );
        d.ecrire(&format!("{i}/minecraft/options.txt"), "");
        d.ecrire(&format!("{prism}/icons/logo.png"), "");
        d.ecrire(
            "donnees/ATLauncher/instances/at/instance.json",
            r#"{"id":"1.12.2","launcher":{"name":"Chez AT","loaderVersion":{"type":"Forge","version":"14.23.5.2860"}}}"#,
        );
        d.ecrire(
            "donnees/gdlauncher_carbon/data/instances/gd/instance.json",
            r#"{"name":"Chez GD","game_configuration":{"version":{"release":"1.20.1","modloaders":[{"type":"forge","version":"1.20.1-47.2.0"}]}}}"#,
        );
        d.ecrire(
            "donnees/gdlauncher_carbon/data/instances/gd/instance/options.txt",
            "",
        );
        let l = chercher_dans(&d.lieux());
        let resume: Vec<_> = l
            .iter()
            .map(|t| {
                (
                    t.nom.as_str(),
                    t.loader,
                    t.loader_version.as_deref().unwrap_or(""),
                )
            })
            .collect();
        assert_eq!(
            resume,
            [
                ("Chez AT", loaders::FORGE, "14.23.5.2860"),
                ("Chez GD", loaders::FORGE, "47.2.0"),
                ("Chez Prism", loaders::NEOFORGE, "21.1.90"),
            ]
        );
        assert!(l[2].icone.is_some());
        assert_eq!(l[2].lien.as_ref().unwrap().source, "curseforge");
    }

    #[test]
    fn copie_puis_annulation() {
        let d = Dossier::nouveau();
        let _garde = contexte::pour_test(&d.0.join("mistly"));
        d.ecrire("jeu/mods/a.jar", "abc");
        d.ecrire("jeu/saves/Monde/level.dat", "monde");
        d.ecrire("jeu/config/logs/garde.txt", "x");
        d.ecrire("jeu/logs/latest.log", "x");
        d.ecrire("jeu/instance.json", "pas le nôtre");
        let mut t = trouve(
            MODRINTH,
            "Pack".into(),
            "1.20.1".into(),
            (loaders::FABRIC, Some("0.15.0".into())),
            d.0.join("jeu"),
        )
        .unwrap();
        t.lien = Some(Lien {
            source: "modrinth",
            projet: "proj".into(),
            version_id: Some("ver".into()),
            version: None,
        });
        let part = std::cell::Cell::new(0.0);
        let i = importer(&t, &|p| part.set(p), &AtomicBool::new(false)).unwrap();
        assert_eq!(part.get(), 1.0);
        let lu = instances::trouver(&i.id).unwrap();
        assert_eq!(
            (lu.nom.as_str(), lu.loader.as_str()),
            ("Pack", loaders::FABRIC)
        );
        assert_eq!(lu.modpack_project_id.as_deref(), Some("proj"));
        let p = lu.dossier();
        assert_eq!(
            fs::read_to_string(p.join("saves/Monde/level.dat")).unwrap(),
            "monde"
        );
        // « logs » ne se saute qu'à la racine
        assert!(p.join("config/logs/garde.txt").is_file() && !p.join("logs").exists());
        // l'original n'a pas bougé
        assert!(d.0.join("jeu/mods/a.jar").is_file());

        assert!(importer(&t, &|_| {}, &AtomicBool::new(true)).is_err());
        assert_eq!(instances::lister().len(), 1);
    }

    /// Les vrais launchers de cet ordinateur, et une vraie copie dans un dossier temporaire :
    /// `cargo test autres_reels -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn autres_reels() {
        let d = Dossier::nouveau();
        let _garde = contexte::pour_test(&d.0);
        let liste = chercher();
        for t in &liste {
            println!(
                "{} : {} {} {} · {} mods",
                t.launcher, t.nom, t.version_mc, t.loader, t.mods
            );
        }
        let Some(t) = liste.first() else { return };
        let debut = std::time::Instant::now();
        let i = importer(t, &|_| {}, &AtomicBool::new(false)).unwrap();
        println!(
            "copié en {:?}, icône : {}",
            debut.elapsed(),
            i.chemin_icone().is_file()
        );
        assert_eq!(compter_mods(&i.dossier()), t.mods);
        assert!(chercher().iter().any(|t| t.deja));
    }
}
