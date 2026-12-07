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
//! Page Amis : la liste (ajout par pseudo, retrait, synchronisée avec le site), les demandes, les
//! têtes, qui joue avec Misty Client, et les messages privés.

use super::{lancer, modele, page, App};
use crate::{AppState, ChatMessage, FriendCard, FriendRequest, FriendsState};
use misty_core::social::amis::{
    self, Activite, Ajout, Ami, Demandes, EnvoiChat, Etat as EtatReseau, MessageChat,
};
use misty_core::social::reseau;
use misty_core::systeme::{loc, reglages};
use slint::{ComponentHandle, Image, Model, SharedString};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Duration;

/// Le site oublie un joueur après 3 minutes sans signe de vie : on redemande chaque minute tant que
/// la page est ouverte.
const RAFRAICHIR: Duration = Duration::from_secs(60);
/// Conversation ouverte : les nouveaux messages sont demandés toutes les 4 secondes.
const RAFRAICHIR_CHAT: Duration = Duration::from_secs(4);
/// Deux messages du même auteur à moins de 5 minutes d'écart restent groupés (sans heure).
const GROUPE: u64 = 5 * 60;
/// Nouveaux messages (notification), demandés toutes les 20 secondes sur les autres pages et
/// fenêtre cachée.
const RAFRAICHIR_NOTIF: Duration = Duration::from_secs(20);
/// Longueur du texte d'un message dans sa notification.
const APERCU: usize = 200;

#[derive(Default)]
pub struct Etat {
    amis: Vec<Ami>,
    /// demandes d'ami du site (vide sans jeton Mistly)
    demandes: Demandes,
    en_ligne: HashMap<String, Activite>,
    tetes: HashMap<String, Image>,
    /// têtes déjà demandées (une fois par lancement)
    demandees: HashSet<String>,
    /// noms déjà demandés à Mojang (demandes que le site donne sans nom), une fois par lancement
    noms_demandes: HashSet<String>,
    minuterie: Option<slint::Timer>,
    /// efface le message du dernier ajout après quelques secondes
    effacer: slint::Timer,
    /// UUID de l'ami dont la conversation est ouverte
    chat: Option<String>,
    /// messages de cette conversation (du plus ancien au plus récent)
    fil: Vec<MessageChat>,
    /// une demande de messages est en cours (pas deux à la fois)
    chat_en_cours: bool,
    /// UUID du compte de ce PC sur le réseau Mistly
    moi: Option<String>,
    minuterie_chat: Option<slint::Timer>,
    /// dernier de ses messages que l'ami de la conversation ouverte a lu (0 : inconnu)
    vu: u64,
    /// dernier message de chaque ami déjà notifié (ou déjà là au démarrage)
    notifies: HashMap<String, u64>,
    /// les messages déjà là au démarrage sont connus (pas de notification pour eux)
    notif_pret: bool,
    minuterie_notif: Option<slint::Timer>,
}

fn s(app: &App) -> FriendsState<'_> {
    app.ui.global::<FriendsState>()
}

