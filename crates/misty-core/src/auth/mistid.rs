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
//! Mist ID (`id.mistly.cc`, repo Mistly-MC/Mistly-ID) : le compte Mistly, connecté avec Google
//! ou Discord. Il donne le réseau Mistly (amis, messages) aux comptes Minecraft hors ligne.
//!
//! Connexion (OAuth 2.0 pour applications natives, RFC 8252) : le launcher écoute sur
//! `127.0.0.1:<port libre>`, ouvre le navigateur sur `id.mistly.cc/oauth/authorize` avec un défi
//! PKCE (S256) et un `state` aléatoire, puis reçoit le code sur `/callback` et l'échange contre :
//! - un jeton d'accès (15 min), gardé **en mémoire seulement** ;
//! - un jeton de rafraîchissement (60 jours, remplacé à chaque usage), gardé dans le **coffre du
//!   système** (entrée « msa-mistid.Misty »). Si le coffre le refuse, il n'est gardé nulle part
//!   (le joueur se reconnectera au prochain lancement) : jamais dans un fichier en clair.
//!
//! `mistid.json` (dossier de données) ne garde que ce qui n'est pas secret : l'identifiant, le
//! nom et les pseudos hors ligne liés.

use crate::auth::coffre::{self, Secrets};
use crate::systeme::{http, paths};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use futures::StreamExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

pub const CLIENT: &str = "mistly-launcher";
/// Entrée du coffre (à côté des comptes Microsoft, « msa-<uuid> »).
const ENTREE: &str = "mistid";
/// Temps laissé au joueur pour se connecter dans le navigateur.
const ATTENTE_NAVIGATEUR: Duration = Duration::from_secs(5 * 60);

