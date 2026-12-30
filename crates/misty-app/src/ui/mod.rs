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
//! Interface : relie les pages Slint (ui/*.slint) aux services.
//!
//! Principe :
//! - toute la logique d'interface tourne sur le thread de l'interface, dans des tâches `slint::spawn_local`
//!   (l'équivalent des `async void` du C#) ;
//! - le travail lourd (réseau, fichiers) part sur le runtime tokio avec `bg(...)`, et on attend le résultat ;
//! - chaque page a son module, avec son état dans un `RefCell`.

pub mod accueil;
pub mod amis;
pub mod arriere_plan;
pub mod avis;
pub mod browser;
pub mod changelog;
pub mod composants;
pub mod console;
pub mod couleur;
pub mod dialogs;
pub mod echelle;
pub mod galerie;
pub mod home;
pub mod images;
pub mod importer;
pub mod instance;
pub mod news;
pub mod nouveautes;
pub mod picker;
pub mod profiles;
pub mod serveurs;
pub mod settings;
pub mod skin;
pub mod studio;

use crate::*;
use misty_core::{
    social::discord, systeme::journal, systeme::loc, systeme::reglages, systeme::system_info,
    Progress,
};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::future::Future;
use std::rc::Rc;
use std::sync::Arc;

/// Pages (doivent correspondre à AppState.page dans state.slint).
pub mod page {
    pub const ACCUEIL: i32 = 0;
    pub const PROFILS: i32 = 1;
    pub const OPTIONS: i32 = 2;
    /// Galerie : les captures d'écran du jeu rapide et des profils
    pub const GALERIE: i32 = 3;
    pub const INSTANCE: i32 = 5;
    /// Onglet de la barre latérale (pas une page) : l'accueil, sur le studio du skin
    pub const SKIN: i32 = 7;
    /// Amis : la liste et qui joue avec Misty Client
    pub const AMIS: i32 = 8;
    /// Bouton de la barre du haut (pas une page) : les profils, sur l'explorateur de modpacks
    pub const DECOUVRIR: i32 = 9;
    /// Serveurs : sponsors, sélection de Mistly et autres serveurs
    pub const SERVEURS: i32 = 10;
    /// Pas une page : Serveurs, sur le filtre Composants (les launchers à ajouter à la barre du haut)
    pub const COMPOSANTS: i32 = 11;
}

/// L'application : la fenêtre, le contexte (dont le runtime) et l'état de chaque page.
pub struct App {
    pub ui: MainWindow,
    /// Contexte partagé avec misty-core (dossier de données, client HTTP, runtime)
    pub contexte: std::sync::Arc<misty_core::systeme::contexte::Contexte>,
    /// Runtime tokio du contexte, pour `bg(...)`
    pub rt: tokio::runtime::Handle,
    pub dialog: RefCell<Option<futures::channel::oneshot::Sender<Option<i32>>>>,
    pub images: images::Cache,
    pub home: RefCell<home::Etat>,
    pub profiles: RefCell<profiles::Etat>,
    pub instance: RefCell<instance::Etat>,
    pub browser: RefCell<browser::Etat>,
    pub settings: RefCell<settings::Etat>,
    pub amis: RefCell<amis::Etat>,
    pub serveurs: RefCell<serveurs::Etat>,
    pub importer: RefCell<importer::Etat>,
    pub skin: RefCell<skin::Etat>,
    /// Liens des news du carrousel de l'accueil (vide = notes de version du launcher)
    pub news_urls: RefCell<Vec<String>>,
}

/// Le résultat d'une tâche de fond. Si elle a planté, le plantage reste dans le journal (le
/// crochet de `journal::capturer_paniques` l'y a déjà écrit) et l'action qui l'attendait ne se
/// termine jamais : avant, le plantage repartait sur le fil de l'interface et fermait le launcher.
async fn resultat_de_fond<T>(r: Result<T, tokio::task::JoinError>) -> T {
    match r {
        Ok(v) => v,
        Err(e) => {
            journal::erreur(&format!("Background task stopped: {e}"));
            std::future::pending().await
        }
    }
}

impl App {
    pub fn new(
        ui: MainWindow,
        contexte: std::sync::Arc<misty_core::systeme::contexte::Contexte>,
    ) -> Rc<App> {
        let rt = contexte
            .runtime
            .clone()
            .expect("le contexte de l'application a un runtime");
        Rc::new(App {
            ui,
            contexte,
            rt,
            dialog: RefCell::new(None),
            images: images::Cache::default(),
            home: RefCell::default(),
            profiles: RefCell::default(),
            instance: RefCell::default(),
            browser: RefCell::default(),
            settings: RefCell::default(),
            amis: RefCell::default(),
            serveurs: RefCell::default(),
            importer: RefCell::default(),
            news_urls: RefCell::default(),
            skin: RefCell::default(),
        })
    }

    /// Lance un travail sur le runtime tokio et attend son résultat.
    pub fn bg<T, F>(&self, f: F) -> impl Future<Output = T>
    where
        F: Future<Output = T> + Send + 'static,
        T: Send + 'static,
    {
        let tache = self.rt.spawn(f);
        async move { resultat_de_fond(tache.await).await }
    }

    /// Lance un calcul bloquant (fichiers, images…) hors du thread de l'interface.
    pub fn bloquant<T, F>(&self, f: F) -> impl Future<Output = T>
    where
        F: FnOnce() -> T + Send + 'static,
        T: Send + 'static,
    {
        let tache = self.rt.spawn_blocking(f);
        async move { resultat_de_fond(tache.await).await }
    }

    /// Fonction de progression qui affiche le texte avec `afficher` (sur le thread de l'interface).
    pub fn progression(
        &self,
        afficher: impl Fn(&MainWindow, String) + Send + Sync + Clone + 'static,
    ) -> Progress {
        let faible = self.ui.as_weak();
        Arc::new(move |texte: String| {
            let afficher = afficher.clone();
            let _ = faible.upgrade_in_event_loop(move |ui| afficher(&ui, texte));
        })
    }
}

