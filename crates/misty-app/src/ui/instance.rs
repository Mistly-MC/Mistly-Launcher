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
//! Détail d'un profil : contenu installé (mods, packs, datapacks, shaders) et explorateur Modrinth / CurseForge.

use super::{browser, dialogs, images, lancer, maj_ligne, modele, modele_textes, App};
use crate::{BadgeItem, ContentDetail, ContentItem, InstanceState};
use misty_core::contenu::catalogue::{ProjetDistant, MODRINTH};
use misty_core::contenu::content::{self, ContenuInstalle, MajDispo};
use misty_core::contenu::{fiche, modrinth};
use misty_core::minecraft::instances::{self, Instance};
use misty_core::systeme::reglages;
use misty_core::{contenu::export, minecraft::client, systeme::loc, systeme::system_info};
use slint::{Color, ComponentHandle, ModelRc};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

#[derive(Default)]
pub struct Etat {
    pub instance: Option<Instance>,
    contenus: Vec<ContenuInstalle>,
    /// Index (dans `contenus`) des lignes affichées
    visibles: Vec<usize>,
    filtre_type: String,
    types: Vec<String>,
    modele: Option<ModelRc<ContentItem>>,
    /// Empreinte des dossiers au dernier chargement (voir surveiller)
    empreinte: u64,
    /// Chargement de la liste en cours
    chargement: bool,
    /// Mises à jour disponibles (chemin relatif → version), cherchées à l'ouverture du profil
    majs: HashMap<String, MajDispo>,
    /// Fichiers en cours de mise à jour (chemins relatifs)
    majs_en_cours: HashSet<String>,
    /// Contenus cochés pour une action groupée (chemins relatifs sans « .disabled »)
    selection: HashSet<String>,
    /// Version choisie pour la prochaine installation depuis Découvrir (None : la meilleure)
    version_choisie: Option<String>,
    /// Page web du contenu dont la fiche est ouverte
    fiche_page: Option<String>,
    /// Numéro de la dernière fiche ouverte (une réponse plus ancienne est ignorée)
    fiche_jeton: u64,
}

/// Clé d'un contenu dans la sélection : son chemin relatif, le même qu'il soit activé ou non.
fn cle_selection(inst: &Instance, c: &ContenuInstalle) -> String {
    let rel = content::relatif(inst, &c.chemin_fichier);
    rel.strip_suffix(".disabled").unwrap_or(&rel).to_string()
}

fn s(app: &App) -> InstanceState<'_> {
    app.ui.global::<InstanceState>()
}

fn instance(app: &App) -> Option<Instance> {
    app.instance.borrow().instance.clone()
}

pub fn installer(app: &Rc<App>) {
    let st = s(app);
    let a = app.clone();
    st.on_back(move || super::profiles::rafraichir(&a));
    let a = app.clone();
    st.on_play(move || {
        if let Some(i) = instance(&a) {
            super::profiles::jouer(&a, i);
        }
    });
    let a = app.clone();
    st.on_update_pack(move || {
        let a = a.clone();
        lancer(async move { mettre_a_jour_pack(&a).await });
    });
    let a = app.clone();
    st.on_folder(move || {
        if let Some(i) = instance(&a) {
            system_info::ouvrir_dossier(&i.dossier());
        }
    });
    let a = app.clone();
    st.on_misty_toggled(move |on| {
        let mut e = a.instance.borrow_mut();
        if let Some(inst) = e.instance.as_mut() {
            inst.misty_client = Some(on);
            let _ = instances::sauver(inst);
        }
    });
    let a = app.clone();
    st.on_pack_toggled(move |on| {
        let mut e = a.instance.borrow_mut();
        if let Some(inst) = e.instance.as_mut() {
            inst.pack_optimisation = Some(on);
            let _ = instances::sauver(inst);
        }
    });
    let a = app.clone();
    st.on_export(move || {
        let a = a.clone();
        lancer(async move { exporter(&a).await });
    });
    let a = app.clone();
    st.on_change_icon(move || {
        let a = a.clone();
        lancer(async move { changer_icone(&a).await });
    });
    let a = app.clone();
    st.on_rename(move || {
        if let Some(i) = instance(&a) {
            s(&a).set_rename_text(i.nom.into());
            s(&a).set_renaming(true);
        }
    });
    let a = app.clone();
    st.on_rename_ok(move || {
        let nom = s(&a).get_rename_text().trim().to_string();
        if !nom.is_empty() {
            let mut i = a.instance.borrow_mut();
            if let Some(inst) = i.instance.as_mut() {
                inst.nom = nom;
                let _ = instances::sauver(inst);
            }
        }
        s(&a).set_renaming(false);
        maj_en_tete(&a);
    });
    let a = app.clone();
    st.on_delete(move || {
        let a = a.clone();
        lancer(async move {
            let Some(i) = instance(&a) else { return };
            if super::profiles::supprimer(&a, &i).await {
                super::profiles::rafraichir(&a);
            }
        });
    });
    let a = app.clone();
    st.on_tab_changed(move |t| {
        if t == 1 {
            if let Some(i) = instance(&a) {
                browser::configurer_instance(&a, i);
            }
        } else {
            let a = a.clone();
            lancer(async move { charger_contenu(&a).await });
        }
    });
    let a = app.clone();
    st.on_filter_changed(move |i| {
        let t = a
            .instance
            .borrow()
            .types
            .get(i as usize)
            .cloned()
            .unwrap_or_default();
        a.instance.borrow_mut().filtre_type = t;
        appliquer_filtre(&a);
    });
    let a = app.clone();
    st.on_filter_text_changed(move |_| appliquer_filtre(&a));
    let a = app.clone();
    st.on_sort_changed(move |i| {
        reglages::modifier(|r| r.tri_contenu = i);
        appliquer_filtre(&a);
    });
    let a = app.clone();
    st.on_open_detail(move |i| ouvrir_fiche(&a, i as usize));
    let a = app.clone();
    st.on_open_detail_page(move || {
        if let Some(page) = a.instance.borrow().fiche_page.clone() {
            system_info::ouvrir_lien(&page);
        }
    });
    let a = app.clone();
    st.on_toggle(move |i| {
        let a = a.clone();
        lancer(async move { basculer(&a, i as usize).await });
    });
    let a = app.clone();
    st.on_remove(move |i| {
        let a = a.clone();
        lancer(async move { supprimer_contenu(&a, i as usize).await });
    });
    let a = app.clone();
    st.on_select(move |ligne| {
        let cle = {
            let e = a.instance.borrow();
            let (Some(inst), Some(&i)) = (e.instance.as_ref(), e.visibles.get(ligne as usize))
            else {
                return;
            };
            e.contenus.get(i).map(|c| cle_selection(inst, c))
        };
        if let Some(cle) = cle {
            {
                let mut e = a.instance.borrow_mut();
                if !e.selection.remove(&cle) {
                    e.selection.insert(cle);
                }
            }
            appliquer_filtre(&a);
        }
    });
    let a = app.clone();
    st.on_select_all(move |tout| {
        {
            let mut e = a.instance.borrow_mut();
            if tout {
                let cles: Vec<String> = match e.instance.as_ref() {
                    Some(inst) => e
                        .visibles
                        .iter()
                        .filter_map(|&i| e.contenus.get(i))
                        .map(|c| cle_selection(inst, c))
                        .collect(),
                    None => Vec::new(),
                };
                e.selection.extend(cles);
            } else {
                e.selection.clear();
            }
        }
        appliquer_filtre(&a);
    });
    let a = app.clone();
    st.on_selection_action(move |action| {
        let a = a.clone();
        lancer(async move { agir_sur_selection(&a, action).await });
    });
    let a = app.clone();
    st.on_update_item(move |i| {
        let a = a.clone();
        lancer(async move {
            if let Some((_, contenu)) = contenu_affiche(&a, i as usize) {
                mettre_a_jour(&a, vec![contenu]).await;
            }
        });
    });
    let a = app.clone();
    st.on_change_version(move |i| {
        let a = a.clone();
        lancer(async move { changer_version(&a, i as usize).await });
    });
    let a = app.clone();
    st.on_update_all(move || {
        let a = a.clone();
        lancer(async move {
            let liste: Vec<ContenuInstalle> = {
                let e = a.instance.borrow();
                let Some(inst) = e.instance.as_ref() else {
                    return;
                };
                e.contenus
                    .iter()
                    .filter(|c| {
                        e.majs
                            .contains_key(&content::relatif(inst, &c.chemin_fichier))
                    })
                    .cloned()
                    .collect()
            };
            if liste.is_empty() {
                return;
            }
            // une mise à jour peut casser un modpack : on demande d'abord
            let ok = dialogs::confirmer(
                &a,
                &loc::t("Instance_ToutMettreAJour"),
                &loc::tf(
                    "Instance_ToutMettreAJour_Texte",
                    &[&liste.len().to_string()],
                ),
                Some(&loc::t("Instance_ToutMettreAJour")),
                None,
                false,
            )
            .await;
            if ok {
                mettre_a_jour(&a, liste).await;
            }
        });
    });

    // Fichiers ajoutés à la main (glissés dans le dossier mods, etc.) : la liste se recharge seule
    let a = Rc::downgrade(app);
    let minuterie = slint::Timer::default();
    minuterie.start(
        slint::TimerMode::Repeated,
        std::time::Duration::from_secs(2),
        move || {
            if let Some(a) = a.upgrade() {
                surveiller(&a);
            }
        },
    );
    std::mem::forget(minuterie);
}

