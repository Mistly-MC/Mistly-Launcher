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
//! Console des parties : relie ConsoleState (ui/console.slint) au journal (misty_core::systeme::journal).
//! Un panneau par partie ; une minuterie ajoute les nouvelles lignes toutes les 150 ms.
//!
//! Console fermée, les lignes ne sont pas copiées dans l'interface (elles restent dans le journal,
//! et reviennent à l'ouverture) ; sans partie en cours ni console ouverte, la minuterie ne fait rien.

use super::{dialogs, lancer, App};
use crate::{ConsoleState, LogLine, LogPane};
use misty_core::contenu::content::{self, ContenuInstalle};
use misty_core::minecraft::instances::{self, Instance};
use misty_core::{
    auth::account, systeme::journal, systeme::loc, systeme::reglages, systeme::system_info,
    systeme::telemetry,
};
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::cell::RefCell;
use std::rc::Rc;

/// Lignes affichées au plus par panneau (les plus anciennes sortent de l'écran, pas du fichier).
const AFFICHEES: usize = 5_000;

/// Ce que l'interface garde d'une partie, à côté de son journal.
struct Panneau {
    id: u64,
    /// Lignes du journal déjà lues (u64::MAX : tout réafficher)
    lues: u64,
    lignes: Rc<VecModel<LogLine>>,
    /// La partie tournait au dernier passage (pour remarquer qu'elle vient de planter)
    en_cours: bool,
    envoi: bool,
    rapport: String,
}

#[derive(Default)]
struct Etat {
    panneaux: Vec<Panneau>,
    modele: Option<Rc<VecModel<LogPane>>>,
    /// Il y avait quelque chose à suivre au dernier passage (console ouverte ou partie en cours)
    actif: bool,
}

thread_local! {
    static ETAT: RefCell<Etat> = RefCell::new(Etat::default());
}

fn c(app: &App) -> ConsoleState<'_> {
    app.ui.global::<ConsoleState>()
}

pub fn installer(app: &Rc<App>) {
    let modele = Rc::new(VecModel::<LogPane>::default());
    c(app).set_panes(ModelRc::from(modele.clone()));
    ETAT.with(|e| e.borrow_mut().modele = Some(modele));

    let a = app.clone();
    c(app).on_filter_changed(move || {
        ETAT.with(|e| {
            e.borrow_mut()
                .panneaux
                .iter_mut()
                .for_each(|p| p.lues = u64::MAX)
        });
        rafraichir(&a);
    });
    c(app).on_copy(|id| copier(&journal::texte(id as u64)));
    // les lignes sélectionnées : celles affichées (filtre et recherche compris)
    let a = app.clone();
    c(app).on_copy_lines(move |id, premiere, derniere| {
        let panneaux = c(&a).get_panes();
        let Some(panneau) = panneaux.iter().find(|p| p.id == id) else {
            return;
        };
        let fin = (derniere.max(0) as usize).min(panneau.lines.row_count().saturating_sub(1));
        let texte: Vec<String> = (premiere.max(0) as usize..=fin)
            .filter_map(|i| panneau.lines.row_data(i))
            .map(|l| l.text.to_string())
            .collect();
        if !texte.is_empty() {
            copier(&texte.join("\r\n"));
        }
    });
    c(app).on_open_folder(|| {
        let d = journal::dossier();
        let _ = std::fs::create_dir_all(&d);
        system_info::ouvrir_dossier(&d);
    });
    c(app).on_kill(|id| {
        std::thread::spawn(move || journal::arreter(id as u64));
    });
    let a = app.clone();
    c(app).on_close_pane(move |id| {
        journal::fermer(id as u64);
        c(&a).set_focused(-1);
        rafraichir(&a);
    });
    // fermer la console oublie les parties finies (leurs journaux restent dans le dossier)
    let a = app.clone();
    c(app).on_close(move || {
        c(&a).set_open(false);
        c(&a).set_focused(-1);
        journal::fermer_finies();
        rafraichir(&a);
    });
    let a = app.clone();
    c(app).on_send_report(move |id| {
        let a = a.clone();
        lancer(async move { envoyer_rapport(&a, id as u64).await });
    });

    let a = Rc::downgrade(app);
    let minuterie = slint::Timer::default();
    minuterie.start(
        slint::TimerMode::Repeated,
        std::time::Duration::from_millis(150),
        move || {
            if let Some(a) = a.upgrade() {
                // rien à suivre : ni console à l'écran, ni partie qui écrit. Un dernier passage après
                // la fin d'une partie affiche son état final (et ouvre la console si elle a planté).
                let actif = c(&a).get_open() || journal::partie_en_cours();
                let avant = ETAT.with(|e| std::mem::replace(&mut e.borrow_mut().actif, actif));
                if actif || avant {
                    rafraichir(&a);
                }
            }
        },
    );
    std::mem::forget(minuterie);
}

