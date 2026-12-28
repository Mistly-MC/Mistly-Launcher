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
//! Le réseau Mistly (`mistly.cc/api/client`) côté launcher : amis, messages, et la page ouverte.
//!
//! - Le jeton Mistly se partage avec Mistly Client dans `misty-network.json` (même format :
//!   `{ "uuid", "token", "early" }`). Le jeu reprend un jeton déjà là, et inversement.
//! - S'il n'y en a pas (ou s'il est pour un autre compte, ou refusé), le launcher prouve le compte
//!   Microsoft actif comme le fait le jeu : un « join » chez le service de sessions de Mojang
//!   (le jeton Minecraft ne part que chez Mojang, jamais chez Mistly), puis `POST /login` avec
//!   le pseudo et l'identifiant de serveur. Une preuve à la fois, et une attente qui double à
//!   chaque échec (Mojang répond 429 si un compte rejoint trop souvent).
//! - Au démarrage, le compte Microsoft met un moment à se charger : le launcher est déjà ce
//!   compte (`account::attendu`), avec son jeton gardé. Le prendre pour un compte hors ligne
//!   écraserait ce jeton, et il faudrait une preuve de plus à chaque ouverture.
//! - Comptes hors ligne : réseau Mistly seulement avec un Mist ID (`auth::mistid`). Le pseudo est
//!   lié au Mist ID (Mistly ID refuse le pseudo d'un compte premium), puis
//!   `POST /login/mistid` avec le jeton d'accès Mist ID donne le jeton Mistly de l'UUID hors ligne.
//! - Signe de vie du launcher (`POST /presence { "page": … }`) chaque minute et à chaque
//!   changement de page : les amis voient « Dans le launcher · Serveurs ».

use crate::auth::{account, mistid};
use crate::systeme::{contexte::Contexte, http, paths, reglages};
use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

pub const API: &str = "https://mistly.cc/api/client";
const MOJANG_JOIN: &str = "https://sessionserver.mojang.com/session/minecraft/join";
/// Attente après une preuve ratée, doublée à chaque échec.
const ATTENTE_MIN: Duration = Duration::from_secs(30);
const ATTENTE_MAX: Duration = Duration::from_secs(30 * 60);
/// Après un 429 de Mojang qui ne dit pas combien de temps attendre.
const LIMITE_MOJANG: Duration = Duration::from_secs(60);

/// Pages du launcher que le site connaît.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PageLauncher {
    Accueil,
    Skin,
    Profils,
    Decouvrir,
    Serveurs,
    Amis,
    Galerie,
    Options,
}

impl PageLauncher {
    pub fn code(self) -> &'static str {
        match self {
            PageLauncher::Accueil => "home",
            PageLauncher::Skin => "skin",
            PageLauncher::Profils => "profiles",
            PageLauncher::Decouvrir => "discover",
            PageLauncher::Serveurs => "servers",
            PageLauncher::Amis => "friends",
            // « notes » : l'ancien onglet Patch notes, devenu la galerie (le site connaît ce code)
            PageLauncher::Galerie => "notes",
            PageLauncher::Options => "settings",
        }
    }

    pub fn depuis_code(code: &str) -> Option<Self> {
        [
            PageLauncher::Accueil,
            PageLauncher::Skin,
            PageLauncher::Profils,
            PageLauncher::Decouvrir,
            PageLauncher::Serveurs,
            PageLauncher::Amis,
            PageLauncher::Galerie,
            PageLauncher::Options,
        ]
        .into_iter()
        .find(|p| p.code() == code)
    }

    /// Clé de traduction du nom de la page.
    pub fn cle(self) -> &'static str {
        match self {
            PageLauncher::Accueil => "Onglet_Jouer",
            PageLauncher::Skin => "Onglet_Skin",
            PageLauncher::Profils => "Onglet_Profils",
            PageLauncher::Decouvrir => "Nav_Decouvrir",
            PageLauncher::Serveurs => "Onglet_Serveurs",
            PageLauncher::Amis => "Onglet_Amis",
            PageLauncher::Galerie => "Onglet_Galerie",
            PageLauncher::Options => "Param_Titre",
        }
    }
}

// ───────────────────────── État, pour Paramètres → À propos ─────────────────────────

