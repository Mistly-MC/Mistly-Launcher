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
//! Serveurs : la page Serveurs du launcher (sponsors, sélection de Mistly, autres serveurs).
//!
//! - La liste vient du site (`mistly.cc/api/client/servers`), pour que les sponsors et la sélection
//!   changent sans nouvelle version du launcher. Hors ligne, ou si le site ne répond pas, le
//!   launcher garde la liste écrite dans `serveurs.json`.
//! - L'état de chaque serveur (joueurs en ligne, message du jour, icône, latence) vient du serveur
//!   lui-même, par le « Server List Ping » de Minecraft, comme la liste multijoueur du jeu.

use crate::systeme::http;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const API: &str = "https://mistly.cc/api/client/servers";
const INTEGREE: &str = include_str!("serveurs.json");
/// Port de Minecraft quand l'adresse n'en donne pas
const PORT: u16 = 25565;
/// Un serveur qui ne répond pas dans ce délai est affiché hors ligne
const DELAI: Duration = Duration::from_secs(5);
/// Attente de l'enregistrement SRV, comprise dans `DELAI`.
const DELAI_SRV: Duration = Duration::from_secs(2);
/// Taille maximale d'une réponse de statut (icône en base64 comprise)
const REPONSE_MAX: usize = 256 * 1024;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Serveur {
    pub name: String,
    pub address: String,
    #[serde(default)]
    pub description: String,
    /// "sponsor", "recommended" ou "" (les autres)
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub tags: Vec<String>,
    /// Langue parlée sur le serveur ("EN", "FR"…)
    #[serde(default)]
    pub language: String,
    /// Site ou Discord du serveur (sponsors)
    #[serde(default)]
    pub website: String,
    /// Logo carré (URL), en attendant l'icône que le serveur envoie au ping
    #[serde(default)]
    pub icon: String,
    /// Bannière 3:1 (URL) : fond de la carte du sponsor et promotion sur l'accueil
    #[serde(default)]
    pub banner: String,
    /// Pas encore ouvert : affiché « Bientôt », sans ping ni Rejoindre / Ajouter / Copier
    #[serde(default)]
    pub coming_soon: bool,
}

impl Serveur {
    pub fn sponsor(&self) -> bool {
        self.category == "sponsor"
    }
    pub fn recommande(&self) -> bool {
        self.category == "recommended"
    }
}

#[derive(Deserialize)]
struct Liste {
    servers: Vec<Serveur>,
}

/// Lit une liste ; les entrées sans nom ou sans adresse sont ignorées.
fn lire(texte: &str) -> Option<Vec<Serveur>> {
    let liste: Liste = serde_json::from_str(texte).ok()?;
    let serveurs: Vec<Serveur> = liste
        .servers
        .into_iter()
        .filter(|s| !s.name.trim().is_empty() && adresse_valide(&s.address))
        .collect();
    (!serveurs.is_empty()).then_some(serveurs)
}

/// La liste écrite dans le launcher.
pub fn integree() -> Vec<Serveur> {
    lire(INTEGREE).unwrap_or_default()
}

/// Adresse de la liste : le site, ou en développement `MISTY_SERVEURS_URL` (une liste pas encore
/// en ligne).
fn api() -> String {
    #[cfg(debug_assertions)]
    if let Ok(url) = std::env::var("MISTY_SERVEURS_URL") {
        return url;
    }
    API.to_string()
}

/// La liste du site, sinon celle du launcher. Sponsors d'abord, puis la sélection, puis les autres
/// (dans l'ordre du fichier).
pub async fn liste() -> Vec<Serveur> {
    let du_site = async {
        let texte = tokio::time::timeout(DELAI, http::get_text(&api()))
            .await
            .ok()?
            .ok()?;
        lire(&texte)
    };
    let mut serveurs = du_site.await.unwrap_or_else(integree);
    serveurs.sort_by_key(|s| {
        if s.sponsor() {
            0
        } else if s.recommande() {
            1
        } else {
            2
        }
    });
    serveurs
}

/// Adresse acceptable : un nom d'hôte (lettres, chiffres, points, tirets) et un port éventuel.
pub fn adresse_valide(adresse: &str) -> bool {
    let Some((hote, port)) = decouper(adresse) else {
        return false;
    };
    port > 0
        && !hote.is_empty()
        && hote.len() <= 253
        && hote
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
}

/// "play.exemple.net:25566" → ("play.exemple.net", 25566)
pub fn decouper(adresse: &str) -> Option<(String, u16)> {
    let adresse = adresse.trim();
    match adresse.rsplit_once(':') {
        Some((hote, port)) => Some((hote.to_lowercase(), port.parse().ok()?)),
        None => Some((adresse.to_lowercase(), PORT)),
    }
}

