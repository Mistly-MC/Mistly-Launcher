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
//! Journaux : celui du launcher (`logs/misty/launcher.log`) et la console des parties.
//!
//! Plusieurs parties peuvent tourner en même temps : chacune a sa console (ses dernières lignes
//! en mémoire, affichées côte à côte par la fenêtre Console) et son fichier
//! `logs/misty/game-<date>.log` (les 10 derniers sont gardés).
//! Minecraft écrit ses journaux au format XML de log4j (argument `logging` de la version) :
//! chaque événement est remis en une ligne lisible « [12:34:56] [Render thread/INFO]: … ».

use crate::systeme::paths;
use std::collections::VecDeque;
use std::fs;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Niveau d'une ligne : 0 info, 1 avertissement, 2 erreur, 3 message de Misty.
pub const INFO: i32 = 0;
pub const AVERT: i32 = 1;
pub const ERREUR: i32 = 2;
pub const MISTY: i32 = 3;

/// Lignes gardées en mémoire pour la console.
const MAX_LIGNES: usize = 5_000;
/// Parties dont le journal est gardé sur le disque.
const MAX_FICHIERS: usize = 10;

#[derive(Clone, Debug)]
pub struct Ligne {
    pub texte: String,
    pub niveau: i32,
}

/// Parties gardées dans la console (au-delà, les plus anciennes finies sortent en premier).
pub const MAX_PARTIES: usize = 6;

/// État d'une partie.
#[derive(Clone, Default, PartialEq)]
pub struct Etat {
    /// Numéro de la partie (unique pendant que Misty tourne)
    pub id: u64,
    /// Lignes reçues depuis le début de la partie (sert à savoir ce qui est nouveau)
    pub total: u64,
    pub titre: String,
    pub en_cours: bool,
    /// Code de sortie, une fois la partie finie
    pub code: Option<i32>,
    pub duree: Duration,
    pub avertissements: u64,
    pub erreurs: u64,
    /// Arrêtée par le joueur (bouton Stop de la console) : le processus est tué, son code de
    /// sortie n'est pas un plantage
    pub arretee: bool,
    /// Le jeu avait commencé à se fermer normalement (« Stopping! » : bouton Quitter, croix de la
    /// fenêtre, Alt+F4). Un code de sortie non nul ensuite vient de la fermeture, pas d'un plantage.
    pub fermee: bool,
}

impl Etat {
    /// La partie a-t-elle vraiment planté ? Un code de sortie non nul, sauf si le joueur l'a
    /// arrêtée (Stop) ou fermée lui-même (Alt+F4, la croix) : ces fins-là ne sont pas des
    /// plantages et ne partent pas dans les rapports.
    pub fn plantee(&self) -> bool {
        matches!(self.code, Some(n) if n != 0) && !self.arretee && !self.fermee
    }
}

struct Partie {
    etat: Etat,
    lignes: VecDeque<Ligne>,
    debut: Instant,
    /// Fichier de la partie, écrit par blocs (une écriture par ligne coûtait un appel au système
    /// à chaque ligne, sous le verrou de la console) ; vidé toutes les VIDAGE au plus
    fichier: Option<std::io::BufWriter<fs::File>>,
    /// Dernier vidage du fichier sur le disque
    vide: Instant,
    /// Des lignes attendent dans le tampon
    en_attente: bool,
    pid: Option<u32>,
    /// Limite des lignes affichées : début de la seconde en cours, lignes reçues pendant elle, et
    /// lignes passées (gardées dans le fichier, pas dans la console)
    seconde: Instant,
    dans_la_seconde: u32,
    sautees: u64,
}

/// Une partie qui écrit plus que ça par seconde (une boucle d'erreurs…) ne noie pas la console :
/// le reste de la seconde va seulement dans le fichier, et une ligne dit combien ont été passées.
const MAX_PAR_SECONDE: u32 = 300;

/// Le fichier d'une partie est à jour sur le disque à ce délai près.
const VIDAGE: Duration = Duration::from_millis(500);

impl Partie {
    /// Écrit sur le disque ce qui attend dans le tampon.
    fn vider(&mut self) {
        if let Some(f) = self.fichier.as_mut() {
            let _ = f.flush();
        }
        self.vide = Instant::now();
        self.en_attente = false;
    }
}

struct Console {
    parties: Vec<Partie>,
    prochain: u64,
}

