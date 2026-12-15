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
//! Téléchargement de fichiers avec vérification d'intégrité (SHA-1).

use crate::{systeme::http, systeme::loc};
use futures::StreamExt;
use sha1::{Digest, Sha1};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::io::AsyncWriteExt;

/// Octets reçus par `fichier` depuis le démarrage (vitesse affichée pendant une installation).
static OCTETS: AtomicU64 = AtomicU64::new(0);

/// Total des octets téléchargés par `fichier` depuis le démarrage du launcher.
pub fn octets_recus() -> u64 {
    OCTETS.load(Ordering::Relaxed)
}

/// Télécharge un fichier (via un .part) et vérifie son SHA-1 s'il est connu.
pub async fn fichier(url: &str, destination: &Path, sha1: Option<&str>) -> anyhow::Result<()> {
    if let Some(parent) = destination.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let mut temporaire = destination.as_os_str().to_owned();
    temporaire.push(".part");
    let temporaire = std::path::PathBuf::from(temporaire);

    let reponse = http::client().get(url).send().await?.error_for_status()?;
    let mut flux = reponse.bytes_stream();
    let mut hasher = Sha1::new();
    let ecrit: anyhow::Result<()> = async {
        let mut sortie = tokio::fs::File::create(&temporaire).await?;
        while let Some(morceau) = flux.next().await {
            let morceau = morceau?;
            hasher.update(&morceau);
            OCTETS.fetch_add(morceau.len() as u64, Ordering::Relaxed);
            sortie.write_all(&morceau).await?;
        }
        sortie.flush().await?;
        Ok(())
    }
    .await;
    if let Err(e) = ecrit {
        // un .part à moitié écrit ne garde pas la place (disque plein)
        let _ = tokio::fs::remove_file(&temporaire).await;
        if disque_plein(&e) {
            anyhow::bail!(loc::t("Erreur_DisquePlein"));
        }
        return Err(e);
    }

    if let Some(attendu) = sha1.filter(|s| !s.is_empty()) {
        let obtenu = hex::encode(hasher.finalize());
        if !obtenu.eq_ignore_ascii_case(attendu) {
            let _ = tokio::fs::remove_file(&temporaire).await;
            let nom = destination
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            anyhow::bail!(loc::tf("Erreur_Corrompu", &[&nom]));
        }
    }

    // Remplace l'éventuel fichier existant
    let _ = tokio::fs::remove_file(destination).await;
    tokio::fs::rename(&temporaire, destination).await?;
    Ok(())
}

/// L'erreur vient-elle d'un disque plein ? (`StorageFull`, ou les codes de Windows et Linux)
pub fn disque_plein(e: &anyhow::Error) -> bool {
    e.chain()
        .filter_map(|c| c.downcast_ref::<std::io::Error>())
        .any(|io| {
            let code = io.raw_os_error();
            io.kind() == std::io::ErrorKind::StorageFull
                // ERROR_DISK_FULL, ERROR_HANDLE_DISK_FULL (Windows) ; ENOSPC (Linux)
                || if cfg!(windows) {
                    matches!(code, Some(112) | Some(39))
                } else {
                    code == Some(28)
                }
        })
}

/// SHA-1 d'un fichier, en hexadécimal minuscule.
pub fn sha1_fichier(chemin: &Path) -> std::io::Result<String> {
    use std::io::Read;
    let mut fichier = std::fs::File::open(chemin)?;
    let mut hasher = Sha1::new();
    let mut tampon = vec![0u8; 64 * 1024];
    loop {
        let n = fichier.read(&mut tampon)?;
        if n == 0 {
            break;
        }
        hasher.update(&tampon[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

/// Remplace les caractères interdits dans un nom de fichier Windows.
pub fn nom_fichier_sur(nom: &str) -> String {
    let nom = Path::new(nom)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    nom.chars()
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect()
}