pub fn installer(app: &Rc<App>) {
    let st = s(app);
    let a = app.clone();
    st.on_add(move || {
        let a = a.clone();
        lancer(async move { ajouter(&a).await });
    });
    let a = app.clone();
    st.on_remove(move |uuid| {
        amis::retirer(&uuid);
        a.amis.borrow_mut().amis.retain(|x| x.uuid != uuid.as_str());
        afficher(&a);
        // aussi sur le site (sans jeton : rien à faire)
        let u = uuid.to_string();
        let b = a.clone();
        lancer(async move {
            let _ = b.bg(async move { amis::retirer_du_site(&u).await }).await;
        });
    });
    let a = app.clone();
    st.on_accept(move |uuid| repondre(&a, uuid.to_string(), true));
    let a = app.clone();
    st.on_decline(move |uuid| repondre(&a, uuid.to_string(), false));
    let a = app.clone();
    st.on_refresh(move || {
        let a = a.clone();
        lancer(async move { maj_en_ligne(&a).await });
    });

    let a = app.clone();
    st.on_sign_in(move || a.ui.global::<AppState>().invoke_choose_premium());
    let a = app.clone();
    st.on_open_chat(move |uuid| ouvrir_chat(&a, uuid.to_string()));
    let a = app.clone();
    st.on_send(move || {
        let a = a.clone();
        lancer(async move { envoyer_message(&a).await });
    });

    let faible = Rc::downgrade(app);
    let chat = slint::Timer::default();
    chat.start(slint::TimerMode::Repeated, RAFRAICHIR_CHAT, move || {
        let Some(a) = faible.upgrade() else { return };
        // fenêtre cachée ou réduite : les messages ne sont pas lus (notification à la place)
        if a.ui.global::<AppState>().get_page() == page::AMIS
            && a.amis.borrow().chat.is_some()
            && fenetre_visible(&a)
        {
            lancer(async move { charger_chat(&a).await });
        }
    });
    app.amis.borrow_mut().minuterie_chat = Some(chat);

    let faible = Rc::downgrade(app);
    let minuterie = slint::Timer::default();
    minuterie.start(slint::TimerMode::Repeated, RAFRAICHIR, move || {
        let Some(a) = faible.upgrade() else { return };
        if a.ui.global::<AppState>().get_page() == page::AMIS {
            lancer(async move { maj_en_ligne(&a).await });
        }
    });
    app.amis.borrow_mut().minuterie = Some(minuterie);

    // nouveaux messages sur les autres pages, ou fenêtre cachée : une notification
    let faible = Rc::downgrade(app);
    let notif = slint::Timer::default();
    notif.start(slint::TimerMode::Repeated, RAFRAICHIR_NOTIF, move || {
        let Some(a) = faible.upgrade() else { return };
        if !reglages::lire().notif_messages {
            return;
        }
        // la page Amis ouverte et visible demande déjà la liste chaque minute
        if a.ui.global::<AppState>().get_page() == page::AMIS && fenetre_visible(&a) {
            return;
        }
        lancer(async move { maj_demandes(&a).await });
    });
    app.amis.borrow_mut().minuterie_notif = Some(notif);
    // au démarrage : les messages déjà là, et avec la télémétrie acceptée, toute la synchro
    // (liste, demandes et qui est en ligne) sans attendre d'ouvrir la page Amis
    let a = app.clone();
    if reseau::synchro_immediate() {
        lancer(async move { maj_en_ligne(&a).await });
    } else {
        lancer(async move { maj_demandes(&a).await });
    }
}

/// Le compte Microsoft vient d'être chargé (ou a changé) : synchro immédiate avec le réseau Mistly,
/// si la télémétrie est acceptée.
pub fn synchroniser(app: &Rc<App>) {
    if !reseau::synchro_immediate() || reseau::compte().is_none() {
        return;
    }
    reseau::synchroniser_maintenant();
    let a = app.clone();
    lancer(async move { maj_en_ligne(&a).await });
}

/// La fenêtre est à l'écran (ni cachée dans la zone de notification, ni réduite).
fn fenetre_visible(app: &App) -> bool {
    let w = app.ui.window();
    w.is_visible() && !w.is_minimized()
}

/// Le joueur lit déjà la conversation avec cet ami : fenêtre au premier plan, page Amis.
fn regarde(app: &App, uuid: &str) -> bool {
    use slint::winit_030::WinitWindowAccessor;
    fenetre_visible(app)
        && app.ui.global::<AppState>().get_page() == page::AMIS
        && app.amis.borrow().chat.as_deref() == Some(uuid)
        && app
            .ui
            .window()
            .with_winit_window(|w| w.has_focus())
            .unwrap_or(false)
}

