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
/// Page Amis à l'écran : la liste et les demandes sont redemandées toutes les 5 secondes (un ami
/// retiré disparaît, une demande acceptée ouvre la conversation, des deux côtés).
const RAFRAICHIR_LISTE: Duration = Duration::from_secs(5);
/// Conversation ouverte : les nouveaux messages sont demandés toutes les 4 secondes.
const RAFRAICHIR_CHAT: Duration = Duration::from_secs(4);
/// Deux messages du même auteur à moins de 5 minutes d'écart restent groupés (sans heure).
const GROUPE: u64 = 5 * 60;
/// Nouveaux messages (notification), demandés toutes les 20 secondes sur les autres pages et
/// fenêtre cachée.
const RAFRAICHIR_NOTIF: Duration = Duration::from_secs(20);
thread_local! {
    /// Tours de la minuterie des notifications (une partie en cours n'en garde qu'un sur trois)
    static TOUR_NOTIF: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}
/// Longueur du texte d'un message dans sa notification.
const APERCU: usize = 200;
/// Messages gardés à l'écran pour la conversation ouverte (le site en garde 200).
const FIL_MAX: usize = 200;
/// Anti-spam côté launcher (le site a les mêmes limites) : 5 messages en 5 secondes, 20 par minute.
const RAFALE: (usize, Duration) = (5, Duration::from_secs(5));
const PAR_MINUTE: (usize, Duration) = (20, Duration::from_secs(60));
/// Un mot plus long est coupé à l'affichage (sinon la bulle déborde du panneau).
const MOT_MAX: usize = 28;
/// Lignes affichées au plus par message (les suivantes sont mises bout à bout).
const LIGNES_MAX: usize = 12;

#[derive(Default)]
pub struct Etat {
    amis: Vec<Ami>,
    /// demandes d'ami du site (vide sans jeton Mistly)
    demandes: Demandes,
    en_ligne: HashMap<String, Activite>,
    tetes: HashMap<String, Image>,
    /// Les mêmes, avant d'être découpées en rond
    brutes: HashMap<String, Image>,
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
    minuterie_liste: Option<slint::Timer>,
    /// une demande de la liste est en cours (pas deux à la fois)
    liste_en_cours: bool,
    /// derniers envois (anti-spam), et pas d'envoi avant cet instant (demandé par le site)
    envois: Vec<std::time::Instant>,
    attendre_jusqua: Option<std::time::Instant>,
    /// excès d'affilée (l'attente double à chacun), et le dernier
    exces: u32,
    dernier_exces: Option<std::time::Instant>,
    /// dernier « en train d'écrire » envoyé au site
    dernier_signal: Option<std::time::Instant>,
    /// ce qui est écrit à chaque ami et pas encore envoyé (par UUID)
    brouillons: HashMap<String, String>,
    /// nombre de conversations ouvertes : une réponse demandée pour une autre ouverture ne compte pas
    ouverture: u32,
    /// relire dès que la demande en cours est finie (un message est parti entre-temps)
    relire: bool,
}

