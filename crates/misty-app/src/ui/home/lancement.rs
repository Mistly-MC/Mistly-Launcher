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
//! Accueil : lancement d'une partie (installation, session, progression).

use super::*;

thread_local! {
    /// Quand le joueur a cliqué sur Jouer : le journal dit combien de temps la préparation a pris
    static CLIC_JOUER: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
}

pub(super) async fn jouer(app: &Rc<App>) {
    let misty =
        h(app).get_misty_selected() && app.home.borrow().profil.is_none() && client::disponible();
    let (instance, version, mode) = if misty {
        // le loader du jar de cette version : Fabric, ou Forge (1.7.10, 1.8.9, 1.12.2)
        let version = h(app).get_misty_mc().to_string();
        let mode = client::loader(&version);
        (None, version, mode)
    } else {
        let e = app.home.borrow();
        let mode_rapide = e
            .modes
            .get(h(app).get_mode_index().max(0) as usize)
            .cloned()
            .unwrap_or_else(|| loaders::VANILLA.into());
        let instance = e.profil.clone();
        let version = instance
            .as_ref()
            .map(|i| i.version_mc.clone())
            .unwrap_or_else(|| e.version_choisie.clone());
        let mode = instance
            .as_ref()
            .map(|i| i.loader.clone())
            .unwrap_or(mode_rapide);
        (instance, version, mode)
    };
    if version.is_empty() || app.home.borrow().installation_en_cours {
        app.home.borrow_mut().serveur_a_rejoindre = None;
        return;
    }
    if !compte_present(app) || !choisir_compte_avant_partie(app).await {
        app.home.borrow_mut().serveur_a_rejoindre = None;
        return;
    }

    app.home.borrow_mut().installation_en_cours = true;
    CLIC_JOUER.with(|c| c.set(Some(std::time::Instant::now())));
    h(app).set_play_enabled(false);
    h(app).set_selectors_enabled(false);
    // un jeton qui tiendra toute la partie (sinon « Invalid session » en rejoignant un serveur)
    if account::session().is_some() {
        app.bg(account::session_pour_jouer()).await;
    }
    let Some(joueur) = joueur_actuel(app) else {
        // le compte a été retiré entre-temps
        app.home.borrow_mut().installation_en_cours = false;
        h(app).set_play_enabled(true);
        h(app).set_selectors_enabled(true);
        return;
    };
    let nom = match &instance {
        Some(i) => i.nom.clone(),
        None if misty => format!("Mistly {version}"),
        None => format!("{version} {mode}"),
    };
    afficher_progression(app, 0.0, &loc::tf("Home_Preparation", &[&nom]));

    // Téléchargement de la version et du loader (annulable)
    let an = debut_annulable(app);
    let progression = progression_fichiers(app);
    let (v, m, lv) = (
        version.clone(),
        mode.clone(),
        instance.as_ref().and_then(|i| i.loader_version.clone()),
    );
    install::commencer();
    h(app).set_install_step(install::ETAPE_VERSION as i32);
    h(app).set_files_text("".into());
    // les étapes de Mistly Client et du pack d'optimisation, si la partie les pose
    let poses = mods_poses(instance.as_ref(), &version, &mode, misty);
    {
        let s = h(app);
        s.set_step_client(poses.client);
        s.set_step_optimisation(poses.pack);
        s.set_step_client_value("".into());
        s.set_step_optimisation_value("".into());
    }
    let resultat = an
        .tache(app, async move {
            let dirs = McDirs::misty();
            let nom_version =
                loaders::installer(&dirs, &v, &m, lv.as_deref(), progression.clone()).await?;
            Ok(install::installer(&dirs, &nom_version, progression).await?)
        })
        .await;
    fin_annulable(app);

    match resultat {
        Ok(installee) => {
            // l'écran « Launching » reste affiché pendant que le launcher pose les mods
            h(app).set_preparing_mods(poses.client || poses.pack);
            afficher_progression(app, 100.0, &loc::t("Home_Lancement"));
            passer_a(
                app,
                if poses.client {
                    install::ETAPE_CLIENT
                } else if poses.pack {
                    install::ETAPE_OPTIMISATION
                } else {
                    install::ETAPE_LANCEMENT
                },
            );
            lancer_jeu(app, &version, &mode, installee, instance, joueur, misty).await;
        }
        Err(e) if est_annule(&e) => {
            misty_core::systeme::journal::info(&format!("Téléchargement annulé : {nom}"));
            statut(app, &loc::t("Home_Annule"));
            h(app).set_progress(0.0);
        }
        Err(e) => {
            statut(app, &loc::t("Home_EchecTelechargement"));
            // l'écran « Launching » se ferme (sinon il resterait affiché, sans bouton Annuler)
            h(app).set_progress(0.0);
            dialogs::erreur(
                app,
                &loc::t("Home_TelechargementImpossible"),
                &format!("{e:#}"),
            )
            .await;
        }
    }

    app.home.borrow_mut().installation_en_cours = false;
    let s = h(app);
    s.set_preparing_mods(false);
    s.set_play_text(loc::t("Home_Bouton_Jouer").into());
    s.set_play_enabled(true);
    s.set_selectors_enabled(true);
    s.set_modes_enabled(app.home.borrow().modes_charges);
    s.set_percent_text("".into());
}

