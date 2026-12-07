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
//! Explorateur de contenu Modrinth / CurseForge : recherche, tri, défilement infini, bouton d'installation.
//! Le même explorateur sert au détail d'un profil (mods, packs…) et à Découvrir (modpacks et tout ce
//! qui s'installe dans un profil).

use super::{images, lancer, maj_ligne, modele, modele_textes, App};
use crate::{BrowserState, ResultItem, TabItem};
use misty_core::contenu::catalogue::{self, ProjetDistant, CURSEFORGE, MODRINTH};
use misty_core::minecraft::instances::Instance;
use misty_core::{contenu::content, contenu::curseforge, contenu::modrinth, systeme::loc};
use slint::{ComponentHandle, Model, ModelRc};
use std::rc::Rc;
use std::time::Duration;

const TAILLE_PAGE: usize = 20;

#[derive(Default, Clone)]
// Une seule valeur par page de recherche : la mettre en boîte ne gagnerait rien
#[allow(clippy::large_enum_variant)]
pub enum Contexte {
    #[default]
    Aucun,
    Instance(Instance),
    Modpacks,
}

pub struct Etat {
    contexte: Contexte,
    /// Profils → Installer un modpack : seulement les modpacks (Découvrir montre tout)
    modpacks_seuls: bool,
    /// Contexte déjà configuré ("" = à reconfigurer)
    cle: String,
    /// Dernière plateforme choisie, retenue d'un explorateur à l'autre
    source: String,
    type_: String,
    types: Vec<String>,
    total: i64,
    /// Ignore les réponses des recherches périmées
    generation: u32,
    chargement: bool,
    projets: Vec<ProjetDistant>,
    installes: Vec<bool>,
    occupes: Vec<bool>,
    modele: Option<ModelRc<ResultItem>>,
    anti_rebond: slint::Timer,
    /// Découvrir : filtres de version et de loader, et les versions proposées
    filtres: catalogue::Filtres,
    versions_filtre: Vec<String>,
    /// Page affichée (0 = la première), de TAILLE_PAGE résultats
    page: usize,
}

/// Loaders proposés dans le filtre de Découvrir (après « Tous les loaders »).
const LOADERS_FILTRE: &[&str] = &[
    misty_core::minecraft::loaders::FABRIC,
    misty_core::minecraft::loaders::FORGE,
    misty_core::minecraft::loaders::NEOFORGE,
    misty_core::minecraft::loaders::QUILT,
];

impl Default for Etat {
    fn default() -> Self {
        Etat {
            contexte: Contexte::Aucun,
            modpacks_seuls: false,
            cle: String::new(),
            source: MODRINTH.into(),
            type_: content::MOD.into(),
            types: Vec::new(),
            total: 0,
            generation: 0,
            chargement: false,
            projets: Vec::new(),
            installes: Vec::new(),
            occupes: Vec::new(),
            modele: None,
            anti_rebond: slint::Timer::default(),
            filtres: catalogue::Filtres::default(),
            versions_filtre: Vec::new(),
            page: 0,
        }
    }
}

fn b(app: &App) -> BrowserState<'_> {
    app.ui.global::<BrowserState>()
}

