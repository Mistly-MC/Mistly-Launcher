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
//! Synchronisation avec le Mist ID (Mistly ID `/api/sync`) : les réglages et les profils du
//! launcher sont gardés dans le compte, pour les retrouver sur un autre PC ou après une
//! réinstallation, et quelques réglages (langue, thème, statistiques) se changent depuis
//! id.mistly.cc. Seulement si le joueur l'a activée sur id.mistly.cc.
//!
//! Le plus récent gagne : des données plus récentes sur le Mist ID remplacent celles du PC (c'est
//! ce qui restaure un PC neuf), sinon le PC envoie les siennes quand elles ont changé. Les
//! réglages propres à ce PC (`LOCAUX`) ne partent jamais et ne sont jamais remplacés. Le contenu
//! des profils (mods, mondes) reste sur le PC : seule leur définition (version, loader, modpack)
//! est gardée, et un profil manquant est recréé, jamais supprimé.

use crate::auth::{account, mistid};
use crate::minecraft::instances::{self, Instance};
use crate::systeme::{contexte::Contexte, http, journal, paths, reglages};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::time::Duration;

const FICHIER: &str = "mistid-sync.json";
/// Une synchronisation toutes les 3 minutes (et tout de suite après une connexion au Mist ID).
const PERIODE: Duration = Duration::from_secs(180);

/// Réglages propres à ce PC : jamais envoyés, jamais remplacés. Identifiants et dossiers de ce
/// PC, matériel (mémoire, carte graphique), parcours déjà vus, et la tenue (gardée par le site).
const LOCAUX: &[&str] = &[
    "version_vue",
    "raccourci",
    "ancien_dossier",
    "dernier_profil",
    "ram_mo",
    "acceleration_gpu",
    "telemetrie",
    "telemetrie_id",
    "reseau_deconnecte",
    "premium",
    "mode_compte",
    "pseudo_defaut_retire",
    "accueil_fait",
    "arriere_plan_vu",
    "avis_jamais",
    "avis_prochain",
    "cosmetique",
    "chapeau",
    "ailes_brume",
    "ailes_modele",
    "ailes_teinte",
    "ailes_membrane",
    "ailes_os",
    "familier",
    "familier_droite",
    "familier_skin",
    "tenue_at",
    "tenue_en_attente",
];
/// Dates d'un profil, propres à ce PC.
const PROFIL_LOCAUX: &[&str] = &["CreeLe", "DernierLancement"];

static REVEIL: tokio::sync::Notify = tokio::sync::Notify::const_new();
/// Une synchronisation à la fois (la boucle et le bouton « Synchroniser »).
static EN_COURS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Ce que ce PC sait de la dernière synchronisation.
#[derive(Default, Serialize, Deserialize, PartialEq, Debug)]
struct Suivi {
    /// Date (Mistly ID) des données appliquées ou envoyées en dernier
    maj: u64,
    /// Empreinte des données envoyées ou appliquées en dernier
    empreinte: String,
    /// Date (Mistly ID) du choix des statistiques appliqué ou envoyé en dernier
    telemetrie_at: u64,
}

fn chemin() -> std::path::PathBuf {
    paths::data_dir().join(FICHIER)
}