/// Une notification pour chaque ami qui vient d'écrire (pas pour les messages déjà là au
/// démarrage, ni pour la conversation que le joueur lit).
fn notifier(app: &Rc<App>) {
    let a_montrer: Vec<(String, String)> = {
        let mut etat = app.amis.borrow_mut();
        let derniers: Vec<(String, u64, String)> = etat
            .demandes
            .derniers
            .iter()
            .map(|(u, (id, t))| (u.clone(), *id, t.clone()))
            .collect();
        let pret = etat.notif_pret;
        etat.notif_pret = true;
        let mut liste = Vec::new();
        for (uuid, id, texte) in derniers {
            if etat.notifies.get(&uuid).is_some_and(|&n| n >= id) {
                continue;
            }
            etat.notifies.insert(uuid.clone(), id);
            if !pret {
                continue;
            }
            let nom = etat
                .amis
                .iter()
                .find(|a| a.uuid == uuid)
                .map(|a| a.nom.clone())
                .unwrap_or_default();
            if !nom.is_empty() {
                liste.push((uuid, nom, texte));
            }
        }
        liste
            .into_iter()
            .filter(|(u, _, _)| !regarde(app, u))
            .map(|(_, nom, texte)| (nom, texte))
            .collect()
    };
    if !reglages::lire().notif_messages {
        return;
    }
    for (nom, texte) in a_montrer {
        let mut apercu: String = texte.chars().take(APERCU).collect();
        if texte.chars().count() > APERCU {
            apercu.push('…');
        }
        misty_core::systeme::notification::afficher(&nom, &apercu);
    }
}

/// La page s'ouvre : la liste du disque, puis qui est en ligne.
pub fn ouvrir(app: &Rc<App>) {
    message(app, "", false);
    let precedent = {
        let mut etat = app.amis.borrow_mut();
        etat.amis = amis::lire();
        // les têtes qui n'ont pas pu venir sont redemandées
        let tetes: HashSet<String> = etat.tetes.keys().cloned().collect();
        etat.demandees.retain(|u| tetes.contains(u));
        etat.moi = amis::moi();
        // la conversation se recharge en entier (messages arrivés pendant l'absence)
        etat.chat.take()
    };
    afficher(app);
    // la même conversation qu'avant, sinon le premier ami (si la liste a changé, la page
    // rouvre elle-même celle de l'ami affiché)
    let liste = s(app).get_list();
    let uuid = precedent
        .filter(|u| liste.iter().any(|c| c.uuid.as_str() == u))
        .or_else(|| liste.row_data(0).map(|c| c.uuid.to_string()));
    if let Some(uuid) = uuid {
        ouvrir_chat(app, uuid);
    }
    let a = app.clone();
    lancer(async move { maj_en_ligne(&a).await });
}

