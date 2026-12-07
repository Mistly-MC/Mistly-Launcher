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
//! Mistly-Setup.exe : l'installateur universel de Mistly Launcher, écrit en Rust.
//!
//! Il ne contient pas le launcher : il demande la langue, puis la version (Release, Bêta ou Dev
//! build, dont il lit la dernière version sur le site, voir telechargement.rs), puis le dossier
//! et les raccourcis ; il télécharge et vérifie alors la version choisie, et l'installe
//! (installation.rs). Le même exe sert donc pour toutes les versions, même ancien. Si le launcher
//! est déjà installé : mettre à jour (ou réparer, ou changer de canal), ou désinstaller en gardant
//! ou non les données. `--uninstall` (bouton Désinstaller de Windows) ouvre directement la
//! désinstallation ; `--uninstall --quiet` désinstalle sans fenêtre (en gardant les données).

#![cfg_attr(windows, windows_subsystem = "windows")]

mod installation;
mod telechargement;

use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use telechargement::{Cible, Erreur};

slint::include_modules!();

/// Les langues du launcher (crates/misty-core/lang), dont l'installateur lit les clés `Setup_*`.
const LANGUES: &[(&str, &str)] = &[
    ("en", include_str!("../../misty-core/lang/en.json")),
    ("fr", include_str!("../../misty-core/lang/fr.json")),
    ("es", include_str!("../../misty-core/lang/es.json")),
    ("ru", include_str!("../../misty-core/lang/ru.json")),
    ("it", include_str!("../../misty-core/lang/it.json")),
    ("pt", include_str!("../../misty-core/lang/pt.json")),
    ("de", include_str!("../../misty-core/lang/de.json")),
    ("nl", include_str!("../../misty-core/lang/nl.json")),
    ("pl", include_str!("../../misty-core/lang/pl.json")),
    ("tr", include_str!("../../misty-core/lang/tr.json")),
    ("uk", include_str!("../../misty-core/lang/uk.json")),
    ("ko", include_str!("../../misty-core/lang/ko.json")),
    ("id", include_str!("../../misty-core/lang/id.json")),
    ("zh", include_str!("../../misty-core/lang/zh.json")),
    ("ja", include_str!("../../misty-core/lang/ja.json")),
];

/// Textes de l'installateur : langue → clé → texte (seulement `_nom` et les clés `Setup_*`).
type Textes = HashMap<&'static str, HashMap<String, String>>;

fn lire_textes() -> Textes {
    LANGUES
        .iter()
        .map(|(code, json)| {
            let tout: HashMap<String, String> = serde_json::from_str(json).unwrap_or_default();
            let utiles = tout
                .into_iter()
                .filter(|(cle, _)| cle.starts_with("Setup_") || cle == "_nom")
                .collect();
            (*code, utiles)
        })
        .collect()
}

/// Texte traduit (l'anglais si la clé manque), avec `{0}` remplacé par `arg`.
fn traduire(textes: &Textes, langue: &str, cle: &str, arg: &str) -> String {
    let texte = textes
        .get(langue)
        .and_then(|t| t.get(cle))
        .or_else(|| textes.get("en").and_then(|t| t.get(cle)))
        .map(String::as_str)
        .unwrap_or(cle);
    texte.replace("{0}", arg)
}

/// La langue de Windows (« fr-FR » → « fr »), si le launcher la connaît.
fn langue_du_systeme() -> Option<String> {
    #[cfg(windows)]
    let locale: Option<String> = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
        .open_subkey(r"Control Panel\International")
        .and_then(|c| c.get_value("LocaleName"))
        .ok();
    #[cfg(not(windows))]
    let locale = std::env::var("LANG").ok();
    let code = locale?.get(..2)?.to_ascii_lowercase();
    LANGUES.iter().any(|(c, _)| *c == code).then_some(code)
}

/// Canal proposé sans choix enregistré : celui de cet installateur (un installateur de dev build
/// propose le dev build).
fn canal_par_defaut(version: &str) -> usize {
    if version.contains("-dev") {
        2
    } else if version.contains('-') {
        1
    } else {
        0
    }
}

/// « 0.4.7-beta.1 » plus récente que « 0.4.6 » ? (une pré-release passe avant sa version finale)
fn plus_recente(a: &str, b: &str) -> bool {
    fn cle(v: &str) -> (Vec<u64>, bool, Vec<u64>) {
        let (base, pre) = v.split_once('-').unwrap_or((v, ""));
        let nombres = |t: &str| -> Vec<u64> {
            t.split(|c: char| !c.is_ascii_digit())
                .filter(|x| !x.is_empty())
                .filter_map(|x| x.parse().ok())
                .collect()
        };
        (nombres(base), pre.is_empty(), nombres(pre))
    }
    cle(a) > cle(b)
}

