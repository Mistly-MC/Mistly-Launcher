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
//! Télémétrie anonyme, seulement si le joueur l'a acceptée (question au premier lancement,
//! interrupteur dans les options).
//!
//! Envoyé au site de Misty (`/api/telemetry`) : un identifiant d'installation tiré au hasard,
//! la version de Misty, Windows, la RAM, la langue, et les événements (démarrage, partie lancée,
//! partie finie ou plantée, mise à jour). Quand une partie plante, les dernières lignes de la
//! console partent avec, nettoyées (dossier personnel, pseudo, jetons). Jamais le compte,
//! le mot de passe ou l'adresse e-mail.
//!
//! Le bouton « Envoyer les logs » de la console envoie un rapport même sans télémétrie :
//! c'est le joueur qui le demande, et il reçoit un code à donner sur Discord.

use crate::{
    systeme::app_info, systeme::http, systeme::journal, systeme::loc, systeme::reglages,
    systeme::system_info,
};
use serde_json::{json, Value};
use std::time::Duration;

const SITE: &str = "https://mistly.cc";

/// Runtime des tâches de fond, celui du contexte (aucun hors de l'application : rien n'est envoyé).
fn runtime() -> Option<tokio::runtime::Handle> {
    crate::systeme::contexte::actuel().runtime.clone()
}

/// Le joueur a-t-il déjà répondu à la question ?
pub fn demandee() -> bool {
    reglages::lire().telemetrie.is_some()
}

pub fn active() -> bool {
    reglages::lire().telemetrie.unwrap_or(false)
}

pub fn activer(oui: bool) {
    reglages::modifier(|r| r.telemetrie = Some(oui));
    journal::info(&format!(
        "Télémétrie {}",
        if oui { "activée" } else { "désactivée" }
    ));
}

/// Identifiant d'installation (aléatoire, sans lien avec le compte).
pub fn id() -> String {
    let id = reglages::lire().telemetrie_id;
    if !id.trim().is_empty() {
        return id;
    }
    let id = uuid::Uuid::new_v4().to_string();
    reglages::modifier(|r| r.telemetrie_id = id.to_string());
    id
}

fn contexte() -> Value {
    json!({
        "id": id(),
        "version": app_info::VERSION,
        "os": system_info::version_windows(),
        "ram_mo": system_info::ram_totale_mo(),
        "langue": loc::code(),
    })
}

/// Envoie un événement en arrière-plan (rien si la télémétrie est coupée ; une erreur réseau est ignorée).
pub fn evenement(nom: &str, donnees: Value) {
    if !active() {
        return;
    }
    let Some(rt) = runtime() else { return };
    let mut corps = contexte();
    corps["event"] = json!(nom);
    corps["data"] = donnees;
    rt.spawn(async move {
        let _ = http::client()
            .post(format!("{SITE}/api/telemetry"))
            .timeout(Duration::from_secs(15))
            .json(&corps)
            .send()
            .await;
    });
}

/// Envoie les dernières lignes de la console. Renvoie le code du rapport.
/// Un rapport manuel au plus par minute (« Send to the team » cliqué en boucle) ; les rapports
/// de plantage passent toujours (le site les limite aussi).
const ATTENTE_RAPPORT: std::time::Duration = std::time::Duration::from_secs(60);

pub async fn rapport(
    raison: &str,
    jeu: &str,
    lignes: Vec<String>,
    pseudo: &str,
) -> anyhow::Result<String> {
    if raison == "manual" {
        static DERNIER: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
        let mut dernier = DERNIER.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(d) = *dernier {
            let reste = ATTENTE_RAPPORT.saturating_sub(d.elapsed());
            if !reste.is_zero() {
                anyhow::bail!(loc::tf("Console_Attendre", &[&reste.as_secs().max(1)]));
            }
        }
        *dernier = Some(std::time::Instant::now());
    }
    let mut corps = contexte();
    corps["reason"] = json!(raison);
    corps["game"] = json!(jeu);
    corps["log"] = json!(nettoyer(&lignes.join("\n"), pseudo));
    let reponse: Value = http::client()
        .post(format!("{SITE}/api/telemetry/report"))
        .timeout(Duration::from_secs(30))
        .json(&corps)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let code = reponse["id"].as_str().unwrap_or_default().to_string();
    if code.is_empty() {
        anyhow::bail!("réponse du site sans code de rapport");
    }
    journal::info(&format!("Rapport envoyé : {code} ({raison})"));
    Ok(code)
}

/// Après une partie plantée : rapport automatique si la télémétrie est active.
pub fn plantage(partie: u64, pseudo: &str) {
    if !active() {
        return;
    }
    let Some(rt) = runtime() else { return };
    let lignes = journal::dernieres(partie, 400);
    let jeu = journal::etat(partie).map(|e| e.titre).unwrap_or_default();
    let pseudo = pseudo.to_string();
    rt.spawn(async move {
        let _ = rapport("crash", &jeu, lignes, &pseudo).await;
    });
}

/// Retire ce qui pourrait identifier le joueur : dossier personnel, pseudo, jetons d'accès.
pub fn nettoyer(texte: &str, pseudo: &str) -> String {
    let mut t = journal::masquer_jetons(texte).into_owned();
    if let Some(maison) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        let maison = maison.to_string_lossy().to_string();
        if maison.len() > 3 {
            t = t.replace(&maison, "~");
            t = t.replace(&maison.replace('\\', "/"), "~");
        }
    }
    if let Ok(nom) = std::env::var("USERNAME").or_else(|_| std::env::var("USER")) {
        if nom.len() > 2 {
            t = t.replace(&nom, "<user>");
        }
    }
    if pseudo.len() > 2 {
        t = t.replace(pseudo, "<player>");
    }
    // les valeurs après --accessToken / --session (les JWT sont déjà cachés)
    let mut sortie = String::with_capacity(t.len());
    let mut masquer = false;
    for (i, mot) in t.split(' ').enumerate() {
        if i > 0 {
            sortie.push(' ');
        }
        if masquer {
            sortie.push_str("<hidden>");
            masquer = false;
        } else {
            sortie.push_str(mot);
            masquer = matches!(mot, "--accessToken" | "--session" | "--clientId" | "--xuid");
        }
    }
    sortie
}

#[cfg(test)]
mod tests {
    #[test]
    fn nettoyage() {
        let t = super::nettoyer("Setting user: Steve --accessToken abc123 next eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.sig ok", "Steve");
        assert_eq!(
            t,
            "Setting user: <player> --accessToken <hidden> next <token> ok"
        );
        // Minecraft 1.7 à 1.12 écrit le jeton collé à d'autres mots, ou en début de ligne
        let t = super::nettoyer(
            "(Session ID is token:eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.sig:0a1b)\neyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.sig",
            "Steve",
        );
        assert_eq!(t, "(Session ID is token:<token>:0a1b)\n<token>");
    }
}
