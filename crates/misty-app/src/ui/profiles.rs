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
//! Liste des profils, création d'un profil, installation d'un modpack Modrinth / CurseForge.

use super::{browser, dialogs, images, lancer, maj_ligne, modele, modele_textes, App};
use crate::{AppState, PackVersion, ProfileCard, ProfilesState};
use misty_core::contenu::catalogue::ProjetDistant;
use misty_core::minecraft::instances::{self, Instance};
use misty_core::minecraft::{client, install, loaders};
use misty_core::{contenu::modpack, systeme::loc, systeme::reglages, systeme::system_info};
use slint::{ComponentHandle, ModelRc, SharedString};
use std::rc::Rc;

#[derive(Default)]
pub struct Etat {
    liste: Vec<Instance>,
    versions: Vec<String>,
    loaders: Vec<String>,
    /// Fenêtre d'installation d'un modpack ouverte : Some(true) installer, Some(false) annuler
    choix_pack: Option<futures::channel::oneshot::Sender<bool>>,
    /// Arrête l'installation du modpack en cours (bouton Annuler de sa fenêtre)
    arret_pack: Option<futures::future::AbortHandle>,
}

fn p(app: &App) -> ProfilesState<'_> {
    app.ui.global::<ProfilesState>()
}

pub fn installer(app: &Rc<App>) {
    let s = p(app);
    s.set_grille(reglages::lire().profils_grille);
    s.on_grille_changee(|v| reglages::modifier(|r| r.profils_grille = v));
    let a = app.clone();
    s.on_pack_install(move || repondre_pack(&a, true));
    let a = app.clone();
    s.on_pack_cancel(move || repondre_pack(&a, false));
    let a = app.clone();
    s.on_open(move |id| {
        if let Some(i) = trouver(&a, &id) {
            super::instance::ouvrir(&a, i);
        }
    });
    let a = app.clone();
    s.on_play(move |id| {
        if let Some(i) = trouver(&a, &id) {
            jouer(&a, i);
        }
    });
    let a = app.clone();
    s.on_delete(move |id| {
        let a = a.clone();
        lancer(async move {
            let Some(i) = trouver(&a, &id) else { return };
            if supprimer(&a, &i).await {
                rafraichir(&a);
            }
        });
    });
    let a = app.clone();
    s.on_new_profile(move || {
        let a = a.clone();
        lancer(async move { nouveau(&a).await });
    });
    let a = app.clone();
    s.on_import_modpack(move || {
        let a = a.clone();
        lancer(async move { importer_modpack(&a).await });
    });
    let a = app.clone();
    s.on_modpacks(move || {
        p(&a).set_view(1);
        // Découvrir montre tout ; Profils → Installer un modpack, seulement les modpacks
        let decouvrir = a.ui.global::<AppState>().get_nav() == super::page::DECOUVRIR;
        browser::configurer_modpacks(&a, !decouvrir);
    });
    let a = app.clone();
    s.on_pin(move |id| {
        epingler(&id);
        rafraichir_liste(&a);
        super::home::rafraichir(&a, false);
    });
    let a = app.clone();
    s.on_back(move || rafraichir(&a));
    let a = app.clone();
    s.on_filter_changed(move || rafraichir_liste(&a));
    let a = app.clone();
    s.on_create_version_selected(move |i| {
        let a = a.clone();
        lancer(async move { version_choisie(&a, i).await });
    });
    let a = app.clone();
    s.on_create(move || creer(&a));
    let a = app.clone();
    s.on_cancel_create(move || p(&a).set_creating(false));
}

/// Épingle ce profil sur l'accueil, ou le détache s'il l'était déjà.
fn epingler(id: &str) {
    reglages::modifier(|r| {
        if r.profils_epingles.iter().any(|e| e == id) {
            r.profils_epingles.retain(|e| e != id);
        } else {
            r.profils_epingles.push(id.to_string());
        }
    });
}

fn trouver(app: &App, id: &str) -> Option<Instance> {
    app.profiles
        .borrow()
        .liste
        .iter()
        .find(|i| i.id == id)
        .cloned()
        .or_else(|| instances::trouver(id))
}

