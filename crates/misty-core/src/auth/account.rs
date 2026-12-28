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
//! Session Microsoft (premium).
//!
//! La connexion, en requêtes HTTP directes (sans crate dédiée : `oauth2` et `minecraft-msa-auth`
//! coûtaient près d'une minute de compilation pour quelques requêtes) :
//!   1. code d'appareil (RFC 8628) sur login.live.com : le launcher affiche un code, le joueur le
//!      saisit sur microsoft.com/link dans son navigateur (même chose sous Windows et sous
//!      Linux) ; puis renouvellement du jeton ;
//!   2. jeton Microsoft → Xbox Live → XSTS → jeton Minecraft (`terminer`), qui accepte les jetons
//!      de login.live.com dans tous leurs formats et donne l'erreur exacte au joueur (pas de
//!      compte Xbox, compte enfant, pays…) ;
//!   3. profil Minecraft (pseudo + UUID).
//!
//! Les comptes ajoutés avant 0.4.1 (identifiant d'application de l'ancien launcher officiel)
//! gardent leur jeton : ils sont renouvelés avec cet identifiant (`client` vide).

use crate::auth::coffre::{self, Coffre, Secrets};
use crate::auth::AuthErreur;
use crate::{systeme::http, systeme::paths, systeme::reglages};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::RwLock;

/// Identifiant d'application des comptes ajoutés avant 0.4.1 (ancien launcher officiel).
const CLIENT_ID_ANCIEN: &str = "00000000402b5328";
const REDIRECT_ANCIEN: &str = "https://login.live.com/oauth20_desktop.srf";
const SCOPE: &str = "service::user.auth.xboxlive.com::MBI_SSL";
/// Identifiant d'application de la connexion par code d'appareil (valable aussi pour les
/// comptes de moins de 18 ans).
const CLIENT_ID: &str = "00000000441cc96b";

/// Code à saisir sur la page de Microsoft pendant une connexion.
#[derive(Clone, Debug, PartialEq)]
pub struct CodeConnexion {
    pub code: String,
    /// Page où saisir le code (https://www.microsoft.com/link)
    pub adresse: String,
}

type Afficheur = Box<dyn Fn(Option<CodeConnexion>) + Send + Sync>;
static AFFICHEUR: std::sync::OnceLock<Afficheur> = std::sync::OnceLock::new();
static ANNULATION: std::sync::LazyLock<tokio::sync::Notify> =
    std::sync::LazyLock::new(tokio::sync::Notify::new);

/// L'interface s'enregistre ici pour afficher le code de connexion (`Some`) et le cacher (`None`).
pub fn definir_afficheur(f: impl Fn(Option<CodeConnexion>) + Send + Sync + 'static) {
    let _ = AFFICHEUR.set(Box::new(f));
}

fn afficher(code: Option<CodeConnexion>) {
    if let Some(f) = AFFICHEUR.get() {
        f(code);
    }
}

/// Annule la connexion en cours (bouton « Annuler » de la fenêtre du code).
pub fn annuler_connexion() {
    ANNULATION.notify_waiters();
}

/// Client HTTP de la connexion : sans redirection (une réponse de login.live.com qui redirige
/// est une erreur, jamais une page à suivre).
fn client_sans_redirection() -> reqwest::Client {
    static CLIENT: std::sync::LazyLock<reqwest::Client> = std::sync::LazyLock::new(|| {
        reqwest::Client::builder()
            .user_agent(crate::systeme::app_info::user_agent())
            .redirect(reqwest::redirect::Policy::none())
            .timeout(std::time::Duration::from_secs(60))
            .connect_timeout(std::time::Duration::from_secs(20))
            .build()
            .expect("client HTTP de la connexion")
    });
    CLIENT.clone()
}

/// Demande de code d'appareil (RFC 8628) : le code à saisir et de quoi attendre le joueur.
#[derive(Deserialize)]
struct DemandeCode {
    device_code: String,
    user_code: String,
    verification_uri: String,
    #[serde(default = "intervalle_par_defaut")]
    interval: u64,
    #[serde(default = "duree_par_defaut")]
    expires_in: u64,
}

fn intervalle_par_defaut() -> u64 {
    5
}

fn duree_par_defaut() -> u64 {
    900
}

