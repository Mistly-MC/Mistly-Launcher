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
//! Rendu en direct du studio (onglet Skin) : un fil dédié dessine le personnage à la demande de
//! l'interface (une demande par image tant que le studio est visible), avec l'angle de la caméra et
//! l'animation choisis. Si un dessin est déjà en cours, la demande est ignorée : on ne prend jamais
//! de retard, on saute simplement une image.

use super::App;
use crate::SkinState;
use image::RgbaImage;
use misty_core::media::skins::{self, Anim};
use slint::{ComponentHandle, Image, Rgba8Pixel, SharedPixelBuffer};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

/// Au repos (caméra immobile, animation « repos »), temps minimal entre deux images.
const REPOS: std::time::Duration = std::time::Duration::from_millis(30);
/// Une image demandée qui n'arrive pas dans ce délai est considérée perdue.
const BLOCAGE: std::time::Duration = std::time::Duration::from_secs(2);

/// Ce que porte le personnage dessiné.
#[derive(Default)]
struct Modele {
    skin: Option<Arc<RgbaImage>>,
    cape: Option<Arc<RgbaImage>>,
    /// Cape animée (celle de l'équipe Mistly) : ses images, dessinées tour à tour à la place de `cape`
    cape_animee: Option<Arc<Vec<Arc<RgbaImage>>>>,
    fin: bool,
    elytres: bool,
    /// Cosmétiques 3D du site portés (clés de skins::modele : « cloudly »…)
    cosmetiques: Vec<&'static str>,
    /// Les ailes de brume teintes (sinon celles du modèle)
    ailes: Option<Arc<skins::Modele3d>>,
}

static MODELE: Mutex<Modele> = Mutex::new(Modele {
    skin: None,
    cape: None,
    cape_animee: None,
    fin: false,
    elytres: false,
    cosmetiques: Vec::new(),
    ailes: None,
});
static OCCUPE: AtomicBool = AtomicBool::new(false);
static DEMANDES: OnceLock<mpsc::Sender<(f32, f32, i32)>> = OnceLock::new();
/// Partie du corps visible en chaque pixel de la dernière image (voir skins::rendre_live_parties).
static PARTIES: Mutex<Vec<u8>> = Mutex::new(Vec::new());

/// Parties teintées au prochain rendu : celles de l'emplacement que la souris survole.
static SURVOL: Mutex<Vec<u8>> = Mutex::new(Vec::new());

/// Emplacement de cosmétique d'une partie du corps : 0 cape (dos, corps, cape), 1 ailes, 2 chapeau.
pub fn emplacement(partie: u8) -> Option<i32> {
    use skins::partie::*;
    match partie {
        TETE => Some(2),
        ELYTRES => Some(1),
        CAPE => Some(0),
        _ => None,
    }
}

/// La souris survole le point (u, v) du personnage : les parties de cet emplacement seront
/// teintées au prochain rendu. Renvoie l'emplacement (-1 : aucun).
pub fn survoler(u: f32, v: f32) -> i32 {
    let place = partie(u, v).and_then(emplacement).unwrap_or(-1);
    let parties: Vec<u8> = (0..=skins::partie::ELYTRES)
        .filter(|&p| emplacement(p) == Some(place))
        .collect();
    if let Ok(mut s) = SURVOL.lock() {
        *s = parties;
    }
    place
}

/// Partie du corps sous un point de l'image affichée (u, v entre 0 et 1), s'il y en a une.
pub fn partie(u: f32, v: f32) -> Option<u8> {
    if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) {
        return None;
    }
    let cote = skins::LIVE as f32;
    let (x, y) = ((u * cote) as usize, (v * cote) as usize);
    let carte = PARTIES.lock().ok()?;
    carte
        .get(y * skins::LIVE as usize + x)
        .copied()
        .filter(|&p| p != skins::partie::AUCUNE)
}