static CONSOLE: Mutex<Console> = Mutex::new(Console {
    parties: Vec::new(),
    prochain: 1,
});

/// Agit sur une partie (None si elle n'est plus dans la console).
fn avec<R>(id: u64, f: impl FnOnce(&mut Partie) -> R) -> Option<R> {
    let mut c = CONSOLE.lock().unwrap();
    c.parties.iter_mut().find(|p| p.etat.id == id).map(f)
}

/// Dossier des journaux de Misty (à côté de ceux de Minecraft, sans s'y mêler).
pub fn dossier() -> PathBuf {
    let dossier = paths::data_dir().join("logs").join("misty");
    // les tests qui n'ont pas pris de dossier à eux (`contexte::pour_test`) n'écrivent pas dans
    // le journal du joueur (« Signature de la mise à jour refusée »… venus des tests)
    #[cfg(test)]
    if dossier.starts_with(crate::systeme::contexte::Contexte::dossier_par_defaut()) {
        return std::env::temp_dir().join("misty-tests-journal");
    }
    dossier
}

fn heure() -> String {
    chrono::Local::now().format("%H:%M:%S").to_string()
}

// ───────────────────────── Journal du launcher ─────────────────────────

/// Ajoute une ligne au journal du launcher (gardé sous 2 Mo : l'ancien devient launcher.old.log).
pub fn launcher(niveau: i32, message: &str) {
    static VERROU: Mutex<()> = Mutex::new(());
    let _v = VERROU.lock();
    let d = dossier();
    let _ = fs::create_dir_all(&d);
    let f = d.join("launcher.log");
    if fs::metadata(&f).is_ok_and(|m| m.len() > 2 * 1024 * 1024) {
        let _ = fs::rename(&f, d.join("launcher.old.log"));
    }
    let etiquette = match niveau {
        AVERT => "WARN",
        ERREUR => "ERROR",
        _ => "INFO",
    };
    let date = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
    if let Ok(mut sortie) = fs::OpenOptions::new().create(true).append(true).open(&f) {
        for ligne in message.lines() {
            let _ = writeln!(sortie, "[{date}] [{etiquette}] {ligne}");
        }
    }
}

pub fn info(message: &str) {
    launcher(INFO, message);
}

pub fn avert(message: &str) {
    launcher(AVERT, message);
}

pub fn erreur(message: &str) {
    launcher(ERREUR, message);
}

/// Les plantages du launcher finissent dans son journal (avec l'endroit du code).
pub fn capturer_paniques() {
    let defaut = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        launcher(ERREUR, &format!("PANIC : {info}"));
        defaut(info);
    }));
}

// ───────────────────────── Console du jeu ─────────────────────────

/// Commence une nouvelle partie : sa console et son fichier. Renvoie son numéro.
pub fn nouvelle_partie(titre: &str) -> u64 {
    let d = dossier();
    let _ = fs::create_dir_all(&d);
    menage(&d);
    let id = {
        let mut c = CONSOLE.lock().unwrap();
        let id = c.prochain;
        c.prochain += 1;
        // le nom du fichier porte aussi le numéro : deux parties lancées dans la même seconde
        let nom = format!(
            "game-{}-{id}.log",
            chrono::Local::now().format("%Y-%m-%d_%H-%M-%S")
        );
        let fichier = fs::File::create(d.join(nom))
            .ok()
            .map(std::io::BufWriter::new);
        if c.parties.len() >= MAX_PARTIES {
            let i = c.parties.iter().position(|p| !p.etat.en_cours).unwrap_or(0);
            c.parties.remove(i);
        }
        c.parties.push(Partie {
            etat: Etat {
                id,
                titre: titre.to_string(),
                en_cours: true,
                ..Etat::default()
            },
            lignes: VecDeque::new(),
            debut: Instant::now(),
            fichier,
            vide: Instant::now(),
            en_attente: false,
            pid: None,
            seconde: Instant::now(),
            dans_la_seconde: 0,
            sautees: 0,
        });
        id
    };
    info(&format!("Lancement : {titre}"));
    ajouter(
        id,
        &format!(
            "[{}] [Mistly] {}",
            heure(),
            crate::systeme::loc::tf("Console_Lancement", &[&titre])
        ),
        MISTY,
    );
    id
}