/// Réponse d'erreur OAuth 2 de login.live.com (`authorization_pending`, `invalid_grant`…).
#[derive(Deserialize, Default)]
struct ErreurOauth {
    #[serde(default)]
    error: String,
    #[serde(default)]
    error_description: String,
}

/// POST d'un formulaire OAuth 2 à login.live.com : la réponse attendue, ou l'erreur OAuth.
async fn oauth<T: serde::de::DeserializeOwned>(
    adresse: &str,
    formulaire: &[(&str, &str)],
) -> Result<Result<T, ErreurOauth>, AuthErreur> {
    let reponse = client_sans_redirection()
        .post(adresse)
        .form(formulaire)
        .send()
        .await?;
    let statut = reponse.status();
    let texte = reponse.text().await?;
    if statut.is_success() {
        return serde_json::from_str(&texte)
            .map(Ok)
            // sans le texte de la réponse : il peut contenir les jetons
            .map_err(|e| AuthErreur::Microsoft(e.to_string()));
    }
    let erreur: ErreurOauth = serde_json::from_str(&texte).unwrap_or_default();
    if erreur.error.is_empty() {
        return Err(AuthErreur::Microsoft(format!("{statut} : {texte}")));
    }
    Ok(Err(erreur))
}

const URL_CODE: &str = "https://login.live.com/oauth20_connect.srf";
const URL_JETON: &str = "https://login.live.com/oauth20_token.srf";

/// Session de jeu Minecraft.
#[derive(Clone, Debug)]
pub struct Session {
    pub pseudo: String,
    pub uuid: String,
    pub jeton: String,
    pub xuid: String,
}

/// Un compte Microsoft mis en cache.
///
/// Les jetons ne sont jamais écrits dans msa.json : ils vont dans le coffre (Gestionnaire
/// d'identifiants Windows, voir `coffre`). Les anciens msa.json qui en contiennent encore sont
/// migrés à la première lecture.
#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
struct Cache {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    refresh_token: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    mc_token: String,
    #[serde(default)]
    mc_expire: i64,
    #[serde(default)]
    pseudo: String,
    #[serde(default)]
    uuid: String,
    #[serde(default)]
    xuid: String,
    /// Identifiant d'application du jeton de renouvellement (vide : ancien launcher officiel)
    #[serde(default, skip_serializing_if = "String::is_empty")]
    client: String,
}

impl Cache {
    fn secrets(&self) -> Secrets {
        Secrets {
            refresh_token: self.refresh_token.clone(),
            mc_token: self.mc_token.clone(),
        }
    }
}

/// Contenu de DataDir\msa.json : tous les comptes + celui qui est utilisé.
/// (L'ancien format, avec un seul compte, est encore lu.)
#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
struct Fichier {
    #[serde(default)]
    actif: String,
    #[serde(default)]
    comptes: Vec<Cache>,
}

/// Compte affiché dans les listes.
#[derive(Clone, Debug)]
pub struct CompteInfo {
    pub pseudo: String,
    pub uuid: String,
    pub actif: bool,
}

static SESSION: RwLock<Option<Session>> = RwLock::new(None);

pub fn session() -> Option<Session> {
    SESSION.read().unwrap().clone()
}

/// La dernière connexion a échoué pour de bon (code annulé, compte refusé) : on ne l'attend plus.
static ECHOUEE: AtomicBool = AtomicBool::new(false);

/// Le compte Microsoft que le joueur utilise, quand sa session n'est pas encore là : au démarrage,
/// ou sans Internet. Pendant ce temps le launcher n'est pas « hors ligne » pour autant.
pub fn attendu() -> Option<CompteInfo> {
    if session().is_some() || !reglages::lire().premium || ECHOUEE.load(Ordering::Relaxed) {
        return None;
    }
    comptes().into_iter().find(|c| c.actif)
}

fn fichier_cache() -> std::path::PathBuf {
    paths::data_dir().join("msa.json")
}

/// Lit msa.json (nouveau ou ancien format), sans les jetons.
fn analyser(texte: &str) -> Fichier {
    if let Ok(f) = serde_json::from_str::<Fichier>(texte) {
        if !f.comptes.is_empty() {
            return f;
        }
    }
    // Ancien format : un seul compte à la racine
    match serde_json::from_str::<Cache>(texte) {
        Ok(c) if !c.uuid.is_empty() => Fichier {
            actif: c.uuid.clone(),
            comptes: vec![c],
        },
        _ => Fichier::default(),
    }
}