/// Lance une tâche asynchrone sur le thread de l'interface.
pub fn lancer(f: impl Future<Output = ()> + 'static) {
    let _ = slint::spawn_local(f);
}

/// Vec<String> → modèle Slint de textes.
pub fn modele_textes(textes: &[String]) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(
        textes.iter().map(SharedString::from).collect::<Vec<_>>(),
    ))
}

/// Vec<T> → modèle Slint.
pub fn modele<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(v))
}

/// Modifie une ligne d'un modèle (s'il a encore cette ligne).
pub fn maj_ligne<T: Clone + 'static>(m: &ModelRc<T>, i: usize, f: impl FnOnce(&mut T)) {
    if let Some(mut ligne) = m.row_data(i) {
        f(&mut ligne);
        m.set_row_data(i, ligne);
    }
}

// ───────────────────────── Démarrage ─────────────────────────

pub fn installer(app: &Rc<App>) {
    let ui = &app.ui;
    surveiller_interface();

    // Traductions
    ui.global::<Tr>().on_lookup(|cle| loc::t(&cle).into());
    ui.global::<Assets>().set_logo(images::logo_nuage());
    ui.global::<AppState>()
        .set_coins_carres(cfg!(not(any(windows, target_os = "macos"))));
    ui.global::<AppState>().set_linux(cfg!(not(windows)));
    // version sous la barre latérale : « v0.3.8 » puis « beta.3 » sur sa propre ligne (la barre est étroite)
    ui.global::<AppState>().set_version_text(
        format!("v{}", misty_core::systeme::app_info::VERSION)
            .replacen('-', "\n", 1)
            .into(),
    );

    {
        let etat = ui.global::<AppState>();
        etat.set_loading_logo(images::logo_chargement());
        etat.set_loading_detail(
            format!(
                "Launcher {} · {}",
                misty_core::systeme::app_info::VERSION,
                if cfg!(windows) {
                    "Windows x64"
                } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
                    "macOS (Apple silicon)"
                } else if cfg!(target_os = "macos") {
                    "macOS (Intel)"
                } else {
                    "Linux x64"
                }
            )
            .into(),
        );
        let instant = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(0);
        etat.set_loading_tip((instant % 4) as i32);
    }
    ui.global::<crate::Theme>()
        .set_bg_visibility(reglages::lire().fond_visible as i32);
    ui.global::<crate::Theme>()
        .set_opacite_menus(reglages::lire().opacite_menus as i32);
    ui.global::<crate::Theme>()
        .set_images_fond(reglages::lire().images_fond);
    images::coins_carres(reglages::lire().coins_carres);
    ui.global::<crate::Theme>()
        .set_carre(reglages::lire().coins_carres);
    // le fond choisi dans la galerie, lu hors du thread de l'interface
    if reglages::lire().fond_perso {
        let a = app.clone();
        lancer(async move {
            if let Some(img) = a.bloquant(misty_core::media::galerie::fond_perso).await {
                let theme = a.ui.global::<crate::Theme>();
                theme.set_fond_perso(slint::Image::from_rgba8(images::tampon(&img)));
                theme.set_fond_perso_actif(true);
            }
        });
    }

    // Fenêtre
    let a = app.clone();
    ui.global::<AppState>().on_drag(move || {
        fenetre(&a, |w| {
            let _ = w.drag_window();
        });
        // Linux : le gestionnaire de fenêtres prend la souris pendant le déplacement, et Slint ne
        // reçoit jamais le relâchement du bouton. La barre resterait « appuyée » : elle prendrait
        // tous les clics (curseur de déplacement partout, boutons inutilisables). On le lui donne
        // nous-mêmes, au tour suivant de la boucle (pas pendant l'appui en cours de traitement).
        #[cfg(not(windows))]
        {
            let a = a.clone();
            slint::Timer::single_shot(std::time::Duration::ZERO, move || {
                let _ = a.ui.window().dispatch_event_with_result(
                    slint::platform::WindowEvent::PointerReleased {
                        position: slint::LogicalPosition::new(1.0, 1.0),
                        button: slint::platform::PointerEventButton::Left,
                    },
                );
            });
        }
    });
    let a = app.clone();
    ui.global::<AppState>()
        .on_minimize(move || fenetre(&a, |w| w.set_minimized(true)));
    let a = app.clone();
    ui.global::<AppState>().on_toggle_maximize(move || {
        fenetre(&a, |w| w.set_maximized(!w.is_maximized()));
        suivre_agrandissement(&a);
    });
    // La fenêtre peut aussi être agrandie ou restaurée par Windows (Win+flèches, glisser en haut de l’écran) :
    // on suit son état pour arrondir ou non les coins.
    let a = Rc::downgrade(app);
    let passages = std::cell::Cell::new(0u32);
    let minuterie = slint::Timer::default();
    minuterie.start(
        slint::TimerMode::Repeated,
        std::time::Duration::from_millis(300),
        move || {
            if let Some(a) = a.upgrade() {
                suivre_agrandissement(&a);
                suivre_decor(&a);
                maj_discord(&a, false);
                // thème « Comme Windows » : suit Windows quand on le change pendant que Misty est
                // ouvert. Lu dans le registre : toutes les 3 secondes, pas à chaque passage.
                passages.set(passages.get().wrapping_add(1));
                if passages.get().is_multiple_of(10) {
                    let sombre = system_info::windows_sombre();
                    let theme = a.ui.global::<crate::Theme>();
                    if theme.get_system_dark() != sombre {
                        theme.set_system_dark(sombre);
                    }
                }
            }
        },
    );
    std::mem::forget(minuterie);

    // Apparence enregistrée
    let theme = ui.global::<crate::Theme>();
    theme.set_system_dark(system_info::windows_sombre());
    theme.set_mode(reglages::lire().theme);
    couleur::appliquer_au_demarrage(app);
    theme.set_blur(reglages::lire().flou);
    appliquer_saison(app);
    // fermer : dans la zone de notification si le réglage le permet (Windows), sinon quitter
    let a = app.clone();
    ui.global::<AppState>()
        .on_close(move || arriere_plan::fermer(&a));
    let a = app.clone();
    ui.window().on_close_requested(move || {
        arriere_plan::fermer(&a);
        slint::CloseRequestResponse::KeepWindowShown
    });
    // le dossier du jeu que lance JOUER : celui du profil choisi, sinon le dossier principal
    let a = app.clone();
    ui.global::<AppState>()
        .on_open_data_folder(move || system_info::ouvrir_dossier(&home::dossier_jeu(&a)));
    ui.global::<AppState>()
        .on_open_discord(|| system_info::ouvrir(misty_core::systeme::app_info::DISCORD_INVITE));
    let a = app.clone();
    ui.global::<AppState>()
        .on_nav_clicked(move |i| nav_clicked(&a, i));

    dialogs::installer(app);
    installer_debug(app);
    accueil::installer(app);
    // avant l'accueil, qui rouvre le dernier composant affiché
    composants::installer(app);
    home::installer(app);
    profiles::installer(app);
    instance::installer(app);
    browser::installer(app);
    settings::installer(app);
    galerie::installer(app);
    avis::installer(app);
    nouveautes::installer(app);
    amis::installer(app);
    skin::installer(app);
    studio::installer(app);
    news::installer(app);
    console::installer(app);
    serveurs::installer(app);
    importer::installer(app);

    // captures d'écran de développement : MISTY_CAPTURE_PAGE=<numéro de `page`> ouvre cette page
    if cfg!(debug_assertions) {
        if let Some(n) = std::env::var("MISTY_CAPTURE_PAGE")
            .ok()
            .and_then(|v| v.parse::<i32>().ok())
        {
            let a = app.clone();
            slint::Timer::single_shot(std::time::Duration::from_secs(2), move || {
                // 99 : la console (pas un onglet)
                if n == 97 {
                    // l'écran « Launching », à 62 % des bibliothèques
                    let h = a.ui.global::<crate::HomeState>();
                    h.set_card_label("Minecraft 26.3".into());
                    h.set_card_version("26.3".into());
                    h.set_status("Downloading game files…".into());
                    h.set_install_step(3);
                    h.set_files_text("412 / 660 files · 18.0 MB/s".into());
                    h.set_progress(0.62);
                } else if n == 92 {
                    // l'accueil du premier composant (ajouté s'il ne l'est pas)
                    if misty_core::systeme::composants::ajoutes().is_empty() {
                        a.ui.global::<crate::ComposantsState>()
                            .invoke_toggle(misty_core::systeme::composants::CATALOGUE[0].id.into());
                    }
                    a.ui.global::<crate::HomeState>().invoke_edition_selected(4);
                } else if n == 93 {
                    // la fenêtre d'import, avec les modpacks des autres launchers de ce PC
                    a.ui.global::<crate::ProfilesState>()
                        .invoke_import_modpack();
                } else if n == 94 {
                    // le choix de version, onglet Snapshots : un seul groupe, ses versions au milieu
                    let h = a.ui.global::<crate::HomeState>();
                    h.set_edition(1);
                    h.set_picker_misty(false);
                    h.set_picker_horizon(false);
                    h.set_picker_release(false);
                    h.set_picker_snapshot(true);
                    h.set_picker_groups(modele(vec![crate::VersionGroup {
                        key: "snapshot".into(),
                        title: "Snapshots".into(),
                        name: "Test versions".into(),
                        art: picker::illustration(&picker::cle_groupe("26.3", 0)),
                        count: "767 versions".into(),
                        years: "2012 – 2026".into(),
                    }]));
                    h.set_picker_group(0);
                    let ids = [
                        "26.4.1-rc-1",
                        "26.4-rc-2",
                        "26.4-rc-1",
                        "26.4-pre-3",
                        "26.4-pre-2",
                        "26.4-pre-1",
                        "26.4-snapshot-6",
                        "26.4-snapshot-5",
                        "26.4-snapshot-4",
                        "26.4-snapshot-3",
                        "26.4-snapshot-2",
                        "26.4-snapshot-1",
                        "26.3-rc-1",
                        "26.3-pre-2",
                        "26.3-pre-1",
                        "25w46a",
                        "25w45a",
                        "25w44a",
                        "25w43a",
                        "25w42a",
                        "25w41a",
                    ];
                    let sous: Vec<crate::VersionItem> = ids
                        .iter()
                        .map(|i| crate::VersionItem {
                            id: (*i).into(),
                            kind: 1,
                        })
                        .collect();
                    h.set_picker_sub(modele(sous));
                    h.set_picker_open(true);
                } else if n == 95 {
                    // la fenêtre d'avis, 4 étoiles
                    let s = a.ui.global::<crate::AvisState>();
                    s.set_rating(4);
                    s.set_text(
                        "Love the new wardrobe! Would be great to have modpack folders.".into(),
                    );
                    s.set_visible(true);
                } else if n == 96 {
                    // un plantage reconnu (mods incompatibles), avec Mistly Client
                    let lignes: Vec<String> = [
                        "[12:00:00] [main/ERROR]: Incompatible mods found!",
                        "\t - Mod 'Sodium Extra' (sodium-extra) 0.5.4 requires any version of fabric-api, which is missing!",
                        "\t - Install fabric-api, any version.",
                    ]
                    .iter()
                    .map(|l| l.to_string())
                    .collect();
                    let d = misty_core::systeme::diagnostic::analyser(&lignes);
                    console::signaler_plantage(
                        &a,
                        d,
                        console::ContextePlantage {
                            sans_misty: true,
                            misty: true,
                            version: "26.1".into(),
                            pack: true,
                            version_proposee: Some("26.1.2".into()),
                            ..Default::default()
                        },
                    );
                } else if n == 98 {
                    // le choix de version (Java)
                    let h = a.ui.global::<crate::HomeState>();
                    h.set_edition(1);
                    h.set_picker_misty(false);
                    h.set_picker_horizon(false);
                    let groupes: Vec<crate::VersionGroup> = [
                        ("26.3", "Mist and Moonlight", "4 versions", "2026"),
                        ("1.21", "Tricky Trials", "12 versions", "2024 – 2025"),
                        ("1.20", "Trails & Tales", "7 versions", "2023"),
                    ]
                    .iter()
                    .map(|(t, n, c, y)| crate::VersionGroup {
                        key: (*t).into(),
                        title: (*t).into(),
                        name: (*n).into(),
                        art: picker::illustration(&picker::cle_groupe(t, 0)),
                        count: (*c).into(),
                        years: (*y).into(),
                    })
                    .collect();
                    h.set_picker_groups(modele(groupes));
                    h.set_picker_open(true);
                } else if n == 99 {
                    // une partie de démonstration, pour voir les lignes
                    use misty_core::systeme::journal;
                    let id = journal::nouvelle_partie("Minecraft 26.3");
                    for (t, n) in [
                        ("[08:41:02] [main/INFO]: [Mistly] Launching Minecraft 26.3 (Java 25, 4 GB)", 3),
                        ("[08:41:03] [main/INFO]: Loading Minecraft 26.3 with Fabric Loader", 0),
                        ("[08:41:06] [Render thread/WARN]: Missing sound for event: minecraft:item.goat_horn.play", 1),
                        ("[08:41:14] [Render thread/ERROR]: Failed to load texture: mistly:textures/hat/cloudly_glow.png", 2),
                        ("[08:41:15] [Render thread/INFO]: [CHAT] Cloudy joined the game", 0),
                    ] {
                        journal::ajouter(id, t, n);
                    }
                    a.ui.global::<crate::ConsoleState>().set_open(true);
                } else {
                    nav_clicked(&a, n);
                    // une demande d'ami de démonstration
                    if n == page::AMIS {
                        let demandes: Vec<crate::FriendRequest> =
                            [("Cloudy", true), ("Notch", false)]
                                .iter()
                                .map(|(nom, recue)| crate::FriendRequest {
                                    uuid: (*nom).into(),
                                    name: (*nom).into(),
                                    head: Default::default(),
                                    has_head: false,
                                    incoming: *recue,
                                    staff: false,
                                })
                                .collect();
                        let b = a.clone();
                        slint::Timer::single_shot(std::time::Duration::from_secs(3), move || {
                            b.ui.global::<crate::FriendsState>()
                                .set_requests(modele(demandes));
                        });
                    }
                }
            });
        }
    }
}

