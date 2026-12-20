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
//! Page Galerie : les captures d'écran du jeu rapide et des profils (misty_core::media::galerie).
//! La page montre 24 miniatures à la fois (« Voir plus » pour la suite), décodées une à une hors
//! du fil de l'interface, et les oublie quand on la quitte : la galerie ne garde pas de mémoire.

use super::{images, lancer, modele_textes, App};
use crate::{GalerieItem, GalerieState};
use misty_core::media::galerie::{self, Capture};
use misty_core::systeme::{loc, paths, system_info};
use slint::{ComponentHandle, Image, Model, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::rc::Rc;

/// Miniatures montrées d'un coup
const PAR_PAGE: usize = 24;
/// Taille des miniatures (16/9, assez pour une case de 400 px de large)
const MINIATURE: (u32, u32) = (480, 270);
/// Taille de la capture ouverte en grand
const GRANDE: (u32, u32) = (2560, 1440);

#[derive(Default)]
struct Etat {
    toutes: Vec<Capture>,
    /// Filtres proposés : None « Tout », Some("") le jeu rapide, Some(id) un profil
    filtres: Vec<Option<String>>,
    /// Captures du filtre choisi (dans `toutes`)
    choisies: Vec<usize>,
    items: Option<Rc<VecModel<GalerieItem>>>,
    /// Change à chaque nouvelle liste : un chargement plus ancien s'arrête
    generation: u64,
}

thread_local! {
    static ETAT: RefCell<Etat> = RefCell::new(Etat::default());
}

fn date(t: std::time::SystemTime) -> String {
    chrono::DateTime::<chrono::Local>::from(t)
        .format("%Y-%m-%d %H:%M")
        .to_string()
}

fn nom_profil(c: &Capture) -> String {
    if c.profil_id.is_empty() {
        loc::t("Home_JeuRapide")
    } else {
        c.profil.clone()
    }
}

pub fn installer(app: &Rc<App>) {
    let g = app.ui.global::<GalerieState>();
    let a = app.clone();
    g.on_filtre_change(move |i| {
        let a = a.clone();
        lancer(async move { charger_liste(&a, i.max(0) as usize).await });
    });
    let a = app.clone();
    g.on_plus(move || montrer_plus(&a));
    let a = app.clone();
    g.on_ouvrir(move |i| ouvrir_grande(&a, i));
    let a = app.clone();
    g.on_fermer(move || fermer_grande(&a));
    let a = app.clone();
    g.on_precedente(move || {
        let i = a.ui.global::<GalerieState>().get_ouverte();
        if i > 0 {
            ouvrir_grande(&a, i - 1);
        }
    });
    let a = app.clone();
    g.on_suivante(move || {
        let i = a.ui.global::<GalerieState>().get_ouverte();
        let total = ETAT.with(|e| e.borrow().choisies.len()) as i32;
        if i >= 0 && i + 1 < total {
            ouvrir_grande(&a, i + 1);
        }
    });
    g.on_ouvrir_fichier(|i| {
        if let Some(c) = capture(i) {
            system_info::ouvrir(&c.chemin.to_string_lossy());
        }
    });
    g.on_montrer(|i| {
        if let Some(c) = capture(i) {
            system_info::montrer_fichier(&c.chemin);
        }
    });
    let a = app.clone();
    g.on_supprimer(move |i| {
        let a = a.clone();
        lancer(async move { supprimer(&a, i).await });
    });
    let a = app.clone();
    g.on_fond(move |i| {
        let a = a.clone();
        lancer(async move { definir_fond(&a, i).await });
    });
    let a = app.clone();
    g.on_dossier(move || {
        let filtre = a.ui.global::<GalerieState>().get_filtre().max(0) as usize;
        let id = ETAT.with(|e| e.borrow().filtres.get(filtre).cloned().flatten());
        let dossier = galerie::dossiers()
            .into_iter()
            .find(|(i, _, _)| Some(i) == id.as_ref())
            .map(|(_, _, d)| d)
            .unwrap_or_else(|| paths::dossier_jeu().join("screenshots"));
        system_info::ouvrir_dossier(&dossier);
    });
}

/// La capture `i` du filtre choisi.
fn capture(i: i32) -> Option<Capture> {
    let i = usize::try_from(i).ok()?;
    ETAT.with(|e| {
        let e = e.borrow();
        e.choisies.get(i).and_then(|&n| e.toutes.get(n)).cloned()
    })
}

/// Page ouverte : relit les dossiers (une capture prise depuis apparaît).
pub fn ouvrir(app: &Rc<App>) {
    let filtre = app.ui.global::<GalerieState>().get_filtre().max(0) as usize;
    let a = app.clone();
    lancer(async move { charger_liste(&a, filtre).await });
}

/// Page quittée : les miniatures et la grande image sont libérées.
pub fn liberer(app: &App) {
    let g = app.ui.global::<GalerieState>();
    ETAT.with(|e| {
        let mut e = e.borrow_mut();
        e.generation += 1;
        e.toutes = Vec::new();
        e.choisies = Vec::new();
        e.items = None;
    });
    g.set_items(ModelRc::default());
    g.set_ouverte(-1);
    g.set_grande(Image::default());
    g.set_grande_prete(false);
}

async fn charger_liste(app: &Rc<App>, filtre: usize) {
    let g = app.ui.global::<GalerieState>();
    g.set_chargement(true);
    let toutes = app.bloquant(galerie::lister).await;
    // les filtres : Tout, puis chaque source qui a des captures (dans l'ordre des dossiers)
    let mut filtres: Vec<Option<String>> = vec![None];
    let mut noms = vec![loc::t("Galerie_Tout")];
    for c in &toutes {
        if !filtres
            .iter()
            .any(|f| f.as_deref() == Some(c.profil_id.as_str()))
        {
            filtres.push(Some(c.profil_id.clone()));
            noms.push(nom_profil(c));
        }
    }
    let filtre = if filtre < filtres.len() { filtre } else { 0 };
    let choisies: Vec<usize> = toutes
        .iter()
        .enumerate()
        .filter(|(_, c)| match &filtres[filtre] {
            None => true,
            Some(id) => &c.profil_id == id,
        })
        .map(|(i, _)| i)
        .collect();
    g.set_filtres(modele_textes(&noms));
    g.set_filtre(filtre as i32);
    g.set_total(choisies.len() as i32);
    let items = Rc::new(VecModel::<GalerieItem>::default());
    g.set_items(ModelRc::from(items.clone()));
    ETAT.with(|e| {
        let mut e = e.borrow_mut();
        e.generation += 1;
        e.toutes = toutes;
        e.filtres = filtres;
        e.choisies = choisies;
        e.items = Some(items);
    });
    g.set_chargement(false);
    montrer_plus(app);
}

/// Ajoute les 24 captures suivantes, et décode leurs miniatures une à une.
fn montrer_plus(app: &Rc<App>) {
    let Some((items, nouvelles, debut, generation)) = ETAT.with(|e| {
        let e = e.borrow();
        let items = e.items.clone()?;
        let debut = items.row_count();
        let nouvelles: Vec<Capture> = e
            .choisies
            .iter()
            .skip(debut)
            .take(PAR_PAGE)
            .filter_map(|&n| e.toutes.get(n).cloned())
            .collect();
        Some((items, nouvelles, debut, e.generation))
    }) else {
        return;
    };
    for c in &nouvelles {
        items.push(GalerieItem {
            image: Image::default(),
            prete: false,
            profil: SharedString::from(nom_profil(c)),
            date: SharedString::from(date(c.date)),
        });
    }
    let a = app.clone();
    lancer(async move {
        for (k, c) in nouvelles.into_iter().enumerate() {
            let chemin = c.chemin.clone();
            let img = a
                .bloquant(move || galerie::charger(&chemin, MINIATURE.0, MINIATURE.1))
                .await;
            // la page a été quittée ou la liste refaite entre-temps
            if ETAT.with(|e| e.borrow().generation) != generation {
                return;
            }
            let ligne = debut + k;
            if let Some(mut item) = items.row_data(ligne) {
                if let Some(img) = img {
                    item.image = Image::from_rgba8(images::tampon(&img));
                }
                item.prete = true;
                items.set_row_data(ligne, item);
            }
        }
    });
}

fn ouvrir_grande(app: &Rc<App>, i: i32) {
    let Some(c) = capture(i) else {
        return;
    };
    let g = app.ui.global::<GalerieState>();
    // la capture suivante n'est peut-être pas encore dans la grille
    let montrees = ETAT.with(|e| e.borrow().items.as_ref().map_or(0, |m| m.row_count()));
    if i as usize >= montrees {
        montrer_plus(app);
    }
    g.set_ouverte(i);
    g.set_grande_prete(false);
    g.set_grande(Image::default());
    let a = app.clone();
    lancer(async move {
        let chemin = c.chemin.clone();
        let img = a
            .bloquant(move || galerie::charger(&chemin, GRANDE.0, GRANDE.1))
            .await;
        let g = a.ui.global::<GalerieState>();
        // une autre capture a été ouverte (ou la visionneuse fermée) entre-temps
        if g.get_ouverte() != i {
            return;
        }
        if let Some(img) = img {
            g.set_grande(Image::from_rgba8(images::tampon(&img)));
        }
        g.set_grande_prete(true);
    });
}

/// La capture devient le fond de l'accueil et des options (images de fond rallumées).
async fn definir_fond(app: &Rc<App>, i: i32) {
    let Some(c) = capture(i) else {
        return;
    };
    let chemin = c.chemin.clone();
    let resultat = app
        .bloquant(move || {
            galerie::definir_fond(&chemin)?;
            galerie::fond_perso().ok_or_else(|| anyhow::anyhow!("image illisible"))
        })
        .await;
    match resultat {
        Ok(img) => {
            misty_core::systeme::reglages::modifier(|r| r.images_fond = true);
            let theme = app.ui.global::<crate::Theme>();
            theme.set_images_fond(true);
            theme.set_fond_perso(Image::from_rgba8(images::tampon(&img)));
            theme.set_fond_perso_actif(true);
            app.ui.global::<crate::SettingsState>().set_bg_images(true);
            super::dialogs::info(app, &loc::t("Galerie_Fond"), &loc::t("Galerie_Fond_Fait")).await;
        }
        Err(e) => {
            super::dialogs::erreur(app, &loc::t("Galerie_Fond"), &e.to_string()).await;
        }
    }
}

fn fermer_grande(app: &App) {
    let g = app.ui.global::<GalerieState>();
    g.set_ouverte(-1);
    g.set_grande(Image::default());
    g.set_grande_prete(false);
}

async fn supprimer(app: &Rc<App>, i: i32) {
    let Some(c) = capture(i) else {
        return;
    };
    let ok = super::dialogs::confirmer(
        app,
        &loc::t("Galerie_Supprimer_Titre"),
        &loc::t("Galerie_Supprimer_Texte"),
        Some(&loc::t("Galerie_Supprimer")),
        None,
        true,
    )
    .await;
    if !ok {
        return;
    }
    let chemin = c.chemin.clone();
    if let Err(e) = app.bloquant(move || galerie::supprimer(&chemin)).await {
        super::dialogs::erreur(app, &loc::t("Galerie_Supprimer"), &e.to_string()).await;
        return;
    }
    let g = app.ui.global::<GalerieState>();
    let ouverte = g.get_ouverte();
    fermer_grande(app);
    charger_liste(app, g.get_filtre().max(0) as usize).await;
    // la visionneuse reste ouverte, sur la capture suivante (ou la précédente, à la fin)
    if ouverte >= 0 {
        let total = g.get_total();
        if total > 0 {
            ouvrir_grande(app, ouverte.min(total - 1));
        }
    }
}