/// Ce qu'une partie pose en plus du jeu.
struct ModsPoses {
    /// Mistly Client voulu sur ce profil (posé s'il le supporte, retiré sinon)
    voulu: bool,
    /// Mistly Client posé : voulu, et il existe pour cette version et ce loader
    client: bool,
    /// le pack d'optimisation posé avec lui (réglage activé)
    pack: bool,
}

fn mods_poses(instance: Option<&Instance>, version: &str, mode: &str, misty: bool) -> ModsPoses {
    // toujours posé quand on lance la version Mistly
    let voulu = misty
        || instance
            .map(client::voulu)
            .unwrap_or_else(|| client::voulu_de_base(version, mode));
    let client = voulu && client::compatible(version, mode);
    // pas dans un modpack, sauf si le joueur coche sa case dans le profil
    let pack = client
        && reglages::lire().pack_optimisation
        && instance.is_none_or(Instance::pack_optimisation_voulu)
        && optimisation::existe(mode);
    ModsPoses {
        voulu,
        client,
        pack,
    }
}

/// L'écran « Launching » passe à l'étape `etape` (voir `install::ETAPE_CLIENT`…).
fn passer_a(app: &App, etape: u8) {
    install::passer_a(etape);
    h(app).set_install_step(etape as i32);
}

/// Le compte choisi maintenant : la session Microsoft, sinon le pseudo hors ligne (None : aucun).
pub(super) fn joueur_actuel(app: &App) -> Option<launch::Joueur> {
    if let Some(s) = account::session() {
        return Some(launch::Joueur {
            pseudo: s.pseudo,
            uuid: s.uuid,
            jeton: s.jeton,
            xuid: s.xuid,
            type_compte: "msa".into(),
        });
    }
    let pseudo = pseudo_actuel(app)?;
    Some(launch::Joueur {
        uuid: account::uuid_hors_ligne(&pseudo),
        pseudo,
        jeton: "0".into(),
        xuid: String::new(),
        type_compte: "legacy".into(),
    })
}