/// Ouvre la console (au lancement d'une partie si l'option est active, ou par le bouton Logs).
/// Tous les panneaux sont montrés côte à côte.
pub fn ouvrir(app: &App) {
    c(app).set_focused(-1);
    c(app).set_open(true);
    rafraichir(app); // les lignes tout de suite, sans attendre la minuterie
}

/// Une partie vient d'être lancée : si la console était fermée, les parties déjà finies n'y
/// reviennent pas ; puis elle s'ouvre si l'option est active.
pub fn partie_lancee(app: &App) {
    if !c(app).get_open() {
        journal::fermer_finies();
    }
    if auto() {
        ouvrir(app);
    }
}

/// La console s'ouvre-t-elle toute seule au lancement du jeu ?
pub fn auto() -> bool {
    reglages::lire().console
}

fn garde(filtre: i32, recherche: &str, l: &journal::Ligne) -> bool {
    let niveau_ok = match filtre {
        1 => l.niveau == journal::AVERT || l.niveau == journal::ERREUR,
        2 => l.niveau == journal::ERREUR,
        _ => true,
    };
    niveau_ok && (recherche.is_empty() || l.texte.to_lowercase().contains(recherche))
}

fn vers_slint(l: journal::Ligne) -> LogLine {
    // une tabulation s'affiche comme un carré : des espaces à la place
    let texte = l.texte.replace('\t', "    ");
    let (heure, niveau, message) = decouper(&texte);
    let niveau = niveau.unwrap_or(match l.niveau {
        1 => "WARN",
        2 => "ERROR",
        3 => "MISTLY",
        _ => "INFO",
    });
    LogLine {
        time: heure.into(),
        lvl: niveau.into(),
        msg: message.into(),
        text: texte.as_str().into(),
        level: l.niveau,
    }
}

/// « [08:41:02] [Render thread/INFO]: Message » → ("08:41:02", Some("INFO"), "Message").
/// Une ligne d'un autre format garde tout son texte comme message.
fn decouper(texte: &str) -> (&str, Option<&str>, &str) {
    let b = texte.as_bytes();
    let heure_ok = b.len() >= 10
        && b[0] == b'['
        && b[3] == b':'
        && b[6] == b':'
        && b[1..9].iter().all(|c| c.is_ascii_digit() || *c == b':');
    if !heure_ok {
        return ("", None, texte);
    }
    let heure = &texte[1..9];
    // « [08:41:02] [thread/NIVEAU]: » ou « [08:41:02 NIVEAU]: »
    let reste = texte[9..].trim_start_matches(']').trim_start();
    let entete_fin = texte[9..].find("]: ").map(|i| i + 9);
    let Some(fin) = entete_fin else {
        return (heure, None, reste);
    };
    let entete = &texte[..fin];
    let niveau = entete
        .rsplit(['/', ' '])
        .next()
        .map(|n| n.trim_matches(['[', ']']))
        .filter(|n| matches!(*n, "INFO" | "WARN" | "ERROR" | "DEBUG" | "FATAL" | "TRACE"));
    (heure, niveau, &texte[fin + 3..])
}

fn duree_texte(d: std::time::Duration) -> String {
    let s = d.as_secs();
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
    } else {
        format!("{:02}:{:02}", s / 60, s % 60)
    }
}

fn etat_texte(e: &journal::Etat) -> String {
    let duree = duree_texte(e.duree);
    if e.en_cours {
        loc::tf("Console_EnCours", &[&duree])
    } else if e.plantee() {
        loc::tf(
            "Console_Plante",
            &[&e.code.unwrap_or(0).to_string(), &duree],
        )
    } else {
        loc::tf("Console_Termine", &[&duree])
    }
}