fn afficher(app: &Rc<App>) {
    let etat = app.amis.borrow();
    let mut liste: Vec<&Ami> = etat.amis.iter().collect();
    liste.sort_by_key(|a| (!etat.en_ligne.contains_key(&a.uuid), a.nom.to_lowercase()));
    let cartes: Vec<FriendCard> = liste
        .iter()
        .map(|a| {
            let tete = etat.tetes.get(&a.uuid);
            FriendCard {
                uuid: a.uuid.as_str().into(),
                name: a.nom.as_str().into(),
                head: tete.cloned().unwrap_or_default(),
                has_head: tete.is_some(),
                online: etat.en_ligne.contains_key(&a.uuid),
                activity: etat
                    .en_ligne
                    .get(&a.uuid)
                    .map(|act| activite(*act))
                    .unwrap_or_default()
                    .into(),
                unread: non_lus(&etat, &a.uuid) as i32,
                staff: etat.demandes.staff.contains(&a.uuid),
            }
        })
        .collect();
    let non_lus_total: u32 = etat.amis.iter().map(|a| non_lus(&etat, &a.uuid)).sum();
    let a_charger: Vec<String> = etat
        .amis
        .iter()
        .filter(|a| !etat.demandees.contains(&a.uuid))
        .map(|a| a.uuid.clone())
        .collect();
    let nombre = etat
        .amis
        .iter()
        .filter(|a| etat.en_ligne.contains_key(&a.uuid))
        .count();
    let demandes: Vec<FriendRequest> = etat
        .demandes
        .recues
        .iter()
        .map(|a| (a, true))
        .chain(etat.demandes.envoyees.iter().map(|a| (a, false)))
        .map(|(a, recue)| {
            let tete = etat.tetes.get(&a.uuid);
            FriendRequest {
                uuid: a.uuid.as_str().into(),
                // nom inconnu du site : demandé à Mojang (`charger_noms`), « … » en attendant
                name: if a.nom.is_empty() {
                    "…".into()
                } else {
                    a.nom.as_str().into()
                },
                head: tete.cloned().unwrap_or_default(),
                has_head: tete.is_some(),
                incoming: recue,
                staff: etat.demandes.staff.contains(&a.uuid),
            }
        })
        .collect();
    let a_charger: Vec<String> = a_charger
        .into_iter()
        .chain(
            etat.demandes
                .recues
                .iter()
                .chain(&etat.demandes.envoyees)
                .filter(|a| !etat.demandees.contains(&a.uuid))
                .map(|a| a.uuid.clone()),
        )
        .collect();
    let sans_nom: Vec<String> = etat
        .demandes
        .recues
        .iter()
        .chain(&etat.demandes.envoyees)
        .filter(|a| a.nom.is_empty() && !etat.noms_demandes.contains(&a.uuid))
        .map(|a| a.uuid.clone())
        .collect();
    drop(etat);
    if !sans_nom.is_empty() {
        charger_noms(app, sans_nom);
    }
    s(app).set_requests(modele(demandes));
    s(app).set_list(modele(cartes));
    s(app).set_online_count(nombre as i32);
    s(app).set_unread_total(non_lus_total as i32);
    if !a_charger.is_empty() {
        charger_tetes(app, a_charger);
    }
}

/// « Joue avec Mistly Client », ou « Dans le launcher · Serveurs ».
fn activite(a: Activite) -> String {
    match a {
        Activite::Jeu => loc::t("Amis_JoueMisty"),
        Activite::Launcher(page) => loc::t("Amis_DansLauncher").replace("{0}", &loc::t(page.cle())),
    }
}

/// Messages non lus de cet ami (0 pour la conversation ouverte : on les lit).
fn non_lus(etat: &Etat, uuid: &str) -> u32 {
    if etat.chat.as_deref() == Some(uuid) {
        return 0;
    }
    etat.demandes.non_lus.get(uuid).copied().unwrap_or(0)
}

/// Les têtes manquantes, une par une : le service de sessions de Mojang répond 429 si on lui en
/// demande trop d'un coup. Une tête qui n'a pas pu venir est redemandée à la prochaine ouverture.
fn charger_tetes(app: &Rc<App>, uuids: Vec<String>) {
    app.amis
        .borrow_mut()
        .demandees
        .extend(uuids.iter().cloned());
    let a = app.clone();
    lancer(async move {
        for uuid in uuids {
            let u = uuid.clone();
            // un échec reste « demandé » jusqu'à la prochaine ouverture de la page (pas de boucle)
            if let Some(img) = a.bg(async move { amis::tete(&u).await }).await {
                let image = super::images::rond(&Image::from_rgba8(super::images::tampon(&img)));
                a.amis.borrow_mut().tetes.insert(uuid, image);
                afficher(&a);
            }
        }
    });
}

/// Noms des joueurs que le site ne connaît pas (ils n'ont jamais ouvert Mistly), demandés à Mojang.
fn charger_noms(app: &Rc<App>, uuids: Vec<String>) {
    app.amis
        .borrow_mut()
        .noms_demandes
        .extend(uuids.iter().cloned());
    let a = app.clone();
    lancer(async move {
        for uuid in uuids {
            let u = uuid.clone();
            let Some(nom) = a.bg(async move { amis::nom_mojang(&u).await }).await else {
                continue;
            };
            {
                let mut etat = a.amis.borrow_mut();
                let d = &mut etat.demandes;
                for ami in d.recues.iter_mut().chain(d.envoyees.iter_mut()) {
                    if ami.uuid == uuid && ami.nom.is_empty() {
                        ami.nom = nom.clone();
                    }
                }
            }
            afficher(&a);
        }
    });
}