/// Page du profil ouverte sur son contenu : recharge la liste si les dossiers ont changé.
fn surveiller(app: &Rc<App>) {
    if app.ui.global::<crate::AppState>().get_page() != super::page::INSTANCE
        || s(app).get_tab() != 0
    {
        return;
    }
    let Some(inst) = instance(app) else { return };
    if app.instance.borrow().chargement {
        return;
    }
    app.instance.borrow_mut().chargement = true;
    let a = app.clone();
    lancer(async move {
        let i = inst.clone();
        let empreinte = a.bloquant(move || content::empreinte(&i)).await;
        let change = instance(&a).map(|x| x.id) == Some(inst.id.clone())
            && empreinte != a.instance.borrow().empreinte;
        a.instance.borrow_mut().chargement = false;
        if change {
            charger_contenu(&a).await;
        }
    });
}

/// Met à jour le modpack du profil, dans la fenêtre des modpacks (voir
/// profiles::mettre_a_jour_modpack).
async fn mettre_a_jour_pack(app: &Rc<App>) {
    let Some(inst) = instance(app) else { return };
    super::profiles::mettre_a_jour_modpack(app, inst).await;
}

/// Affiche un profil (appelé à chaque ouverture de la page).
pub fn ouvrir(app: &Rc<App>, inst: Instance) {
    {
        let mut e = app.instance.borrow_mut();
        e.instance = Some(inst);
        e.majs.clear();
        e.majs_en_cours.clear();
        e.selection.clear();
    }
    let st = s(app);
    st.set_updating_all(false);
    st.set_renaming(false);
    st.set_status("".into());
    st.set_tab(0);
    st.set_filter_text("".into());
    maj_en_tete(app);
    construire_tris(app);
    s(app).set_detail_open(false);
    construire_filtres(app);
    browser::oublier_instance(app); // l'explorateur sera reconfiguré à la première ouverture de l'onglet
    super::naviguer(app, super::page::INSTANCE);
    let a = app.clone();
    lancer(async move {
        charger_contenu(&a).await;
        verifier_majs(&a).await;
    });
}

/// Cherche les mises à jour du contenu et le côté client / serveur des mods (en arrière-plan).
async fn verifier_majs(app: &Rc<App>) {
    let Some(inst) = instance(app) else { return };
    let contenus = app.instance.borrow().contenus.clone();
    if contenus.is_empty() {
        return;
    }
    let i = inst.clone();
    let resultat = app
        .bg(async move { content::verifier(&i, contenus).await })
        .await;
    if instance(app).map(|x| x.id) != Some(inst.id) {
        return; // un autre profil a été ouvert entre-temps
    }
    match resultat {
        Ok((majs, contenus)) => {
            {
                let mut e = app.instance.borrow_mut();
                e.majs = majs;
                // métadonnées complétées (client / serveur), si la liste n'a pas changé entre-temps
                if e.contenus.len() == contenus.len()
                    && e.contenus
                        .iter()
                        .zip(&contenus)
                        .all(|(a, b)| a.chemin_fichier == b.chemin_fichier)
                {
                    e.contenus = contenus;
                }
            }
            appliquer_filtre(app);
        }
        Err(e) => misty_core::systeme::journal::info(&format!(
            "Recherche des mises à jour impossible : {e:#}"
        )),
    }
}

