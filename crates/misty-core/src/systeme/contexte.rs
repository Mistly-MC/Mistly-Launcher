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
//! Ce que tout le launcher partage : le dossier de données, le client HTTP et le runtime tokio.
//!
//! `main` crée le contexte (`Contexte::nouveau`) puis l'installe (`installer`). Les services le
//! lisent avec `actuel()`, directement ou par `paths::data_dir()` et `http::client()`. Sans
//! contexte installé (fenêtre de connexion, lanceur fixe, tests), le contexte par défaut est
//! créé à la première lecture.
//!
//! Tests : `pour_test(dossier)` remplace le contexte le temps d'un test, sans variable
//! d'environnement ; les tests qui l'utilisent passent un par un.

use crate::systeme::app_info;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, RwLock};
use std::time::Duration;

/// Le contexte du launcher.
pub struct Contexte {
    /// Dossier de données : %LOCALAPPDATA%\Mistly (contient aussi le .minecraft)
    pub dossier: PathBuf,
    /// Client HTTP général (Modrinth, Mojang, loaders…), avec le User-Agent du launcher
    pub http: reqwest::Client,
    /// Runtime tokio du launcher (None hors de l'application : outils, tests)
    pub runtime: Option<tokio::runtime::Handle>,
}

impl Contexte {
    pub fn nouveau(dossier: PathBuf, runtime: Option<tokio::runtime::Handle>) -> Self {
        Contexte {
            dossier,
            http: reqwest::Client::builder()
                .user_agent(app_info::user_agent())
                // pas de durée totale : un gros modpack sur une connexion lente était coupé au bout
                // de 5 minutes. Seul un serveur muet pendant une minute est abandonné
                .read_timeout(Duration::from_secs(60))
                .connect_timeout(Duration::from_secs(20))
                .build()
                .expect("client HTTP"),
            runtime,
        }
    }

    /// Le dossier de données habituel : %LOCALAPPDATA%\Mistly (~/.local/share/Mistly sous
    /// Linux), ou %LOCALAPPDATA%\Misty tant qu'il n'a pas été migré (voir `migrer_vers_mistly`).
    ///
    /// Développement : MISTY_DATA_DIR=<dossier> lance le launcher sur un dossier à part (profils
    /// et packs de démonstration pour les captures du site, sans toucher aux vraies données).
    pub fn dossier_par_defaut() -> PathBuf {
        #[cfg(debug_assertions)]
        if let Some(d) = std::env::var_os("MISTY_DATA_DIR") {
            return PathBuf::from(d);
        }
        let racine = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from("."));
        choisir_dossier(&racine.join(ANCIEN_NOM), &racine.join(NOUVEAU_NOM))
    }

    /// Au démarrage du launcher, une fois sûr d’être le seul Mistly ouvert : migre l’ancien dossier puis donne
    /// celui à utiliser.
    pub fn dossier_au_demarrage() -> PathBuf {
        #[cfg(debug_assertions)]
        if std::env::var_os("MISTY_DATA_DIR").is_some() {
            return Self::dossier_par_defaut();
        }
        if let Some(racine) = dirs::data_local_dir() {
            migrer_vers_mistly(&racine.join(ANCIEN_NOM), &racine.join(NOUVEAU_NOM));
        }
        Self::dossier_par_defaut()
    }
}

/// Nom du dossier de données jusqu'à 0.5.3 (l'app s'appelait Misty)
const ANCIEN_NOM: &str = "Misty";
/// Nom du dossier de données depuis 0.5.3
const NOUVEAU_NOM: &str = "Mistly";

/// Un lien (lien symbolique, ou jonction sous Windows) : `Misty` une fois migré.
fn est_un_lien(chemin: &Path) -> bool {
    chemin
        .symlink_metadata()
        .is_ok_and(|m| m.file_type().is_symlink())
}

/// Le dossier à utiliser : `Mistly` une fois migré (ou sur un PC neuf), sinon `Misty`. Un `Misty`
/// et un `Mistly` tous deux de vrais dossiers : `Misty`, celui qui a les données de toujours.
fn choisir_dossier(ancien: &Path, nouveau: &Path) -> PathBuf {
    if ancien.is_dir() && !est_un_lien(ancien) {
        ancien.to_path_buf()
    } else {
        nouveau.to_path_buf()
    }
}