fn rafraichir(app: &App) {
    let st = c(app);
    let parties = journal::parties();
    let filtre = st.get_filter();
    let recherche = st.get_search().to_lowercase();
    let mut plantage = false;
    // Console fermée : les lignes ne sont pas gardées en double dans l'interface
    let ouverte = st.get_open();

    ETAT.with(|e| {
        let mut e = e.borrow_mut();
        let Some(modele) = e.modele.clone() else {
            return;
        };

        // parties sorties de la console (fermées, ou remplacées par de nouvelles)
        let mut i = 0;
        while i < e.panneaux.len() {
            if parties.iter().any(|p| p.id == e.panneaux[i].id) {
                i += 1;
            } else {
                e.panneaux.remove(i);
                if i < modele.row_count() {
                    modele.remove(i);
                }
            }
        }
        // nouvelles parties
        for p in &parties {
            if !e.panneaux.iter().any(|x| x.id == p.id) {
                e.panneaux.push(Panneau {
                    id: p.id,
                    lues: u64::MAX,
                    lignes: Rc::new(VecModel::default()),
                    en_cours: p.en_cours,
                    envoi: false,
                    rapport: String::new(),
                });
            }
        }

        for (i, partie) in parties.iter().enumerate() {
            let Some(pan) = e.panneaux.iter_mut().find(|x| x.id == partie.id) else {
                continue;
            };
            // lignes
            let tout = pan.lues == u64::MAX;
            if !ouverte {
                if !tout {
                    pan.lignes.set_vec(Vec::new());
                    pan.lues = u64::MAX;
                }
            } else if let Some((lignes, a_refaire)) =
                journal::nouvelles(pan.id, if tout { 0 } else { pan.lues })
            {
                let gardees: Vec<LogLine> = lignes
                    .into_iter()
                    .filter(|l| garde(filtre, &recherche, l))
                    .map(vers_slint)
                    .collect();
                if tout || a_refaire {
                    let debut = gardees.len().saturating_sub(AFFICHEES);
                    pan.lignes.set_vec(gardees[debut..].to_vec());
                } else if !gardees.is_empty() {
                    for l in gardees {
                        pan.lignes.push(l);
                    }
                    if pan.lignes.row_count() > AFFICHEES + 1000 {
                        let garder: Vec<LogLine> = pan
                            .lignes
                            .iter()
                            .skip(pan.lignes.row_count() - AFFICHEES)
                            .collect();
                        pan.lignes.set_vec(garder);
                    }
                }
            }
            if ouverte {
                pan.lues = partie.total;
            }
            // la partie vient de planter : la console s'ouvre pour montrer pourquoi
            let plante = partie.plantee();
            if pan.en_cours && !partie.en_cours && plante {
                plantage = true;
            }
            pan.en_cours = partie.en_cours;

            let ligne = LogPane {
                id: pan.id as i32,
                title: partie.titre.clone().into(),
                state_text: etat_texte(partie).into(),
                running: partie.en_cours,
                crashed: plante,
                warnings: partie.avertissements as i32,
                errors: partie.erreurs as i32,
                report_text: pan.rapport.clone().into(),
                sending: pan.envoi,
                lines: ModelRc::from(pan.lignes.clone()),
            };
            if i < modele.row_count() {
                if modele.row_data(i).as_ref() != Some(&ligne) {
                    modele.set_row_data(i, ligne);
                }
            } else {
                modele.push(ligne);
            }
        }
    });

    // en-tête
    let en_cours = parties.iter().filter(|p| p.en_cours).count();
    let sous_titre = match (parties.len(), en_cours) {
        (0, _) => loc::t("Console_Aucune"),
        (_, 0) => loc::t("Console_AucuneEnCours"),
        (_, 1) => loc::t("Console_UneEnCours"),
        (_, n) => loc::tf("Console_PlusieursEnCours", &[&n.to_string()]),
    };
    st.set_subtitle(sous_titre.into());
    st.set_warnings(parties.iter().map(|p| p.avertissements).sum::<u64>() as i32);
    st.set_errors(parties.iter().map(|p| p.erreurs).sum::<u64>() as i32);
    if st.get_focused() >= parties.len() as i32 {
        st.set_focused(-1);
    }
    if plantage {
        st.set_open(true);
    }
}

