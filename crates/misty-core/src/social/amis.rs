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
//! Amis : une liste gardée sur ce PC (`amis.json`), et qui d'entre eux joue en ce moment avec
//! Misty Client.
//!
//! - Un ami s'ajoute par son pseudo : Mojang donne son UUID et son nom exact.
//! - « En ligne » vient du réseau Mistly (`mistly.cc/api/client/players`), le même que
//!   celui des badges en jeu : le site connaît les joueurs dont Mistly Client ou le launcher a
//!   donné signe de vie depuis moins de 3 minutes (avec la page ouverte pour le launcher). Le
//!   jeton Mistly vient de `reseau` (partagé avec Mistly Client, sinon prouvé par le launcher) :
//!   comptes Microsoft seulement.
//! - Demandes d'ami (`mistly.cc/api/client/friends`, avec le même jeton) : ajouter quelqu'un lui
//!   envoie aussi une demande ; une demande reçue s'accepte ou se refuse sur la page Amis, et
//!   l'ami accepté rejoint la liste. La liste suit celle du site (`synchroniser`) : un ami retiré
//!   ou jamais accepté disparaît.
//! - Messages privés entre amis (`mistly.cc/api/client/messages/<uuid>`, même jeton).

use super::reseau::{self, PageLauncher, API};
use crate::{media::skins, systeme::http, systeme::paths};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

/// Le site n'accepte pas plus de joueurs par demande (comme Misty Client).
const LOT: usize = 100;
/// Un skin d'ami est retéléchargé au plus une fois par jour.
const SKIN_FRAIS: std::time::Duration = std::time::Duration::from_secs(24 * 3600);

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Ami {
    /// UUID avec tirets (comme `UUID.toString()` en Java, ce qu'attend le site)
    pub uuid: String,
    pub nom: String,
}

fn fichier() -> PathBuf {
    paths::data_dir().join("amis.json")
}

fn dossier_tetes() -> PathBuf {
    paths::data_dir().join("amis")
}

// ───────────────────────── Noms ─────────────────────────

/// Noms connus des joueurs (UUID → nom) : le site ne connaît que les joueurs de Mistly, et donne
/// un nom vide pour une demande envoyée à quelqu'un qui ne l'a jamais ouvert.
fn fichier_noms() -> PathBuf {
    dossier_tetes().join("noms.json")
}