/// Range dans le coffre les jetons encore présents dans `f` et les retire de `f`.
/// Un compte dont le coffre refuse les jetons les garde dans le fichier : rien n'est perdu.
/// Renvoie true si `f` a changé.
fn ranger_jetons(f: &mut Fichier, coffre: &dyn Coffre) -> bool {
    let mut change = false;
    for c in f.comptes.iter_mut().filter(|c| !c.secrets().est_vide()) {
        match coffre.ecrire(&c.uuid, &c.secrets()) {
            Ok(()) => {
                c.refresh_token.clear();
                c.mc_token.clear();
                change = true;
            }
            Err(e) => crate::systeme::journal::info(&format!(
                "Jetons du compte {} gardés dans msa.json (coffre indisponible : {e})",
                c.pseudo
            )),
        }
    }
    change
}

/// Lecture de msa.json, avec la migration des anciens fichiers : s'il contient encore des jetons,
/// ils passent dans le coffre. Renvoie le fichier sans jetons, et son nouveau texte s'il faut le
/// réécrire.
fn lire_et_migrer(texte: &str, coffre: &dyn Coffre) -> (Fichier, Option<String>) {
    let mut f = analyser(texte);
    let reecrire = ranger_jetons(&mut f, coffre)
        .then(|| serde_json::to_string_pretty(&f).ok())
        .flatten();
    (f, reecrire)
}

fn lire_fichier() -> Fichier {
    let Ok(texte) = std::fs::read_to_string(fichier_cache()) else {
        return Fichier::default();
    };
    let (f, reecrire) = lire_et_migrer(&texte, coffre::coffre());
    if let Some(nouveau) = reecrire {
        if crate::systeme::fichiers::ecrire_atomique(fichier_cache(), nouveau).is_ok() {
            crate::systeme::journal::info(
                "Jetons Microsoft déplacés de msa.json vers le coffre de Windows",
            );
        }
    }
    f
}

/// Au démarrage : migre un ancien msa.json qui contient encore des jetons.
pub fn migrer_jetons() {
    let _ = lire_fichier();
}

/// Écrit msa.json. Les jetons des comptes de `f` vont d'abord dans le coffre (puis le fichier est
/// écrit sans eux) : si le launcher s'arrête entre les deux, la prochaine lecture finit la migration.
fn ecrire_fichier(f: &Fichier) {
    let mut sans_jetons = Fichier {
        actif: f.actif.clone(),
        comptes: f.comptes.clone(),
    };
    ranger_jetons(&mut sans_jetons, coffre::coffre());
    let _ = crate::systeme::fichiers::ecrire_atomique(
        fichier_cache(),
        serde_json::to_string_pretty(&sans_jetons).unwrap_or_default(),
    );
}

/// Le compte avec ses jetons, relus dans le coffre.
fn avec_jetons(mut c: Cache, coffre: &dyn Coffre) -> Cache {
    if c.secrets().est_vide() {
        if let Some(s) = coffre.lire(&c.uuid) {
            c.refresh_token = s.refresh_token;
            c.mc_token = s.mc_token;
        }
    }
    c
}

/// Ajoute ou met à jour un compte, et le rend actif.
fn enregistrer(cache: Cache) {
    let mut f = lire_fichier();
    f.actif = cache.uuid.clone();
    match f.comptes.iter_mut().find(|c| c.uuid == cache.uuid) {
        Some(existant) => *existant = cache,
        None => f.comptes.push(cache),
    }
    ecrire_fichier(&f);
}

/// Compte actif en cache (sinon le premier).
fn compte_actif() -> Option<Cache> {
    let f = lire_fichier();
    f.comptes
        .iter()
        .find(|c| c.uuid == f.actif)
        .or_else(|| f.comptes.first())
        .cloned()
        .map(|c| avec_jetons(c, coffre::coffre()))
}

