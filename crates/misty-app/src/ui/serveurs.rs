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
//! Page Serveurs : la liste (site Mistly, sinon celle du launcher), le ping de chaque serveur,
//! et ses actions : copier l'adresse, l'ajouter à la liste multijoueur partagée, le rejoindre.

use super::{lancer, modele, App};
use crate::{ServerItem, ServersState};
use misty_core::contenu::partage;
use misty_core::social::serveurs::{self, Serveur, Statut};
use misty_core::systeme::{app_info, loc, system_info};
use slint::{ComponentHandle, Image, ModelRc, SharedString, VecModel};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// La liste et les pings sont refaits au plus toutes les 2 minutes en ouvrant la page.
const FRAIS: Duration = Duration::from_secs(120);
/// Le bouton Actualiser ne relance pas tout plus d'une fois toutes les 20 s (ni le site ni les
/// serveurs ne reçoivent une rafale de pings).
const ACTUALISER_MIN: Duration = Duration::from_secs(20);

#[derive(Default)]
pub struct Etat {
    serveurs: Vec<Serveur>,
    /// Réponse au ping de chaque adresse (None : pas de réponse)
    statuts: HashMap<String, Option<StatutAffiche>>,
    icones: HashMap<String, Image>,
    /// Bannières des sponsors (adresse → image recadrée pour la page)
    bannieres: HashMap<String, Image>,
    charge_le: Option<Instant>,
    chargement: bool,
}

#[derive(Clone)]
struct StatutAffiche {
    joueurs: String,
    motd: String,
    ping: String,
}

fn s(app: &App) -> ServersState<'_> {
    app.ui.global::<ServersState>()
}

pub fn installer(app: &Rc<App>) {
    let st = s(app);
    let a = app.clone();
    st.on_refresh(move || charger(&a, true));
    let a = app.clone();
    st.on_search_changed(move |_| afficher(&a));
    let a = app.clone();
    st.on_filter_changed(move |_| afficher(&a));
    let a = app.clone();
    st.on_copy(move |adresse| {
        system_info::copier_texte(&adresse);
        s(&a).set_status(loc::tf("Serveurs_Copie", &[&adresse]).into());
    });
    let a = app.clone();
    st.on_add(move |adresse| {
        if !bientot(&a, &adresse) {
            ajouter(&a, &adresse);
        }
    });
    let a = app.clone();
    st.on_join(move |adresse| {
        let adresse = adresse.to_string();
        if bientot(&a, &adresse) {
            return;
        }
        // la partie le retrouve ensuite dans sa liste multijoueur
        ajouter_silencieux(&a, &adresse);
        super::home::rejoindre_serveur(&a, adresse);
    });
    st.on_become_sponsor(|| system_info::ouvrir(app_info::DISCORD_INVITE));
    st.on_open_link(|lien| {
        if lien.starts_with("https://") {
            system_info::ouvrir(&lien);
        }
    });
    promo(app);
}

/// Le premier sponsor de la liste, mis en avant sur l'accueil sous les news (sa bannière, ses
/// joueurs en ligne, Rejoindre et son lien).
fn promo(app: &Rc<App>) {
    let a = app.clone();
    lancer(async move {
        let liste = a.bg(serveurs::liste()).await;
        let Some(sponsor) = liste.into_iter().find(Serveur::sponsor) else {
            return;
        };
        let h = a.ui.global::<crate::HomeState>();
        h.set_promo_name(sponsor.name.clone().into());
        h.set_promo_text(sponsor.description.clone().into());
        h.set_promo_address(sponsor.address.clone().into());
        h.set_promo_has_link(sponsor.website.starts_with("https://"));
        h.set_promo_soon(sponsor.coming_soon);
        if sponsor.coming_soon {
            h.set_promo_text(loc::t("Serveurs_BientotTexte").into());
        }
        let (b, adresse, lien) = (a.clone(), sponsor.address.clone(), sponsor.website.clone());
        h.on_promo_join(move || {
            ajouter_silencieux(&b, &adresse);
            super::home::rejoindre_serveur(&b, adresse.clone());
        });
        h.on_promo_link(move || {
            if lien.starts_with("https://") {
                system_info::ouvrir(&lien);
            }
        });
        h.set_promo_visible(true);
        if let Some(logo) = super::images::depuis_url(&a, &sponsor.icon).await {
            h.set_promo_icon(super::images::rond(&logo));
            h.set_promo_has_icon(true);
        }
        // pas encore ouvert : rien à demander au serveur
        if sponsor.coming_soon {
            return;
        }
        let adresse = sponsor.address.clone();
        if let Ok(statut) = a.bg(async move { serveurs::ping(&adresse).await }).await {
            h.set_promo_text(
                loc::tf(
                    "Serveurs_Joueurs",
                    &[&nombre(statut.joueurs), &nombre(statut.max)],
                )
                .into(),
            );
        }
    });
}

