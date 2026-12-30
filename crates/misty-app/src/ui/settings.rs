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
//! Options (fenêtre par-dessus le launcher) : apparence, langue, comptes, mémoire, versions,
//! comportement, ressources, dépannage.

use super::{dialogs, lancer, modele, App};
use crate::{AppState, LangItem, SettingResult, SettingsState, StoragePart, StorageRow};
use misty_core::{
    auth::account, auth::mistid, minecraft::client, social::discord, social::pseudos,
    social::reseau, systeme::app_info, systeme::loc, systeme::paths, systeme::reglages,
    systeme::shortcut, systeme::storage, systeme::system_info,
};
use slint::ComponentHandle;
use std::path::Path;
use std::rc::Rc;

#[derive(Default)]
pub struct Etat {
    langues: Vec<String>,
    stock: Vec<storage::Ligne>,
    stock_ouverts: std::collections::HashSet<String>,
    /// Lignes cochées pour une suppression groupée (leurs clés)
    stock_coches: std::collections::HashSet<String>,
}

fn s(app: &App) -> SettingsState<'_> {
    app.ui.global::<SettingsState>()
}

/// État de Mistly Client pour la carte des options : sa version, et si c'est la dernière publiée.
fn texte_client() -> String {
    let v = client::version();
    if v.is_empty() {
        return loc::t("ClientMaj_Aucune");
    }
    match client::version_publiee() {
        Some(p) if p == v => loc::tf("ClientMaj_AJour", &[&v]),
        Some(p) => loc::tf("ClientMaj_Nouvelle", &[&v, &p]),
        None => loc::tf("ClientMaj_NonVerifiee", &[&v]),
    }
}

/// Catégories des options (dans l'ordre de SettingsState.section) : titre et sous-titre.
const CATEGORIES: [&str; 10] = [
    "Param_Apparence",
    "Param_Langue",
    "Param_Microsoft",
    "Param_HorsLigne",
    "Param_Memoire",
    "Param_Comportement",
    "Param_Ressources",
    "Param_Depannage",
    "Param_Barre",
    "Param_Confidentialite",
];

/// Réglages trouvables par la recherche : clé du titre (sa description est « clé_Texte ») et catégorie.
const REGLAGES: [(&str, i32); 33] = [
    ("Param_Fenetre", 4),
    ("Param_PleinEcran", 4),
    ("Param_DemanderCompte", 2),
    ("Param_PauseTelechargements", 6),
    ("Param_Repartition", 6),
    ("Param_Theme", 0),
    ("Param_Saison", 0),
    ("Param_FondVisible", 0),
    ("Param_OpaciteMenus", 0),
    ("Param_TailleInterface", 0),
    ("Param_ProfilsRecents", 0),
    ("Param_Microsoft_Titre", 2),
    ("Param_Memoire_Titre", 4),
    ("Param_Raccourci", 5),
    ("Param_Partage", 5),
    ("Param_Discord", 9),
    ("Param_Console", 5),
    ("Param_PatchNotes", 5),
    ("Param_Telemetrie", 9),
    ("Param_NotifMessages", 9),
    ("Param_ConfirmationsLecture", 9),
    ("Param_Stockage", 6),
    ("Param_Dossier", 6),
    ("Param_Telechargements", 6),
    ("Param_Cache", 7),
    ("Param_Journaux", 7),
    ("Param_Debug", 7),
    ("Param_MiseAJour", 7),
    ("Param_Canal", 7),
    ("Param_Canal_Beta", 7),
    ("Param_Canal_Dev", 7),
    ("Param_MajAuto", 7),
    ("Param_MistyClient", 7),
];

/// Texte d'une clé, ou vide si elle n'existe pas (loc::t renvoie alors la clé).
fn texte_ou_vide(cle: &str) -> String {
    let t = loc::t(cle);
    if t == cle {
        String::new()
    } else {
        t
    }
}

/// Minuscules sans accents, pour comparer « memoire » et « Mémoire ».
fn simplifier(texte: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    texte
        .nfd()
        .filter(|c| !unicode_normalization::char::is_combining_mark(*c))
        .collect::<String>()
        .to_lowercase()
}

/// Réglages dont le titre, la description ou la catégorie contiennent la recherche.
fn chercher(recherche: &str) -> Vec<SettingResult> {
    let r = simplifier(recherche.trim());
    if r.is_empty() {
        return Vec::new();
    }
    let mut resultats = Vec::new();
    // les catégories elles-mêmes (Langue, Comptes hors ligne… n'ont pas de réglage titré)
    for (i, cle) in CATEGORIES.iter().enumerate() {
        let (titre, sous) = (loc::t(cle), texte_ou_vide(&format!("{cle}_Sous")));
        if simplifier(&titre).contains(&r) || simplifier(&sous).contains(&r) {
            resultats.push(SettingResult {
                title: titre.into(),
                category: sous.into(),
                section: i as i32,
            });
        }
    }
    for (cle, section) in REGLAGES {
        let (titre, texte) = (loc::t(cle), texte_ou_vide(&format!("{cle}_Texte")));
        if simplifier(&titre).contains(&r) || simplifier(&texte).contains(&r) {
            resultats.push(SettingResult {
                title: titre.into(),
                category: loc::t(CATEGORIES[section as usize]).into(),
                section,
            });
        }
    }
    resultats
}

