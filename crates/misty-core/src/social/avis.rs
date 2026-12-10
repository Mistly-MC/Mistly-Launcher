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
//! Avis des joueurs : la fenêtre « Qu'est-ce qu'on peut améliorer ? » (5 étoiles et un texte),
//! proposée au démarrage après les patch notes. Envoyée au site (Mistly-Web `avis.rs`), que
//! l'équipe lit dans son tableau de bord. Un avis par personne : le compte Minecraft du jeton
//! Mistly quand il y en a un, sinon l'identifiant d'installation ; un nouvel avis remplace l'ancien.

use crate::social::reseau;
use crate::systeme::{app_info, http, loc, reglages, telemetry};

/// Adresse des avis sur le site.
pub const API: &str = "https://mistly.cc/api/feedback";
/// Longueur maximale du texte (la même que le site).
pub const MAX_TEXTE: usize = 2_000;

const JOUR: i64 = 24 * 3600;
/// « Me le rappeler » : la fenêtre revient dans 3 jours.
const RAPPEL: i64 = 3 * JOUR;
/// Après un avis envoyé : redemandé dans 4 mois (le nouvel avis remplace l'ancien).
const APRES_ENVOI: i64 = 120 * JOUR;
/// Premier lancement : pas avant 2 jours d'utilisation.
const PREMIER: i64 = 2 * JOUR;

fn maintenant() -> i64 {
    chrono::Utc::now().timestamp()
}

/// La fenêtre est à proposer maintenant.
pub fn a_proposer() -> bool {
    let r = reglages::lire();
    !r.avis_jamais && r.avis_prochain <= maintenant()
}

/// Premier lancement (parcours d'accueil) : la fenêtre attend 2 jours.
pub fn premier_lancement() {
    if reglages::lire().avis_prochain == 0 {
        reglages::modifier(|r| r.avis_prochain = maintenant() + PREMIER);
    }
}

/// « Me le rappeler plus tard ».
pub fn plus_tard() {
    reglages::modifier(|r| r.avis_prochain = maintenant() + RAPPEL);
}

/// « Ne plus afficher ».
pub fn jamais() {
    reglages::modifier(|r| r.avis_jamais = true);
}

/// Envoie l'avis (note de 1 à 5). Réussi : la fenêtre ne revient pas avant 4 mois.
pub async fn envoyer(note: u8, texte: &str) -> anyhow::Result<()> {
    anyhow::ensure!((1..=5).contains(&note), "rating out of range");
    let texte: String = texte.trim().chars().take(MAX_TEXTE).collect();
    let corps = serde_json::json!({
        "rating": note,
        "text": texte,
        "id": telemetry::id(),
        "version": app_info::VERSION,
        "lang": loc::code(),
    });
    let mut requete = http::client().post(API).json(&corps);
    if let Some(jeton) = reseau::jeton().await {
        requete = requete.bearer_auth(jeton);
    }
    requete.send().await?.error_for_status()?;
    reglages::modifier(|r| r.avis_prochain = maintenant() + APRES_ENVOI);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::systeme::contexte;

    #[test]
    fn calendrier() {
        let dossier = std::env::temp_dir().join(format!("misty-test-avis-{}", std::process::id()));
        let _garde = contexte::pour_test(&dossier);
        // jamais proposée : à proposer (mise à jour d'une ancienne version)
        assert!(a_proposer());
        plus_tard();
        assert!(!a_proposer());
        reglages::modifier(|r| r.avis_prochain = 0);
        premier_lancement();
        assert!(!a_proposer());
        reglages::modifier(|r| r.avis_prochain = 1);
        assert!(a_proposer());
        jamais();
        assert!(!a_proposer());
    }
}