/// Écart entre deux signaux « en train d'écrire » (le site l'éteint au bout de 6 s sans signal).
const SIGNAL_ECRITURE: Duration = Duration::from_secs(3);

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
    st.on_mistid_sign_in(move || crate::ui::settings::connecter_mistid(&a));
    let a = app.clone();
    st.on_open_chat(move |uuid| ouvrir_chat(&a, uuid.to_string()));
    let a = app.clone();
    st.on_typing(move || {
        let maintenant = std::time::Instant::now();
        let uuid = {
            let mut etat = a.amis.borrow_mut();
            let Some(uuid) = etat.chat.clone() else {
                return;
            };
            if etat
                .dernier_signal
                .is_some_and(|d| maintenant.duration_since(d) < SIGNAL_ECRITURE)
            {
                return;
            }
            etat.dernier_signal = Some(maintenant);
            uuid
        };
        let b = a.clone();
        lancer(async move {
            b.bg(async move { amis::signaler_ecriture(&uuid).await })
                .await;
        });
    });
    let a = app.clone();
    st.on_send(move || {
        let a = a.clone();
        lancer(async move { envoyer_message(&a).await });
    });
    let a = app.clone();
    st.on_delete_message(move |id| {
        let a = a.clone();
        lancer(async move { supprimer_message(&a, id.max(0) as u64).await });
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

    let faible = Rc::downgrade(app);
    let liste = slint::Timer::default();
    liste.start(slint::TimerMode::Repeated, RAFRAICHIR_LISTE, move || {
        let Some(a) = faible.upgrade() else { return };
        if a.ui.global::<AppState>().get_page() == page::AMIS && fenetre_visible(&a) {
            lancer(async move { maj_liste(&a).await });
        }
    });
    app.amis.borrow_mut().minuterie_liste = Some(liste);

    // nouveaux messages sur les autres pages, ou fenêtre cachée : la pastille et une notification
    let faible = Rc::downgrade(app);
    let notif = slint::Timer::default();
    notif.start(slint::TimerMode::Repeated, RAFRAICHIR_NOTIF, move || {
        let Some(a) = faible.upgrade() else { return };
        // toujours demandé, même sans notifications : la pastille de l'icône Amis en dépend
        // (`notifier` ne montre rien si les notifications sont coupées)
        // la page Amis ouverte et visible demande déjà la liste chaque minute
        if a.ui.global::<AppState>().get_page() == page::AMIS && fenetre_visible(&a) {
            return;
        }
        // une partie tourne (Mistly Client montre déjà les messages en jeu) : une fois par minute
        // au lieu de toutes les 20 secondes, comme le « mode jeu » de Discord
        let tour = TOUR_NOTIF.with(|t| {
            t.set(t.get().wrapping_add(1));
            t.get()
        });
        if misty_core::systeme::journal::partie_en_cours() && !tour.is_multiple_of(3) {
            return;
        }
        lancer(async move {
            maj_demandes(&a).await;
        });
    });
    app.amis.borrow_mut().minuterie_notif = Some(notif);
    // au démarrage : les messages déjà là, et avec la télémétrie acceptée, toute la synchro
    // (liste, demandes et qui est en ligne) sans attendre d'ouvrir la page Amis
    let a = app.clone();
    if reseau::synchro_immediate() {
        lancer(async move { maj_en_ligne(&a).await });
    } else {
        lancer(async move {
            maj_demandes(&a).await;
        });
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
    let nouveaux = {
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
    };
    // `regarde` relit l'état des amis : l'emprunt ci-dessus doit être fini (sinon le launcher
    // plantait en recevant un message pendant que la page Amis était ouverte)
    let a_montrer: Vec<(String, String)> = nouveaux
        .into_iter()
        .filter(|(u, _, _)| !regarde(app, u))
        .map(|(_, nom, texte)| (nom, texte))
        .collect();
    if !reglages::lire().notif_messages {
        return;
    }
    for (nom, texte) in a_montrer {
        // une seule ligne dans la notification
        let texte = texte.split_whitespace().collect::<Vec<_>>().join(" ");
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
        let moi = amis::moi();
        // la conversation se recharge en entier (messages arrivés pendant l'absence)
        let chat = etat.chat.take();
        if moi != etat.moi {
            // un autre compte : rien de ce que l'autre écrivait
            etat.brouillons.clear();
        } else if let Some(uuid) = chat.clone() {
            // ce qu'on écrivait est encore là en revenant sur la page
            garder_brouillon(&mut etat.brouillons, uuid, s(app).get_draft().to_string());
        }
        etat.moi = moi;
        chat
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
                ..communs(&etat, &a.uuid)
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
    let nb_recues = etat.demandes.recues.len();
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
    s(app).set_incoming_count(nb_recues as i32);
    if !a_charger.is_empty() {
        charger_tetes(app, a_charger);
    }
}

/// Les amis en commun avec cet ami (ceux que la liste connaît encore), pour son en-tête.
fn communs(etat: &Etat, uuid: &str) -> FriendCard {
    let amis: Vec<&Ami> = etat
        .demandes
        .communs
        .get(uuid)
        .into_iter()
        .flatten()
        .filter_map(|c| etat.amis.iter().find(|a| &a.uuid == c))
        .collect();
    FriendCard {
        mutual_count: amis.len() as i32,
        mutual_label: if amis.len() == 1 {
            loc::t("Amis_Commun_Un")
        } else {
            loc::t("Amis_Commun").replace("{0}", &amis.len().to_string())
        }
        .into(),
        mutual_names: noms_communs(&amis.iter().map(|a| a.nom.as_str()).collect::<Vec<_>>()).into(),
        mutual_heads: modele(
            amis.iter()
                .filter_map(|a| etat.tetes.get(&a.uuid).cloned())
                .take(3)
                .collect(),
        ),
        ..Default::default()
    }
}

/// « Alex », « Alex, Steve », « Alex, Steve +2 » (les deux premiers noms, puis combien d'autres).
fn noms_communs(noms: &[&str]) -> String {
    let mut texte = noms.iter().take(2).copied().collect::<Vec<_>>().join(", ");
    if noms.len() > 2 {
        texte.push_str(&format!(" +{}", noms.len() - 2));
    }
    texte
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
                let image = Image::from_rgba8(super::images::tampon(&img));
                {
                    let mut etat = a.amis.borrow_mut();
                    etat.tetes.insert(uuid.clone(), super::images::rond(&image));
                    etat.brutes.insert(uuid, image);
                }
                afficher(&a);
            }
        }
    });
}