fn lire_suivi() -> Suivi {
    std::fs::read_to_string(chemin())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn ecrire_suivi(s: &Suivi) {
    if let Ok(t) = serde_json::to_string(s) {
        let _ = crate::systeme::fichiers::ecrire_atomique(chemin(), t);
    }
}

/// Oublie la synchronisation (Mist ID déconnecté) : un prochain Mist ID repart de zéro.
pub fn oublier() {
    let _ = std::fs::remove_file(chemin());
}

/// Réglages de ce PC à garder dans le Mist ID (sans `LOCAUX`).
fn reglages_partages() -> Value {
    let mut r = serde_json::to_value(reglages::lire()).unwrap_or_default();
    if let Some(o) = r.as_object_mut() {
        o.retain(|k, _| !LOCAUX.contains(&k.as_str()));
    }
    r
}

fn profils_partages() -> Vec<Value> {
    instances::lister()
        .iter()
        .filter_map(|i| serde_json::to_value(i).ok())
        .map(|mut v| {
            if let Some(o) = v.as_object_mut() {
                o.retain(|k, _| !PROFIL_LOCAUX.contains(&k.as_str()));
            }
            v
        })
        .collect()
}

fn exporter() -> Value {
    json!({ "v": 1, "reglages": reglages_partages(), "profils": profils_partages() })
}

fn empreinte(v: &Value) -> String {
    hex::encode(Sha256::digest(v.to_string().as_bytes()))
}

/// Identifiant de profil sûr pour un nom de dossier (il vient du Mist ID).
fn id_valide(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && !id.starts_with('.')
        && id
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | ' '))
}

/// Applique sur ce PC les réglages venus du Mist ID, sauf `LOCAUX`. Rend le nombre de profils
/// recréés.
fn appliquer(d: &Value) -> usize {
    if let Some(distants) = d["reglages"].as_object() {
        reglages::modifier(|r| {
            // un réglage à la fois : une valeur d'un autre type (launcher plus ancien ou plus
            // récent) est ignorée sans empêcher les autres
            for (k, x) in distants {
                if LOCAUX.contains(&k.as_str()) {
                    continue;
                }
                let mut v = serde_json::to_value(&*r).unwrap_or_default();
                let Some(o) = v.as_object_mut().filter(|o| o.contains_key(k)) else {
                    continue;
                };
                o.insert(k.clone(), x.clone());
                if let Ok(nouveaux) = serde_json::from_value::<reglages::Reglages>(v) {
                    *r = nouveaux;
                }
            }
        });
    }
    let existants: Vec<String> = instances::lister().into_iter().map(|i| i.id).collect();
    let mut recrees = 0;
    for p in d["profils"].as_array().into_iter().flatten() {
        let Ok(i) = serde_json::from_value::<Instance>(p.clone()) else {
            continue;
        };
        if id_valide(&i.id) && !existants.contains(&i.id) && instances::sauver(&i).is_ok() {
            recrees += 1;
        }
    }
    recrees
}

fn systeme() -> &'static str {
    if cfg!(windows) {
        "Windows"
    } else if cfg!(target_os = "macos") {
        "macOS"
    } else {
        "Linux"
    }
}

/// Le bouton « Synchroniser maintenant » (et `mistly://sync`) : le compte Microsoft actif est
/// lié s'il ne l'est pas encore, puis tout est synchronisé, sans attendre la boucle.
pub async fn maintenant() -> Result<(), mistid::MistIdErreur> {
    if mistid::connecte() && account::session().is_some() {
        if let Err(e) = mistid::lier_premium().await {
            journal::info(&format!("Mist ID: premium link failed ({e})"));
        }
    }
    if mistid::connecte() {
        mistid::accorder_pseudos().await?;
    }
    synchroniser().await
}

/// « Synchroniser » sur id.mistly.cc : le launcher attend la demande (une requête qui reste
/// ouverte jusqu'à 45 s), se synchronise dès qu'elle arrive, puis revient attendre (ce retour
/// dit à la page que c'est fait).
async fn attendre_demande() -> Result<bool, mistid::MistIdErreur> {
    let acces = mistid::jeton_acces().await?;
    let r = http::client()
        .get(format!("{}/api/sync/wait", mistid::url()))
        .bearer_auth(&acces)
        .timeout(Duration::from_secs(70))
        .send()
        .await?;
    if !r.status().is_success() {
        return Err(mistid::MistIdErreur::Http(r.status().to_string()));
    }
    let v: Value = r.json().await.map_err(|_| mistid::MistIdErreur::Reponse)?;
    Ok(v["sync"].as_bool() == Some(true))
}