/// À l'ouverture de la page : la liste et les pings, s'ils datent.
pub fn ouvrir(app: &Rc<App>) {
    s(app).set_status(SharedString::new());
    let frais = app
        .serveurs
        .borrow()
        .charge_le
        .is_some_and(|t| t.elapsed() < FRAIS);
    if frais {
        afficher(app);
    } else {
        charger(app, false);
    }
}

fn charger(app: &Rc<App>, force: bool) {
    {
        let mut e = app.serveurs.borrow_mut();
        let delai = if force { ACTUALISER_MIN } else { FRAIS };
        if e.chargement || e.charge_le.is_some_and(|t| t.elapsed() < delai) {
            return;
        }
        e.chargement = true;
        e.charge_le = Some(Instant::now());
        e.statuts.clear();
    }
    s(app).set_loading(true);
    let a = app.clone();
    lancer(async move {
        let liste = a.bg(serveurs::liste()).await;
        a.serveurs.borrow_mut().serveurs = liste.clone();
        afficher(&a);
        // logos et bannières donnés par la liste (les sponsors), en attendant le ping
        for serveur in liste
            .iter()
            .filter(|sv| !sv.icon.is_empty() || !sv.banner.is_empty())
        {
            if let Some(icone) = super::images::depuis_url(&a, &serveur.icon).await {
                a.serveurs
                    .borrow_mut()
                    .icones
                    .entry(serveur.address.clone())
                    .or_insert(icone);
            }
            // 270 × 90 à l'écran
            if let Some(b) = super::images::banniere(&a, &serveur.banner, 540, 180, 32.0).await {
                a.serveurs
                    .borrow_mut()
                    .bannieres
                    .insert(serveur.address.clone(), b);
            }
        }
        afficher(&a);
        // tous les pings en même temps : chaque réponse s'affiche dès qu'elle arrive
        let mut taches = Vec::new();
        for serveur in liste.into_iter().filter(|sv| !sv.coming_soon) {
            let a = a.clone();
            taches.push(async move {
                let adresse = serveur.address.clone();
                let resultat = a
                    .bg(async move {
                        let statut = serveurs::ping(&adresse).await.ok()?;
                        let icone = statut
                            .icone
                            .as_deref()
                            .and_then(|o| super::images::decoder(o, 64));
                        Some((statut, icone))
                    })
                    .await;
                recevoir(&a, &serveur.address, resultat);
            });
        }
        futures::future::join_all(taches).await;
        a.serveurs.borrow_mut().chargement = false;
        s(&a).set_loading(false);
    });
}

/// Réponse (ou silence) d'un serveur.
fn recevoir(
    app: &Rc<App>,
    adresse: &str,
    resultat: Option<(Statut, Option<slint::SharedPixelBuffer<slint::Rgba8Pixel>>)>,
) {
    {
        let mut e = app.serveurs.borrow_mut();
        match resultat {
            Some((statut, icone)) => {
                if let Some(pixels) = icone {
                    e.icones
                        .insert(adresse.to_string(), Image::from_rgba8(pixels));
                }
                e.statuts.insert(
                    adresse.to_string(),
                    Some(StatutAffiche {
                        joueurs: loc::tf(
                            "Serveurs_Joueurs",
                            &[&nombre(statut.joueurs), &nombre(statut.max)],
                        ),
                        motd: statut.motd,
                        ping: format!("{} ms", statut.latence_ms),
                    }),
                );
            }
            None => {
                e.statuts.insert(adresse.to_string(), None);
            }
        }
    }
    afficher(app);
}

/// 41234 → « 41 234 » (espace fine, lisible dans toutes les langues)
fn nombre(n: u64) -> String {
    let chiffres = n.to_string();
    let mut sortie = String::new();
    for (i, c) in chiffres.chars().enumerate() {
        if i > 0 && (chiffres.len() - i).is_multiple_of(3) {
            sortie.push('\u{202F}');
        }
        sortie.push(c);
    }
    sortie
}