/// Renomme le dossier de données `Misty` en `Mistly` (même disque : instantané, rien n'est copié)
/// et laisse à sa place un lien `Misty` → `Mistly` : les launchers d'avant, l'installateur et les
/// chemins déjà enregistrés en `Misty\…` y arrivent toujours. Si un fichier est ouvert (jeu ou
/// autre Mistly lancé : Windows refuse alors le renommage) ou que le lien ne peut pas être créé,
/// rien ne change et la migration est retentée au prochain démarrage.
pub fn migrer_vers_mistly(ancien: &Path, nouveau: &Path) -> bool {
    if est_un_lien(ancien) {
        return false;
    }
    if !ancien.is_dir() {
        // PC neuf : le lien pour les versions d'avant (installateur, retour à une version plus
        // ancienne), sans quoi elles repartiraient d'un dossier vide
        if !ancien.exists() && std::fs::create_dir_all(nouveau).is_ok() {
            let _ = lier(ancien, nouveau);
        }
        return false;
    }
    if nouveau.exists() && !vider_dans(nouveau, ancien) {
        rapporter("Misty et Mistly existent tous les deux, Misty reste utilisé".into());
        return false;
    }
    // Juste après une mise à jour, l'ancien launcher se ferme encore (et un antivirus peut lire
    // un fichier) : Windows refuse le renommage tant qu'un fichier est ouvert, on réessaie un peu
    let mut essais = 0;
    while let Err(e) = std::fs::rename(ancien, nouveau) {
        essais += 1;
        if essais >= 8 {
            rapporter(format!(
                "pas encore migré ({e}) : un fichier est ouvert (jeu, autre Mistly), nouvel essai au prochain démarrage"
            ));
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    if let Err(e) = lier(ancien, nouveau) {
        // sans le lien, les anciennes versions ne trouveraient plus rien : on remet tout
        rapporter(format!("lien impossible ({e}), retour à Misty"));
        let _ = std::fs::rename(nouveau, ancien);
        return false;
    }
    rapporter("Misty renommé en Mistly, avec un lien Misty → Mistly".into());
    true
}

/// Un `Mistly` existe déjà à côté du vrai `Misty` (créé par un autre programme, ou une version
/// d'essai) : ce qu'il contient et que `Misty` n'a pas y passe, puis il est supprimé. true : il
/// n'existe plus (le renommage peut se faire) ; false : il garde des fichiers que `Misty` a aussi.
fn vider_dans(source: &Path, cible: &Path) -> bool {
    if let Ok(entrees) = std::fs::read_dir(source) {
        for entree in entrees.flatten() {
            let vers = cible.join(entree.file_name());
            if !vers.exists() {
                let _ = std::fs::rename(entree.path(), vers);
            }
        }
    }
    std::fs::remove_dir(source).is_ok()
}

/// Ce que la migration a fait, pour le journal (écrit une fois le journal prêt)
static RAPPORT: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

fn rapporter(texte: String) {
    if let Ok(mut r) = RAPPORT.lock() {
        *r = Some(texte);
    }
}

/// Le résultat de la migration de ce démarrage (None : rien à faire).
pub fn rapport_migration() -> Option<String> {
    RAPPORT.lock().ok()?.take()
}

/// Crée le lien `lien` → `cible` : une jonction sous Windows (sans droits d'administrateur, au
/// contraire d'un lien symbolique), un lien symbolique ailleurs.
fn lier(lien: &Path, cible: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // entre guillemets : un « & » dans le nom d'utilisateur reste du texte pour cmd
        let statut = std::process::Command::new("cmd")
            .raw_arg(format!(
                "/D /C mklink /J \"{}\" \"{}\" >NUL",
                lien.display(),
                cible.display()
            ))
            .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
            .status()?;
        if !statut.success() || !lien.join(".").is_dir() {
            let _ = std::fs::remove_dir(lien);
            return Err(std::io::Error::other("mklink /J"));
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        std::os::unix::fs::symlink(cible, lien)
    }
}

static ACTUEL: RwLock<Option<Arc<Contexte>>> = RwLock::new(None);

/// Installe le contexte de l'application (au démarrage, dans `main`).
pub fn installer(contexte: Contexte) -> Arc<Contexte> {
    // Linux : le dossier de données (comptes, sessions, journaux) n'est ouvert qu'au joueur
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::create_dir_all(&contexte.dossier);
        let _ = std::fs::set_permissions(&contexte.dossier, std::fs::Permissions::from_mode(0o700));
    }
    let contexte = Arc::new(contexte);
    *ACTUEL.write().unwrap_or_else(|e| e.into_inner()) = Some(contexte.clone());
    contexte
}

/// Le contexte actuel (celui par défaut s'il n'a pas été installé).
pub fn actuel() -> Arc<Contexte> {
    if let Some(c) = ACTUEL.read().unwrap_or_else(|e| e.into_inner()).as_ref() {
        return c.clone();
    }
    let mut actuel = ACTUEL.write().unwrap_or_else(|e| e.into_inner());
    actuel
        .get_or_insert_with(|| Arc::new(Contexte::nouveau(Contexte::dossier_par_defaut(), None)))
        .clone()
}

/// Remet le contexte d'avant à la fin d'un test.
pub struct GardeContexte {
    avant: Option<Arc<Contexte>>,
    _un_seul: MutexGuard<'static, ()>,
}

impl Drop for GardeContexte {
    fn drop(&mut self) {
        *ACTUEL.write().unwrap_or_else(|e| e.into_inner()) = self.avant.take();
    }
}

/// Un seul test à la fois peut changer le contexte, ou compter sur le vrai dossier de données.
static UN_SEUL: Mutex<()> = Mutex::new(());

/// Tests : remplace le dossier de données par `dossier` jusqu'à la fin de la garde. Les tests qui
/// l'utilisent passent un par un, et jamais en même temps qu'un test de `reel_pour_test`.
pub fn pour_test(dossier: &Path) -> GardeContexte {
    let un_seul = UN_SEUL.lock().unwrap_or_else(|e| e.into_inner());
    let _ = std::fs::create_dir_all(dossier);
    let nouveau = Arc::new(Contexte::nouveau(dossier.to_path_buf(), None));
    let avant = ACTUEL
        .write()
        .unwrap_or_else(|e| e.into_inner())
        .replace(nouveau);
    GardeContexte {
        avant,
        _un_seul: un_seul,
    }
}

/// Tests qui comptent sur le vrai dossier de données (par exemple un fichier déjà téléchargé) :
/// le contexte n'est pas changé, mais aucun test de `pour_test` ne peut le changer pendant ce temps.
pub fn reel_pour_test() -> GardeContexte {
    let un_seul = UN_SEUL.lock().unwrap_or_else(|e| e.into_inner());
    GardeContexte {
        avant: ACTUEL.read().unwrap_or_else(|e| e.into_inner()).clone(),
        _un_seul: un_seul,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::systeme::{paths, reglages};

    #[test]
    fn misty_devient_mistly_avec_un_lien() {
        let racine = std::env::temp_dir().join(format!("misty-migration-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&racine);
        let (ancien, nouveau) = (racine.join("Misty"), racine.join("Mistly"));
        std::fs::create_dir_all(ancien.join("instances")).unwrap();
        std::fs::write(ancien.join("reglages.json"), "{}").unwrap();
        assert_eq!(choisir_dossier(&ancien, &nouveau), ancien);

        assert!(migrer_vers_mistly(&ancien, &nouveau));
        assert!(nouveau.join("instances").is_dir() && nouveau.join("reglages.json").is_file());
        // l'ancien chemin mène toujours aux données (versions d'avant, installateur)
        assert!(est_un_lien(&ancien));
        assert!(ancien.join("reglages.json").is_file());
        assert_eq!(choisir_dossier(&ancien, &nouveau), nouveau);
        // une seule fois
        assert!(!migrer_vers_mistly(&ancien, &nouveau));

        // un Mistly vide (ou sans rien de commun) à côté de Misty : vidé dans Misty, puis migré
        let _ = std::fs::remove_dir_all(&racine);
        std::fs::create_dir_all(&ancien).unwrap();
        std::fs::write(ancien.join("reglages.json"), "{}").unwrap();
        std::fs::create_dir_all(nouveau.join("cache")).unwrap();
        assert!(migrer_vers_mistly(&ancien, &nouveau));
        assert!(nouveau.join("cache").is_dir() && nouveau.join("reglages.json").is_file());
        assert!(est_un_lien(&ancien));

        // deux vrais dossiers avec les mêmes fichiers : Misty, celui des données de toujours, reste
        let _ = std::fs::remove_dir_all(&racine);
        std::fs::create_dir_all(&ancien).unwrap();
        std::fs::create_dir_all(&nouveau).unwrap();
        std::fs::write(ancien.join("reglages.json"), "{}").unwrap();
        std::fs::write(nouveau.join("reglages.json"), "{}").unwrap();
        assert!(!migrer_vers_mistly(&ancien, &nouveau));
        assert_eq!(choisir_dossier(&ancien, &nouveau), ancien);

        // PC neuf : Mistly, avec le lien
        let _ = std::fs::remove_dir_all(&racine);
        std::fs::create_dir_all(&racine).unwrap();
        assert!(!migrer_vers_mistly(&ancien, &nouveau));
        assert!(nouveau.is_dir() && est_un_lien(&ancien));
        assert_eq!(choisir_dossier(&ancien, &nouveau), nouveau);
        let _ = std::fs::remove_dir_all(&racine);
    }

    #[test]
    fn dossier_injecte_dans_un_test() {
        let d = std::env::temp_dir().join(format!("misty-contexte-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        {
            let _garde = pour_test(&d);
            assert_eq!(paths::data_dir(), d);
            // les réglages suivent le dossier du contexte
            reglages::modifier(|r| r.ram_mo = 1234);
            assert_eq!(reglages::lire().ram_mo, 1234);
            assert!(d.join("reglages.json").exists());
        }
        // contexte d'avant remis en place
        assert_ne!(paths::data_dir(), d);
        let _ = std::fs::remove_dir_all(&d);
    }
}