thread_local! {
    /// Saison forcée depuis le menu de debug (Ctrl+Shift+F12), jusqu'à la fermeture de Mistly.
    static SAISON_FORCEE: std::cell::Cell<Option<i32>> = const { std::cell::Cell::new(None) };
}

/// Menu de debug : forcer une saison (0 aucune, 1 Halloween, 2 Noël, 3 Pâques, 4 Nouvel An) ou
/// revenir à la date (-1).
fn installer_debug(app: &Rc<App>) {
    let d = app.ui.global::<crate::DebugState>();
    d.set_saison_du_jour(reglages::saison_du_jour());
    let a = app.clone();
    d.on_choisir_saison(move |v| {
        SAISON_FORCEE.with(|c| c.set((0..=4).contains(&v).then_some(v)));
        a.ui.global::<crate::DebugState>()
            .set_saison(if (0..=4).contains(&v) { v } else { -1 });
        appliquer_saison(&a);
    });
    let a = app.clone();
    d.on_rejouer_intro(move || accueil::rejouer(&a));
    // Ctrl+Shift+F12, lu sur la fenêtre : marche quel que soit l'élément qui a le focus.
    // Seulement dans un build de développement : les joueurs des releases ne l'ont pas.
    if !misty_core::systeme::app_info::build_de_dev() {
        return;
    }
    use slint::winit_030::winit::event::{ElementState, WindowEvent};
    use slint::winit_030::winit::keyboard::{Key, ModifiersState, NamedKey};
    use slint::winit_030::{EventResult, WinitWindowAccessor};
    let faible = app.ui.as_weak();
    let mut touches = ModifiersState::empty();
    app.ui
        .window()
        .on_winit_window_event(move |_, evenement| match evenement {
            WindowEvent::ModifiersChanged(m) => {
                touches = m.state();
                EventResult::Propagate
            }
            WindowEvent::KeyboardInput { event, .. }
                if event.logical_key == Key::Named(NamedKey::F12)
                    && touches.control_key()
                    && touches.shift_key() =>
            {
                if event.state == ElementState::Pressed && !event.repeat {
                    if let Some(ui) = faible.upgrade() {
                        let d = ui.global::<crate::DebugState>();
                        d.set_visible(!d.get_visible());
                    }
                }
                EventResult::PreventDefault
            }
            _ => EventResult::Propagate,
        });
}