/// Recharge la liste (appelé à chaque ouverture de la page).
pub fn rafraichir(app: &Rc<App>) {
    p(app).set_view(0);
    rafraichir_liste(app);
    super::naviguer(app, super::page::PROFILS);
}

/// Cartes des profils (« Joué hier »… est recalculé, d'où l'appel au changement de langue).
pub fn rafraichir_liste(app: &Rc<App>) {
    let toutes = instances::lister();

    // Filtres : « Tous », chaque mod loader présent, puis « Modpacks » s'il y en a
    let mut filtres: Vec<String> = vec![loc::t("Profil_Filtre_Tous")];
    for i in &toutes {
        if !filtres.iter().skip(1).any(|f| f == &i.loader) {
            filtres.push(i.loader.clone());
        }
    }
    let avec_modpacks = toutes.iter().any(|i| i.est_modpack());
    if avec_modpacks {
        filtres.push(loc::t("Profil_Filtre_Modpacks"));
    }
    let choisi = (p(app).get_filter_index().max(0) as usize).min(filtres.len() - 1);
    let filtre = filtres[choisi].clone();
    let garder = |i: &Instance| match choisi {
        0 => true,
        n if avec_modpacks && n == filtres.len() - 1 => i.est_modpack(),
        _ => i.loader == filtre,
    };
    let liste: Vec<Instance> = toutes.into_iter().filter(|i| garder(i)).collect();
    p(app).set_filters(modele_textes(
        &filtres.iter().map(|f| f.to_uppercase()).collect::<Vec<_>>(),
    ));
    p(app).set_filter_index(choisi as i32);

    let epingles = reglages::lire().profils_epingles;
    let cartes: Vec<ProfileCard> = liste
        .iter()
        .map(|i| ProfileCard {
            pinned: epingles.contains(&i.id),
            id: i.id.clone().into(),
            name: i.nom.clone().into(),
            summary: i.resume().into(),
            last: i.dernier_lancement_texte().into(),
            content: i.contenu_texte().into(),
            icon: images::vide(),
            has_icon: false,
            version: i.version_mc.clone().into(),
            loader: i.loader.to_uppercase().into(),
            modpack: i.est_modpack(),
            art: super::picker::illustration(&super::picker::cle_groupe(&i.version_mc, 0)),
        })
        .collect();
    let m: ModelRc<ProfileCard> = modele(cartes);
    p(app).set_list(m.clone());

    // Icônes : icon.png du profil, sinon celle du modpack
    for (index, i) in liste.iter().enumerate() {
        let (fichier, url) = (i.chemin_icone(), i.icone_url.clone());
        let m = m.clone();
        let a = app.clone();
        lancer(async move {
            let image = match images::depuis_fichier(&fichier, 128) {
                Some(img) => Some(img),
                None => match url {
                    Some(u) => images::depuis_url(&a, &u).await,
                    None => None,
                },
            };
            if let Some(img) = image {
                maj_ligne(&m, index, |c| {
                    c.icon = img;
                    c.has_icon = true;
                });
            }
        });
    }
    app.profiles.borrow_mut().liste = liste;
}

/// Lance un profil : on revient sur l'accueil, qui affiche la progression.
pub fn jouer(app: &Rc<App>, instance: Instance) {
    // comme l'onglet Accueil : l'accueil revient sur la carte de version (pas sur la garde-robe,
    // restée ouverte d'une visite précédente) et l'onglet allumé est le bon
    super::nav_clicked(app, super::page::ACCUEIL);
    super::home::selectionner_et_jouer(app, instance);
}

/// Demande confirmation puis supprime le profil. Renvoie true s'il a été supprimé.
pub async fn supprimer(app: &Rc<App>, instance: &Instance) -> bool {
    let ok = dialogs::confirmer(
        app,
        &loc::t("Profil_Supprimer"),
        &loc::tf("Profil_Supprimer_Texte", &[&instance.nom]),
        Some(&loc::t("Commun_Supprimer")),
        None,
        true,
    )
    .await;
    if !ok {
        return false;
    }
    match instances::supprimer(instance) {
        Ok(()) => true,
        Err(e) => {
            dialogs::erreur(
                app,
                &loc::t("Commun_SuppressionImpossible"),
                &format!("{e}\n\n{}", loc::t("Commun_JeuOuvert")),
            )
            .await;
            false
        }
    }
}