/// Installe les mises à jour connues de ces fichiers, l'un après l'autre.
async fn mettre_a_jour(app: &Rc<App>, liste: Vec<ContenuInstalle>) {
    let Some(inst) = instance(app) else { return };
    let taches: Vec<(ContenuInstalle, String, MajDispo)> = {
        let mut e = app.instance.borrow_mut();
        let taches: Vec<_> = liste
            .into_iter()
            .filter_map(|c| {
                let rel = content::relatif(&inst, &c.chemin_fichier);
                let maj = e.majs.get(&rel)?.clone();
                (!e.majs_en_cours.contains(&rel)).then_some((c, rel, maj))
            })
            .collect();
        e.majs_en_cours
            .extend(taches.iter().map(|(_, r, _)| r.clone()));
        taches
    };
    if taches.is_empty() {
        return;
    }
    let tout = taches.len() > 1;
    if tout {
        s(app).set_updating_all(true);
    }
    appliquer_filtre(app);

    let mut erreurs = Vec::new();
    let mut faits = Vec::new();
    for (contenu, rel, maj) in taches {
        let progression =
            app.progression(|ui, texte| ui.global::<InstanceState>().set_status(texte.into()));
        let (i, c, m) = (inst.clone(), contenu.clone(), maj.clone());
        let resultat = app
            .bg(async move { content::mettre_a_jour(&i, &c, &m, Some(progression)).await })
            .await;
        if instance(app).map(|x| x.id) != Some(inst.id.clone()) {
            return; // profil fermé : la liste sera relue à la prochaine ouverture
        }
        {
            let mut e = app.instance.borrow_mut();
            e.majs_en_cours.remove(&rel);
            if resultat.is_ok() {
                e.majs.remove(&rel);
            }
        }
        match resultat {
            Ok(_) => faits.push(contenu.titre()),
            Err(e) => erreurs.push(format!("{} : {e:#}", contenu.titre())),
        }
    }
    s(app).set_updating_all(false);

    let i = inst.clone();
    let contenus = app.bloquant(move || content::lister(&i)).await;
    app.instance.borrow_mut().contenus = contenus;
    appliquer_filtre(app);
    s(app).set_status(
        match faits.len() {
            0 => String::new(),
            1 => loc::tf("Instance_MisAJour", &[&faits[0]]),
            n => loc::tf("Instance_MisAJourN", &[&n]),
        }
        .into(),
    );
    if !erreurs.is_empty() {
        dialogs::erreur(
            app,
            &loc::t("Instance_MajImpossible"),
            &erreurs.join("\n\n"),
        )
        .await;
    }
}

/// Remplace un contenu de la liste par une autre de ses versions (compatibles avec le profil),
/// choisie par le joueur : revenir à une version plus ancienne, ou prendre une bêta.
async fn changer_version(app: &Rc<App>, ligne: usize) {
    let Some((_, contenu)) = contenu_affiche(app, ligne) else {
        return;
    };
    let Some(inst) = instance(app) else { return };
    let Some(meta) = contenu.meta.clone() else {
        return;
    };
    let Some(project_id) = meta.project_id.clone() else {
        return;
    };
    let rel = content::relatif(&inst, &contenu.chemin_fichier);
    if app.instance.borrow().majs_en_cours.contains(&rel) {
        return;
    }
    s(app).set_status(loc::t("Instance_RechercheVersions").into());
    let (i2, source, p2, t2) = (
        inst.clone(),
        meta.source().to_string(),
        project_id.clone(),
        contenu.type_.clone(),
    );
    let versions = app
        .bg(async move { content::versions_compatibles(&i2, &source, &p2, &t2).await })
        .await;
    s(app).set_status("".into());
    let versions: Vec<_> = match versions {
        Ok(v) => v.into_iter().take(60).collect(),
        Err(e) => {
            dialogs::erreur(app, &loc::t("Instance_ChangerVersion"), &format!("{e:#}")).await;
            return;
        }
    };
    if versions.is_empty() {
        dialogs::info(
            app,
            &loc::t("Instance_ChangerVersion"),
            &loc::tf(
                "Instance_AucuneVersion",
                &[&contenu.titre(), &inst.version_mc, &inst.loader],
            ),
        )
        .await;
        return;
    }
    let actuelle = meta.version_id.clone().unwrap_or_default();
    let libelles: Vec<String> = versions
        .iter()
        .map(|v| {
            let mut l = v.nom.clone();
            if !v.stable {
                l = format!("{l}  ·  {}", loc::t("Decouvrir_Beta"));
            }
            if v.id == actuelle {
                l = format!("{l}  ·  {}", loc::t("Instance_VersionInstallee"));
            }
            l
        })
        .collect();
    let Some(choix) = dialogs::choisir(
        app,
        &loc::t("Instance_ChangerVersion"),
        &loc::tf(
            "Decouvrir_ChoisirVersion_Texte",
            &[&contenu.titre(), &inst.version_mc, &inst.loader],
        ),
        &libelles,
    )
    .await
    else {
        return;
    };
    let Some(v) = versions.get(choix) else { return };
    if v.id == actuelle {
        return;
    }
    // même chemin qu'une mise à jour : l'ancien fichier est remplacé, l'état activé / désactivé
    // est gardé
    let avant = app.instance.borrow_mut().majs.insert(
        rel.clone(),
        MajDispo {
            version_id: v.id.clone(),
            version_nom: v.nom.clone(),
        },
    );
    mettre_a_jour(app, vec![contenu]).await;
    // échec : la vraie mise à jour connue (s'il y en avait une) reprend sa place
    let mut e = app.instance.borrow_mut();
    if e.majs.get(&rel).is_some_and(|m| m.version_id == v.id) {
        match avant {
            Some(m) => e.majs.insert(rel, m),
            None => e.majs.remove(&rel),
        };
        drop(e);
        appliquer_filtre(app);
    }
}