/// Une synchronisation. Rien à faire sans Mist ID.
pub async fn synchroniser() -> Result<(), mistid::MistIdErreur> {
    if !mistid::connecte() {
        return Ok(());
    }
    let _seule = EN_COURS.lock().await;
    let acces = mistid::jeton_acces().await?;
    let url = format!("{}/api/sync", mistid::url());
    let r = http::client()
        .get(&url)
        .bearer_auth(&acces)
        .timeout(Duration::from_secs(15))
        .send()
        .await?;
    if !r.status().is_success() {
        return Err(mistid::MistIdErreur::Http(r.status().to_string()));
    }
    let distant: Value = r.json().await.map_err(|_| mistid::MistIdErreur::Reponse)?;
    let mut suivi = lire_suivi();
    let avant = (suivi.maj, suivi.empreinte.clone(), suivi.telemetrie_at);
    let mut envoi = serde_json::Map::new();

    // statistiques anonymes : le choix le plus récent, fait ici ou sur id.mistly.cc
    let tel_distant = distant["telemetry"].as_bool();
    let tel_at = distant["telemetry_at"].as_u64().unwrap_or(0);
    let tel_local = reglages::lire().telemetrie;
    match (tel_distant, tel_local) {
        (Some(t), _) if tel_at > suivi.telemetrie_at => {
            if tel_local != Some(t) {
                reglages::modifier(|r| r.telemetrie = Some(t));
                journal::info("Mist ID sync: statistics choice applied");
            }
            suivi.telemetrie_at = tel_at;
        }
        (_, Some(t)) if tel_distant != Some(t) => {
            envoi.insert("telemetry".into(), json!(t));
        }
        _ => {}
    }

    // la version de ce launcher, affichée sur id.mistly.cc (envoyée quand elle change)
    let moi = json!({ "version": crate::systeme::app_info::VERSION, "os": systeme() });
    if distant["launcher"] != moi {
        envoi.insert("launcher".into(), moi);
    }

    // réglages et profils
    let mut a_envoyer = None;
    if distant["enabled"].as_bool() == Some(true) {
        let maj = distant["updated"].as_u64().unwrap_or(0);
        if maj > suivi.maj && distant["data"].is_object() {
            let recrees = appliquer(&distant["data"]);
            suivi.maj = maj;
            suivi.empreinte = empreinte(&exporter());
            journal::info(&format!(
                "Mist ID sync: settings applied from the Mist ID ({recrees} profile(s) restored)"
            ));
        } else {
            let d = exporter();
            let e = empreinte(&d);
            if e != suivi.empreinte {
                envoi.insert("data".into(), d);
                envoi.insert("device".into(), json!(systeme()));
                a_envoyer = Some(e);
            }
        }
    }

    if !envoi.is_empty() {
        let r = http::client()
            .put(&url)
            .bearer_auth(&acces)
            .json(&Value::Object(envoi))
            .timeout(Duration::from_secs(20))
            .send()
            .await?;
        if !r.status().is_success() {
            return Err(mistid::MistIdErreur::Http(r.status().to_string()));
        }
        let v: Value = r.json().await.unwrap_or_default();
        if let (Some(e), Some(maj)) = (a_envoyer, v["updated"].as_u64()) {
            suivi.maj = maj;
            suivi.empreinte = e;
            journal::info("Mist ID sync: settings sent");
        }
        if let Some(at) = v["telemetry_at"].as_u64() {
            suivi.telemetrie_at = at;
        }
    }
    if (suivi.maj, suivi.empreinte.clone(), suivi.telemetrie_at) != avant {
        ecrire_suivi(&suivi);
    }
    Ok(())
}

/// Synchronise tout de suite (après une connexion au Mist ID).
pub fn reveiller() {
    REVEIL.notify_one();
}

