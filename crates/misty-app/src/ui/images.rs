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
//! Images : logo nuage, icônes distantes (avec cache), images locales.

use super::App;
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// Icônes gardées au plus : au-delà, les plus anciennes sortent (elles se retéléchargent au besoin).
/// Sans limite, une longue séance dans l'explorateur de mods gardait chaque icône vue jusqu'à la
/// fermeture du launcher.
const MAX_ICONES: usize = 300;

/// Cache des icônes distantes (thread de l'interface seulement).
#[derive(Default)]
pub struct Cache {
    images: RefCell<HashMap<String, Option<Image>>>,
    /// URL dans l'ordre d'arrivée (la plus ancienne en tête)
    ordre: RefCell<VecDeque<String>>,
}

impl Cache {
    fn garder(&self, url: &str, image: Option<Image>) {
        let mut images = self.images.borrow_mut();
        let mut ordre = self.ordre.borrow_mut();
        if images.insert(url.to_string(), image).is_none() {
            ordre.push_back(url.to_string());
        }
        while ordre.len() > MAX_ICONES {
            if let Some(ancienne) = ordre.pop_front() {
                images.remove(&ancienne);
            }
        }
    }
}

/// Le nuage de Misty (vignettes sans image, fond, carte de version).
pub fn logo_nuage() -> Image {
    decoder(include_bytes!("../../assets/logo-nuage.png"), 0)
        .map(Image::from_rgba8)
        .unwrap_or_default()
}

/// Décode une image (fichier ou octets) en tampon de pixels, réduite à `max` pixels de large.
pub fn decoder(octets: &[u8], max: u32) -> Option<SharedPixelBuffer<Rgba8Pixel>> {
    let img = image::load_from_memory(octets).ok()?;
    let img = if max > 0 && img.width() > max {
        img.resize(
            max,
            max * img.height() / img.width().max(1),
            image::imageops::FilterType::Triangle,
        )
    } else {
        img
    };
    Some(tampon(&img.to_rgba8()))
}

/// Logo de l'écran de chargement, comme celui de Misty Client (MistyLoading.java) : le nuage en
/// pixel art (20 × 13, chaque pixel en fait 2) puis « MISTLY » dans une police 5 × 7 avec son
/// ombre. Une unité = un pixel du logo : 40 × 40, affiché agrandi sans lissage.
pub fn logo_chargement() -> Image {
    const NUAGE: [&str; 13] = [
        ".......#####........",
        ".....#########......",
        "....###########.....",
        "....############....",
        "..###############...",
        ".#################..",
        "####################",
        "####################",
        "####################",
        ".##################.",
        "....................",
        "..########..######..",
        "....................",
    ];
    // M I S T L Y
    const LETTRES: [&str; 6] = [
        "10001110111010110001100011000110001",
        "11111001000010000100001000010011111",
        "01111100001000001110000010000111110",
        "11111001000010000100001000010000100",
        "10000100001000010000100001000011111",
        "10001100010101000100001000010000100",
    ];
    let (blanc, ligne, ardoise) = (
        image::Rgba([255, 255, 255, 255]),
        image::Rgba([0xDC, 0xE6, 0xFF, 255]),
        image::Rgba([0x3C, 0x54, 0x86, 255]),
    );
    let mut img = image::RgbaImage::new(40, 40);
    for (rang, motif) in NUAGE.iter().enumerate() {
        for (col, c) in motif.chars().enumerate() {
            if c == '#' {
                let couleur = if rang > 10 { ligne } else { blanc };
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    img.put_pixel(col as u32 * 2 + dx, rang as u32 * 2 + dy, couleur);
                }
            }
        }
    }
    // nom centré sous le nuage : 6 lettres de 5 unités, 1 d'écart (35 de large, plus l'ombre),
    // 6 unités plus bas ; ombre puis pixel, dans le même ordre que le client
    let (x0, y0) = (2u32, 26 + 6);
    for (l, lettre) in LETTRES.iter().enumerate() {
        for (i, c) in lettre.chars().enumerate() {
            if c == '1' {
                let (x, y) = (x0 + l as u32 * 6 + i as u32 % 5, y0 + i as u32 / 5);
                img.put_pixel(x + 1, y + 1, ardoise);
                img.put_pixel(x, y, blanc);
            }
        }
    }
    Image::from_rgba8(tampon(&img))
}

/// Le joueur veut des coins carrés (réglage `coins_carres`) : rien n'est arrondi ici non plus.
static CARRE: AtomicBool = AtomicBool::new(false);

pub fn coins_carres(carre: bool) {
    CARRE.store(carre, Ordering::Relaxed);
}

