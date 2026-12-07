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
    use misty_core::systeme::loc;
    use std::cell::RefCell;
    use std::rc::Rc;
    use tray_icon::menu::{Menu, MenuEvent, MenuItem};
    use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

    thread_local! {
        /// L'icône, gardée tant que Mistly tourne (la lâcher la retire de la barre des tâches)
        static ICONE: RefCell<Option<(TrayIcon, String, String)>> = const { RefCell::new(None) };
    }

    /// Crée l'icône la première fois. false si Windows la refuse (on quitte alors normalement).
    pub fn installer(app: &Rc<App>) -> bool {
        if ICONE.with(|i| i.borrow().is_some()) {
            return true;
        }
        let Some(image) = image::load_from_memory(include_bytes!("../../assets/icone.png"))
            .ok()
            .map(|i| {
                i.resize(64, 64, image::imageops::FilterType::Triangle)
                    .to_rgba8()
            })
        else {
            return false;
        };
        let Ok(icone) = tray_icon::Icon::from_rgba(image.to_vec(), image.width(), image.height())
        else {
            return false;
        };
        let ouvrir = MenuItem::new(loc::t("ArrierePlan_Ouvrir"), true, None);
        let quitter = MenuItem::new(loc::t("ArrierePlan_Quitter"), true, None);
        let menu = Menu::new();
        if menu.append(&ouvrir).is_err() || menu.append(&quitter).is_err() {
            return false;
        }
        let Ok(tray) = TrayIconBuilder::new()
            .with_icon(icone)
            .with_tooltip("Mistly")
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()
        else {
            return false;
        };
        let (id_ouvrir, id_quitter) = (ouvrir.id().0.clone(), quitter.id().0.clone());
        ICONE.with(|i| *i.borrow_mut() = Some((tray, id_ouvrir, id_quitter)));

        // les clics arrivent par des canaux : on les lit sur le fil de l'interface
        let faible = Rc::downgrade(app);
        let minuterie = slint::Timer::default();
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
                    let (o, q) = ICONE.with(|i| {
                        i.borrow()
                            .as_ref()
                            .map(|(_, o, q)| (o.clone(), q.clone()))
                            .unwrap_or_default()
                    });
                    if e.id.0 == o {
                        montrer(&app);
                    } else if e.id.0 == q {
                        let _ = slint::quit_event_loop();
                    }
                }
            },
        );
        std::mem::forget(minuterie);
        true
    }
}
