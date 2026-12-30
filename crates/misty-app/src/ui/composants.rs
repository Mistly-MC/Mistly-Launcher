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
//! Composants (dans l'onglet Serveurs) : ajouter le launcher d'un sponsor à la barre du haut, et l'ouvrir.

use super::{modele, App};
use crate::{ComposantItem, ComposantsState, HomeState};
use misty_core::systeme::composants::{self, Composant};
use misty_core::systeme::loc;
use slint::{Color, ComponentHandle};
use std::rc::Rc;

pub fn installer(app: &Rc<App>) {
    let s = app.ui.global::<ComposantsState>();
    let a = app.clone();
    s.on_toggle(move |id| basculer(&a, &id));
    let a = app.clone();
    s.on_open(move |id| {
        if let Some(i) = composants::ajoutes()
            .iter()
            .position(|c| c.id == id.as_str())
        {
            super::nav_clicked(&a, super::page::ACCUEIL);
            a.ui.global::<HomeState>()
                .invoke_edition_selected(4 + i as i32);
        }
    });
    // `on_play` : à brancher avec le premier composant prêt (`Composant::pret`) ; d'ici là le bouton
    // est éteint
    afficher(app);
}

/// Refait les deux listes (aussi au changement de langue).
pub fn afficher(app: &App) {
    let ajoutes = composants::ajoutes();
    let ligne = |c: &Composant| ComposantItem {
        id: c.id.into(),
        name: c.nom.into(),
        initial: c.nom.chars().take(1).collect::<String>().into(),
        accent: Color::from_argb_encoded(0xFF00_0000 | c.couleur),
        description: loc::t(c.description).into(),
        sponsor: c.sponsor,
        ready: c.pret,
        added: ajoutes.iter().any(|a| a.id == c.id),
    };
    let s = app.ui.global::<ComposantsState>();
    s.set_added(modele(ajoutes.iter().map(|c| ligne(c)).collect()));
    s.set_catalogue(modele(composants::CATALOGUE.iter().map(ligne).collect()));
}

fn basculer(app: &Rc<App>, id: &str) {
    composants::basculer(id);
    // l'accueil montrait un composant : sa place a pu changer, ou il n'est plus là
    let h = app.ui.global::<HomeState>();
    if h.get_edition() >= 4 {
        match composants::choisi() {
            Some(i) => h.set_edition(4 + i as i32),
            None => h.invoke_edition_selected(0),
        }
    }
    afficher(app);
}