// ───────────────────────── Création ─────────────────────────

async fn nouveau(app: &Rc<App>) {
    let s = p(app);
    s.set_create_name("".into());
    s.set_create_info(loc::t("Home_ChargementVersions").into());
    s.set_create_enabled(false);
    s.set_create_loader_enabled(false);
    s.set_create_loaders(modele_textes(&[]));
    s.set_creating(true);

    match app.bg(install::versions_proposees()).await {
        Ok(versions) => {
            s.set_create_versions(modele_textes(&versions));
            let vide = versions.is_empty();
            app.profiles.borrow_mut().versions = versions;
            if !vide {
                s.set_create_version_index(0);
                version_choisie(app, 0).await;
            }
        }
        Err(e) => s.set_create_info(loc::tf("Home_VersionsErreur", &[&e]).into()),
    }
}

async fn version_choisie(app: &Rc<App>, i: i32) {
    let Some(version) = app
        .profiles
        .borrow()
        .versions
        .get(i.max(0) as usize)
        .cloned()
    else {
        return;
    };
    let s = p(app);
    s.set_create_loader_enabled(false);
    s.set_create_enabled(false);
    s.set_create_info(loc::tf("Commun_RechercheLoaders", &[&version]).into());

    let v = version.clone();
    let modes = app
        .bg(async move { loaders::modes_disponibles(&v).await })
        .await;
    // Version changée entre-temps
    if app
        .profiles
        .borrow()
        .versions
        .get(s.get_create_version_index().max(0) as usize)
        != Some(&version)
    {
        return;
    }
    // Un profil sert souvent à installer des mods : on propose Fabric par défaut s'il existe
    let defaut = modes.iter().position(|m| m == loaders::FABRIC).unwrap_or(0);
    s.set_create_loaders(modele_textes(&modes));
    s.set_create_loader_index(defaut as i32);
    s.set_create_loader_enabled(true);
    s.set_create_enabled(true);
    s.set_create_info(loc::t("Profil_InfoLoader").into());
    app.profiles.borrow_mut().loaders = modes;
}

fn creer(app: &Rc<App>) {
    let s = p(app);
    let (version, loader) = {
        let e = app.profiles.borrow();
        (
            e.versions
                .get(s.get_create_version_index().max(0) as usize)
                .cloned(),
            e.loaders
                .get(s.get_create_loader_index().max(0) as usize)
                .cloned(),
        )
    };
    let (Some(version), Some(loader)) = (version, loader) else {
        return;
    };
    let mut nom = s.get_create_name().trim().to_string();
    if nom.is_empty() {
        nom = format!("{version} {loader}");
    }
    match instances::creer(&nom, &version, &loader, None) {
        Ok(instance) => {
            s.set_creating(false);
            super::instance::ouvrir(app, instance);
        }
        Err(e) => {
            let a = app.clone();
            lancer(async move {
                dialogs::erreur(&a, &loc::t("Erreur_Inattendue"), &e.to_string()).await
            });
        }
    }
}

// ───────────────────────── Modpacks ─────────────────────────

/// Le modpack est-il déjà installé dans un profil ?
pub fn modpack_installe(projet: &ProjetDistant) -> bool {
    instances::lister().iter().any(|i| {
        i.modpack_project_id.as_deref() == Some(projet.id.as_str())
            && i.modpack_source
                .as_deref()
                .unwrap_or(misty_core::contenu::catalogue::MODRINTH)
                == projet.source
    })
}

/// Taille lisible (« 412 Mo »), vide si inconnue.
fn taille_lisible(octets: u64) -> String {
    if octets == 0 {
        return String::new();
    }
    let mo = octets as f64 / (1024.0 * 1024.0);
    if mo >= 1024.0 {
        format!("{:.2} {}", mo / 1024.0, loc::t("Unite_Go"))
    } else if mo >= 1.0 {
        format!("{mo:.0} {}", loc::t("Unite_Mo"))
    } else {
        format!("{:.0} Ko", octets as f64 / 1024.0)
    }
}

