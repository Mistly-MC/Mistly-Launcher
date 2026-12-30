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
//! Accueil : comptes (Microsoft et hors ligne), pseudo et avatar.

use super::*;

/// Liste des comptes hors ligne de l'accueil, à recharger quand les paramètres en ajoutent ou en suppriment.
pub fn comptes_hors_ligne_changes(app: &Rc<App>) {
    charger_pseudos(app);
}

/// Avant d'ajouter un compte hors ligne : avec un Mist ID, le pseudo y est lié d'abord. Un pseudo
/// déjà lié à un autre Mist ID, celui d'un compte premium, ou un quatrième est refusé (`false`,
/// le joueur voit pourquoi). Mistly ID injoignable : il est ajouté, et lié plus tard.
pub async fn pseudo_accepte(app: &Rc<App>, pseudo: &str) -> bool {
    use misty_core::auth::mistid::{self, MistIdErreur};
    if !mistid::connecte() {
        return true;
    }
    let p = pseudo.to_string();
    match app.bg(async move { mistid::lier_pseudo(&p).await }).await {
        Err(
            e @ (MistIdErreur::PseudoPris
            | MistIdErreur::PseudoPremium
            | MistIdErreur::TropDePseudos),
        ) => {
            dialogs::erreur(app, &loc::t("MistId_PseudoRefuse"), &loc::t(e.cle())).await;
            false
        }
        _ => true,
    }
}

/// Recharge la liste quand la synchronisation du Mist ID l'a changée en arrière-plan.
pub(super) fn suivre_pseudos(app: &Rc<App>) {
    let faible = Rc::downgrade(app);
    let vue = std::cell::Cell::new(pseudos::version());
    let minuterie = slint::Timer::default();
    minuterie.start(
        slint::TimerMode::Repeated,
        std::time::Duration::from_secs(2),
        move || {
            let Some(a) = faible.upgrade() else { return };
            let v = pseudos::version();
            if v != vue.replace(v) {
                charger_pseudos(&a);
            }
        },
    );
    std::mem::forget(minuterie);
}

pub(super) fn charger_pseudos(app: &Rc<App>) {
    let liste = pseudos::lire();
    let dernier = reglages::lire().pseudo;
    let index = liste
        .iter()
        .position(|p| *p == dernier)
        .map(|i| i as i32)
        .unwrap_or(if liste.is_empty() { -1 } else { 0 });
    h(app).set_accounts(modele_textes(&liste));
    h(app).set_account_index(index);
    app.home.borrow_mut().pseudos = liste;
    maj_liste_comptes(app);
    maj_avatar(app);
}

/// La liste unique de l'accueil : comptes Microsoft, puis pseudos hors ligne (un pseudo qui existe
/// aussi en compte Microsoft est marqué « hors ligne » pour les distinguer).
pub(super) fn maj_liste_comptes(app: &Rc<App>) {
    let ms = account::comptes();
    let hors_ligne = app.home.borrow().pseudos.clone();
    let mut noms: Vec<String> = ms.iter().map(|c| c.pseudo.clone()).collect();
    for p in &hors_ligne {
        if ms.iter().any(|c| c.pseudo.eq_ignore_ascii_case(p)) {
            noms.push(format!(
                "{p} ({})",
                loc::t("Home_Compte_HorsLigne").to_lowercase()
            ));
        } else {
            noms.push(p.clone());
        }
    }
    let index = match account::session() {
        Some(s) => ms
            .iter()
            .position(|c| c.uuid == s.uuid)
            .map(|i| i as i32)
            .unwrap_or(-1),
        None if hors_ligne.is_empty() => -1,
        None => ms.len() as i32 + h(app).get_account_index().max(0),
    };
    h(app).set_all_accounts(modele_textes(&noms));
    h(app).set_all_index(index);
    charger_tetes(app, &ms, &hors_ligne);
}