/// Tous les comptes Microsoft connus.
pub fn comptes() -> Vec<CompteInfo> {
    let f = lire_fichier();
    let actif = f
        .comptes
        .iter()
        .find(|c| c.uuid == f.actif)
        .or_else(|| f.comptes.first())
        .map(|c| c.uuid.clone())
        .unwrap_or_default();
    f.comptes
        .iter()
        .map(|c| CompteInfo {
            pseudo: c.pseudo.clone(),
            uuid: c.uuid.clone(),
            actif: c.uuid == actif,
        })
        .collect()
}

/// Choisit le compte à utiliser, puis s'y connecte.
pub async fn activer(uuid: &str) -> Result<Session, AuthErreur> {
    let mut f = lire_fichier();
    if f.comptes.iter().any(|c| c.uuid == uuid) {
        f.actif = uuid.to_string();
        ecrire_fichier(&f);
    }
    connecter().await
}

/// Ajoute un autre compte : ouvre toujours la fenêtre de connexion.
pub async fn ajouter() -> Result<Session, AuthErreur> {
    let session = connexion_interactive().await?;
    *SESSION.write().unwrap() = Some(session.clone());
    reglages::modifier(|r| r.premium = true);
    Ok(session)
}

/// Oublie un seul compte. S'il était connecté, on se déconnecte.
pub fn oublier(uuid: &str) {
    let mut f = lire_fichier();
    f.comptes.retain(|c| c.uuid != uuid);
    coffre::coffre().supprimer(uuid);
    if f.actif == uuid {
        f.actif = f
            .comptes
            .first()
            .map(|c| c.uuid.clone())
            .unwrap_or_default();
    }
    if f.comptes.is_empty() {
        let _ = std::fs::remove_file(fichier_cache());
    } else {
        ecrire_fichier(&f);
    }
    if session().is_some_and(|s| s.uuid == uuid) {
        deconnecter();
    }
}

/// Dossier des cookies de l'ancienne fenêtre de connexion (avant 0.4.1) : supprimé à la
/// déconnexion totale.
pub fn dossier_webview() -> std::path::PathBuf {
    paths::data_dir().join("webview")
}

/// Connexion : session en cache si elle est encore valide, sinon renouvellement, sinon fenêtre de connexion.
pub async fn connecter() -> Result<Session, AuthErreur> {
    ECHOUEE.store(false, Ordering::Relaxed);
    let r = ouvrir_session().await;
    // sans Internet, le compte reste le bon
    let echouee = matches!(&r, Err(e) if !matches!(e, AuthErreur::Reseau(_)));
    ECHOUEE.store(echouee, Ordering::Relaxed);
    r
}

async fn ouvrir_session() -> Result<Session, AuthErreur> {
    let maintenant = chrono::Utc::now().timestamp();
    let cache = compte_actif();

    let session = match cache {
        Some(c) if !c.mc_token.is_empty() && c.mc_expire > maintenant + 300 => Session {
            pseudo: c.pseudo,
            uuid: c.uuid,
            jeton: c.mc_token,
            xuid: c.xuid,
        },
        Some(c) if !c.refresh_token.is_empty() => {
            match renouveler(&c.refresh_token, &c.client).await {
                Ok(s) => s,
                // pas d'Internet, ou Microsoft ne répond pas : le compte est toujours bon, un
                // nouveau code à saisir n'y changerait rien
                Err(e @ AuthErreur::Reseau(_)) => return Err(e),
                Err(_) => connexion_interactive().await?, // jeton expiré ou révoqué
            }
        }
        _ => connexion_interactive().await?,
    };

    *SESSION.write().unwrap() = Some(session.clone());
    reglages::modifier(|r| r.premium = true);
    Ok(session)
}

