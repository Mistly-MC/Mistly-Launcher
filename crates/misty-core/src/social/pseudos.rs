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
//! Liste des pseudos hors-ligne, stockée dans listpseudo.txt ("listpseudo=a,b,c").

use crate::systeme::paths;
use std::fs;
use std::sync::atomic::{AtomicU64, Ordering};

/// Change à chaque écriture de la liste : l'accueil la recharge (la synchronisation du Mist ID
/// peut l'écrire en arrière-plan).
static VERSION: AtomicU64 = AtomicU64::new(0);

pub fn version() -> u64 {
    VERSION.load(Ordering::Relaxed)
}

const CLE: &str = "listpseudo=";

/// Pseudo que les versions d'avant 0.4.3 ajoutaient d'office à la liste.
pub const ANCIEN_PSEUDO_DEFAUT: &str = "Mistly";

/// Crée la liste (vide : le premier lancement fait choisir un compte). Le pseudo « Mistly » que
/// les anciennes versions ajoutaient d'office en est retiré, une seule fois (`retirer_defaut`) : un
/// joueur qui veut vraiment ce pseudo peut le remettre. Renvoie true s'il vient d'être retiré.
pub fn initialiser(retirer_defaut: bool) -> bool {
    let _ = fs::create_dir_all(paths::data_dir());
    if !paths::profiles_file().exists() {
        let _ =
            crate::systeme::fichiers::ecrire_atomique(paths::profiles_file(), format!("{CLE}\r\n"));
        return false;
    }
    let present = retirer_defaut && lire().iter().any(|p| p == ANCIEN_PSEUDO_DEFAUT);
    if present {
        supprimer(ANCIEN_PSEUDO_DEFAUT);
    }
    present
}

pub fn lire() -> Vec<String> {
    let Ok(texte) = fs::read_to_string(paths::profiles_file()) else {
        return Vec::new();
    };
    let mut resultat = Vec::new();
    for ligne in texte.lines() {
        if let Some(valeur) = ligne.strip_prefix(CLE) {
            if !valeur.is_empty() {
                resultat.extend(valeur.split(',').map(str::to_string));
            }
        }
    }
    resultat
}

pub fn ajouter(pseudo: &str) {
    if pseudo.trim().is_empty() {
        return;
    }
    let mut pseudos = lire();
    if pseudos.iter().any(|p| p == pseudo) {
        return;
    }
    pseudos.push(pseudo.to_string());
    ecrire(&pseudos);
}

pub fn supprimer(pseudo: &str) {
    let mut pseudos = lire();
    let avant = pseudos.len();
    pseudos.retain(|p| p != pseudo);
    if pseudos.len() != avant {
        ecrire(&pseudos);
    }
}

fn ecrire(pseudos: &[String]) {
    let Ok(texte) = fs::read_to_string(paths::profiles_file()) else {
        return;
    };
    let nouvelle = format!("{CLE}{}", pseudos.join(","));
    let mut lignes: Vec<String> = texte.lines().map(str::to_string).collect();
    match lignes.iter().position(|l| l.starts_with(CLE)) {
        Some(i) => lignes[i] = nouvelle,
        None => lignes.push(nouvelle),
    }
    let _ = crate::systeme::fichiers::ecrire_atomique(
        paths::profiles_file(),
        lignes.join("\r\n") + "\r\n",
    );
    VERSION.fetch_add(1, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aucun_compte_par_defaut() {
        let d = std::env::temp_dir().join(format!("misty-pseudos-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let _garde = crate::systeme::contexte::pour_test(&d);
        // première installation : la liste est vide
        assert!(!initialiser(true));
        assert!(lire().is_empty());
        // le « Mistly » d'une ancienne version part, les autres restent
        ajouter(ANCIEN_PSEUDO_DEFAUT);
        ajouter("Steve");
        assert!(initialiser(true));
        assert_eq!(lire(), ["Steve"]);
        // une seule fois : remis par le joueur, il reste
        ajouter(ANCIEN_PSEUDO_DEFAUT);
        assert!(!initialiser(false));
        assert_eq!(lire().len(), 2);
        let _ = fs::remove_dir_all(&d);
    }
}