/// Garde les MAX_FICHIERS journaux de partie les plus récents.
fn menage(d: &std::path::Path) {
    let Ok(lecture) = fs::read_dir(d) else { return };
    let mut parties: Vec<(std::time::SystemTime, PathBuf)> = lecture
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("game-"))
        .map(|e| {
            (
                e.metadata()
                    .and_then(|m| m.modified())
                    .unwrap_or(std::time::UNIX_EPOCH),
                e.path(),
            )
        })
        .collect();
    parties.sort();
    let trop = parties.len().saturating_sub(MAX_FICHIERS - 1);
    for (_, p) in parties.into_iter().take(trop) {
        let _ = fs::remove_file(p);
    }
}

fn pousser(p: &mut Partie, texte: String, niveau: i32) {
    if p.lignes.len() >= MAX_LIGNES {
        p.lignes.pop_front();
    }
    p.lignes.push_back(Ligne { texte, niveau });
}

/// Cache les jetons de session (JWT « eyJ… ») d'un texte. Minecraft 1.7 à 1.12 écrit le sien dans
/// ses journaux (« (Session ID is token:eyJ…) ») : avec lui, n'importe qui joue sous le compte du
/// joueur pendant 24 h, et les journaux se partagent sur Discord.
pub fn masquer_jetons(texte: &str) -> std::borrow::Cow<'_, str> {
    static JETON: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"eyJ[A-Za-z0-9_\-.=]{30,}").unwrap());
    if !texte.contains("eyJ") {
        return texte.into();
    }
    JETON.replace_all(texte, "<token>")
}

/// Ajoute une ligne à la console d'une partie (et à son fichier), sans jeton de session.
pub fn ajouter(id: u64, texte: &str, niveau: i32) {
    let texte: &str = &masquer_jetons(texte);
    avec(id, |p| {
        if let Some(f) = p.fichier.as_mut() {
            let _ = writeln!(f, "{texte}");
            p.en_attente = true;
            if p.vide.elapsed() >= VIDAGE {
                p.vider();
            }
        }
        p.etat.total += 1;
        // Minecraft écrit « Stopping! » quand il commence à se fermer normalement
        if !p.etat.fermee && niveau != MISTY && texte.ends_with("Stopping!") {
            p.etat.fermee = true;
        }
        match niveau {
            AVERT => p.etat.avertissements += 1,
            ERREUR => p.etat.erreurs += 1,
            _ => {}
        }
        // trop de lignes cette seconde : seulement dans le fichier (les erreurs passent quand même)
        if p.seconde.elapsed() >= Duration::from_secs(1) {
            if p.sautees > 0 {
                let resume = crate::systeme::loc::tf("Console_Sautees", &[&p.sautees]);
                pousser(p, format!("[{}] [Mistly] {resume}", heure()), MISTY);
                p.sautees = 0;
            }
            p.seconde = Instant::now();
            p.dans_la_seconde = 0;
        }
        p.dans_la_seconde += 1;
        if p.dans_la_seconde > MAX_PAR_SECONDE && niveau != ERREUR {
            p.sautees += 1;
            return;
        }
        pousser(p, texte.to_string(), niveau);
    });
}

/// Copie brute de la sortie d'erreur (pour résumer une erreur au joueur).
pub type Copie = std::sync::Arc<Mutex<String>>;

/// Suit la sortie d'une partie (stdout et stderr), chacune sur son fil. `copie` reçoit aussi la
/// sortie d'erreur telle quelle. Renvoie les fils, à attendre après la fin du processus.
pub fn suivre(
    id: u64,
    enfant: &mut std::process::Child,
    copie: Option<Copie>,
) -> Vec<std::thread::JoinHandle<()>> {
    let pid = enfant.id();
    avec(id, |p| p.pid = Some(pid));
    let mut fils = Vec::new();
    if let Some(sortie) = enfant.stdout.take() {
        fils.push(lire_flux(id, sortie, false, None));
    }
    if let Some(erreurs) = enfant.stderr.take() {
        fils.push(lire_flux(id, erreurs, true, copie));
    }
    fils
}