pub fn installer(app: &Rc<App>) {
    let s = b(app);
    let a = app.clone();
    s.on_type_changed(move |i| {
        let t = a.browser.borrow().types.get(i as usize).cloned();
        if let Some(t) = t {
            // les maps ne sont que sur CurseForge
            if t == content::MONDE && a.browser.borrow().source != CURSEFORGE {
                a.browser.borrow_mut().source = CURSEFORGE.into();
                b(&a).set_source(1);
                remplir_tris(&a);
            }
            a.browser.borrow_mut().type_ = t;
            rechercher_plus_tard(&a, true);
        }
    });
    let a = app.clone();
    s.on_source_changed(move |i| {
        a.browser.borrow_mut().source = if i == 1 {
            CURSEFORGE.into()
        } else {
            MODRINTH.into()
        };
        // Modrinth n'a pas de maps : on revient aux modpacks
        if i != 1 && a.browser.borrow().type_ == content::MONDE {
            a.browser.borrow_mut().type_ = content::MODPACK.into();
            b(&a).set_type_index(0);
        }
        remplir_tris(&a);
        rechercher_plus_tard(&a, true);
    });
    let a = app.clone();
    s.on_sort_changed(move |_| rechercher_plus_tard(&a, true));
    let a = app.clone();
    s.on_filter_version_changed(move |i| {
        let v = (i > 0)
            .then(|| {
                a.browser
                    .borrow()
                    .versions_filtre
                    .get(i as usize - 1)
                    .cloned()
            })
            .flatten();
        a.browser.borrow_mut().filtres.version = v;
        rechercher_plus_tard(&a, true);
    });
    let a = app.clone();
    s.on_filter_loader_changed(move |i| {
        let l = (i > 0)
            .then(|| LOADERS_FILTRE.get(i as usize - 1).map(|l| l.to_string()))
            .flatten();
        a.browser.borrow_mut().filtres.loader = l;
        rechercher_plus_tard(&a, true);
    });
    let a = app.clone();
    s.on_query_changed(move |_| {
        // Anti-rebond : on attend que l'utilisateur ait fini de taper
        let a2 = a.clone();
        a.browser.borrow().anti_rebond.start(
            slint::TimerMode::SingleShot,
            Duration::from_millis(350),
            move || rechercher_plus_tard(&a2, true),
        );
    });
    // pages : Précédente / Suivante
    let a = app.clone();
    s.on_page_changed(move |sens| {
        let (page, total) = {
            let e = a.browser.borrow();
            (e.page as i64, e.total)
        };
        let pages = (total + TAILLE_PAGE as i64 - 1) / TAILLE_PAGE as i64;
        let nouvelle = page + sens as i64;
        if nouvelle < 0 || nouvelle >= pages.max(1) {
            return;
        }
        a.browser.borrow_mut().page = nouvelle as usize;
        rechercher_plus_tard(&a, false);
    });
    let a = app.clone();
    s.on_install(move |i| {
        let a = a.clone();
        lancer(async move { installer_projet(&a, i as usize).await });
    });
}

fn rechercher_plus_tard(app: &Rc<App>, nouvelle: bool) {
    let a = app.clone();
    lancer(async move { rechercher(&a, nouvelle).await });
}

/// Explorateur d'un profil (mods, packs, datapacks, shaders).
pub fn configurer_instance(app: &Rc<App>, instance: Instance) {
    if app.browser.borrow().cle == instance.id {
        rafraichir_etats(app);
        return;
    }
    let mut type_ = content::MOD.to_string();
    if !instance.supporte_mods() {
        type_ = content::PACK_RESSOURCES.into();
    }
    let cle = instance.id.clone();
    configurer(app, Contexte::Instance(instance), cle, type_);
}

/// Explorateur de Découvrir (`seuls` : seulement les modpacks, depuis Profils → Installer un
/// modpack).
pub fn configurer_modpacks(app: &Rc<App>, seuls: bool) {
    let cle = if seuls { "modpacks-seuls" } else { "modpacks" };
    if app.browser.borrow().cle == cle {
        rafraichir_etats(app);
        return;
    }
    app.browser.borrow_mut().modpacks_seuls = seuls;
    configurer(app, Contexte::Modpacks, cle.into(), content::MODPACK.into());
}

/// Un autre profil a été ouvert : l'explorateur devra être reconfiguré.
pub fn oublier_instance(app: &Rc<App>) {
    let mut e = app.browser.borrow_mut();
    if matches!(e.contexte, Contexte::Instance(_)) {
        e.cle.clear();
    }
}

fn configurer(app: &Rc<App>, contexte: Contexte, cle: String, type_: String) {
    {
        let mut e = app.browser.borrow_mut();
        e.contexte = contexte;
        e.cle = cle;
        e.type_ = type_;
        e.anti_rebond.stop();
    }
    construire_types(app);
    let source = app.browser.borrow().source.clone();
    b(app).set_source(if source == CURSEFORGE { 1 } else { 0 });
    remplir_tris(app);
    preparer_filtres(app);
    b(app).set_query("".into());
    rechercher_plus_tard(app, true);
}