/// Avant de lancer le jeu : la session Microsoft, avec un jeton qui tiendra toute la partie.
///
/// Le jeton de Minecraft dure 24 h et le jeu le garde jusqu'à sa fermeture. Celui de la session
/// date de l'ouverture du launcher : si le launcher est resté ouvert longtemps, le jeu partait avec
/// un jeton près d'expirer (ou expiré), et rejoindre un serveur affichait « Invalid session ».
/// Il est donc renouvelé s'il lui reste moins de 12 h. Si le renouvellement échoue (hors ligne),
/// la session actuelle est gardée.
pub async fn session_pour_jouer() -> Option<Session> {
    const MARGE: i64 = 12 * 3600;
    let session = session()?;
    let maintenant = chrono::Utc::now().timestamp();
    let f = lire_fichier();
    let Some(cache) = f.comptes.iter().find(|c| c.uuid == session.uuid).cloned() else {
        return Some(session);
    };
    let cache = avec_jetons(cache, coffre::coffre());
    // le jeton du cache (le même, ou un plus récent renouvelé entre-temps) tient encore assez
    if cache.mc_expire > maintenant + MARGE && !cache.mc_token.is_empty() {
        let s = Session {
            pseudo: cache.pseudo,
            uuid: cache.uuid,
            jeton: cache.mc_token,
            xuid: cache.xuid,
        };
        *SESSION.write().unwrap() = Some(s.clone());
        return Some(s);
    }
    if cache.refresh_token.is_empty() {
        return Some(session);
    }
    match renouveler(&cache.refresh_token, &cache.client).await {
        Ok(s) if s.uuid == session.uuid => {
            crate::systeme::journal::info("Jeton Minecraft renouvelé avant le lancement");
            *SESSION.write().unwrap() = Some(s.clone());
            Some(s)
        }
        Ok(_) => Some(session),
        Err(e) => {
            crate::systeme::journal::info(&format!(
                "Jeton Minecraft non renouvelé ({e}) : la session actuelle est gardée"
            ));
            Some(session)
        }
    }
}

/// Pour le jeu (changement de compte en jeu, `lien_jeu`) : la session d'un compte Microsoft déjà
/// ajouté, avec un jeton qui tiendra la partie, sans fenêtre de connexion. Le compte actif du
/// launcher ne change pas. None : compte inconnu, ou jeton qui ne se renouvelle plus.
pub async fn session_du_compte(uuid: &str) -> Result<Session, SessionJeu> {
    const MARGE: i64 = 12 * 3600;
    let f = lire_fichier();
    let actif = f.actif.clone();
    let Some(compte) = f
        .comptes
        .iter()
        .find(|c| c.uuid.replace('-', "").eq_ignore_ascii_case(uuid))
    else {
        return Err(SessionJeu::Inconnu);
    };
    let cache = avec_jetons(compte.clone(), coffre::coffre());
    let maintenant = chrono::Utc::now().timestamp();
    let depuis_cache = |c: &Cache| Session {
        pseudo: c.pseudo.clone(),
        uuid: c.uuid.clone(),
        jeton: c.mc_token.clone(),
        xuid: c.xuid.clone(),
    };
    if !cache.mc_token.is_empty() && cache.mc_expire > maintenant + MARGE {
        return Ok(depuis_cache(&cache));
    }
    let renouvele = if cache.refresh_token.is_empty() {
        Err("pas de jeton de renouvellement".to_string())
    } else {
        renouveler(&cache.refresh_token, &cache.client)
            .await
            .map_err(|e| e.to_string())
    };
    // le renouvellement range le compte comme actif : le launcher garde le sien
    let mut f = lire_fichier();
    if f.actif != actif {
        f.actif = actif;
        ecrire_fichier(&f);
    }
    match renouvele {
        Ok(session) if session.uuid.replace('-', "").eq_ignore_ascii_case(uuid) => Ok(session),
        Ok(_) => Err(SessionJeu::Refuse),
        // Microsoft ne répond pas : le jeton du cache sert encore s'il n'a pas expiré
        Err(e) if !cache.mc_token.is_empty() && cache.mc_expire > maintenant + 300 => {
            crate::systeme::journal::info(&format!(
                "Changement de compte en jeu : jeton non renouvelé ({e}), celui du cache est gardé"
            ));
            Ok(depuis_cache(&cache))
        }
        Err(e) => {
            crate::systeme::journal::info(&format!(
                "Changement de compte en jeu : jeton non renouvelé ({e})"
            ));
            Err(SessionJeu::Refuse)
        }
    }
}

/// Pourquoi `session_du_compte` ne donne pas de session.
#[derive(Debug, PartialEq, Eq)]
pub enum SessionJeu {
    /// Ce compte n'est pas (ou plus) dans le launcher
    Inconnu,
    /// Microsoft refuse de renouveler le jeton : il faut se reconnecter dans le launcher
    Refuse,
}

/// Déconnexion rapide : le compte reste en cache pour la prochaine connexion.
pub fn deconnecter() {
    *SESSION.write().unwrap() = None;
    reglages::modifier(|r| r.premium = false);
}