/// Adresse de Mistly ID (`MISTY_MISTID_URL` pour essayer un serveur local).
pub fn url() -> String {
    std::env::var("MISTY_MISTID_URL")
        .ok()
        .filter(|u| u.starts_with("https://") || u.starts_with("http://127.0.0.1:"))
        .unwrap_or_else(|| "https://id.mistly.cc".into())
        .trim_end_matches('/')
        .to_string()
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Profil {
    pub id: String,
    pub nom: String,
    #[serde(default)]
    pub pseudos: Vec<String>,
    /// UUID (avec tirets) des comptes Minecraft premium liés, prouvés chez Mojang
    #[serde(default)]
    pub premium: Vec<String>,
    /// Nom d'utilisateur (`@nom`, en minuscules) : celui que les amis cherchent
    #[serde(default)]
    pub utilisateur: String,
}

#[derive(Debug, thiserror::Error)]
pub enum MistIdErreur {
    #[error("connexion annulée")]
    Annulee,
    #[error("le navigateur n'a pas répondu à temps")]
    Delai,
    #[error("connexion refusée dans le navigateur")]
    Refusee,
    #[error("réponse inattendue de Mistly ID")]
    Reponse,
    #[error("pas connecté à Mist ID")]
    NonConnecte,
    #[error("ce pseudo est celui d'un compte Minecraft premium")]
    PseudoPremium,
    #[error("ce pseudo est déjà lié à un autre Mist ID")]
    PseudoPris,
    #[error("ce Mist ID a déjà 3 pseudos")]
    TropDePseudos,
    #[error("Mistly ID : {0}")]
    Http(String),
    #[error("{0}")]
    Io(#[from] std::io::Error),
}

impl MistIdErreur {
    /// Clé de traduction du message montré au joueur.
    pub fn cle(&self) -> &'static str {
        match self {
            MistIdErreur::PseudoPremium => "MistId_Pseudo_Premium",
            MistIdErreur::PseudoPris => "MistId_Pseudo_Pris",
            MistIdErreur::TropDePseudos => "MistId_Pseudo_Trop",
            MistIdErreur::Refusee | MistIdErreur::Annulee => "MistId_Annulee",
            _ => "MistId_Echec",
        }
    }
}

impl From<reqwest::Error> for MistIdErreur {
    fn from(e: reqwest::Error) -> Self {
        MistIdErreur::Http(e.without_url().to_string())
    }
}

/// Pseudos hors ligne que Mistly ID a refusé de lier pendant ce lancement.
static REFUSES: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// Jeton d'accès en mémoire, et quand il expire.
static ACCES: Mutex<Option<(String, Instant)>> = Mutex::new(None);
/// Jeton de rafraîchissement, quand le coffre du système n'en veut pas (gardé le temps du lancement).
static RAFRAICHISSEMENT: Mutex<Option<String>> = Mutex::new(None);
/// Une connexion en cours dans le navigateur peut être annulée.
static ANNULER: tokio::sync::Notify = tokio::sync::Notify::const_new();
/// Un seul échange de jeton à la fois (le jeton de rafraîchissement change à chaque usage).
static ECHANGE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn fichier() -> std::path::PathBuf {
    paths::data_dir().join("mistid.json")
}

/// Le Mist ID connecté sur ce PC.
pub fn profil() -> Option<Profil> {
    let texte = std::fs::read_to_string(fichier()).ok()?;
    serde_json::from_str::<Profil>(&texte)
        .ok()
        .filter(|p| !p.id.is_empty())
}

pub fn connecte() -> bool {
    profil().is_some()
}

fn ecrire_profil(p: &Profil) {
    if let Ok(t) = serde_json::to_string(p) {
        let _ = crate::systeme::fichiers::ecrire_atomique(fichier(), t);
    }
}

fn lire_rafraichissement() -> Option<String> {
    if let Some(r) = RAFRAICHISSEMENT.lock().unwrap().clone() {
        return Some(r);
    }
    coffre::coffre()
        .lire(ENTREE)
        .map(|s| s.refresh_token)
        .filter(|r| !r.is_empty())
}

fn ecrire_rafraichissement(r: &str) {
    let secrets = Secrets {
        refresh_token: r.to_string(),
        mc_token: String::new(),
    };
    if coffre::coffre().ecrire(ENTREE, &secrets).is_ok() {
        *RAFRAICHISSEMENT.lock().unwrap() = None;
    } else {
        *RAFRAICHISSEMENT.lock().unwrap() = Some(r.to_string());
    }
}

/// Oublie le Mist ID sur ce PC (sans prévenir le serveur).
fn oublier() {
    coffre::coffre().supprimer(ENTREE);
    *RAFRAICHISSEMENT.lock().unwrap() = None;
    *ACCES.lock().unwrap() = None;
    let _ = std::fs::remove_file(fichier());
    crate::auth::synchro::oublier();
}

/// Vérificateur PKCE (64 caractères base64url) et son défi S256.
fn pkce() -> (String, String) {
    let verifieur = URL_SAFE_NO_PAD.encode(rand::random::<[u8; 48]>());
    let defi = URL_SAFE_NO_PAD.encode(Sha256::digest(verifieur.as_bytes()));
    (verifieur, defi)
}

fn encoder(texte: &str) -> String {
    urlencoding::encode(texte).into_owned()
}

/// Les paramètres de la requête `GET /callback?…` (première ligne HTTP).
fn parametres(ligne: &str) -> Option<Vec<(String, String)>> {
    let mut morceaux = ligne.split_whitespace();
    if morceaux.next()? != "GET" {
        return None;
    }
    let cible = morceaux.next()?;
    let (chemin, requete) = cible.split_once('?').unwrap_or((cible, ""));
    if chemin != "/callback" {
        return None;
    }
    Some(
        requete
            .split('&')
            .filter_map(|p| p.split_once('='))
            .filter_map(|(k, v)| {
                Some((
                    urlencoding::decode(k).ok()?.into_owned(),
                    urlencoding::decode(v).ok()?.into_owned(),
                ))
            })
            .collect(),
    )
}

/// Réponse au navigateur : il repart sur le profil Mist ID, qui dit que le launcher est connecté
/// (ou sur le profil seul si le joueur a refusé). `no-referrer` : l'adresse avec le code ne part pas.
fn page_navigateur(ok: bool) -> String {
    let cible = format!("{}/{}", url(), if ok { "?msg=launcher" } else { "" });
    format!(
        "HTTP/1.1 303 See Other\r\nLocation: {cible}\r\nContent-Length: 0\r\n\
         Cache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n"
    )
}

/// Attend le retour du navigateur sur `/callback` : (code, state). Les connexions sont servies en
/// même temps : un navigateur en ouvre souvent une d'avance, sans rien y envoyer, et elle retardait
/// la connexion de 5 secondes.
async fn attendre_retour(
    ecoute: tokio::net::TcpListener,
    etat: &str,
) -> Result<String, MistIdErreur> {
    const EN_MEME_TEMPS: usize = 32;
    let mut requetes = futures::stream::FuturesUnordered::new();
    loop {
        tokio::select! {
            connexion = ecoute.accept(), if requetes.len() < EN_MEME_TEMPS => {
                requetes.push(repondre_retour(connexion?.0, etat));
            }
            // une requête sans le retour attendu (None) : les autres continuent
            Some(reponse) = requetes.next(), if !requetes.is_empty() => {
                if let Some(resultat) = reponse {
                    return resultat;
                }
            }
        }
    }
}

/// Une connexion du navigateur. Some : le retour attendu ; None : autre chose (favicon : 404), on
/// continue d'attendre.
async fn repondre_retour(
    mut flux: tokio::net::TcpStream,
    etat: &str,
) -> Option<Result<String, MistIdErreur>> {
    let mut tampon = vec![0u8; 8192];
    let mut lu = 0;
    // la première ligne suffit ; une requête trop lente ou trop longue est ignorée
    let lecture = tokio::time::timeout(Duration::from_secs(5), async {
        while lu < tampon.len() {
            let n = flux.read(&mut tampon[lu..]).await?;
            if n == 0 {
                break;
            }
            lu += n;
            if tampon[..lu].windows(2).any(|w| w == b"\r\n") {
                break;
            }
        }
        Ok::<_, std::io::Error>(())
    })
    .await;
    if !matches!(lecture, Ok(Ok(()))) {
        return None;
    }
    let texte = String::from_utf8_lossy(&tampon[..lu]);
    let premiere = texte.lines().next().unwrap_or("");
    let Some(p) = parametres(premiere) else {
        let _ = flux
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await;
        return None;
    };
    let valeur = |nom: &str| p.iter().find(|(k, _)| k == nom).map(|(_, v)| v.clone());
    // un autre `state` : pas notre demande (une page qui viserait le port), on continue d'attendre
    if !valeur("state").is_some_and(|s| egal(&s, etat)) {
        let _ = flux
            .write_all(
                b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            )
            .await;
        return None;
    }
    let code = valeur("code");
    let _ = flux
        .write_all(page_navigateur(code.is_some()).as_bytes())
        .await;
    let _ = flux.shutdown().await;
    Some(code.ok_or(MistIdErreur::Refusee))
}

/// Comparaison en temps constant.
fn egal(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |acc, (x, y)| acc | (x ^ y))
            == 0
}