/// Coins arrondis ou carrés : les têtes déjà là, refaites.
pub fn coins_changes(app: &Rc<App>) {
    {
        let mut etat = app.amis.borrow_mut();
        etat.tetes = etat
            .brutes
            .iter()
            .map(|(u, i)| (u.clone(), super::images::rond(i)))
            .collect();
    }
    afficher(app);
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
/// retiré ailleurs, ou une demande jamais acceptée, n'y reste pas. true : un ami est arrivé ou
/// parti.
async fn maj_demandes(app: &Rc<App>) -> bool {
    let mut change = false;
    match app.bg(async { amis::demandes().await }).await {
        Ok(Some(d)) => {
            let liste = amis::synchroniser(&d.amis);
            {
                let mut etat = app.amis.borrow_mut();
                change = uuids(&etat.amis) != uuids(&liste);
                // la conversation d'un ami parti se ferme (la page ouvre celle d'un autre)
                let parti = etat
                    .chat
                    .as_ref()
                    .is_some_and(|c| !liste.iter().any(|a| a.uuid == *c));
                if parti {
                    etat.chat = None;
                    etat.fil.clear();
                }
                etat.amis = liste;
                etat.demandes = d;
            }
            s(app).set_status_known(true);
            notifier(app);
        }
        // sans jeton : la liste locale reste telle quelle
        Ok(None) => app.amis.borrow_mut().demandes = Demandes::default(),
        // site injoignable : on garde ce qu'on savait
        Err(e) => eprintln!("Amis : demandes indisponibles ({e})"),
    }
    afficher(app);
    change
}

fn uuids(amis: &[Ami]) -> HashSet<&str> {
    amis.iter().map(|a| a.uuid.as_str()).collect()
}

/// La liste et les demandes (toutes les 5 s, page Amis ouverte). Un nouvel ami : qui est en ligne.
async fn maj_liste(app: &Rc<App>) {
    {
        let mut etat = app.amis.borrow_mut();
        if etat.liste_en_cours {
            return;
        }
        etat.liste_en_cours = true;
    }
    let change = maj_demandes(app).await;
    app.amis.borrow_mut().liste_en_cours = false;
    if change {
        maj_en_ligne(app).await;
    }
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
    if !amis::nom_valide(&pseudo) {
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
            // une demande d'ami part sur le site ; il rejoint la liste quand il accepte (avant, sa
            // conversation s'ouvrait et répondait « indisponible »)
            let b = ami.clone();
            let demande = app.bg(async move { amis::demander(&b).await }).await;
            st.set_name(SharedString::new());
            match demande {
                Ok(amis::Demande::Envoyee) => {
                    message(
                        app,
                        &loc::t("Amis_DemandeEnvoyee").replace("{0}", &ami.nom),
                        false,
                    );
                    st.set_tab(1);
                }
                Ok(amis::Demande::Amis) => {
                    message(app, &loc::t("Amis_Ajoute").replace("{0}", &ami.nom), false);
                }
                // pas de jeton Mistly : la liste de ce PC seulement
                Ok(amis::Demande::SansJeton) => {
                    amis::ajouter_ami(ami.clone());
                    message(app, &loc::t("Amis_Ajoute").replace("{0}", &ami.nom), false);
                }
                Err(e) => {
                    message(app, &format!("{} ({e})", loc::t("Amis_Erreur")), true);
                    return;
                }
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
        Ok(Ajout::SansCompte) => message(
            app,
            &loc::t("Amis_SansCompte").replace("{0}", &pseudo),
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
    let brouillon;
    {
        let mut etat = app.amis.borrow_mut();
        if etat.chat.as_deref() == Some(uuid.as_str()) {
            return;
        }
        // ce qu'on écrivait à l'autre ami reste pour quand on y revient
        let ecrit = s(app).get_draft().to_string();
        if let Some(avant) = etat.chat.take() {
            garder_brouillon(&mut etat.brouillons, avant, ecrit);
        }
        brouillon = etat.brouillons.remove(&uuid).unwrap_or_default();
        etat.chat = Some(uuid);
        etat.ouverture = etat.ouverture.wrapping_add(1);
        etat.fil.clear();
        etat.vu = 0;
        etat.dernier_signal = None;
    }
    let st = s(app);
    st.set_friend_typing(false);
    st.set_messages(modele(Vec::new()));
    st.set_go_end(true);
    st.set_draft(brouillon.into());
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
    let (uuid, apres, ouverture) = {
        let mut etat = app.amis.borrow_mut();
        let Some(uuid) = etat.chat.clone() else {
            return;
        };
        if etat.chat_en_cours {
            return;
        }
        etat.chat_en_cours = true;
        etat.relire = false;
        (uuid, etat.fil.last().map_or(0, |m| m.id), etat.ouverture)
    };
    let u = uuid.clone();
    let resultat = app.bg(async move { amis::messages(&u, apres).await }).await;
    let st = s(app);
    let mut etat = app.amis.borrow_mut();
    etat.chat_en_cours = false;
    // une autre conversation a été ouverte entre-temps : son chargement attendait celui-ci (il
    // était refusé tant que celui-ci n'était pas fini), on le lance tout de suite
    // (même en revenant au même ami : la réponse n'a que la fin de la conversation)
    if etat.ouverture != ouverture {
        drop(etat);
        let a = app.clone();
        lancer(async move { Box::pin(charger_chat(&a)).await });
        return;
    }
    st.set_chat_loading(false);
    match resultat {
        Ok(Some(conversation)) => {
            st.set_chat_ready(true);
            st.set_friend_typing(conversation.ecrit);
            let dernier = etat.fil.last().map_or(0, |m| m.id);
            // messages supprimés par leur auteur : retirés ici aussi
            etat.fil.retain(|m| !conversation.supprimes.contains(&m.id));
            let avant = etat.fil.len();
            etat.fil
                .extend(conversation.messages.into_iter().filter(|m| m.id > dernier));
            let trop = etat.fil.len().saturating_sub(FIL_MAX);
            etat.fil.drain(..trop);
            let lus = etat.demandes.non_lus.remove(&uuid).is_some();
            etat.demandes.derniers.remove(&uuid);
            // les deux coches bleues avancent quand l'ami lit
            let vu_change = etat.vu != conversation.vu;
            etat.vu = conversation.vu;
            let change = vu_change
                || etat.fil.len() != avant
                || st.get_messages().row_count() != avant
                || st.get_messages().row_count() != etat.fil.len();
            drop(etat);
            if change {
                afficher_chat(app);
            }
            if lus {
                afficher(app);
            }
            if app.amis.borrow().relire {
                let a = app.clone();
                lancer(async move { Box::pin(charger_chat(&a)).await });
            }
        }
        // plus amis (retiré par l'autre) ou pas de jeton : la liste se met à jour tout de suite
        Ok(None) => {
            st.set_chat_ready(false);
            st.set_friend_typing(false);
            drop(etat);
            let a = app.clone();
            lancer(async move { maj_liste(&a).await });
        }
        // site injoignable : on réessaie au prochain tour (4 s) ; la conversation vide reste en
        // chargement plutôt que d'afficher « aucun message »
        Err(e) => {
            st.set_friend_typing(false);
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
                text: affichable(&m.texte).into(),
                mine: mien,
                time: heure(m.date, aujourd_hui).into(),
                first: premier,
                status: match (mien, etat.vu >= m.id) {
                    (false, _) => 0,
                    (true, false) => 1,
                    (true, true) => 2,
                },
                id: i32::try_from(m.id).unwrap_or(0),
            }
        })
        .collect();
    drop(etat);
    s(app).set_messages(modele(bulles));
}

/// Texte d'une bulle : les mots trop longs coupés (espace invisible), pas plus de deux lignes
/// vides de suite, `LIGNES_MAX` lignes au plus. Un message spammé ne déforme plus la conversation.
fn affichable(texte: &str) -> String {
    let mut lignes: Vec<String> = Vec::new();
    let mut vides = 0;
    for ligne in texte.lines() {
        let ligne = ligne.trim_end();
        if ligne.is_empty() {
            vides += 1;
            if vides > 1 || lignes.is_empty() {
                continue;
            }
        } else {
            vides = 0;
        }
        let mut sortie = String::with_capacity(ligne.len());
        let mut mot = 0;
        let mut combines = 0;
        for c in ligne.chars() {
            // texte « zalgo » : deux accents combinés au plus par lettre
            if matches!(c, '\u{0300}'..='\u{036F}' | '\u{0483}'..='\u{0489}' | '\u{1AB0}'..='\u{1AFF}' | '\u{1DC0}'..='\u{1DFF}' | '\u{20D0}'..='\u{20FF}' | '\u{FE20}'..='\u{FE2F}')
            {
                combines += 1;
                if combines <= 2 {
                    sortie.push(c);
                }
                continue;
            }
            combines = 0;
            if c.is_whitespace() {
                mot = 0;
            } else {
                mot += 1;
                if mot > MOT_MAX {
                    sortie.push('\u{200B}');
                    mot = 1;
                }
            }
            sortie.push(c);
        }
        lignes.push(sortie);
    }
    while lignes.last().is_some_and(|l| l.is_empty()) {
        lignes.pop();
    }
    if lignes.len() > LIGNES_MAX {
        let reste = lignes.split_off(LIGNES_MAX - 1).join(" ");
        lignes.push(reste);
    }
    lignes.join("\n")
}

/// Secondes à attendre avant de pouvoir envoyer (0 : maintenant), d'après les derniers envois et
/// le délai demandé par le site.
fn attente_envoi(etat: &mut Etat, maintenant: std::time::Instant) -> u64 {
    etat.envois
        .retain(|t| maintenant.duration_since(*t) < PAR_MINUTE.1);
    let mut attente = Duration::ZERO;
    if let Some(fin) = etat.attendre_jusqua {
        attente = attente.max(fin.saturating_duration_since(maintenant));
    }
    for (n, fenetre) in [RAFALE, PAR_MINUTE] {
        let recents: Vec<_> = etat
            .envois
            .iter()
            .filter(|t| maintenant.duration_since(**t) < fenetre)
            .collect();
        if recents.len() >= n {
            // le plus ancien de la fenêtre doit en sortir
            let plus_ancien = recents[recents.len() - n];
            attente = attente.max(fenetre.saturating_sub(maintenant.duration_since(*plus_ancien)));
        }
    }
    attente.as_secs() + u64::from(attente.subsec_nanos() > 0)
}

/// Secondes entières (arrondies au-dessus) d'une durée.
fn secondes_restantes(d: Duration) -> u64 {
    d.as_secs() + u64::from(d.subsec_nanos() > 0)
}

/// Un excès de plus : l'attente double à chaque excès rapproché (1, 2, 4… s, jusqu'à 5 minutes),
/// sans descendre sous celle des limites (`base`), comme sur le site. Oublié après 2 minutes calmes.
fn penaliser(etat: &mut Etat, base: u64, maintenant: std::time::Instant) -> u64 {
    if etat
        .dernier_exces
        .is_none_or(|d| maintenant.duration_since(d) > Duration::from_secs(120))
    {
        etat.exces = 0;
    }
    etat.exces = etat.exces.saturating_add(1);
    etat.dernier_exces = Some(maintenant);
    base.max(1 << (etat.exces - 1).min(20)).min(300)
}

/// Supprime un de ses messages : il disparaît tout de suite, et chez l'ami à son prochain
/// rafraîchissement.
async fn supprimer_message(app: &Rc<App>, id: u64) {
    let Some(uuid) = app.amis.borrow().chat.clone() else {
        return;
    };
    let resultat = app
        .bg(async move { amis::supprimer_message(&uuid, id).await })
        .await;
    match resultat {
        Ok(_) => {
            app.amis.borrow_mut().fil.retain(|m| m.id != id);
            // (fil vide : plus de liste à garder en place)
            s(app).set_keep_scroll(!app.amis.borrow().fil.is_empty());
            afficher_chat(app);
        }
        Err(e) => {
            misty_core::systeme::journal::info(&format!("Chat: message not deleted ({e:#})"));
            s(app).set_chat_error(erreur_lisible(&e).into());
        }
    }
}

/// Message d'erreur lisible pour un échec d'envoi (plus d'adresse ni de détail technique).
fn erreur_lisible(e: &anyhow::Error) -> String {
    if amis::hors_ligne(e) {
        loc::t("Chat_HorsLigne")
    } else {
        loc::t("Chat_Erreur")
    }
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

/// Un message qui n'est pas parti, suivi de ce qui a été tapé depuis.
fn rendre(texte: &str, depuis: &str) -> String {
    if depuis.trim().is_empty() {
        texte.to_string()
    } else {
        format!("{texte} {depuis}")
    }
}

fn garder_brouillon(brouillons: &mut HashMap<String, String>, uuid: String, texte: String) {
    if texte.trim().is_empty() {
        brouillons.remove(&uuid);
    } else {
        brouillons.insert(uuid, texte);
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
    let maintenant = std::time::Instant::now();
    let attente = {
        let mut etat = app.amis.borrow_mut();
        match etat.attendre_jusqua.filter(|fin| *fin > maintenant) {
            // déjà en attente : on rappelle le temps qui reste, sans l'allonger
            Some(fin) => secondes_restantes(fin.duration_since(maintenant)),
            None => match attente_envoi(&mut etat, maintenant) {
                0 => 0,
                base => {
                    let s = penaliser(&mut etat, base, maintenant);
                    etat.attendre_jusqua = Some(maintenant + Duration::from_secs(s));
                    s
                }
            },
        }
    };
    if attente > 0 {
        st.set_chat_error(loc::tf("Chat_Attendre", &[&attente]).into());
        return;
    }
    {
        let mut etat = app.amis.borrow_mut();
        etat.envois.push(std::time::Instant::now());
        // le prochain mot est un autre message : l'ami le voit tout de suite
        etat.dernier_signal = None;
    }
    // le champ se vide tout de suite : ce qu'on tape pendant l'envoi est le message suivant
    st.set_draft(SharedString::new());
    st.set_chat_sending(true);
    st.set_chat_error(SharedString::new());
    let (u, t) = (uuid.clone(), texte.clone());
    let resultat = app
        .bg(async move { amis::ecrire_message(&u, &t).await })
        .await;
    st.set_chat_sending(false);
    let ici = app.amis.borrow().chat.as_deref() == Some(uuid.as_str());
    if !matches!(resultat, Ok(EnvoiChat::Envoye)) {
        // pas parti : le texte revient dans le champ de cet ami, avant ce qui a été tapé depuis
        if ici {
            st.set_draft(rendre(&texte, &st.get_draft()).into());
        } else {
            let mut etat = app.amis.borrow_mut();
            let depuis = etat.brouillons.remove(&uuid).unwrap_or_default();
            garder_brouillon(&mut etat.brouillons, uuid, rendre(&texte, &depuis));
        }
    }
    match resultat {
        Ok(EnvoiChat::Envoye) => {
            if ici {
                st.set_go_end(true);
            }
            app.amis.borrow_mut().relire = true;
            charger_chat(app).await;
        }
        Ok(EnvoiChat::TropVite(secondes)) => {
            // le site a déjà doublé l'attente si besoin : on la reprend telle quelle
            let mut etat = app.amis.borrow_mut();
            etat.attendre_jusqua = Some(std::time::Instant::now() + Duration::from_secs(secondes));
            etat.exces = etat.exces.saturating_add(1);
            etat.dernier_exces = Some(std::time::Instant::now());
            drop(etat);
            if ici {
                st.set_chat_error(loc::tf("Chat_Attendre", &[&secondes]).into());
            }
        }
        Ok(EnvoiChat::Refuse) => {
            if ici {
                st.set_chat_error(loc::t("Chat_Refuse").into());
            }
            maj_demandes(app).await;
        }
        Err(e) => {
            misty_core::systeme::journal::info(&format!("Chat: message not sent ({e:#})"));
            if ici {
                st.set_chat_error(erreur_lisible(&e).into());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noms_des_amis_en_commun() {
        assert_eq!(noms_communs(&["Alex"]), "Alex");
        assert_eq!(noms_communs(&["Alex", "Steve"]), "Alex, Steve");
        assert_eq!(
            noms_communs(&["Alex", "Steve", "Notch", "Jeb"]),
            "Alex, Steve +2"
        );
    }

    #[test]
    fn message_pas_parti() {
        assert_eq!(rendre("salut", ""), "salut");
        assert_eq!(rendre("salut", "  "), "salut");
        assert_eq!(rendre("salut", "ça va ?"), "salut ça va ?");
        let mut b = HashMap::new();
        garder_brouillon(&mut b, "a".into(), "salut".into());
        garder_brouillon(&mut b, "b".into(), " \n".into());
        assert_eq!(b.get("a").map(String::as_str), Some("salut"));
        assert!(!b.contains_key("b"));
        garder_brouillon(&mut b, "a".into(), String::new());
        assert!(b.is_empty());
    }

    #[test]
    fn texte_affichable() {
        assert_eq!(affichable("salut"), "salut");
        let long = "a".repeat(60);
        let a = affichable(&long);
        assert_eq!(a.chars().filter(|c| *c == '\u{200B}').count(), 2);
        assert_eq!(a.replace('\u{200B}', ""), long);
        assert_eq!(affichable("a\n\n\n\n\nb\n\n"), "a\n\nb");
        let zalgo = format!("a{}", "\u{0301}".repeat(40));
        assert_eq!(affichable(&zalgo).chars().count(), 3);
        let lignes = (0..50)
            .map(|i| i.to_string())
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(affichable(&lignes).lines().count(), LIGNES_MAX);
    }

    #[test]
    fn anti_spam() {
        let mut etat = Etat::default();
        let t0 = std::time::Instant::now();
        for i in 0..5 {
            assert_eq!(
                attente_envoi(&mut etat, t0 + Duration::from_millis(i * 100)),
                0
            );
            etat.envois.push(t0 + Duration::from_millis(i * 100));
        }
        // 5 messages en moins d'une seconde : il faut attendre la fin de la rafale
        assert_eq!(attente_envoi(&mut etat, t0 + Duration::from_secs(1)), 4);
        assert_eq!(attente_envoi(&mut etat, t0 + Duration::from_secs(6)), 0);
        etat.attendre_jusqua = Some(t0 + Duration::from_secs(30));
        assert_eq!(attente_envoi(&mut etat, t0 + Duration::from_secs(10)), 20);
    }

    #[test]
    fn attente_exponentielle() {
        let mut etat = Etat::default();
        let t0 = std::time::Instant::now();
        let attentes: Vec<u64> = (0..5)
            .map(|i| penaliser(&mut etat, 1, t0 + Duration::from_secs(i * 10)))
            .collect();
        assert_eq!(attentes, [1, 2, 4, 8, 16]);
        // jamais moins que la limite, jamais plus de 5 minutes
        assert_eq!(penaliser(&mut etat, 90, t0 + Duration::from_secs(60)), 90);
        etat.exces = 30;
        assert_eq!(penaliser(&mut etat, 1, t0 + Duration::from_secs(70)), 300);
        // oublié après un moment calme
        assert_eq!(penaliser(&mut etat, 1, t0 + Duration::from_secs(400)), 1);
    }
}