/// État d'un serveur, d'après sa réponse au ping.
#[derive(Clone, Debug, Default)]
pub struct Statut {
    pub joueurs: u64,
    pub max: u64,
    /// Message du jour, sans les codes de couleur
    pub motd: String,
    /// Version annoncée ("Requires MC 1.8 / 1.21")
    pub version: String,
    /// Icône du serveur (PNG 64 × 64)
    pub icone: Option<Vec<u8>>,
    pub latence_ms: u64,
}

fn ecrire_varint(sortie: &mut Vec<u8>, valeur: i32) {
    let mut v = valeur as u32;
    loop {
        if v & !0x7F == 0 {
            sortie.push(v as u8);
            return;
        }
        sortie.push((v as u8 & 0x7F) | 0x80);
        v >>= 7;
    }
}

async fn lire_varint<R: AsyncReadExt + Unpin>(r: &mut R) -> anyhow::Result<i32> {
    let mut valeur: u32 = 0;
    for i in 0..5 {
        let octet = r.read_u8().await?;
        valeur |= ((octet & 0x7F) as u32) << (7 * i);
        if octet & 0x80 == 0 {
            return Ok(valeur as i32);
        }
    }
    anyhow::bail!("VarInt trop long")
}

/// Le paquet de poignée de main puis la demande de statut.
fn paquets_demande(hote: &str, port: u16) -> Vec<u8> {
    let mut poignee = Vec::new();
    ecrire_varint(&mut poignee, 0x00);
    ecrire_varint(&mut poignee, -1); // version du protocole : n'importe laquelle pour un statut
    ecrire_varint(&mut poignee, hote.len() as i32);
    poignee.extend_from_slice(hote.as_bytes());
    poignee.extend_from_slice(&port.to_be_bytes());
    ecrire_varint(&mut poignee, 1); // état suivant : statut
    let mut sortie = Vec::new();
    ecrire_varint(&mut sortie, poignee.len() as i32);
    sortie.extend_from_slice(&poignee);
    sortie.extend_from_slice(&[0x01, 0x00]); // demande de statut
    sortie
}

/// Où se connecter pour une adresse sans port : l'enregistrement DNS SRV « _minecraft._tcp » du
/// domaine, comme le jeu (le serveur peut être ailleurs que sur le port 25565, et le domaine n'avoir
/// aucune autre adresse). Sans enregistrement, ou si le DNS ne répond pas vite : l'adresse elle-même.
async fn cible(hote: &str) -> (String, u16) {
    use hickory_resolver::{proto::rr::RData, TokioResolver};
    static DNS: std::sync::OnceLock<Option<TokioResolver>> = std::sync::OnceLock::new();
    let directe = || (hote.to_string(), PORT);
    if hote.parse::<std::net::IpAddr>().is_ok() {
        return directe();
    }
    let Some(dns) = DNS.get_or_init(|| TokioResolver::builder_tokio().ok()?.build().ok()) else {
        return directe();
    };
    let question = dns.srv_lookup(format!("_minecraft._tcp.{hote}."));
    let Ok(Ok(reponse)) = tokio::time::timeout(DELAI_SRV, question).await else {
        return directe();
    };
    reponse
        .answers()
        .iter()
        .filter_map(|r| match &r.data {
            RData::SRV(srv) => Some(srv),
            _ => None,
        })
        .min_by_key(|srv| srv.priority)
        .map(|srv| {
            let nom = srv.target.to_utf8();
            (nom.trim_end_matches('.').to_string(), srv.port)
        })
        .filter(|(nom, port)| !nom.is_empty() && *port > 0)
        .unwrap_or_else(directe)
}

/// Interroge le serveur (Server List Ping). Erreur : hors ligne, injoignable ou réponse illisible.
pub async fn ping(adresse: &str) -> anyhow::Result<Statut> {
    let (hote, port) =
        decouper(adresse).ok_or_else(|| anyhow::anyhow!("adresse invalide : {adresse}"))?;
    tokio::time::timeout(DELAI, async {
        // le jeu ne cherche l'enregistrement SRV que pour le port par défaut
        let vers = if port == PORT {
            cible(&hote).await
        } else {
            (hote.clone(), port)
        };
        let debut = Instant::now();
        let mut flux = tokio::net::TcpStream::connect((vers.0.as_str(), vers.1)).await?;
        // la demande garde l'adresse d'origine : certains réseaux s'en servent pour répondre
        flux.write_all(&paquets_demande(&hote, port)).await?;
        let longueur = lire_varint(&mut flux).await?;
        anyhow::ensure!(
            longueur > 0 && (longueur as usize) <= REPONSE_MAX,
            "réponse de taille {longueur}"
        );
        let mut paquet = vec![0u8; longueur as usize];
        flux.read_exact(&mut paquet).await?;
        let latence_ms = debut.elapsed().as_millis() as u64;
        let mut curseur = std::io::Cursor::new(paquet);
        anyhow::ensure!(lire_varint(&mut curseur).await? == 0x00, "paquet inattendu");
        let n = lire_varint(&mut curseur).await? as usize;
        let debut_json = curseur.position() as usize;
        let paquet = curseur.into_inner();
        let json = paquet
            .get(debut_json..debut_json + n)
            .ok_or_else(|| anyhow::anyhow!("réponse coupée"))?;
        let mut statut = statut_depuis_json(&serde_json::from_slice(json)?);
        statut.latence_ms = latence_ms;
        Ok(statut)
    })
    .await
    .map_err(|_| anyhow::anyhow!("{adresse} : pas de réponse"))?
}

