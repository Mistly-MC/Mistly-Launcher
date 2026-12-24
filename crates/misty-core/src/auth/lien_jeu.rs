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
//! Changer de compte en jeu : Mistly Client demande au launcher la liste des comptes Microsoft
//! ajoutés, puis la session de celui que le joueur choisit, sans relancer le jeu.
//!
//! Le launcher écoute sur 127.0.0.1 (port choisi par le système) et donne au jeu qu'il lance
//! l'adresse et un secret aléatoire dans la variable d'environnement `MISTLY_COMPTES`
//! (`<port>:<secret>`) : une variable d'environnement n'est lisible que par le joueur lui-même,
//! pas par les autres comptes de l'ordinateur (contrairement à la ligne de commande).
//!
//! Sécurité :
//! - chaque requête porte `Authorization: Bearer <secret>` (comparé en temps constant) ;
//! - une requête de navigateur (en-tête `Origin`) ou pour un autre hôte (`Host`, rebinding DNS)
//!   est refusée : une page web ne peut pas lire les comptes ;
//! - seul le jeton Minecraft (24 h) part, jamais le jeton de renouvellement Microsoft ;
//! - au plus `MAX_JETONS` sessions par minute ; rien n'est journalisé du jeton.

use crate::auth::account;
use serde_json::json;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// Nom de la variable d'environnement lue par Mistly Client.
pub const VARIABLE: &str = "MISTLY_COMPTES";
const TAILLE_MAX: usize = 8 * 1024;
const DELAI: Duration = Duration::from_secs(5);
const MAX_JETONS: usize = 6;

struct Lien {
    port: u16,
    secret: String,
}

static LIEN: OnceLock<Option<Lien>> = OnceLock::new();
static DONNES: Mutex<Vec<Instant>> = Mutex::new(Vec::new());

/// La valeur de `MISTLY_COMPTES` pour le jeu, après avoir démarré l'écoute (une fois). None : pas
/// de runtime (outils, tests) ou port refusé ; le jeu n'offre alors pas le changement de compte.
pub fn valeur() -> Option<String> {
    LIEN.get_or_init(demarrer)
        .as_ref()
        .map(|l| format!("{}:{}", l.port, l.secret))
}

fn demarrer() -> Option<Lien> {
    let runtime = crate::systeme::contexte::actuel().runtime.clone()?;
    let ecoute = std::net::TcpListener::bind(("127.0.0.1", 0)).ok()?;
    ecoute.set_nonblocking(true).ok()?;
    let port = ecoute.local_addr().ok()?.port();
    let secret = hex::encode(rand::random::<[u8; 32]>());
    let attendu = secret.clone();
    runtime.spawn(async move {
        let Ok(ecoute) = tokio::net::TcpListener::from_std(ecoute) else {
            return;
        };
        loop {
            let Ok((flux, _)) = ecoute.accept().await else {
                // plus de fichiers libres, par exemple : ne pas tourner à vide
                tokio::time::sleep(Duration::from_millis(200)).await;
                continue;
            };
            let attendu = attendu.clone();
            tokio::spawn(async move {
                let _ = tokio::time::timeout(Duration::from_secs(30), servir(flux, &attendu, port))
                    .await;
            });
        }
    });
    Some(Lien { port, secret })
}

async fn servir(mut flux: tokio::net::TcpStream, secret: &str, port: u16) -> std::io::Result<()> {
    let mut tampon = Vec::with_capacity(1024);
    let mut morceau = [0u8; 1024];
    let fin = loop {
        let lu = tokio::time::timeout(DELAI, flux.read(&mut morceau))
            .await
            .map_err(|_| std::io::ErrorKind::TimedOut)??;
        if lu == 0 {
            return Ok(());
        }
        tampon.extend_from_slice(&morceau[..lu]);
        if let Some(i) = tampon.windows(4).position(|f| f == b"\r\n\r\n") {
            break i;
        }
        if tampon.len() > TAILLE_MAX {
            return repondre(&mut flux, 413, &json!({})).await;
        }
    };
    let entete = String::from_utf8_lossy(&tampon[..fin]).into_owned();
    let (statut, corps) = traiter(&entete, secret, port).await;
    repondre(&mut flux, statut, &corps).await
}