/// Réponse de la fenêtre d'installation (Installer / Annuler).
fn repondre_pack(app: &App, installer: bool) {
    if let Some(tx) = app.profiles.borrow_mut().choix_pack.take() {
        let _ = tx.send(installer);
    }
    // Annuler pendant l'installation : elle s'arrête et le profil commencé est supprimé
    if !installer {
        if let Some(arret) = app.profiles.borrow_mut().arret_pack.take() {
            p(app).set_pack_status(loc::t("Pack_Annulation").into());
            arret.abort();
        }
    }
}

/// Installation depuis l'explorateur de modpacks, dans sa fenêtre : la version (la plus récente
/// en haut) et son récapitulatif, puis l'avancement. Renvoie true si elle a réussi.
pub async fn installer_modpack(app: &Rc<App>, projet: ProjetDistant) -> bool {
    let s = p(app);
    s.set_pack_title(projet.titre.clone().into());
    s.set_pack_author(
        if projet.auteur.is_empty() {
            String::new()
        } else {
            loc::tf("Explorateur_Par", &[&projet.auteur])
        }
        .into(),
    );
    s.set_pack_description(projet.description.clone().into());
    s.set_pack_versions(modele(Vec::<PackVersion>::new()));
    s.set_pack_installing(false);
    s.set_pack_update(false);
    s.set_pack_progress(-1.0);
    s.set_pack_misty(true);
    s.set_pack_loading(true);
    s.set_pack_open(true);

    // 1. Les versions du modpack
    let a_lister = projet.clone();
    let versions = app
        .bg(async move { modpack::versions_disponibles(&a_lister).await })
        .await;
    let versions = match versions {
        Ok(v) if !v.is_empty() => v,
        Ok(_) => {
            s.set_pack_open(false);
            dialogs::erreur(
                app,
                &loc::t("Profil_ModpackImpossible"),
                &loc::t("Erreur_ModpackSansVersion"),
            )
            .await;
            return false;
        }
        Err(e) => {
            s.set_pack_open(false);
            dialogs::erreur(app, &loc::t("Profil_ModpackImpossible"), &format!("{e:#}")).await;
            return false;
        }
    };
    let items: Vec<PackVersion> = versions
        .iter()
        .map(|v| PackVersion {
            name: v.nom.clone().into(),
            mc: v.mc.clone().into(),
            loader: v.loader.clone().into(),
            size: taille_lisible(v.taille).into(),
            date: v.date.clone().into(),
            kind: v.type_.clone().into(),
            current: false,
            misty: client::compatible(&v.mc, &v.loader),
        })
        .collect();
    s.set_pack_versions(modele(items));
    // la plus récente version stable, sinon la plus récente
    let defaut = versions
        .iter()
        .position(|v| v.type_ == "release")
        .unwrap_or(0);
    s.set_pack_version_index(defaut as i32);
    s.set_pack_loading(false);

    // 2. Installer ou annuler
    let (tx, rx) = futures::channel::oneshot::channel();
    app.profiles.borrow_mut().choix_pack = Some(tx);
    if !rx.await.unwrap_or(false) {
        s.set_pack_open(false);
        return false;
    }
    let Some(version) = versions
        .get(s.get_pack_version_index().max(0) as usize)
        .cloned()
    else {
        s.set_pack_open(false);
        return false;
    };

    // 3. L'installation, dans la même fenêtre
    s.set_pack_status(loc::t("Commun_Preparation").into());
    s.set_pack_installing(true);
    let progression = progression_pack(app);
    let version_id = Some(version.id);
    let (arret, registre) = futures::future::AbortHandle::new_pair();
    app.profiles.borrow_mut().arret_pack = Some(arret);
    let resultat =
        app.bg(async move {
            modpack::installer(&projet, version_id, progression, Some(registre)).await
        })
        .await;
    app.profiles.borrow_mut().arret_pack = None;
    s.set_pack_installing(false);
    s.set_pack_open(false);

    match resultat {
        Ok(mut r) => {
            // la case « Ajouter Mistly Client » de la fenêtre
            if client::compatible(&r.instance.version_mc, &r.instance.loader) {
                r.instance.misty_client = Some(s.get_pack_misty());
                let _ = instances::sauver(&r.instance);
            }
            super::instance::ouvrir(app, r.instance.clone());
            apres_import(app, &r).await;
            true
        }
        Err(e) if e.to_string() == modpack::ANNULEE => false,
        Err(e) => {
            dialogs::erreur(app, &loc::t("Profil_ModpackImpossible"), &format!("{e:#}")).await;
            false
        }
    }
}