/// Filtres de version et de loader : seulement dans Découvrir (un profil impose les siens).
fn preparer_filtres(app: &Rc<App>) {
    let visibles = matches!(app.browser.borrow().contexte, Contexte::Modpacks);
    let st = b(app);
    st.set_filters_visible(visibles);
    app.browser.borrow_mut().filtres = catalogue::Filtres::default();
    st.set_filter_version_index(0);
    st.set_filter_loader_index(0);
    if !visibles {
        return;
    }
    let mut loaders = vec![loc::t("Explorateur_TousLoaders")];
    loaders.extend(LOADERS_FILTRE.iter().map(|l| l.to_string()));
    st.set_filter_loaders(modele_textes(&loaders));
    afficher_versions_filtre(app);
    if app.browser.borrow().versions_filtre.is_empty() {
        let a = app.clone();
        lancer(async move {
            if let Ok(v) = a
                .bg(misty_core::minecraft::install::versions_proposees())
                .await
            {
                a.browser.borrow_mut().versions_filtre = v;
                afficher_versions_filtre(&a);
            }
        });
    }
}

fn afficher_versions_filtre(app: &App) {
    let mut versions = vec![loc::t("Explorateur_ToutesVersions")];
    versions.extend(app.browser.borrow().versions_filtre.iter().cloned());
    b(app).set_filter_versions(modele_textes(&versions));
}

fn types_du_contexte(contexte: &Contexte) -> Vec<(String, String)> {
    match contexte {
        // Découvrir : les modpacks, puis tout ce qui s'installe dans un profil (choisi à
        // l'installation)
        Contexte::Modpacks => {
            let mut t = vec![(content::MODPACK.to_string(), loc::t("Type_Modpacks"))];
            t.extend(content::types());
            t.push((content::MONDE.to_string(), loc::t("Type_Mondes")));
            t
        }
        // un profil : aussi les maps (CurseForge), installées dans ses mondes
        _ => {
            let mut t = content::types();
            t.push((content::MONDE.to_string(), loc::t("Type_Mondes")));
            t
        }
    }
}

fn construire_types(app: &Rc<App>) {
    let (contexte, type_, seuls) = {
        let e = app.browser.borrow();
        (e.contexte.clone(), e.type_.clone(), e.modpacks_seuls)
    };
    let mut types = types_du_contexte(&contexte);
    let modpacks_seuls = seuls && matches!(contexte, Contexte::Modpacks);
    if modpacks_seuls {
        types.truncate(1);
    }
    b(app).set_modpacks_only(modpacks_seuls);
    // Pas de mods possibles sur un profil Vanilla / OptiFine
    let mods_possibles = match &contexte {
        Contexte::Instance(i) => i.supporte_mods(),
        _ => true,
    };
    let items: Vec<TabItem> = types
        .iter()
        .map(|(t, l)| TabItem {
            text: l.clone().into(),
            enabled: t != content::MOD || mods_possibles,
        })
        .collect();
    b(app).set_types(modele(items));
    b(app).set_type_index(types.iter().position(|(t, _)| *t == type_).unwrap_or(0) as i32);
    app.browser.borrow_mut().types = types.into_iter().map(|(t, _)| t).collect();
}

fn remplir_tris(app: &Rc<App>) {
    let source = app.browser.borrow().source.clone();
    let tris: Vec<String> = catalogue::tris(&source)
        .into_iter()
        .map(|(_, l)| l)
        .collect();
    b(app).set_sorts(modele_textes(&tris));
    b(app).set_sort_index(0);
}

pub fn langue_changee(app: &Rc<App>) {
    if matches!(app.browser.borrow().contexte, Contexte::Aucun) {
        return;
    }
    construire_types(app);
    if b(app).get_filters_visible() {
        let (iv, il) = (
            b(app).get_filter_version_index(),
            b(app).get_filter_loader_index(),
        );
        let mut loaders = vec![loc::t("Explorateur_TousLoaders")];
        loaders.extend(LOADERS_FILTRE.iter().map(|l| l.to_string()));
        b(app).set_filter_loaders(modele_textes(&loaders));
        afficher_versions_filtre(app);
        b(app).set_filter_version_index(iv);
        b(app).set_filter_loader_index(il);
    }
    let tri = b(app).get_sort_index();
    remplir_tris(app);
    b(app).set_sort_index(tri.max(0));
    rafraichir_etats(app);
    maj_info(app);
    maj_pages(app);
}

