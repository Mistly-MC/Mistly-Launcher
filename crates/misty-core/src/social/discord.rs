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
//! Statut Discord (Rich Presence).
//!
//! Un seul client pour toute l'application (plusieurs clients avec le même ID se volent la connexion).
//! Il vit dans son propre thread : Discord peut être lent ou fermé, l'interface ne doit jamais attendre.
//!
//! Le statut affiche le logo de Misty avec la tête du joueur en petit, ce que fait le joueur dans le
//! launcher (page ouverte) ou en jeu (« Joue en tant que <pseudo> », version et profil), et un
//! bouton vers le site.

use crate::{systeme::app_info, systeme::loc, systeme::reglages};
use discord_rich_presence::{activity, DiscordIpc, DiscordIpcClient};
use std::sync::mpsc::{self, Sender};
use std::sync::{Mutex, OnceLock};

/// Logo de Misty (Discord accepte une adresse d'image pour le Rich Presence).
const LOGO: &str = "https://mistly.cc/assets/icone.png";
const SITE: &str = "https://mistly.cc";

/// Tête du joueur en petite image : Discord la télécharge lui-même depuis le site de Mistly
/// (`/head/<pseudo>`), qui garde les skins en cache. mc-heads.net, utilisé avant, renvoyait
/// parfois Steve pour un joueur (sa propre limite chez Mojang), et Discord gardait ce Steve.
fn tete(pseudo: &str) -> String {
    format!("{SITE}/head/{}.png", urlencoding::encode(pseudo))
}

/// Page du launcher affichée dans le statut (la même que celle que voient les amis).
pub use super::reseau::PageLauncher as Page;

fn cle(page: Page) -> &'static str {
    match page {
        Page::Accueil => "Discord_Accueil",
        Page::Skin => "Discord_Skin",
        Page::Profils => "Discord_Profils",
        Page::Decouvrir => "Discord_Decouvrir",
        Page::Galerie => "Discord_Galerie",
        Page::Options => "Discord_Options",
        Page::Amis => "Discord_Amis",
        Page::Serveurs => "Discord_Serveurs",
    }
}

/// Statut demandé (le texte est traduit au moment de l'envoi).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Statut {
    Launcher(Page),
    EnJeu {
        version: String,
        mode: String,
        pseudo: String,
    },
}

enum Message {
    Definir(Statut),
    /// Compte choisi dans le launcher : (pseudo, UUID si compte Microsoft)
    Joueur(String, Option<String>),
    /// Plus aucun compte dans le launcher
    SansJoueur,
    Reappliquer,
    Arreter,
}

fn canal() -> &'static Mutex<Sender<Message>> {
    static CANAL: OnceLock<Mutex<Sender<Message>>> = OnceLock::new();
    CANAL.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Message>();
        std::thread::spawn(move || boucle(rx));
        Mutex::new(tx)
    })
}

/// Option "Rich Presence Discord" (activée par défaut).
pub fn active() -> bool {
    reglages::lire().rich_presence
}

pub fn definir(statut: Statut) {
    let _ = canal().lock().unwrap().send(Message::Definir(statut));
}

/// Compte choisi dans le launcher : sa tête est la petite image du statut.
pub fn definir_joueur(pseudo: &str, uuid: Option<&str>) {
    let _ = canal().lock().unwrap().send(Message::Joueur(
        pseudo.to_string(),
        uuid.map(str::to_string),
    ));
}

/// Aucun compte dans le launcher : pas de petite image dans le statut.
pub fn retirer_joueur() {
    let _ = canal().lock().unwrap().send(Message::SansJoueur);
}

/// À appeler quand l'option ou la langue change.
pub fn reappliquer() {
    let _ = canal().lock().unwrap().send(Message::Reappliquer);
}

pub fn arreter() {
    let _ = canal().lock().unwrap().send(Message::Arreter);
}

fn boucle(rx: mpsc::Receiver<Message>) {
    let debut = chrono::Utc::now().timestamp();
    let mut debut_jeu = debut;
    let mut client: Option<DiscordIpcClient> = None;
    let mut actuel: Option<Statut> = None;
    let mut joueur: Option<(String, Option<String>)> = None;

    while let Ok(message) = rx.recv() {
        match message {
            Message::Definir(s) => {
                // le chrono repart quand une partie commence
                if matches!(s, Statut::EnJeu { .. })
                    && !matches!(actuel, Some(Statut::EnJeu { .. }))
                {
                    debut_jeu = chrono::Utc::now().timestamp();
                }
                actuel = Some(s);
            }
            Message::Joueur(pseudo, uuid) => {
                let nouveau = Some((pseudo, uuid));
                if joueur == nouveau {
                    continue;
                }
                joueur = nouveau;
            }
            Message::SansJoueur => {
                if joueur.take().is_none() {
                    continue;
                }
            }
            Message::Reappliquer => {}
            Message::Arreter => {
                if let Some(c) = client.as_mut() {
                    let _ = c.close();
                }
                return;
            }
        }

        // Connexion à la demande (Discord a pu être lancé après Misty)
        if client.is_none() {
            let mut c = DiscordIpcClient::new(app_info::DISCORD_APP_ID);
            if c.connect().is_ok() {
                client = Some(c);
            }
        }
        let Some(c) = client.as_mut() else { continue };

        let resultat = match (&actuel, active()) {
            (Some(statut), true) => {
                let (details, state, depuis) = match statut {
                    Statut::Launcher(page) => {
                        (loc::t("Discord_Launcher"), loc::t(cle(*page)), debut)
                    }
                    Statut::EnJeu {
                        version,
                        mode,
                        pseudo,
                    } => (
                        loc::tf("Discord_JoueEnTantQue", &[pseudo]),
                        format!("Minecraft {version} · {mode}"),
                        debut_jeu,
                    ),
                };
                // la tête : celle du compte en jeu (une partie peut avoir été lancée avec un autre
                // compte que celui choisi maintenant), sinon celle du compte du launcher
                let compte = match (statut, &joueur) {
                    (Statut::EnJeu { pseudo, .. }, Some((p, uuid))) if p == pseudo => {
                        Some((p.clone(), uuid.clone()))
                    }
                    (Statut::EnJeu { pseudo, .. }, _) => Some((pseudo.clone(), None)),
                    (Statut::Launcher(_), j) => j.clone(),
                };
                let petite = compte
                    .as_ref()
                    .map(|(pseudo, _)| (tete(pseudo), pseudo.clone()));
                let texte_logo = format!("Mistly {}", app_info::VERSION);
                let bouton = loc::t("Discord_Bouton");
                let mut images = activity::Assets::new()
                    .large_image(LOGO)
                    .large_text(&texte_logo);
                if let Some((url, pseudo)) = &petite {
                    images = images.small_image(url).small_text(pseudo);
                }
                let a = activity::Activity::new()
                    .details(&details)
                    .state(&state)
                    .timestamps(activity::Timestamps::new().start(depuis))
                    .assets(images)
                    .buttons(vec![activity::Button::new(&bouton, SITE)]);
                c.set_activity(a)
            }
            _ => c.clear_activity(),
        };
        // Discord fermé entre-temps : on se reconnectera au prochain message
        if resultat.is_err() {
            client = None;
        }
    }
}
