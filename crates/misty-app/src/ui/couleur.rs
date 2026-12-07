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
//! Couleur principale choisie sur la roue (Paramètres › Apparence) : teinte et saturation sur la
//! roue, luminosité sur la barre, ou un code « #RRGGBB ».

use super::App;
use crate::{SettingsState, Theme};
use misty_core::systeme::reglages::{self, ACCENT_PERSO};
use slint::{ComponentHandle, Image, Rgba8Pixel, SharedPixelBuffer, SharedString};
use std::cell::Cell;
use std::rc::Rc;

/// Côté de l'image de la roue, en pixels (affichée en 180 px : nette sur un écran à 200 %).
const COTE: u32 = 360;
/// Côté de la petite roue de la pastille (22 px à l'écran).
const COTE_PASTILLE: u32 = 44;
/// Luminosité minimale : en dessous, la couleur principale serait du noir illisible.
const LUMINOSITE_MIN: f32 = 0.2;

/// Teinte (0..360), saturation et luminosité (0..1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hsv {
    pub h: f32,
    pub s: f32,
    pub v: f32,
}

pub fn en_rgb(c: Hsv) -> [u8; 3] {
    let h = c.h.rem_euclid(360.0) / 60.0;
    let x = c.v * c.s;
    let m = c.v - x;
    let f = x * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (x, f, 0.0),
        1 => (f, x, 0.0),
        2 => (0.0, x, f),
        3 => (0.0, f, x),
        4 => (f, 0.0, x),
        _ => (x, 0.0, f),
    };
    [r, g, b].map(|k| ((k + m) * 255.0).round().clamp(0.0, 255.0) as u8)
}

pub fn en_hsv([r, g, b]: [u8; 3]) -> Hsv {
    let [r, g, b] = [r, g, b].map(|k| k as f32 / 255.0);
    let max = r.max(g).max(b);
    let ecart = max - r.min(g).min(b);
    let h = if ecart == 0.0 {
        0.0
    } else if max == r {
        60.0 * ((g - b) / ecart).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / ecart + 2.0)
    } else {
        60.0 * ((r - g) / ecart + 4.0)
    };
    Hsv {
        h,
        s: if max == 0.0 { 0.0 } else { ecart / max },
        v: max,
    }
}

/// « #E5489C » (ou « E5489C », « #e48 ») → couleur.
pub fn lire_hex(texte: &str) -> Option<[u8; 3]> {
    let t = texte.trim().trim_start_matches('#');
    let t: String = match t.len() {
        3 => t.chars().flat_map(|c| [c, c]).collect(),
        6 => t.to_string(),
        _ => return None,
    };
    let n = u32::from_str_radix(&t, 16).ok()?;
    Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}

pub fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// La roue : la teinte tourne autour du centre, la saturation va du blanc (centre) au bord.
fn image_roue(cote: u32) -> Image {
    let mut tampon = SharedPixelBuffer::<Rgba8Pixel>::new(cote, cote);
    let c = cote as f32 / 2.0;
    for (i, p) in tampon.make_mut_slice().iter_mut().enumerate() {
        let x = (i as u32 % cote) as f32 + 0.5 - c;
        let y = (i as u32 / cote) as f32 + 0.5 - c;
        let r = (x * x + y * y).sqrt() / c;
        // bord lissé sur un pixel
        let opacite = ((1.0 - r) * c + 0.5).clamp(0.0, 1.0);
        let [rouge, vert, bleu] = en_rgb(Hsv {
            h: y.atan2(x).to_degrees(),
            s: r.min(1.0),
            v: 1.0,
        });
        *p = Rgba8Pixel::new(
            (rouge as f32 * opacite) as u8,
            (vert as f32 * opacite) as u8,
            (bleu as f32 * opacite) as u8,
            (opacite * 255.0) as u8,
        );
    }
    Image::from_rgba8_premultiplied(tampon)
}

fn couleur([r, g, b]: [u8; 3]) -> slint::Color {
    slint::Color::from_rgb_u8(r, g, b)
}

/// La couleur enregistrée (ou None : pas de couleur perso).
pub fn enregistree() -> Option<[u8; 3]> {
    let r = reglages::lire();
    (r.accent == ACCENT_PERSO)
        .then(|| lire_hex(&r.accent_perso))
        .flatten()
}

/// Couleur principale au démarrage.
pub fn appliquer_au_demarrage(app: &App) {
    let theme = app.ui.global::<Theme>();
    let r = reglages::lire();
    if let Some(rgb) = lire_hex(&r.accent_perso) {
        theme.set_accent_perso(couleur(rgb));
    }
    let choix = match enregistree() {
        Some(_) => ACCENT_PERSO as i32,
        None if r.accent == ACCENT_PERSO => 0,
        None => r.accent.min(8) as i32,
    };
    theme.set_accent_choice(choix);
}

