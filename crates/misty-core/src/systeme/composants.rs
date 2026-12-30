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
//! Composants : des launchers en plus dans la barre du haut, à côté d'Horizon. Un sponsor a ainsi le
//! sien sans quitter Mistly. Le joueur les ajoute dans l'onglet Serveurs, filtre Composants.
//!
//! Pour un nouveau composant : une ligne dans `CATALOGUE` et sa description dans les langues.

use crate::systeme::reglages;

pub struct Composant {
    /// Gardé dans les réglages : ne jamais le changer
    pub id: &'static str,
    pub nom: &'static str,
    /// Sa couleur (0xRRGGBB) : sa pastille et le fond de sa page
    pub couleur: u32,
    /// Clé de sa description
    pub description: &'static str,
    pub sponsor: bool,
    /// Son client peut être lancé. Faux : sa page dit « Bientôt »
    pub pret: bool,
}

pub const CATALOGUE: &[Composant] = &[Composant {
    id: "sparnacraft",
    nom: "Sparnacraft",
    // provisoire : Sparnacraft n'a pas encore donné sa couleur, son logo ni sa liste de mods
    couleur: 0xE3B04B,
    description: "Comp_Sparnacraft",
    sponsor: true,
    pret: false,
}];

/// Les composants ajoutés, dans l'ordre. Un composant qui n'existe plus est ignoré.
pub fn ajoutes() -> Vec<&'static Composant> {
    reglages::lire()
        .composants
        .iter()
        .filter_map(|id| CATALOGUE.iter().find(|c| c.id == id))
        .collect()
}

/// Ajoute le composant, ou le retire s'il l'était déjà.
pub fn basculer(id: &str) {
    if !CATALOGUE.iter().any(|c| c.id == id) {
        return;
    }
    reglages::modifier(|r| {
        if r.composants.iter().any(|c| c == id) {
            r.composants.retain(|c| c != id);
        } else {
            r.composants.push(id.to_string());
        }
    });
}

/// Place, parmi les composants ajoutés, de celui affiché au dernier lancement.
pub fn choisi() -> Option<usize> {
    let id = reglages::lire().composant_choisi;
    ajoutes().iter().position(|c| c.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ajouter_choisir_retirer() {
        let d = std::env::temp_dir().join(format!("misty-comp-{}", uuid::Uuid::new_v4().simple()));
        let _garde = crate::systeme::contexte::pour_test(&d);
        assert!(ajoutes().is_empty() && choisi().is_none());
        basculer("sparnacraft");
        basculer("inconnu");
        reglages::modifier(|r| r.composant_choisi = "sparnacraft".into());
        assert_eq!(ajoutes().len(), 1);
        assert_eq!(choisi(), Some(0));
        basculer("sparnacraft");
        assert!(ajoutes().is_empty() && choisi().is_none());
        let _ = std::fs::remove_dir_all(&d);
    }
}