/// Thème de saison (Halloween, Noël, Pâques, Nouvel An) si on est à ±3 jours de la fête et que l'option est active,
/// sauf si le menu de debug en force une. En développement, MISTY_EVENT=1 ou 2 en force une aussi.
pub fn appliquer_saison(app: &App) {
    if let Some(forcee) = SAISON_FORCEE.with(|c| c.get()) {
        app.ui.global::<crate::Theme>().set_event(forcee);
        return;
    }
    #[cfg_attr(not(debug_assertions), allow(unused_mut))]
    let mut saison = if reglages::lire().saison {
        reglages::saison_du_jour()
    } else {
        0
    };
    #[cfg(debug_assertions)]
    if let Ok(force) = std::env::var("MISTY_EVENT") {
        saison = force.trim().parse().unwrap_or(saison);
    }
    app.ui.global::<crate::Theme>().set_event(saison);
}

thread_local! {
    /// Dernière page envoyée à Discord (on n'envoie qu'un changement)
    static PAGE_DISCORD: std::cell::Cell<Option<discord::Page>> = const { std::cell::Cell::new(None) };
}

/// Statut Discord de la page affichée (accueil, skin, profils, notes, packs, éditeur, options).
/// Rien n'est envoyé pendant une partie : le statut « en jeu » reste. `force` : renvoyer même sans changement.
pub fn maj_discord(app: &App, force: bool) {
    let page = if app.ui.global::<SettingsState>().get_open() {
        discord::Page::Options
    } else {
        match app.ui.global::<AppState>().get_page() {
            page::ACCUEIL if app.ui.global::<SkinState>().get_tab() == 1 => discord::Page::Skin,
            page::SKIN => discord::Page::Skin,
            page::ACCUEIL => discord::Page::Accueil,
            // Découvrir s'affiche dans la page des profils (onglet Découvrir de la barre)
            page::PROFILS if app.ui.global::<AppState>().get_nav() == page::DECOUVRIR => {
                discord::Page::Decouvrir
            }
            page::PROFILS | page::INSTANCE => discord::Page::Profils,
            page::GALERIE => discord::Page::Galerie,
            page::AMIS => discord::Page::Amis,
            page::SERVEURS => discord::Page::Serveurs,
            _ => discord::Page::Accueil,
        }
    };
    // les amis voient la page ouverte, même pendant une partie (le site préfère alors « en jeu »)
    misty_core::social::reseau::definir_page(page);
    if app.home.borrow().jeux_en_cours > 0 {
        PAGE_DISCORD.with(|p| p.set(None));
        return;
    }
    if force || PAGE_DISCORD.with(|p| p.get()) != Some(page) {
        PAGE_DISCORD.with(|p| p.set(Some(page)));
        discord::definir(discord::Statut::Launcher(page));
    }
}

