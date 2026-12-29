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
//! Fenêtre « Importer un modpack » : ceux des autres launchers, à cocher, ou un fichier, ou un code.

use super::{dialogs, images, lancer, maj_ligne, modele, modele_textes, App};
use crate::{ImportItem, ImportState};
use misty_core::contenu::autres::{self, Trouve};
use misty_core::contenu::modpack;
use misty_core::systeme::loc;
use slint::{ComponentHandle, Image, Model};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

#[derive(Default)]
pub struct Etat {
    trouves: Vec<Ligne>,
    arret: Arc<AtomicBool>,
}

struct Ligne {
    trouve: Trouve,
    coche: bool,
    icone: Option<Image>,
}

fn s(app: &App) -> ImportState<'_> {
    app.ui.global::<ImportState>()
}

pub fn installer(app: &Rc<App>) {
    let st = s(app);
    let a = app.clone();
    st.on_filter_changed(move || afficher(&a));
    let a = app.clone();
    st.on_toggle(move |i| {
        if let Some(l) = a.importer.borrow_mut().trouves.get_mut(i as usize) {
            l.coche = !l.coche;
        }
        afficher_coches(&a);
    });
    let a = app.clone();
    st.on_toggle_all(move || {
        let voulu = !s(&a).get_all_checked();
        for ligne in s(&a).get_items().iter() {
            a.importer.borrow_mut().trouves[ligne.id as usize].coche = voulu;
        }
        afficher_coches(&a);
    });
    let a = app.clone();
    st.on_start(move || {
        let a = a.clone();
        lancer(async move { copier(&a).await });
    });
    let a = app.clone();
    st.on_from_file(move || {
        s(&a).set_open(false);
        let a = a.clone();
        lancer(async move { super::profiles::importer_fichier(&a).await });
    });
    let a = app.clone();
    st.on_from_code(move || {
        s(&a).set_open(false);
        let a = a.clone();
        lancer(async move { super::profiles::importer_code(&a).await });
    });
    let a = app.clone();
    st.on_close(move || {
        if s(&a).get_running() {
            a.importer.borrow().arret.store(true, Ordering::Relaxed);
        } else {
            s(&a).set_open(false);
        }
    });
}

/// Ouvre la fenêtre, et cherche dans les autres launchers.
pub async fn ouvrir(app: &Rc<App>) {
    let st = s(app);
    if st.get_open() {
        return;
    }
    app.importer.borrow_mut().trouves.clear();
    st.set_filter_index(0);
    afficher(app);
    st.set_searching(true);
    st.set_open(true);
    let trouves = app.bloquant(autres::chercher).await;
    app.importer.borrow_mut().trouves = trouves
        .into_iter()
        .map(|trouve| Ligne {
            trouve,
            coche: false,
            icone: None,
        })
        .collect();
    st.set_searching(false);
    afficher(app);
    charger_icones(app).await;
}

/// Une icône à la fois, chacune affichée dès qu'elle est lue.
async fn charger_icones(app: &Rc<App>) {
    let sources: Vec<_> = app
        .importer
        .borrow()
        .trouves
        .iter()
        .map(|l| (l.trouve.icone.clone(), l.trouve.icone_url.clone()))
        .collect();
    for (i, (fichier, url)) in sources.into_iter().enumerate() {
        let mut image = fichier.and_then(|f| images::depuis_fichier(&f, 128));
        if let (None, Some(url)) = (&image, url) {
            image = images::depuis_url(app, &url).await;
        }
        let Some(image) = image else { continue };
        // la fenêtre a pu être fermée puis rouverte entre-temps
        let Some(()) = app
            .importer
            .borrow_mut()
            .trouves
            .get_mut(i)
            .map(|l| l.icone = Some(image.clone()))
        else {
            return;
        };
        let lignes = s(app).get_items();
        if let Some(n) = lignes.iter().position(|l| l.id == i as i32) {
            maj_ligne(&lignes, n, |l| {
                l.icon = image;
                l.has_icon = true;
            });
        }
    }
}