/// Avancement « 12/150 » à la fin d'une étape (téléchargement des fichiers), -1 sans compteur.
fn fraction(texte: &str) -> f32 {
    let Some(dernier) = texte.split_whitespace().last() else {
        return -1.0;
    };
    let dernier = dernier.trim_matches(|c: char| !c.is_ascii_digit() && c != '/');
    match dernier.split_once('/') {
        Some((a, b)) => match (a.parse::<f32>(), b.parse::<f32>()) {
            (Ok(a), Ok(b)) if b > 0.0 => (a / b).clamp(0.0, 1.0),
            _ => -1.0,
        },
        None => -1.0,
    }
}

/// Avancement de l'installation ou de la mise à jour, dans sa fenêtre : l'étape et sa barre.
fn progression_pack(app: &App) -> misty_core::Progress {
    app.progression(|ui, texte| {
        let s = ui.global::<ProfilesState>();
        s.set_pack_progress(fraction(&texte));
        s.set_pack_status(texte.into());
    })
}

/// Mise à jour du modpack d'un profil, dans la fenêtre d'installation : ses versions (l'actuelle
/// marquée), le récapitulatif, puis l'avancement avec sa barre et Annuler. Les mondes, les options
/// et ce que le joueur a ajouté restent.
pub async fn mettre_a_jour_modpack(app: &Rc<App>, inst: Instance) {
    let s = p(app);
    s.set_pack_title(inst.nom.clone().into());
    s.set_pack_author(
        inst.modpack_version
            .as_ref()
            .map(|v| loc::tf("Pack_VersionActuelle", &[v]))
            .unwrap_or_default()
            .into(),
    );
    s.set_pack_description(SharedString::new());
    s.set_pack_versions(modele(Vec::<PackVersion>::new()));
    s.set_pack_installing(false);
    s.set_pack_update(true);
    s.set_pack_progress(-1.0);
    s.set_pack_loading(true);
    s.set_pack_open(true);

    let i = inst.clone();
    let resultat = app
        .bg(async move {
            let versions = modpack::versions_du_profil(&i).await?;
            let actuelle = modpack::version_installee(&i).await;
            anyhow::Ok((versions, actuelle))
        })
        .await;
    let (versions, actuelle) = match resultat {
        Ok((v, a)) if !v.is_empty() => (v, a),
        Ok(_) => {
            s.set_pack_open(false);
            dialogs::erreur(
                app,
                &loc::t("Pack_MajImpossible"),
                &loc::t("Erreur_ModpackSansVersion"),
            )
            .await;
            return;
        }
        Err(e) => {
            s.set_pack_open(false);
            dialogs::erreur(app, &loc::t("Pack_MajImpossible"), &format!("{e:#}")).await;
            return;
        }
    };
    let items: Vec<PackVersion> = versions
        .iter()
        .map(|v| PackVersion {
            name: v.nom.clone().into(),
            mc: v.mc.clone().into(),
            loader: v.loader.clone().into(),
            size: taille_lisible(v.taille).into(),
            date: v.date.clone().into(),
            kind: v.type_.clone().into(),
            current: actuelle.as_deref() == Some(v.id.as_str()),
            misty: client::compatible(&v.mc, &v.loader),
        })
        .collect();
    s.set_pack_versions(modele(items));
    // la plus récente version stable
    let defaut = versions
        .iter()
        .position(|v| v.type_ == "release")
        .unwrap_or(0);
    s.set_pack_version_index(defaut as i32);
    s.set_pack_loading(false);

    let (tx, rx) = futures::channel::oneshot::channel();
    app.profiles.borrow_mut().choix_pack = Some(tx);
    if !rx.await.unwrap_or(false) {
        s.set_pack_open(false);
        return;
    }
    let Some(version) = versions
        .get(s.get_pack_version_index().max(0) as usize)
        .cloned()
    else {
        s.set_pack_open(false);
        return;
    };

    s.set_pack_status(loc::t("Commun_Preparation").into());
    s.set_pack_installing(true);
    let progression = progression_pack(app);
    let (arret, registre) = futures::future::AbortHandle::new_pair();
    app.profiles.borrow_mut().arret_pack = Some(arret);
    misty_core::systeme::journal::info(&format!(
        "Mise à jour du modpack {} vers {}",
        inst.nom, version.libelle
    ));
    let (i, id) = (inst.clone(), version.id.clone());
    let resultat = app
        .bg(async move { modpack::mettre_a_jour(&i, id, progression, Some(registre)).await })
        .await;
    app.profiles.borrow_mut().arret_pack = None;
    s.set_pack_installing(false);
    s.set_pack_open(false);
    match resultat {
        Ok(r) => {
            super::instance::ouvrir(app, r.instance.clone());
            avertir_inconnus(app, &r).await;
            if !r.bloques.is_empty() {
                proposer_telechargements_manuels(app, &r).await;
            } else {
                dialogs::info(
                    app,
                    &loc::t("Pack_MajFaite"),
                    &loc::tf("Pack_MajFaite_Texte", &[&inst.nom, &version.libelle]),
                )
                .await;
            }
        }
        Err(e) => {
            // le profil a pu changer à moitié : on le relit tel qu'il est sur le disque
            if let Some(i) = instances::trouver(&inst.id) {
                super::instance::ouvrir(app, i);
            }
            if e.to_string() == modpack::ANNULEE {
                dialogs::info(
                    app,
                    &loc::t("Pack_MajAnnulee"),
                    &loc::t("Pack_MajAnnulee_Texte"),
                )
                .await;
            } else {
                dialogs::erreur(app, &loc::t("Pack_MajImpossible"), &format!("{e:#}")).await;
            }
        }
    }
}