pub fn installer(app: &Rc<App>) {
    let st = app.ui.global::<SettingsState>();
    st.set_wheel_icon(image_roue(COTE_PASTILLE));
    let depart = lire_hex(&reglages::lire().accent_perso).unwrap_or([0xE5, 0x48, 0x9C]);
    let actuelle = Rc::new(Cell::new(en_hsv(depart)));
    afficher(app, actuelle.get(), false);

    let (a, c) = (app.clone(), actuelle.clone());
    st.on_accent_selected(move |i| {
        let st = a.ui.global::<SettingsState>();
        if i == ACCENT_PERSO as i32 {
            // la roue s'ouvre (ou se referme), et sa couleur devient la couleur principale
            if st.get_wheel().size().width == 0 {
                st.set_wheel(image_roue(COTE));
            }
            st.set_wheel_open(
                !st.get_wheel_open() || a.ui.global::<Theme>().get_accent_choice() != i,
            );
            afficher(&a, c.get(), true);
        } else {
            let i = i.clamp(0, 8);
            st.set_wheel_open(false);
            reglages::modifier(|r| r.accent = i as u8);
            a.ui.global::<Theme>().set_accent_choice(i);
        }
    });
    let (a, c) = (app.clone(), actuelle.clone());
    st.on_wheel_picked(move |x, y| {
        let mut hsv = c.get();
        hsv.h = y.atan2(x).to_degrees().rem_euclid(360.0);
        hsv.s = (x * x + y * y).sqrt().min(1.0);
        c.set(hsv);
        afficher(&a, hsv, false);
    });
    let (a, c) = (app.clone(), actuelle.clone());
    st.on_wheel_value_picked(move |v| {
        let mut hsv = c.get();
        hsv.v = v.clamp(LUMINOSITE_MIN, 1.0);
        c.set(hsv);
        afficher(&a, hsv, false);
    });
    // fin du glisser : on enregistre (pas à chaque mouvement)
    let (a, c) = (app.clone(), actuelle.clone());
    st.on_wheel_done(move || afficher(&a, c.get(), true));
    let (a, c) = (app.clone(), actuelle);
    st.on_custom_hex_entered(move |texte| {
        let Some(rgb) = lire_hex(&texte) else {
            // code invalide : on remet celui de la couleur actuelle
            afficher(&a, c.get(), false);
            return;
        };
        let mut hsv = en_hsv(rgb);
        hsv.v = hsv.v.max(LUMINOSITE_MIN);
        c.set(hsv);
        afficher(&a, hsv, true);
    });
}

/// Montre la couleur (roue, barre, code) et en fait la couleur principale.
fn afficher(app: &App, hsv: Hsv, enregistrer: bool) {
    let st = app.ui.global::<SettingsState>();
    let rgb = en_rgb(hsv);
    let (sin, cos) = hsv.h.to_radians().sin_cos();
    st.set_wheel_x(cos * hsv.s);
    st.set_wheel_y(sin * hsv.s);
    st.set_wheel_value(hsv.v);
    st.set_wheel_pure(couleur(en_rgb(Hsv { v: 1.0, ..hsv })));
    st.set_custom_hex(SharedString::from(hex(rgb)));
    let theme = app.ui.global::<Theme>();
    theme.set_accent_perso(couleur(rgb));
    if enregistrer {
        theme.set_accent_choice(ACCENT_PERSO as i32);
        reglages::modifier(|r| {
            r.accent = ACCENT_PERSO;
            r.accent_perso = hex(rgb);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aller_retour_rgb_hsv() {
        for rgb in [
            [0xE5, 0x48, 0x9C],
            [0, 0, 0],
            [255, 255, 255],
            [0x14, 0xB8, 0xC9],
            [255, 0, 0],
        ] {
            assert_eq!(en_rgb(en_hsv(rgb)), rgb);
        }
    }

    #[test]
    fn codes_hex() {
        assert_eq!(lire_hex("#E5489C"), Some([0xE5, 0x48, 0x9C]));
        assert_eq!(lire_hex(" e48 "), Some([0xEE, 0x44, 0x88]));
        assert_eq!(lire_hex("#12345"), None);
        assert_eq!(lire_hex("zzzzzz"), None);
        assert_eq!(hex([0xE5, 0x48, 0x9C]), "#E5489C");
    }
}