pub fn langue_changee(app: &Rc<App>) {
    if instance(app).is_none() {
        return;
    }
    construire_filtres(app);
    construire_tris(app);
    appliquer_filtre(app);
}

/// Choix du tri de la liste (reconstruit au changement de langue).
fn construire_tris(app: &App) {
    let libelles: Vec<String> = [
        "Instance_Tri_NomAZ",
        "Instance_Tri_NomZA",
        "Instance_Tri_Plateforme",
        "Instance_Tri_ActifsDabord",
        "Instance_Tri_DesactivesDabord",
    ]
    .iter()
    .map(|c| loc::t(c))
    .collect();
    s(app).set_sorts(modele_textes(&libelles));
    s(app).set_sort_index(reglages::lire().tri_contenu);
}

/// Range les lignes affichées selon le tri choisi (le nom départage toujours).
fn trier(contenus: &[ContenuInstalle], visibles: &mut [usize], tri: i32) {
    // client, client + serveur, serveur, puis inconnu
    let rang_cote = |code: i32| match code {
        1 => 0,
        3 => 1,
        2 => 2,
        _ => 3,
    };
    let noms: HashMap<usize, String> = visibles
        .iter()
        .map(|&i| (i, contenus[i].titre().to_lowercase()))
        .collect();
    visibles.sort_by(|&a, &b| {
        let (ca, cb) = (&contenus[a], &contenus[b]);
        let nom = noms[&a].cmp(&noms[&b]);
        match tri {
            1 => nom.reverse(),
            2 => rang_cote(ca.environnement().code())
                .cmp(&rang_cote(cb.environnement().code()))
                .then(nom),
            3 => cb.actif().cmp(&ca.actif()).then(nom),
            4 => ca.actif().cmp(&cb.actif()).then(nom),
            _ => nom,
        }
    });
}

/// Ouvre la fiche d'un contenu : d'abord ce que dit le fichier, puis Modrinth / CurseForge.
fn ouvrir_fiche(app: &Rc<App>, ligne: usize) {
    let Some((_, c)) = contenu_affiche(app, ligne) else {
        return;
    };
    let (icone, a_icone) = app
        .instance
        .borrow()
        .modele
        .as_ref()
        .and_then(|m| slint::Model::row_data(m, ligne))
        .map(|l| (l.icon, l.has_icon))
        .unwrap_or_else(|| (images::vide(), false));
    let jeton = {
        let mut e = app.instance.borrow_mut();
        e.fiche_jeton += 1;
        e.fiche_page = None;
        e.fiche_jeton
    };
    let base = ContentDetail {
        title: c.titre().into(),
        file: c.nom_fichier().into(),
        icon: icone,
        has_icon: a_icone,
        side: c.environnement().code(),
        active: c.actif(),
        loading: true,
        ..Default::default()
    };
    s(app).set_detail(base.clone());
    s(app).set_detail_open(true);

    let a = app.clone();
    lancer(async move {
        let chemin = c.chemin_fichier.clone();
        let mut f = a.bloquant(move || fiche::locale(&chemin)).await;
        let a_jour = |a: &Rc<App>, f: &fiche::FicheContenu, chargement: bool| {
            if a.instance.borrow().fiche_jeton != jeton {
                return;
            }
            a.instance.borrow_mut().fiche_page = f.page.clone();
            s(a).set_detail(detail_depuis(&base, &c, f, chargement));
        };
        a_jour(&a, &f, c.meta.is_some());
        if let Some(meta) = c.meta.clone() {
            // sur le runtime tokio (reqwest) : hors de lui, l'appel réseau fait planter le launcher
            f = a.bg(async move { fiche::completer(f, &meta).await }).await;
            a_jour(&a, &f, false);
        }
    });
}

fn detail_depuis(
    base: &ContentDetail,
    c: &ContenuInstalle,
    f: &fiche::FicheContenu,
    chargement: bool,
) -> ContentDetail {
    let mut d = base.clone();
    if !f.titre.is_empty() && c.meta.is_none() {
        d.title = f.titre.clone().into();
    }
    d.version = f.version.clone().into();
    d.description = f.description.trim().to_string().into();
    d.authors = if f.auteurs.is_empty() {
        Default::default()
    } else {
        loc::tf("Fiche_Par", &[&f.auteurs.join(", ")]).into()
    };
    d.downloads = f
        .telechargements
        .map(|n| loc::tf("Fiche_Telechargements", &[&modrinth::formater_nombre(n)]))
        .unwrap_or_default()
        .into();
    d.categories = modele_textes(&f.categories);
    d.page = f.page.clone().unwrap_or_default().into();
    d.loading = chargement;
    d
}

fn maj_en_tete(app: &Rc<App>) {
    let Some(i) = instance(app) else { return };
    let st = s(app);
    st.set_name(i.nom.clone().into());

    let mut badges = vec![
        BadgeItem {
            text: i.version_mc.to_uppercase().into(),
            color: Color::from_rgb_u8(0x1C, 0x23, 0x35),
        },
        BadgeItem {
            text: format!(
                "{}{}",
                i.loader,
                i.loader_version
                    .as_ref()
                    .map(|v| format!(" {v}"))
                    .unwrap_or_default()
            )
            .to_uppercase()
            .into(),
            color: Color::from_rgb_u8(0x13, 0xB2, 0x4C),
        },
    ];
    if i.est_modpack() {
        badges.push(BadgeItem {
            text: format!("MODPACK {}", i.modpack_version.clone().unwrap_or_default())
                .to_uppercase()
                .into(),
            color: Color::from_rgb_u8(0x2F, 0x8C, 0xFF),
        });
    }
    st.set_badges(modele(badges));
    st.set_is_modpack(i.est_modpack());
    st.set_misty_available(client::compatible(&i.version_mc, &i.loader));
    st.set_misty_on(client::voulu(&i));
    st.set_pack_available(misty_core::minecraft::optimisation::existe(&i.loader));
    st.set_pack_on(i.pack_optimisation_voulu());

    st.set_has_icon(false);
    let (fichier, url, id) = (i.chemin_icone(), i.icone_url.clone(), i.id.clone());
    let a = app.clone();
    lancer(async move {
        let image = match images::depuis_fichier(&fichier, 160) {
            Some(img) => Some(img),
            None => match url {
                Some(u) => images::depuis_url(&a, &u).await,
                None => None,
            },
        };
        if instance(&a).map(|i| i.id) == Some(id) {
            if let Some(img) = image {
                s(&a).set_icon(img);
                s(&a).set_has_icon(true);
            }
        }
    });
}