/// Surveille la boucle de l'interface : un fil lui envoie un signe toutes les 500 ms. Si elle ne
/// répond pas pendant plus de 2 secondes (la fenêtre est figée, Windows dira bientôt « ne répond
/// pas »), le journal le note, avec la durée du blocage quand elle reprend : de quoi retrouver ce
/// qui fige le launcher.
fn surveiller_interface() {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Arc;
    use std::time::{Duration, Instant};
    let debut = Instant::now();
    let vu = Arc::new(AtomicU64::new(0));
    let _ = std::thread::Builder::new()
        .name("surveillance".into())
        .spawn(move || {
            let mut bloquee_depuis: Option<u64> = None;
            loop {
                std::thread::sleep(Duration::from_millis(500));
                let maintenant = debut.elapsed().as_millis() as u64;
                let v = vu.clone();
                if slint::invoke_from_event_loop(move || {
                    v.store(debut.elapsed().as_millis() as u64, Ordering::SeqCst);
                })
                .is_err()
                {
                    return; // boucle de l'interface arrêtée : Mistly se ferme
                }
                let dernier = vu.load(Ordering::SeqCst);
                let silence = maintenant.saturating_sub(dernier);
                match bloquee_depuis {
                    None if dernier > 0 && silence > 2000 => {
                        bloquee_depuis = Some(dernier);
                        journal::info(&format!(
                            "Interface figée depuis {} s{}",
                            silence / 1000,
                            if journal::partie_en_cours() {
                                " (une partie tourne)"
                            } else {
                                ""
                            }
                        ));
                    }
                    Some(depuis) if dernier > depuis => {
                        journal::info(&format!(
                            "Interface de nouveau fluide après {} ms figée",
                            dernier.saturating_sub(depuis)
                        ));
                        bloquee_depuis = None;
                    }
                    _ => {}
                }
            }
        });
}

/// Met à jour l’indicateur « fenêtre agrandie » (coins carrés, icône du bouton).
fn suivre_agrandissement(app: &App) {
    let mut agrandie = false;
    fenetre(app, |w| agrandie = w.is_maximized());
    let etat = app.ui.global::<AppState>();
    if etat.get_maximized() != agrandie {
        etat.set_maximized(agrandie);
    }
}

/// Le décor (paysage, brume) ne bouge que quand on regarde le launcher : fenêtre au premier plan
/// et pas réduite (même pendant une partie : si on est sur le launcher, on ne joue pas ; avant,
/// le personnage du vestiaire restait figé dès qu'une partie tournait). Sinon il s'arrête, et la fenêtre n'est plus redessinée
/// à chaque image (le jeu garde le processeur et la carte graphique). Pas pendant les captures
/// d'écran de développement (fenêtre hors de l'écran, jamais au premier plan).
fn suivre_decor(app: &App) {
    let capture = cfg!(debug_assertions) && std::env::var_os("MISTY_CAPTURE").is_some();
    let mut regarde = true;
    fenetre(app, |w| regarde = au_premier_plan(w));
    let en_jeu = journal::partie_en_cours();
    let anime = capture || regarde;
    let etat = app.ui.global::<AppState>();
    if etat.get_anime() != anime {
        etat.set_anime(anime);
    }
    // Une partie tourne et on ne regarde pas le launcher : il passe en mode éco (le processeur
    // reste au jeu). Il en sort dès qu'on revient dessus, ou quand la partie se termine.
    system_info::mode_eco(en_jeu && !regarde);
    // Une partie vient de démarrer : le launcher rend sa mémoire inutilisée à Windows
    if EN_JEU.with(|j| j.replace(en_jeu)) != en_jeu && en_jeu {
        system_info::liberer_memoire();
    }
    // Réduit, dans la zone de notification ou derrière une autre fenêtre depuis 20 secondes :
    // il rend aussi sa mémoire inutilisée (une fois, jusqu'à ce qu'on revienne dessus)
    ARRIERE_PLAN.with(|depuis| match (regarde, depuis.get()) {
        // regardé : ses pages reprennent la priorité normale (sans effet si elles l'ont déjà)
        (true, _) => {
            depuis.set(None);
            system_info::memoire_normale();
        }
        (false, None) => depuis.set(Some((std::time::Instant::now(), false))),
        (false, Some((quand, false))) if quand.elapsed() >= std::time::Duration::from_secs(20) => {
            system_info::liberer_memoire();
            depuis.set(Some((quand, true)));
        }
        _ => {}
    });
}