fn noms() -> HashMap<String, String> {
    std::fs::read_to_string(fichier_noms())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

/// Garde le nom d'un joueur (rien n'est écrit s'il est déjà connu tel quel).
pub fn retenir_nom(uuid: &str, nom: &str) {
    if nom.is_empty() || !pseudo_valide(nom) {
        return;
    }
    let mut noms = noms();
    if noms.get(uuid).map(String::as_str) == Some(nom) {
        return;
    }
    noms.insert(uuid.to_string(), nom.to_string());
    let _ = std::fs::create_dir_all(dossier_tetes());
    if let Ok(texte) = serde_json::to_string(&noms) {
        let _ = crate::systeme::fichiers::ecrire_atomique(fichier_noms(), texte);
    }
}

/// Nom d'un joueur déjà vu par ce launcher.
pub fn nom_connu(uuid: &str) -> Option<String> {
    noms().remove(uuid)
}

/// Nom actuel d'un joueur chez Mojang (gardé ensuite), None s'il est introuvable.
pub async fn nom_mojang(uuid: &str) -> Option<String> {
    let v = profil_mojang(uuid).await?;
    let nom = v.get("name")?.as_str()?.to_string();
    retenir_nom(uuid, &nom);
    pseudo_valide(&nom).then_some(nom)
}

/// Profil public d'un joueur chez Mojang (nom et textures).
async fn profil_mojang(uuid: &str) -> Option<serde_json::Value> {
    let id = uuid.replace('-', "");
    let url = format!("https://sessionserver.mojang.com/session/minecraft/profile/{id}");
    http::client()
        .get(url)
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?
        .json()
        .await
        .ok()
}

pub fn lire() -> Vec<Ami> {
    std::fs::read_to_string(fichier())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn ecrire(amis: &[Ami]) {
    let _ = std::fs::create_dir_all(paths::data_dir());
    if let Ok(texte) = serde_json::to_string_pretty(amis) {
        let _ = crate::systeme::fichiers::ecrire_atomique(fichier(), texte);
    }
}

/// Résultat d'un ajout.
pub enum Ajout {
    Ajoute(Ami),
    DejaLa,
    Introuvable,
    /// ce Mist ID existe, mais n'a lié aucun compte Minecraft
    SansCompte,
}

/// Nom saisi possible : un nom d'utilisateur Mist ID (`@` facultatif) ou un pseudo Minecraft.
pub fn nom_valide(nom: &str) -> bool {
    let nom = nom.trim();
    crate::auth::mistid::utilisateur_valide(nom) || pseudo_valide(nom)
}

/// Cherche le joueur par son nom d'utilisateur Mist ID (le compte Minecraft qu'il a lié), sinon
/// par son pseudo Minecraft chez Mojang. Il n'entre pas encore dans la liste : avec le réseau
/// Mistly, il y entre quand il accepte la demande (`demander`), sinon avec `ajouter_ami`.
pub async fn ajouter(nom: &str) -> anyhow::Result<Ajout> {
    let nom = nom.trim();
    let mut ami = None;
    if crate::auth::mistid::utilisateur_valide(nom) {
        // Mist ID injoignable : on essaie quand même le pseudo Minecraft
        if let Ok(Some(j)) = crate::auth::mistid::chercher(nom).await {
            let Some((uuid, pseudo)) = j.minecraft else {
                return Ok(Ajout::SansCompte);
            };
            let Some(uuid) = tirets(&uuid) else {
                return Ok(Ajout::Introuvable);
            };
            retenir_nom(&uuid, &pseudo);
            ami = Some(Ami { uuid, nom: pseudo });
        }
    }
    if ami.is_none() {
        let pseudo = nom.trim_start_matches('@');
        if !pseudo_valide(pseudo) {
            return Ok(Ajout::Introuvable);
        }
        ami = chercher(pseudo).await?;
    }
    let Some(ami) = ami else {
        return Ok(Ajout::Introuvable);
    };
    if lire().iter().any(|a| a.uuid == ami.uuid) {
        return Ok(Ajout::DejaLa);
    }
    Ok(Ajout::Ajoute(ami))
}

pub fn retirer(uuid: &str) {
    let mut amis = lire();
    amis.retain(|a| a.uuid != uuid);
    ecrire(&amis);
    let _ = std::fs::remove_file(dossier_tetes().join(format!("{uuid}.png")));
}

/// Pseudo Minecraft possible : 1 à 16 lettres, chiffres ou « _ ».
pub fn pseudo_valide(pseudo: &str) -> bool {
    (1..=16).contains(&pseudo.len())
        && pseudo
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// UUID et nom exact d'un pseudo, None s'il n'existe pas.
async fn chercher(pseudo: &str) -> anyhow::Result<Option<Ami>> {
    #[derive(Deserialize)]
    struct Reponse {
        id: String,
        name: String,
    }
    let url = format!(
        "https://api.mojang.com/users/profiles/minecraft/{}",
        urlencoding::encode(pseudo)
    );
    let r = http::client().get(url).send().await?;
    if r.status() == reqwest::StatusCode::NOT_FOUND || r.status() == reqwest::StatusCode::NO_CONTENT
    {
        return Ok(None);
    }
    let r: Reponse = r.error_for_status()?.json().await?;
    let ami = tirets(&r.id).map(|uuid| Ami { uuid, nom: r.name });
    if let Some(a) = &ami {
        retenir_nom(&a.uuid, &a.nom);
    }
    Ok(ami)
}

/// « 069a79f444e94726a5befca90e38aaf5 » → « 069a79f4-44e9-4726-a5be-fca90e38aaf5 ».
pub fn tirets(id: &str) -> Option<String> {
    let id: String = id
        .chars()
        .filter(|c| *c != '-')
        .collect::<String>()
        .to_lowercase();
    if id.len() != 32 || !id.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    Some(format!(
        "{}-{}-{}-{}-{}",
        &id[0..8],
        &id[8..12],
        &id[12..16],
        &id[16..20],
        &id[20..]
    ))
}

// ───────────────────────── En ligne ─────────────────────────

/// Ce que fait un ami en ligne.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activite {
    /// en jeu avec Mistly Client
    Jeu,
    /// seul le launcher est ouvert, sur cette page
    Launcher(PageLauncher),
}

/// Qui est en ligne en ce moment.
pub enum Etat {
    /// UUID (avec tirets, en minuscules) des amis en ligne → ce qu'ils font
    Connu(HashMap<String, Activite>),
    /// Pas de jeton Mistly (compte hors ligne, ou preuve impossible pour l'instant) : on ne peut
    /// pas savoir.
    SansJeton,
}

pub async fn en_ligne(amis: &[Ami]) -> anyhow::Result<Etat> {
    let mut resultat = HashMap::new();
    for lot in amis.chunks(LOT) {
        let corps =
            serde_json::json!({ "uuids": lot.iter().map(|a| a.uuid.as_str()).collect::<Vec<_>>() });
        let Some(r) =
            reseau::requete(|_| http::client().post(format!("{API}/players")).json(&corps)).await?
        else {
            return Ok(Etat::SansJeton);
        };
        let v: serde_json::Value = r.error_for_status()?.json().await?;
        resultat.extend(activites_du_json(&v));
    }
    Ok(Etat::Connu(resultat))
}

fn activites_du_json(v: &serde_json::Value) -> HashMap<String, Activite> {
    let mut resultat = HashMap::new();
    if let Some(l) = v.get("launcher").and_then(|p| p.as_object()) {
        for (uuid, page) in l {
            if let Some(page) = page.as_str().and_then(PageLauncher::depuis_code) {
                resultat.insert(uuid.to_lowercase(), Activite::Launcher(page));
            }
        }
    }
    if let Some(joueurs) = v.get("players").and_then(|p| p.as_object()) {
        resultat.extend(
            joueurs
                .keys()
                .map(|uuid| (uuid.to_lowercase(), Activite::Jeu)),
        );
    }
    resultat
}

// ───────────────────────── Demandes d'ami ─────────────────────────

/// Les demandes d'ami du compte (site Mistly).
#[derive(Clone, Debug, Default)]
pub struct Demandes {
    /// reçues, à accepter ou refuser
    pub recues: Vec<Ami>,
    /// envoyées, en attente
    pub envoyees: Vec<Ami>,
    /// amis confirmés des deux côtés
    pub amis: Vec<Ami>,
    /// messages non lus, par ami (UUID avec tirets)
    pub non_lus: HashMap<String, u32>,
    /// dernier message non lu de chaque ami (id, texte), pour la notification
    pub derniers: HashMap<String, (u64, String)>,
    /// joueurs de l'équipe Mistly (coche bleue), parmi ceux de la liste et des demandes
    pub staff: HashSet<String>,
    /// amis en commun avec chaque ami (UUID avec tirets), seulement parmi les amis du compte
    pub communs: HashMap<String, Vec<String>>,
}

/// Les joueurs marqués `"staff": true` par le site.
fn staff_du_json(listes: &[&serde_json::Value]) -> HashSet<String> {
    listes
        .iter()
        .filter_map(|l| l.as_array())
        .flatten()
        .filter(|a| a.get("staff").and_then(|s| s.as_bool()) == Some(true))
        .filter_map(|a| tirets(a.get("uuid")?.as_str()?))
        .collect()
}

/// `"mutual": { uuid: [uuid, …] }` : les amis en commun avec chacun (vide sur un ancien site).
fn communs_du_json(v: &serde_json::Value) -> HashMap<String, Vec<String>> {
    v.as_object()
        .map(|o| {
            o.iter()
                .filter_map(|(u, l)| {
                    let communs: Vec<String> = l
                        .as_array()?
                        .iter()
                        .filter_map(|c| tirets(c.as_str()?))
                        .collect();
                    Some((tirets(u)?, communs))
                })
                .filter(|(_, l)| !l.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

fn amis_du_json(v: &serde_json::Value) -> Vec<Ami> {
    v.as_array()
        .map(|l| {
            l.iter()
                .filter_map(|a| {
                    let uuid = tirets(a.get("uuid")?.as_str()?)?;
                    let nom = a
                        .get("name")
                        .and_then(|n| n.as_str())
                        .unwrap_or("")
                        .to_string();
                    // le site ne connaît pas ce joueur : le nom déjà vu par ce launcher
                    let nom = if nom.is_empty() {
                        nom_connu(&uuid).unwrap_or_default()
                    } else {
                        retenir_nom(&uuid, &nom);
                        nom
                    };
                    Some(Ami { uuid, nom })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Les demandes reçues et envoyées. None : pas de jeton Misty (ou refusé).
pub async fn demandes() -> anyhow::Result<Option<Demandes>> {
    let Some(r) = reseau::requete(|_| http::client().get(format!("{API}/friends"))).await? else {
        return Ok(None);
    };
    let v: serde_json::Value = r.error_for_status()?.json().await?;
    Ok(Some(Demandes {
        recues: amis_du_json(&v["incoming"]),
        envoyees: amis_du_json(&v["outgoing"]),
        amis: amis_du_json(&v["friends"]),
        non_lus: v["unread"]
            .as_object()
            .map(|o| {
                o.iter()
                    .filter_map(|(u, n)| Some((tirets(u)?, n.as_u64()? as u32)))
                    .collect()
            })
            .unwrap_or_default(),
        derniers: v["latest"]
            .as_object()
            .map(|o| {
                o.iter()
                    .filter_map(|(u, m)| {
                        Some((
                            tirets(u)?,
                            (m.get("id")?.as_u64()?, m.get("text")?.as_str()?.to_string()),
                        ))
                    })
                    .collect()
            })
            .unwrap_or_default(),
        staff: staff_du_json(&[&v["incoming"], &v["outgoing"], &v["friends"]]),
        communs: communs_du_json(&v["mutual"]),
    }))
}

/// La réponse du site (None : pas de jeton).
async fn envoyer(
    chemin: &str,
    corps: serde_json::Value,
) -> anyhow::Result<Option<reqwest::Response>> {
    let Some(r) = reseau::requete(|_| {
        http::client()
            .post(format!("{API}/friends/{chemin}"))
            .json(&corps)
    })
    .await?
    else {
        return Ok(None);
    };
    Ok(Some(r.error_for_status()?))
}

/// Ce qu'a donné une demande d'ami.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Demande {
    /// pas de jeton Mistly : seulement la liste de ce PC
    SansJeton,
    /// envoyée : il devient ami quand il accepte
    Envoyee,
    /// déjà amis, ou il avait lui aussi demandé : amis tout de suite
    Amis,
}

/// Envoie une demande d'ami (après un ajout). Amis tout de suite : il rejoint la liste.
pub async fn demander(ami: &Ami) -> anyhow::Result<Demande> {
    let Some(r) = envoyer("request", serde_json::json!({ "uuid": ami.uuid })).await? else {
        return Ok(Demande::SansJeton);
    };
    let v: serde_json::Value = r.json().await.unwrap_or_default();
    Ok(match v["status"].as_str() {
        Some("accepted" | "friends") => {
            ajouter_ami(ami.clone());
            Demande::Amis
        }
        _ => Demande::Envoyee,
    })
}

/// Accepte ou refuse une demande reçue ; acceptée, l'ami rejoint la liste.
pub async fn repondre(ami: &Ami, accepter: bool) -> anyhow::Result<()> {
    envoyer(
        "respond",
        serde_json::json!({ "uuid": ami.uuid, "accept": accepter }),
    )
    .await?;
    if accepter {
        ajouter_ami(ami.clone());
    }
    Ok(())
}

/// Retire l'ami (ou annule la demande) aussi sur le site.
pub async fn retirer_du_site(uuid: &str) -> anyhow::Result<()> {
    envoyer("remove", serde_json::json!({ "uuid": uuid })).await?;
    Ok(())
}

/// Ajoute à la liste locale (sans rien demander à Mojang), s'il n'y est pas déjà.
pub fn ajouter_ami(ami: Ami) {
    let mut amis = lire();
    if amis.iter().any(|a| a.uuid == ami.uuid) {
        return;
    }
    amis.push(ami);
    amis.sort_by_key(|a| a.nom.to_lowercase());
    ecrire(&amis);
}

/// La liste locale devient celle du site (amis confirmés des deux côtés) : un ami retiré sur un
/// autre PC, ou une demande jamais acceptée, n'y reste pas. Les noms connus ici remplacent un nom
/// que le site n'a pas. Renvoie la nouvelle liste.
pub fn synchroniser(serveur: &[Ami]) -> Vec<Ami> {
    let locaux = lire();
    let mut amis: Vec<Ami> = serveur
        .iter()
        .map(|a| {
            let nom = if a.nom.is_empty() {
                locaux
                    .iter()
                    .find(|l| l.uuid == a.uuid)
                    .map(|l| l.nom.clone())
                    .unwrap_or_default()
            } else {
                a.nom.clone()
            };
            Ami {
                uuid: a.uuid.clone(),
                nom,
            }
        })
        .filter(|a| !a.nom.is_empty())
        .collect();
    amis.sort_by_key(|a| a.nom.to_lowercase());
    if amis != locaux {
        // les têtes des anciens amis ne servent plus
        for parti in locaux
            .iter()
            .filter(|l| !amis.iter().any(|a| a.uuid == l.uuid))
        {
            let _ = std::fs::remove_file(dossier_tetes().join(format!("{}.png", parti.uuid)));
        }
        ecrire(&amis);
    }
    amis
}

// ───────────────────────── Messages privés ─────────────────────────

/// Un message d'une conversation.
#[derive(Clone, Debug, PartialEq)]
pub struct MessageChat {
    pub id: u64,
    /// UUID (avec tirets) de l'auteur
    pub de: String,
    pub texte: String,
    /// secondes depuis 1970
    pub date: u64,
}

/// Longueur d'un message (le site coupe au-delà).
pub const MAX_MESSAGE: usize = 500;

/// Résultat d'un envoi.
pub enum EnvoiChat {
    Envoye,
    /// trop de messages d'un coup : secondes à attendre avant le prochain (donné par le site)
    TropVite(u64),
    /// pas de jeton, ou plus amis
    Refuse,
}

/// Une conversation lue sur le site.
pub struct Conversation {
    pub messages: Vec<MessageChat>,
    /// dernier message que l'ami a lu (0 : inconnu, ou confirmations de lecture coupées)
    pub vu: u64,
    /// messages supprimés par leur auteur (à retirer de l'affichage)
    pub supprimes: Vec<u64>,
    /// l'ami est en train d'écrire
    pub ecrit: bool,
}

/// Les messages avec cet ami, après `apres` (0 : les derniers). La lecture les marque comme lus.
/// None : pas de jeton, ou plus amis.
pub async fn messages(uuid: &str, apres: u64) -> anyhow::Result<Option<Conversation>> {
    // confirmations de lecture coupées : l'ami ne voit pas qu'on a lu, et on ne voit pas les siennes
    let confirmations = u8::from(crate::systeme::reglages::lire().confirmations_lecture);
    let Some(r) = reseau::requete(|_| {
        http::client().get(format!(
            "{API}/messages/{uuid}?after={apres}&receipts={confirmations}"
        ))
    })
    .await?
    else {
        return Ok(None);
    };
    if r.status() == reqwest::StatusCode::FORBIDDEN {
        return Ok(None);
    }
    let v: serde_json::Value = r.error_for_status()?.json().await?;
    Ok(Some(Conversation {
        messages: messages_du_json(&v["messages"]),
        vu: v["seen"].as_u64().unwrap_or(0),
        supprimes: v["deleted"]
            .as_array()
            .map(|l| l.iter().filter_map(|i| i.as_u64()).collect())
            .unwrap_or_default(),
        ecrit: v["typing"].as_bool().unwrap_or(false),
    }))
}

fn messages_du_json(v: &serde_json::Value) -> Vec<MessageChat> {
    v.as_array()
        .map(|l| {
            l.iter()
                .filter_map(|m| {
                    Some(MessageChat {
                        id: m.get("id")?.as_u64()?,
                        de: tirets(m.get("from")?.as_str()?)?,
                        texte: m.get("text")?.as_str()?.to_string(),
                        date: m.get("date").and_then(|d| d.as_u64()).unwrap_or(0),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// L'erreur vient du réseau (pas de connexion, délai dépassé, site injoignable).
pub fn hors_ligne(e: &anyhow::Error) -> bool {
    e.chain()
        .filter_map(|c| c.downcast_ref::<reqwest::Error>())
        .any(|r| r.is_connect() || r.is_timeout() || r.is_request())
}

/// Dit au site qu'on écrit à cet ami (« en train d'écrire » chez lui pendant quelques secondes).
/// Pas avec les confirmations de lecture coupées : c'est le même genre d'information.
pub async fn signaler_ecriture(uuid: &str) {
    if !crate::systeme::reglages::lire().confirmations_lecture {
        return;
    }
    let _ = reseau::requete(|_| http::client().post(format!("{API}/messages/{uuid}/typing"))).await;
}

/// Envoie un message à cet ami.
pub async fn ecrire_message(uuid: &str, texte: &str) -> anyhow::Result<EnvoiChat> {
    let texte: String = texte.trim().chars().take(MAX_MESSAGE).collect();
    let corps = serde_json::json!({ "text": texte });
    let Some(r) = reseau::requete(|_| {
        http::client()
            .post(format!("{API}/messages/{uuid}"))
            .json(&corps)
    })
    .await?
    else {
        return Ok(EnvoiChat::Refuse);
    };
    Ok(match r.status() {
        reqwest::StatusCode::TOO_MANY_REQUESTS => {
            // en-tête Retry-After, ou `retry_after` dans la réponse ; 10 s sinon
            let entete = r
                .headers()
                .get(reqwest::header::RETRY_AFTER)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.trim().parse::<u64>().ok());
            let corps = r.json::<serde_json::Value>().await.ok();
            let delai = entete
                .or_else(|| corps.as_ref().and_then(|c| c["retry_after"].as_u64()))
                .unwrap_or(10)
                .clamp(1, 600);
            EnvoiChat::TropVite(delai)
        }
        reqwest::StatusCode::UNAUTHORIZED | reqwest::StatusCode::FORBIDDEN => EnvoiChat::Refuse,
        _ => {
            r.error_for_status()?;
            EnvoiChat::Envoye
        }
    })
}

/// Supprime un de ses messages (chez soi et chez l'ami). false : déjà supprimé, ou plus amis.
pub async fn supprimer_message(uuid: &str, id: u64) -> anyhow::Result<bool> {
    let Some(r) =
        reseau::requete(|_| http::client().delete(format!("{API}/messages/{uuid}/{id}"))).await?
    else {
        return Ok(false);
    };
    if r.status() == reqwest::StatusCode::NOT_FOUND || r.status() == reqwest::StatusCode::FORBIDDEN
    {
        return Ok(false);
    }
    r.error_for_status()?;
    Ok(true)
}

/// UUID du compte de ce PC pour le réseau Mistly (le compte Microsoft actif), pour savoir quels
/// messages sont les siens.
pub fn moi() -> Option<String> {
    reseau::compte()
}

// ───────────────────────── Têtes ─────────────────────────

/// Tête 64 × 64 d'un ami, depuis son skin (gardé un jour sur le disque).
pub async fn tete(uuid: &str) -> Option<image::RgbaImage> {
    let chemin = dossier_tetes().join(format!("{uuid}.png"));
    let frais = std::fs::metadata(&chemin)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|age| age < SKIN_FRAIS);
    if !frais {
        if let Some(png) = telecharger_skin(uuid).await {
            let _ = std::fs::create_dir_all(dossier_tetes());
            let _ = std::fs::write(&chemin, &png);
        }
    }
    // même périmé (Mojang injoignable), l'ancien skin vaut mieux que rien
    let png = std::fs::read(&chemin).ok()?;
    skins::rendre_tete(&png)
}

async fn telecharger_skin(uuid: &str) -> Option<Vec<u8>> {
    let v = profil_mojang(uuid).await?;
    // le profil donne aussi le nom : gardé pour les demandes que le site donne sans nom
    if let Some(nom) = v.get("name").and_then(|n| n.as_str()) {
        retenir_nom(uuid, nom);
    }
    let valeur = v
        .get("properties")?
        .as_array()?
        .iter()
        .find(|p| p.get("name").and_then(|n| n.as_str()) == Some("textures"))?
        .get("value")?
        .as_str()?;
    let textures: serde_json::Value = serde_json::from_slice(&base64(valeur)?).ok()?;
    let url = textures
        .get("textures")?
        .get("SKIN")?
        .get("url")?
        .as_str()?;
    skins::telecharger(url).await.ok()
}

/// Décodage base64 standard (les textures de Mojang), sans dépendance de plus.
fn base64(texte: &str) -> Option<Vec<u8>> {
    let valeur = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let octets: Vec<u8> = texte
        .bytes()
        .filter(|c| !c.is_ascii_whitespace() && *c != b'=')
        .collect();
    let mut sortie = Vec::with_capacity(octets.len() * 3 / 4);
    for bloc in octets.chunks(4) {
        let mut n = 0u32;
        for (i, c) in bloc.iter().enumerate() {
            n |= valeur(*c)? << (18 - 6 * i);
        }
        sortie.push((n >> 16) as u8);
        if bloc.len() > 2 {
            sortie.push((n >> 8) as u8);
        }
        if bloc.len() > 3 {
            sortie.push(n as u8);
        }
    }
    Some(sortie)
}

#[cfg(test)]
mod tests {

    #[test]
    fn lit_les_demandes_du_site() {
        let d = std::env::temp_dir().join(format!("misty-test-amis-{}", std::process::id()));
        let _garde = crate::systeme::contexte::pour_test(&d);
        let v = serde_json::json!([
            { "uuid": "ec561538f3fd461daff5086b22154bce", "name": "Alex" },
            { "uuid": "pas-un-uuid", "name": "?" }
        ]);
        let l = amis_du_json(&v);
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].uuid, "ec561538-f3fd-461d-aff5-086b22154bce");
        assert_eq!(l[0].nom, "Alex");
        // plus tard, le site ne donne plus de nom (joueur qui n'a jamais ouvert Mistly) : le nom
        // déjà vu est repris, au lieu d'un morceau d'UUID
        let v = serde_json::json!([{ "uuid": "ec561538f3fd461daff5086b22154bce", "name": "" }]);
        assert_eq!(amis_du_json(&v)[0].nom, "Alex");
        let v = serde_json::json!([{ "uuid": "aaaa0000000000000000000000000009", "name": "" }]);
        assert_eq!(amis_du_json(&v)[0].nom, "");
        let _ = std::fs::remove_dir_all(&d);
    }

    use super::*;

    #[test]
    fn lit_les_amis_en_commun() {
        let v = serde_json::json!({
            "ec561538f3fd461daff5086b22154bce": ["8667ba71-b85a-4004-af54-457a9734eed7", "pas-un-uuid"],
            "aaaa0000000000000000000000000001": [],
            "pas-un-uuid": ["8667ba71b85a4004af54457a9734eed7"]
        });
        let c = communs_du_json(&v);
        assert_eq!(c.len(), 1);
        assert_eq!(
            c["ec561538-f3fd-461d-aff5-086b22154bce"],
            vec!["8667ba71-b85a-4004-af54-457a9734eed7".to_string()]
        );
        // un site qui ne les donne pas encore : aucun
        assert!(communs_du_json(&serde_json::Value::Null).is_empty());
    }

    #[test]
    fn lit_qui_est_en_ligne() {
        let v = serde_json::json!({
            "players": { "AAAA0000-0000-0000-0000-000000000001": { "cosmetic": "" } },
            "launcher": {
                "aaaa0000-0000-0000-0000-000000000002": "servers",
                "aaaa0000-0000-0000-0000-000000000003": "inconnue"
            }
        });
        let a = activites_du_json(&v);
        assert_eq!(a.len(), 2);
        assert_eq!(a["aaaa0000-0000-0000-0000-000000000001"], Activite::Jeu);
        assert_eq!(
            a["aaaa0000-0000-0000-0000-000000000002"],
            Activite::Launcher(PageLauncher::Serveurs)
        );
    }

    #[test]
    fn lit_les_messages_du_site() {
        let v = serde_json::json!([
            { "id": 3, "from": "ec561538f3fd461daff5086b22154bce", "text": "salut", "date": 10 },
            { "id": 4, "text": "sans auteur" }
        ]);
        let l = messages_du_json(&v);
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].de, "ec561538-f3fd-461d-aff5-086b22154bce");
        assert_eq!(l[0].texte, "salut");
    }

    #[test]
    fn uuid_avec_tirets() {
        assert_eq!(
            tirets("069a79f444e94726a5befca90e38aaf5").as_deref(),
            Some("069a79f4-44e9-4726-a5be-fca90e38aaf5")
        );
        assert_eq!(
            tirets("069A79F4-44E9-4726-A5BE-FCA90E38AAF5").as_deref(),
            Some("069a79f4-44e9-4726-a5be-fca90e38aaf5")
        );
        assert!(tirets("pas-un-uuid").is_none());
    }

    #[test]
    fn decodage_base64() {
        assert_eq!(base64("TWlzdHk=").unwrap(), b"Misty");
        assert_eq!(base64("TWlzdHkh").unwrap(), b"Misty!");
    }

    #[test]
    fn pseudos() {
        assert!(pseudo_valide("Ender_Mythex"));
        assert!(!pseudo_valide(""));
        assert!(!pseudo_valide("un pseudo"));
        assert!(!pseudo_valide("abcdefghijklmnopq"));
    }
}