/// Filter labels with the number of items of each type, e.g. "Mods (12)".
fn libelles_filtres(app: &App) -> Vec<String> {
    let e = app.instance.borrow();
    let avec_nombre = |libelle: String, nb: usize| {
        if nb > 0 {
            format!("{libelle} ({nb})")
        } else {
            libelle
        }
    };
    let mut libelles = vec![avec_nombre(loc::t("Instance_Tout"), e.contenus.len())];
    for (t, l) in types_profil() {
        libelles.push(avec_nombre(
            l,
            e.contenus.iter().filter(|c| c.type_ == t).count(),
        ));
    }
    libelles
}

/// Types du contenu d'un profil : ceux qu'on installe, plus les maps (dossiers de `saves`).
fn types_profil() -> Vec<(String, String)> {
    let mut types = content::types();
    types.push((content::MONDE.into(), loc::t("Type_Mondes")));
    types
}

/// Filtres par type (reconstruits au changement de langue).
fn construire_filtres(app: &Rc<App>) {
    let mut types = vec![String::new()];
    for (t, _) in types_profil() {
        types.push(t);
    }
    let libelles = libelles_filtres(app);
    let actuel = app.instance.borrow().filtre_type.clone();
    let index = types.iter().position(|t| *t == actuel).unwrap_or(0);
    s(app).set_filters(modele_textes(&libelles));
    s(app).set_filter_index(index as i32);
    let mut e = app.instance.borrow_mut();
    e.types = types;
    if index == 0 {
        e.filtre_type.clear();
    }
}

// ───────────────────────── Contenu installé ─────────────────────────

async fn charger_contenu(app: &Rc<App>) {
    let Some(i) = instance(app) else { return };
    let inst = i.clone();
    app.instance.borrow_mut().chargement = true;
    let (contenus, empreinte) = app
        .bloquant(move || (content::lister(&inst), content::empreinte(&inst)))
        .await;
    {
        let mut e = app.instance.borrow_mut();
        e.empreinte = empreinte;
        e.chargement = false;
    }
    let a_identifier = contenus.iter().any(|c| c.meta.is_none());
    app.instance.borrow_mut().contenus = contenus.clone();
    appliquer_filtre(app);

    // Identification des fichiers ajoutés à la main (nom + icône depuis Modrinth / CurseForge)
    if a_identifier {
        s(app).set_status(loc::t("Instance_Identification").into());
        let inst = i.clone();
        let resultat = app
            .bg(async move { content::identifier(&inst, contenus).await })
            .await;
        // hors-ligne : on garde les noms de fichiers
        if instance(app).map(|x| x.id) == Some(i.id.clone()) {
            if let Ok(c) = resultat {
                app.instance.borrow_mut().contenus = c;
                appliquer_filtre(app);
            }
            s(app).set_status("".into());
        }
    }
}

fn appliquer_filtre(app: &Rc<App>) {
    let texte = s(app).get_filter_text().trim().to_lowercase();
    let (visibles, items, nb, nb_majs) = {
        let e = app.instance.borrow();
        let rel = |c: &ContenuInstalle| {
            e.instance
                .as_ref()
                .map(|i| content::relatif(i, &c.chemin_fichier))
                .unwrap_or_default()
        };
        let visibles: Vec<usize> = (0..e.contenus.len())
            .filter(|&i| {
                let c = &e.contenus[i];
                (e.filtre_type.is_empty() || c.type_ == e.filtre_type)
                    && (texte.is_empty()
                        || c.titre().to_lowercase().contains(&texte)
                        || c.nom_fichier().to_lowercase().contains(&texte))
            })
            .collect();
        let mut visibles = visibles;
        trier(&e.contenus, &mut visibles, reglages::lire().tri_contenu);
        let items: Vec<(ContentItem, Option<String>)> = visibles
            .iter()
            .map(|&i| {
                let c = &e.contenus[i];
                let r = rel(c);
                (
                    ContentItem {
                        title: c.titre().into(),
                        details: c.details().into(),
                        icon: images::vide(),
                        has_icon: false,
                        active: c.actif(),
                        world: c.type_ == content::MONDE,
                        side: c.environnement().code(),
                        update: e
                            .majs
                            .get(&r)
                            .map(|m| m.version_nom.clone())
                            .unwrap_or_default()
                            .into(),
                        updating: e.majs_en_cours.contains(&r),
                        selected: e
                            .instance
                            .as_ref()
                            .is_some_and(|inst| e.selection.contains(&cle_selection(inst, c))),
                        versionable: c.type_ != content::MONDE
                            && c.meta.as_ref().is_some_and(|m| m.project_id.is_some()),
                    },
                    c.icone_url(),
                )
            })
            .collect();
        let nb_majs = e
            .contenus
            .iter()
            .filter(|c| e.majs.contains_key(&rel(c)))
            .count();
        (visibles, items, e.contenus.len(), nb_majs)
    };
    s(app).set_updates_count(nb_majs as i32);
    // la sélection ne garde que les contenus encore là
    let (coches, coches_majs) = {
        let mut e = app.instance.borrow_mut();
        let presentes: HashSet<String> = match e.instance.as_ref() {
            Some(inst) => e.contenus.iter().map(|c| cle_selection(inst, c)).collect(),
            None => HashSet::new(),
        };
        e.selection.retain(|c| presentes.contains(c));
        let coches_majs = selection(&e)
            .iter()
            .filter(|c| {
                e.instance.as_ref().is_some_and(|inst| {
                    e.majs
                        .contains_key(&content::relatif(inst, &c.chemin_fichier))
                })
            })
            .count();
        (e.selection.len(), coches_majs)
    };
    let st = s(app);
    st.set_selected_count(coches as i32);
    st.set_selected_updates(coches_majs as i32);
    st.set_selection_text(loc::tf("Instance_Selection", &[&coches.to_string()]).into());
    st.set_all_selected(!items.is_empty() && items.iter().all(|(c, _)| c.selected));

    let urls: Vec<Option<String>> = items.iter().map(|(_, u)| u.clone()).collect();
    let m = modele(items.into_iter().map(|(c, _)| c).collect());
    s(app).set_items(m.clone());
    s(app).set_filters(modele_textes(&libelles_filtres(app)));
    s(app).set_content_tab_text(
        if nb > 0 {
            format!("{} ({nb})", loc::t("Instance_Contenu"))
        } else {
            loc::t("Instance_Contenu")
        }
        .into(),
    );
    {
        let mut e = app.instance.borrow_mut();
        e.visibles = visibles;
        e.modele = Some(m.clone());
    }

    for (index, url) in urls.into_iter().enumerate() {
        let Some(url) = url else { continue };
        let m = m.clone();
        let a = app.clone();
        lancer(async move {
            if let Some(img) = images::depuis_url(&a, &url).await {
                maj_ligne(&m, index, |c| {
                    c.icon = img;
                    c.has_icon = true;
                });
            }
        });
    }
}

