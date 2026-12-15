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
//! Notes de version du CHANGELOG.md intégré à l'exe, pour le récapitulatif montré après une mise à
//! jour (`nouveautes.rs`). Toutes les notes sont sur https://mistly.cc/patch-notes.

use misty_core::systeme::{app_info, update};

const CHANGELOG: &str = include_str!("../../../../CHANGELOG.md");
/// Première version publiée dans les releases GitHub de Mistly-MC/Mistly-Launcher.
const PREMIERE_RELEASE: &str = "0.3.0";

/// Genre d'une ligne : intertitre, ligne simple, nouveauté, correction.
const INTERTITRE: i32 = -1;
const SIMPLE: i32 = 0;
const NOUVEAU: i32 = 1;
const CORRIGE: i32 = 2;

/// Une version du CHANGELOG.
struct Section {
    titre: String,
    lignes: Vec<String>,
    genres: Vec<i32>,
}

/// Markdown d'une version : « - texte » = une ligne, « ### titre » = un intertitre.
/// « New … » est une nouveauté, « Fixed: … » une correction (préfixe retiré : la page l'affiche
/// en étiquette).
fn lignes(markdown: &str) -> (Vec<String>, Vec<i32>) {
    let (mut lignes, mut genres) = (Vec::new(), Vec::new());
    for l in markdown.lines().map(str::trim) {
        if let Some(t) = l.strip_prefix("- ").or_else(|| l.strip_prefix("* ")) {
            let t = t.replace(['`', '*'], "");
            let (texte, genre) =
                if let Some(reste) = t.strip_prefix("Fixed:").or_else(|| t.strip_prefix("Fix:")) {
                    (majuscule(reste.trim()), CORRIGE)
                } else if let Some(reste) = t.strip_prefix("New:") {
                    (majuscule(reste.trim()), NOUVEAU)
                } else if t.starts_with("New ") {
                    (t, NOUVEAU)
                } else {
                    (t, SIMPLE)
                };
            lignes.push(texte);
            genres.push(genre);
        } else if l.starts_with('#') {
            let t = l.trim_start_matches('#').trim();
            if !t.is_empty() {
                lignes.push(t.to_string());
                genres.push(INTERTITRE);
            }
        }
    }
    (lignes, genres)
}

fn majuscule(texte: &str) -> String {
    let mut c = texte.chars();
    c.next()
        .map(|p| p.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

/// Notes du CHANGELOG.md intégré pour les versions après `avant` (exclue) jusqu'à celle qui tourne,
/// de la plus récente à la plus ancienne : (version, lignes, genres). Sans section qui convienne
/// (build de dev, version inconnue) : la première section, celle de la version en cours.
pub fn notes_depuis(avant: Option<&str>) -> Vec<(String, Vec<String>, Vec<i32>)> {
    let toutes = integre();
    let choisies: Vec<(String, Vec<String>, Vec<i32>)> = toutes
        .iter()
        .filter(|s| !update::est_plus_recente(&s.titre, app_info::VERSION))
        .filter(|s| match avant {
            Some(a) => update::est_plus_recente(&s.titre, a),
            None => s.titre == app_info::VERSION,
        })
        .map(|s| (s.titre.clone(), s.lignes.clone(), s.genres.clone()))
        .collect();
    if !choisies.is_empty() {
        return choisies;
    }
    toutes
        .into_iter()
        .take(1)
        .map(|s| (s.titre, s.lignes, s.genres))
        .collect()
}

/// CHANGELOG.md intégré : « ## version » = une section, gardée si elle a été publiée sur GitHub.
fn integre() -> Vec<Section> {
    let mut sections = Vec::new();
    let mut courante: Option<(String, String)> = None;
    let finir = |c: Option<(String, String)>, sections: &mut Vec<Section>| {
        if let Some((titre, texte)) = c {
            if !update::est_plus_recente(PREMIERE_RELEASE, &titre) {
                let (lignes, genres) = lignes(&texte);
                sections.push(Section {
                    titre,
                    lignes,
                    genres,
                });
            }
        }
    };
    for ligne in CHANGELOG.lines() {
        if let Some(titre) = ligne.strip_prefix("## ") {
            finir(courante.take(), &mut sections);
            courante = Some((titre.trim().to_string(), String::new()));
        } else if let Some((_, texte)) = courante.as_mut() {
            texte.push_str(ligne);
            texte.push('\n');
        }
    }
    finir(courante, &mut sections);
    sections
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changelog_integre_depuis_la_premiere_release() {
        let s = integre();
        // titres tels que publiés ("0.3.8-beta.1")
        assert_eq!(
            s.first().map(|x| x.titre.clone()),
            Some(app_info::VERSION.to_string())
        );
        assert_eq!(s.last().map(|x| x.titre.as_str()), Some("0.3.0"));
        assert!(
            s[0].genres.contains(&INTERTITRE),
            "intertitres de la version actuelle"
        );
    }

    #[test]
    fn notes_apres_une_mise_a_jour() {
        // depuis 0.5.1 : toutes les versions plus récentes, jusqu'à celle qui tourne
        let n = notes_depuis(Some("0.5.1"));
        assert_eq!(n.first().map(|x| x.0.as_str()), Some(app_info::VERSION));
        assert!(n.iter().all(|x| update::est_plus_recente(&x.0, "0.5.1")));
        assert!(n.iter().any(|x| x.0 == "0.5.2-beta.1"));
        // version d'avant inconnue : seulement celle qui tourne
        let n = notes_depuis(None);
        assert_eq!(n.len(), 1);
        assert_eq!(n[0].0, app_info::VERSION);
    }

    #[test]
    fn genres_des_lignes() {
        let (l, g) = lignes(
            "### Launcher\n- New Reach module\n- Fixed: dragging was wrong\n- The ping is faster",
        );
        assert_eq!(g, [INTERTITRE, NOUVEAU, CORRIGE, SIMPLE]);
        assert_eq!(l[0], "Launcher");
        assert_eq!(l[2], "Dragging was wrong");
    }
}