#[derive(Deserialize)]
struct Jetons {
    access_token: String,
    expires_in: Option<u64>,
    refresh_token: Option<String>,
}

fn garder(j: &Jetons) {
    let duree = Duration::from_secs(j.expires_in.unwrap_or(900).clamp(60, 3600));
    *ACCES.lock().unwrap() = Some((j.access_token.clone(), Instant::now() + duree));
    if let Some(r) = &j.refresh_token {
        ecrire_rafraichissement(r);
    }
}

async fn jetons(corps: String) -> Result<Jetons, MistIdErreur> {
    let r = http::client()
        .post(format!("{}/oauth/token", url()))
        .header("content-type", "application/x-www-form-urlencoded")
        .body(corps)
        .timeout(Duration::from_secs(15))
        .send()
        .await?;
    if r.status() == reqwest::StatusCode::BAD_REQUEST
        || r.status() == reqwest::StatusCode::UNAUTHORIZED
    {
        return Err(MistIdErreur::NonConnecte);
    }
    if !r.status().is_success() {
        return Err(MistIdErreur::Http(r.status().to_string()));
    }
    r.json().await.map_err(|_| MistIdErreur::Reponse)
}

/// Connexion dans le navigateur. Rend le profil, gardé dans `mistid.json`.
pub async fn connecter() -> Result<Profil, MistIdErreur> {
    let ecoute = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await?;
    let port = ecoute.local_addr()?.port();
    let retour = format!("http://127.0.0.1:{port}/callback");
    let (verifieur, defi) = pkce();
    let etat = URL_SAFE_NO_PAD.encode(rand::random::<[u8; 24]>());
    let adresse = format!(
        "{}/oauth/authorize?response_type=code&client_id={CLIENT}&redirect_uri={}&state={etat}\
         &code_challenge={defi}&code_challenge_method=S256",
        url(),
        encoder(&retour)
    );
    crate::systeme::journal::info("Mist ID: sign-in opened in the browser");
    let _ = open::that_detached(&adresse);
    let code = tokio::select! {
        r = tokio::time::timeout(ATTENTE_NAVIGATEUR, attendre_retour(ecoute, &etat)) => match r {
            Ok(r) => r?,
            Err(_) => return Err(MistIdErreur::Delai),
        },
        _ = ANNULER.notified() => return Err(MistIdErreur::Annulee),
    };
    let corps = format!(
        "grant_type=authorization_code&client_id={CLIENT}&code={}&redirect_uri={}&code_verifier={verifieur}",
        encoder(&code),
        encoder(&retour)
    );
    let _verrou = ECHANGE.lock().await;
    let j = jetons(corps).await?;
    garder(&j);
    let p = moi(&j.access_token).await?;
    ecrire_profil(&p);
    crate::systeme::journal::info("Mist ID: signed in");
    // compte premium lié et réglages synchronisés tout de suite (auth::synchro)
    crate::auth::synchro::reveiller();
    Ok(p)
}