/// La fenêtre est celle qu'on regarde : au premier plan et pas réduite. Sous Windows, on demande
/// à Windows quelle fenêtre est au premier plan : après une mise en veille ou un verrouillage de
/// session, winit peut ne jamais renvoyer « focus retrouvé », et le launcher se croyait alors en
/// arrière-plan pour de bon (studio de la garde-robe figé, décor arrêté) jusqu'au redémarrage.
fn au_premier_plan(w: &slint::winit_030::winit::window::Window) -> bool {
    if w.is_minimized().unwrap_or(false) {
        return false;
    }
    #[cfg(windows)]
    {
        use slint::winit_030::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
        if let Ok(h) = w.window_handle() {
            if let RawWindowHandle::Win32(h) = h.as_raw() {
                // SAFETY : GetForegroundWindow ne prend rien et rend un HWND (ou nul)
                let devant = unsafe { GetForegroundWindow() };
                return devant as isize == h.hwnd.get();
            }
        }
    }
    w.has_focus()
}

thread_local! {
    /// Une partie tournait au dernier passage de `suivre_decor`
    static EN_JEU: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Depuis quand le launcher n'est plus regardé, et s'il a déjà rendu sa mémoire
    static ARRIERE_PLAN: std::cell::Cell<Option<(std::time::Instant, bool)>> = const { std::cell::Cell::new(None) };
}

/// Accès à la fenêtre winit (déplacement, réduction).
fn fenetre(app: &App, f: impl FnOnce(&slint::winit_030::winit::window::Window)) {
    use slint::winit_030::WinitWindowAccessor;
    app.ui.window().with_winit_window(f);
}

/// Étape du démarrage sur l'écran de chargement : la barre avance jusqu'à `avance` (0 à 1).
pub(crate) fn etape_chargement(app: &App, avance: f32, cle: &str) {
    let etat = app.ui.global::<AppState>();
    etat.set_loading_progress(avance);
    etat.set_loading_step(loc::t(cle).into());
}

/// Démarrage (après l'affichage de la fenêtre) : migration, réglages, accueil. La recherche de
/// mise à jour (réseau) se fait une fois le launcher prêt : elle ne retient plus l'écran de
/// chargement.
pub async fn demarrer(app: Rc<App>) {
    let debut = std::time::Instant::now();
    etape_chargement(&app, 0.08, "Charg_Etape_Fichiers");
    // Ancien dossier C:\TEXT
    match app
        .bloquant(misty_core::systeme::update::migrer_ancien_dossier)
        .await
    {
        Ok(true) => {
            dialogs::info(
                &app,
                &loc::t("Demarrage_Migre"),
                &loc::t("Demarrage_Migre_Texte"),
            )
            .await
        }
        Ok(false) => {}
        Err(e) => {
            dialogs::erreur(
                &app,
                &loc::t("Demarrage_MigrationImpossible"),
                &loc::tf("Demarrage_MigrationImpossible_Texte", &[&e]),
            )
            .await
        }
    }

    reglages::initialiser();
    etape_chargement(&app, 0.3, "Charg_Etape_Comptes");
    // aucun compte par défaut : le « Mistly » des anciennes versions part (une seule fois), et le
    // choix du compte est proposé s'il n'en reste aucun
    let a_retirer = !reglages::lire().pseudo_defaut_retire;
    let retire = misty_core::social::pseudos::initialiser(a_retirer);
    if a_retirer {
        let reste = !misty_core::social::pseudos::lire().is_empty()
            || !misty_core::auth::account::comptes().is_empty();
        reglages::modifier(|r| r.oublier_pseudo_defaut(retire, reste));
    }
    news::charger(&app);

    // fin d'une mise à jour automatique (nettoyage de l'ancienne version)
    let vient_de_maj = match app.bg(misty_core::systeme::update::finaliser()).await {
        Ok(fini) => fini,
        Err(e) => {
            dialogs::erreur(
                &app,
                &loc::t("Maj_Nettoyage"),
                &loc::tf("Maj_Nettoyage_Texte", &[&e]),
            )
            .await;
            false
        }
    };
    let precedente = nouveautes::version_precedente(vient_de_maj);
    // mise à jour automatique pendant le chargement (pas au premier lancement, ni juste après une
    // mise à jour, ni dans une build de développement) : si elle s'installe, le launcher redémarre
    // sur la nouvelle version
    if !cfg!(debug_assertions)
        && !vient_de_maj
        && reglages::lire().maj_auto
        && reglages::lire().accueil_termine()
    {
        etape_chargement(&app, 0.2, "Charg_Etape_Maj");
        let verif = app
            .bg(async {
                tokio::time::timeout(
                    std::time::Duration::from_secs(6),
                    misty_core::systeme::update::verifier(),
                )
                .await
            })
            .await;
        if let Ok(Ok(Some(release))) = verif {
            journal::info(&format!(
                "Démarrage : mise à jour automatique vers {}",
                release.version
            ));
            installer_mise_a_jour(&app, release).await;
            // échec : le launcher continue de démarrer normalement (l'erreur est affichée)
        }
    }
    // lanceur fixe, et raccourcis (épingles de la barre des tâches comprises) redirigés vers lui
    std::thread::spawn(|| {
        misty_core::systeme::lanceur::installer(false);
        misty_core::systeme::lanceur::rediriger_raccourcis();
    });

    home::initialiser(&app).await;
    app.ui.global::<AppState>().set_ready(true);
    journal::info(&format!(
        "Démarrage : prêt en {} ms",
        debut.elapsed().as_millis()
    ));

    // après une mise à jour : quoi de neuf (pas par-dessus le parcours du premier lancement)
    if let Some(avant) = precedente {
        if !app.ui.global::<BienvenueState>().get_visible() && reglages::lire().nouveautes_demarrage
        {
            nouveautes::afficher(&app, avant.as_deref());
        }
    }
    // l'avis du joueur, une fois les patch notes fermées
    avis::proposer(&app, app.ui.global::<BienvenueState>().get_visible());
    // la recherche de mise à jour, en fond
    let a = app.clone();
    lancer(async move { verifier_mise_a_jour(&a, false).await });

    // télémétrie : on demande une fois, puis l'interrupteur des options décide
    // (au premier lancement, c'est la dernière étape de l'accueil qui pose la question)
    if !misty_core::systeme::telemetry::demandee()
        && !app.ui.global::<BienvenueState>().get_visible()
    {
        let oui = dialogs::confirmer(
            &app,
            &loc::t("Telemetrie_Question"),
            &loc::t("Telemetrie_Question_Texte"),
            Some(&loc::t("Telemetrie_Accepter")),
            Some(&loc::t("Telemetrie_Refuser")),
            false,
        )
        .await;
        misty_core::systeme::telemetry::activer(oui);
    }
    misty_core::systeme::telemetry::evenement(
        "launcher_start",
        serde_json::json!({ "theme": reglages::lire().theme, "profiles": misty_core::minecraft::instances::lister().len() }),
    );
}