pub fn installer(app: &Rc<App>) {
    let (tx, rx) = mpsc::channel::<(f32, f32, i32)>();
    let fenetre = app.ui.as_weak();
    std::thread::Builder::new()
        .name("studio".into())
        .spawn(move || {
            let debut = Instant::now();
            while let Ok(mut demande) = rx.recv() {
                // seulement la plus récente
                while let Ok(d) = rx.try_recv() {
                    demande = d;
                }
                let (skin, cape, fin, elytres, cosmetiques, ailes) = {
                    let m = MODELE.lock().unwrap_or_else(|e| e.into_inner());
                    // une cape animée change d'image au rythme du jeu
                    let cape = match &m.cape_animee {
                        Some(images) if !images.is_empty() => {
                            let n = debut.elapsed().as_millis() as u64 / skins::TEAM_IMAGE_MS;
                            Some(images[(n % images.len() as u64) as usize].clone())
                        }
                        _ => m.cape.clone(),
                    };
                    (
                        m.skin.clone(),
                        cape,
                        m.fin,
                        m.elytres,
                        m.cosmetiques.clone(),
                        m.ailes.clone(),
                    )
                };
                let modeles: Vec<&skins::Modele3d> = cosmetiques
                    .iter()
                    .filter_map(|c| match (*c, &ailes) {
                        ("mist_wings", Some(a)) => Some(a.as_ref()),
                        _ => skins::modele(c),
                    })
                    .collect();
                let (yaw, pitch, anim) = demande;
                let surbrillance = SURVOL.lock().map(|s| s.clone()).unwrap_or_default();
                // une image ratée (panique) ne doit pas arrêter le studio pour de bon
                let rendu = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    skin.and_then(|skin| {
                        skins::rendre_live_modeles(
                            &skin,
                            cape.as_deref(),
                            fin,
                            elytres,
                            Anim::depuis(anim),
                            debut.elapsed().as_secs_f32(),
                            yaw.to_radians(),
                            pitch.to_radians(),
                            &surbrillance,
                            &modeles,
                        )
                    })
                }))
                .unwrap_or(None);
                let Some((image, carte)) = rendu else {
                    OCCUPE.store(false, Ordering::SeqCst);
                    continue;
                };
                if let Ok(mut p) = PARTIES.lock() {
                    *p = carte;
                }
                let tampon = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
                    image.as_raw(),
                    image.width(),
                    image.height(),
                );
                let envoye = fenetre.upgrade_in_event_loop(move |ui| {
                    let st = ui.global::<SkinState>();
                    st.set_live(Image::from_rgba8(tampon));
                    st.set_live_ready(true);
                    OCCUPE.store(false, Ordering::SeqCst);
                });
                if envoye.is_err() {
                    break; // fenêtre fermée
                }
            }
        })
        .expect("fil du studio");
    let _ = DEMANDES.set(tx);

    // Dernière image demandée : (angles, animation, instant)
    let derniere = std::cell::Cell::new((f32::NAN, f32::NAN, -1, Instant::now()));
    // Image demandée et pas encore rendue depuis : au-delà de `BLOCAGE`, on n'attend plus (une
    // image perdue ne doit pas figer le studio)
    let demandee = std::cell::Cell::new(Instant::now());
    app.ui
        .global::<SkinState>()
        .on_render_frame(move |yaw, pitch, anim| {
            // Personnage au repos et caméra immobile : seule la respiration bouge, 30 images par
            // seconde suffisent. Dès qu'on tourne le personnage ou qu'il marche, court ou vole, on
            // revient à une image par rafraîchissement.
            let (y, p, a, quand) = derniere.get();
            if anim == 0 && a == anim && y == yaw && p == pitch && quand.elapsed() < REPOS {
                return;
            }
            if OCCUPE.swap(true, Ordering::SeqCst) && demandee.get().elapsed() < BLOCAGE {
                return; // image précédente pas encore finie : on saute celle-ci
            }
            demandee.set(Instant::now());
            derniere.set((yaw, pitch, anim, Instant::now()));
            if let Some(tx) = DEMANDES.get() {
                if tx.send((yaw, pitch, anim)).is_err() {
                    OCCUPE.store(false, Ordering::SeqCst);
                }
            }
        });
}

/// Change ce que porte le personnage (skin, bras fins, cape ou élytres).
/// Les ailes de brume teintes, à la place de celles du modèle.
pub fn teindre_ailes(ailes: Option<Arc<skins::Modele3d>>) {
    if let Ok(mut m) = MODELE.lock() {
        m.ailes = ailes;
    }
}

/// Cosmétiques 3D portés par le personnage du studio.
pub fn porter(cosmetiques: Vec<&'static str>) {
    if let Ok(mut m) = MODELE.lock() {
        m.cosmetiques = cosmetiques;
    }
}

type Images = Arc<Vec<Arc<RgbaImage>>>;

/// Les images de `cape` si elle est animée (l'équipe, Shattered SMP), décodées une fois pour toutes.
fn images_animees(cape: &[u8]) -> Option<Images> {
    static TEAM: OnceLock<Images> = OnceLock::new();
    static SHATTERED: OnceLock<Images> = OnceLock::new();
    let (cache, textures) = if cape == skins::texture_team() {
        (&TEAM, &skins::TEXTURES_TEAM)
    } else if cape == skins::texture_shattered() {
        (&SHATTERED, &skins::TEXTURES_SHATTERED)
    } else {
        return None;
    };
    let images = cache.get_or_init(|| {
        Arc::new(
            textures
                .iter()
                .filter_map(|png| image::load_from_memory(png).ok())
                .map(|i| Arc::new(i.to_rgba8()))
                .collect(),
        )
    });
    Some(images.clone())
}

pub fn definir(png: &[u8], fin: bool, cape: Option<&[u8]>, elytres: bool) {
    let animee = cape.and_then(images_animees);
    let skin = image::load_from_memory(png)
        .ok()
        .map(|i| Arc::new(i.to_rgba8()));
    let cape = cape
        .and_then(|c| image::load_from_memory(c).ok())
        .map(|i| Arc::new(i.to_rgba8()));
    let mut m = MODELE.lock().unwrap_or_else(|e| e.into_inner());
    if skin.is_some() {
        m.skin = skin;
    }
    m.cape_animee = animee;
    m.cape = cape;
    m.fin = fin;
    m.elytres = elytres;
}
