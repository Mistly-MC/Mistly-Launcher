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
//! Mistly Launcher — l'application (Misty.exe).
//!
//! - `misty-core` (crate) : toute la logique, sans interface
//! - `misty-ui` (crate)   : l'interface Slint (crates/misty-ui/ui/*.slint)
//! - `ui/`                : le lien entre l'interface Slint et misty-core

// Pas de console noire derrière la fenêtre (en release)
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ui;

use misty_core::systeme::contexte::{self, Contexte};
use misty_core::{social::discord, systeme::loc};
use slint::ComponentHandle;
use std::cell::RefCell;
use std::rc::Rc;

// Interface Slint, compilée dans son propre crate (misty-ui) pour des recompilations rapides
pub use misty_ui::*;

thread_local! {
    /// L'application, accessible depuis les rappels qui reviennent sur le thread de l'interface.
    pub static APP: RefCell<Option<Rc<ui::App>>> = const { RefCell::new(None) };
}

fn main() {
    // Lanceur fixe (<racine>\Misty.exe, visé par les raccourcis et les épingles) : il démarre la
    // version la plus récente et se ferme
    if misty_core::systeme::lanceur::relayer() {
        return;
    }

    // même bouton de barre des tâches que les raccourcis et les épingles de Misty
    misty_core::systeme::lanceur::identifier_processus();

    // Runtime pour le réseau et les fichiers (le thread principal reste à l'interface)
    // Le launcher attend surtout le réseau et le disque : 2 à 4 fils suffisent, au lieu d'un par
    // cœur (16 ou plus sur les processeurs récents). Les calculs longs passent par
    // `spawn_blocking`, dont les fils sont créés à la demande puis rendus.
    let fils = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(2, 4);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(fils)
        .max_blocking_threads(64)
        .enable_all()
        .build()
        .expect("runtime tokio");

    // Contexte partagé par tout le launcher : dossier de données, client HTTP, runtime
    // (le dossier d'avant la migration : seul le premier Mistly lancé la fait, plus bas)
    let mut contexte = contexte::installer(Contexte::nouveau(
        Contexte::dossier_par_defaut(),
        Some(runtime.handle().clone()),
    ));
    let _ = std::fs::create_dir_all(&contexte.dossier);

    // Un seul Mistly : lancé une deuxième fois (raccourci, menu Démarrer), il montre la fenêtre de
    // celui qui tourne déjà, même caché dans la zone de notification, et se ferme
    #[cfg(debug_assertions)]
    let photos = std::env::var_os("MISTY_CAPTURE").is_some();
    #[cfg(not(debug_assertions))]
    let photos = false;
    if !photos
        && !misty_core::systeme::instance::premiere(|| {
            let _ = slint::invoke_from_event_loop(|| {
                APP.with(|a| {
                    if let Some(app) = a.borrow().as_ref() {
                        ui::arriere_plan::montrer(app);
                    }
                })
            });
        })
    {
        return;
    }
    // %LOCALAPPDATA%\Misty devient %LOCALAPPDATA%\Mistly (un lien Misty reste pour les versions
    // d'avant). Seulement maintenant : un autre Mistly ouvert, ou l'ancienne version qui se ferme
    // après une mise à jour, garde des fichiers ouverts et Windows refuserait le renommage.
    let dossier = Contexte::dossier_au_demarrage();
    if dossier != contexte.dossier {
        contexte = contexte::installer(Contexte::nouveau(dossier, Some(runtime.handle().clone())));
    }
    misty_core::systeme::journal::capturer_paniques();
    misty_core::systeme::journal::info(&format!(
        "Démarrage de Misty {} ({})",
        misty_core::systeme::app_info::VERSION,
        misty_core::systeme::system_info::version_windows()
    ));
    if let Some(rapport) = contexte::rapport_migration() {
        misty_core::systeme::journal::info(&format!("Dossier de données : {rapport}"));
    }
    misty_core::systeme::journal::info(&format!(
        "Dossier de données : {}",
        contexte.dossier.display()
    ));
    // anciens msa.json : les jetons Microsoft passent dans le Gestionnaire d'identifiants
    misty_core::auth::account::migrer_jetons();
    // le jeu rapide a son dossier « game » : ce qu'il avait écrit à la racine y est rangé
    let ranges = misty_core::systeme::paths::ranger_dossier_jeu();
    if ranges > 0 {
        misty_core::systeme::journal::info(&format!(
            "Dossier de données rangé : {ranges} élément(s) du jeu déplacé(s) dans game"
        ));
    }
    misty_core::social::presence::demarrer(&contexte);
    misty_core::social::reseau::demarrer(&contexte);
    // Mist ID : compte premium lié, réglages et profils synchronisés
    misty_core::auth::synchro::demarrer(&contexte);
    ui::skin::demarrer_synchro_tenue(&contexte);
    misty_core::media::musique::demarrer();
    loc::initialiser();
    discord::definir(discord::Statut::Launcher(discord::Page::Accueil));

    // Taille de l'interface choisie dans les paramètres (avant la création de la fenêtre)
    ui::echelle::preparer();

    // Dessin de l'interface : par le processeur (logiciel) sauf si le joueur a activé
    // l'accélération matérielle. Le rendu OpenGL charge le pilote graphique dans le launcher
    // (environ 150 Mo de plus pour la même image). SLINT_BACKEND garde la priorité.
    if std::env::var_os("SLINT_BACKEND").is_none()
        && !misty_core::systeme::reglages::lire().acceleration_gpu
    {
        if let Err(e) = slint::BackendSelector::new()
            .backend_name("winit".into())
            .renderer_name("software".into())
            .select()
        {
            misty_core::systeme::journal::erreur(&format!("Rendu logiciel indisponible : {e}"));
        }
    }

    let fenetre = MainWindow::new().expect("création de la fenêtre");
    let app = ui::App::new(fenetre, contexte.clone());
    APP.with(|a| *a.borrow_mut() = Some(app.clone()));
    ui::installer(&app);

    app.ui.show().expect("affichage de la fenêtre");
    preparer_fenetre(&app);

    let a = app.clone();
    ui::lancer(async move { ui::demarrer(a).await });

    // Outil de développement : MISTY_CAPTURE=<dossier> enregistre une image de chaque page puis quitte
    #[cfg(debug_assertions)]
    if let Ok(dossier) = std::env::var("MISTY_CAPTURE") {
        capture(&app, std::path::PathBuf::from(dossier));
    }

    // la fenêtre peut être cachée (zone de notification) sans que Mistly s'arrête
    slint::run_event_loop_until_quit().expect("boucle de l'interface");
    misty_core::systeme::journal::info("Fermeture de Misty");
    misty_core::social::presence::quitter(&contexte);
    misty_core::social::reseau::quitter(&contexte);

    discord::arreter();
    APP.with(|a| *a.borrow_mut() = None);
    runtime.shutdown_timeout(std::time::Duration::from_secs(1));
}