/// Les demandes d'ami du site. Avec un jeton Mistly, la liste locale devient celle du site : un ami
/// retiré ailleurs, ou une demande jamais acceptée, n'y reste pas.
async fn maj_demandes(app: &Rc<App>) {
    match app.bg(async { amis::demandes().await }).await {
        Ok(Some(d)) => {
            let liste = amis::synchroniser(&d.amis);
            {
                let mut etat = app.amis.borrow_mut();
                etat.amis = liste;
                etat.demandes = d;
            }
            notifier(app);
        }
        // sans jeton : la liste locale reste telle quelle
        Ok(None) => app.amis.borrow_mut().demandes = Demandes::default(),
        // site injoignable : on garde ce qu'on savait
        Err(e) => eprintln!("Amis : demandes indisponibles ({e})"),
    }
    afficher(app);
}

fn repondre(app: &Rc<App>, uuid: String, accepter: bool) {
    let ami = {
        let mut etat = app.amis.borrow_mut();
        let d = &mut etat.demandes;
        let ami = d
            .recues
            .iter()
            .chain(&d.envoyees)
            .find(|a| a.uuid == uuid)
            .cloned();
        d.recues.retain(|a| a.uuid != uuid);
        d.envoyees.retain(|a| a.uuid != uuid);
        ami
    };
    let Some(ami) = ami else { return };
    afficher(app);
    let a = app.clone();
    lancer(async move {
        let nom = ami.nom.clone();
        let resultat = a
            .bg(async move {
                if accepter {
                    amis::repondre(&ami, true).await
                } else {
                    // refuser une demande reçue, ou annuler une demande envoyée
                    amis::retirer_du_site(&ami.uuid).await
                }
            })
            .await;
        match resultat {
            Ok(()) if accepter => {
                message(&a, &loc::t("Amis_Ajoute").replace("{0}", &nom), false);
                a.amis.borrow_mut().amis = amis::lire();
                afficher(&a);
                maj_en_ligne(&a).await;
            }
            Ok(()) => {}
            Err(e) => {
                message(&a, &format!("{} ({e})", loc::t("Amis_Erreur")), true);
                maj_demandes(&a).await;
            }
        }
    });
}

async fn maj_en_ligne(app: &Rc<App>) {
    maj_demandes(app).await;
    let liste = app.amis.borrow().amis.clone();
    if liste.is_empty() || s(app).get_refreshing() {
        return;
    }
    s(app).set_refreshing(true);
    let resultat = app.bg(async move { amis::en_ligne(&liste).await }).await;
    s(app).set_refreshing(false);
    match resultat {
        Ok(EtatReseau::Connu(joueurs)) => {
            s(app).set_status_known(true);
            app.amis.borrow_mut().en_ligne = joueurs;
        }
        Ok(EtatReseau::SansJeton) => {
            s(app).set_status_known(false);
            app.amis.borrow_mut().en_ligne.clear();
        }
        // site injoignable : on garde ce qu'on savait
        Err(e) => eprintln!("Amis : statut indisponible ({e})"),
    }
    afficher(app);
}