// ───────────────────────── Recherche ─────────────────────────

async fn rechercher(app: &Rc<App>, nouvelle: bool) {
    // une page à la fois : chaque recherche remplace la liste (nouvelle : retour à la page 1)
    let generation = {
        let mut e = app.browser.borrow_mut();
        e.generation += 1;
        if nouvelle {
            e.page = 0;
            e.total = 0;
        }
        e.projets.clear();
        e.installes.clear();
        e.occupes.clear();
        e.generation
    };
    {
        let m = modele(Vec::<ResultItem>::new());
        b(app).set_results(m.clone());
        app.browser.borrow_mut().modele = Some(m);
        b(app).set_scroll_reset(b(app).get_scroll_reset() + 1);
    }
    maj_pages(app);

    // captures d'écran de développement (sans Internet) : quelques résultats d'exemple
    if cfg!(debug_assertions) && std::env::var_os("MISTY_CAPTURE").is_some() {
        let exemple = |t: &str, a: &str, d: &str, c: &str, n: &str, installe: bool| ResultItem {
            title: t.into(),
            author: loc::tf("Explorateur_Par", &[&a]).into(),
            description: d.into(),
            downloads: n.into(),
            categories: c.into(),
            icon: images::vide(),
            has_icon: false,
            installed: installe,
            busy: false,
            button_text: if installe {
                loc::t("Explorateur_Installe")
            } else {
                loc::t("Explorateur_Installer")
            }
            .into(),
            button_icon: "".into(),
        };
        b(app).set_results(modele(vec![
            exemple(
                "Sodium",
                "CaffeineMC",
                "A much faster rendering engine, for more frames per second.",
                "Performance",
                "120M",
                true,
            ),
            exemple(
                "Iris Shaders",
                "IrisShaders",
                "Shaders, compatible with Sodium.",
                "Graphics",
                "60M",
                false,
            ),
            exemple(
                "Lithium",
                "CaffeineMC",
                "Optimizes physics, mob AI and the world without changing gameplay.",
                "Performance",
                "45M",
                true,
            ),
            exemple(
                "Mod Menu",
                "Prospector",
                "A menu to see and configure every installed mod.",
                "Utility",
                "80M",
                false,
            ),
            exemple(
                "Fabric API",
                "FabricMC",
                "The library most Fabric mods need.",
                "Library",
                "150M",
                true,
            ),
            exemple(
                "Entity Culling",
                "tr7zw",
                "Skips entities hidden behind blocks.",
                "Performance",
                "30M",
                false,
            ),
        ]));
        b(app).set_bottom_text("".into());
        return;
    }

    // CurseForge sans clé : on explique comment la configurer au lieu de chercher
    let source = app.browser.borrow().source.clone();
    let sans_cle = source == CURSEFORGE && !curseforge::disponible();
    b(app).set_no_key(sans_cle);
    if sans_cle {
        return;
    }

    app.browser.borrow_mut().chargement = true;
    b(app).set_bottom_text(loc::t("Commun_ChargementMaj").into());
    maj_info(app);

    let (type_, instance, offset, filtres) = {
        let e = app.browser.borrow();
        let instance = match &e.contexte {
            Contexte::Instance(i) => Some(i.clone()),
            _ => None,
        };
        (
            e.type_.clone(),
            instance,
            // la liste est vidée à chaque page : le décalage vient du numéro de page
            e.page * TAILLE_PAGE,
            e.filtres.clone(),
        )
    };
    let tris = catalogue::tris(&source);
    let tri = tris
        .get(b(app).get_sort_index().max(0) as usize)
        .map(|(c, _)| c.clone())
        .unwrap_or_default();
    let requete = b(app).get_query().trim().to_string();

    let src = source.clone();
    let resultat = app
        .bg(async move {
            catalogue::rechercher(
                &src,
                &requete,
                &type_,
                instance.as_ref(),
                &filtres,
                &tri,
                offset,
                TAILLE_PAGE,
            )
            .await
        })
        .await;

    if app.browser.borrow().generation != generation {
        return; // une autre recherche a été lancée entre-temps
    }

    match resultat {
        Ok((projets, total)) => {
            let debut = app.browser.borrow().projets.len();
            let items: Vec<ResultItem> = projets.iter().map(|p| item(app, p)).collect();
            let m = app.browser.borrow().modele.clone();
            if let Some(m) = &m {
                if let Some(vm) = m.as_any().downcast_ref::<slint::VecModel<ResultItem>>() {
                    for it in items {
                        vm.push(it);
                    }
                }
            }
            {
                let mut e = app.browser.borrow_mut();
                e.total = total;
                // les états « installé » sont calculés juste après par rafraichir_etats
                for _ in &projets {
                    e.installes.push(false);
                    e.occupes.push(false);
                }
                e.projets.extend(projets.iter().cloned());
            }
            rafraichir_etats(app);
            maj_pages(app);
            let n = app.browser.borrow().projets.len() as i64;
            b(app).set_bottom_text(
                if n == 0 {
                    loc::t("Explorateur_Aucun")
                } else {
                    String::new()
                }
                .into(),
            );

            // Icônes
            if let Some(m) = m {
                for (k, p) in projets.into_iter().enumerate() {
                    let Some(url) = p.icone_url else { continue };
                    let (m, a) = (m.clone(), app.clone());
                    lancer(async move {
                        if let Some(img) = images::depuis_url(&a, &url).await {
                            maj_ligne(&m, debut + k, |r| {
                                r.icon = img;
                                r.has_icon = true;
                            });
                        }
                    });
                }
            }
        }
        Err(e) => {
            b(app).set_bottom_text(
                format!(
                    "{} : {}",
                    loc::tf(
                        "Explorateur_Injoignable",
                        &[&catalogue::libelle_source(&source)]
                    )
                    .to_uppercase(),
                    e.to_string().to_uppercase()
                )
                .into(),
            );
        }
    }

    app.browser.borrow_mut().chargement = false;
    maj_info(app);
}