fn maj_panneau(id: u64, f: impl FnOnce(&mut Panneau)) {
    ETAT.with(|e| {
        if let Some(p) = e.borrow_mut().panneaux.iter_mut().find(|p| p.id == id) {
            f(p);
        }
    });
}

async fn envoyer_rapport(app: &Rc<App>, id: u64) {
    maj_panneau(id, |p| {
        p.envoi = true;
        p.rapport.clear();
    });
    rafraichir(app);
    let lignes = journal::dernieres(id, 2000);
    let jeu = journal::etat(id).map(|e| e.titre).unwrap_or_default();
    let pseudo = account::session()
        .map(|s| s.pseudo)
        .unwrap_or_else(|| reglages::lire().pseudo);
    let resultat = app
        .bg(async move { telemetry::rapport("manual", &jeu, lignes, &pseudo).await })
        .await;
    match resultat {
        Ok(code) => {
            copier(&code);
            maj_panneau(id, |p| {
                p.envoi = false;
                p.rapport = loc::tf("Console_Envoye", &[&code]);
            });
            rafraichir(app);
        }
        Err(e) => {
            maj_panneau(id, |p| p.envoi = false);
            rafraichir(app);
            dialogs::erreur(app, &loc::t("Console_EnvoiImpossible"), &format!("{e:#}")).await;
        }
    }
}

fn copier(texte: &str) {
    misty_core::systeme::system_info::copier_texte(texte);
}

/// Ce que propose la boîte d'un plantage.
enum ActionPlantage {
    Desactiver(ContenuInstalle),
    ChangerVersion(ContenuInstalle),
    SansMisty,
    SansPack,
    JouerVersion(String),
    Console,
}

/// Ce qu'il faut savoir d'une partie plantée pour proposer de quoi la réparer.
#[derive(Default)]
pub struct ContextePlantage {
    /// Mistly Client était dans la partie (Fabric, NeoForge) : conseillé de l'enlever
    pub sans_misty: bool,
    /// le profil lancé (aucun : jeu rapide ou section Mistly Client)
    pub instance: Option<Instance>,
    /// lancé depuis la section Mistly Client
    pub misty: bool,
    /// la version de Minecraft lancée
    pub version: String,
    /// le pack d'optimisation était dans la partie
    pub pack: bool,
    /// la version de Minecraft que propose Fabric (« Replace 'Minecraft' 26.1 with version 26.1.2 »)
    pub version_proposee: Option<String>,
}

/// Lignes de la console montrées au plus dans la boîte d'un plantage.
const DETAILS_MAX: usize = 3;

/// `texte` coupé à `max` caractères, avec « … ».
fn couper(texte: &str, max: usize) -> String {
    if texte.chars().count() <= max {
        return texte.to_string();
    }
    format!(
        "{}…",
        texte.chars().take(max - 1).collect::<String>().trim_end()
    )
}