/// Import d'un modpack : depuis un fichier (.mrpack Modrinth ou .zip CurseForge) ou depuis un
/// code de partage.
async fn importer_modpack(app: &Rc<App>) {
    let Some(choix) = dialogs::choisir(
        app,
        &loc::t("Profil_ImporterModpack"),
        &loc::t("Code_Choix_Texte"),
        &[loc::t("Code_DepuisFichier"), loc::t("Code_DepuisCode")],
    )
    .await
    else {
        return;
    };
    if choix == 1 {
        importer_code(app).await;
        return;
    }
    let Some(fichier) = dialogs::choisir_fichier(
        &loc::t("Profil_ImporterTitre"),
        &loc::t("Profil_ImporterFiltre"),
        &["mrpack", "zip"],
    )
    .await
    else {
        return;
    };
    let nom = fichier
        .file_stem()
        .map(|n| n.to_string_lossy().to_uppercase())
        .unwrap_or_default();
    let s = p(app);
    s.set_wait_title(nom.into());
    s.set_wait_text(loc::t("Commun_Preparation").into());
    s.set_waiting(true);

    let progression =
        app.progression(|ui, texte| ui.global::<ProfilesState>().set_wait_text(texte.into()));
    let resultat = app
        .bg(async move { modpack::importer_fichier(&fichier, progression).await })
        .await;
    s.set_waiting(false);
    fin_import(app, resultat).await;
}

/// Import d'un profil partagé par un ami avec un code (valable 24 h).
async fn importer_code(app: &Rc<App>) {
    let mut message = loc::t("Code_Saisie_Texte");
    let code = loop {
        let Some(texte) = dialogs::saisir(
            app,
            &loc::t("Code_Saisie_Titre"),
            &message,
            "AB3K-7MNP",
            &loc::t("Code_Importer"),
        )
        .await
        else {
            return;
        };
        match misty_core::contenu::code::normaliser(&texte) {
            Some(c) => break c,
            None => message = loc::t("Code_Invalide"),
        }
    };
    let s = p(app);
    s.set_wait_title(code.clone().into());
    s.set_wait_text(loc::t("Commun_Preparation").into());
    s.set_waiting(true);
    let progression =
        app.progression(|ui, texte| ui.global::<ProfilesState>().set_wait_text(texte.into()));
    let resultat = app
        .bg(async move { misty_core::contenu::code::importer(&code, progression).await })
        .await;
    s.set_waiting(false);
    fin_import(app, resultat).await;
}