/// L'image découpée en rond (transparente hors du cercle inscrit). Le rendu logiciel de Slint ne
/// découpe pas une image aux coins arrondis de son cadre : les têtes rondes (compte, amis) sont
/// donc arrondies ici.
pub fn rond(image: &Image) -> Image {
    if CARRE.load(Ordering::Relaxed) {
        return image.clone();
    }
    let Some(mut buf) = image.to_rgba8() else {
        return image.clone();
    };
    let (l, h) = (buf.width() as f32, buf.height() as f32);
    let (cx, cy, r) = (l / 2.0, h / 2.0, l.min(h) / 2.0);
    let largeur = buf.width() as usize;
    for (i, px) in buf.make_mut_slice().iter_mut().enumerate() {
        let (x, y) = ((i % largeur) as f32 + 0.5, (i / largeur) as f32 + 0.5);
        let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
        // un pixel de transition, pour un bord net sans escalier
        let couverture = (r - d + 0.5).clamp(0.0, 1.0);
        px.a = (px.a as f32 * couverture) as u8;
    }
    Image::from_rgba8(buf)
}

/// L'image aux coins arrondis de `rayon` pixels : les bannières des serveurs, que le rendu logiciel
/// n'arrondirait pas.
pub fn arrondie(image: &Image, rayon: f32) -> Image {
    if CARRE.load(Ordering::Relaxed) {
        return image.clone();
    }
    let Some(mut buf) = image.to_rgba8() else {
        return image.clone();
    };
    let (l, h) = (buf.width() as f32, buf.height() as f32);
    let largeur = buf.width() as usize;
    for (i, px) in buf.make_mut_slice().iter_mut().enumerate() {
        let (x, y) = ((i % largeur) as f32 + 0.5, (i / largeur) as f32 + 0.5);
        // distance au centre du coin le plus proche, seulement dans les coins
        let (cx, cy) = (x.clamp(rayon, l - rayon), y.clamp(rayon, h - rayon));
        let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
        let couverture = (rayon - d + 0.5).clamp(0.0, 1.0);
        px.a = (px.a as f32 * couverture) as u8;
    }
    Image::from_rgba8(buf)
}

/// Télécharge une image (bannière) et la recadre à `l` × `h` pixels (elle couvre le cadre, centrée).
pub async fn banniere(app: &App, url: &str, l: u32, h: u32) -> Option<Image> {
    if url.is_empty() {
        return None;
    }
    let u = url.to_string();
    let tampon = app
        .bg(async move {
            let octets = misty_core::systeme::http::client()
                .get(&u)
                .send()
                .await
                .ok()?
                .error_for_status()
                .ok()?
                .bytes()
                .await
                .ok()?;
            tokio::task::spawn_blocking(move || {
                let img = image::load_from_memory(&octets).ok()?;
                let filtre = image::imageops::FilterType::Triangle;
                Some(tampon(&img.resize_to_fill(l, h, filtre).to_rgba8()))
            })
            .await
            .ok()?
        })
        .await;
    tampon.map(Image::from_rgba8)
}

pub fn tampon(rgba: &image::RgbaImage) -> SharedPixelBuffer<Rgba8Pixel> {
    SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(rgba.as_raw(), rgba.width(), rgba.height())
}

/// Image locale chargée en mémoire (le fichier n'est pas verrouillé). None si illisible.
pub fn depuis_fichier(chemin: &Path, max: u32) -> Option<Image> {
    let octets = std::fs::read(chemin).ok()?;
    decoder(&octets, max).map(Image::from_rgba8)
}

/// Image distante (icône de projet…), téléchargée en arrière-plan et gardée en cache.
pub async fn depuis_url(app: &App, url: &str) -> Option<Image> {
    depuis_url_taille(app, url, 96).await
}

/// Comme `depuis_url`, avec un plus grand côté de `max` pixels (bannières).
pub async fn depuis_url_taille(app: &App, url: &str, max: u32) -> Option<Image> {
    if url.is_empty() {
        return None;
    }
    if let Some(img) = app.images.images.borrow().get(url) {
        return img.clone();
    }
    let u = url.to_string();
    let tampon = app
        .bg(async move {
            let reponse = misty_core::systeme::http::client()
                .get(&u)
                .send()
                .await
                .ok()?
                .error_for_status()
                .ok()?;
            let octets = reponse.bytes().await.ok()?;
            tokio::task::spawn_blocking(move || decoder(&octets, max))
                .await
                .ok()?
        })
        .await;
    let image = tampon.map(Image::from_rgba8);
    app.images.garder(url, image.clone());
    image
}

/// Image vide (pour les champs `image` des modèles quand il n'y a rien à afficher).
pub fn vide() -> Image {
    Image::default()
}