/// Déconnexion totale : supprime aussi le compte mis en cache.
pub fn deconnexion_totale() -> Result<(), AuthErreur> {
    for c in lire_fichier().comptes {
        coffre::coffre().supprimer(&c.uuid);
    }
    let _ = std::fs::remove_file(fichier_cache());
    if dossier_webview().exists() {
        std::fs::remove_dir_all(dossier_webview())?;
    }
    deconnecter();
    Ok(())
}

/// Ouvre la fenêtre de connexion (sous-processus) et attend le code.
/// Connexion par code d'appareil : le code s'affiche dans le launcher et le joueur le saisit
/// sur la page de Microsoft. Annulable avec `annuler_connexion`.
async fn connexion_interactive() -> Result<Session, AuthErreur> {
    // login.live.com refuse la demande sans `response_type` (« must include a 'response_type' »),
    // que la RFC 8628 ne prévoit pas
    let demande: DemandeCode = oauth(
        URL_CODE,
        &[
            ("client_id", CLIENT_ID),
            ("scope", SCOPE),
            ("response_type", "device_code"),
        ],
    )
    .await?
    .map_err(|e| AuthErreur::Microsoft(format!("{} : {}", e.error, e.error_description)))?;
    let code = CodeConnexion {
        code: demande.user_code.clone(),
        adresse: demande.verification_uri.clone(),
    };
    let annulation = ANNULATION.notified();
    tokio::pin!(annulation);
    afficher(Some(code));
    let resultat = tokio::select! {
        r = attendre_le_joueur(&demande) => r,
        _ = &mut annulation => {
            afficher(None);
            return Err(AuthErreur::Annule);
        }
    };
    afficher(None);
    let jetons = resultat?;
    session_depuis_msa(jetons.access_token, jetons.refresh_token, CLIENT_ID).await
}

/// Interroge login.live.com toutes les `interval` secondes jusqu'à ce que le joueur ait saisi le
/// code (ou refusé, ou laissé passer le délai).
async fn attendre_le_joueur(demande: &DemandeCode) -> Result<JetonsMs, AuthErreur> {
    let fin = tokio::time::Instant::now() + std::time::Duration::from_secs(demande.expires_in);
    let mut intervalle = demande.interval.clamp(1, 60);
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(intervalle)).await;
        if tokio::time::Instant::now() >= fin {
            return Err(AuthErreur::Annule);
        }
        let reponse: Result<JetonsMs, ErreurOauth> = oauth(
            URL_JETON,
            &[
                ("client_id", CLIENT_ID),
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                ("device_code", &demande.device_code),
            ],
        )
        .await?;
        match reponse {
            Ok(jetons) => return Ok(jetons),
            Err(e) => match e.error.as_str() {
                "authorization_pending" => {}
                // le serveur demande d'interroger moins souvent (RFC 8628, 3.5)
                "slow_down" => intervalle += 5,
                "expired_token" | "access_denied" | "authorization_declined" => {
                    return Err(AuthErreur::Annule)
                }
                _ => {
                    return Err(AuthErreur::Microsoft(format!(
                        "{} : {}",
                        e.error, e.error_description
                    )))
                }
            },
        }
    }
}

/// Nouveau jeton Microsoft à partir du jeton de renouvellement du compte.
async fn renouveler(refresh_token: &str, client: &str) -> Result<Session, AuthErreur> {
    if client.is_empty() {
        // compte ajouté avant 0.4.1 : renouvelé avec l'identifiant de l'ancien launcher
        let jetons = jeton_microsoft_ancien(refresh_token).await?;
        return session_depuis_msa(jetons.access_token, jetons.refresh_token, "").await;
    }
    let jetons: JetonsMs = oauth(
        URL_JETON,
        &[
            ("client_id", client),
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
            ("scope", SCOPE),
        ],
    )
    .await?
    .map_err(|e| AuthErreur::Microsoft(format!("{} : {}", e.error, e.error_description)))?;
    let nouveau = if jetons.refresh_token.is_empty() {
        refresh_token.to_string()
    } else {
        jetons.refresh_token
    };
    session_depuis_msa(jetons.access_token, nouveau, client).await
}