/// « Page 2 / 15 » et les boutons Précédente / Suivante.
fn maj_pages(app: &App) {
    let (page, total) = {
        let e = app.browser.borrow();
        (e.page as i64, e.total)
    };
    let pages = ((total + TAILLE_PAGE as i64 - 1) / TAILLE_PAGE as i64).max(1);
    let st = b(app);
    st.set_page_text(
        loc::tf(
            "Explorateur_Page",
            &[&(page + 1).to_string(), &pages.to_string()],
        )
        .into(),
    );
    st.set_can_prev(page > 0);
    st.set_can_next(page + 1 < pages);
    st.set_pages_visible(total > TAILLE_PAGE as i64);
}

fn maj_info(app: &Rc<App>) {
    let e = app.browser.borrow();
    let source = catalogue::libelle_source(&e.source);
    let filtre = match &e.contexte {
        Contexte::Instance(i) => {
            let loader = if e.type_ == content::MOD || e.type_ == content::SHADER {
                format!(" ({})", i.loader)
            } else {
                String::new()
            };
            format!(
                " · {}{loader}",
                loc::tf("Explorateur_Compatibles", &[&i.version_mc])
            )
        }
        _ => String::new(),
    };
    let debut = if e.total > 0 {
        loc::tf(
            "Explorateur_Resultats",
            &[&formater_entier(e.total), &source],
        )
    } else {
        source.to_string()
    };
    b(app).set_info(format!("{debut}{filtre}").into());
}

/// 12345 → "12 345"
fn formater_entier(n: i64) -> String {
    let texte = n.to_string();
    let mut resultat = String::new();
    for (i, c) in texte.chars().enumerate() {
        if i > 0 && (texte.len() - i).is_multiple_of(3) {
            resultat.push('\u{202F}');
        }
        resultat.push(c);
    }
    resultat
}

