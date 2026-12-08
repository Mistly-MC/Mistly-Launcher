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
//! Fermer la fenêtre : sous Windows (réglage activé), Mistly reste dans la zone de notification
//! de la barre des tâches, comme Lunar Client : le jeu lancé garde sa console et ses journaux, et
//! le statut Discord continue. Un clic sur l'icône rouvre la fenêtre ; son menu ferme Mistly.
//! La première fois, une notification Windows le dit.

use super::App;
#[cfg(windows)]
use misty_core::systeme::{loc, reglages};
use slint::ComponentHandle;
use std::rc::Rc;

/// Bouton de fermeture (ou Alt+F4) : en arrière-plan si c'est possible, sinon on quitte.
pub fn fermer(app: &Rc<App>) {
    #[cfg(windows)]
    if reglages::lire().arriere_plan && zone::installer(app) {
        let _ = app.ui.hide();
        if !reglages::lire().arriere_plan_vu {
            reglages::modifier(|r| r.arriere_plan_vu = true);
            misty_core::systeme::notification::afficher(
                &loc::t("ArrierePlan_Titre"),
                &loc::t("ArrierePlan_Texte"),
            );
        }
        return;
    }
    #[cfg(not(windows))]
    let _ = app;
    let _ = slint::quit_event_loop();
}

/// Rouvre la fenêtre (clic sur l'icône de la zone de notification).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn montrer(app: &App) {
    use slint::winit_030::WinitWindowAccessor;
    let _ = app.ui.show();
    app.ui.window().with_winit_window(|w| {
        w.set_minimized(false);
        w.focus_window();
    });
}