/// Les filtres (un par launcher trouvé) et la liste.
fn afficher(app: &App) {
    let st = s(app);
    let etat = app.importer.borrow();
    let mut filtres = vec![loc::t("Profil_Filtre_Tous")];
    for l in &etat.trouves {
        if !filtres.iter().skip(1).any(|f| f == l.trouve.launcher) {
            filtres.push(l.trouve.launcher.into());
        }
    }
    let choisi = (st.get_filter_index().max(0) as usize).min(filtres.len() - 1);
    let lignes: Vec<ImportItem> = etat
        .trouves
        .iter()
        .enumerate()
        .filter(|(_, l)| choisi == 0 || l.trouve.launcher == filtres[choisi])
        .map(|(i, l)| ImportItem {
            id: i as i32,
            name: l.trouve.nom.clone().into(),
            detail: detail(&l.trouve).into(),
            launcher: l.trouve.launcher.into(),
            icon: l.icone.clone().unwrap_or_else(images::vide),
            has_icon: l.icone.is_some(),
            checked: l.coche,
            known: l.trouve.deja,
        })
        .collect();
    drop(etat);
    st.set_filters(modele_textes(&filtres));
    st.set_filter_index(choisi as i32);
    st.set_items(modele(lignes));
    afficher_coches(app);
}

/// « 1.20.1 · Fabric · 42 mods »
fn detail(t: &Trouve) -> String {
    let base = format!("{} · {}", t.version_mc, t.loader);
    match t.mods {
        0 => base,
        1 => format!("{base} · {}", loc::t("Profil_UnMod")),
        n => format!("{base} · {}", loc::tf("Profil_NMods", &[&n])),
    }
}

fn afficher_coches(app: &App) {
    let st = s(app);
    let etat = app.importer.borrow();
    let lignes = st.get_items();
    for (n, ligne) in lignes.iter().enumerate() {
        let coche = etat.trouves[ligne.id as usize].coche;
        if ligne.checked != coche {
            maj_ligne(&lignes, n, |l| l.checked = coche);
        }
    }
    st.set_all_checked(lignes.row_count() > 0 && lignes.iter().all(|l| l.checked));
    st.set_checked_count(etat.trouves.iter().filter(|l| l.coche).count() as i32);
}

/// Copie les modpacks cochés l'un après l'autre. Un échec n'arrête pas les suivants.
async fn copier(app: &Rc<App>) {
    let st = s(app);
    if st.get_running() {
        return;
    }
    let choisis: Vec<Trouve> = app
        .importer
        .borrow()
        .trouves
        .iter()
        .filter(|l| l.coche)
        .map(|l| l.trouve.clone())
        .collect();
    let arret = Arc::new(AtomicBool::new(false));
    app.importer.borrow_mut().arret = arret.clone();
    st.set_running(true);
    let (mut copies, mut echecs) = (Vec::new(), Vec::new());
    for (n, t) in choisis.iter().enumerate() {
        let place = if choisis.len() > 1 {
            format!(" ({}/{})", n + 1, choisis.len())
        } else {
            String::new()
        };
        st.set_status(format!("{}{place}", loc::tf("Import_Copie", &[&t.nom])).into());
        st.set_progress(0.0);
        let (t2, arret2, fenetre) = (t.clone(), arret.clone(), app.ui.as_weak());
        let resultat = app
            .bloquant(move || {
                let dernier = AtomicU32::new(0);
                autres::importer(
                    &t2,
                    &|part| {
                        let pour_cent = (part * 100.0) as u32;
                        if dernier.swap(pour_cent, Ordering::Relaxed) != pour_cent {
                            let _ = fenetre.upgrade_in_event_loop(move |ui| {
                                ui.global::<ImportState>().set_progress(part);
                            });
                        }
                    },
                    &arret2,
                )
            })
            .await;
        match resultat {
            Ok(i) => copies.push(i),
            Err(e) if e.to_string() == modpack::ANNULEE => break,
            Err(e) => echecs.push(format!("{} : {e:#}", t.nom)),
        }
    }
    st.set_running(false);
    if !arret.load(Ordering::Relaxed) || !copies.is_empty() {
        st.set_open(false);
    }
    super::profiles::rafraichir_liste(app);
    super::home::rafraichir(app, false);
    // un seul : sa page s'ouvre, comme après un import de fichier
    if let [seul] = copies.as_slice() {
        super::instance::ouvrir(app, seul.clone());
    } else if !copies.is_empty() {
        super::nav_clicked(app, super::page::PROFILS);
    }
    if !echecs.is_empty() {
        dialogs::erreur(
            app,
            &loc::t("Profil_ModpackImpossible"),
            &echecs.join("\n\n"),
        )
        .await;
    }
}