/// Lit un flux dans la console d'une partie. Deux fils : le premier ne fait que vider le tube
/// (gros morceaux, priorité haute, hors mode éco), le second découpe les lignes, les analyse et
/// les écrit. Le tube de Windows ne garde que 4 Ko : si le launcher tardait à le lire (mode éco
/// pendant la partie, console verrouillée), le jeu, qui écrit ses logs depuis son fil de rendu,
/// attendrait et perdrait des images. Renvoie le second fil, qui finit après le premier.
fn lire_flux(
    id: u64,
    mut flux: impl Read + Send + 'static,
    erreurs: bool,
    copie: Option<Copie>,
) -> std::thread::JoinHandle<()> {
    let (envoi, reception) = std::sync::mpsc::channel::<Vec<u8>>();
    std::thread::spawn(move || {
        crate::systeme::system_info::fil_prioritaire();
        let mut tampon = vec![0u8; 64 * 1024];
        loop {
            match flux.read(&mut tampon) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if envoi.send(tampon[..n].to_vec()).is_err() {
                        break;
                    }
                }
            }
        }
    });
    std::thread::spawn(move || {
        let mut analyseur = Analyseur::default();
        let mut reste: Vec<u8> = Vec::new();
        let mut traiter = |octets: &[u8]| {
            let ligne = String::from_utf8_lossy(octets);
            if let Some(c) = &copie {
                if let Ok(mut c) = c.lock() {
                    c.push_str(&ligne);
                    if c.len() > 64 * 1024 {
                        let mut coupe = c.len() - 32 * 1024;
                        while !c.is_char_boundary(coupe) {
                            coupe += 1;
                        }
                        c.drain(..coupe);
                    }
                }
            }
            for (texte, niveau) in analyseur.ligne(ligne.trim_end_matches(['\r', '\n']), erreurs) {
                ajouter(id, &texte, niveau);
            }
        };
        for morceau in reception {
            reste.extend_from_slice(&morceau);
            let mut debut = 0;
            while let Some(i) = reste[debut..].iter().position(|&o| o == b'\n') {
                traiter(&reste[debut..=debut + i]);
                debut += i + 1;
            }
            reste.drain(..debut);
        }
        if !reste.is_empty() {
            traiter(&reste);
        }
    })
}

/// Fin d'une partie.
pub fn fin(id: u64, code: Option<i32>) {
    let titre = avec(id, |p| {
        p.etat.en_cours = false;
        p.etat.code = code;
        p.etat.duree = p.debut.elapsed();
        p.pid = None;
        p.etat.titre.clone()
    })
    .unwrap_or_default();
    let etat = etat(id).unwrap_or_default();
    let texte = if etat.arretee {
        crate::systeme::loc::t("Console_Arretee")
    } else if etat.plantee() {
        crate::systeme::loc::tf("Console_Plantage", &[&code.unwrap_or(0).to_string()])
    } else {
        crate::systeme::loc::t("Console_Ferme")
    };
    ajouter(
        id,
        &format!("[{}] [Mistly] {texte}", heure()),
        if etat.plantee() { ERREUR } else { MISTY },
    );
    avec(id, |p| p.fichier = None);
    info(&format!(
        "Fin : {titre} (code {})",
        code.map(|n| n.to_string()).unwrap_or_else(|| "?".into())
    ));
}

fn etat_a_jour(p: &Partie) -> Etat {
    let mut e = p.etat.clone();
    if e.en_cours {
        e.duree = p.debut.elapsed();
    }
    e
}

/// État d'une partie (durée à jour si elle tourne).
pub fn etat(id: u64) -> Option<Etat> {
    avec(id, |p| etat_a_jour(p))
}

/// Les parties de la console, de la plus ancienne à la plus récente.
pub fn parties() -> Vec<Etat> {
    let mut c = CONSOLE.lock().unwrap();
    vider_en_attente(&mut c);
    c.parties.iter().map(etat_a_jour).collect()
}

/// Les dernières lignes d'un jeu devenu silencieux finissent sur le disque : l'interface passe
/// ici plusieurs fois par seconde (`parties`, `partie_en_cours`).
fn vider_en_attente(c: &mut Console) {
    for p in c
        .parties
        .iter_mut()
        .filter(|p| p.en_attente && p.vide.elapsed() >= VIDAGE)
    {
        p.vider();
    }
}

/// Une partie tourne-t-elle ? (sans rien copier : pour les minuteries)
pub fn partie_en_cours() -> bool {
    let mut c = CONSOLE.lock().unwrap();
    vider_en_attente(&mut c);
    c.parties.iter().any(|p| p.etat.en_cours)
}

