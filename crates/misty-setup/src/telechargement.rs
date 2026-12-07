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
//! Les versions à installer et leur téléchargement.
//!
//! L'installateur ne contient pas le launcher : il demande au site la dernière version de chaque
//! canal (`https://mistly.cc/api/launcher/channels`, voir Mistly-Web `routes::api_canaux`), puis
//! télécharge son archive Windows (`Misty-<version>.zip`). Un installateur ancien installe donc
//! toujours la dernière version. Comme pour la mise à jour automatique
//! (crates/misty-core/src/systeme/update.rs), rien n'est installé sans vérifier l'empreinte
//! (`<zip>.sha256`) et la signature (`<zip>.minisig`, clé `CLE_PUBLIQUE`) de l'archive.

use std::io::Read;

/// Les versions des canaux, données par le site.
pub const URL_CANAUX: &str = "https://mistly.cc/api/launcher/channels";

/// Clé publique des mises à jour (la même que `app_info::CLE_PUBLIQUE_MAJ`, vérifié par un test).
pub const CLE_PUBLIQUE: &str = "RWS9VUZ3skhhf6tZwpMWvwWzIKpGFXf9Q2+xM/8BgaBNzHfWSPxCzwSL";

/// Taille maximale acceptée pour l'archive (le launcher fait environ 30 Mo).
const TAILLE_MAX: u64 = 512 * 1024 * 1024;

/// Une erreur à afficher : clé de traduction (`Setup_Err_*`) et détail éventuel (`{0}`).
#[derive(Debug, Clone, PartialEq)]
pub struct Erreur {
    pub cle: &'static str,
    pub detail: String,
}

impl Erreur {
    pub fn new(cle: &'static str) -> Self {
        Erreur {
            cle,
            detail: String::new(),
        }
    }
    pub fn avec(cle: &'static str, detail: impl ToString) -> Self {
        Erreur {
            cle,
            detail: detail.to_string(),
        }
    }
}

/// Une version à installer.
#[derive(Debug, Clone, PartialEq)]
pub struct Cible {
    pub version: String,
    pub url: String,
    pub taille: u64,
}

/// Canaux, dans l'ordre de l'interface : release, bêta, dev.
pub const CANAUX: [&str; 3] = ["release", "beta", "dev"];

/// Lit la réponse du site : la cible Windows de chaque canal (None si le canal n'en a pas).
pub fn lire_canaux(json: &str) -> Option<[Option<Cible>; 3]> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let cible = |canal: &str| -> Option<Cible> {
        let c = v.get(canal)?;
        let w = c.get("windows")?;
        Some(Cible {
            version: c.get("version")?.as_str()?.to_string(),
            url: w.get("url")?.as_str()?.to_string(),
            taille: w.get("size").and_then(|t| t.as_u64()).unwrap_or(0),
        })
    };
    let canaux = CANAUX.map(cible);
    canaux.iter().any(Option::is_some).then_some(canaux)
}