/// Lignes gardées dans le journal du réseau.
const LIGNES_MAX: usize = 40;

struct Journal {
    lignes: VecDeque<(SystemTime, String)>,
    /// dernier signe de vie : quand, et le code HTTP du site (ou l'erreur)
    presence: Option<(SystemTime, Result<u16, String>)>,
    /// dernière preuve du compte : quand, et son résultat
    preuve: Option<(SystemTime, Result<(), String>)>,
}

static JOURNAL: Mutex<Journal> = Mutex::new(Journal {
    lignes: VecDeque::new(),
    presence: None,
    preuve: None,
});

/// Ajoute une ligne au journal du réseau (et au journal du launcher). En anglais : c'est un journal
/// technique, copié tel quel dans les demandes d'aide. Jamais de jeton dedans.
fn noter(ligne: impl Into<String>) {
    let ligne = ligne.into();
    crate::systeme::journal::info(&format!("Mistly network: {ligne}"));
    let mut j = JOURNAL.lock().unwrap();
    // la même ligne à la suite (un signe de vie par minute) : seule l'heure change
    if j.lignes.back().is_some_and(|(_, l)| *l == ligne) {
        j.lignes.pop_back();
    }
    j.lignes.push_back((SystemTime::now(), ligne));
    while j.lignes.len() > LIGNES_MAX {
        j.lignes.pop_front();
    }
}

/// Ce que voit le joueur dans Paramètres → À propos → Réseau Mistly.
#[derive(Clone, Debug, PartialEq)]
pub enum Connexion {
    /// aucun compte, ou compte hors ligne sans Mist ID : pas de réseau Mistly
    SansCompteMicrosoft,
    /// accueil pas encore terminé
    AccueilEnCours,
    /// en attente avant une nouvelle preuve (secondes restantes)
    EnAttente(u64),
    /// le dernier signe de vie est passé (il y a tant de secondes)
    Connecte(u64),
    /// le dernier signe de vie a échoué (message)
    Erreur(String),
    /// rien d'envoyé encore
    Demarrage,
    /// le joueur s'est déconnecté du réseau Mistly (bouton « Se déconnecter »)
    Deconnecte,
}

#[derive(Clone, Debug)]
pub struct Statut {
    pub connexion: Connexion,
    /// pseudo du compte Microsoft actif
    pub pseudo: Option<String>,
    /// un jeton Mistly est enregistré pour ce compte
    pub jeton: bool,
    pub telemetrie: bool,
    /// journal, du plus récent au plus ancien : (secondes écoulées, ligne)
    pub journal: Vec<(u64, String)>,
}