/// Fin d'une partie plantée : explique la cause reconnue dans une boîte (sans lire les logs),
/// et propose de jouer sans Mistly Client quand il était dans la partie (Fabric, NeoForge).
/// Les mods en cause trouvés dans le profil s'y désactivent ou changent de version en un clic ;
/// le pack d'optimisation se retire, et la version de Minecraft que demande un mod se choisit.
/// Rien à afficher (cause inconnue, sans Mistly Client) : la console suffit.
pub fn signaler_plantage(
    app: &Rc<App>,
    diagnostic: Option<misty_core::systeme::diagnostic::Diagnostic>,
    contexte: ContextePlantage,
) {
    let ContextePlantage {
        sans_misty,
        instance,
        misty,
        version,
        pack,
        version_proposee,
    } = contexte;
    if diagnostic.is_none() && !sans_misty {
        return;
    }
    let mut message = match &diagnostic {
        Some(d) => loc::t(d.cle),
        None => loc::t("Crash_Inconnu"),
    };
    if let Some(d) = &diagnostic {
        if !d.details.is_empty() {
            message.push_str("\n\n");
            // la boîte reste courte : 3 lignes, coupées ; le reste est dans la console
            let mut liste: Vec<String> = d
                .details
                .iter()
                .take(DETAILS_MAX)
                .map(|l| format!("• {}", couper(l, 110)))
                .collect();
            if d.details.len() > DETAILS_MAX {
                liste.push(loc::tf(
                    "Manuel_Autres",
                    &[&(d.details.len() - DETAILS_MAX)],
                ));
            }
            message.push_str(&liste.join("\n"));
        }
    }
    if sans_misty {
        message.push_str("\n\n");
        message.push_str(&loc::t("Crash_EssayerSansMisty"));
    }
    let cites = diagnostic
        .as_ref()
        .map(misty_core::systeme::diagnostic::mods_cites)
        .unwrap_or_default();
    // une autre version de Minecraft, seulement là où on la choisit en un clic (pas dans un profil)
    let version_proposee = version_proposee.filter(|v| {
        *v != version && instance.is_none() && (!misty || misty_core::minecraft::client::existe(v))
    });
    let a = app.clone();
    lancer(async move {
        // les mods nommés par le plantage, retrouvés dans le profil (lecture des jars en arrière-plan)
        let mods = match (&instance, cites.is_empty()) {
            (Some(i), false) => {
                let (i2, c2) = (i.clone(), cites.clone());
                a.bloquant(move || content::mods_cites(&i2, &c2)).await
            }
            _ => Vec::new(),
        };
        let mut actions = Vec::new();
        for m in mods.into_iter().take(3) {
            if m.meta.as_ref().is_some_and(|x| x.project_id.is_some()) {
                actions.push(ActionPlantage::ChangerVersion(m.clone()));
            }
            actions.push(ActionPlantage::Desactiver(m));
        }
        if let Some(v) = version_proposee {
            actions.push(ActionPlantage::JouerVersion(v));
        }
        if pack {
            actions.push(ActionPlantage::SansPack);
        }
        if sans_misty {
            actions.push(ActionPlantage::SansMisty);
        }
        if actions.is_empty() {
            let console = dialogs::confirmer(
                &a,
                &loc::t("Crash_Titre"),
                message.trim(),
                Some(&loc::t("Crash_VoirConsole")),
                Some("OK"),
                true,
            )
            .await;
            if console {
                ouvrir(&a);
            }
            return;
        }
        actions.push(ActionPlantage::Console);
        let libelles: Vec<String> = actions
            .iter()
            .map(|x| match x {
                ActionPlantage::Desactiver(m) => loc::tf("Crash_Desactiver", &[&m.titre()]),
                ActionPlantage::ChangerVersion(m) => loc::tf("Crash_ChangerVersion", &[&m.titre()]),
                ActionPlantage::SansMisty if instance.is_some() => loc::t("Crash_SansMistyProfil"),
                ActionPlantage::SansMisty => loc::t("Crash_SansMisty"),
                ActionPlantage::SansPack => loc::t("Crash_SansPack"),
                ActionPlantage::JouerVersion(v) => loc::tf("Crash_JouerVersion", &[v]),
                ActionPlantage::Console => loc::t("Crash_VoirConsole"),
            })
            .collect();
        let Some(choix) =
            dialogs::choisir(&a, &loc::t("Crash_Titre"), message.trim(), &libelles).await
        else {
            return;
        };
        let Some(action) = actions.into_iter().nth(choix) else {
            return;
        };
        match (action, instance) {
            (ActionPlantage::Console, _) => ouvrir(&a),
            (ActionPlantage::Desactiver(m), _) => match content::basculer(&m) {
                Ok(_) => {
                    dialogs::info(
                        &a,
                        &loc::t("Crash_Titre"),
                        &loc::tf("Crash_Fait_Desactive", &[&m.titre()]),
                    )
                    .await
                }
                Err(e) => dialogs::erreur(&a, &loc::t("Crash_Titre"), &format!("{e:#}")).await,
            },
            (ActionPlantage::ChangerVersion(m), Some(i)) => changer_version(&a, &i, &m).await,
            (ActionPlantage::SansMisty, Some(mut i)) => {
                i.misty_client = Some(false);
                let _ = instances::sauver(&i);
                // le profil ouvert dans le launcher garde le même réglage
                if let Some(ouvert) = a.instance.borrow_mut().instance.as_mut() {
                    if ouvert.id == i.id {
                        ouvert.misty_client = Some(false);
                    }
                }
                dialogs::info(&a, &loc::t("Crash_Titre"), &loc::t("Crash_Fait_SansMisty")).await;
            }
            (ActionPlantage::SansMisty, None) => {
                if misty {
                    // la section Mistly Client le pose toujours : même version, en Java
                    super::home::passer_en_java(&a, version);
                } else {
                    reglages::modifier(|r| r.misty_client = false);
                    super::settings::rafraichir(&a);
                }
                dialogs::info(
                    &a,
                    &loc::t("Crash_Titre"),
                    &loc::t("Crash_Fait_SansMistyJeu"),
                )
                .await;
            }
            (ActionPlantage::SansPack, instance) => {
                match instance {
                    Some(mut i) => {
                        i.pack_optimisation = Some(false);
                        let _ = instances::sauver(&i);
                        if let Some(ouvert) = a.instance.borrow_mut().instance.as_mut() {
                            if ouvert.id == i.id {
                                ouvert.pack_optimisation = Some(false);
                            }
                        }
                    }
                    None => {
                        reglages::modifier(|r| r.pack_optimisation = false);
                        super::settings::rafraichir(&a);
                    }
                }
                dialogs::info(&a, &loc::t("Crash_Titre"), &loc::t("Crash_Fait_SansPack")).await;
            }
            (ActionPlantage::JouerVersion(v), _) => {
                if misty {
                    super::home::passer_a_misty(&a, v);
                } else {
                    super::home::passer_en_java(&a, v);
                }
            }
            _ => {}
        }
    });
}