/// `manuel` : lancé depuis les options (on affiche aussi « à jour » et les erreurs).
async fn verifier_mise_a_jour(app: &Rc<App>, manuel: bool) {
    // « Mettre en pause les téléchargements pendant une partie » : pas de téléchargement en fond
    // pendant que le jeu tourne (la vérification manuelle reste possible)
    if !manuel && reglages::lire().pause_telechargements && journal::partie_en_cours() {
        return;
    }
    if manuel {
        app.ui.global::<SettingsState>().set_checking_update(true);
    }
    let resultat = app.bg(misty_core::systeme::update::verifier()).await;
    if manuel {
        app.ui.global::<SettingsState>().set_checking_update(false);
    }
    let release = match resultat {
        Ok(Some(r)) => r,
        Ok(None) => {
            if manuel {
                dialogs::info(
                    app,
                    &loc::t("Maj_AJour"),
                    &loc::tf(
                        "Maj_AJour_Texte",
                        &[&misty_core::systeme::app_info::VERSION],
                    ),
                )
                .await;
            }
            return;
        }
        Err(e) => {
            if manuel {
                dialogs::erreur(app, &loc::t("Maj_VerifImpossible"), &e.to_string()).await;
            }
            return;
        }
    };
    let installer = dialogs::confirmer(
        app,
        &loc::t("Maj_Disponible"),
        &if release.dev {
            format!(
                "{}\n\n{}",
                loc::tf(
                    "Maj_Disponible_Texte",
                    &[&release.version, &misty_core::systeme::app_info::VERSION]
                ),
                loc::t("Maj_Dev_Texte")
            )
        } else if release.prerelease {
            format!(
                "{}\n\n{}",
                loc::tf(
                    "Maj_Disponible_Texte",
                    &[&release.version, &misty_core::systeme::app_info::VERSION]
                ),
                loc::t("Maj_PreRelease_Texte")
            )
        } else {
            loc::tf(
                "Maj_Disponible_Texte",
                &[&release.version, &misty_core::systeme::app_info::VERSION],
            )
        },
        Some(&loc::t("Maj_Installer")),
        Some(&loc::t("Commun_PlusTard")),
        false,
    )
    .await;
    if !installer {
        return;
    }
    installer_mise_a_jour(app, release).await;
}

/// Télécharge et installe la mise à jour (fenêtre de progression), puis relance le launcher.
async fn installer_mise_a_jour(app: &Rc<App>, release: misty_core::systeme::update::ReleaseInfo) {
    {
        let st = app.ui.global::<AppState>();
        st.set_update_title(loc::tf("Maj_EnCours", &[&release.version]).into());
        st.set_update_status(loc::t("Maj_Connexion").into());
        st.set_update_progress(-1.0);
        st.set_updating(true);
    }
    let faible = app.ui.as_weak();
    // au plus un rafraîchissement par point de pourcentage (le flux arrive par petits morceaux)
    let dernier = std::sync::Arc::new(std::sync::atomic::AtomicI64::new(-2));
    let avancement = move |etape: misty_core::systeme::update::Etape| {
        use misty_core::systeme::update::Etape;
        let (progres, texte) = match etape {
            Etape::Telechargement { recu, total, site } => {
                let mo = |o: u64| format!("{:.1}", o as f64 / 1_048_576.0);
                let source = loc::t(if site {
                    "Maj_Source_Site"
                } else {
                    "Maj_Source_GitHub"
                });
                if total > 0 {
                    (
                        recu as f32 / total as f32,
                        loc::tf("Maj_Telechargement", &[&mo(recu), &mo(total), &source]),
                    )
                } else {
                    (
                        -1.0,
                        loc::tf("Maj_Telechargement_Inconnu", &[&mo(recu), &source]),
                    )
                }
            }
            Etape::Extraction => (1.0, loc::t("Maj_Extraction")),
            Etape::Lancement => (1.0, loc::t("Maj_Lancement")),
        };
        let cle = if progres < 0.0 {
            -1
        } else {
            (progres * 100.0) as i64
        };
        if (0..100).contains(&cle) && dernier.swap(cle, std::sync::atomic::Ordering::Relaxed) == cle
        {
            return;
        }
        let _ = faible.upgrade_in_event_loop(move |ui| {
            let st = ui.global::<AppState>();
            st.set_update_progress(progres);
            st.set_update_status(texte.into());
        });
    };
    let cible = release.version.clone();
    misty_core::systeme::journal::info(&format!("Mise à jour vers {cible}"));
    match app
        .bg(async move { misty_core::systeme::update::installer(&release, avancement).await })
        .await
    {
        Ok(()) => {
            misty_core::systeme::telemetry::evenement(
                "update",
                serde_json::json!({ "to": cible, "ok": true }),
            );
            let _ = slint::quit_event_loop();
        }
        Err(e) => {
            misty_core::systeme::telemetry::evenement(
                "update",
                serde_json::json!({ "to": cible, "ok": false, "error": format!("{e:#}") }),
            );
            app.ui.global::<AppState>().set_updating(false);
            dialogs::erreur(app, &loc::t("Maj_Impossible"), &format!("{e:#}")).await
        }
    }
}