/// Les contenus cochés.
fn selection(e: &Etat) -> Vec<ContenuInstalle> {
    let Some(inst) = e.instance.as_ref() else {
        return Vec::new();
    };
    e.contenus
        .iter()
        .filter(|c| e.selection.contains(&cle_selection(inst, c)))
        .cloned()
        .collect()
}

/// Action groupée sur les contenus cochés : 0 activer, 1 désactiver, 2 mettre à jour, 3 supprimer.
async fn agir_sur_selection(app: &Rc<App>, action: i32) {
    let Some(inst) = instance(app) else { return };
    let choisis = selection(&app.instance.borrow());
    if choisis.is_empty() {
        return;
    }
    let mut erreurs: Vec<String> = Vec::new();
    match action {
        0 | 1 => {
            let voulu = action == 0;
            for c in choisis.iter().filter(|c| c.actif() != voulu) {
                if let Err(e) = content::basculer(c) {
                    erreurs.push(format!("{} : {e}", c.titre()));
                }
            }
        }
        2 => {
            mettre_a_jour(app, choisis).await;
            return;
        }
        3 => {
            let ok = dialogs::confirmer(
                app,
                &loc::t("Commun_Supprimer"),
                &loc::tf("Instance_SupprimerSelection", &[&choisis.len().to_string()]),
                Some(&loc::t("Commun_Supprimer")),
                None,
                true,
            )
            .await;
            if !ok {
                return;
            }
            for c in &choisis {
                if let Err(e) = content::supprimer(&inst, c) {
                    erreurs.push(format!("{} : {e}", c.titre()));
                }
            }
            app.instance.borrow_mut().selection.clear();
        }
        _ => return,
    }
    // la liste relue depuis le disque montre l'état réel de chaque fichier
    charger_contenu(app).await;
    if !erreurs.is_empty() {
        dialogs::erreur(
            app,
            &loc::t("Instance_ModifImpossible"),
            &format!("{}\n\n{}", erreurs.join("\n"), loc::t("Commun_JeuOuvert")),
        )
        .await;
    }
}

fn contenu_affiche(app: &App, ligne: usize) -> Option<(usize, ContenuInstalle)> {
    let e = app.instance.borrow();
    let i = *e.visibles.get(ligne)?;
    Some((i, e.contenus.get(i)?.clone()))
}

async fn basculer(app: &Rc<App>, ligne: usize) {
    let Some((i, contenu)) = contenu_affiche(app, ligne) else {
        return;
    };
    match content::basculer(&contenu) {
        Ok(nouveau) => {
            let actif = {
                let mut e = app.instance.borrow_mut();
                e.contenus[i].chemin_fichier = nouveau;
                e.contenus[i].actif()
            };
            let details = app.instance.borrow().contenus[i].details();
            if let Some(m) = app.instance.borrow().modele.clone() {
                maj_ligne(&m, ligne, |c| {
                    c.active = actif;
                    c.details = details.into();
                });
            }
        }
        Err(e) => {
            dialogs::erreur(
                app,
                &loc::t("Instance_ModifImpossible"),
                &format!("{e}\n\n{}", loc::t("Commun_JeuOuvert")),
            )
            .await;
        }
    }
}

async fn supprimer_contenu(app: &Rc<App>, ligne: usize) {
    let Some((i, contenu)) = contenu_affiche(app, ligne) else {
        return;
    };
    let Some(inst) = instance(app) else { return };
    let ok = dialogs::confirmer(
        app,
        &loc::t("Commun_Supprimer"),
        &loc::tf("Instance_SupprimerContenu", &[&contenu.titre()]),
        Some(&loc::t("Commun_Supprimer")),
        None,
        true,
    )
    .await;
    if !ok {
        return;
    }
    match content::supprimer(&inst, &contenu) {
        Ok(()) => {
            app.instance.borrow_mut().contenus.remove(i);
            appliquer_filtre(app);
        }
        Err(e) => {
            dialogs::erreur(
                app,
                &loc::t("Commun_SuppressionImpossible"),
                &format!("{e}\n\n{}", loc::t("Commun_JeuOuvert")),
            )
            .await;
        }
    }
}

/// Le projet est-il installé dans le profil affiché ?
pub fn est_installe(app: &App, projet: &ProjetDistant) -> bool {
    content::est_installe(&app.instance.borrow().contenus, &projet.source, &projet.id)
}

// ───────────────────────── Installation depuis l'explorateur ─────────────────────────