fn ecoule(t: SystemTime) -> u64 {
    SystemTime::now()
        .duration_since(t)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// L'état du réseau Mistly, pour le diagnostic.
pub fn statut() -> Statut {
    let session = account::session();
    let moi = compte();
    let jeton = moi
        .as_ref()
        .is_some_and(|m| lire_fichier().is_some_and(|(u, _)| u == *m));
    let attente = ATTENTE
        .lock()
        .unwrap()
        .prochaine
        .and_then(|p| p.checked_duration_since(Instant::now()))
        .map(|d| d.as_secs());
    let r = reglages::lire();
    let j = JOURNAL.lock().unwrap();
    let connexion = if moi.is_none() {
        Connexion::SansCompteMicrosoft
    } else if r.reseau_deconnecte {
        Connexion::Deconnecte
    } else if !r.accueil_termine() {
        Connexion::AccueilEnCours
    } else {
        match (&j.presence, attente) {
            (Some((t, Ok(c))), _) if (200..300).contains(c) => Connexion::Connecte(ecoule(*t)),
            (_, Some(a)) if !jeton => Connexion::EnAttente(a),
            (Some((_, Ok(c))), _) => Connexion::Erreur(format!("HTTP {c}")),
            (Some((_, Err(e))), _) => Connexion::Erreur(e.clone()),
            (None, _) => match &j.preuve {
                Some((_, Err(e))) => Connexion::Erreur(e.clone()),
                _ => Connexion::Demarrage,
            },
        }
    };
    Statut {
        connexion,
        pseudo: session
            .map(|s| s.pseudo)
            .or_else(|| account::attendu().map(|c| c.pseudo))
            .or_else(pseudo_hors_ligne),
        jeton,
        telemetrie: r.telemetrie == Some(true),
        journal: j
            .lignes
            .iter()
            .rev()
            .map(|(t, l)| (ecoule(*t), l.clone()))
            .collect(),
    }
}

/// « Se reconnecter » : oublie le jeton et l'attente, puis refait une preuve et un signe de vie.
pub fn reconnecter() {
    reglages::modifier(|r| r.reseau_deconnecte = false);
    let _ = std::fs::remove_file(fichier());
    {
        let mut a = ATTENTE.lock().unwrap();
        a.prochaine = None;
        a.delai = ATTENTE_MIN;
    }
    noter("reconnect requested");
    REVEIL.notify_one();
}

/// « Se déconnecter » : les amis ne voient plus le launcher tout de suite, plus aucun signe de vie
/// ni appel au réseau Mistly jusqu'à « Se reconnecter ». Le jeton reste dans `misty-network.json` :
/// Mistly Client (en jeu) le garde.
pub async fn deconnecter() {
    reglages::modifier(|r| r.reseau_deconnecte = true);
    noter("disconnected by the player");
    if let (Some(moi), Some((uuid, jeton))) = (compte(), lire_fichier()) {
        if uuid != moi {
            return;
        }
        let _ = http::client()
            .post(format!("{API}/presence"))
            .timeout(Duration::from_secs(5))
            .bearer_auth(jeton)
            .json(&serde_json::json!({ "page": "home", "bye": true }))
            .send()
            .await;
    }
}

/// Le compte du réseau a changé (Mist ID connecté ou déconnecté) : un jeton d'un autre compte
/// est oublié (Mistly Client ne le reprendra pas), et la synchronisation repart.
pub fn compte_change() {
    if lire_fichier().is_some_and(|(u, _)| Some(u) != compte()) {
        let _ = std::fs::remove_file(fichier());
    }
    {
        let mut a = ATTENTE.lock().unwrap();
        a.prochaine = None;
        a.delai = ATTENTE_MIN;
    }
    REVEIL.notify_one();
}

/// Le joueur s'est déconnecté du réseau Mistly (Paramètres).
pub fn deconnecte() -> bool {
    reglages::lire().reseau_deconnecte
}

fn fichier() -> std::path::PathBuf {
    paths::data_dir().join("misty-network.json")
}

/// (UUID avec tirets, jeton) du fichier partagé avec Mistly Client.
fn lire_fichier() -> Option<(String, String)> {
    let texte = std::fs::read_to_string(fichier()).ok()?;
    let v: serde_json::Value = serde_json::from_str(&texte).ok()?;
    let jeton = v.get("token")?.as_str().filter(|t| !t.is_empty())?;
    let uuid = super::amis::tirets(v.get("uuid")?.as_str()?)?;
    Some((uuid, jeton.to_string()))
}

/// UUID (avec tirets) du compte qui a droit au réseau Mistly : le compte Microsoft actif (même
/// pas encore chargé), sinon le pseudo hors ligne choisi quand un Mist ID est connecté.
pub fn compte() -> Option<String> {
    match account::session() {
        Some(s) => super::amis::tirets(&s.uuid),
        None => {
            if let Some(c) = account::attendu() {
                return super::amis::tirets(&c.uuid);
            }
            let pseudo = pseudo_hors_ligne()?;
            super::amis::tirets(&account::uuid_hors_ligne(&pseudo))
        }
    }
}

/// Le pseudo hors ligne choisi, s'il peut avoir le réseau Mistly (Mist ID connecté, pseudo valide).
fn pseudo_hors_ligne() -> Option<String> {
    if !mistid::connecte() {
        return None;
    }
    let p = reglages::lire().pseudo;
    ((3..=16).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'))
        .then_some(p)
}

struct Attente {
    prochaine: Option<Instant>,
    delai: Duration,
}

static ATTENTE: Mutex<Attente> = Mutex::new(Attente {
    prochaine: None,
    delai: ATTENTE_MIN,
});
/// Une seule preuve à la fois (chacune remplace le jeton précédent sur le site).
static PREUVE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Jusqu'à quand Mojang refuse les « join » (429).
static LIMITE: Mutex<Option<Instant>> = Mutex::new(None);

/// Le temps qu'il reste avant de pouvoir redemander un « join » à Mojang.
fn limite() -> Option<Duration> {
    LIMITE
        .lock()
        .unwrap()
        .and_then(|l| l.checked_duration_since(Instant::now()))
        .filter(|d| !d.is_zero())
}

/// Prépare le prochain essai et renvoie l'attente : jamais avant la fin du refus de Mojang.
fn echec() -> Duration {
    let mut a = ATTENTE.lock().unwrap();
    let mut attente = a.delai;
    if account::session().is_some() {
        attente = attente.max(limite().unwrap_or_default());
    }
    a.prochaine = Some(Instant::now() + attente);
    a.delai = (a.delai * 2).min(ATTENTE_MAX);
    attente
}

/// Le jeton Mistly du compte Microsoft actif : celui du fichier, sinon une nouvelle preuve.
/// None : compte hors ligne, ou preuve impossible pour l'instant.
pub async fn jeton() -> Option<String> {
    if deconnecte() {
        return None;
    }
    let moi = compte()?;
    if let Some((_, jeton)) = lire_fichier().filter(|(u, _)| *u == moi) {
        return Some(jeton);
    }
    let _verrou = PREUVE.lock().await;
    // une autre demande vient peut-être de le faire
    if let Some((_, jeton)) = lire_fichier().filter(|(u, _)| *u == moi) {
        return Some(jeton);
    }
    // pas encore de session Microsoft : rien à prouver pour l'instant, et ce n'est pas un échec
    if account::attendu().is_some() {
        return None;
    }
    if ATTENTE
        .lock()
        .unwrap()
        .prochaine
        .is_some_and(|p| Instant::now() < p)
    {
        return None;
    }
    match prouver().await {
        Ok(jeton) => {
            let mut a = ATTENTE.lock().unwrap();
            a.prochaine = None;
            a.delai = ATTENTE_MIN;
            drop(a);
            noter(if account::session().is_some() {
                "connected (account proven with Mojang)"
            } else {
                "connected (offline account proven with the Mist ID)"
            });
            JOURNAL.lock().unwrap().preuve = Some((SystemTime::now(), Ok(())));
            Some(jeton)
        }
        Err(e) => {
            let attente = echec();
            noter(format!(
                "cannot connect ({e:#}), next try in {} s",
                attente.as_secs()
            ));
            JOURNAL.lock().unwrap().preuve = Some((SystemTime::now(), Err(format!("{e:#}"))));
            None
        }
    }
}

/// Le site a refusé ce jeton (il a redémarré, ou une autre preuve l'a remplacé) : il est oublié,
/// la prochaine demande en refait une.
pub fn jeton_refuse(jeton: &str) {
    if lire_fichier().is_some_and(|(_, j)| j == jeton) {
        let _ = std::fs::remove_file(fichier());
    }
}

/// « Rejoint » le serveur `serveur` chez Mojang avec ce compte : la preuve de compte premium
/// que vérifient mistly.cc et Mistly ID (`hasJoined`). Le jeton ne part que chez Mojang.
/// Après un 429, plus aucune demande ne part avant le temps donné par Mojang, même avec
/// « Se reconnecter » : chacune prolongerait le refus, et le jeu ne pourrait plus rejoindre de
/// serveur.
pub(crate) async fn rejoindre_mojang(
    session: &account::Session,
    serveur: &str,
) -> anyhow::Result<()> {
    if let Some(reste) = limite() {
        anyhow::bail!("Mojang : 429, asked to wait {} s", reste.as_secs() + 1);
    }
    let r = http::client()
        .post(MOJANG_JOIN)
        .timeout(Duration::from_secs(10))
        .json(&serde_json::json!({
            "accessToken": session.jeton,
            "selectedProfile": session.uuid.replace('-', ""),
            "serverId": serveur,
        }))
        .send()
        .await?;
    if r.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
        let demande = r
            .headers()
            .get(reqwest::header::RETRY_AFTER)
            .and_then(|v| v.to_str().ok()?.trim().parse().ok())
            .map(Duration::from_secs);
        refuse_par_mojang(demande);
    }
    if !r.status().is_success() {
        anyhow::bail!("Mojang : {}", r.status());
    }
    Ok(())
}

/// Mojang a répondu 429, avec le temps d'attente demandé s'il l'a dit.
fn refuse_par_mojang(demande: Option<Duration>) {
    let attente = demande
        .unwrap_or(LIMITE_MOJANG)
        .clamp(LIMITE_MOJANG, ATTENTE_MAX);
    *LIMITE.lock().unwrap() = Some(Instant::now() + attente);
}

async fn prouver() -> anyhow::Result<String> {
    if account::session().is_none() {
        return prouver_mistid().await;
    }
    let session = account::session_pour_jouer()
        .await
        .ok_or_else(|| anyhow::anyhow!("pas de compte Microsoft"))?;
    let serveur = hex::encode(rand::random::<[u8; 20]>());
    noter("proving the account with Mojang (join)");
    rejoindre_mojang(&session, &serveur).await?;
    let r = http::client()
        .post(format!("{API}/login"))
        .timeout(Duration::from_secs(10))
        .json(&serde_json::json!({ "name": session.pseudo, "serverId": serveur }))
        .send()
        .await?;
    if !r.status().is_success() {
        anyhow::bail!("Mistly : {}", r.status());
    }
    let v: serde_json::Value = r.json().await?;
    let jeton = v["token"]
        .as_str()
        .filter(|t| !t.is_empty())
        .ok_or_else(|| anyhow::anyhow!("Mistly : pas de jeton"))?
        .to_string();
    let uuid = super::amis::tirets(&session.uuid).unwrap_or(session.uuid);
    let contenu = serde_json::json!({
        "uuid": uuid,
        "token": jeton,
        "early": v["early"].as_bool().unwrap_or(false),
    });
    // Linux et macOS : lisible par le joueur seulement
    crate::systeme::fichiers::ecrire_atomique(fichier(), contenu.to_string())?;
    // compte Microsoft et Mist ID : le compte premium est lié au Mist ID (profil sur id.mistly.cc)
    if mistid::connecte() {
        if let Err(e) = mistid::lier_premium().await {
            noter(format!("Mist ID: premium link failed ({e})"));
        }
    }
    Ok(jeton)
}

/// Compte hors ligne : le pseudo est lié au Mist ID, puis le jeton d'accès Mist ID est échangé
/// contre un jeton Mistly pour l'UUID hors ligne.
async fn prouver_mistid() -> anyhow::Result<String> {
    let pseudo = pseudo_hors_ligne().ok_or_else(|| anyhow::anyhow!("pas de Mist ID"))?;
    noter("linking the offline account to the Mist ID");
    mistid::lier_pseudo(&pseudo)
        .await
        .map_err(|e| anyhow::anyhow!(crate::systeme::loc::t(e.cle())))?;
    let acces = mistid::jeton_acces().await?;
    let r = http::client()
        .post(format!("{API}/login/mistid"))
        .bearer_auth(&acces)
        .timeout(Duration::from_secs(10))
        .json(&serde_json::json!({ "name": pseudo }))
        .send()
        .await?;
    if r.status() == reqwest::StatusCode::UNAUTHORIZED {
        // le pseudo a pu être retiré sur id.mistly.cc : la liste est relue, il sera relié au
        // prochain essai
        let _ = mistid::actualiser().await;
    }
    if !r.status().is_success() {
        anyhow::bail!("Mistly : {}", r.status());
    }
    let v: serde_json::Value = r.json().await?;
    let jeton = v["token"]
        .as_str()
        .filter(|t| !t.is_empty())
        .ok_or_else(|| anyhow::anyhow!("Mistly : pas de jeton"))?
        .to_string();
    let uuid = super::amis::tirets(&account::uuid_hors_ligne(&pseudo))
        .ok_or_else(|| anyhow::anyhow!("uuid"))?;
    let contenu = serde_json::json!({
        "uuid": uuid,
        "token": jeton,
        "early": v["early"].as_bool().unwrap_or(false),
    });
    // Linux et macOS : lisible par le joueur seulement
    crate::systeme::fichiers::ecrire_atomique(fichier(), contenu.to_string())?;
    Ok(jeton)
}

/// Une requête avec le jeton ; un jeton refusé (401) est remplacé une fois. None : pas de jeton.
pub async fn requete(
    construire: impl Fn(&str) -> reqwest::RequestBuilder,
) -> anyhow::Result<Option<reqwest::Response>> {
    for essai in 0..2 {
        let Some(jeton) = jeton().await else {
            return Ok(None);
        };
        let r = construire(&jeton)
            .bearer_auth(&jeton)
            .timeout(Duration::from_secs(10))
            .send()
            .await?;
        if r.status() != reqwest::StatusCode::UNAUTHORIZED {
            return Ok(Some(r));
        }
        jeton_refuse(&jeton);
        if essai == 1 {
            return Ok(None);
        }
    }
    Ok(None)
}

// ───────────────────────── Page ouverte ─────────────────────────

static PAGE: Mutex<PageLauncher> = Mutex::new(PageLauncher::Accueil);
static REVEIL: tokio::sync::Notify = tokio::sync::Notify::const_new();

/// Le joueur change de page : ses amis le voient tout de suite.
pub fn definir_page(page: PageLauncher) {
    let mut p = PAGE.lock().unwrap();
    if *p != page {
        *p = page;
        REVEIL.notify_one();
    }
}

async fn signaler(corps: serde_json::Value) {
    let page = corps["page"].as_str().unwrap_or("").to_string();
    let resultat = requete(|_| http::client().post(format!("{API}/presence")).json(&corps)).await;
    let (ligne, etat) = match resultat {
        Ok(Some(r)) if r.status().is_success() => (
            format!("presence sent (page {page})"),
            Ok(r.status().as_u16()),
        ),
        Ok(Some(r)) => (
            format!("presence refused by mistly.cc: HTTP {}", r.status()),
            Ok(r.status().as_u16()),
        ),
        Ok(None) => (
            "presence not sent: no Mistly token".to_string(),
            Err("no Mistly token".to_string()),
        ),
        Err(e) => (format!("presence failed: {e}"), Err(e.to_string())),
    };
    noter(ligne);
    JOURNAL.lock().unwrap().presence = Some((SystemTime::now(), etat));
}

/// Synchronisation immédiate avec le réseau Mistly (signe de vie du launcher), par exemple quand
/// le compte Microsoft vient d'être chargé.
pub fn synchroniser_maintenant() {
    REVEIL.notify_one();
}

/// Synchronisation dès l'ouverture du launcher : seulement avec la télémétrie acceptée. Sinon, le
/// premier signe de vie part au rythme normal (une minute).
pub fn synchro_immediate() -> bool {
    reglages::lire().telemetrie == Some(true)
}

/// Lance les signes de vie du launcher (compte Microsoft, ou compte hors ligne avec un Mist ID).
pub fn demarrer(contexte: &Contexte) {
    let Some(rt) = &contexte.runtime else {
        return;
    };
    rt.spawn(async {
        if synchro_immediate() {
            noter("start: syncing now (telemetry on)");
        } else {
            noter("start: first presence in one minute (telemetry off)");
            let _ = tokio::time::timeout(Duration::from_secs(60), REVEIL.notified()).await;
        }
        let mut raison_notee = "";
        loop {
            let raison = if compte().is_none() {
                "waiting for a Microsoft account, or a Mist ID for an offline account"
            } else if deconnecte() {
                "disconnected by the player: nothing sent until Reconnect"
            } else if !reglages::lire().accueil_termine() {
                "waiting for the welcome screens to be finished"
            } else if account::attendu().is_some() && lire_fichier().map(|(u, _)| u) != compte() {
                "waiting for the Microsoft account to be loaded"
            } else {
                ""
            };
            if raison != raison_notee && !raison.is_empty() {
                noter(raison);
            }
            raison_notee = raison;
            let pret = raison.is_empty();
            if pret {
                let page = *PAGE.lock().unwrap();
                signaler(serde_json::json!({ "page": page.code() })).await;
            }
            // compte pas encore chargé au démarrage : on regarde de nouveau dans 2 secondes
            // (sans réseau), pour que les amis voient le launcher ouvert tout de suite
            let attente = if pret || !synchro_immediate() { 60 } else { 2 };
            let _ = tokio::time::timeout(Duration::from_secs(attente), REVEIL.notified()).await;
        }
    });
}

/// À la fermeture : les amis ne voient plus le launcher ouvert (attend au plus 2 secondes).
pub fn quitter(contexte: &Contexte) {
    let Some(rt) = &contexte.runtime else {
        return;
    };
    if compte().is_none() || deconnecte() {
        return;
    }
    let Some((uuid, jeton)) = lire_fichier() else {
        return;
    };
    if Some(uuid) != compte() {
        return;
    }
    let _ = rt.block_on(async {
        tokio::time::timeout(
            Duration::from_secs(2),
            http::client()
                .post(format!("{API}/presence"))
                .bearer_auth(jeton)
                .json(&serde_json::json!({ "page": "home", "bye": true }))
                .send(),
        )
        .await
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const PREMIUM: &str = "ec561538-f3fd-461d-aff5-086b22154bce";

    /// Au démarrage, le compte Microsoft enregistré n'est pas encore chargé : le launcher ne doit
    /// pas se prendre pour le compte hors ligne du même Mist ID, dont la preuve écraserait le
    /// jeton du compte premium (et chaque ouverture en demanderait une nouvelle à Mojang : 429).
    #[test]
    fn compte_microsoft_attendu_au_demarrage() {
        let d = std::env::temp_dir().join(format!("mistly-reseau-{}", rand::random::<u32>()));
        let _garde = crate::systeme::contexte::pour_test(&d);
        let simple = PREMIUM.replace('-', "");
        std::fs::write(
            d.join("msa.json"),
            serde_json::json!({ "actif": simple, "comptes": [{ "pseudo": "Alex", "uuid": simple }] })
                .to_string(),
        )
        .unwrap();
        std::fs::write(d.join("mistid.json"), r#"{ "id": "m1", "nom": "Alex" }"#).unwrap();
        reglages::modifier(|r| {
            r.premium = true;
            r.pseudo = "Steve".into();
        });
        assert_eq!(compte().as_deref(), Some(PREMIUM));

        // le jeton gardé du compte premium sert tout de suite, sans nouvelle preuve
        std::fs::write(
            fichier(),
            serde_json::json!({ "uuid": PREMIUM, "token": "garde" }).to_string(),
        )
        .unwrap();
        compte_change();
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        assert_eq!(rt.block_on(jeton()).as_deref(), Some("garde"));

        // hors ligne choisi par le joueur : c'est bien le pseudo
        reglages::modifier(|r| r.premium = false);
        let steve = super::super::amis::tirets(&account::uuid_hors_ligne("Steve"));
        assert_eq!(compte(), steve);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Mojang a répondu 429 : plus aucun « join » avant la fin de l'attente.
    #[test]
    fn pas_de_join_pendant_un_429() {
        // réponse sans durée, ou trop courte : une minute au moins ; jamais plus de 30 minutes
        for (demande, attendue) in [
            (None, 60),
            (Some(5), 60),
            (Some(120), 120),
            (Some(9999), 1800),
        ] {
            refuse_par_mojang(demande.map(Duration::from_secs));
            let reste = limite().unwrap().as_secs_f32();
            assert!(
                (reste - attendue as f32).abs() < 2.0,
                "{demande:?} : {reste}"
            );
        }
        let session = account::Session {
            pseudo: "Alex".into(),
            uuid: PREMIUM.into(),
            jeton: "faux".into(),
            xuid: String::new(),
        };
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        // refusé ici, sans requête (ce runtime ne sait pas en faire)
        let e = rt.block_on(rejoindre_mojang(&session, "x")).unwrap_err();
        assert!(e.to_string().contains("asked to wait"), "{e}");
        *LIMITE.lock().unwrap() = None;
        assert!(limite().is_none());
    }

    #[test]
    fn codes_des_pages() {
        for p in [
            PageLauncher::Accueil,
            PageLauncher::Decouvrir,
            PageLauncher::Options,
        ] {
            assert_eq!(PageLauncher::depuis_code(p.code()), Some(p));
        }
        assert_eq!(PageLauncher::depuis_code("x"), None);
    }
}