/// Capture de chaque page (fenêtre placée hors de l'écran).
#[cfg(debug_assertions)]
fn capture(app: &Rc<ui::App>, dossier: std::path::PathBuf) {
    use slint::winit_030::WinitWindowAccessor;
    app.ui.window().with_winit_window(|w| {
        w.set_outer_position(slint::winit_030::winit::dpi::PhysicalPosition::new(
            -6000, -6000,
        ))
    });
    let _ = std::fs::create_dir_all(&dossier);

    async fn attendre(ms: u64) {
        let (tx, rx) = futures::channel::oneshot::channel::<()>();
        slint::Timer::single_shot(std::time::Duration::from_millis(ms), move || {
            let _ = tx.send(());
        });
        let _ = rx.await;
    }
    let photo = |app: &ui::App, nom: &str, dossier: &std::path::Path| {
        // Windows réduit parfois la fenêtre posée hors de l'écran : la photo ferait 160 × 28
        app.ui
            .window()
            .with_winit_window(|w| w.set_minimized(false));
        if let Ok(b) = app.ui.window().take_snapshot() {
            if let Some(img) =
                image::RgbaImage::from_raw(b.width(), b.height(), b.as_bytes().to_vec())
            {
                let _ = img.save(dossier.join(format!("{nom}.png")));
            }
        }
    };

    let app = app.clone();
    ui::lancer(async move {
        // écran de chargement, pendant qu'il défile
        attendre(300).await;
        photo(&app, "00-chargement", &dossier);
        attendre(400).await;
        photo(&app, "00-chargement-2", &dossier);
        attendre(5300).await;
        photo(&app, "0-accueil", &dossier);
        // MISTY_CAPTURE_ACCUEIL : l'accueil, plusieurs images à la suite (pour voir ce qui bouge)
        if std::env::var("MISTY_CAPTURE_ACCUEIL").is_ok() {
            if app.ui.global::<DialogState>().get_visible() {
                app.ui.global::<DialogState>().invoke_cancel();
            }
            for (l, h) in [(1180.0, 720.0), (1536.0, 801.0), (1920.0, 1017.0)] {
                app.ui.window().set_size(slint::LogicalSize::new(l, h));
                attendre(1500).await;
                for i in 0..8 {
                    photo(&app, &format!("accueil-{l}-{i:02}"), &dossier);
                    attendre(70).await;
                }
            }
            let _ = slint::quit_event_loop();
            return;
        }
        // MISTY_CAPTURE_OPTIONS : seulement la fenêtre des options, en clair, en sombre et en fenêtre minimale
        if std::env::var("MISTY_CAPTURE_OPTIONS").is_ok() {
            if app.ui.global::<DialogState>().get_visible() {
                app.ui.global::<DialogState>().invoke_cancel();
            }
            let theme = app.ui.global::<Theme>();
            for (mode, taille, suffixe) in [
                (0, None, "clair"),
                (1, None, "sombre"),
                (0, Some((1040.0, 680.0)), "etroit"),
            ] {
                theme.set_mode(mode);
                if let Some((l, h)) = taille {
                    app.ui.window().set_size(slint::LogicalSize::new(l, h));
                }
                ui::settings::ouvrir(&app);
                for section in 0..9 {
                    app.ui.global::<SettingsState>().set_section(section);
                    attendre(900).await;
                    photo(&app, &format!("options-{section}-{suffixe}"), &dossier);
                }
                ui::settings::fermer(&app);
                attendre(600).await;
                photo(&app, &format!("accueil-{suffixe}"), &dossier);
                app.ui.global::<SkinState>().set_tab(1);
                attendre(2500).await;
                photo(&app, &format!("skin-{suffixe}"), &dossier);
                // survol : la tête puis le corps du personnage s'illuminent
                for (v, nom) in [(0.22f32, "tete"), (0.45, "corps")] {
                    app.ui.global::<SkinState>().invoke_hover(0.5, v);
                    attendre(700).await;
                    photo(&app, &format!("skin-survol-{nom}-{suffixe}"), &dossier);
                }
                app.ui.global::<SkinState>().invoke_hover(-1.0, -1.0);
                // la liste des capes, ouverte depuis son emplacement
                app.ui.global::<SkinState>().set_popup(0);
                attendre(900).await;
                photo(&app, &format!("skin-capes-{suffixe}"), &dossier);
                app.ui.global::<SkinState>().set_popup(-1);
                app.ui.global::<SkinState>().set_tab(0);
                // la galerie des captures
                let etat = app.ui.global::<AppState>();
                etat.set_nav(3);
                etat.set_page(3);
                attendre(1500).await;
                photo(&app, &format!("galerie-{suffixe}"), &dossier);
                etat.set_nav(0);
                etat.set_page(0);
            }
            // barre latérale avec des onglets masqués (sans rien enregistrer)
            let etat = app.ui.global::<AppState>();
            etat.set_nav_skin(false);
            etat.set_nav_galerie(false);
            etat.set_nav_dossier(false);
            etat.set_nav(4);
            attendre(900).await;
            photo(&app, "barre-masquee", &dossier);
            ui::settings::appliquer_barre(&app);
            let _ = slint::quit_event_loop();
            return;
        }
        // MISTY_CAPTURE_LANCEMENT : l'écran « Launching » aux étapes de Mistly Client et du pack
        if std::env::var("MISTY_CAPTURE_LANCEMENT").is_ok() {
            if app.ui.global::<DialogState>().get_visible() {
                app.ui.global::<DialogState>().invoke_cancel();
            }
            let accueil = app.ui.global::<HomeState>();
            accueil.set_card_label("MISTY CLIENT".into());
            accueil.set_card_version("1.21.11".into());
            accueil.set_step_client(true);
            accueil.set_step_optimisation(true);
            accueil.set_preparing_mods(true);
            accueil.set_progress(1.0);
            accueil.set_files_text("".into());
            for (etape, statut, client, pack, nom) in [
                (4, "Downloading… 3f2a", "", "", "l0-assets"),
                (5, "Downloading Mistly Client…", "", "", "l1-client"),
                (
                    6,
                    "Downloading the optimization mods…",
                    "1.0.42",
                    "",
                    "l2-optimisation",
                ),
                (7, "Launching…", "1.0.42", "7 mods", "l3-lancement"),
            ] {
                accueil.set_install_step(etape);
                accueil.set_status(statut.into());
                accueil.set_step_client_value(client.into());
                accueil.set_step_optimisation_value(pack.into());
                attendre(900).await;
                photo(&app, nom, &dossier);
            }
            slint::quit_event_loop().ok();
            return;
        }
        // MISTY_CAPTURE_RAPIDE : seulement le choix de version en fenêtre minimale et la console
        if std::env::var("MISTY_CAPTURE_RAPIDE").is_ok() {
            if app.ui.global::<DialogState>().get_visible() {
                app.ui.global::<DialogState>().invoke_cancel();
            }
            app.ui
                .window()
                .set_size(slint::LogicalSize::new(1040.0, 680.0));
            attendre(1000).await;
            let accueil = app.ui.global::<HomeState>();
            accueil.set_picker_tab(0);
            accueil.set_picker_open(true);
            attendre(2500).await;
            photo(&app, "r1-versions-etroit", &dossier);
            accueil.set_picker_misty(true);
            attendre(1200).await;
            photo(&app, "r1b-versions-misty", &dossier);
            accueil.set_picker_misty(false);
            accueil.set_picker_open(false);
            use misty_core::systeme::journal;
            let parties = [
                journal::nouvelle_partie("Minecraft 1.21.4 · fabric"),
                journal::nouvelle_partie("Survie · 1.20.1 forge"),
                journal::nouvelle_partie("Horizon nightly · Minecraft 26.3"),
                journal::nouvelle_partie("Minecraft 1.8.9 · vanilla"),
            ];
            for (t, n) in [
                ("[10:42:01] [main/INFO]: Loading Minecraft 1.21.4 with Fabric Loader 0.16.9", 0),
                ("[10:42:02] [main/WARN]: Mod 'sodium' uses a deprecated API", 1),
                ("[10:42:05] [Render thread/INFO]: Backend library: LWJGL version 3.3.3", 0),
                ("[10:42:07] [Render thread/ERROR]: Failed to load texture minecraft:textures/x.png", 2),
                ("java.io.FileNotFoundException: minecraft:textures/x.png", 2),
                ("	at net.minecraft.class_1060.method_4625(class_1060.java:85)", 2),
                ("[10:42:09] [Render thread/INFO]: Sound engine started", 0),
            ] {
                for p in parties {
                    journal::ajouter(p, t, n);
                }
            }
            ui::console::ouvrir(&app);
            attendre(1200).await;
            photo(&app, "r2-console", &dossier);
            app.ui.global::<Theme>().set_mode(1);
            attendre(800).await;
            photo(&app, "r2b-console-sombre", &dossier);
            app.ui.global::<Theme>().set_mode(0);
            journal::fin(parties[1], Some(1));
            journal::fin(parties[3], Some(0));
            attendre(800).await;
            photo(&app, "r3-console-plante", &dossier);
            app.ui.global::<ConsoleState>().set_filter(2);
            app.ui.global::<ConsoleState>().invoke_filter_changed();
            attendre(600).await;
            photo(&app, "r4-console-erreurs", &dossier);
            app.ui.global::<ConsoleState>().set_filter(0);
            app.ui.global::<ConsoleState>().invoke_filter_changed();
            app.ui.global::<ConsoleState>().set_focused(1);
            attendre(800).await;
            photo(&app, "r5-console-agrandie", &dossier);
            let _ = slint::quit_event_loop();
            return;
        }
        // MISTY_CAPTURE_SERVEURS : la page Serveurs (Tous, Sponsors) et la cape Shattered SMP
        if std::env::var("MISTY_CAPTURE_SERVEURS").is_ok() {
            if app.ui.global::<DialogState>().get_visible() {
                app.ui.global::<DialogState>().invoke_cancel();
            }
            let serveurs = app.ui.global::<ServersState>();
            app.ui.global::<AppState>().invoke_nav_clicked(10);
            attendre(7000).await;
            for (mode, (l, h), suffixe) in [
                (0, (1180.0, 720.0), "clair"),
                (1, (1180.0, 720.0), "sombre"),
                (1, (1920.0, 1017.0), "large"),
                (0, (1040.0, 680.0), "etroit"),
            ] {
                app.ui.global::<Theme>().set_mode(mode);
                app.ui.window().set_size(slint::LogicalSize::new(l, h));
                for (filtre, nom) in [(0, "tous"), (2, "sponsors")] {
                    serveurs.set_filter(filtre);
                    serveurs.invoke_filter_changed(filtre);
                    attendre(900).await;
                    photo(&app, &format!("serveurs-{nom}-{suffixe}"), &dossier);
                }
            }
            let st = app.ui.global::<SkinState>();
            app.ui.global::<AppState>().invoke_nav_clicked(0);
            st.set_tab(1);
            st.set_category(0);
            app.ui
                .window()
                .set_size(slint::LogicalSize::new(1180.0, 1000.0));
            attendre(2500).await;
            photo(&app, "cape-verrouillee", &dossier);
            st.set_misty_shattered(true);
            st.set_misty_equip(10);
            st.invoke_look_changed();
            attendre(2000).await;
            for i in 0..3 {
                photo(&app, &format!("cape-shattered-{i}"), &dossier);
                attendre(400).await;
            }
            let _ = slint::quit_event_loop();
            return;
        }
        // MISTY_CAPTURE_AMIS : profils et amis, en clair, en sombre et en fenêtre minimale
        if std::env::var("MISTY_CAPTURE_AMIS").is_ok() {
            if app.ui.global::<DialogState>().get_visible() {
                app.ui.global::<DialogState>().invoke_cancel();
            }
            for (mode, taille, suffixe) in [
                (0, None, "clair"),
                (1, None, "sombre"),
                (0, Some((1040.0, 680.0)), "etroit"),
            ] {
                app.ui.global::<Theme>().set_mode(mode);
                if let Some((l, h)) = taille {
                    app.ui.window().set_size(slint::LogicalSize::new(l, h));
                }
                app.ui.global::<AppState>().invoke_nav_clicked(1);
                attendre(1500).await;
                photo(&app, &format!("profils-{suffixe}"), &dossier);
                app.ui.global::<AppState>().invoke_nav_clicked(8);
                attendre(6000).await;
                photo(&app, &format!("amis-{suffixe}"), &dossier);
            }
            let _ = slint::quit_event_loop();
            return;
        }
        if std::env::var("MISTY_CAPTURE_SOMBRE").is_ok() {
            app.ui.global::<Theme>().set_mode(1);
        }
        app.ui.global::<SkinState>().set_tab(1);
        attendre(1500).await;
        photo(&app, "0b-skin", &dossier);
        // Studio : la cape Misty essayée
        app.ui.global::<SkinState>().set_misty_equip(1);
        app.ui.global::<SkinState>().invoke_look_changed();
        attendre(3000).await;
        photo(&app, "0c-skin-misty", &dossier);
        // la cape de l'équipe, animée : trois images à la suite
        app.ui.global::<SkinState>().set_misty_team(true);
        app.ui.global::<SkinState>().set_misty_equip(9);
        app.ui.global::<SkinState>().invoke_look_changed();
        attendre(2000).await;
        for i in 0..3 {
            photo(&app, &format!("0c1-skin-team-{i}"), &dossier);
            attendre(250).await;
        }
        app.ui.global::<SkinState>().set_misty_equip(1);
        app.ui.global::<SkinState>().invoke_look_changed();
        attendre(1000).await;
        // survol du personnage en 3D : la partie cliquable s'illumine et son nom s'affiche
        for (v, nom) in [(0.22f32, "0c2-survol-tete"), (0.45, "0c3-survol-corps")] {
            app.ui.global::<SkinState>().invoke_hover(0.5, v);
            attendre(900).await;
            photo(&app, nom, &dossier);
        }
        app.ui.global::<SkinState>().invoke_hover(-1.0, -1.0);
        // le pseudo survolé, puis la liste des tags à côté
        app.ui.global::<SkinState>().set_hover_slot(3);
        attendre(500).await;
        photo(&app, "0c4-survol-tag", &dossier);
        app.ui.global::<SkinState>().set_hover_slot(-1);
        app.ui.global::<SkinState>().set_popup(3);
        attendre(900).await;
        photo(&app, "0c5-tags", &dossier);
        app.ui.global::<SkinState>().set_popup(-1);
        // Studio en direct : vol (élytres) et accroupi
        for (anim, nom) in [(3, "0d-skin-vol"), (4, "0f-skin-accroupi")] {
            app.ui.global::<SkinState>().set_anim(anim);
            if anim == 3 {
                app.ui.global::<SkinState>().set_elytra(true);
                app.ui.global::<SkinState>().invoke_elytra_toggled();
            }
            attendre(2500).await;
            photo(&app, nom, &dossier);
        }
        // Cadrages de la caméra par catégorie (capes, chapeaux, compagnons, tags)
        {
            let st = app.ui.global::<SkinState>();
            st.set_anim(0);
            st.set_elytra(false);
            st.invoke_elytra_toggled();
            for (cat, nom) in [
                (0, "0j-cadre-capes"),
                (2, "0k-cadre-chapeaux"),
                (5, "0l-cadre-compagnons"),
                (7, "0m-cadre-tags"),
            ] {
                st.set_category(cat);
                st.set_focus(true);
                st.set_focus_count(st.get_focus_count() + 1);
                attendre(1800).await;
                photo(&app, nom, &dossier);
            }
            st.set_focus(false);
            // la grille des cosmétiques (capes, chapeaux), dans une fenêtre assez haute pour la voir
            let taille = app.ui.window().size();
            app.ui
                .window()
                .set_size(slint::LogicalSize::new(1180.0, 1180.0));
            for (cat, nom) in [(0, "0n-grille-capes"), (2, "0o-grille-chapeaux")] {
                st.set_category(cat);
                attendre(1500).await;
                photo(&app, nom, &dossier);
            }
            app.ui.window().set_size(taille);
            attendre(500).await;
        }
        // Fenêtre de choix de la version, puis des profils
        let accueil = app.ui.global::<HomeState>();
        accueil.set_picker_tab(0);
        accueil.set_picker_open(true);
        attendre(1500).await;
        photo(&app, "0g-versions", &dossier);
        accueil.set_picker_misty(true);
        attendre(1200).await;
        photo(&app, "0g1-versions-misty", &dossier);
        accueil.set_picker_misty(false);
        // filtre Fabric : seules les versions compatibles restent
        accueil.set_picker_loader(1);
        accueil.invoke_picker_changed();
        attendre(900).await;
        photo(&app, "0g2-versions-fabric", &dossier);
        accueil.set_picker_loader(0);
        accueil.invoke_picker_changed();
        accueil.set_picker_tab(1);
        attendre(900).await;
        photo(&app, "0h-profils", &dossier);
        // Horizon : son panneau (état lu sur le PC, sans rien lancer)
        accueil.set_picker_tab(0);
        accueil.set_picker_horizon(true);
        accueil.invoke_horizon_refresh();
        attendre(4000).await;
        photo(&app, "0i-horizon", &dossier);
        accueil.set_picker_horizon(false);
        accueil.set_picker_open(false);
        app.ui.global::<SkinState>().set_anim(0);
        app.ui.global::<SkinState>().set_elytra(false);
        app.ui.global::<SkinState>().invoke_elytra_toggled();
        app.ui.global::<SkinState>().set_misty_equip(0);
        app.ui.global::<SkinState>().invoke_look_changed();
        app.ui.global::<SkinState>().set_tab(0);
        let etat = app.ui.global::<AppState>();
        // Fenêtre des options : chaque catégorie, en thème clair puis sombre (sans rien enregistrer)
        let theme = app.ui.global::<Theme>();
        let mode_avant = theme.get_mode();
        for (mode, suffixe) in [(0, "clair"), (1, "sombre")] {
            theme.set_mode(mode);
            ui::settings::ouvrir(&app);
            for section in 0..9 {
                app.ui.global::<SettingsState>().set_section(section);
                attendre(900).await;
                photo(&app, &format!("2-options-{section}-{suffixe}"), &dossier);
            }
            ui::settings::fermer(&app);
            attendre(600).await;
            photo(&app, &format!("0-accueil-{suffixe}"), &dossier);
        }
        // MISTY_CAPTURE_SOMBRE : les autres pages aussi en thème sombre
        theme.set_mode(if std::env::var("MISTY_CAPTURE_SOMBRE").is_ok() {
            1
        } else {
            mode_avant
        });
        for (page, nom) in [
            (1, "1-profils"),
            (3, "3-galerie"),
            (8, "7-amis"),
            (10, "7b-serveurs"),
        ] {
            if page == 1 {
                ui::profiles::rafraichir(&app);
            }
            if page == 10 {
                ui::serveurs::ouvrir(&app);
            }
            if page == 3 {
                ui::galerie::ouvrir(&app);
            }
            etat.set_nav(page);
            etat.set_page(page);
            attendre(2500).await;
            photo(&app, nom, &dossier);
        }
        // Profils → Découvrir (filtres de version et de loader), fenêtres de modpack
        {
            etat.set_nav(1);
            etat.set_page(1);
            app.ui.global::<crate::ProfilesState>().invoke_modpacks();
            attendre(2500).await;
            photo(&app, "1b-decouvrir", &dossier);
            let pr = app.ui.global::<crate::ProfilesState>();
            pr.invoke_back();
            pr.set_pack_title("Fabulously Optimized".into());
            pr.set_pack_author("Installed: 6.4.0".into());
            pr.set_pack_update(true);
            pr.set_pack_loading(false);
            pr.set_pack_versions(ui::modele(vec![
                crate::PackVersion {
                    name: "6.5.0".into(),
                    mc: "1.21.4".into(),
                    loader: "Fabric".into(),
                    size: "12 MB".into(),
                    date: "2026-11-20".into(),
                    kind: "release".into(),
                    current: false,
                    misty: true,
                },
                crate::PackVersion {
                    name: "6.4.0".into(),
                    mc: "1.21.4".into(),
                    loader: "Fabric".into(),
                    size: "12 MB".into(),
                    date: "2026-10-02".into(),
                    kind: "release".into(),
                    current: true,
                    misty: true,
                },
            ]));
            pr.set_pack_version_index(0);
            pr.set_pack_installing(true);
            pr.set_pack_status("Downloading files… 42/118".into());
            pr.set_pack_progress(42.0 / 118.0);
            pr.set_pack_open(true);
            attendre(900).await;
            photo(&app, "1c-maj-modpack", &dossier);
            // états successifs pour les vidéos de présentation
            if std::env::var_os("MISTY_CAPTURE_ETATS").is_some() {
                for (k, f) in [0.08f32, 0.3, 0.55, 0.8, 1.0].iter().enumerate() {
                    let n = (118.0 * f).round() as i32;
                    pr.set_pack_status(format!("Downloading files… {n}/118").into());
                    pr.set_pack_progress(*f);
                    attendre(400).await;
                    photo(&app, &format!("1c-maj-modpack-{k}"), &dossier);
                }
            }
            pr.set_pack_open(false);
            pr.set_pack_installing(false);
            pr.set_manual_title("Waiting for Better Combat".into());
            pr.set_manual_items(ui::modele(vec![
                crate::ManualItem {
                    name: "Sodium Extra".into(),
                    status: 3,
                },
                crate::ManualItem {
                    name: "Better Combat".into(),
                    status: 2,
                },
                crate::ManualItem {
                    name: "Waystones".into(),
                    status: 1,
                },
                crate::ManualItem {
                    name: "Xaero's Minimap".into(),
                    status: 0,
                },
            ]));
            pr.set_manual_done(1);
            pr.set_manual_open(true);
            attendre(900).await;
            photo(&app, "1d-manuels", &dossier);
            if std::env::var_os("MISTY_CAPTURE_ETATS").is_some() {
                let etats = [[2, 1, 0, 0], [3, 2, 1, 0], [3, 3, 2, 1], [3, 3, 3, 3]];
                let noms = [
                    "Sodium Extra",
                    "Better Combat",
                    "Waystones",
                    "Xaero's Minimap",
                ];
                for (k, e) in etats.iter().enumerate() {
                    pr.set_manual_items(ui::modele(
                        noms.iter()
                            .zip(e)
                            .map(|(n, s)| crate::ManualItem {
                                name: (*n).into(),
                                status: *s,
                            })
                            .collect(),
                    ));
                    let fait = e.iter().filter(|s| **s == 3).count();
                    pr.set_manual_done(fait as i32);
                    let attendu = e.iter().position(|s| *s < 3);
                    pr.set_manual_title(
                        attendu
                            .map(|i| format!("Waiting for {}", noms[i]))
                            .unwrap_or_else(|| "All files are in place".into())
                            .into(),
                    );
                    attendre(400).await;
                    photo(&app, &format!("1d-manuels-{k}"), &dossier);
                }
            }
            pr.set_manual_open(false);
            ui::settings::ouvrir(&app);
            app.ui.global::<SettingsState>().set_section(6);
            app.ui.global::<SettingsState>().invoke_storage_show();
            attendre(3000).await;
            photo(&app, "2b-stockage", &dossier);
            ui::settings::fermer(&app);
        }
        if let Some(i) = misty_core::minecraft::instances::lister()
            .into_iter()
            .next()
        {
            ui::instance::ouvrir(&app, i);
            attendre(4000).await;
            photo(&app, "5-instance", &dossier);
            let st = app.ui.global::<InstanceState>();
            st.invoke_select(0);
            st.invoke_select(1);
            attendre(600).await;
            photo(&app, "5-instance-selection", &dossier);
            st.invoke_select_all(false);
            app.ui.global::<InstanceState>().set_tab(1);
            app.ui.global::<InstanceState>().invoke_tab_changed(1);
            attendre(5000).await;
            photo(&app, "6-decouvrir", &dossier);
        }
        // Fenêtre agrandie : la mise en page doit suivre
        app.ui.global::<AppState>().set_page(0);
        app.ui.global::<AppState>().set_nav(0);
        app.ui
            .window()
            .set_size(slint::LogicalSize::new(1600.0, 960.0));
        attendre(1500).await;
        photo(&app, "8-grand-accueil", &dossier);
        ui::settings::ouvrir(&app);
        attendre(900).await;
        photo(&app, "8-grand-options", &dossier);
        ui::settings::fermer(&app);
        // fond choisi dans la galerie : l'accueil le prend à la place de ses images
        let theme = app.ui.global::<Theme>();
        theme.set_fond_perso(
            slint::Image::load_from_path(std::path::Path::new(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/assets/scenes/fond-bedrock.jpg"
            )))
            .unwrap_or_default(),
        );
        theme.set_fond_perso_actif(true);
        attendre(900).await;
        photo(&app, "9a-fond-perso", &dossier);
        theme.set_fond_perso_actif(false);
        let _ = slint::quit_event_loop();
    });
}