pub(super) async fn lancer_jeu(
    app: &Rc<App>,
    version: &str,
    mode: &str,
    mut installee: install::VersionInstallee,
    instance: Option<Instance>,
    joueur: launch::Joueur,
    misty: bool,
) {
    let pseudo_joueur = joueur.pseudo.clone();
    // Un profil a son propre dossier de jeu (mods, options, mondes) ; le jeu rapide utilise le dossier principal
    let r = reglages::lire();
    // jeu rapide Fabric, ou Forge d'une version de Mistly Client (1.7.10, 1.8.9, 1.12.2) : Mistly
    // Client et le pack de cette version dans un dossier à elle, chargé en plus du dossier mods
    // (plusieurs versions peuvent tourner en même temps). Forge 1.20.1 ne sait pas charger un
    // dossier en plus : le mod va dans le dossier mods du jeu
    let a_part = instance.is_none()
        && (mode.eq_ignore_ascii_case(loaders::FABRIC)
            || (mode == loaders::FORGE && client::forge_a_part(version)));
    let mut options = launch::Options {
        mods_en_plus: a_part.then(|| client::dossier_a_part(version).join("mods")),
        mods_ignores: Vec::new(),
        joueur,
        ram_mo: r.ram_mo,
        fenetre: (r.fenetre_largeur > 0 && r.fenetre_hauteur > 0)
            .then_some((r.fenetre_largeur, r.fenetre_hauteur)),
        plein_ecran: r.plein_ecran,
        // « Rejoindre » de la page Serveurs : le jeu s'ouvre sur ce serveur
        serveur: app.home.borrow_mut().serveur_a_rejoindre.take(),
        dossier_jeu: instance
            .as_ref()
            .map(|i| i.dossier())
            .unwrap_or_else(misty_core::systeme::paths::dossier_jeu),
    };

    let titre = match &instance {
        Some(i) => format!("{} · {version} {mode}", i.nom),
        None if misty => format!("Mistly {version} · Mistly Client"),
        None => format!("Minecraft {version} · {mode}"),
    };
    // Misty Client : posé dans les mods du profil s'il le supporte, retiré sinon (toujours posé
    // quand on lance la version Misty)
    let poses = mods_poses(instance.as_ref(), version, mode, misty);
    let voulu = poses.voulu;
    if poses.client {
        passer_a(app, install::ETAPE_CLIENT);
    }
    // les téléchargements de cette étape (Mistly Client, pack, Java) s'annulent aussi
    let an = debut_annulable(app);
    // le jar de cette version, téléchargé depuis le site la première fois
    // une nouvelle release du mod a pu sortir depuis le démarrage du launcher
    if voulu && app.bg(client::actualiser_si_ancien()).await {
        maj_misty_client(app);
    }
    let jar = if poses.client {
        statut(app, &loc::t("Home_TelechargementClient"));
        let (v, m) = (version.to_string(), mode.to_string());
        match an
            .tache(app, async move { client::telecharger(&v, &m).await })
            .await
            .and_then(|chemin| Ok(std::fs::read(chemin)?))
        {
            Ok(octets) => Some(octets),
            Err(e) if est_annule(&e) => return abandon(app),
            Err(e) => {
                journal::info(&format!("Mistly Client non téléchargé ({e:#}) : la partie démarre sans le mettre à jour"));
                None
            }
        }
    } else {
        None
    };
    // la version de Fabric Loader que fixe le profil (modpack) : trop ancienne pour le mod, il est désactivé
    let loader_version = instance.as_ref().and_then(|i| i.loader_version.clone());
    // tout ce qui lit le dossier mods (des centaines de jars dans un modpack) se fait hors du
    // thread de l'interface : sinon la fenêtre « ne répond pas » le temps de la lecture
    let jar_recu = jar.is_some();
    // où vont Mistly Client et le pack : le dossier du jeu, ou celui à part de cette version
    let dossier_mistly = if a_part {
        client::dossier_a_part(version)
    } else {
        options.dossier_jeu.clone()
    };
    {
        let (d, v, m) = (
            dossier_mistly.clone(),
            version.to_string(),
            mode.to_string(),
        );
        app.bloquant(move || {
            client::preparer(&d, &v, &m, voulu, jar.as_deref(), loader_version.as_deref())
        })
        .await;
    }
    if poses.client {
        let fait = if jar_recu {
            Some(client::version()).filter(|v| !v.is_empty())
        } else {
            None
        };
        h(app).set_step_client_value(fait.unwrap_or_else(|| "—".into()).into());
    }
    // NeoForge : Sinytra Connector et ses dépendances, qui font tourner le jar Fabric du mod
    let connecteur = voulu && client::via_connecteur(version, mode);
    let dependances = if connecteur {
        statut(app, &loc::t("Home_TelechargementClient"));
        let v = version.to_string();
        match an
            .tache(app, async move { connecteur::telecharger(&v).await })
            .await
        {
            Ok(jars) => Some(jars),
            Err(e) if est_annule(&e) => return abandon(app),
            Err(e) => {
                journal::info(&format!(
                    "Sinytra Connector non téléchargé ({e:#}) : la partie démarre sans le poser"
                ));
                None
            }
        }
    } else {
        None
    };
    {
        let d = options.dossier_jeu.clone();
        app.bloquant(move || connecteur::preparer(&d, connecteur, dependances.as_deref()))
            .await;
    }
    // le pack d'optimisation (Sodium, Iris…), avec Mistly Client, si le réglage est activé
    // seulement si Mistly Client est vraiment en place : désactivé (Fabric Loader du profil trop
    // ancien), Sodium et les autres le seraient aussi, et Fabric refuserait de lancer le jeu
    let optimise = poses.pack && {
        let mods = dossier_mistly.join("mods");
        app.bloquant(move || !client::jars_presents(&mods).is_empty())
            .await
    };
    if poses.pack {
        passer_a(app, install::ETAPE_OPTIMISATION);
    }
    let pack = if optimise {
        statut(app, &loc::t("Home_TelechargementOptimisation"));
        let (v, m) = (version.to_string(), mode.to_string());
        match an
            .tache(app, async move { optimisation::telecharger(&v, &m).await })
            .await
        {
            Ok(jars) => Some(jars),
            Err(e) if est_annule(&e) => return abandon(app),
            Err(e) => {
                journal::info(&format!(
                    "Pack d'optimisation non téléchargé ({e:#}) : la partie démarre sans lui"
                ));
                None
            }
        }
    } else {
        None
    };
    // Hotwire, si le joueur l'a activé (et si Mistly Client est vraiment en place, comme le pack)
    let hotwire = if poses.client && reglages::lire().hotwire && {
        let mods = dossier_mistly.join("mods");
        app.bloquant(move || !client::jars_presents(&mods).is_empty())
            .await
    } {
        statut(app, &loc::t("Home_TelechargementHotwire"));
        let (v, m) = (version.to_string(), mode.to_string());
        match an
            .tache(app, async move { hotwire::telecharger(&v, &m).await })
            .await
        {
            Ok(jars) => jars,
            Err(e) if est_annule(&e) => return abandon(app),
            Err(e) => {
                journal::info(&format!(
                    "Hotwire non téléchargé ({e:#}) : la partie démarre sans lui"
                ));
                Vec::new()
            }
        }
    } else {
        Vec::new()
    };
    // jeu rapide : le dossier mods du joueur sert à toutes les versions, ceux d'une autre sont ignorés
    let trier = instance.is_none() && mode.eq_ignore_ascii_case(loaders::FABRIC);
    let (pose, ignores) = {
        let v = version.to_string();
        let (d, j) = (dossier_mistly.clone(), options.dossier_jeu.clone());
        let loader = loaders::version_fabric(&installee.json);
        app.bloquant(move || {
            let ecartes = if trier {
                misty_core::minecraft::tri::autre_version(&j, &v)
            } else {
                Vec::new()
            };
            let mut pose = optimisation::preparer(&d, &j, optimise, pack.as_deref(), &ecartes);
            // ceux que les versions d'avant posaient dans le dossier mods partagé partent
            if a_part {
                pose.bloques
                    .extend(optimisation::preparer(&j, &j, false, None, &[]).bloques);
                pose.bloques.extend(client::retirer_tous(&j.join("mods")));
            }
            pose.bloques.extend(hotwire::preparer(
                &d,
                &j,
                &hotwire,
                loader.as_deref(),
                &ecartes,
            ));
            let ignores = misty_core::minecraft::tri::a_ignorer(&ecartes, &j, &d);
            (pose, ignores)
        })
        .await
    };
    // des mods d'une autre version n'ont pas pu partir : une autre partie, encore ouverte, les
    // garde. Le jeu ne démarrerait pas (« Incompatible mods found! ») : on le dit plutôt.
    if !pose.bloques.is_empty() {
        abandon(app);
        statut(app, &loc::t("Home_EchecLancement"));
        dialogs::erreur(
            app,
            &loc::t("Home_LancementImpossible"),
            &loc::t("Lancement_ModsBloques"),
        )
        .await;
        return;
    }
    let poses_pack = pose.mods;
    if poses.pack {
        h(app).set_step_optimisation_value(
            loc::tf("Lancement_Mods", &[&poses_pack.to_string()]).into(),
        );
    }
    passer_a(app, install::ETAPE_LANCEMENT);
    // le mod peut demander un Java plus récent que celui de Mojang (1.16.5 : Java 17)
    if let Some(majeure) = client::java_requis(version, mode).filter(|_| voulu) {
        let progression = progression_fichiers(app);
        let intel = misty_core::minecraft::version::macos_intel(&installee.json);
        let java = an
            .tache(app, async move {
                java::assurer_pour(
                    &McDirs::misty(),
                    java::composant_pour(majeure),
                    majeure,
                    intel,
                    &progression,
                )
                .await
            })
            .await;
        match java {
            Ok(java) => {
                installee.java = java;
                installee.java_majeure = majeure;
            }
            Err(e) if est_annule(&e) => return abandon(app),
            Err(e) => journal::info(&format!(
                "Java {majeure} pour Mistly Client indisponible ({e:#}) : la partie démarre avec le Java de Mojang"
            )),
        }
    }
    // annulé entre deux téléchargements
    if an.annulee() {
        return abandon(app);
    }
    fin_annulable(app);
    h(app).set_preparing_mods(false);
    // serveurs et barres d'objets : les mêmes dans toutes les versions et tous les profils
    {
        let d = options.dossier_jeu.clone();
        app.bloquant(move || {
            client::ecrire_lien();
            misty_core::contenu::partage::avant_partie(&d);
        })
        .await;
    }
    options.mods_ignores = ignores.clone();
    let dossier_partie = options.dossier_jeu.clone();
    if let Some(clic) = CLIC_JOUER.with(|c| c.take()) {
        journal::info(&format!(
            "Préparation de la partie : {} ms depuis le clic sur Jouer",
            clic.elapsed().as_millis()
        ));
    }
    let partie = journal::nouvelle_partie(&titre);
    let laisses = (!ignores.is_empty()).then(|| {
        loc::tf(
            "Home_ModsIgnores",
            &[&version.to_string(), &ignores.join(", ")],
        )
    });
    if let Some(texte) = &laisses {
        journal::ajouter(partie, texte, journal::AVERT);
    }
    crate::ui::console::partie_lancee(app);
    let resultat = app
        .bloquant(move || launch::lancer(&McDirs::misty(), &installee, &options))
        .await;
    let mut processus = match resultat {
        Ok(p) => p,
        Err(e) => {
            journal::ajouter(partie, &format!("{e:#}"), journal::ERREUR);
            journal::fin(partie, Some(-1));
            statut(app, &loc::t("Home_EchecLancement"));
            dialogs::erreur(app, &loc::t("Home_LancementImpossible"), &format!("{e:#}")).await;
            return;
        }
    };
    let fils = journal::suivre(partie, &mut processus, None);
    telemetry::evenement(
        "game_start",
        serde_json::json!({ "minecraft": version, "loader": mode, "profile": instance.is_some() }),
    );
    let (v_tel, m_tel, pseudo_tel) = (version.to_string(), mode.to_string(), pseudo_joueur.clone());
    let v_plantage = version.to_string();
    // Mistly Client était dans la partie : conseillé de l'enlever si elle plante
    let sans_misty = misty_core::systeme::diagnostic::conseiller_sans_misty(
        mode,
        voulu && client::compatible(version, mode),
    );

    let detail = match &instance {
        Some(i) => format!("{mode} · {}", i.nom),
        None => mode.to_string(),
    };
    discord::definir(discord::Statut::EnJeu {
        version: version.to_string(),
        mode: detail,
        pseudo: pseudo_joueur,
    });
    app.home.borrow_mut().jeux_en_cours += 1;
    statut(
        app,
        &loc::tf(
            "Home_Lance",
            &[&instance
                .as_ref()
                .map(|i| i.nom.clone())
                .unwrap_or_else(|| format!("Minecraft {version}"))],
        ),
    );

    // le profil de la partie : ses mods se règlent depuis la boîte d'un plantage
    let profil = instance.clone();
    let id_profil = instance.as_ref().map(|i| i.id.clone());
    if let Some(mut i) = instance {
        i.dernier_lancement = Some(chrono::Local::now());
        let _ = instances::sauver(&i);
    }

    // Fin du jeu : on revient à l'état « prêt »
    let faible = app.ui.as_weak();
    std::thread::spawn(move || {
        let code = processus.wait().ok().and_then(|s| s.code());
        for f in fils {
            let _ = f.join();
        }
        journal::fin(partie, code);
        misty_core::contenu::partage::apres_partie(&dossier_partie);
        let etat = journal::etat(partie).unwrap_or_default();
        // le temps de jeu du profil (relu : il a pu changer pendant la partie)
        if let Some(mut i) = id_profil.as_deref().and_then(instances::trouver) {
            i.temps_jeu = i.temps_jeu.saturating_add(etat.duree.as_secs());
            let _ = instances::sauver(&i);
        }
        // Stop de la console, Alt+F4 : pas un plantage
        let plante = etat.plantee();
        telemetry::evenement(
            "game_end",
            serde_json::json!({ "minecraft": v_tel, "loader": m_tel, "code": code, "seconds": etat.duree.as_secs(), "crashed": plante, "stopped": etat.arretee, "errors": etat.erreurs }),
        );
        // cause connue (mods incompatibles…) : expliquée au joueur, rien d'envoyé
        let lignes = if plante {
            journal::dernieres(partie, 2000)
        } else {
            Vec::new()
        };
        let diagnostic = plante
            .then(|| misty_core::systeme::diagnostic::analyser(&lignes))
            .flatten();
        let version_proposee = misty_core::systeme::diagnostic::version_proposee(&lignes);
        if plante && diagnostic.is_none() {
            telemetry::plantage(partie, &pseudo_tel);
        }
        let _ = faible.upgrade_in_event_loop(move |_| {
            if let Some(a) = crate::APP.with(|a| a.borrow().clone()) {
                if plante {
                    crate::ui::console::signaler_plantage(
                        &a,
                        diagnostic,
                        crate::ui::console::ContextePlantage {
                            sans_misty,
                            instance: profil,
                            misty,
                            version: v_plantage,
                            pack: poses_pack > 0,
                            version_proposee,
                        },
                    );
                }
                let reste = {
                    let mut e = a.home.borrow_mut();
                    e.jeux_en_cours = e.jeux_en_cours.saturating_sub(1);
                    e.jeux_en_cours
                };
                // retour au statut de la page affichée (quand plus aucune partie ne tourne)
                if reste == 0 {
                    crate::ui::maj_discord(&a, true);
                }
                statut(&a, &loc::t("Home_Pret"));
                let profil = a.home.borrow().profil.clone();
                if let Some(p) = profil {
                    h(&a).set_summary(resume_contenu(&p).into());
                }
            }
        });
    });
}