#[cfg(windows)]
mod zone {
    use super::{montrer, App};
    use crate::ui::{nav_clicked, page};
    use misty_core::auth::account;
    use misty_core::systeme::{app_info, journal, loc, reglages};
    use slint::ComponentHandle;
    use std::cell::RefCell;
    use std::rc::Rc;
    use tray_icon::menu::{IconMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

    /// L'icône et les lignes du menu qui changent (état, amis, console).
    struct Zone {
        icone: TrayIcon,
        statut: MenuItem,
        amis: MenuItem,
        console: MenuItem,
        ouvrir: MenuItem,
        parametres: MenuItem,
        notes: MenuItem,
        quitter: MenuItem,
    }

    thread_local! {
        /// L'icône, gardée tant que Mistly tourne (la lâcher la retire de la barre des tâches)
        static ZONE: RefCell<Option<Zone>> = const { RefCell::new(None) };
    }

    /// « EnderMythex · In game » : le compte utilisé et ce que fait Mistly.
    fn texte_statut() -> String {
        let pseudo = account::session()
            .map(|s| s.pseudo)
            .unwrap_or_else(|| reglages::lire().pseudo);
        let etat = if journal::partie_en_cours() {
            loc::t("ArrierePlan_EnJeu")
        } else {
            loc::t("ArrierePlan_Pret")
        };
        if pseudo.is_empty() {
            etat
        } else {
            format!("{pseudo} · {etat}")
        }
    }

    /// « Friends », avec les messages non lus entre parenthèses.
    fn texte_amis(app: &App) -> String {
        let non_lus = app.ui.global::<crate::FriendsState>().get_unread_total();
        if non_lus > 0 {
            format!("{} ({non_lus})", loc::t("ArrierePlan_Amis"))
        } else {
            loc::t("ArrierePlan_Amis")
        }
    }

    /// Remet à jour les lignes qui changent (et l'info-bulle), sans rien toucher si rien n'a changé.
    fn maj(app: &App) {
        let statut = texte_statut();
        let amis = texte_amis(app);
        let en_jeu = journal::partie_en_cours();
        ZONE.with(|z| {
            let z = z.borrow();
            let Some(z) = z.as_ref() else { return };
            if z.statut.text() != statut {
                z.statut.set_text(&statut);
                let _ = z
                    .icone
                    .set_tooltip(Some(format!("Mistly Launcher · {statut}")));
            }
            if z.amis.text() != amis {
                z.amis.set_text(&amis);
            }
            if z.console.is_enabled() != en_jeu {
                z.console.set_enabled(en_jeu);
            }
        });
    }

    /// Crée l'icône la première fois. false si Windows la refuse (on quitte alors normalement).
    pub fn installer(app: &Rc<App>) -> bool {
        if ZONE.with(|z| z.borrow().is_some()) {
            maj(app);
            return true;
        }
        let Some(image) = image::load_from_memory(include_bytes!("../../assets/icone.png")).ok()
        else {
            return false;
        };
        let grande = image
            .resize(64, 64, image::imageops::FilterType::Triangle)
            .to_rgba8();
        let Ok(icone) =
            tray_icon::Icon::from_rgba(grande.to_vec(), grande.width(), grande.height())
        else {
            return false;
        };
        // en tête du menu : l'icône, le nom et la version (ligne grisée, juste pour l'info)
        let petite = image
            .resize(32, 32, image::imageops::FilterType::Triangle)
            .to_rgba8();
        let icone_menu =
            tray_icon::menu::Icon::from_rgba(petite.to_vec(), petite.width(), petite.height()).ok();
        let entete = IconMenuItem::new(
            format!("Mistly Launcher {}", app_info::VERSION),
            false,
            icone_menu,
            None,
        );
        let statut = MenuItem::new(texte_statut(), false, None);
        let ouvrir = MenuItem::new(loc::t("ArrierePlan_Ouvrir"), true, None);
        let amis = MenuItem::new(texte_amis(app), true, None);
        let console = MenuItem::new(
            loc::t("ArrierePlan_Console"),
            journal::partie_en_cours(),
            None,
        );
        let parametres = MenuItem::new(loc::t("ArrierePlan_Parametres"), true, None);
        let notes = MenuItem::new(loc::t("ArrierePlan_Notes"), true, None);
        let quitter = MenuItem::new(loc::t("ArrierePlan_Quitter"), true, None);
        let menu = Menu::new();
        let ajoute = menu
            .append_items(&[
                &entete,
                &statut,
                &PredefinedMenuItem::separator(),
                &ouvrir,
                &amis,
                &console,
                &parametres,
                &notes,
                &PredefinedMenuItem::separator(),
                &quitter,
            ])
            .is_ok();
        if !ajoute {
            return false;
        }
        let Ok(tray) = TrayIconBuilder::new()
            .with_icon(icone)
            .with_tooltip(format!("Mistly Launcher · {}", texte_statut()))
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()
        else {
            return false;
        };
        ZONE.with(|z| {
            *z.borrow_mut() = Some(Zone {
                icone: tray,
                statut,
                amis,
                console,
                ouvrir,
                parametres,
                notes,
                quitter,
            })
        });

        // les clics arrivent par des canaux : on les lit sur le fil de l'interface
        let faible = Rc::downgrade(app);
        let minuterie = slint::Timer::default();
        let mut tours = 0u32;
        minuterie.start(
            slint::TimerMode::Repeated,
            std::time::Duration::from_millis(150),
            move || {
                let Some(app) = faible.upgrade() else { return };
                while let Ok(e) = TrayIconEvent::receiver().try_recv() {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = e
                    {
                        montrer(&app);
                    }
                }
                while let Ok(e) = MenuEvent::receiver().try_recv() {
                    let choix = ZONE.with(|z| {
                        let z = z.borrow();
                        let z = z.as_ref()?;
                        let id = &e.id;
                        Some(if id == z.ouvrir.id() {
                            0
                        } else if id == z.amis.id() {
                            1
                        } else if id == z.console.id() {
                            2
                        } else if id == z.parametres.id() {
                            3
                        } else if id == z.notes.id() {
                            4
                        } else if id == z.quitter.id() {
                            5
                        } else {
                            -1
                        })
                    });
                    match choix {
                        Some(0) => montrer(&app),
                        Some(1) => {
                            montrer(&app);
                            nav_clicked(&app, page::AMIS);
                        }
                        Some(2) => {
                            montrer(&app);
                            crate::ui::console::ouvrir(&app);
                        }
                        Some(3) => {
                            montrer(&app);
                            nav_clicked(&app, page::OPTIONS);
                        }
                        Some(4) => {
                            montrer(&app);
                            nav_clicked(&app, page::NOTES);
                        }
                        Some(5) => {
                            let _ = slint::quit_event_loop();
                        }
                        _ => {}
                    }
                }
                // les textes (compte, partie, messages non lus) toutes les 2 secondes environ
                tours += 1;
                if tours.is_multiple_of(13) {
                    maj(&app);
                }
            },
        );
        std::mem::forget(minuterie);
        true
    }
}