fn ligne(e: &Etat, serveur: &Serveur) -> ServerItem {
    let statut = e.statuts.get(&serveur.address);
    let icone = e.icones.get(&serveur.address).cloned();
    let banniere = e.bannieres.get(&serveur.address).cloned();
    ServerItem {
        name: serveur.name.clone().into(),
        initial: serveur
            .name
            .chars()
            .next()
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_default()
            .into(),
        address: serveur.address.clone().into(),
        description: serveur.description.clone().into(),
        motd: statut
            .and_then(|s| s.as_ref())
            .map(|s| s.motd.clone())
            .unwrap_or_default()
            .into(),
        players: statut
            .and_then(|s| s.as_ref())
            .map(|s| s.joueurs.clone())
            .unwrap_or_default()
            .into(),
        status: match statut {
            None => 0,
            Some(Some(_)) => 1,
            Some(None) => 2,
        },
        ping: statut
            .and_then(|s| s.as_ref())
            .map(|s| s.ping.clone())
            .unwrap_or_default()
            .into(),
        has_icon: icone.is_some(),
        icon: icone.unwrap_or_default(),
        category: if serveur.sponsor() {
            2
        } else if serveur.recommande() {
            1
        } else {
            0
        },
        tags: ModelRc::new(VecModel::from(
            serveur
                .tags
                .iter()
                .take(3)
                .map(|t| SharedString::from(t.as_str()))
                .collect::<Vec<_>>(),
        )),
        language: serveur.language.clone().into(),
        soon: serveur.coming_soon,
        has_banner: banniere.is_some(),
        banner: banniere.unwrap_or_default(),
        link: if serveur.website.starts_with("https://") {
            serveur.website.clone().into()
        } else {
            SharedString::new()
        },
        added: partage::serveur_present(&serveur.address),
    }
}

/// Remplit les trois sections selon la recherche et le filtre.
fn afficher(app: &Rc<App>) {
    let st = s(app);
    let recherche = st.get_search().trim().to_lowercase();
    let filtre = st.get_filter();
    let e = app.serveurs.borrow();
    let garde = |sv: &&Serveur| {
        recherche.is_empty()
            || sv.name.to_lowercase().contains(&recherche)
            || sv.address.to_lowercase().contains(&recherche)
            || sv
                .tags
                .iter()
                .any(|t| t.to_lowercase().contains(&recherche))
    };
    let section = |f: &dyn Fn(&Serveur) -> bool, visible: bool| -> Vec<ServerItem> {
        if !visible {
            return Vec::new();
        }
        e.serveurs
            .iter()
            .filter(|sv| f(sv))
            .filter(garde)
            .map(|sv| ligne(&e, sv))
            .collect()
    };
    st.set_sponsors(modele(section(&|sv| sv.sponsor(), filtre != 1)));
    st.set_recommended(modele(section(&|sv| sv.recommande(), filtre != 2)));
    st.set_others(modele(section(
        &|sv| !sv.sponsor() && !sv.recommande(),
        filtre == 0,
    )));
    st.set_count(e.serveurs.len() as i32);
}

fn bientot(app: &App, adresse: &str) -> bool {
    app.serveurs
        .borrow()
        .serveurs
        .iter()
        .any(|sv| sv.address == adresse && sv.coming_soon)
}

fn ajouter_silencieux(app: &Rc<App>, adresse: &str) {
    let nom = app
        .serveurs
        .borrow()
        .serveurs
        .iter()
        .find(|sv| sv.address == adresse)
        .map(|sv| sv.name.clone())
        .unwrap_or_else(|| adresse.to_string());
    let _ = partage::ajouter_serveur(&nom, adresse);
}

/// Bouton « Ajouter à mes serveurs ».
fn ajouter(app: &Rc<App>, adresse: &str) {
    let nom = app
        .serveurs
        .borrow()
        .serveurs
        .iter()
        .find(|sv| sv.address == adresse)
        .map(|sv| sv.name.clone())
        .unwrap_or_else(|| adresse.to_string());
    let texte = match partage::ajouter_serveur(&nom, adresse) {
        Ok(true) => loc::tf("Serveurs_Ajoute", &[&nom]),
        Ok(false) => loc::tf("Serveurs_DejaLa", &[&nom]),
        Err(e) => format!("{e:#}"),
    };
    s(app).set_status(texte.into());
    afficher(app);
}