/// Depuis Découvrir : un mod, un pack, un datapack ou un shader s'installe dans un profil que le
/// joueur choisit (seulement ceux qui peuvent le recevoir : pas de mods sur un profil Vanilla).
/// La version à installer : les versions compatibles avec ce profil (40 au plus), la plus récente
/// d'abord. None : le joueur a annulé ; Some(None) : une seule version, ou la meilleure.
async fn choisir_version(
    app: &Rc<App>,
    inst: &Instance,
    projet: &ProjetDistant,
    type_: &str,
) -> Option<Option<String>> {
    let (i2, p2, t2) = (inst.clone(), projet.clone(), type_.to_string());
    let versions = app
        .bg(async move { content::versions_compatibles(&i2, &p2.source, &p2.id, &t2).await })
        .await
        .unwrap_or_default();
    let versions: Vec<_> = versions.into_iter().take(40).collect();
    if versions.len() <= 1 {
        return Some(None);
    }
    let libelles: Vec<String> = versions
        .iter()
        .map(|v| {
            if v.stable {
                v.nom.clone()
            } else {
                format!("{}  ·  {}", v.nom, loc::t("Decouvrir_Beta"))
            }
        })
        .collect();
    let i = dialogs::choisir(
        app,
        &loc::t("Decouvrir_ChoisirVersion"),
        &loc::tf(
            "Decouvrir_ChoisirVersion_Texte",
            &[&projet.titre, &inst.version_mc, &inst.loader],
        ),
        &libelles,
    )
    .await?;
    Some(versions.get(i).map(|v| v.id.clone()))
}

pub async fn installer_dans_un_profil(app: &Rc<App>, projet: ProjetDistant, type_: String) -> bool {
    let profils: Vec<Instance> = misty_core::minecraft::instances::lister()
        .into_iter()
        .filter(|i| (type_ != content::MOD && type_ != content::SHADER) || i.supporte_mods())
        .collect();
    if profils.is_empty() {
        dialogs::info(
            app,
            &loc::t("Decouvrir_AucunProfil"),
            &loc::t("Decouvrir_AucunProfil_Texte"),
        )
        .await;
        return false;
    }
    let noms: Vec<String> = profils
        .iter()
        .map(|i| format!("{} · {} {}", i.nom, i.loader, i.version_mc))
        .collect();
    let Some(choix) = dialogs::choisir(
        app,
        &loc::t("Decouvrir_ChoisirProfil"),
        &loc::tf("Decouvrir_ChoisirProfil_Texte", &[&projet.titre]),
        &noms,
    )
    .await
    else {
        return false;
    };
    let inst = profils[choix].clone();
    {
        let mut e = app.instance.borrow_mut();
        e.instance = Some(inst.clone());
        e.majs.clear();
        e.majs_en_cours.clear();
    }
    charger_contenu(app).await;
    let Some(version_id) = choisir_version(app, &inst, &projet, &type_).await else {
        return false;
    };
    app.instance.borrow_mut().version_choisie = version_id;
    let fait = installer_projet(app, projet.clone(), type_).await;
    if fait {
        dialogs::info(
            app,
            &loc::t("Decouvrir_Installe"),
            &loc::tf("Decouvrir_Installe_Texte", &[&projet.titre, &inst.nom]),
        )
        .await;
    }
    fait
}

/// Installation (avec les cas particuliers datapacks / shaders). Renvoie true si elle a réussi.
/// Onglet Découvrir d'un profil : le choix de la version, puis l'installation.
pub async fn installer_avec_choix(app: &Rc<App>, projet: ProjetDistant, type_: String) -> bool {
    let Some(inst) = instance(app) else {
        return false;
    };
    let Some(version_id) = choisir_version(app, &inst, &projet, &type_).await else {
        return false;
    };
    app.instance.borrow_mut().version_choisie = version_id;
    installer_projet(app, projet, type_).await
}

pub async fn installer_projet(app: &Rc<App>, projet: ProjetDistant, type_: String) -> bool {
    let Some(inst) = instance(app) else {
        return false;
    };
    let progression =
        app.progression(|ui, texte| ui.global::<InstanceState>().set_status(texte.into()));

    let mut monde = None;
    if type_ == content::DATAPACK {
        let mondes = content::mondes(&inst);
        if mondes.is_empty() {
            dialogs::info(
                app,
                &loc::t("Instance_AucunMonde"),
                &loc::t("Instance_AucunMonde_Texte"),
            )
            .await;
            return false;
        }
        monde = if mondes.len() == 1 {
            Some(mondes[0].clone())
        } else {
            dialogs::choisir(
                app,
                &loc::t("Instance_ChoisirMonde"),
                &loc::tf("Instance_ChoisirMonde_Texte", &[&projet.titre]),
                &mondes,
            )
            .await
            .map(|i| mondes[i].clone())
        };
        if monde.is_none() {
            return false;
        }
    }

    if type_ == content::SHADER {
        match preparer_shaders(app, &inst, progression.clone()).await {
            Ok(true) => {}
            Ok(false) => return false,
            Err(e) => {
                s(app).set_status("".into());
                dialogs::erreur(
                    app,
                    &loc::t("Instance_InstallationImpossible"),
                    &format!("{e:#}"),
                )
                .await;
                return false;
            }
        }
    }

    let (i2, p2, t2) = (inst.clone(), projet.clone(), type_.clone());
    let version_id = app.instance.borrow_mut().version_choisie.take();
    let resultat = app
        .bg(async move {
            content::installer_version(
                &i2,
                &p2.source,
                &p2.id,
                &t2,
                monde.as_deref(),
                version_id,
                Some(progression),
            )
            .await
        })
        .await;
    match resultat {
        Ok(installes) => {
            s(app).set_status(
                if installes.len() > 1 {
                    loc::tf(
                        "Instance_InstalleDeps",
                        &[&projet.titre, &(installes.len() - 1)],
                    )
                } else {
                    loc::tf("Instance_Installe", &[&projet.titre])
                }
                .into(),
            );
            let i3 = inst.clone();
            let contenus = app.bloquant(move || content::lister(&i3)).await;
            app.instance.borrow_mut().contenus = contenus;
            appliquer_filtre(app);
            true
        }
        Err(e) => {
            s(app).set_status("".into());
            dialogs::erreur(
                app,
                &loc::t("Instance_InstallationImpossible"),
                &format!("{e:#}"),
            )
            .await;
            false
        }
    }
}