/// Annule une connexion en cours dans le navigateur.
pub fn annuler_connexion() {
    ANNULER.notify_waiters();
}

async fn moi(acces: &str) -> Result<Profil, MistIdErreur> {
    let r = http::client()
        .get(format!("{}/api/me", url()))
        .bearer_auth(acces)
        .timeout(Duration::from_secs(10))
        .send()
        .await?;
    if !r.status().is_success() {
        return Err(MistIdErreur::Http(r.status().to_string()));
    }
    let v: serde_json::Value = r.json().await.map_err(|_| MistIdErreur::Reponse)?;
    Ok(Profil {
        id: v["id"].as_str().ok_or(MistIdErreur::Reponse)?.to_string(),
        nom: v["name"].as_str().unwrap_or("").to_string(),
        utilisateur: v["username"].as_str().unwrap_or("").to_string(),
        pseudos: v["minecraft"]
            .as_array()
            .map(|l| {
                l.iter()
                    .filter_map(|m| m["name"].as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default(),
        premium: v["premium"]
            .as_array()
            .map(|l| {
                l.iter()
                    .filter_map(|m| m["uuid"].as_str().map(str::to_ascii_lowercase))
                    .collect()
            })
            .unwrap_or_default(),
    })
}

/// Un joueur trouvé par son nom d'utilisateur Mist ID (ajout d'un ami).
#[derive(Clone, Debug, PartialEq)]
pub struct Joueur {
    pub utilisateur: String,
    /// Le compte Minecraft qui le représente sur le réseau Mistly (UUID avec tirets, pseudo) ;
    /// None s'il n'en a lié aucun
    pub minecraft: Option<(String, String)>,
}

/// Nom d'utilisateur Mist ID possible (`@` facultatif) : 3 à 20 caractères `a-z`, `0-9`, `_`, `.`.
pub fn utilisateur_valide(nom: &str) -> bool {
    let n = nom.trim().trim_start_matches('@');
    (3..=20).contains(&n.len())
        && n.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')
}

/// Cherche un joueur par son nom d'utilisateur Mist ID (`GET /api/users/{nom}`, public).
/// Ok(None) : aucun Mist ID de ce nom.
pub async fn chercher(nom: &str) -> Result<Option<Joueur>, MistIdErreur> {
    let nom = nom.trim().trim_start_matches('@').to_ascii_lowercase();
    if !utilisateur_valide(&nom) {
        return Ok(None);
    }
    let r = http::client()
        .get(format!("{}/api/users/{}", url(), urlencoding::encode(&nom)))
        .timeout(Duration::from_secs(10))
        .send()
        .await?;
    if r.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !r.status().is_success() {
        return Err(MistIdErreur::Http(r.status().to_string()));
    }
    let v: serde_json::Value = r.json().await.map_err(|_| MistIdErreur::Reponse)?;
    Ok(Some(Joueur {
        utilisateur: v["username"].as_str().unwrap_or(&nom).to_string(),
        minecraft: match (
            v["minecraft"]["uuid"].as_str(),
            v["minecraft"]["name"].as_str(),
        ) {
            (Some(u), Some(n)) => Some((u.to_ascii_lowercase(), n.to_string())),
            _ => None,
        },
    }))
}

/// Un jeton d'accès valide (au moins une minute devant lui), renouvelé si besoin.
pub async fn jeton_acces() -> Result<String, MistIdErreur> {
    if !connecte() {
        return Err(MistIdErreur::NonConnecte);
    }
    let frais = |a: &Option<(String, Instant)>| {
        a.as_ref()
            .filter(|(_, fin)| *fin > Instant::now() + Duration::from_secs(60))
            .map(|(j, _)| j.clone())
    };
    if let Some(j) = frais(&ACCES.lock().unwrap()) {
        return Ok(j);
    }
    let _verrou = ECHANGE.lock().await;
    if let Some(j) = frais(&ACCES.lock().unwrap()) {
        return Ok(j);
    }
    let Some(r) = lire_rafraichissement() else {
        oublier();
        return Err(MistIdErreur::NonConnecte);
    };
    let corps = format!(
        "grant_type=refresh_token&client_id={CLIENT}&refresh_token={}",
        encoder(&r)
    );
    match jetons(corps).await {
        Ok(j) => {
            garder(&j);
            Ok(j.access_token)
        }
        // jeton refusé (révoqué, banni, expiré) : ce PC n'est plus connecté
        Err(MistIdErreur::NonConnecte) => {
            crate::systeme::journal::info("Mist ID: sign-in expired");
            oublier();
            Err(MistIdErreur::NonConnecte)
        }
        Err(e) => Err(e),
    }
}

/// Lie ce pseudo hors ligne au Mist ID (vérifié par Mistly ID : pas un compte premium, pas pris).
pub async fn lier_pseudo(pseudo: &str) -> Result<(), MistIdErreur> {
    if profil().is_some_and(|p| p.pseudos.iter().any(|x| x.eq_ignore_ascii_case(pseudo))) {
        return Ok(());
    }
    let acces = jeton_acces().await?;
    let r = http::client()
        .post(format!("{}/api/minecraft", url()))
        .bearer_auth(&acces)
        .json(&serde_json::json!({ "name": pseudo }))
        .timeout(Duration::from_secs(20))
        .send()
        .await?;
    let statut = r.status();
    let v: serde_json::Value = r.json().await.unwrap_or_default();
    if !statut.is_success() {
        return Err(match v["error"].as_str() {
            Some("premium") => MistIdErreur::PseudoPremium,
            Some("taken") => MistIdErreur::PseudoPris,
            Some("too_many") => MistIdErreur::TropDePseudos,
            _ => MistIdErreur::Http(statut.to_string()),
        });
    }
    if let Some(j) = v["access_token"].as_str() {
        let duree = Duration::from_secs(v["expires_in"].as_u64().unwrap_or(900).clamp(60, 3600));
        *ACCES.lock().unwrap() = Some((j.to_string(), Instant::now() + duree));
    }
    if let Some(mut p) = profil() {
        p.pseudos.push(pseudo.to_string());
        ecrire_profil(&p);
    }
    Ok(())
}

/// Retire ce pseudo hors ligne du Mist ID (le joueur l'a supprimé de ses comptes).
pub async fn delier_pseudo(pseudo: &str) -> Result<(), MistIdErreur> {
    if !profil().is_some_and(|p| p.pseudos.iter().any(|x| x.eq_ignore_ascii_case(pseudo))) {
        return Ok(());
    }
    let acces = jeton_acces().await?;
    let r = http::client()
        .delete(format!("{}/api/minecraft", url()))
        .bearer_auth(&acces)
        .json(&serde_json::json!({ "name": pseudo }))
        .timeout(Duration::from_secs(20))
        .send()
        .await?;
    if !r.status().is_success() {
        return Err(MistIdErreur::Http(r.status().to_string()));
    }
    let v: serde_json::Value = r.json().await.unwrap_or_default();
    if let Some(j) = v["access_token"].as_str() {
        let duree = Duration::from_secs(v["expires_in"].as_u64().unwrap_or(900).clamp(60, 3600));
        *ACCES.lock().unwrap() = Some((j.to_string(), Instant::now() + duree));
    }
    if let Some(mut p) = profil() {
        p.pseudos.retain(|x| !x.eq_ignore_ascii_case(pseudo));
        ecrire_profil(&p);
    }
    Ok(())
}

/// Les comptes hors ligne de ce launcher et ceux du Mist ID, accordés : un pseudo ajouté sur
/// id.mistly.cc (ou un autre PC) arrive ici, un pseudo retiré là-bas part d'ici, et un pseudo
/// ajouté ici sans Mist ID est lié s'il est libre. `connus` : les pseudos du Mist ID à la
/// dernière fois (avant `actualiser`).
pub async fn accorder_pseudos() -> Result<(), MistIdErreur> {
    let connus = profil().map(|p| p.pseudos).unwrap_or_default();
    let distant = actualiser().await?.pseudos;
    let a = |liste: &[String], p: &str| liste.iter().any(|x| x.eq_ignore_ascii_case(p));
    let locaux = crate::social::pseudos::lire();
    for p in &distant {
        if !a(&locaux, p) {
            crate::social::pseudos::ajouter(p);
        }
    }
    for p in &locaux {
        if a(&connus, p) && !a(&distant, p) {
            crate::social::pseudos::supprimer(p);
        } else if !a(&distant, p) && !a(&REFUSES.lock().unwrap(), p) {
            // pris, premium ou déjà 3 : il reste sur ce PC, sans le réseau Mistly (et on ne
            // redemande pas avant le prochain lancement)
            if let Err(e) = lier_pseudo(p).await {
                crate::systeme::journal::info(&format!(
                    "Mist ID: offline username not linked ({e})"
                ));
                REFUSES.lock().unwrap().push(p.clone());
            }
        }
    }
    Ok(())
}

/// Lie le compte Microsoft actif au Mist ID, s'il ne l'est pas déjà : Mistly ID donne un défi, le
/// launcher le « rejoint » chez Mojang comme un serveur (le jeton Minecraft ne part que chez
/// Mojang), puis Mistly ID demande à Mojang si c'est fait. `Ok(false)` : rien à faire.
pub async fn lier_premium() -> Result<bool, MistIdErreur> {
    // une liaison à la fois (Paramètres, réseau et synchronisation peuvent la demander ensemble)
    static LIAISON: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _verrou = LIAISON.lock().await;
    if !connecte() {
        return Err(MistIdErreur::NonConnecte);
    }
    let Some(compte) = crate::auth::account::session() else {
        return Ok(false);
    };
    let uuid = crate::social::amis::tirets(&compte.uuid)
        .unwrap_or_else(|| compte.uuid.clone())
        .to_ascii_lowercase();
    if profil().is_some_and(|p| p.premium.contains(&uuid)) {
        return Ok(false);
    }
    let Some(session) = crate::auth::account::session_pour_jouer().await else {
        return Ok(false);
    };
    let acces = jeton_acces().await?;
    let r = http::client()
        .post(format!("{}/api/minecraft/premium/challenge", url()))
        .bearer_auth(&acces)
        .timeout(Duration::from_secs(10))
        .send()
        .await?;
    if !r.status().is_success() {
        return Err(MistIdErreur::Http(r.status().to_string()));
    }
    let v: serde_json::Value = r.json().await.map_err(|_| MistIdErreur::Reponse)?;
    let defi = v["serverId"]
        .as_str()
        .filter(|d| d.len() == 40 && d.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or(MistIdErreur::Reponse)?
        .to_string();
    crate::social::reseau::rejoindre_mojang(&session, &defi)
        .await
        .map_err(|e| MistIdErreur::Http(e.to_string()))?;
    let r = http::client()
        .post(format!("{}/api/minecraft/premium", url()))
        .bearer_auth(&acces)
        .json(&serde_json::json!({ "name": session.pseudo, "serverId": defi }))
        .timeout(Duration::from_secs(20))
        .send()
        .await?;
    let statut = r.status();
    let v: serde_json::Value = r.json().await.unwrap_or_default();
    if !statut.is_success() {
        return Err(match v["error"].as_str() {
            Some("taken") => MistIdErreur::PseudoPris,
            Some("too_many") => MistIdErreur::TropDePseudos,
            _ => MistIdErreur::Http(statut.to_string()),
        });
    }
    if let Some(j) = v["access_token"].as_str() {
        let duree = Duration::from_secs(v["expires_in"].as_u64().unwrap_or(900).clamp(60, 3600));
        *ACCES.lock().unwrap() = Some((j.to_string(), Instant::now() + duree));
    }
    if let Some(mut p) = profil() {
        p.premium.push(uuid);
        ecrire_profil(&p);
    }
    crate::systeme::journal::info("Mist ID: premium account linked");
    Ok(true)
}

/// Recharge le nom et les pseudos depuis Mistly ID (ils ont pu changer sur id.mistly.cc).
pub async fn actualiser() -> Result<Profil, MistIdErreur> {
    let acces = jeton_acces().await?;
    let p = moi(&acces).await?;
    ecrire_profil(&p);
    Ok(p)
}

/// Déconnexion : le jeton est révoqué chez Mistly ID, puis tout est oublié sur ce PC.
pub async fn deconnecter() {
    if let Some(r) = lire_rafraichissement() {
        let _ = http::client()
            .post(format!("{}/oauth/revoke", url()))
            .header("content-type", "application/x-www-form-urlencoded")
            .body(format!("token={}", encoder(&r)))
            .timeout(Duration::from_secs(5))
            .send()
            .await;
    }
    oublier();
    crate::systeme::journal::info("Mist ID: signed out");
}

/// Page de gestion du compte, dans le navigateur.
pub fn ouvrir_compte() {
    let _ = open::that_detached(url());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retour_du_navigateur() {
        let p = parametres("GET /callback?code=abc%2Fd&state=xyz HTTP/1.1").unwrap();
        assert!(p.contains(&("code".into(), "abc/d".into())));
        assert!(p.contains(&("state".into(), "xyz".into())));
        assert!(parametres("GET /favicon.ico HTTP/1.1").is_none());
        assert!(parametres("POST /callback?code=a HTTP/1.1").is_none());
        assert!(parametres("GET /callbackx?code=a HTTP/1.1").is_none());
    }

    #[test]
    fn defi_pkce() {
        let (v, d) = pkce();
        assert_eq!(v.len(), 64);
        assert_eq!(d.len(), 43);
        assert_eq!(d, URL_SAFE_NO_PAD.encode(Sha256::digest(v.as_bytes())));
    }

    #[tokio::test]
    async fn seul_le_bon_etat_est_accepte() {
        let ecoute = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .unwrap();
        let port = ecoute.local_addr().unwrap().port();
        let attente = tokio::spawn(async move { attendre_retour(ecoute, "bon").await });
        let envoyer = |chemin: &'static str| async move {
            let mut f = tokio::net::TcpStream::connect(("127.0.0.1", port))
                .await
                .unwrap();
            f.write_all(format!("GET {chemin} HTTP/1.1\r\nHost: x\r\n\r\n").as_bytes())
                .await
                .unwrap();
            let mut r = String::new();
            let _ = f.read_to_string(&mut r).await;
            r
        };
        // une connexion ouverte d'avance, muette, ne retarde pas les autres
        let _muette = tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .unwrap();
        // une requête commencée avant une autre, et finie après elle, est encore lue
        let mut lente = tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .unwrap();
        lente.write_all(b"GET /callb").await.unwrap();
        let debut = Instant::now();
        assert!(envoyer("/favicon.ico").await.starts_with("HTTP/1.1 404"));
        assert!(envoyer("/callback?code=vole&state=mauvais")
            .await
            .starts_with("HTTP/1.1 400"));
        lente
            .write_all(b"ack?code=le-code&state=bon HTTP/1.1\r\nHost: x\r\n\r\n")
            .await
            .unwrap();
        let mut reponse = String::new();
        let _ = lente.read_to_string(&mut reponse).await;
        assert!(reponse.contains("Location: https://id.mistly.cc/?msg=launcher"));
        assert_eq!(attente.await.unwrap().unwrap(), "le-code");
        assert!(debut.elapsed() < Duration::from_secs(4));
    }
}