async fn ajouter(app: &Rc<App>) {
    let st = s(app);
    let pseudo = st.get_name().trim().to_string();
    if pseudo.is_empty() || st.get_adding() {
        return;
    }
    if !amis::pseudo_valide(&pseudo) {
        message(app, &loc::t("Amis_PseudoInvalide"), true);
        return;
    }
    st.set_adding(true);
    message(app, "", false);
    let p = pseudo.clone();
    let resultat = app.bg(async move { amis::ajouter(&p).await }).await;
    st.set_adding(false);
    match resultat {
        Ok(Ajout::Ajoute(ami)) => {
            // une demande d'ami part aussi sur le site (sans jeton Mistly : liste locale seulement)
            let u = ami.uuid.clone();
            let demande = app.bg(async move { amis::demander(&u).await }).await;
            st.set_name(SharedString::new());
            if matches!(demande, Ok(true)) {
                // il devient ami quand il accepte : en attendant, il est dans les demandes
                message(
                    app,
                    &loc::t("Amis_DemandeEnvoyee").replace("{0}", &ami.nom),
                    false,
                );
                st.set_tab(1);
            } else {
                message(app, &loc::t("Amis_Ajoute").replace("{0}", &ami.nom), false);
            }
            app.amis.borrow_mut().amis = amis::lire();
            afficher(app);
            maj_en_ligne(app).await;
        }
        Ok(Ajout::DejaLa) => message(app, &loc::t("Amis_DejaLa").replace("{0}", &pseudo), true),
        Ok(Ajout::Introuvable) => message(
            app,
            &loc::t("Amis_Introuvable").replace("{0}", &pseudo),
            true,
        ),
        Err(e) => message(app, &format!("{} ({e})", loc::t("Amis_Erreur")), true),
    }
}

/// Durée d'affichage du message d'un ajout.
const MESSAGE: Duration = Duration::from_secs(4);

fn message(app: &Rc<App>, texte: &str, erreur: bool) {
    s(app).set_message(texte.into());
    s(app).set_message_error(erreur);
    let etat = app.amis.borrow();
    if texte.is_empty() {
        etat.effacer.stop();
        return;
    }
    let faible = Rc::downgrade(app);
    etat.effacer
        .start(slint::TimerMode::SingleShot, MESSAGE, move || {
            if let Some(a) = faible.upgrade() {
                s(&a).set_message(SharedString::new());
            }
        });
}

// ───────────────────────── Messages privés ─────────────────────────

/// L'ami choisi change : sa conversation remplace l'autre.
fn ouvrir_chat(app: &Rc<App>, uuid: String) {
    if uuid.is_empty() {
        return;
    }
    {
        let mut etat = app.amis.borrow_mut();
        if etat.chat.as_deref() == Some(uuid.as_str()) {
            return;
        }
        etat.chat = Some(uuid);
        etat.fil.clear();
        etat.vu = 0;
    }
    let st = s(app);
    st.set_messages(modele(Vec::new()));
    st.set_draft(SharedString::new());
    st.set_chat_error(SharedString::new());
    st.set_chat_loading(true);
    // sans jeton, pas de messages (le site dira la même chose)
    st.set_chat_ready(st.get_status_known());
    afficher(app);
    let a = app.clone();
    lancer(async move { charger_chat(&a).await });
}

/// Les nouveaux messages de la conversation ouverte.
async fn charger_chat(app: &Rc<App>) {
    let (uuid, apres) = {
        let mut etat = app.amis.borrow_mut();
        let Some(uuid) = etat.chat.clone() else {
            return;
        };
        if etat.chat_en_cours {
            return;
        }
        etat.chat_en_cours = true;
        (uuid, etat.fil.last().map_or(0, |m| m.id))
    };
    let u = uuid.clone();
    let resultat = app.bg(async move { amis::messages(&u, apres).await }).await;
    let st = s(app);
    let mut etat = app.amis.borrow_mut();
    etat.chat_en_cours = false;
    // une autre conversation a été ouverte entre-temps : son chargement attendait celui-ci (il
    // était refusé tant que celui-ci n'était pas fini), on le lance tout de suite
    if etat.chat.as_deref() != Some(uuid.as_str()) {
        drop(etat);
        let a = app.clone();
        lancer(async move { Box::pin(charger_chat(&a)).await });
        return;
    }
    st.set_chat_loading(false);
    match resultat {
        Ok(Some(conversation)) => {
            st.set_chat_ready(true);
            let dernier = etat.fil.last().map_or(0, |m| m.id);
            let avant = etat.fil.len();
            etat.fil
                .extend(conversation.messages.into_iter().filter(|m| m.id > dernier));
            let lus = etat.demandes.non_lus.remove(&uuid).is_some();
            etat.demandes.derniers.remove(&uuid);
            // les deux coches bleues avancent quand l'ami lit
            let vu_change = etat.vu != conversation.vu;
            etat.vu = conversation.vu;
            let change = vu_change
                || etat.fil.len() != avant
                || st.get_messages().row_count() != etat.fil.len();
            drop(etat);
            if change {
                afficher_chat(app);
            }
            if lus {
                afficher(app);
            }
        }
        Ok(None) => st.set_chat_ready(false),
        // site injoignable : on réessaie au prochain tour (4 s) ; la conversation vide reste en
        // chargement plutôt que d'afficher « aucun message »
        Err(e) => {
            if etat.fil.is_empty() {
                st.set_chat_loading(true);
            }
            eprintln!("Amis : messages indisponibles ({e})");
        }
    }
}