pub fn installer(app: &Rc<App>) {
    let st = s(app);
    let a = app.clone();
    st.on_search_changed(move || {
        let st = s(&a);
        st.set_results(modele(chercher(&st.get_search())));
    });
    st.set_data_dir(paths::data_dir().to_string_lossy().to_string().into());
    appliquer_barre(app);
    let a = app.clone();
    st.on_sidebar_toggled(move |onglet, visible| basculer_onglet(&a, &onglet, visible));

    let a = app.clone();
    st.on_add_pseudo(move || {
        let pseudo = s(&a).get_new_pseudo().trim().replace(',', "");
        if pseudo.is_empty() {
            return;
        }
        let a = a.clone();
        lancer(async move {
            if !super::home::pseudo_accepte(&a, &pseudo).await {
                return;
            }
            pseudos::ajouter(&pseudo);
            s(&a).set_new_pseudo("".into());
            super::home::comptes_hors_ligne_changes(&a);
        });
    });
    let a = app.clone();
    st.on_remove_pseudo(move |pseudo| {
        let a = a.clone();
        lancer(async move {
            let ok = dialogs::confirmer(
                &a,
                &loc::t("Options_SupprimerCompte"),
                &loc::tf("Options_SupprimerCompte_Texte", &[&pseudo]),
                Some(&loc::t("Commun_Supprimer")),
                None,
                true,
            )
            .await;
            if ok {
                // retiré aussi du Mist ID (sinon la synchronisation le ramènerait)
                if let Err(e) = a
                    .bg({
                        let p = pseudo.to_string();
                        async move { misty_core::auth::mistid::delier_pseudo(&p).await }
                    })
                    .await
                {
                    misty_core::systeme::journal::info(&format!(
                        "Mist ID: offline username not unlinked ({e})"
                    ));
                }
                pseudos::supprimer(&pseudo);
                super::home::comptes_hors_ligne_changes(&a);
            }
        });
    });

    // Microsoft
    // « Ajouter un compte » : ouvre toujours la fenêtre de connexion
    let a = app.clone();
    st.on_connect(move || {
        let a = a.clone();
        lancer(async move {
            occupe_microsoft(&a, true);
            if let Err(e) = a.bg(account::ajouter()).await {
                dialogs::erreur(&a, &loc::t("Compte_ConnexionImpossible"), &e.to_string()).await;
            }
            occupe_microsoft(&a, false);
            super::home::session_changee(&a);
        });
    });
    let a = app.clone();
    st.on_ms_switch(move |uuid| {
        let a = a.clone();
        lancer(async move { super::home::changer_compte_microsoft(&a, uuid.to_string()).await });
    });
    let a = app.clone();
    st.on_ms_forget(move |uuid| {
        let a = a.clone();
        lancer(async move {
            let pseudo = account::comptes()
                .into_iter()
                .find(|c| c.uuid == uuid.as_str())
                .map(|c| c.pseudo)
                .unwrap_or_default();
            let ok = dialogs::confirmer(
                &a,
                &loc::t("Compte_Oublier"),
                &loc::tf("Compte_Oublier_Texte", &[&pseudo]),
                Some(&loc::t("Commun_Supprimer")),
                None,
                true,
            )
            .await;
            if ok {
                account::oublier(&uuid);
                super::home::session_changee(&a);
            }
        });
    });
    let a = app.clone();
    st.on_disconnect(move || {
        account::deconnecter();
        super::home::session_changee(&a);
    });
    let a = app.clone();
    st.on_disconnect_all(move || {
        let a = a.clone();
        lancer(async move {
            match account::deconnexion_totale() {
                Ok(()) => {
                    dialogs::info(&a, &loc::t("Compte_Oublie"), &loc::t("Compte_Oublie_Texte"))
                        .await
                }
                Err(e) => {
                    dialogs::erreur(&a, &loc::t("Compte_ErreurDeconnexion"), &e.to_string()).await
                }
            }
            super::home::session_changee(&a);
        });
    });

    // Raccourci
    let a = app.clone();
    st.on_shortcut_toggled(move |actif| {
        let a = a.clone();
        lancer(async move { raccourci_change(&a, actif).await });
    });
    let a = app.clone();
    st.on_choose_shortcut(move || {
        let a = a.clone();
        lancer(async move { choisir_dossier_raccourci(&a).await });
    });
    let a = app.clone();
    st.on_recreate_shortcut(move || {
        let a = a.clone();
        lancer(async move {
            let dossier = reglages::lire().raccourci;
            if dossier.is_empty() {
                choisir_dossier_raccourci(&a).await;
            } else {
                creer_raccourci(&a, &dossier).await;
            }
        });
    });

    // Jeu : taille de la fenêtre (vide ou 0 : celle du jeu) et plein écran
    let a = app.clone();
    st.on_game_size_changed(move || {
        let st = s(&a);
        let lire = |t: slint::SharedString| t.trim().parse::<u32>().unwrap_or(0);
        let (l, h) = (lire(st.get_game_width()), lire(st.get_game_height()));
        // la taille ne compte qu'une fois les deux valeurs saisies
        reglages::modifier(|r| {
            (r.fenetre_largeur, r.fenetre_hauteur) = if l > 0 && h > 0 { (l, h) } else { (0, 0) };
        });
    });
    st.on_fullscreen_toggled(|v| reglages::modifier(|r| r.plein_ecran = v));
    st.on_ask_account_toggled(|v| reglages::modifier(|r| r.demander_compte = v));
    st.on_pause_downloads_toggled(|v| reglages::modifier(|r| r.pause_telechargements = v));
    st.on_open_privacy(|| system_info::ouvrir("https://mistly.cc/privacy"));
    st.on_open_link(|quoi| {
        system_info::ouvrir(match quoi.as_str() {
            "license" => "https://mistly.cc/license",
            _ => "https://mistly.cc",
        })
    });
    let a = app.clone();
    st.on_storage_parts_show(move || repartition(&a));

    // Langue
    let a = app.clone();
    st.on_lang_selected(move |i| {
        let code = a.settings.borrow().langues.get(i as usize).cloned();
        if let Some(code) = code {
            if code != loc::code() {
                reglages::modifier(|r| r.langue = code.to_string());
                loc::charger(&code);
                super::langue_changee(&a);
            }
        }
    });

    // RAM
    let a = app.clone();
    st.on_ram_changed(move |v| {
        reglages::modifier(|r| r.ram_mo = v as u32);
        afficher_ram(&a);
    });

    // Stockage
    st.on_open_folder(|| system_info::ouvrir_dossier(&paths::data_dir()));
    let a = app.clone();
    st.on_delete_all(move || {
        let a = a.clone();
        lancer(async move { tout_supprimer(&a).await });
    });

    let a = app.clone();
    st.on_storage_show(move || {
        s(&a).set_storage_open(true);
        stock_analyser(&a);
    });
    let a = app.clone();
    st.on_storage_close(move || {
        s(&a).set_storage_open(false);
        calculer_taille(&a);
    });
    let a = app.clone();
    st.on_storage_toggle(move |cle| {
        let cle = cle.to_string();
        {
            let mut e = a.settings.borrow_mut();
            if !e.stock_ouverts.remove(&cle) {
                e.stock_ouverts.insert(cle);
            }
        }
        stock_afficher(&a);
    });
    let a = app.clone();
    st.on_storage_select(move |cle| {
        {
            let mut e = a.settings.borrow_mut();
            let cle = cle.to_string();
            if !e.stock_coches.remove(&cle) {
                e.stock_coches.insert(cle);
            }
        }
        stock_afficher(&a);
    });
    let a = app.clone();
    st.on_storage_select_clear(move || {
        a.settings.borrow_mut().stock_coches.clear();
        stock_afficher(&a);
    });
    let a = app.clone();
    st.on_storage_delete_selected(move || {
        let a = a.clone();
        lancer(async move { stock_supprimer_selection(&a).await });
    });
    let a = app.clone();
    st.on_storage_delete(move |cle| {
        let a = a.clone();
        let cle = cle.to_string();
        lancer(async move { stock_supprimer(&a, cle).await });
    });

    // Discord
    st.on_rich_toggled(|actif| {
        reglages::modifier(|r| r.rich_presence = actif);
        discord::reappliquer();
    });
    st.on_console_auto_toggled(|actif| reglages::modifier(|r| r.console = actif));
    st.on_patch_notes_startup_toggled(|actif| {
        reglages::modifier(|r| r.nouveautes_demarrage = actif)
    });
    st.on_auto_update_toggled(|actif| reglages::modifier(|r| r.maj_auto = actif));
    {
        let a = app.clone();
        st.on_recent_profiles_toggled(move |actif| {
            reglages::modifier(|r| r.profils_recents = actif);
            a.ui.global::<AppState>().set_recent_profiles(actif);
        });
    }
    st.on_background_toggled(|actif| reglages::modifier(|r| r.arriere_plan = actif));
    st.on_message_notifications_toggled(|actif| reglages::modifier(|r| r.notif_messages = actif));
    st.on_read_receipts_toggled(|actif| reglages::modifier(|r| r.confirmations_lecture = actif));
    st.on_share_game_data_toggled(|actif| reglages::modifier(|r| r.partage = actif));
    st.on_misty_client_toggled(|actif| reglages::modifier(|r| r.misty_client = actif));
    st.on_optimisation_pack_toggled(|actif| reglages::modifier(|r| r.pack_optimisation = actif));
    st.on_hotwire_toggled(|actif| reglages::modifier(|r| r.hotwire = actif));
    st.on_hotwire_link(|i| {
        use misty_core::minecraft::hotwire;
        misty_core::systeme::system_info::ouvrir_lien(if i == 0 {
            hotwire::PAGE_MODRINTH
        } else {
            hotwire::PAGE_GITHUB
        });
    });
    let a = app.clone();
    st.on_update_channel_changed(move |i| {
        let canal = reglages::CanalMaj::depuis_index(i);
        reglages::modifier(|r| r.choisir_canal_maj(canal));
        misty_core::systeme::journal::info(&format!("Canal des mises à jour : {canal:?}"));
        s(&a).set_update_channel(canal.index());
    });
    let a = app.clone();
    st.on_client_channel_changed(move |i| {
        let canal = reglages::CanalMaj::depuis_index(i);
        reglages::modifier(|r| r.canal_client = Some(canal.index() as u8));
        misty_core::systeme::journal::info(&format!("Canal de Mistly Client : {canal:?}"));
        s(&a).set_client_channel(canal.index());
        // la release du nouveau canal, tout de suite (comme le bouton « Mettre à jour »)
        s(&a).invoke_misty_client_update();
    });
    st.on_telemetry_toggled(misty_core::systeme::telemetry::activer);
    st.on_open_launcher_log(|| {
        let f = misty_core::systeme::journal::dossier().join("launcher.log");
        if f.exists() {
            system_info::montrer_fichier(&f);
        } else {
            let _ = std::fs::create_dir_all(misty_core::systeme::journal::dossier());
            system_info::ouvrir_dossier(&misty_core::systeme::journal::dossier());
        }
    });

    let a = app.clone();
    st.on_check_update(move || {
        if s(&a).get_checking_update() {
            return; // recherche déjà en cours
        }
        let a = a.clone();
        lancer(async move { super::verifier_mise_a_jour(&a, true).await });
    });

    st.on_github(|| system_info::ouvrir(&format!("https://github.com/{}", app_info::GITHUB_REPO)));

    // Réseau Mistly : état et journal (rafraîchis toutes les 3 secondes sur À propos)
    let a = app.clone();
    st.on_network_refresh(move || rafraichir_reseau(&a));
    let a = app.clone();
    st.on_network_reconnect(move || {
        reseau::reconnecter();
        s(&a).set_network_log_open(true);
        rafraichir_reseau(&a);
    });
    let a = app.clone();
    st.on_network_disconnect(move || {
        let a = a.clone();
        lancer(async move {
            a.bg(reseau::deconnecter()).await;
            rafraichir_reseau(&a);
        });
    });
    st.on_network_copy(|| {
        let r = reseau::statut();
        let mut texte = format!(
            "Mistly Launcher {}\n{}\n\n{}",
            app_info::VERSION,
            texte_reseau(&r),
            texte_journal(&r)
        );
        texte.push('\n');
        system_info::copier_texte(&texte);
    });

    // Mist ID : connexion dans le navigateur, gestion sur id.mistly.cc, déconnexion
    let a = app.clone();
    st.on_mistid_connect(move || connecter_mistid(&a));
    st.on_mistid_cancel(mistid::annuler_connexion);
    st.on_mistid_manage(mistid::ouvrir_compte);
    let a = app.clone();
    st.on_mistid_sync(move || {
        if s(&a).get_mistid_syncing() {
            return;
        }
        s(&a).set_mistid_syncing(true);
        let a = a.clone();
        lancer(async move {
            let r = a.bg(misty_core::auth::synchro::maintenant()).await;
            s(&a).set_mistid_syncing(false);
            let texte = match r {
                Ok(()) => loc::t("MistId_Synchronise"),
                Err(e) => {
                    misty_core::systeme::journal::info(&format!("Mist ID: sync failed ({e})"));
                    loc::t(e.cle())
                }
            };
            s(&a).set_mistid_status(texte.into());
        });
    });
    // l'état du Mist ID dès le démarrage : l'écran de connexion du premier lancement le demande
    rafraichir_mistid(app, None);
    let a = app.clone();
    st.on_mistid_disconnect(move || {
        let a = a.clone();
        lancer(async move {
            a.bg(async {
                mistid::deconnecter().await;
                reseau::compte_change();
            })
            .await;
            mistid_change(&a, None);
        });
    });

    // Mistly Client : relire sa dernière release et télécharger le mod tout de suite
    let a = app.clone();
    st.on_misty_client_update(move || {
        if s(&a).get_misty_client_updating() {
            return; // mise à jour déjà en cours
        }
        s(&a).set_misty_client_updating(true);
        s(&a).set_misty_client_status(loc::t("ClientMaj_EnCours").into());
        let a = a.clone();
        lancer(async move {
            let resultat = a.bg(client::mettre_a_jour()).await;
            s(&a).set_misty_client_updating(false);
            let texte = match resultat {
                Ok(v) if v.is_empty() => texte_client(),
                Ok(v) => loc::tf("ClientMaj_Fait", &[&v]),
                Err(e) => {
                    misty_core::systeme::journal::info(&format!(
                        "Mistly Client : mise à jour impossible ({e:#})"
                    ));
                    loc::tf("ClientMaj_Erreur", &[&client::version()])
                }
            };
            s(&a).set_misty_client_status(texte.into());
            s(&a).set_misty_client_available(client::disponible());
            s(&a).set_misty_client_mc(client::versions_texte().into());
        });
    });

    // Fenêtre
    st.set_system_text(system_info::version_windows().into());
    let a = app.clone();
    st.on_close(move || fermer(&a));

    // Apparence
    let a = app.clone();
    st.on_theme_selected(move |mode| {
        reglages::modifier(|r| r.theme = mode);
        a.ui.global::<crate::Theme>().set_mode(mode);
    });
    // couleurs prédéfinies et roue
    super::couleur::installer(app);
    let a = app.clone();
    st.on_blur_toggled(move |actif| {
        reglages::modifier(|r| r.flou = actif);
        a.ui.global::<crate::Theme>().set_blur(actif);
    });

    let a = app.clone();
    st.on_gpu_toggled(|actif| reglages::modifier(|r| r.acceleration_gpu = actif));
    let a2 = app.clone();
    st.on_bg_images_toggled(move |actif| {
        reglages::modifier(|r| r.images_fond = actif);
        a2.ui.global::<crate::Theme>().set_images_fond(actif);
    });
    let a2 = app.clone();
    st.on_corners_picked(move |i| {
        let carre = i == 1;
        reglages::modifier(|r| r.coins_carres = carre);
        super::images::coins_carres(carre);
        a2.ui.global::<crate::Theme>().set_carre(carre);
        #[cfg(windows)]
        {
            use slint::winit_030::WinitWindowAccessor;
            a2.ui
                .window()
                .with_winit_window(|w| super::coins_fenetre(w, carre));
        }
        // les images arrondies par Rust, refaites
        super::home::coins_changes(&a2);
        super::amis::coins_changes(&a2);
        super::serveurs::coins_changes(&a2);
    });
    let a3 = app.clone();
    st.on_fond_perso_retirer(move || {
        misty_core::media::galerie::retirer_fond();
        let theme = a3.ui.global::<crate::Theme>();
        theme.set_fond_perso_actif(false);
        theme.set_fond_perso(slint::Image::default());
    });
    st.on_seasonal_toggled(move |actif| {
        reglages::modifier(|r| r.saison = actif);
        super::appliquer_saison(&a);
    });

    let a = app.clone();
    st.on_bg_visibility_changed(move |v| {
        let niveau = v.round().clamp(0.0, 10.0) as u32;
        a.ui.global::<crate::Theme>()
            .set_bg_visibility(niveau as i32);
        if niveau != reglages::lire().fond_visible {
            reglages::modifier(|r| r.fond_visible = niveau);
        }
    });

    let a = app.clone();
    st.on_menu_opacity_changed(move |v| {
        let niveau = v.round().clamp(2.0, 10.0) as u32;
        a.ui.global::<crate::Theme>()
            .set_opacite_menus(niveau as i32);
        if niveau != reglages::lire().opacite_menus {
            reglages::modifier(|r| r.opacite_menus = niveau);
        }
    });

    // taille de l'interface : choisie avec le curseur, enregistrée et appliquée par « Appliquer »
    // (le launcher redémarre aussitôt, la taille n'est lue qu'au démarrage)
    let a = app.clone();
    st.on_ui_size_apply(move || {
        let st = a.ui.global::<SettingsState>();
        let v = st.get_ui_size().round().clamp(0.0, 6.0);
        reglages::modifier(|r| r.taille_interface = 70 + 5 * v as u32);
        st.set_ui_size_applied(v);
        super::echelle::relancer();
    });

    // Ressources
    st.on_downloads_changed(|v| reglages::modifier(|r| r.telechargements = v.round() as usize));

    // Dépannage
    let a = app.clone();
    st.on_clear_cache(move || {
        let a = a.clone();
        lancer(async move {
            let resultat = a.bloquant(|| {
                let cache = paths::data_dir().join("cache");
                if cache.exists() {
                    std::fs::remove_dir_all(&cache)
                } else {
                    Ok(())
                }
            });
            if let Err(e) = resultat.await {
                dialogs::erreur(&a, &loc::t("Param_Cache"), &e.to_string()).await;
            }
            calculer_depannage(&a);
            calculer_taille(&a);
        });
    });
    st.on_open_logs(|| {
        let logs = paths::data_dir().join("logs");
        let _ = std::fs::create_dir_all(&logs);
        system_info::ouvrir_dossier(&logs);
    });
    let a = app.clone();
    st.on_export_debug(move || {
        let fichier = paths::data_dir().join("misty-debug.txt");
        match std::fs::write(&fichier, infos_debug()) {
            Ok(()) => system_info::montrer_fichier(&fichier),
            Err(e) => {
                let a = a.clone();
                lancer(async move { dialogs::erreur(&a, &loc::t("Param_Debug"), &e.to_string()).await });
            }
        }
    });
}