/// Centre la fenêtre et demande à Windows 11 des coins arrondis (la fenêtre n'a pas de bordure).
fn preparer_fenetre(app: &ui::App) {
    use slint::winit_030::WinitWindowAccessor;
    app.ui.window().with_winit_window(|w| {
        if let Some(ecran) = w.current_monitor() {
            let (taille, pos) = (ecran.size(), ecran.position());
            let fenetre = w.outer_size();
            let x = pos.x + (taille.width as i32 - fenetre.width as i32) / 2;
            let y = pos.y + (taille.height as i32 - fenetre.height as i32) / 2;
            w.set_outer_position(slint::winit_030::winit::dpi::PhysicalPosition::new(x, y));
        }
        #[cfg(windows)]
        coins_arrondis(w);
        // ce que Windows relance quand on épingle la fenêtre : le lanceur fixe
        #[cfg(windows)]
        {
            use slint::winit_030::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
            if let Ok(h) = w.window_handle() {
                if let RawWindowHandle::Win32(h) = h.as_raw() {
                    misty_core::systeme::lanceur::marquer_fenetre(h.hwnd.get());
                }
            }
        }
    });
}

#[cfg(windows)]
fn coins_arrondis(w: &slint::winit_030::winit::window::Window) {
    use slint::winit_030::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    };
    let Ok(handle) = w.window_handle() else {
        return;
    };
    if let RawWindowHandle::Win32(h) = handle.as_raw() {
        let preference = DWMWCP_ROUND;
        // SAFETY : HWND valide (fenêtre affichée) et pointeur vers une valeur de 4 octets, comme l'exige l'API.
        unsafe {
            DwmSetWindowAttribute(
                h.hwnd.get() as _,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                &preference as *const _ as *const core::ffi::c_void,
                std::mem::size_of_val(&preference) as u32,
            );
        }
    }
}
