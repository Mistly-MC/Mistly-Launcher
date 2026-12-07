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
//! - Comptes hors ligne : pas de réseau Mistly.
//! - Signe de vie du launcher (`POST /presence { "page": … }`) chaque minute et à chaque
//!   changement de page : les amis voient « Dans le launcher · Serveurs ».

use crate::auth::account;
use crate::systeme::{contexte::Contexte, http, paths, reglages};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const API: &str = "https://mistly.cc/api/client";
const MOJANG_JOIN: &str = "https://sessionserver.mojang.com/session/minecraft/join";
/// Attente après une preuve ratée, doublée à chaque échec.
const ATTENTE_MIN: Duration = Duration::from_secs(30);
const ATTENTE_MAX: Duration = Duration::from_secs(30 * 60);

/// Pages du launcher que le site connaît.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PageLauncher {
    Accueil,
    Skin,
    Profils,
    Decouvrir,
    Serveurs,
    Amis,
    Notes,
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
            PageLauncher::Notes => "notes",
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
            PageLauncher::Notes,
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
            PageLauncher::Notes => "Onglet_Notes",
            PageLauncher::Options => "Param_Titre",
        }
    }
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

/// UUID (avec tirets) du compte Microsoft actif, seul compte qui a droit au réseau Mistly.
pub fn compte() -> Option<String> {
    super::amis::tirets(&account::session()?.uuid)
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

fn echec() {
    let mut a = ATTENTE.lock().unwrap();
    a.prochaine = Some(Instant::now() + a.delai);
    a.delai = (a.delai * 2).min(ATTENTE_MAX);
}

/// Le jeton Mistly du compte Microsoft actif : celui du fichier, sinon une nouvelle preuve.
/// None : compte hors ligne, ou preuve impossible pour l'instant.
pub async fn jeton() -> Option<String> {
    let moi = compte()?;
    if let Some((_, jeton)) = lire_fichier().filter(|(u, _)| *u == moi) {
        return Some(jeton);
    }
    let _verrou = PREUVE.lock().await;
    // une autre demande vient peut-être de le faire
    if let Some((_, jeton)) = lire_fichier().filter(|(u, _)| *u == moi) {
        return Some(jeton);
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
            Some(jeton)
        }
        Err(e) => {
            crate::systeme::journal::info(&format!("Réseau Mistly : connexion impossible ({e})"));
            echec();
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

async fn prouver() -> anyhow::Result<String> {
    let session = account::session_pour_jouer()
        .await
        .ok_or_else(|| anyhow::anyhow!("pas de compte Microsoft"))?;
    let serveur = hex::encode(rand::random::<[u8; 20]>());
    crate::systeme::journal::info("Réseau Mistly : preuve du compte chez Mojang (join)");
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
    if !r.status().is_success() {
        anyhow::bail!("Mojang : {}", r.status());
    }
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
    std::fs::write(fichier(), contenu.to_string())?;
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
    let _ = requete(|_| http::client().post(format!("{API}/presence")).json(&corps)).await;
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

/// Lance les signes de vie du launcher (comptes Microsoft seulement : ils ne servent qu'aux amis).
pub fn demarrer(contexte: &Contexte) {
    let Some(rt) = &contexte.runtime else {
        return;
    };
    rt.spawn(async {
        if !synchro_immediate() {
            let _ = tokio::time::timeout(Duration::from_secs(60), REVEIL.notified()).await;
        }
        loop {
            let pret = compte().is_some() && reglages::lire().accueil_fait;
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
    if compte().is_none() {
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
    use super::PageLauncher;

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
