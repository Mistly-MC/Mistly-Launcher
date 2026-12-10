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
//! Fenêtre d'avis (« Qu'est-ce qu'on peut améliorer ? ») : proposée au démarrage, après les patch
//! notes (`misty_core::social::avis` décide quand), envoyée au tableau de bord de l'équipe.

use super::{lancer, App};
use crate::AvisState;
use misty_core::social::avis;
use misty_core::systeme::{journal, loc};
use slint::ComponentHandle;
use std::rc::Rc;

pub fn installer(app: &Rc<App>) {
    let s = app.ui.global::<AvisState>();
    let a = Rc::downgrade(app);
    s.on_later(move || {
        avis::plus_tard();
        if let Some(a) = a.upgrade() {
            a.ui.global::<AvisState>().set_visible(false);
        }
    });
    let a = Rc::downgrade(app);
    s.on_never(move || {
        avis::jamais();
        if let Some(a) = a.upgrade() {
            a.ui.global::<AvisState>().set_visible(false);
        }
    });
    let a = Rc::downgrade(app);
    s.on_submit(move || {
        let Some(a) = a.upgrade() else { return };
        let s = a.ui.global::<AvisState>();
        let note = s.get_rating().clamp(0, 5) as u8;
        if note == 0 || s.get_sending() {
            return;
        }
        let texte = s.get_text().to_string();
        s.set_sending(true);
        s.set_error("".into());
        lancer(async move {
            let resultat = a.bg(async move { avis::envoyer(note, &texte).await }).await;
            let s = a.ui.global::<AvisState>();
            s.set_sending(false);
            match resultat {
                Ok(()) => {
                    journal::info(&format!("Avis envoyé ({note}/5)"));
                    s.set_sent(true);
                }
                Err(e) => {
                    journal::info(&format!("Avis non envoyé : {e:#}"));
                    s.set_error(loc::t("Avis_Erreur").into());
                }
            }
        });
    });
}

/// Au démarrage : la fenêtre s'affiche si c'est le moment (après les patch notes, que l'interface
/// laisse passer en premier). Au premier lancement, elle attend quelques jours.
pub fn proposer(app: &App, premier_lancement: bool) {
    if premier_lancement {
        avis::premier_lancement();
    } else if avis::a_proposer() {
        app.ui.global::<AvisState>().set_visible(true);
    }
}