/// Lance la synchronisation en arrière-plan : au démarrage, toutes les 3 minutes, et après une
/// connexion au Mist ID. Lie aussi le compte Microsoft actif au Mist ID s'il ne l'est pas encore.
pub fn demarrer(contexte: &Contexte) {
    let Some(rt) = &contexte.runtime else {
        return;
    };
    rt.spawn(async {
        loop {
            if !mistid::connecte() {
                tokio::time::sleep(Duration::from_secs(20)).await;
                continue;
            }
            match attendre_demande().await {
                Ok(true) => {
                    journal::info("Mist ID: sync asked from id.mistly.cc");
                    if let Err(e) = maintenant().await {
                        journal::info(&format!("Mist ID sync failed ({e})"));
                    }
                }
                Ok(false) => {}
                // Mistly ID injoignable ou ancienne version : on réessaie plus tard
                Err(_) => tokio::time::sleep(Duration::from_secs(60)).await,
            }
        }
    });
    rt.spawn(async {
        // le temps que le compte Microsoft soit chargé
        let _ = tokio::time::timeout(Duration::from_secs(20), REVEIL.notified()).await;
        let mut erreur_notee = false;
        loop {
            if mistid::connecte() {
                if account::session().is_some() {
                    if let Err(e) = mistid::lier_premium().await {
                        journal::info(&format!("Mist ID: premium link failed ({e})"));
                    }
                }
                if let Err(e) = mistid::accorder_pseudos().await {
                    journal::info(&format!("Mist ID: offline usernames not synced ({e})"));
                }
                match synchroniser().await {
                    Ok(()) => erreur_notee = false,
                    Err(e) if !erreur_notee => {
                        journal::info(&format!("Mist ID sync failed ({e})"));
                        erreur_notee = true;
                    }
                    Err(_) => {}
                }
            }
            let _ = tokio::time::timeout(PERIODE, REVEIL.notified()).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reglages_de_ce_pc_jamais_partages() {
        let dossier =
            std::env::temp_dir().join(format!("mistly-synchro-{}", rand::random::<u32>()));
        let _garde = crate::systeme::contexte::pour_test(&dossier);
        reglages::modifier(|r| {
            r.langue = "de".into();
            r.ram_mo = 6144;
            r.telemetrie_id = "secret-du-pc".into();
        });
        let d = exporter();
        assert_eq!(d["reglages"]["langue"], "de");
        assert!(d["reglages"].get("ram_mo").is_none());
        assert!(d["reglages"].get("telemetrie_id").is_none());
        assert!(!d.to_string().contains("secret-du-pc"));

        // des réglages venus d'ailleurs : la langue change, la mémoire de ce PC non
        let distant = json!({ "v": 1, "reglages": { "langue": "fr", "ram_mo": 1024, "theme": "pas un nombre" }, "profils": [
            { "Id": "survie", "Nom": "Survie", "VersionMc": "1.21.4", "Loader": "fabric" },
            { "Id": "../evasion", "Nom": "X", "VersionMc": "1.21.4" }
        ] });
        let theme = reglages::lire().theme;
        let recrees = appliquer(&distant);
        let r = reglages::lire();
        // « theme » invalide : ignoré, la langue passe quand même
        assert_eq!(r.langue, "fr");
        assert_eq!(r.theme, theme);
        assert_eq!(r.ram_mo, 6144);
        assert_eq!(recrees, 1);
        assert!(instances::trouver("survie").is_some_and(|i| i.version_mc == "1.21.4"));
        assert!(!dossier.join("evasion").exists());
        // déjà là : pas recréé
        assert_eq!(appliquer(&distant), 0);
        let _ = std::fs::remove_dir_all(dossier);
    }

    #[test]
    fn identifiants_de_profil() {
        assert!(id_valide("Survie 1.21"));
        assert!(!id_valide("../x"));
        assert!(!id_valide(".cache"));
        assert!(!id_valide(""));
        assert!(!id_valide("a/b"));
    }
}