/// Têtes du menu rapide des comptes, chargées en arrière-plan (case vide en attendant) : dernier
/// skin connu pour un compte Microsoft, tête servie par mistly.cc pour un pseudo hors ligne.
fn charger_tetes(app: &Rc<App>, ms: &[account::CompteInfo], hors_ligne: &[String]) {
    let total = ms.len() + hors_ligne.len();
    let modele = Rc::new(slint::VecModel::from(vec![slint::Image::default(); total]));
    h(app).set_all_heads(slint::ModelRc::from(modele.clone()));
    app.home.borrow_mut().tetes = modele.clone();
    let sources: Vec<(bool, String)> = ms
        .iter()
        .map(|c| (true, c.uuid.clone()))
        .chain(hors_ligne.iter().map(|p| (false, p.clone())))
        .collect();
    let a = app.clone();
    lancer(async move {
        for (i, (microsoft, cle)) in sources.into_iter().enumerate() {
            let image = if microsoft {
                a.bg(async move {
                    let p = misty_core::media::skins::profil_en_cache(&cle)?;
                    if p.skin_url.is_empty() {
                        return None;
                    }
                    let png = misty_core::media::skins::telecharger(&p.skin_url)
                        .await
                        .ok()?;
                    misty_core::media::skins::rendre_tete(&png)
                })
                .await
                .map(|t| slint::Image::from_rgba8(images::tampon(&t)))
            } else {
                let url = format!("https://mistly.cc/head/{}.png", urlencoding::encode(&cle));
                images::depuis_url(&a, &url).await
            };
            // la liste a été reconstruite entre-temps : ce modèle n'est plus affiché
            if !Rc::ptr_eq(&modele, &a.home.borrow().tetes) {
                return;
            }
            if let Some(image) = image {
                modele.set_row_data(i, images::rond(&image));
            }
        }
    });
}

/// Ajoute un compte Microsoft de plus (fenêtre de connexion), qui devient le compte utilisé.
pub(super) async fn ajouter_compte_microsoft(app: &Rc<App>) {
    h(app).set_ms_busy(true);
    crate::ui::settings::occupe_microsoft(app, true);
    if let Err(e) = app.bg(account::ajouter()).await {
        dialogs::erreur(app, &loc::t("Compte_ConnexionImpossible"), &e.to_string()).await;
    }
    h(app).set_ms_busy(false);
    crate::ui::settings::occupe_microsoft(app, false);
    session_changee(app);
}

pub(super) async fn se_connecter(app: &Rc<App>) {
    h(app).set_ms_busy(true);
    crate::ui::settings::occupe_microsoft(app, true);
    let ancien = h(app).get_status().to_string();
    statut(app, &loc::t("Home_ConnexionMicrosoft"));
    if let Err(e) = app.bg(account::connecter()).await {
        dialogs::erreur(app, &loc::t("Compte_ConnexionImpossible"), &e.to_string()).await;
    }
    h(app).set_ms_busy(false);
    crate::ui::settings::occupe_microsoft(app, false);
    statut(app, &ancien);
    session_changee(app);
}

/// Passe sur un autre compte Microsoft déjà ajouté.
pub async fn changer_compte_microsoft(app: &Rc<App>, uuid: String) {
    h(app).set_ms_busy(true);
    crate::ui::settings::occupe_microsoft(app, true);
    if let Err(e) = app.bg(async move { account::activer(&uuid).await }).await {
        dialogs::erreur(app, &loc::t("Compte_ConnexionImpossible"), &e.to_string()).await;
    }
    h(app).set_ms_busy(false);
    crate::ui::settings::occupe_microsoft(app, false);
    session_changee(app);
}

/// Connexion / déconnexion : met à jour l'accueil et les options.
pub fn session_changee(app: &Rc<App>) {
    maj_compte(app);
    // compte Microsoft avec un Mist ID : lié (et vérifié par Mojang) sans attendre la synchro
    misty_core::auth::synchro::reveiller();
    crate::ui::settings::maj_microsoft(app);
    crate::ui::skin::session_changee(app);
    // la page Amis suit le compte (connexion, changement, déconnexion)
    if app.ui.global::<crate::AppState>().get_page() == crate::ui::page::AMIS {
        crate::ui::amis::ouvrir(app);
    }
}

pub(super) fn maj_compte(app: &Rc<App>) {
    let session = account::session();
    h(app).set_premium(session.is_some());
    // les amis : compte Microsoft, ou compte hors ligne avec un Mist ID
    app.ui
        .global::<crate::FriendsState>()
        .set_premium(session.is_some() || misty_core::auth::mistid::connecte());
    let courant = session.as_ref().map(|s| s.uuid.clone()).unwrap_or_default();
    h(app).set_premium_name(session.map(|s| s.pseudo).unwrap_or_default().into());
    let comptes = account::comptes();
    h(app).set_ms_index(
        comptes
            .iter()
            .position(|c| c.uuid == courant)
            .map(|i| i as i32)
            .unwrap_or(-1),
    );
    let noms: Vec<String> = comptes.into_iter().map(|c| c.pseudo).collect();
    h(app).set_ms_names(modele_textes(&noms));
    maj_liste_comptes(app);
    maj_avatar(app);
}

/// Le pseudo du compte choisi (Microsoft, sinon hors ligne) ; None tant qu'il n'y a aucun compte :
/// Mistly n'en invente jamais un.
pub fn pseudo_actuel(app: &App) -> Option<String> {
    if let Some(s) = account::session() {
        return Some(s.pseudo);
    }
    let i = h(app).get_account_index();
    app.home
        .borrow()
        .pseudos
        .get(i.max(0) as usize)
        .filter(|p| !p.is_empty())
        .cloned()
}