/// Lignes d'une partie arrivées après les `deja` premières. Renvoie aussi s'il faut tout
/// réafficher (lignes déjà sorties de la mémoire). None si la partie n'est plus là.
pub fn nouvelles(id: u64, deja: u64) -> Option<(Vec<Ligne>, bool)> {
    avec(id, |p| {
        let premier = p.etat.total - p.lignes.len() as u64;
        if deja < premier || deja > p.etat.total {
            return (p.lignes.iter().cloned().collect(), true);
        }
        (
            p.lignes
                .iter()
                .skip((deja - premier) as usize)
                .cloned()
                .collect(),
            false,
        )
    })
}

/// Les `n` dernières lignes d'une partie (pour un rapport).
pub fn dernieres(id: u64, n: usize) -> Vec<String> {
    avec(id, |p| {
        p.lignes
            .iter()
            .skip(p.lignes.len().saturating_sub(n))
            .map(|l| l.texte.clone())
            .collect()
    })
    .unwrap_or_default()
}

/// Toute la console d'une partie, en texte.
pub fn texte(id: u64) -> String {
    dernieres(id, MAX_LIGNES).join("\n")
}

/// Retire une partie finie de la console (son fichier reste).
pub fn fermer(id: u64) {
    let mut c = CONSOLE.lock().unwrap();
    c.parties.retain(|p| p.etat.id != id || p.etat.en_cours);
}

/// Retire de la console toutes les parties finies (leurs fichiers restent) : quand le joueur ferme
/// la console, ou lance une partie alors qu'elle est fermée.
pub fn fermer_finies() {
    let mut c = CONSOLE.lock().unwrap();
    c.parties.retain(|p| p.etat.en_cours);
}

/// Arrête une partie de force (et ses sous-processus).
pub fn arreter(id: u64) {
    let Some(Some(pid)) = avec(id, |p| p.pid) else {
        return;
    };
    avec(id, |p| p.etat.arretee = true);
    avert(&format!("Arrêt forcé du jeu (PID {pid})"));
    #[cfg(windows)]
    {
        let mut c = std::process::Command::new("taskkill");
        c.args(["/PID", &pid.to_string(), "/T", "/F"]);
        crate::minecraft::sans_console(&mut c);
        let _ = c.status();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("kill")
            .args(["-9", &pid.to_string()])
            .status();
    }
}

// ───────────────────────── Lecture des journaux ─────────────────────────

/// Remet les événements XML de log4j en lignes lisibles ; le texte simple passe tel quel.
#[derive(Default)]
struct Analyseur {
    /// Événement XML en cours de lecture (sur plusieurs lignes)
    xml: Option<String>,
    /// Niveau de la dernière ligne (une trace de pile garde le niveau de son message)
    dernier: i32,
}

impl Analyseur {
    fn ligne(&mut self, ligne: &str, erreurs: bool) -> Vec<(String, i32)> {
        if let Some(xml) = self.xml.as_mut() {
            xml.push('\n');
            xml.push_str(ligne);
            if ligne.contains("</log4j:Event>") {
                let xml = self.xml.take().unwrap_or_default();
                return self.evenement(&xml);
            }
            return Vec::new();
        }
        let debut = ligne.trim_start();
        if debut.starts_with("<log4j:Event") {
            if debut.contains("</log4j:Event>") {
                return self.evenement(debut);
            }
            self.xml = Some(debut.to_string());
            return Vec::new();
        }
        if ligne.trim().is_empty() {
            return Vec::new();
        }
        let niveau = niveau_texte(ligne, erreurs, self.dernier);
        self.dernier = niveau;
        vec![(ligne.to_string(), niveau)]
    }

    fn evenement(&mut self, xml: &str) -> Vec<(String, i32)> {
        let attribut = |nom: &str| -> String {
            let motif = format!("{nom}=\"");
            xml.find(&motif)
                .and_then(|i| {
                    let reste = &xml[i + motif.len()..];
                    reste.find('"').map(|j| deseschapper(&reste[..j]))
                })
                .unwrap_or_default()
        };
        let niveau_txt = attribut("level");
        let fil = attribut("thread");
        let moment = attribut("timestamp")
            .parse::<i64>()
            .ok()
            .and_then(chrono::DateTime::from_timestamp_millis)
            .map(|d| {
                d.with_timezone(&chrono::Local)
                    .format("%H:%M:%S")
                    .to_string()
            })
            .unwrap_or_else(heure);
        let niveau = match niveau_txt.as_str() {
            "WARN" => AVERT,
            "ERROR" | "FATAL" => ERREUR,
            _ => INFO,
        };
        self.dernier = niveau;
        let mut sortie = Vec::new();
        let message = cdata(xml, "log4j:Message");
        let mut lignes = message.lines();
        let premiere = lignes.next().unwrap_or("");
        sortie.push((
            format!("[{moment}] [{fil}/{niveau_txt}]: {premiere}"),
            niveau,
        ));
        sortie.extend(lignes.map(|l| (l.to_string(), niveau)));
        let pile = cdata(xml, "log4j:Throwable");
        sortie.extend(
            pile.lines()
                .filter(|l| !l.trim().is_empty())
                .map(|l| (l.to_string(), niveau)),
        );
        sortie
    }
}