fn client() -> Result<reqwest::blocking::Client, reqwest::Error> {
    reqwest::blocking::Client::builder()
        .user_agent(concat!("Mistly-Setup/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(std::time::Duration::from_secs(15))
        .build()
}

/// Demande les versions au site (`MISTLY_SETUP_CANAUX` : une autre adresse, pour les essais).
pub fn chercher_canaux() -> Option<[Option<Cible>; 3]> {
    let url = std::env::var("MISTLY_SETUP_CANAUX").unwrap_or_else(|_| URL_CANAUX.into());
    let texte = client()
        .ok()?
        .get(url)
        .timeout(std::time::Duration::from_secs(20))
        .send()
        .ok()?
        .text()
        .ok()?;
    lire_canaux(&texte)
}

fn texte(client: &reqwest::blocking::Client, url: &str) -> Result<String, Erreur> {
    client
        .get(url)
        .timeout(std::time::Duration::from_secs(30))
        .send()
        .and_then(|r| r.error_for_status())
        .and_then(|r| r.text())
        .map_err(|_| Erreur::new("Setup_Err_Telechargement"))
}

/// Télécharge et vérifie l'archive de `cible`, puis en sort `Misty.exe`. `avancement` reçoit la
/// part téléchargée (0 à 1).
pub fn telecharger(cible: &Cible, avancement: impl Fn(f32)) -> Result<Vec<u8>, Erreur> {
    let client = client().map_err(|_| Erreur::new("Setup_Err_Telechargement"))?;
    let mut reponse = client
        .get(&cible.url)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|_| Erreur::new("Setup_Err_Telechargement"))?;
    let total = reponse.content_length().unwrap_or(cible.taille).max(1);
    if total > TAILLE_MAX {
        return Err(Erreur::new("Setup_Err_Archive"));
    }
    let mut zip = Vec::with_capacity(total as usize);
    let mut tampon = vec![0u8; 64 * 1024];
    let mut dernier = 0.0f32;
    loop {
        let n = reponse
            .read(&mut tampon)
            .map_err(|_| Erreur::new("Setup_Err_Telechargement"))?;
        if n == 0 {
            break;
        }
        zip.extend_from_slice(&tampon[..n]);
        if zip.len() as u64 > TAILLE_MAX {
            return Err(Erreur::new("Setup_Err_Archive"));
        }
        let part = (zip.len() as f32 / total as f32).min(1.0);
        if part - dernier >= 0.01 {
            dernier = part;
            avancement(part);
        }
    }
    avancement(1.0);

    let sha256 = texte(&client, &format!("{}.sha256", cible.url))?;
    let signature = texte(&client, &format!("{}.minisig", cible.url))?;
    verifier(&zip, &sha256, &signature, CLE_PUBLIQUE)?;
    extraire_exe(&zip)
}

/// Empreinte SHA-256 et signature minisign de l'archive (mêmes règles que
/// `update::verifier_archive` du launcher).
pub fn verifier(octets: &[u8], sha256: &str, signature: &str, cle: &str) -> Result<(), Erreur> {
    use sha2::{Digest, Sha256};
    let attendu = sha256
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if attendu != hex::encode(Sha256::digest(octets)) {
        return Err(Erreur::new("Setup_Err_Verification"));
    }
    minisign_verify::PublicKey::from_base64(cle.trim())
        .and_then(|cle| {
            let sig = minisign_verify::Signature::decode(signature)?;
            cle.verify(octets, &sig, false)
        })
        .map_err(|_| Erreur::new("Setup_Err_Verification"))
}

/// `Misty-<version>/Misty.exe` dans l'archive.
pub fn extraire_exe(zip: &[u8]) -> Result<Vec<u8>, Erreur> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(zip))
        .map_err(|_| Erreur::new("Setup_Err_Archive"))?;
    let indice = (0..archive.len())
        .find(|&i| {
            archive.name_for_index(i).is_some_and(|n| {
                let Ok(n) = n else { return false };
                let n = n.replace('\\', "/");
                n.rsplit('/').next() == Some("Misty.exe") && n.matches('/').count() <= 1
            })
        })
        .ok_or_else(|| Erreur::new("Setup_Err_Archive"))?;
    let mut fichier = archive
        .by_index(indice)
        .map_err(|_| Erreur::new("Setup_Err_Archive"))?;
    let mut exe = Vec::new();
    fichier
        .read_to_end(&mut exe)
        .map_err(|_| Erreur::new("Setup_Err_Archive"))?;
    if exe.is_empty() {
        return Err(Erreur::new("Setup_Err_Archive"));
    }
    Ok(exe)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meme_cle_que_le_launcher() {
        assert_eq!(
            CLE_PUBLIQUE,
            misty_core::systeme::app_info::CLE_PUBLIQUE_MAJ
        );
    }

    #[test]
    fn lit_les_canaux_du_site() {
        let json = r#"{
            "release": {"version": "0.5.1", "tag": "0.5.1", "windows": {"url": "https://x/Misty-0.5.1.zip", "size": 10}, "linux": null},
            "beta": {"version": "0.5.2-beta.1", "tag": "0.5.2-beta.1", "windows": {"url": "https://x/Misty-0.5.2-beta.1.zip", "size": 11}},
            "dev": {"version": "0.5.2-dev.7", "tag": "dev-latest", "windows": null}
        }"#;
        let [r, b, d] = lire_canaux(json).unwrap();
        assert_eq!(r.unwrap().version, "0.5.1");
        let b = b.unwrap();
        assert_eq!(
            (b.url.as_str(), b.taille),
            ("https://x/Misty-0.5.2-beta.1.zip", 11)
        );
        assert!(d.is_none());
        assert!(lire_canaux(r#"{"release": null, "beta": null, "dev": null}"#).is_none());
        assert!(lire_canaux("pas du json").is_none());
    }

    fn archive(chemin: &str) -> Vec<u8> {
        use std::io::Write;
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        zip.start_file(chemin, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"MZ exe").unwrap();
        zip.finish().unwrap().into_inner()
    }

    #[test]
    fn sort_l_exe_de_l_archive() {
        assert_eq!(
            extraire_exe(&archive("Misty-0.5.2/Misty.exe")).unwrap(),
            b"MZ exe"
        );
        assert!(extraire_exe(&archive("Misty-0.5.2/LICENSE.txt")).is_err());
        assert!(extraire_exe(b"pas un zip").is_err());
    }

    #[test]
    fn refuse_une_mauvaise_empreinte() {
        let e = verifier(b"zip", &"0".repeat(64), "", CLE_PUBLIQUE).unwrap_err();
        assert_eq!(e.cle, "Setup_Err_Verification");
        // bonne empreinte, signature absente : refusé aussi
        use sha2::{Digest, Sha256};
        let sha = hex::encode(Sha256::digest(b"zip"));
        assert!(verifier(b"zip", &sha, "", CLE_PUBLIQUE).is_err());
    }
}