#[derive(Deserialize)]
struct JetonsMs {
    access_token: String,
    #[serde(default)]
    refresh_token: String,
}

async fn jeton_microsoft_ancien(refresh_token: &str) -> Result<JetonsMs, AuthErreur> {
    let reponse = http::client()
        .post("https://login.live.com/oauth20_token.srf")
        .form(&[
            ("client_id", CLIENT_ID_ANCIEN),
            ("redirect_uri", REDIRECT_ANCIEN),
            ("scope", SCOPE),
            ("refresh_token", refresh_token),
            ("grant_type", "refresh_token"),
        ])
        .send()
        .await?;
    if !reponse.status().is_success() {
        return Err(AuthErreur::Microsoft(
            reponse.text().await.unwrap_or_default(),
        ));
    }
    Ok(reponse.json().await?)
}

/// Jeton Microsoft → Xbox Live → XSTS → Minecraft → profil (`terminer`).
async fn session_depuis_msa(
    access_token: String,
    refresh_token: String,
    client: &str,
) -> Result<Session, AuthErreur> {
    terminer(
        JetonsMs {
            access_token,
            refresh_token,
        },
        client,
    )
    .await
}

/// Xbox Live → XSTS → Minecraft, avec l'erreur XSTS exacte (compte enfant, pas de profil Xbox…).
async fn terminer(jetons: JetonsMs, client_id: &str) -> Result<Session, AuthErreur> {
    let client = http::client();

    // Xbox Live. Selon le compte, le ticket doit être préfixé ("t=" / "d=") ou non.
    let mut xbl: Option<serde_json::Value> = None;
    for prefixe in ["", "t=", "d="] {
        let corps = json!({
            "Properties": { "AuthMethod": "RPS", "SiteName": "user.auth.xboxlive.com", "RpsTicket": format!("{prefixe}{}", jetons.access_token) },
            "RelyingParty": "http://auth.xboxlive.com",
            "TokenType": "JWT"
        });
        let r = client
            .post("https://user.auth.xboxlive.com/user/authenticate")
            .header("Accept", "application/json")
            .json(&corps)
            .send()
            .await?;
        if r.status().is_success() {
            xbl = Some(r.json().await?);
            break;
        }
    }
    let xbl = xbl.ok_or(AuthErreur::XboxLive)?;
    let jeton_xbl = xbl["Token"].as_str().unwrap_or_default();

    // XSTS
    let corps = json!({
        "Properties": { "SandboxId": "RETAIL", "UserTokens": [jeton_xbl] },
        "RelyingParty": "rp://api.minecraftservices.com/",
        "TokenType": "JWT"
    });
    let r = client
        .post("https://xsts.auth.xboxlive.com/xsts/authorize")
        .header("Accept", "application/json")
        .json(&corps)
        .send()
        .await?;
    if !r.status().is_success() {
        let erreur: serde_json::Value = r.json().await.unwrap_or_default();
        return Err(AuthErreur::depuis_xsts(&erreur));
    }
    let xsts: serde_json::Value = r.json().await?;
    let jeton_xsts = xsts["Token"].as_str().unwrap_or_default();
    let uhs = xsts["DisplayClaims"]["xui"][0]["uhs"]
        .as_str()
        .unwrap_or_default();
    let xuid = xsts["DisplayClaims"]["xui"][0]["xid"]
        .as_str()
        .unwrap_or_default()
        .to_string();

    // Minecraft
    let r = client
        .post("https://api.minecraftservices.com/authentication/login_with_xbox")
        .json(&json!({ "identityToken": format!("XBL3.0 x={uhs};{jeton_xsts}") }))
        .send()
        .await?;
    if !r.status().is_success() {
        return Err(AuthErreur::Minecraft(r.text().await.unwrap_or_default()));
    }
    let mc: serde_json::Value = r.json().await?;
    let jeton_mc = mc["access_token"].as_str().unwrap_or_default().to_string();
    let expire = chrono::Utc::now().timestamp() + mc["expires_in"].as_i64().unwrap_or(86400);

    // Profil (404 = le compte ne possède pas Minecraft Java)
    let r = client
        .get("https://api.minecraftservices.com/minecraft/profile")
        .bearer_auth(&jeton_mc)
        .send()
        .await?;
    if r.status() == reqwest::StatusCode::NOT_FOUND {
        return Err(AuthErreur::PasDeJeu);
    }
    let profil: serde_json::Value = r.error_for_status()?.json().await?;
    let session = Session {
        pseudo: profil["name"].as_str().unwrap_or_default().to_string(),
        uuid: profil["id"].as_str().unwrap_or_default().to_string(),
        jeton: jeton_mc.clone(),
        xuid: xuid.clone(),
    };

    enregistrer(Cache {
        refresh_token: jetons.refresh_token,
        mc_token: jeton_mc,
        mc_expire: expire,
        pseudo: session.pseudo.clone(),
        uuid: session.uuid.clone(),
        xuid,
        client: client_id.to_string(),
    });
    Ok(session)
}