/// Contenu d'une balise (dans un CDATA ou non).
fn cdata(xml: &str, balise: &str) -> String {
    let ouvre = format!("<{balise}>");
    let ferme = format!("</{balise}>");
    let Some(i) = xml.find(&ouvre) else {
        return String::new();
    };
    let reste = &xml[i + ouvre.len()..];
    let contenu = reste.find(&ferme).map(|j| &reste[..j]).unwrap_or(reste);
    match contenu.trim().strip_prefix("<![CDATA[") {
        Some(c) => c.strip_suffix("]]>").unwrap_or(c).to_string(),
        None => deseschapper(contenu.trim()),
    }
}

fn deseschapper(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// Niveau d'une ligne de texte simple (log4j en texte, journaux d'Horizon, traces Java).
fn niveau_texte(ligne: &str, erreurs: bool, precedent: i32) -> i32 {
    let haut = ligne.to_ascii_uppercase();
    if haut.contains("/ERROR]")
        || haut.contains("/FATAL]")
        || haut.contains(" ERROR ")
        || haut.contains("[ERROR]")
        || haut.starts_with("ERROR")
    {
        return ERREUR;
    }
    if haut.contains("/WARN]")
        || haut.contains(" WARN ")
        || haut.contains("[WARN]")
        || haut.starts_with("WARN")
    {
        return AVERT;
    }
    if haut.contains("/INFO]")
        || haut.contains(" INFO ")
        || haut.contains("[INFO]")
        || haut.contains(" DEBUG ")
        || haut.contains("/DEBUG]")
    {
        return INFO;
    }
    // suite d'une trace de pile : même niveau que le message qui la précède
    let t = ligne.trim_start();
    if t.starts_with("at ")
        || t.starts_with("Caused by")
        || t.starts_with("... ")
        || t.starts_with("Suppressed:")
    {
        return precedent.max(AVERT);
    }
    if t.contains("Exception") || t.contains("panicked at") {
        return ERREUR;
    }
    if erreurs {
        AVERT
    } else {
        INFO
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un lecteur qui rend ses octets par petits morceaux, comme un tube : les lignes coupées entre
    /// deux lectures sont recollées, et la dernière (sans retour à la ligne) n'est pas perdue.
    #[test]
    fn lignes_coupees_entre_deux_lectures() {
        struct ParMorceaux(Vec<u8>, usize);
        impl Read for ParMorceaux {
            fn read(&mut self, tampon: &mut [u8]) -> std::io::Result<usize> {
                let n = 3.min(tampon.len()).min(self.0.len() - self.1);
                tampon[..n].copy_from_slice(&self.0[self.1..self.1 + n]);
                self.1 += n;
                Ok(n)
            }
        }
        let id = {
            let mut c = CONSOLE.lock().unwrap();
            let id = 2_000_000 + c.prochain;
            c.parties.push(Partie {
                etat: Etat {
                    id,
                    en_cours: true,
                    ..Default::default()
                },
                lignes: VecDeque::new(),
                debut: Instant::now(),
                fichier: None,
                vide: Instant::now(),
                en_attente: false,
                pid: None,
                seconde: Instant::now(),
                dans_la_seconde: 0,
                sautees: 0,
            });
            id
        };
        let sortie = "[16:25:20] [Render thread/INFO]: un\r\n[16:25:21] [Render thread/INFO]: deux\n[16:25:22] [Render thread/INFO]: trois";
        lire_flux(id, ParMorceaux(sortie.as_bytes().to_vec(), 0), false, None)
            .join()
            .unwrap();
        let lignes = dernieres(id, 10);
        assert_eq!(lignes.len(), 3, "{lignes:?}");
        assert!(
            lignes[0].ends_with("un")
                && lignes[1].ends_with("deux")
                && lignes[2].ends_with("trois")
        );
        fermer(id);
    }

    /// Stop de la console et fermeture normale (Alt+F4, la croix) ne sont pas des plantages.
    #[test]
    fn fins_qui_ne_sont_pas_des_plantages() {
        // une partie en mémoire, sans fichier
        let id = {
            let mut c = CONSOLE.lock().unwrap();
            let id = 1_000_000 + c.prochain;
            c.parties.push(Partie {
                etat: Etat {
                    id,
                    en_cours: true,
                    ..Default::default()
                },
                lignes: VecDeque::new(),
                debut: Instant::now(),
                fichier: None,
                vide: Instant::now(),
                en_attente: false,
                pid: None,
                seconde: Instant::now(),
                dans_la_seconde: 0,
                sautees: 0,
            });
            id
        };
        ajouter(
            id,
            "[16:25:20] [Render thread/INFO]: Loaded 7 recipes",
            INFO,
        );
        assert!(!etat(id).unwrap().fermee);
        ajouter(
            id,
            "[16:25:25] [Render thread/INFO] [net.minecraft.client.Minecraft/]: Stopping!",
            INFO,
        );
        fin(id, Some(-1));
        let e = etat(id).unwrap();
        assert!(
            e.fermee && !e.plantee(),
            "fermée par le joueur, code -1 : pas un plantage"
        );

        let plante = Etat {
            code: Some(1),
            ..Default::default()
        };
        assert!(plante.plantee());
        assert!(
            !Etat {
                arretee: true,
                ..plante.clone()
            }
            .plantee(),
            "Stop de la console"
        );
        assert!(!Etat {
            code: Some(0),
            ..Default::default()
        }
        .plantee());
        CONSOLE.lock().unwrap().parties.retain(|p| p.etat.id != id);
    }

    #[test]
    fn evenements_log4j() {
        let mut a = Analyseur::default();
        assert!(a.ligne(r#"<log4j:Event logger="dhq" timestamp="1700000000000" level="WARN" thread="Render thread">"#, false).is_empty());
        assert!(a
            .ligne(
                "  <log4j:Message><![CDATA[Missing sound for event: <x>]]></log4j:Message>",
                false
            )
            .is_empty());
        let l = a.ligne("</log4j:Event>", false);
        assert_eq!(l.len(), 1);
        assert!(
            l[0].0
                .ends_with("[Render thread/WARN]: Missing sound for event: <x>"),
            "{}",
            l[0].0
        );
        assert_eq!(l[0].1, AVERT);

        let xml = r#"<log4j:Event logger="x" timestamp="1700000000000" level="ERROR" thread="main"><log4j:Message><![CDATA[Crash]]></log4j:Message><log4j:Throwable><![CDATA[java.lang.NullPointerException
	at a.b(C.java:1)
]]></log4j:Throwable></log4j:Event>"#;
        let mut sortie = Vec::new();
        for ligne in xml.lines() {
            sortie.extend(a.ligne(ligne, false));
        }
        assert_eq!(sortie.len(), 3);
        assert!(sortie.iter().all(|(_, n)| *n == ERREUR));
        assert_eq!(sortie[2].0, "\tat a.b(C.java:1)");
    }

    #[test]
    fn jetons_masques() {
        let jeton = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.a-b_c";
        assert_eq!(
            masquer_jetons(&format!("(Session ID is token:{jeton}:0a1b2c)")),
            "(Session ID is token:<token>:0a1b2c)"
        );
        assert_eq!(
            masquer_jetons(&format!("[--accessToken, {jeton}, --version]")),
            "[--accessToken, <token>, --version]"
        );
        // rien à cacher : le texte ne change pas
        assert_eq!(masquer_jetons("Loaded eyJ recipes"), "Loaded eyJ recipes");
    }

    #[test]
    fn texte_simple() {
        let mut a = Analyseur::default();
        assert_eq!(a.ligne("[12:00:00] [main/INFO]: Hello", false)[0].1, INFO);
        assert_eq!(a.ligne("[12:00:00] [main/ERROR]: Boom", false)[0].1, ERREUR);
        assert_eq!(
            a.ligne("\tat net.minecraft.Main.main(Main.java:1)", false)[0].1,
            ERREUR
        );
        assert_eq!(
            a.ligne("2026-11-09T10:00:00Z  WARN horizon: slow chunk", true)[0].1,
            AVERT
        );
        assert_eq!(a.ligne("quelque chose", true)[0].1, AVERT);
        assert!(a.ligne("   ", false).is_empty());
    }
}