fn statut_depuis_json(v: &serde_json::Value) -> Statut {
    use base64::Engine;
    let icone = v["favicon"]
        .as_str()
        .and_then(|f| f.strip_prefix("data:image/png;base64,"))
        .and_then(|b| {
            base64::engine::general_purpose::STANDARD
                .decode(b.replace(['\n', '\r'], ""))
                .ok()
        });
    Statut {
        joueurs: v["players"]["online"].as_u64().unwrap_or(0),
        max: v["players"]["max"].as_u64().unwrap_or(0),
        motd: sans_codes(&texte_chat(&v["description"]))
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join(" · "),
        version: sans_codes(v["version"]["name"].as_str().unwrap_or_default()),
        icone,
        latence_ms: 0,
    }
}

/// Le texte d'un composant de chat (chaîne, ou { text, extra: [...] }).
fn texte_chat(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Array(a) => a.iter().map(texte_chat).collect(),
        serde_json::Value::Object(o) => {
            let mut t = o
                .get("text")
                .and_then(|t| t.as_str())
                .unwrap_or_default()
                .to_string();
            if let Some(extra) = o.get("extra") {
                t.push_str(&texte_chat(extra));
            }
            t
        }
        _ => String::new(),
    }
}

/// Retire les codes de mise en forme (§a, §l…).
fn sans_codes(texte: &str) -> String {
    let mut sortie = String::new();
    let mut code = false;
    for c in texte.chars() {
        if code {
            code = false;
        } else if c == '§' {
            code = true;
        } else {
            sortie.push(c);
        }
    }
    sortie
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn liste_integree_lisible() {
        let l = integree();
        assert!(l.len() >= 5);
        assert!(l.iter().any(Serveur::recommande));
        assert!(l.iter().any(Serveur::sponsor));
        assert!(l.iter().all(|s| adresse_valide(&s.address)));
    }

    #[test]
    fn adresses() {
        assert_eq!(decouper("Play.Ex.net"), Some(("play.ex.net".into(), 25565)));
        assert_eq!(decouper("ex.net:25566"), Some(("ex.net".into(), 25566)));
        assert!(!adresse_valide("ex.net:abc"));
        assert!(!adresse_valide("ex net"));
        assert!(!adresse_valide(""));
    }

    /// Avec Internet : cargo test -p misty-core -- --ignored ping_par_srv
    #[tokio::test]
    #[ignore]
    async fn ping_par_srv() {
        assert_ne!(cible("shatteredsmp.net").await.1, PORT);
        assert_eq!(cible("127.0.0.1").await, ("127.0.0.1".into(), PORT));
        let pas_de_srv = cible("example.com").await;
        assert_eq!(pas_de_srv, ("example.com".into(), PORT));
        assert!(ping("shatteredsmp.net").await.unwrap().max > 0);
    }

    #[test]
    fn varint_et_demande() {
        let mut v = Vec::new();
        ecrire_varint(&mut v, 300);
        assert_eq!(v, [0xAC, 0x02]);
        let mut v = Vec::new();
        ecrire_varint(&mut v, -1);
        assert_eq!(v, [0xFF, 0xFF, 0xFF, 0xFF, 0x0F]);
        let d = paquets_demande("a.b", 25565);
        assert_eq!(d.last(), Some(&0x00));
        assert_eq!(d[0] as usize, d.len() - 3);
    }

    #[test]
    fn statut_lu() {
        let json = serde_json::json!({
            "version": { "name": "§cRequires MC 1.8 / 1.21", "protocol": 47 },
            "players": { "max": 200000, "online": 41234 },
            "description": { "text": "", "extra": [ { "text": "§aHypixel " }, { "text": "Network\n  §bSKYBLOCK" } ] },
            "favicon": "data:image/png;base64,iVBORw0KGgo="
        });
        let s = statut_depuis_json(&json);
        assert_eq!((s.joueurs, s.max), (41234, 200000));
        assert_eq!(s.motd, "Hypixel Network · SKYBLOCK");
        assert_eq!(s.version, "Requires MC 1.8 / 1.21");
        assert_eq!(
            s.icone.as_deref(),
            Some(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A][..])
        );
    }
}