fn afficher_chat(app: &Rc<App>) {
    let etat = app.amis.borrow();
    let aujourd_hui = chrono::Local::now().date_naive();
    let bulles: Vec<ChatMessage> = etat
        .fil
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let precedent = i.checked_sub(1).and_then(|p| etat.fil.get(p));
            let premier =
                precedent.is_none_or(|p| p.de != m.de || m.date.saturating_sub(p.date) > GROUPE);
            let mien = etat.moi.as_deref() == Some(m.de.as_str());
            ChatMessage {
                text: m.texte.as_str().into(),
                mine: mien,
                time: heure(m.date, aujourd_hui).into(),
                first: premier,
                status: match (mien, etat.vu >= m.id) {
                    (false, _) => 0,
                    (true, false) => 1,
                    (true, true) => 2,
                },
            }
        })
        .collect();
    drop(etat);
    s(app).set_messages(modele(bulles));
}

/// « 14:05 » aujourd'hui, « 02/12 14:05 » avant.
fn heure(date: u64, aujourd_hui: chrono::NaiveDate) -> String {
    let Some(d) = chrono::DateTime::from_timestamp(date as i64, 0) else {
        return String::new();
    };
    let d = d.with_timezone(&chrono::Local);
    if d.date_naive() == aujourd_hui {
        d.format("%H:%M").to_string()
    } else {
        d.format("%d/%m %H:%M").to_string()
    }
}

async fn envoyer_message(app: &Rc<App>) {
    let st = s(app);
    let texte = st.get_draft().trim().to_string();
    let Some(uuid) = app.amis.borrow().chat.clone() else {
        return;
    };
    if texte.is_empty() || st.get_chat_sending() {
        return;
    }
    if texte.chars().count() > amis::MAX_MESSAGE {
        st.set_chat_error(
            loc::t("Chat_TropLong")
                .replace("{0}", &amis::MAX_MESSAGE.to_string())
                .into(),
        );
        return;
    }
    st.set_chat_sending(true);
    st.set_chat_error(SharedString::new());
    let t = texte.clone();
    let resultat = app
        .bg(async move { amis::ecrire_message(&uuid, &t).await })
        .await;
    st.set_chat_sending(false);
    match resultat {
        Ok(EnvoiChat::Envoye) => {
            // le joueur a pu écrire la suite pendant l'envoi : on n'efface que ce qui est parti
            if st.get_draft().trim() == texte {
                st.set_draft(SharedString::new());
            }
            charger_chat(app).await;
        }
        Ok(EnvoiChat::TropVite) => st.set_chat_error(loc::t("Chat_TropVite").into()),
        Ok(EnvoiChat::Refuse) => {
            st.set_chat_error(loc::t("Chat_Refuse").into());
            maj_demandes(app).await;
        }
        Err(e) => st.set_chat_error(format!("{} ({e})", loc::t("Chat_Erreur")).into()),
    }
}