/// Les shaders ont besoin d'Iris (Fabric/Quilt/NeoForge), Oculus (Forge) ou OptiFine.
async fn preparer_shaders(
    app: &Rc<App>,
    inst: &Instance,
    progression: misty_core::Progress,
) -> anyhow::Result<bool> {
    let Some(prerequis) = content::prerequis_shaders(inst, &content::lister(inst)) else {
        return Ok(true);
    };

    if prerequis.is_empty() {
        return Ok(dialogs::confirmer(
            app,
            &loc::t("Shaders_NonPris"),
            &loc::tf("Shaders_NonPris_Texte", &[&inst.loader]),
            Some(&loc::t("Shaders_QuandMeme")),
            None,
            false,
        )
        .await);
    }

    let nom = if prerequis == content::ID_IRIS {
        "Iris"
    } else {
        "Oculus"
    };
    let installer = dialogs::confirmer(
        app,
        &loc::t("Shaders_ModRequis"),
        &loc::tf("Shaders_ModRequis_Texte", &[&nom]),
        Some(&loc::tf("Shaders_Installer", &[&nom])),
        Some(&loc::t("Commun_Ignorer")),
        false,
    )
    .await;
    if !installer {
        return Ok(true);
    }
    let i = inst.clone();
    app.bg(async move {
        content::installer(
            &i,
            MODRINTH,
            prerequis,
            content::MOD,
            None,
            Some(progression),
        )
        .await
    })
    .await?;
    Ok(true)
}

// ───────────────────────── Actions du profil ─────────────────────────

async fn changer_icone(app: &Rc<App>) {
    let Some(i) = instance(app) else { return };
    let Some(fichier) = dialogs::choisir_fichier(
        &loc::t("Instance_IconeTitre"),
        "Images",
        &["png", "jpg", "jpeg", "bmp", "gif"],
    )
    .await
    else {
        return;
    };
    // Réencodé en PNG 128 px pour garder un fichier léger
    let destination = i.chemin_icone();
    let resultat = app
        .bloquant(move || enregistrer_icone(&fichier, &destination))
        .await;
    match resultat {
        Ok(()) => {
            let _ = instances::sauver(&i);
            maj_en_tete(app);
        }
        Err(e) => dialogs::erreur(app, &loc::t("Instance_ImageIllisible"), &e.to_string()).await,
    }
}

/// Exporte le profil en modpack .mrpack, avec Misty Client si sa case est cochée.
/// Partage du profil avec un code de 8 caractères, valable 24 heures (copié tout de suite).
async fn partager_code(app: &Rc<App>, i: Instance) {
    s(app).set_status(loc::t("Code_Creation").into());
    let resultat = app
        .bg(async move { misty_core::contenu::code::creer(&i).await })
        .await;
    s(app).set_status("".into());
    match resultat {
        Ok(p) => {
            let affiche = format!("{}-{}", &p.code[..4], &p.code[4..]);
            system_info::copier_texte(&affiche);
            let mut texte = loc::tf("Code_Cree_Texte", &[&affiche]);
            if !p.indisponibles.is_empty() {
                let liste: Vec<String> = p
                    .indisponibles
                    .iter()
                    .take(12)
                    .map(|c| format!("• {}", misty_core::contenu::code::nom_fichier(c)))
                    .collect();
                texte.push_str("\n\n");
                texte.push_str(&loc::tf(
                    "Code_Cree_Indisponibles",
                    &[&p.indisponibles.len(), &liste.join("\n")],
                ));
            }
            dialogs::info(app, &loc::t("Code_Cree_Titre"), &texte).await;
        }
        Err(e) => {
            dialogs::erreur(app, &loc::t("Code_Creation_Impossible"), &format!("{e:#}")).await;
        }
    }
}

async fn exporter(app: &Rc<App>) {
    let Some(i) = instance(app) else { return };
    let Some(choix) = dialogs::choisir(
        app,
        &loc::t("Export_Titre"),
        &loc::t("Code_Export_Texte"),
        &[loc::t("Code_VersFichier"), loc::t("Code_VersCode")],
    )
    .await
    else {
        return;
    };
    if choix == 1 {
        partager_code(app, i).await;
        return;
    }
    let nom_fichier: String = i
        .nom
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let nom_fichier = format!("{}.mrpack", nom_fichier.trim());
    let Some(destination) = dialogs::enregistrer_fichier(
        &loc::t("Export_Titre"),
        &nom_fichier,
        "Modpack Modrinth",
        "mrpack",
    )
    .await
    else {
        return;
    };
    let avec_misty = client::voulu(&i);
    s(app).set_status(loc::t("Export_EnCours").into());
    // le jar de Mistly Client part avec le pack : téléchargé s'il ne l'est pas encore
    if avec_misty && client::compatible(&i.version_mc, &i.loader) {
        let (mc, loader) = (i.version_mc.clone(), i.loader.clone());
        let _ = app
            .bg(async move { client::telecharger(&mc, &loader).await })
            .await;
    }
    let (inst, chemin) = (i.clone(), destination.clone());
    let resultat = app
        .bloquant(move || export::exporter(&inst, &chemin, avec_misty))
        .await;
    s(app).set_status("".into());
    match resultat {
        Ok(()) => {
            let nom = destination
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            if dialogs::confirmer(
                app,
                &loc::t("Export_Fini"),
                &loc::tf("Export_Fini_Texte", &[&nom]),
                Some(&loc::t("Export_OuvrirDossier")),
                Some(&loc::t("Commun_Fermer")),
                false,
            )
            .await
            {
                if let Some(dossier) = destination.parent() {
                    system_info::ouvrir_dossier(dossier);
                }
            }
        }
        Err(e) => dialogs::erreur(app, &loc::t("Export_Erreur"), &e.to_string()).await,
    }
}

/// Réencode une image en PNG de 128 px de large (icône d'un profil).
fn enregistrer_icone(
    source: &std::path::Path,
    destination: &std::path::Path,
) -> anyhow::Result<()> {
    let img = image::open(source)?;
    let img = if img.width() > 128 {
        img.resize(
            128,
            128 * img.height() / img.width().max(1),
            image::imageops::FilterType::Lanczos3,
        )
    } else {
        img
    };
    img.save_with_format(destination, image::ImageFormat::Png)?;
    Ok(())
}