/// Une autre version d'un mod en cause : les versions compatibles avec le profil, au choix.
async fn changer_version(app: &Rc<App>, instance: &Instance, m: &ContenuInstalle) {
    let Some(meta) = m.meta.clone() else { return };
    let Some(projet) = meta.project_id.clone() else {
        return;
    };
    let (i2, source, p2, t2) = (
        instance.clone(),
        meta.source().to_string(),
        projet.clone(),
        m.type_.clone(),
    );
    let versions = app
        .bg(async move { content::versions_compatibles(&i2, &source, &p2, &t2).await })
        .await
        .unwrap_or_default();
    // la version installée n'est pas un choix : elle vient de planter
    let versions: Vec<_> = versions
        .into_iter()
        .filter(|v| Some(&v.id) != meta.version_id.as_ref())
        .take(40)
        .collect();
    if versions.is_empty() {
        dialogs::info(
            app,
            &loc::t("Crash_Titre"),
            &loc::tf("Crash_AucuneVersion", &[&m.titre()]),
        )
        .await;
        return;
    }
    let libelles: Vec<String> = versions
        .iter()
        .map(|v| {
            if v.stable {
                v.nom.clone()
            } else {
                format!("{}  ·  {}", v.nom, loc::t("Decouvrir_Beta"))
            }
        })
        .collect();
    let Some(n) = dialogs::choisir(
        app,
        &loc::t("Decouvrir_ChoisirVersion"),
        &loc::tf(
            "Decouvrir_ChoisirVersion_Texte",
            &[&m.titre(), &instance.version_mc, &instance.loader],
        ),
        &libelles,
    )
    .await
    else {
        return;
    };
    let version = versions[n].clone();
    let (i2, source, t2) = (instance.clone(), meta.source().to_string(), m.type_.clone());
    let id = version.id.clone();
    let resultat = app
        .bg(async move {
            content::installer_version(&i2, &source, &projet, &t2, None, Some(id), None).await
        })
        .await;
    match resultat {
        Ok(_) => {
            dialogs::info(
                app,
                &loc::t("Crash_Titre"),
                &loc::tf("Crash_Fait_Version", &[&m.titre(), &version.nom]),
            )
            .await
        }
        Err(e) => {
            dialogs::erreur(
                app,
                &loc::t("Instance_InstallationImpossible"),
                &format!("{e:#}"),
            )
            .await
        }
    }
}

#[cfg(test)]
mod tests_lignes {
    use super::decouper;

    #[test]
    fn decoupe_une_ligne_de_minecraft() {
        assert_eq!(
            decouper("[08:41:02] [Render thread/INFO]: Setting user: Misty"),
            ("08:41:02", Some("INFO"), "Setting user: Misty")
        );
        assert_eq!(
            decouper("[08:41:02 WARN]: Missing sound"),
            ("08:41:02", Some("WARN"), "Missing sound")
        );
        assert_eq!(
            decouper("at java.lang.Thread"),
            ("", None, "at java.lang.Thread")
        );
    }
}