/// Avant une partie : sans aucun compte, l'écran de choix (Microsoft ou un pseudo) s'ouvre et la
/// partie n'est pas lancée. Renvoie true s'il y a un compte.
pub(super) fn compte_present(app: &App) -> bool {
    if pseudo_actuel(app).is_some() {
        return true;
    }
    app.ui.global::<AppState>().set_account_choice(true);
    false
}

/// Coins arrondis ou carrés : les têtes des comptes, refaites.
pub fn coins_changes(app: &Rc<App>) {
    maj_liste_comptes(app);
    maj_avatar(app);
}

/// Tête du skin (mc-heads.net). Si le téléchargement échoue, le bloc d'herbe reste visible.
pub(super) fn maj_avatar(app: &Rc<App>) {
    let Some(pseudo) = pseudo_actuel(app) else {
        // aucun compte : ni tête, ni petite image dans le statut Discord
        h(app).set_has_avatar(false);
        h(app).set_avatar(Default::default());
        discord::retirer_joueur();
        return;
    };
    let a = app.clone();
    let premium = account::session().is_some();
    // petite image du statut Discord : la tête de ce compte
    let uuid = account::session().map(|s| s.uuid);
    discord::definir_joueur(&pseudo, uuid.as_deref());
    // compte Microsoft chargé : amis et présence synchronisés tout de suite (télémétrie acceptée)
    crate::ui::amis::synchroniser(app);
    lancer(async move {
        // Compte Microsoft : tête tirée du dernier skin connu (disque), sans interroger Mojang.
        // L'onglet Skin la met à jour dès qu'il a reçu le vrai skin ; mc-heads renverrait Steve.
        if premium {
            let uuid = account::session().map(|s| s.uuid).unwrap_or_default();
            let tete = a
                .bg(async move {
                    let p = misty_core::media::skins::profil_en_cache(&uuid)?;
                    if p.skin_url.is_empty() {
                        return None;
                    }
                    let png = misty_core::media::skins::telecharger(&p.skin_url)
                        .await
                        .ok()?;
                    misty_core::media::skins::rendre_tete(&png)
                })
                .await;
            if pseudo_actuel(&a).as_ref() != Some(&pseudo) {
                return;
            }
            if let Some(tete) = tete {
                h(&a).set_has_avatar(true);
                h(&a).set_avatar(images::rond(&slint::Image::from_rgba8(images::tampon(
                    &tete,
                ))));
            }
            return;
        }
        // tête servie par le site de Mistly (gardée en cache : pas de limite de mc-heads/Mojang)
        let url = format!(
            "https://mistly.cc/head/{}.png",
            urlencoding::encode(&pseudo)
        );
        let image = images::depuis_url(&a, &url).await;
        if pseudo_actuel(&a).as_ref() != Some(&pseudo) {
            return; // le compte a changé entre-temps
        }
        h(&a).set_has_avatar(image.is_some());
        h(&a).set_avatar(image.map(|i| images::rond(&i)).unwrap_or_default());
    });
}

/// Option « Demander quel compte utiliser au lancement » : avant la partie, la liste des comptes
/// (Microsoft puis hors ligne). Renvoie false si le joueur annule.
pub(super) async fn choisir_compte_avant_partie(app: &Rc<App>) -> bool {
    if !reglages::lire().demander_compte {
        return true;
    }
    let ms = account::comptes();
    let hors_ligne = app.home.borrow().pseudos.clone();
    if ms.len() + hors_ligne.len() <= 1 {
        return true;
    }
    let mut noms: Vec<String> = ms
        .iter()
        .map(|c| format!("{} · Microsoft", c.pseudo))
        .collect();
    noms.extend(
        hors_ligne
            .iter()
            .map(|p| format!("{p} · {}", loc::t("Home_Compte_HorsLigne").to_lowercase())),
    );
    let Some(i) = dialogs::choisir(
        app,
        &loc::t("Compte_Choisir_Titre"),
        &loc::t("Compte_Choisir_Texte"),
        &noms,
    )
    .await
    else {
        return false;
    };
    if let Some(c) = ms.get(i) {
        if !account::session().is_some_and(|s| s.uuid == c.uuid) {
            changer_compte_microsoft(app, c.uuid.clone()).await;
        }
        return account::session().is_some_and(|s| s.uuid == c.uuid);
    }
    if let Some(p) = hors_ligne.get(i - ms.len()) {
        reglages::modifier(|r| r.pseudo = p.to_string());
        h(app).set_account_index((i - ms.len()) as i32);
        if account::session().is_some() {
            account::deconnecter();
        }
        session_changee(app);
    }
    true
}