/// UUID hors-ligne, calculé comme Minecraft : UUID v3 de "OfflinePlayer:<pseudo>".
pub fn uuid_hors_ligne(pseudo: &str) -> String {
    let mut octets = md5::compute(format!("OfflinePlayer:{pseudo}")).0;
    octets[6] = (octets[6] & 0x0f) | 0x30;
    octets[8] = (octets[8] & 0x3f) | 0x80;
    hex::encode(octets)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::coffre::CoffreMemoire;

    /// msa.json écrit par les versions qui gardaient les jetons dans le fichier
    const ANCIEN_MSA: &str = r#"{
  "actif": "uuid-b",
  "comptes": [
    { "refresh_token": "M.R-a", "mc_token": "eyJ-a", "mc_expire": 1700000000, "pseudo": "Alice", "uuid": "uuid-a", "xuid": "1" },
    { "refresh_token": "M.R-b", "mc_token": "eyJ-b", "mc_expire": 1700000001, "pseudo": "Bob", "uuid": "uuid-b", "xuid": "2" }
  ]
}"#;

    #[test]
    fn migration_deplace_les_jetons_dans_le_coffre() {
        let coffre = CoffreMemoire::default();
        let (f, nouveau) = lire_et_migrer(ANCIEN_MSA, &coffre);
        let nouveau = nouveau.expect("le fichier doit être réécrit");
        // plus aucun jeton dans le fichier…
        assert!(!nouveau.contains("M.R-") && !nouveau.contains("eyJ-"));
        assert!(!nouveau.contains("refresh_token") && !nouveau.contains("mc_token"));
        // … mais les comptes et le compte actif sont gardés
        let relu = analyser(&nouveau);
        assert_eq!(relu, f);
        assert_eq!(relu.actif, "uuid-b");
        let pseudos: Vec<_> = relu.comptes.iter().map(|c| c.pseudo.as_str()).collect();
        assert_eq!(pseudos, ["Alice", "Bob"]);
        assert_eq!(relu.comptes[1].mc_expire, 1700000001);
        // les jetons sont dans le coffre, un jeu par compte
        let b = avec_jetons(relu.comptes[1].clone(), &coffre);
        assert_eq!(
            (b.refresh_token.as_str(), b.mc_token.as_str()),
            ("M.R-b", "eyJ-b")
        );
        assert_eq!(coffre.lire("uuid-a").unwrap().refresh_token, "M.R-a");
        // deuxième lecture : rien à migrer
        assert!(lire_et_migrer(&nouveau, &coffre).1.is_none());
    }

    #[test]
    fn migration_du_tres_ancien_format_a_un_compte() {
        let coffre = CoffreMemoire::default();
        let ancien = r#"{"refresh_token":"M.R","mc_token":"eyJ","mc_expire":5,"pseudo":"Solo","uuid":"u","xuid":"x"}"#;
        let (f, nouveau) = lire_et_migrer(ancien, &coffre);
        assert!(!nouveau.unwrap().contains("M.R"));
        assert_eq!(f.actif, "u");
        assert_eq!(coffre.lire("u").unwrap().mc_token, "eyJ");
    }

    #[test]
    fn coffre_indisponible_ne_perd_aucun_jeton() {
        let coffre = CoffreMemoire {
            en_panne: true,
            ..Default::default()
        };
        let (f, nouveau) = lire_et_migrer(ANCIEN_MSA, &coffre);
        assert!(nouveau.is_none(), "le fichier ne doit pas être réécrit");
        assert_eq!(f.comptes[0].refresh_token, "M.R-a");
    }
}