fn item(_app: &App, p: &ProjetDistant) -> ResultItem {
    let categories: Vec<&str> = p
        .categories
        .iter()
        .map(String::as_str)
        .filter(|c| {
            !matches!(
                *c,
                "fabric"
                    | "forge"
                    | "neoforge"
                    | "quilt"
                    | "minecraft"
                    | "datapack"
                    | "iris"
                    | "optifine"
            )
        })
        .take(4)
        .collect();
    ResultItem {
        title: p.titre.clone().into(),
        author: if p.auteur.is_empty() {
            String::new()
        } else {
            loc::tf("Explorateur_Par", &[&p.auteur])
        }
        .into(),
        description: p.description.clone().into(),
        downloads: modrinth::formater_nombre(p.telechargements).into(),
        categories: categories.join(" · ").into(),
        icon: images::vide(),
        has_icon: false,
        installed: false,
        busy: false,
        button_text: "".into(),
        button_icon: "".into(),
    }
}

fn est_installe(app: &App, p: &ProjetDistant) -> bool {
    match &app.browser.borrow().contexte {
        Contexte::Instance(_) => super::instance::est_installe(app, p),
        Contexte::Modpacks => {
            app.browser.borrow().type_ == content::MODPACK && super::profiles::modpack_installe(p)
        }
        Contexte::Aucun => false,
    }
}

/// Met à jour l'état « Installé » (et le texte du bouton) des résultats affichés.
pub fn rafraichir_etats(app: &Rc<App>) {
    let projets = app.browser.borrow().projets.clone();
    let installes: Vec<bool> = projets.iter().map(|p| est_installe(app, p)).collect();
    let (occupes, m, libelle, modpack) = {
        let mut e = app.browser.borrow_mut();
        e.installes = installes.clone();
        let modpack = matches!(e.contexte, Contexte::Modpacks) && e.type_ == content::MODPACK;
        let libelle = match e.contexte {
            Contexte::Modpacks if e.type_ == content::MODPACK => "Profil_Creer",
            _ => "Explorateur_Installer",
        };
        (e.occupes.clone(), e.modele.clone(), libelle, modpack)
    };
    let Some(m) = m else { return };
    for i in 0..m.row_count().min(projets.len()) {
        let (installe, occupe) = (installes[i], occupes.get(i).copied().unwrap_or(false));
        let auteur = &projets[i].auteur;
        maj_ligne(&m, i, |r| {
            r.installed = installe;
            r.busy = occupe;
            r.author = if auteur.is_empty() {
                String::new()
            } else {
                loc::tf("Explorateur_Par", &[auteur])
            }
            .into();
            r.button_text = loc::t(if occupe {
                "Explorateur_EnCours"
            } else if installe && modpack {
                "Profil_Reinstaller"
            } else if installe {
                "Explorateur_Installe"
            } else {
                libelle
            })
            .into();
            r.button_icon = if occupe {
                "\u{E895}"
            } else if installe {
                "\u{E73E}"
            } else {
                "\u{E896}"
            }
            .into();
        });
    }
}

// ───────────────────────── Installation ─────────────────────────

async fn installer_projet(app: &Rc<App>, i: usize) {
    let (projet, contexte, type_, installe, occupe) = {
        let e = app.browser.borrow();
        let Some(p) = e.projets.get(i).cloned() else {
            return;
        };
        (
            p,
            e.contexte.clone(),
            e.type_.clone(),
            e.installes.get(i).copied().unwrap_or(false),
            e.occupes.get(i).copied().unwrap_or(false),
        )
    };
    // un modpack s'installe autant de fois qu'on veut (un nouveau profil à chaque fois)
    let modpack = matches!(contexte, Contexte::Modpacks) && type_ == content::MODPACK;
    if (installe && !modpack) || occupe {
        return;
    }
    if let Some(o) = app.browser.borrow_mut().occupes.get_mut(i) {
        *o = true;
    }
    rafraichir_etats(app);

    match contexte {
        Contexte::Instance(_) => {
            super::instance::installer_avec_choix(app, projet, type_).await;
        }
        Contexte::Modpacks if type_ == content::MODPACK => {
            super::profiles::installer_modpack(app, projet).await;
        }
        Contexte::Modpacks => {
            super::instance::installer_dans_un_profil(app, projet, type_).await;
        }
        Contexte::Aucun => {}
    }

    if let Some(o) = app.browser.borrow_mut().occupes.get_mut(i) {
        *o = false;
    }
    // les dépendances installées changent aussi d'état
    rafraichir_etats(app);
}