/// Partie annulée pendant la préparation des mods : l'écran « Launching » se ferme.
fn abandon(app: &App) {
    fin_annulable(app);
    let s = h(app);
    s.set_preparing_mods(false);
    s.set_progress(0.0);
    statut(app, &loc::t("Home_Annule"));
}

// ───────────────────────── Affichage ─────────────────────────

/// Avancement des téléchargements (limité à ~20 mises à jour par seconde).
pub(super) fn progression_fichiers(app: &Rc<App>) -> FileProgress {
    let faible = app.ui.as_weak();
    let derniere = Arc::new(AtomicU64::new(0));
    // vitesse : octets reçus et instant de la dernière mesure, et la dernière vitesse (Mo/s × 10)
    let mesure = Arc::new(std::sync::Mutex::new((
        misty_core::systeme::download::octets_recus(),
        0u64,
        0u64,
    )));
    Arc::new(move |fait: usize, total: usize, nom: &str| {
        if total == 0 {
            return;
        }
        let maintenant = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        if fait < total && maintenant.saturating_sub(derniere.load(Ordering::Relaxed)) < 50 {
            return;
        }
        derniere.store(maintenant, Ordering::Relaxed);
        let pourcentage = fait as f32 * 100.0 / total as f32;
        let texte = loc::tf("Home_Telechargement", &[&nom]);
        let vitesse = {
            let mut m = mesure.lock().unwrap_or_else(|e| e.into_inner());
            let octets = misty_core::systeme::download::octets_recus();
            if m.1 == 0 {
                *m = (octets, maintenant, 0);
            } else if maintenant.saturating_sub(m.1) >= 500 {
                let mo_s = (octets.saturating_sub(m.0)) as f64
                    / 1_048_576.0
                    / ((maintenant - m.1) as f64 / 1000.0);
                *m = (octets, maintenant, (mo_s * 10.0).round() as u64);
            }
            m.2
        };
        let fichiers = if vitesse > 0 {
            loc::tf(
                "Lancement_Fichiers_Vitesse",
                &[
                    &fait.to_string(),
                    &total.to_string(),
                    &format!("{:.1}", vitesse as f64 / 10.0),
                ],
            )
        } else {
            loc::tf(
                "Lancement_Fichiers",
                &[&fait.to_string(), &total.to_string()],
            )
        };
        let etape = install::etape() as i32;
        let _ = faible.upgrade_in_event_loop(move |ui| {
            if let Some(a) = crate::APP.with(|a| a.borrow().clone()) {
                if a.home
                    .borrow()
                    .annulation
                    .as_ref()
                    .is_some_and(|an| an.annulee())
                {
                    return;
                }
                afficher_progression(&a, pourcentage, &texte);
                let s = h(&a);
                s.set_files_text(fichiers.into());
                if etape > 0 {
                    s.set_install_step(etape);
                }
            } else {
                let _ = ui;
            }
        });
    })
}

pub(super) fn afficher_progression(app: &App, pourcentage: f32, texte: &str) {
    let s = h(app);
    s.set_status(texte.into());
    s.set_percent_text(format!("{pourcentage:.0}%").into());
    s.set_progress(pourcentage / 100.0);
    if app.home.borrow().installation_en_cours {
        s.set_play_text(format!("{pourcentage:.0}%").into());
    }
}