/// La réponse à une requête (ligne et en-têtes, sans corps : le jeu n'en envoie pas).
async fn traiter(entete: &str, secret: &str, port: u16) -> (u16, serde_json::Value) {
    let mut lignes = entete.split("\r\n");
    let mut premiere = lignes.next().unwrap_or_default().split(' ');
    let (methode, chemin) = (
        premiere.next().unwrap_or_default(),
        premiere.next().unwrap_or_default(),
    );
    let mut autorise = false;
    let mut hote_ok = false;
    for ligne in lignes {
        let Some((nom, valeur)) = ligne.split_once(':') else {
            continue;
        };
        let valeur = valeur.trim();
        match nom.trim().to_ascii_lowercase().as_str() {
            // une page web : jamais
            "origin" => return (403, json!({})),
            "host" => {
                hote_ok =
                    valeur == format!("127.0.0.1:{port}") || valeur == format!("localhost:{port}")
            }
            "authorization" => {
                autorise = valeur
                    .strip_prefix("Bearer ")
                    .is_some_and(|v| egal_temps_constant(v.as_bytes(), secret.as_bytes()))
            }
            _ => {}
        }
    }
    if !hote_ok || !autorise {
        return (403, json!({}));
    }
    match (methode, chemin) {
        ("GET", "/comptes") => {
            // les comptes Microsoft, puis les pseudos hors ligne du launcher
            let mut comptes: Vec<_> = account::comptes()
                .into_iter()
                .map(|c| json!({ "uuid": c.uuid, "pseudo": c.pseudo, "type": "msa" }))
                .collect();
            comptes.extend(crate::social::pseudos::lire().into_iter().map(
                |p| json!({ "uuid": account::uuid_hors_ligne(&p), "pseudo": p, "type": "offline" }),
            ));
            (200, json!({ "comptes": comptes }))
        }
        ("POST", chemin) if chemin.starts_with("/compte/") => {
            let uuid = &chemin["/compte/".len()..];
            if uuid.is_empty()
                || uuid.len() > 36
                || !uuid.bytes().all(|o| o.is_ascii_hexdigit() || o == b'-')
            {
                return (400, json!({}));
            }
            let uuid = uuid.replace('-', "").to_ascii_lowercase();
            // un pseudo hors ligne : pas de jeton à donner (le jeu le joue hors ligne)
            if let Some(p) = crate::social::pseudos::lire()
                .into_iter()
                .find(|p| account::uuid_hors_ligne(p) == uuid)
            {
                crate::systeme::journal::info(
                    "Changement de compte demandé par le jeu (hors ligne)",
                );
                return (
                    200,
                    json!({ "pseudo": p, "uuid": uuid, "jeton": "0", "xuid": "", "type": "offline" }),
                );
            }
            if !jeton_permis() {
                crate::systeme::journal::info("Changement de compte en jeu : trop de demandes");
                return (429, json!({}));
            }
            crate::systeme::journal::info("Changement de compte demandé par le jeu");
            match account::session_du_compte(&uuid).await {
                Ok(s) => (
                    200,
                    json!({ "pseudo": s.pseudo, "uuid": s.uuid, "jeton": s.jeton, "xuid": s.xuid, "type": "msa" }),
                ),
                // le jeu dit au joueur de se reconnecter dans le launcher
                Err(account::SessionJeu::Refuse) => (401, json!({})),
                Err(account::SessionJeu::Inconnu) => {
                    crate::systeme::journal::info("Changement de compte en jeu : compte inconnu");
                    (404, json!({}))
                }
            }
        }
        _ => (404, json!({})),
    }
}

/// Au plus `MAX_JETONS` sessions données par minute.
fn jeton_permis() -> bool {
    let mut donnes = DONNES.lock().unwrap_or_else(|e| e.into_inner());
    let maintenant = Instant::now();
    donnes.retain(|t| maintenant.duration_since(*t) < Duration::from_secs(60));
    if donnes.len() >= MAX_JETONS {
        return false;
    }
    donnes.push(maintenant);
    true
}

fn egal_temps_constant(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

async fn repondre(
    flux: &mut tokio::net::TcpStream,
    statut: u16,
    corps: &serde_json::Value,
) -> std::io::Result<()> {
    let corps = corps.to_string();
    let texte = format!(
        "HTTP/1.1 {statut} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{corps}",
        if statut == 200 { "OK" } else { "Error" },
        corps.len()
    );
    flux.write_all(texte.as_bytes()).await?;
    flux.shutdown().await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temps_constant() {
        assert!(egal_temps_constant(b"abc", b"abc"));
        assert!(!egal_temps_constant(b"abc", b"abd"));
        assert!(!egal_temps_constant(b"abc", b"ab"));
    }

    #[tokio::test]
    async fn refuse_sans_secret_ni_hote() {
        let (statut, _) = traiter("GET /comptes HTTP/1.1\r\nHost: 127.0.0.1:5", "s", 5).await;
        assert_eq!(statut, 403);
        let (statut, _) = traiter(
            "GET /comptes HTTP/1.1\r\nHost: evil.example:5\r\nAuthorization: Bearer s",
            "s",
            5,
        )
        .await;
        assert_eq!(statut, 403);
        let (statut, _) = traiter(
            "GET /comptes HTTP/1.1\r\nHost: 127.0.0.1:5\r\nOrigin: https://x\r\nAuthorization: Bearer s",
            "s",
            5,
        )
        .await;
        assert_eq!(statut, 403);
        let (statut, _) = traiter(
            "POST /compte/../x HTTP/1.1\r\nHost: 127.0.0.1:5\r\nAuthorization: Bearer s",
            "s",
            5,
        )
        .await;
        assert_eq!(statut, 400);
    }
}