async fn fin_import(app: &Rc<App>, resultat: anyhow::Result<modpack::Resultat>) {
    match resultat {
        Ok(r) => {
            super::instance::ouvrir(app, r.instance.clone());
            apres_import(app, &r).await;
        }
        Err(e) => {
            dialogs::erreur(app, &loc::t("Profil_ModpackImpossible"), &format!("{e:#}")).await;
        }
    }
}

/// Après l'installation d'un modpack : mods inconnus, fichiers qui manquent, téléchargements
/// manuels.
pub async fn apres_import(app: &Rc<App>, r: &modpack::Resultat) {
    avertir_inconnus(app, r).await;
    if !r.indisponibles.is_empty() {
        dialogs::info(
            app,
            &loc::t("Code_Indisponibles_Titre"),
            &loc::tf(
                "Code_Indisponibles_Texte",
                &[&r.indisponibles.len(), &liste_courte(&r.indisponibles)],
            ),
        )
        .await;
    }
    if !r.bloques.is_empty() {
        proposer_telechargements_manuels(app, r).await;
    }
}

/// « • a.jar » par ligne, 12 au plus.
fn liste_courte(chemins: &[String]) -> String {
    let mut l: Vec<String> = chemins
        .iter()
        .take(12)
        .map(|c| format!("• {}", misty_core::contenu::code::nom_fichier(c)))
        .collect();
    if chemins.len() > 12 {
        l.push(loc::tf("Manuel_Autres", &[&(chemins.len() - 12)]));
    }
    l.join("\n")
}

/// Des mods du pack ne sont ni sur Modrinth ni sur CurseForge : on prévient (ils peuvent contenir
/// un virus) et on propose de les supprimer avant de jouer.
async fn avertir_inconnus(app: &Rc<App>, r: &modpack::Resultat) {
    if r.inconnus.is_empty() {
        return;
    }
    let supprimer = dialogs::confirmer(
        app,
        &loc::t("Inconnus_Titre"),
        &loc::tf(
            "Inconnus_Texte",
            &[&r.inconnus.len(), &liste_courte(&r.inconnus)],
        ),
        Some(&loc::t("Inconnus_Supprimer")),
        Some(&loc::t("Inconnus_Garder")),
        true,
    )
    .await;
    if supprimer {
        modpack::supprimer_inconnus(&r.instance, &r.inconnus);
        misty_core::systeme::journal::info(&format!(
            "Unknown mods removed from {}: {}",
            r.instance.nom,
            r.inconnus.join(", ")
        ));
    } else {
        misty_core::systeme::journal::info(&format!(
            "Unknown mods kept in {}: {}",
            r.instance.nom,
            r.inconnus.join(", ")
        ));
    }
}

/// Certains auteurs CurseForge interdisent le téléchargement par des applications tierces : on
/// ouvre leurs pages de téléchargement une par une dans le navigateur (chacune lance son
/// téléchargement d'elle-même), et on range chaque fichier dans le profil dès qu'il arrive dans
/// le dossier Téléchargements, comme Prism Launcher.
pub async fn proposer_telechargements_manuels(app: &Rc<App>, r: &modpack::Resultat) {
    let mut liste: Vec<String> = r
        .bloques
        .iter()
        .take(12)
        .map(|b| format!("• {}", b.nom))
        .collect();
    if r.bloques.len() > 12 {
        liste.push(loc::tf("Manuel_Autres", &[&(r.bloques.len() - 12)]));
    }
    let ouvrir = dialogs::confirmer(
        app,
        &loc::t("Manuel_Titre"),
        &format!(
            "{}\n\n{}",
            loc::tf("Manuel_Texte_Auto", &[&r.bloques.len(), &liste.join("\n")]),
            loc::t("Manuel_Auto_Pages")
        ),
        Some(&loc::t("Manuel_Ouvrir")),
        Some(&loc::t("Commun_PlusTard")),
        false,
    )
    .await;
    if !ouvrir {
        return;
    }
    let Some(telechargements) = dirs::download_dir() else {
        for b in &r.bloques {
            system_info::ouvrir_lien(&b.page);
        }
        system_info::ouvrir_dossier(&r.instance.dossier());
        return;
    };
    suivre_telechargements_manuels(app, r, telechargements).await;
}