/// Affiche une erreur (étape 3).
fn afficher_erreur(f: &FenetreSetup, textes: &Textes, e: &Erreur) {
    let langue = f.get_langue();
    f.set_erreur(traduire(textes, &langue, e.cle, &e.detail).into());
    f.set_progression(-1.0);
    f.set_etape(3);
}

fn main() -> Result<(), slint::PlatformError> {
    let arguments: Vec<String> = std::env::args().collect();
    let desinstaller = arguments.iter().any(|a| a == "--uninstall");
    let existante = installation::trouver();

    if desinstaller && arguments.iter().any(|a| a == "--quiet") {
        if let Some(e) = &existante {
            let _ = installation::desinstaller(&e.dossier, true);
        }
        return Ok(());
    }

    let textes = Arc::new(lire_textes());
    let (langue_enregistree, canal_enregistre) = installation::lire_reglages();
    let fenetre = FenetreSetup::new()?;

    // ── langue ──
    let mut langues: Vec<Langue> = LANGUES
        .iter()
        .map(|(code, _)| Langue {
            code: (*code).into(),
            nom: traduire(&textes, code, "_nom", "").into(),
        })
        .collect();
    langues.sort_by_key(|l| l.nom.to_lowercase());
    fenetre.set_langues(ModelRc::new(VecModel::from(langues)));
    fenetre.set_langue(
        langue_enregistree
            .or_else(langue_du_systeme)
            .unwrap_or_else(|| "en".into())
            .into(),
    );
    let t = textes.clone();
    fenetre.on_t(move |cle, langue, arg| traduire(&t, &langue, &cle, &arg).into());
    fenetre.on_comparer(|a, b| {
        if a == b {
            0
        } else if plus_recente(&a, &b) {
            1
        } else {
            -1
        }
    });

    // ── canaux ──
    fenetre.set_canal(
        canal_enregistre.unwrap_or_else(|| canal_par_defaut(installation::VERSION)) as i32,
    );
    let cibles: Arc<Mutex<[Option<Cible>; 3]>> = Arc::default();
    let faible = fenetre.as_weak();
    let c = cibles.clone();
    fenetre.on_charger_canaux(move || {
        let Some(f) = faible.upgrade() else { return };
        f.set_canaux_etat(0);
        let faible = faible.clone();
        let c = c.clone();
        std::thread::spawn(move || {
            let trouves = telechargement::chercher_canaux();
            let _ = faible.upgrade_in_event_loop(move |f| {
                let Some(trouves) = trouves else {
                    f.set_canaux_etat(2);
                    return;
                };
                let versions: Vec<SharedString> = trouves
                    .iter()
                    .map(|t| t.as_ref().map(|t| t.version.as_str()).unwrap_or("").into())
                    .collect();
                // canal choisi sans version : le premier qui en a une
                let choisi = f.get_canal() as usize;
                if trouves.get(choisi).is_none_or(Option::is_none) {
                    if let Some(i) = trouves.iter().position(Option::is_some) {
                        f.set_canal(i as i32);
                    }
                }
                *c.lock().unwrap() = trouves;
                f.set_versions(ModelRc::new(VecModel::from(versions)));
                f.set_canaux_etat(1);
            });
        });
    });

    // ── installation existante ──
    match &existante {
        Some(e) => {
            fenetre.set_existante(true);
            fenetre.set_dossier(e.dossier.to_string_lossy().to_string().into());
            fenetre.set_version_installee(e.version.as_str().into());
            if desinstaller {
                fenetre.set_desinstallation_directe(true);
                fenetre.set_etape(5);
            }
        }
        None => {
            fenetre.set_dossier(
                installation::dossier_par_defaut()
                    .to_string_lossy()
                    .to_string()
                    .into(),
            );
        }
    }

    let faible = fenetre.as_weak();
    fenetre.on_parcourir(move || {
        let Some(f) = faible.upgrade() else { return };
        if let Some(d) = rfd::FileDialog::new()
            .set_directory(f.get_dossier().as_str())
            .pick_folder()
        {
            f.set_dossier(d.join("Misty").to_string_lossy().to_string().into());
        }
    });

    let faible = fenetre.as_weak();
    let t = textes.clone();
    fenetre.on_installer(move || {
        let Some(f) = faible.upgrade() else { return };
        let canal = f.get_canal().clamp(0, 2) as usize;
        let Some(cible) = cibles.lock().unwrap()[canal].clone() else {
            return;
        };
        f.set_travail("Setup_Telechargement".into());
        f.set_progression(0.0);
        f.set_etape(1);
        let dossier = PathBuf::from(f.get_dossier().as_str());
        let raccourcis = installation::Raccourcis {
            bureau: f.get_bureau(),
            menu: f.get_menu(),
        };
        let langue = f.get_langue().to_string();
        let faible = faible.clone();
        let t = t.clone();
        std::thread::spawn(move || {
            let avancement = {
                let faible = faible.clone();
                move |part: f32| {
                    let _ = faible.upgrade_in_event_loop(move |f| f.set_progression(part));
                }
            };
            let resultat = telechargement::telecharger(&cible, avancement).and_then(|exe| {
                let _ = faible.upgrade_in_event_loop(|f| {
                    f.set_progression(-1.0);
                    f.set_travail("Setup_Installation".into());
                });
                installation::installer(&dossier, &cible.version, &exe, raccourcis)
            });
            if resultat.is_ok() {
                installation::ecrire_reglages(&langue, canal);
            }
            let _ = faible.upgrade_in_event_loop(move |f| match resultat {
                Ok(()) => f.set_etape(2),
                Err(e) => afficher_erreur(&f, &t, &e),
            });
        });
    });

    let faible = fenetre.as_weak();
    let t = textes.clone();
    fenetre.on_desinstaller(move || {
        let Some(f) = faible.upgrade() else { return };
        f.set_travail("Setup_Desinstallation".into());
        f.set_progression(-1.0);
        f.set_etape(1);
        let dossier = PathBuf::from(f.get_dossier().as_str());
        let garder = f.get_garder();
        let faible = faible.clone();
        let t = t.clone();
        std::thread::spawn(move || {
            let resultat = installation::desinstaller(&dossier, garder);
            let _ = faible.upgrade_in_event_loop(move |f| match resultat {
                Ok(()) => f.set_etape(6),
                Err(e) => afficher_erreur(&f, &t, &e),
            });
        });
    });

    let faible = fenetre.as_weak();
    fenetre.on_lancer(move || {
        let Some(f) = faible.upgrade() else { return };
        installation::lancer(&PathBuf::from(f.get_dossier().as_str()));
        let _ = f.hide();
    });

    fenetre.on_ouvrir_lien(|adresse| {
        let _ = open::that_detached(adresse.as_str());
    });

    let faible = fenetre.as_weak();
    fenetre.on_deplacer(move || {
        use slint::winit_030::WinitWindowAccessor;
        if let Some(f) = faible.upgrade() {
            f.window().with_winit_window(|w| {
                let _ = w.drag_window();
            });
        }
    });
    let faible = fenetre.as_weak();
    fenetre.on_reduire(move || {
        use slint::winit_030::WinitWindowAccessor;
        if let Some(f) = faible.upgrade() {
            f.window().with_winit_window(|w| w.set_minimized(true));
        }
    });
    let faible = fenetre.as_weak();
    fenetre.on_fermer(move || {
        if let Some(f) = faible.upgrade() {
            let _ = f.hide();
        }
    });

    // les versions sont demandées tout de suite : elles sont prêtes à la deuxième diapositive
    fenetre.invoke_charger_canaux();
    fenetre.run()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compare_les_versions() {
        assert!(plus_recente("0.4.7-beta.1", "0.4.6"));
        assert!(plus_recente("0.4.7", "0.4.7-beta.2"));
        assert!(plus_recente("0.4.7-beta.2", "0.4.7-beta.1"));
        assert!(!plus_recente("0.4.7-beta.1", "0.4.7-beta.1"));
        assert!(!plus_recente("0.4.6", "0.4.7-beta.1"));
    }

    #[test]
    fn chaque_langue_traduit_l_installateur() {
        let textes = lire_textes();
        let anglais = &textes["en"];
        assert!(anglais.len() > 40);
        for (code, _) in LANGUES {
            for cle in anglais.keys() {
                assert!(textes[code].contains_key(cle), "{code} : {cle} manque");
            }
        }
        assert_eq!(
            traduire(&textes, "fr", "Setup_Installe", "0.5.2"),
            "Mistly Launcher 0.5.2 est installé"
        );
        // langue inconnue : l'anglais
        assert_eq!(traduire(&textes, "xx", "Setup_Suivant", ""), "Next");
    }

    #[test]
    fn canal_de_l_installateur() {
        assert_eq!(canal_par_defaut("0.5.2"), 0);
        assert_eq!(canal_par_defaut("0.5.2-beta.1"), 1);
        assert_eq!(canal_par_defaut("0.5.2-dev.14"), 2);
    }
}