/// L'état du réseau Mistly, en une phrase traduite.
fn texte_reseau(r: &reseau::Statut) -> String {
    use reseau::Connexion;
    let etat = match &r.connexion {
        Connexion::SansCompteMicrosoft => loc::t("Reseau_SansCompte"),
        Connexion::AccueilEnCours => loc::t("Reseau_Accueil"),
        Connexion::EnAttente(s) => loc::tf("Reseau_Attente", &[s]),
        Connexion::Connecte(s) => loc::tf(
            "Reseau_Connecte",
            &[&r.pseudo.clone().unwrap_or_default(), s],
        ),
        Connexion::Erreur(e) => loc::tf("Reseau_Erreur", &[e]),
        Connexion::Demarrage => loc::t("Reseau_Demarrage"),
        Connexion::Deconnecte => loc::t("Reseau_Deconnecte"),
    };
    if r.telemetrie || r.connexion == Connexion::SansCompteMicrosoft {
        etat
    } else {
        format!("{etat} · {}", loc::t("Reseau_SansTelemetrie"))
    }
}

/// Le journal du réseau, une ligne par événement (heure locale), le plus récent en haut.
fn texte_journal(r: &reseau::Statut) -> String {
    let maintenant = chrono::Local::now();
    r.journal
        .iter()
        .map(|(il_y_a, ligne)| {
            let heure = maintenant - chrono::Duration::seconds(*il_y_a as i64);
            format!("{}  {ligne}", heure.format("%H:%M:%S"))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn rafraichir_reseau(app: &Rc<App>) {
    let r = reseau::statut();
    let st = s(app);
    let (etat, pastille) = match r.connexion {
        reseau::Connexion::Connecte(_) => (0, "Reseau_Pastille_Connecte"),
        reseau::Connexion::Erreur(_) => (2, "Reseau_Pastille_Erreur"),
        reseau::Connexion::SansCompteMicrosoft => (3, "Reseau_Pastille_Indisponible"),
        reseau::Connexion::Deconnecte => (3, "Reseau_Pastille_Deconnecte"),
        _ => (1, "Reseau_Pastille_Attente"),
    };
    st.set_network_state(etat);
    st.set_network_off(r.connexion == reseau::Connexion::Deconnecte);
    st.set_network_badge(loc::t(pastille).into());
    st.set_network_status(texte_reseau(&r).into());
    if st.get_network_log_open() {
        st.set_network_log(texte_journal(&r).into());
    }
}

/// Mist ID dans Paramètres : connecté (nom et pseudos hors ligne liés) ou non, ou `erreur`.
fn rafraichir_mistid(app: &Rc<App>, erreur: Option<String>) {
    let st = s(app);
    let profil = mistid::profil();
    st.set_mistid_connected(profil.is_some());
    st.set_mistid_username(
        profil
            .as_ref()
            .map(|p| {
                if p.utilisateur.is_empty() {
                    p.nom.clone()
                } else {
                    format!("@{}", p.utilisateur)
                }
            })
            .unwrap_or_default()
            .into(),
    );
    let texte = match (&profil, erreur) {
        (_, Some(e)) => e,
        (Some(p), None) => {
            let nom = if p.pseudos.is_empty() {
                p.nom.clone()
            } else {
                format!("{} · {}", p.nom, p.pseudos.join(", "))
            };
            loc::tf("MistId_Oui", &[&nom])
        }
        (None, None) if st.get_mistid_busy() => loc::t("MistId_Attente"),
        (None, None) => loc::t("MistId_Non"),
    };
    st.set_mistid_status(texte.into());
}

fn mistid_occupe(app: &Rc<App>, occupe: bool) {
    s(app).set_mistid_busy(occupe);
    app.ui
        .global::<crate::FriendsState>()
        .set_mistid_busy(occupe);
}

/// Le Mist ID a changé : réseau, page Amis et Paramètres suivent.
fn mistid_change(app: &Rc<App>, erreur: Option<String>) {
    super::home::session_changee(app);
    rafraichir_mistid(app, erreur);
    rafraichir_reseau(app);
    reseau::synchroniser_maintenant();
}

/// « Se connecter » au Mist ID (Paramètres ou page Amis) ; pendant la connexion, le même bouton
/// l'annule.
pub fn connecter_mistid(app: &Rc<App>) {
    if s(app).get_mistid_busy() {
        mistid::annuler_connexion();
        return;
    }
    mistid_occupe(app, true);
    rafraichir_mistid(app, None);
    let a = app.clone();
    lancer(async move {
        let r = a
            .bg(async {
                let r = mistid::connecter().await;
                if r.is_ok() {
                    // le compte Microsoft actif est lié et vérifié (Mojang) au Mist ID
                    if let Err(e) = mistid::lier_premium().await {
                        misty_core::systeme::journal::info(&format!(
                            "Mist ID: premium link failed ({e})"
                        ));
                    }
                }
                reseau::compte_change();
                r
            })
            .await;
        mistid_occupe(&a, false);
        let erreur = r.err().map(|e| {
            misty_core::systeme::journal::info(&format!("Mist ID: sign-in failed ({e})"));
            loc::t(e.cle())
        });
        mistid_change(&a, erreur);
    });
}

/// Ouvre les options, dans la zone centrale de la fenêtre (à la place de la page et du choix de
/// version), avec des réglages à jour.
pub fn ouvrir(app: &Rc<App>) {
    let st = s(app);
    if st.get_open() {
        return;
    }
    app.ui.global::<crate::Bulle>().set_visible(false);
    app.ui.global::<crate::HomeState>().set_picker_open(false);
    // toujours sur Jeu, la section la plus utilisée
    st.set_section(4);
    st.set_storage_open(false);
    rafraichir(app);
    st.set_open(true);
}

/// Ferme les options.
pub fn fermer(app: &Rc<App>) {
    s(app).set_open(false);
}

/// Tailles du cache et des journaux (page Dépannage).
fn calculer_depannage(app: &Rc<App>) {
    let a = app.clone();
    lancer(async move {
        let (cache, logs) = a
            .bloquant(|| {
                let d = paths::data_dir();
                let logs = system_info::taille_dossier(&d.join("logs"))
                    + system_info::taille_dossier(&d.join("crash-reports"));
                (system_info::taille_dossier(&d.join("cache")), logs)
            })
            .await;
        s(&a).set_cache_size(taille_texte(cache).into());
        s(&a).set_logs_size(taille_texte(logs).into());
    });
}

/// Fichier texte à joindre à un signalement de bug.
fn infos_debug() -> String {
    let theme = ["brume", "nuit", "systeme"]
        .get(reglages::lire().theme as usize)
        .copied()
        .unwrap_or("?");
    [
        format!("Mistly {}", app_info::VERSION),
        system_info::version_windows(),
        format!(
            "RAM : {} Mo (allouee au jeu : {} Mo)",
            system_info::ram_totale_mo(),
            reglages::lire().ram_mo
        ),
        format!("Langue : {}", loc::code()),
        format!("Theme : {theme}"),
        format!(
            "Telechargements simultanes : {}",
            reglages::lire().telechargements
        ),
        format!("Dossier : {}", paths::data_dir().display()),
        format!(
            "Profils : {}",
            misty_core::minecraft::instances::lister().len()
        ),
        format!(
            "Compte Microsoft : {}",
            if account::session().is_some() {
                "oui"
            } else {
                "non"
            }
        ),
        format!(
            "Telemetrie : {}",
            if misty_core::systeme::telemetry::active() {
                "oui"
            } else {
                "non"
            }
        ),
        format!(
            "Canal des mises à jour : {:?}",
            reglages::lire().canal_maj()
        ),
    ]
    .join(
        "
",
    )
}

/// Recharge l'affichage depuis les fichiers de config (appelé à chaque ouverture de la page).
pub fn rafraichir(app: &Rc<App>) {
    let st = s(app);
    rafraichir_reseau(app);
    rafraichir_mistid(app, None);

    // Langues
    let langues = loc::disponibles();
    let items: Vec<LangItem> = langues
        .iter()
        .map(|l| LangItem {
            name: l.nom.clone().into(),
            english: nom_anglais(&l.code).into(),
            flag: drapeau(&l.pays),
            code: l.code.to_uppercase().into(),
        })
        .collect();
    st.set_langs(modele(items));
    st.set_lang_index(
        langues
            .iter()
            .position(|l| l.code == loc::code())
            .map(|i| i as i32)
            .unwrap_or(-1),
    );
    app.settings.borrow_mut().langues = langues.into_iter().map(|l| l.code).collect();

    let r = reglages::lire();
    let taille = |n: u32| if n == 0 { String::new() } else { n.to_string() };
    st.set_game_width(taille(r.fenetre_largeur).into());
    st.set_game_height(taille(r.fenetre_hauteur).into());
    st.set_fullscreen(r.plein_ecran);
    st.set_ask_account(r.demander_compte);
    st.set_pause_downloads(r.pause_telechargements);
    if st.get_section() == 6 {
        repartition(app);
    }

    let ram_max = system_info::ram_max_proposee_mo();
    st.set_ram_max(ram_max as f32);
    st.set_ram_value(reglages::lire().ram_mo.clamp(1024, ram_max) as f32);

    st.set_shortcut_enabled(!reglages::lire().raccourci.is_empty());
    st.set_rich(discord::active());
    st.set_downloads(reglages::lire().telechargements as f32);
    st.set_seasonal(reglages::lire().saison);
    st.set_gpu(reglages::lire().acceleration_gpu);
    st.set_bg_images(reglages::lire().images_fond);
    st.set_console_auto(reglages::lire().console);
    st.set_patch_notes_startup(reglages::lire().nouveautes_demarrage);
    st.set_auto_update(reglages::lire().maj_auto);
    app.ui
        .global::<AppState>()
        .set_recent_profiles(reglages::lire().profils_recents);
    st.set_background_available(cfg!(windows));
    st.set_background(reglages::lire().arriere_plan);
    st.set_message_notifications(reglages::lire().notif_messages);
    st.set_read_receipts(reglages::lire().confirmations_lecture);
    st.set_share_game_data(misty_core::contenu::partage::active());
    st.set_misty_client_available(client::disponible());
    st.set_misty_client_mc(client::versions_texte().into());
    st.set_misty_client(client::active());
    st.set_optimisation_pack(reglages::lire().pack_optimisation);
    st.set_hotwire(reglages::lire().hotwire);
    if !st.get_misty_client_updating() {
        st.set_misty_client_status(texte_client().into());
    }
    st.set_update_channel(reglages::lire().canal_maj().index());
    st.set_client_channel(reglages::lire().canal_client().index());
    st.set_telemetry(misty_core::systeme::telemetry::active());
    st.set_bg_visibility(reglages::lire().fond_visible as f32);
    st.set_menu_opacity(reglages::lire().opacite_menus as f32);
    let taille = ((reglages::lire().taille_interface.clamp(70, 100) - 70) / 5) as f32;
    st.set_ui_size(taille);
    st.set_ui_size_applied(taille);

    maj_textes(app);
    calculer_depannage(app);
}

/// Nom de la langue en anglais, affiché en gris à côté de son nom.
pub fn nom_anglais(code: &str) -> &'static str {
    match code {
        "fr" => "French",
        "en" => "English",
        "es" => "Spanish",
        "it" => "Italian",
        "ru" => "Russian",
        "pt" => "Portuguese",
        "de" => "German",
        "nl" => "Dutch",
        "pl" => "Polish",
        "tr" => "Turkish",
        "uk" => "Ukrainian",
        "ko" => "Korean",
        "id" => "Indonesian",
        "zh" => "Chinese",
        "ja" => "Japanese",
        _ => "",
    }
}

/// Drapeau intégré (assets/flags/xx.png).
pub fn drapeau(pays: &str) -> slint::Image {
    let octets: &[u8] = match pays {
        "fr" => include_bytes!("../../assets/flags/fr.png"),
        "us" => include_bytes!("../../assets/flags/us.png"),
        "es" => include_bytes!("../../assets/flags/es.png"),
        "ru" => include_bytes!("../../assets/flags/ru.png"),
        "it" => include_bytes!("../../assets/flags/it.png"),
        "pt" => include_bytes!("../../assets/flags/pt.png"),
        "de" => include_bytes!("../../assets/flags/de.png"),
        "nl" => include_bytes!("../../assets/flags/nl.png"),
        "pl" => include_bytes!("../../assets/flags/pl.png"),
        "tr" => include_bytes!("../../assets/flags/tr.png"),
        "ua" => include_bytes!("../../assets/flags/ua.png"),
        "kr" => include_bytes!("../../assets/flags/kr.png"),
        "id" => include_bytes!("../../assets/flags/id.png"),
        "cn" => include_bytes!("../../assets/flags/cn.png"),
        "jp" => include_bytes!("../../assets/flags/jp.png"),
        _ => &[],
    };
    super::images::decoder(octets, 0)
        .map(slint::Image::from_rgba8)
        .unwrap_or_default()
}

/// Textes calculés en code (rappelé au changement de langue).
pub fn maj_textes(app: &Rc<App>) {
    let st = s(app);
    st.set_about_text(loc::tf("Options_APropos_Texte", &[&app_info::VERSION]).into());
    st.set_ram_total_text(
        loc::tf(
            "Options_Ram_Texte",
            &[&format!("{:.1}", system_info::ram_totale_mo() as f64 / 1024.0).replace(".0", "")],
        )
        .into(),
    );
    let raccourci = reglages::lire().raccourci;
    st.set_shortcut_path(
        if raccourci.is_empty() {
            loc::t("Options_AucunDossier")
        } else {
            raccourci
        }
        .into(),
    );
    maj_microsoft(app);
    afficher_ram(app);
    calculer_taille(app);
}

// ───────────────────────── Microsoft ─────────────────────────

pub fn maj_microsoft(app: &App) {
    let session = account::session();
    let st = s(app);
    st.set_ms_state(
        match &session {
            Some(s) => loc::tf("Compte_Connecte", &[&s.pseudo]),
            None => loc::t("Compte_NonConnecte"),
        }
        .into(),
    );
    st.set_ms_connected(session.is_some());
    let comptes: Vec<crate::MsCompte> = account::comptes()
        .into_iter()
        .map(|c| crate::MsCompte {
            pseudo: c.pseudo.into(),
            uuid: c.uuid.into(),
            active: c.actif,
        })
        .collect();
    st.set_ms_accounts(modele(comptes));
}

pub fn occupe_microsoft(app: &App, occupe: bool) {
    s(app).set_ms_busy(occupe);
}

// ───────────────────────── RAM ─────────────────────────

fn afficher_ram(app: &App) {
    let st = s(app);
    st.set_ram_text(format!("{:.0} {}", st.get_ram_value() / 1024.0, loc::t("Unite_Go")).into());
}

// ───────────────────────── Raccourci ─────────────────────────

async fn raccourci_change(app: &Rc<App>, actif: bool) {
    if actif {
        // Pas encore de dossier : on le demande directement
        if reglages::lire().raccourci.is_empty() {
            choisir_dossier_raccourci(app).await;
        }
        // Choix annulé : on remet l'interrupteur sur off
        if reglages::lire().raccourci.is_empty() {
            s(app).set_shortcut_enabled(false);
        }
    } else {
        shortcut::supprimer(Path::new(&reglages::lire().raccourci));
        reglages::modifier(|r| r.raccourci = String::new());
        s(app).set_shortcut_path(loc::t("Options_AucunDossier").into());
    }
}

async fn choisir_dossier_raccourci(app: &Rc<App>) {
    let Some(dossier) = dialogs::choisir_dossier(&loc::t("Options_DossierRaccourci")).await else {
        return;
    };
    shortcut::supprimer(Path::new(&reglages::lire().raccourci)); // ancien emplacement
    let texte = dossier.to_string_lossy().to_string();
    reglages::modifier(|r| r.raccourci = texte.to_string());
    s(app).set_shortcut_path(texte.clone().into());
    creer_raccourci(app, &texte).await;
}

async fn creer_raccourci(app: &App, dossier: &str) {
    if let Err(e) = shortcut::creer(Path::new(dossier)) {
        dialogs::erreur(
            app,
            &loc::t("Options_Raccourci"),
            &loc::tf("Options_RaccourciErreur", &[&e]),
        )
        .await;
    }
}

// ───────────────────────── Stockage ─────────────────────────

fn taille_texte(octets: u64) -> String {
    let mo = octets as f64 / (1024.0 * 1024.0);
    if mo >= 1024.0 {
        format!("{:.2} {}", mo / 1024.0, loc::t("Unite_Go"))
    } else if mo >= 1.0 {
        format!("{mo:.0} {}", loc::t("Unite_Mo"))
    } else {
        format!("{:.0} Ko", octets as f64 / 1024.0)
    }
}

fn calculer_taille(app: &Rc<App>) {
    s(app).set_size_text(loc::t("Options_Calcul").into());
    let a = app.clone();
    lancer(async move {
        let octets = a
            .bloquant(|| system_info::taille_dossier(&paths::data_dir()))
            .await;
        s(&a).set_size_text(taille_texte(octets).into());
    });
}

/// Nom lisible d'un groupe (« versions » → « Versions de Minecraft »).
fn nom_groupe(cle: &str) -> String {
    loc::t(&format!("Stock_G_{}", cle.trim_start_matches('@')))
}

fn stock_analyser(app: &Rc<App>) {
    s(app).set_storage_busy(true);
    let a = app.clone();
    lancer(async move {
        let lignes = a.bloquant(storage::analyser).await;
        let total: u64 = lignes
            .iter()
            .filter(|l| l.niveau == 0)
            .map(|l| l.taille)
            .sum();
        s(&a).set_storage_total(taille_texte(total).into());
        a.settings.borrow_mut().stock = lignes;
        stock_afficher(&a);
        s(&a).set_storage_busy(false);
    });
}

/// Reconstruit la liste affichée : les groupes, et le détail des groupes dépliés.
fn stock_afficher(app: &Rc<App>) {
    // la sélection ne garde que ce qui existe encore (et rien de protégé)
    {
        let mut e = app.settings.borrow_mut();
        let presentes: std::collections::HashSet<String> = e
            .stock
            .iter()
            .filter(|l| !l.protege)
            .map(|l| l.cle.clone())
            .collect();
        e.stock_coches.retain(|c| presentes.contains(c));
    }
    let (n, taille) = {
        let e = app.settings.borrow();
        let choisis = stock_choisis(&e);
        (choisis.len(), choisis.iter().map(|l| l.taille).sum::<u64>())
    };
    s(app).set_storage_selected_count(n as i32);
    s(app).set_storage_selected_text(
        loc::tf("Stock_Selection", &[&n.to_string(), &taille_texte(taille)]).into(),
    );
    let e = app.settings.borrow();
    let max = e
        .stock
        .iter()
        .filter(|l| l.niveau == 0 && !l.protege)
        .map(|l| l.taille)
        .max()
        .unwrap_or(1)
        .max(1);
    let mut lignes = Vec::new();
    let mut groupe_ouvert = false;
    for l in &e.stock {
        if l.niveau == 0 {
            groupe_ouvert = e.stock_ouverts.contains(&l.cle);
        } else if !groupe_ouvert {
            continue;
        }
        let (nom, info) = if l.niveau == 0 {
            let base = nom_groupe(&l.cle);
            let mut info = loc::t(&format!("Stock_I_{}", l.cle.trim_start_matches('@')));
            if l.reste {
                info = format!("{info} — {}", loc::t("Stock_ResteGroupe"));
            }
            (base, info)
        } else {
            (
                l.nom.clone(),
                if l.reste {
                    loc::t("Stock_Reste")
                } else {
                    l.info.clone()
                },
            )
        };
        lignes.push(StorageRow {
            cle: l.cle.clone().into(),
            nom: nom.into(),
            info: info.into(),
            size_text: taille_texte(l.taille).into(),
            fraction: l.taille as f32 / max as f32,
            niveau: l.niveau as i32,
            expandable: l.depliable,
            expanded: l.depliable && e.stock_ouverts.contains(&l.cle),
            locked: l.protege,
            reste: l.reste,
            selected: e.stock_coches.contains(&l.cle),
        });
    }
    drop(e);
    s(app).set_storage_rows(modele(lignes));
}

/// Les lignes cochées, sans le détail d'un groupe déjà coché en entier.
fn stock_choisis(e: &Etat) -> Vec<storage::Ligne> {
    e.stock
        .iter()
        .filter(|l| e.stock_coches.contains(&l.cle) && !l.protege)
        .filter(|l| {
            l.niveau == 0
                || !e
                    .stock_coches
                    .iter()
                    .any(|g| l.cle.starts_with(&format!("{g}/")))
        })
        .cloned()
        .collect()
}

/// Supprime d'un coup tout ce qui est coché, après une confirmation.
async fn stock_supprimer_selection(app: &Rc<App>) {
    let choisis = stock_choisis(&app.settings.borrow());
    if choisis.is_empty() {
        return;
    }
    let taille: u64 = choisis.iter().map(|l| l.taille).sum();
    let noms: Vec<String> = choisis
        .iter()
        .take(8)
        .map(|l| {
            if l.niveau == 0 {
                nom_groupe(&l.cle)
            } else {
                l.nom.clone()
            }
        })
        .collect();
    let mut liste = noms.join("\n");
    if choisis.len() > noms.len() {
        liste.push_str(&format!("\n… (+{})", choisis.len() - noms.len()));
    }
    let ok = dialogs::confirmer(
        app,
        &loc::tf(
            "Stock_ConfirmSelection",
            &[&choisis.len().to_string(), &taille_texte(taille)],
        ),
        &liste,
        Some(&loc::t("Stock_Supprimer")),
        None,
        true,
    )
    .await;
    if !ok {
        return;
    }
    s(app).set_storage_busy(true);
    let cles: Vec<String> = choisis.into_iter().map(|l| l.cle).collect();
    let erreurs = app
        .bloquant(move || {
            cles.iter()
                .filter_map(|c| storage::supprimer(c).err().map(|e| format!("{c} : {e}")))
                .collect::<Vec<_>>()
        })
        .await;
    app.settings.borrow_mut().stock_coches.clear();
    profils_supprimes(app);
    if !erreurs.is_empty() {
        dialogs::erreur(
            app,
            &loc::t("Options_SuppressionIncomplete"),
            &erreurs.join("\n"),
        )
        .await;
    }
    stock_analyser(app);
}

async fn stock_supprimer(app: &Rc<App>, cle: String) {
    let (nom, taille) = {
        let e = app.settings.borrow();
        let Some(l) = e.stock.iter().find(|l| l.cle == cle) else {
            return;
        };
        (
            if l.niveau == 0 {
                nom_groupe(&l.cle)
            } else {
                l.nom.clone()
            },
            l.taille,
        )
    };
    let avertissement = loc::t(&format!("Stock_W_{}", storage::groupe_de(&cle)));
    let texte = format!(
        "{}\n\n{avertissement}",
        loc::tf("Stock_Confirm_Texte", &[&nom, &taille_texte(taille)])
    );
    let ok = dialogs::confirmer(
        app,
        &loc::tf("Stock_Confirm_Titre", &[&nom]),
        &texte,
        Some(&loc::t("Stock_Supprimer")),
        None,
        true,
    )
    .await;
    if !ok {
        return;
    }
    s(app).set_storage_busy(true);
    let c = cle.clone();
    let resultat = app.bloquant(move || storage::supprimer(&c)).await;
    if cle.starts_with("instances/") {
        profils_supprimes(app);
    }
    if let Err(e) = resultat {
        dialogs::erreur(
            app,
            &loc::t("Options_SuppressionIncomplete"),
            &e.to_string(),
        )
        .await;
    }
    stock_analyser(app);
}

/// Un profil a pu être supprimé depuis le stockage : la page Profils et l'accueil (son profil
/// choisi) se relisent.
fn profils_supprimes(app: &Rc<App>) {
    super::profiles::rafraichir(app);
    super::home::rafraichir(app, false);
}

async fn tout_supprimer(app: &Rc<App>) {
    let ok = dialogs::confirmer(
        app,
        &loc::t("Options_ToutSupprimer"),
        &loc::t("Options_ToutSupprimer_Texte"),
        Some(&loc::t("Options_ToutSupprimer")),
        None,
        true,
    )
    .await;
    if !ok {
        return;
    }
    let resultat = app.bloquant(|| {
        let d = paths::data_dir();
        if d.exists() {
            std::fs::remove_dir_all(d)
        } else {
            Ok(())
        }
    });
    if let Err(e) = resultat.await {
        dialogs::erreur(
            app,
            &loc::t("Options_SuppressionIncomplete"),
            &e.to_string(),
        )
        .await;
    }
    calculer_taille(app);

    if dialogs::confirmer(
        app,
        &loc::t("Options_FermerMisty"),
        &loc::t("Options_FermerMisty_Texte"),
        Some(&loc::t("Commun_Fermer")),
        Some(&loc::t("Options_Rester")),
        false,
    )
    .await
    {
        let _ = slint::quit_event_loop();
    }
}

// ───────────────────────── Barre latérale ─────────────────────────

/// Onglets de la barre latérale qu'on peut masquer (Accueil et Options restent toujours).
const ONGLETS: &[&str] = &[
    "decouvrir",
    "skin",
    "profils",
    "serveurs",
    "galerie",
    "amis",
    "dossier",
];

/// Onglets masqués (réglage barre_masquee), sans les noms inconnus.
fn onglets_masques() -> Vec<String> {
    reglages::lire()
        .barre_masquee
        .into_iter()
        .filter(|o| ONGLETS.contains(&o.as_str()))
        .collect()
}

/// Affiche la barre latérale selon le réglage (au démarrage et à chaque changement).
pub fn appliquer_barre(app: &App) {
    let masques = onglets_masques();
    let visible = |o: &str| !masques.iter().any(|m| m == o);
    let etat = app.ui.global::<crate::AppState>();
    etat.set_nav_decouvrir(visible("decouvrir"));
    etat.set_nav_skin(visible("skin"));
    etat.set_nav_profils(visible("profils"));
    etat.set_nav_galerie(visible("galerie"));
    etat.set_nav_amis(visible("amis"));
    etat.set_nav_serveurs(visible("serveurs"));
    etat.set_nav_dossier(visible("dossier"));
}

fn basculer_onglet(app: &App, onglet: &str, visible: bool) {
    let mut masques = onglets_masques();
    masques.retain(|m| m != onglet);
    if !visible && ONGLETS.contains(&onglet) {
        masques.push(onglet.to_string());
    }
    reglages::modifier(|r| r.barre_masquee = masques);
    appliquer_barre(app);
}

/// Nuances de la barre de stockage : du blanc (la plus grosse part) au gris foncé.
const NUANCES: [(u8, u8, u8); 7] = [
    (0xF1, 0xF2, 0xF4),
    (0xC4, 0xC7, 0xD0),
    (0x9A, 0x9E, 0xA8),
    (0x6E, 0x72, 0x7C),
    (0x4A, 0x4D, 0x55),
    (0x3A, 0x3D, 0x44),
    (0x2E, 0x30, 0x36),
];

/// Calcule la répartition du dossier de données (hors du fil de l'interface) et remplit le
/// graphique de la section Téléchargements.
fn repartition(app: &Rc<App>) {
    if s(app).get_storage_parts_busy() {
        return;
    }
    s(app).set_storage_parts_busy(true);
    let a = app.clone();
    lancer(async move {
        let parts = a.bloquant(storage::repartition).await;
        let total: u64 = parts.iter().map(|(_, t)| t).sum();
        let mut debut = 0.0f32;
        let lignes: Vec<StoragePart> = parts
            .iter()
            .enumerate()
            .map(|(i, (cle, taille))| {
                let fraction = if total > 0 {
                    *taille as f32 / total as f32
                } else {
                    0.0
                };
                let (r, g, b) = NUANCES[i.min(NUANCES.len() - 1)];
                let part = StoragePart {
                    name: loc::t(&format!("Stock_Part_{cle}")).into(),
                    size_text: taille_texte(*taille).into(),
                    percent: format!("{} %", (fraction * 100.0).round() as u32).into(),
                    start: debut,
                    fraction,
                    shade: slint::Color::from_rgb_u8(r, g, b),
                };
                debut += fraction;
                part
            })
            .collect();
        s(&a).set_storage_parts_total(taille_texte(total).into());
        s(&a).set_storage_parts(modele(lignes));
        s(&a).set_storage_parts_busy(false);
    });
}

#[cfg(test)]
mod tests_recherche {
    #[test]
    fn simplifier_sans_accents() {
        assert_eq!(super::simplifier("Mémoire"), "memoire");
        assert_eq!(super::simplifier("  ÉTÉ "), "  ete ");
    }
}