/// La fenêtre des téléchargements manuels : une page à la fois (la suivante s'ouvre quand le
/// fichier précédent est arrivé, ou au bout de 45 s, pour que le navigateur ne bloque pas une
/// rafale d'onglets), l'état de chaque fichier, et le rangement dans le profil dès qu'il arrive
/// (20 minutes au plus en tout).
async fn suivre_telechargements_manuels(
    app: &Rc<App>,
    r: &modpack::Resultat,
    telechargements: std::path::PathBuf,
) {
    let s = p(app);
    let bloques = r.bloques.clone();
    // 0 en attente, 1 page ouverte, 2 téléchargement, 3 rangé
    let mut etats = vec![0i32; bloques.len()];
    let afficher = |etats: &[i32]| {
        let items: Vec<crate::ManualItem> = bloques
            .iter()
            .zip(etats)
            .map(|(b, e)| crate::ManualItem {
                name: b.nom.clone().into(),
                status: *e,
            })
            .collect();
        s.set_manual_items(modele(items));
        s.set_manual_done(etats.iter().filter(|e| **e == 3).count() as i32);
        // le titre nomme le fichier attendu (le premier dont la page est ouverte)
        let attendu = etats
            .iter()
            .position(|e| *e == 1 || *e == 2)
            .or_else(|| etats.iter().position(|e| *e < 3));
        s.set_manual_title(
            match attendu {
                Some(i) => loc::tf("Manuel_EnAttente", &[&bloques[i].nom]),
                None => loc::t("Manuel_Ranges"),
            }
            .into(),
        );
    };
    let fermee = Rc::new(std::cell::Cell::new(false));
    let f = fermee.clone();
    s.on_manual_close(move || f.set(true));
    let pages: Vec<String> = bloques.iter().map(|b| b.page.clone()).collect();
    s.on_manual_open_page(move |i| {
        if let Some(page) = pages.get(i as usize) {
            system_info::ouvrir_lien(page);
        }
    });
    let d = telechargements.clone();
    s.on_manual_folder(move || system_info::ouvrir_dossier(&d));

    let mut a_ouvrir: std::collections::VecDeque<usize> = (0..bloques.len()).collect();
    let ouvrir_suivante = |etats: &mut [i32], a_ouvrir: &mut std::collections::VecDeque<usize>| {
        while let Some(i) = a_ouvrir.pop_front() {
            if etats[i] == 0 {
                system_info::ouvrir_lien(&bloques[i].page);
                etats[i] = 1;
                break;
            }
        }
    };
    ouvrir_suivante(&mut etats, &mut a_ouvrir);
    afficher(&etats);
    s.set_manual_open(true);
    let mut attente_page = 0u32;
    let mut fini = false;
    for _ in 0..400 {
        if fermee.get() {
            break;
        }
        let (d, b) = (telechargements.clone(), bloques.clone());
        let nouveaux: Vec<u8> = app
            .bg(async move {
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                let restants = modpack::ranger_telecharges(&d, &b);
                b.iter()
                    .map(|x| {
                        if restants.iter().any(|r| r.fichier == x.fichier) {
                            modpack::etat_telechargement(&d, x)
                        } else {
                            2
                        }
                    })
                    .collect()
            })
            .await;
        let mut arrive = false;
        for (e, n) in etats.iter_mut().zip(nouveaux) {
            let nouvel = match n {
                2 => 3,
                1 => 2,
                _ => *e,
            };
            if nouvel == 3 && *e != 3 {
                arrive = true;
            }
            *e = nouvel;
        }
        if etats.iter().all(|e| *e == 3) {
            fini = true;
            afficher(&etats);
            break;
        }
        attente_page += 2;
        if arrive || attente_page >= 45 {
            attente_page = 0;
            ouvrir_suivante(&mut etats, &mut a_ouvrir);
        }
        afficher(&etats);
    }
    s.set_manual_open(false);
    if fini {
        dialogs::info(
            app,
            &loc::t("Manuel_Ranges"),
            &loc::tf("Manuel_Ranges_Texte", &[&r.instance.nom]),
        )
        .await;
    } else if !fermee.get() {
        system_info::ouvrir_dossier(&r.instance.dossier());
    }
}
