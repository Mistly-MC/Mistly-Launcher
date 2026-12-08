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
//! Après une mise à jour : « Quoi de neuf dans Mistly x.y.z », les notes (CHANGELOG.md intégré)
//! des versions installées depuis la dernière fois que le launcher a tourné. Une seule fois par
//! version, une fois l'accueil prêt, jamais par-dessus le parcours du premier lancement.

use super::{changelog, modele, modele_textes, nav_clicked, page, App};
use crate::RecapState;
use misty_core::systeme::{app_info, reglages, update};
use slint::ComponentHandle;
use std::rc::Rc;

pub fn installer(app: &Rc<App>) {
    let a = Rc::downgrade(app);
    app.ui.global::<RecapState>().on_open_notes(move || {
        if let Some(a) = a.upgrade() {
            nav_clicked(&a, page::NOTES);
        }
    });
}

/// La version d'avant, si le launcher vient d'être mis à jour (par lui-même ou par l'installateur),
/// et retient la version qui tourne. `vient_de_maj` : la mise à jour automatique vient de finir.
pub fn version_precedente(vient_de_maj: bool) -> Option<Option<String>> {
    let vue = reglages::lire().version_vue;
    if vue != app_info::VERSION {
        reglages::modifier(|r| r.version_vue = app_info::VERSION.to_string());
    }
    if !vue.is_empty()
        && vue != app_info::VERSION
        && update::est_plus_recente(app_info::VERSION, &vue)
    {
        Some(Some(vue))
    } else if vient_de_maj && vue.is_empty() {
        // première version qui retient la version vue : on sait seulement qu'il y a eu une mise à jour
        Some(None)
    } else {
        None
    }
}

/// Affiche le récapitulatif (rien s'il n'y a pas de notes à montrer).
pub fn afficher(app: &App, avant: Option<&str>) {
    let sections = changelog::notes_depuis(avant);
    let plusieurs = sections.len() > 1;
    let (mut lignes, mut genres) = (Vec::new(), Vec::new());
    for (titre, l, g) in sections {
        // plusieurs versions : chaque intertitre dit de quelle version il vient
        let mut deja_titre = false;
        for (ligne, genre) in l.into_iter().zip(g) {
            if genre == -1 {
                lignes.push(
                    if plusieurs {
                        format!("{titre} · {ligne}")
                    } else {
                        ligne
                    }
                    .to_uppercase(),
                );
                deja_titre = true;
            } else {
                if plusieurs && !deja_titre {
                    lignes.push(titre.to_uppercase());
                    genres.push(-1);
                    deja_titre = true;
                }
                lignes.push(ligne);
            }
            genres.push(genre);
        }
    }
    let nombre = genres.iter().filter(|&&g| g != -1).count();
    if nombre == 0 {
        return;
    }
    let r = app.ui.global::<RecapState>();
    r.set_version(app_info::VERSION.into());
    r.set_previous(avant.unwrap_or_default().into());
    r.set_lines(modele_textes(&lignes));
    r.set_kinds(modele(genres));
    r.set_count(nombre as i32);
    r.set_visible(true);
}