// ───────────────────────── Navigation ─────────────────────────

pub(crate) fn nav_clicked(app: &Rc<App>, i: i32) {
    // Les options s’ouvrent dans une fenêtre par-dessus la page en cours
    if i == page::OPTIONS {
        settings::ouvrir(app);
        return;
    }
    // un onglet (ou l'avatar) pendant que les options, le choix de version ou la console sont
    // ouverts : ils se ferment, et la page demandée s'affiche
    settings::fermer(app);
    app.ui.global::<crate::HomeState>().set_picker_open(false);
    app.ui.global::<crate::ConsoleState>().set_open(false);
    // Skin (barre latérale) : l'accueil, sur le studio ; Jouer : l'accueil, sur la carte de version
    if i == page::SKIN || i == page::ACCUEIL {
        let skin = app.ui.global::<SkinState>();
        let voulu = if i == page::SKIN { 1 } else { 0 };
        if skin.get_tab() != voulu {
            skin.set_tab(voulu);
            if voulu == 1 {
                skin.invoke_open();
            }
        }
        if i == page::SKIN {
            app.ui.global::<AppState>().set_nav(page::SKIN);
            if app.ui.global::<AppState>().get_page() != page::ACCUEIL {
                naviguer(app, page::ACCUEIL);
            }
            app.ui.global::<AppState>().set_nav(page::SKIN);
            maj_discord(app, false);
            return;
        }
    }

    // Composants : la page Serveurs, sur son dernier filtre
    if i == page::COMPOSANTS {
        app.ui.global::<crate::ServersState>().set_filter(3);
        return nav_clicked(app, page::SERVEURS);
    }

    // Découvrir : la page des profils, ouverte sur l'explorateur (modpacks, mods, shaders…)
    if i == page::DECOUVRIR {
        app.ui.global::<AppState>().set_nav(page::DECOUVRIR);
        if app.ui.global::<AppState>().get_page() != page::PROFILS {
            naviguer(app, page::PROFILS);
        }
        app.ui.global::<AppState>().set_nav(page::DECOUVRIR);
        app.ui.global::<crate::ProfilesState>().invoke_modpacks();
        return;
    }

    let etat = app.ui.global::<AppState>();
    let page = etat.get_page();

    // Re-cliquer sur l'onglet actif depuis une sous-page (profil) ramène à sa page principale
    if i == etat.get_nav() {
        if i == page::PROFILS && page == page::INSTANCE {
            profiles::rafraichir(app);
            naviguer(app, page::PROFILS);
        }
        // Profils → Installer un modpack (Découvrir n'a plus de bouton retour) : retour à la liste
        if i == page::PROFILS && app.ui.global::<crate::ProfilesState>().get_view() != 0 {
            app.ui.global::<crate::ProfilesState>().invoke_back();
        }
        return;
    }

    etat.set_nav(i);
    match i {
        page::ACCUEIL => {
            home::rafraichir(app, false);
        }
        page::OPTIONS => settings::rafraichir(app),
        page::PROFILS => {
            // depuis Découvrir : retour à la liste des profils
            if app.ui.global::<crate::ProfilesState>().get_view() != 0 {
                app.ui.global::<crate::ProfilesState>().invoke_back();
            }
            profiles::rafraichir(app);
        }
        _ => {}
    }
    naviguer(app, i);
    if i == page::AMIS {
        amis::ouvrir(app);
    }
    if i == page::SERVEURS {
        serveurs::ouvrir(app);
    }
    if i == page::GALERIE {
        galerie::ouvrir(app);
    }
    maj_discord(app, false);
}

/// Affiche une page (et la barre latérale correspondante).
pub fn naviguer(app: &Rc<App>, p: i32) {
    let etat = app.ui.global::<AppState>();
    if etat.get_page() == p {
        return;
    }
    // la galerie oublie ses images quand on la quitte
    if etat.get_page() == page::GALERIE {
        galerie::liberer(app);
    }
    etat.set_nav(match p {
        page::INSTANCE => page::PROFILS,
        autre => autre,
    });
    etat.set_page(p);
}

/// Langue changée : recalcule les textes posés depuis Rust.
pub fn langue_changee(app: &Rc<App>) {
    let tr = app.ui.global::<Tr>();
    tr.set_rev(tr.get_rev() + 1);
    discord::reappliquer();
    home::langue_changee(app);
    composants::afficher(app);
    profiles::rafraichir_liste(app);
    instance::langue_changee(app);
    browser::langue_changee(app);
    settings::maj_textes(app);
    skin::langue_changee(app);
}

/// Coins de la fenêtre dessinés par Windows 11, arrondis ou carrés (sans effet avant).
#[cfg(windows)]
pub fn coins_fenetre(w: &slint::winit_030::winit::window::Window, carre: bool) {
    use slint::winit_030::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DWMWCP_ROUND,
    };
    let Ok(handle) = w.window_handle() else {
        return;
    };
    if let RawWindowHandle::Win32(h) = handle.as_raw() {
        let preference = if carre {
            DWMWCP_DONOTROUND
        } else {
            DWMWCP_ROUND
        };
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
