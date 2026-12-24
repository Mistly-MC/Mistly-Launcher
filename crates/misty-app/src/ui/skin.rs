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
//! Onglet « Skin » de l'accueil : aperçu du personnage, changement de skin, choix de la cape.

use super::{dialogs, images, lancer, modele, App};
use crate::{CapeItem, HomeState, SkinHistoryItem, SkinState};
use misty_core::media::skins::{self, Profil};
use misty_core::{auth::account, minecraft::client, systeme::loc};
use slint::{ComponentHandle, Image};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

/// Incrémenté à chaque changement de session : les chargements en cours deviennent obsolètes.
static EPOQUE: AtomicU64 = AtomicU64::new(0);

/// UUID du compte dont le skin est chargé (ou en cours de chargement).
static DERNIER_COMPTE: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// Les cosmétiques Mistly désactivés par l'équipe (tableau de bord du site) : plus proposés ni
/// montrés. Le choix du joueur est gardé : il revient quand ils sont réactivés.
static DESACTIVES: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

fn desactive(id: &str) -> bool {
    !id.is_empty() && DESACTIVES.lock().unwrap().iter().any(|c| c == id)
}

/// Nombre de capes par ligne (doit correspondre à la largeur du panneau).
const COLONNES: usize = 4;

#[derive(Default)]
pub struct Etat {
    profil: Option<Profil>,
    /// PNG du skin actuellement porté par le compte
    skin_actuel: Vec<u8>,
    /// Image de chaque cape de `profil.capes`
    capes_img: Vec<Option<Vec<u8>>>,
    /// PNG choisi par l'utilisateur, pas encore envoyé
    fichier: Option<Vec<u8>>,
    /// Incremented at each 3D preview request, to drop outdated results
    generation: u64,
    /// Chargement du profil déjà lancé (évite de le faire deux fois)
    charge: bool,
    /// Cape confirmée par Mojang (id vide = aucune) et cape demandée par l'utilisateur
    cape_confirmee: String,
    cape_voulue: String,
    envoi_cape: bool,
    /// La limite de requêtes de Mojang est atteinte (remis à zéro dès qu'une réponse arrive)
    limite_signalee: bool,
    /// Le message d'information n'a pas encore été montré à l'utilisateur
    limite_a_montrer: bool,
    /// Le message de limite concerne l'envoi d'une cape (et non le chargement du profil)
    limite_cape: bool,
}

fn s(app: &App) -> SkinState<'_> {
    app.ui.global::<SkinState>()
}

pub fn installer(app: &Rc<App>) {
    let st = s(app);
    // aperçus des articles Misty, tirés de leur texture (comme les capes Mojang)
    if let Some(c) = skins::rendre_cape(skins::texture_misty()) {
        st.set_misty_cape(Image::from_rgba8(images::tampon(&c)));
    }
    if let Some(c) = skins::rendre_cape(skins::texture_early()) {
        st.set_misty_early_cape(Image::from_rgba8(images::tampon(&c)));
    }
    // les capes de l'équipe et de Shattered SMP sont animées sur leur tuile, comme en jeu
    let animation = |textures: &[&[u8]]| -> Vec<Image> {
        textures
            .iter()
            .filter_map(|png| skins::rendre_cape(png))
            .map(|c| Image::from_rgba8(images::tampon(&c)))
            .collect()
    };
    let team = animation(&skins::TEXTURES_TEAM);
    if let Some(premiere) = team.first() {
        st.set_misty_team_cape(premiere.clone());
    }
    st.set_misty_team_frames(modele(team));
    st.set_misty_shattered_frames(modele(animation(&skins::TEXTURES_SHATTERED)));
    // les cosmétiques 3D du site : leur aperçu vient du modèle lui-même
    let apercu =
        |cle: &str| skins::apercu_modele(cle).map(|i| Image::from_rgba8(images::tampon(&i)));
    st.set_misty_cloudly(
        apercu("cloudly")
            .unwrap_or_else(|| Image::from_rgba8(images::tampon(&skins::apercu_cloudly()))),
    );
    st.set_misty_bunny_img(apercu("bunny_ears").unwrap_or_default());
    st.set_misty_xmas_img(apercu("christmas_hat").unwrap_or_default());
    st.set_misty_witch_img(apercu("witch_hat").unwrap_or_default());
    st.set_misty_wings_img(apercu("mist_wings").unwrap_or_default());
    // les articles Misty équipés la dernière fois le sont toujours
    // Les anciennes « élytres Mistly » (retirées : ce sont celles de la cape Mistly) deviennent
    // la cape Mistly, élytres montrées dans l'aperçu
    if client::cosmetique() == client::ELYTRES {
        client::equiper(client::CAPE);
        st.set_elytra(true);
    }
    etat_tenue(app);
    let a = app.clone();
    st.on_wings_color_changed(move || {
        let st = s(&a);
        let preset = skins::TEINTES_AILES
            .get(st.get_wings_preset().max(0) as usize)
            .map(|t| t.0)
            .unwrap_or("misty");
        let (membrane, os) = (st.get_wings_membrane(), st.get_wings_bones());
        let autre_preset = misty_core::systeme::reglages::lire().ailes_teinte != preset;
        misty_core::systeme::reglages::modifier(|r| {
            r.ailes_teinte = preset.to_string();
            r.ailes_membrane = membrane.to_string();
            r.ailes_os = os.to_string();
        });
        // le préréglage est partagé avec le jeu et le site (les couleurs libres restent ici)
        if autre_preset {
            client::tenue_changee();
        }
        teindre_ailes(&a);
    });
    st.set_tag(client::tag().into());
    st.on_tag_changed(|tag| client::equiper_tag(&tag));
    verifier_early(app);
    st.set_misty_in_game(client::disponible());
    st.set_misty_mc(client::versions_texte().into());
    client::ecrire_lien();

    let a = app.clone();
    st.on_open(move || {
        // Premier affichage (ou compte changé) : on va chercher le skin et les capes
        if account::session().is_some() && a.skin.borrow().profil.is_none() {
            charger(&a); // no-op si le chargement est déjà en cours (préchargé)
        } else if account::session().is_none() {
            afficher_steve(&a, false);
        }
        montrer_limite(&a); // limite atteinte pendant le préchargement : on prévient maintenant
                            // un cosmétique donné (ou retiré) depuis le tableau de bord se voit à l'ouverture
        verifier_early(&a);
    });

    let a = app.clone();
    st.on_pick_file(move || {
        let a = a.clone();
        lancer(async move { choisir_fichier(&a).await });
    });

    let a = app.clone();
    st.on_slim_changed(move || afficher_personnage(&a));
    let a = app.clone();
    st.on_elytra_toggled(move || changer_tenue(&a));
    let a = app.clone();
    st.on_look_changed(move || changer_tenue(&a));

    let a = app.clone();
    st.on_apply(move || {
        let a = a.clone();
        lancer(async move { appliquer(&a).await });
    });

    let a = app.clone();
    st.on_history_picked(move |id| reprendre_historique(&a, &id));
    afficher_historique(app);

    let a = app.clone();
    st.on_select_cape(move |id| {
        let a = a.clone();
        let id = id.to_string();
        lancer(async move { changer_cape(&a, id).await });
    });
    // un clic sur le personnage : la liste de ce qu'on peut porter à cet endroit s'affiche sur le
    // côté (tête : chapeaux ; dos, corps, cape : capes ; élytres : ailes) et la caméra s'y tourne
    let a = app.clone();
    st.on_pick(move |u, v| {
        let Some(emplacement) = super::studio::partie(u, v).and_then(super::studio::emplacement)
        else {
            return;
        };
        let st = s(&a);
        st.set_popup(emplacement);
        st.set_category(emplacement);
        st.set_focus(true);
        st.set_focus_count(st.get_focus_count() + 1);
    });
    // la souris survole le personnage : la partie qu'on peut cliquer s'illumine, et son nom s'affiche
    let a = app.clone();
    st.on_hover(move |u, v| {
        let place = super::studio::survoler(u, v);
        let st = s(&a);
        if st.get_hover_slot() != place {
            st.set_hover_slot(place);
        }
    });
}

/// Cape et élytres affichées. La cape vanilla (Mojang) et la cape Mistly se choisissent à part :
/// l'aperçu montre la cape Mistly équipée (ce que voient les joueurs Mistly Client), sauf juste
/// après un clic sur une cape Mojang (ce que voient les autres).
fn tenue(app: &App) -> (Option<Vec<u8>>, bool) {
    let st = s(app);
    let mistly = match st.get_misty_equip() {
        1 => Some(skins::texture_misty()),
        2 => return (Some(skins::texture_misty().to_vec()), true),
        3 => Some(skins::texture_early()),
        9 => Some(skins::texture_team()),
        10 => Some(skins::texture_shattered()),
        _ => None,
    };
    if !st.get_show_cape() {
        return (None, st.get_elytra());
    }
    let cape = match mistly {
        Some(t) if !st.get_apercu_vanilla() => Some(t.to_vec()),
        _ => {
            let e = app.skin.borrow();
            e.profil
                .as_ref()
                .and_then(|p| p.capes.iter().position(|c| c.active))
                .and_then(|i| e.capes_img.get(i).cloned().flatten())
        }
    };
    (cape, st.get_elytra())
}

/// La tenue gardée sur la garde-robe (sans les cosmétiques désactivés), les ailes teintes et les
/// modèles du site sur le personnage du studio.
fn etat_tenue(app: &Rc<App>) {
    let st = s(app);
    let dos = client::cosmetique();
    st.set_misty_equip(match dos.as_str() {
        client::CAPE if !desactive(client::CAPE) => 1,
        client::CAPE_EARLY if !desactive(client::CAPE_EARLY) => 3,
        client::CAPE_TEAM if !desactive(client::CAPE_TEAM) => 9,
        client::CAPE_SHATTERED if !desactive(client::CAPE_SHATTERED) => 10,
        _ => 0,
    });
    let chapeau = client::chapeau();
    let porte = |id: &str| chapeau == id && !desactive(id);
    st.set_misty_hat(porte(client::CLOUDLY));
    st.set_misty_bunny(porte(client::OREILLES));
    st.set_misty_xmas(porte(client::BONNET_NOEL));
    st.set_misty_witch(porte(client::CHAPEAU_SORCIERE));
    let r = misty_core::systeme::reglages::lire();
    st.set_misty_wings(r.ailes_brume && r.ailes_modele.is_empty() && !desactive(client::AILES));
    let preset = skins::TEINTES_AILES
        .iter()
        .position(|t| t.0 == r.ailes_teinte)
        .unwrap_or(0);
    st.set_wings_preset(preset as i32);
    st.set_wings_membrane(r.ailes_membrane.into());
    st.set_wings_bones(r.ailes_os.into());
    teindre_ailes(app);
    porter_modeles(app);
}

/// La tenue a changé ailleurs (reprise du site, choisie sur un autre PC ; ou des cosmétiques
/// désactivés) : la garde-robe et le personnage la remontrent.
pub fn montrer_tenue(app: &Rc<App>) {
    etat_tenue(app);
    let st = s(app);
    if account::session().is_none() && st.get_misty_equip() == 0 && !st.get_elytra() {
        afficher_steve(app, false);
    } else {
        afficher_personnage(app);
    }
}

/// Synchronise la tenue avec le site Mistly toutes les 5 minutes, et dès qu'elle change : celle
/// choisie sur un autre PC est remontrée tout de suite.
pub fn demarrer_synchro_tenue(contexte: &misty_core::systeme::contexte::Contexte) {
    let Some(rt) = &contexte.runtime else {
        return;
    };
    rt.spawn(async {
        loop {
            let attente = match client::synchroniser_tenue().await {
                Some(changee) => {
                    if changee {
                        let _ = slint::invoke_from_event_loop(|| {
                            crate::APP.with(|a| {
                                if let Some(app) = a.borrow().as_ref() {
                                    montrer_tenue(app);
                                }
                            })
                        });
                    }
                    300
                }
                // pas encore de jeton (compte pas chargé, hors ligne) : on réessaie bientôt
                None => 30,
            };
            client::attendre_tenue(std::time::Duration::from_secs(attente)).await;
        }
    });
}

/// Les cosmétiques Mistly du compte connecté, tels que le site les donne (pour tous, y compris la
/// cape early player, et ceux offerts depuis le tableau de bord) : les autres sont grisés, ceux
/// désactivés par l'équipe Mistly ne sont plus proposés. Sans compte, ou site injoignable : tous.
fn verifier_early(app: &Rc<App>) {
    let Some(uuid) = account::session().map(|s| s.uuid) else {
        let st = s(app);
        st.set_misty_early(true);
        st.set_misty_cape_ok(true);
        st.set_misty_cloudly_ok(true);
        st.set_misty_team(false);
        st.set_misty_shattered(false);
        return;
    };
    let a = app.clone();
    lancer(async move {
        let permis = a
            .bg(async move { client::cosmetiques_permis(&uuid).await })
            .await;
        let st = s(&a);
        match permis {
            Some(p) => {
                let a_droit = |id: &str| p.permis.iter().any(|c| c == id);
                st.set_misty_early(a_droit(client::CAPE_EARLY));
                st.set_misty_team(a_droit(client::CAPE_TEAM));
                st.set_misty_shattered(a_droit(client::CAPE_SHATTERED));
                st.set_misty_cape_ok(a_droit(client::CAPE));
                st.set_misty_cloudly_ok(a_droit(client::CLOUDLY));
                st.set_misty_bunny_ok(a_droit(client::OREILLES));
                st.set_misty_xmas_ok(a_droit(client::BONNET_NOEL));
                st.set_misty_witch_ok(a_droit(client::CHAPEAU_SORCIERE));
                st.set_misty_wings_ok(a_droit(client::AILES));
                let off = |id: &str| p.desactives.iter().any(|c| c == id);
                st.set_misty_cape_off(off(client::CAPE));
                st.set_misty_early_off(off(client::CAPE_EARLY));
                st.set_misty_team_off(off(client::CAPE_TEAM));
                st.set_misty_shattered_off(off(client::CAPE_SHATTERED));
                st.set_misty_wings_off(off(client::AILES));
                st.set_misty_cloudly_off(off(client::CLOUDLY));
                st.set_misty_bunny_off(off(client::OREILLES));
                st.set_misty_xmas_off(off(client::BONNET_NOEL));
                st.set_misty_witch_off(off(client::CHAPEAU_SORCIERE));
                let avant = std::mem::replace(&mut *DESACTIVES.lock().unwrap(), p.desactives);
                if avant != *DESACTIVES.lock().unwrap() {
                    montrer_tenue(&a);
                }
            }
            // le site ne répond pas : tout reste disponible (le site tranchera en jeu)
            None => st.set_misty_early(true),
        }
    });
}

/// Couleur des ailes de brume (préréglage et couleurs libres de la garde-robe) : le personnage et
/// la tuile la prennent.
fn teindre_ailes(app: &Rc<App>) {
    let st = s(app);
    let preset = skins::TEINTES_AILES
        .get(st.get_wings_preset().max(0) as usize)
        .map(|t| t.0)
        .unwrap_or("misty");
    let membrane = skins::couleur_hex(&st.get_wings_membrane());
    let os = skins::couleur_hex(&st.get_wings_bones());
    let ailes = skins::ailes_teintes(preset, membrane, os).map(std::sync::Arc::new);
    if let Some(img) = ailes.as_deref().and_then(skins::apercu_de_modele) {
        st.set_misty_wings_img(Image::from_rgba8(images::tampon(&img)));
    }
    super::studio::teindre_ailes(ailes);
}

/// Les cosmétiques 3D du site choisis dans la garde-robe, sur le personnage du studio.
fn porter_modeles(app: &Rc<App>) {
    let st = s(app);
    let mut cles = Vec::new();
    if st.get_misty_hat() {
        cles.push("cloudly");
    }
    if st.get_misty_bunny() {
        cles.push("bunny_ears");
    }
    if st.get_misty_xmas() {
        cles.push("christmas_hat");
    }
    if st.get_misty_witch() {
        cles.push("witch_hat");
    }
    if st.get_misty_wings() {
        cles.push("mist_wings");
    }
    super::studio::porter(cles);
}

/// Changement de tenue (cape montrée ou non, élytres, article Misty) : on recalcule le personnage.
fn changer_tenue(app: &Rc<App>) {
    let st = s(app);
    // l'article Misty choisi est équipé : Misty Client le montre en jeu. Un cosmétique désactivé
    // n'est pas montré, mais son choix reste tant qu'un autre n'est pas pris à sa place
    let dos = match st.get_misty_equip() {
        1 => client::CAPE,
        2 => client::ELYTRES,
        3 => client::CAPE_EARLY,
        9 => client::CAPE_TEAM,
        10 => client::CAPE_SHATTERED,
        _ => "",
    };
    if !(dos.is_empty() && desactive(&client::cosmetique())) {
        client::equiper(dos);
    }
    let chapeau = if st.get_misty_hat() {
        client::CLOUDLY
    } else if st.get_misty_bunny() {
        client::OREILLES
    } else if st.get_misty_xmas() {
        client::BONNET_NOEL
    } else if st.get_misty_witch() {
        client::CHAPEAU_SORCIERE
    } else {
        ""
    };
    // les cornes de démon et l'auréole, choisies en jeu, ne sont pas dans le studio : gardées tant
    // qu'un autre chapeau n'est pas pris ici
    let garde = chapeau.is_empty() && client::CHAPEAUX_DU_JEU.contains(&client::chapeau().as_str());
    if !garde && !(chapeau.is_empty() && desactive(&client::chapeau())) {
        client::equiper_chapeau(chapeau);
    }
    // de même pour les ailes de démon et d'ange : les ailes de brume prises ici les remplacent
    let ailes = st.get_misty_wings();
    let r = misty_core::systeme::reglages::lire();
    if ailes != (r.ailes_brume && r.ailes_modele.is_empty()) && (ailes || !desactive(client::AILES))
    {
        misty_core::systeme::reglages::modifier(|r| {
            r.ailes_brume = ailes;
            r.ailes_modele.clear();
        });
        client::tenue_changee();
    }
    porter_modeles(app);
    // Sans compte et sans rien d'essayé : Steve tel quel
    if account::session().is_none() && st.get_misty_equip() == 0 && !st.get_elytra() {
        afficher_steve(app, false);
    } else {
        afficher_personnage(app);
    }
}

/// Connexion / déconnexion : on repart de zéro.
pub fn session_changee(app: &Rc<App>) {
    // Même compte et déjà chargé (ou en cours) : on ne redemande pas tout à Mojang
    let uuid = account::session().map(|s| s.uuid).unwrap_or_default();
    {
        let mut dernier = DERNIER_COMPTE.lock().unwrap();
        if !uuid.is_empty() && *dernier == uuid && app.skin.borrow().charge {
            return;
        }
        *dernier = uuid;
    }
    EPOQUE.fetch_add(1, Ordering::SeqCst);
    *app.skin.borrow_mut() = Etat::default();
    let st = s(app);
    st.set_has_figure(false);
    st.set_frames(modele(Vec::new()));
    st.set_capes(modele(Vec::new()));
    st.set_has_file(false);
    st.set_file_name("".into());
    st.set_info("".into());
    st.set_loading(false);
    if account::session().is_some() {
        charger(app); // préchargé : l'onglet Skin s'ouvre déjà prêt
    } else if account::session().is_none() {
        afficher_steve(app, false);
    }
    // les cosmétiques permis sont ceux de ce compte : au démarrage, il n'était souvent pas encore
    // chargé (et la cape de l'équipe, jamais permise sans compte, restait verrouillée)
    verifier_early(app);
}

/// Pas de compte connecté : on montre Steve en entier (skin par défaut de Minecraft).
/// Force : même avec un compte connecté (secours quand rien d'autre n'est disponible).
fn afficher_steve(app: &Rc<App>, force: bool) {
    super::studio::definir(misty_core::media::skins::STEVE_PNG, false, None, false);
    let generation = {
        let mut e = app.skin.borrow_mut();
        e.generation += 1;
        e.generation
    };
    let a = app.clone();
    lancer(async move {
        let face = a
            .bloquant(|| skins::rendre_vues(skins::STEVE_PNG, false, None, &[0]))
            .await;
        if a.skin.borrow().generation != generation || (!force && account::session().is_some()) {
            return;
        }
        let st = s(&a);
        let face = face.and_then(|mut v| v.pop());
        st.set_has_figure(face.is_some());
        let images: Vec<Image> = face
            .iter()
            .map(|v| Image::from_rgba8(images::tampon(v)))
            .collect();
        st.set_frames(modele(images));
    });
}

pub fn langue_changee(app: &Rc<App>) {
    afficher_capes(app);
}

// ───────────────────────── Chargement ─────────────────────────

/// Ce qu'il faut pour afficher le personnage : le profil, le skin et la cape portée.
struct Charge {
    profil: Profil,
    skin: Vec<u8>,
    cape_active: Option<(usize, Vec<u8>)>,
}

/// Skin et cape portée d'un profil connu (relus sur le disque si on les a déjà eus).
async fn rassembler(profil: Profil) -> Charge {
    let skin = async {
        if profil.skin_url.is_empty() {
            Vec::new()
        } else {
            skins::telecharger(&profil.skin_url)
                .await
                .unwrap_or_default()
        }
    };
    let cape = async {
        let i = profil.capes.iter().position(|c| c.active)?;
        skins::telecharger(&profil.capes[i].url)
            .await
            .ok()
            .map(|o| (i, o))
    };
    let (skin, cape_active) = futures::join!(skin, cape);
    Charge {
        profil,
        skin,
        cape_active,
    }
}

/// Profil actuel demandé à Mojang.
async fn recuperer() -> anyhow::Result<Charge> {
    Ok(rassembler(skins::profil().await?).await)
}

/// Les autres capes (vignettes), sans bloquer l'affichage du personnage.
async fn recuperer_autres_capes(profil: Profil) -> Vec<Option<Vec<u8>>> {
    let telechargements = profil.capes.iter().map(|c| async move {
        if c.active {
            None
        } else {
            skins::telecharger(&c.url).await.ok()
        }
    });
    futures::future::join_all(telechargements).await
}

/// Affiche un profil (dernier connu ou réponse de Mojang). Renvoie false si le compte a changé entre-temps.
async fn afficher_charge(app: &Rc<App>, c: Charge, epoque: u64) -> bool {
    if EPOQUE.load(Ordering::SeqCst) != epoque {
        return false;
    }
    // Une cape vient d'être choisie et part chez Mojang : on ne l'écrase pas
    if app.skin.borrow().envoi_cape {
        return true;
    }
    let st = s(app);
    let profil = c.profil.clone();
    if let Some(tete) = skins::rendre_tete(&c.skin) {
        let home = app.ui.global::<HomeState>();
        home.set_has_avatar(true);
        home.set_avatar(images::rond(&Image::from_rgba8(images::tampon(&tete))));
    }
    {
        let mut e = app.skin.borrow_mut();
        if e.fichier.is_none() {
            st.set_slim(c.profil.fin);
        }
        e.skin_actuel = c.skin;
        skins::ajouter_historique(&e.skin_actuel, c.profil.fin);
        e.capes_img = vec![None; profil.capes.len()];
        if let Some((i, octets)) = c.cape_active {
            e.capes_img[i] = Some(octets);
        }
        e.cape_confirmee = profil
            .capes
            .iter()
            .find(|x| x.active)
            .map(|x| x.id.clone())
            .unwrap_or_default();
        e.cape_voulue = e.cape_confirmee.clone();
        e.profil = Some(c.profil);
    }
    afficher_personnage(app);
    afficher_capes(app);
    afficher_historique(app);
    st.set_loading(false);

    // Les vignettes des autres capes arrivent après
    let autres = app.bg(recuperer_autres_capes(profil)).await;
    if EPOQUE.load(Ordering::SeqCst) != epoque {
        return false;
    }
    {
        let mut e = app.skin.borrow_mut();
        for (i, octets) in autres.into_iter().enumerate() {
            if octets.is_some() && i < e.capes_img.len() {
                e.capes_img[i] = octets;
            }
        }
    }
    afficher_capes(app);
    true
}

/// Mojang limite les demandes : on le dit à l'utilisateur (une fois par épisode).
fn signaler_limite(app: &Rc<App>) {
    {
        let mut e = app.skin.borrow_mut();
        if e.limite_signalee {
            return;
        }
        e.limite_signalee = true;
        e.limite_a_montrer = true;
    }
    montrer_limite(app);
}

/// Montre le message si l'utilisateur regarde l'onglet Skin (sinon il attend qu'il l'ouvre).
fn montrer_limite(app: &Rc<App>) {
    let regarde = s(app).get_tab() == 1 && app.ui.global::<crate::AppState>().get_page() == 0;
    if !regarde || !std::mem::take(&mut app.skin.borrow_mut().limite_a_montrer) {
        return;
    }
    let a = app.clone();
    let texte = if std::mem::take(&mut app.skin.borrow_mut().limite_cape) {
        loc::t("Skin_LimiteCape_Popup")
    } else {
        loc::t("Skin_Limite_Popup")
    };
    lancer(async move { dialogs::info(&a, &loc::t("Skin_Limite_Titre"), &texte).await });
}

/// Charge le skin et les capes : d'abord le dernier profil connu (disque), puis Mojang.
/// Si Mojang refuse (limite de requêtes) ou ne répond pas, on garde l'affichage et on réessaie
/// tout seul, en patientant de plus en plus longtemps, jusqu'à confirmer la configuration.
fn charger(app: &Rc<App>) {
    {
        let mut e = app.skin.borrow_mut();
        if e.charge {
            return;
        }
        e.charge = true;
    }
    let epoque = EPOQUE.load(Ordering::SeqCst);
    let a = app.clone();
    lancer(async move {
        let st = s(&a);
        st.set_loading(true);
        st.set_info("".into());
        let uuid = account::session().map(|s| s.uuid).unwrap_or_default();

        // 1. Dernier skin connu : affiché tout de suite, sans aucune demande à Mojang
        let mut affiche = false;
        if let Some(p) = skins::profil_en_cache(&uuid) {
            let c = a.bg(rassembler(p)).await;
            affiche = afficher_charge(&a, c, epoque).await;
            if EPOQUE.load(Ordering::SeqCst) != epoque {
                return;
            }
        }

        // 2. Profil réel chez Mojang
        let mut essai = 0usize;
        loop {
            let resultat = a.bg(recuperer()).await;
            if EPOQUE.load(Ordering::SeqCst) != epoque {
                return; // le compte a changé entre-temps
            }
            match resultat {
                Ok(c) => {
                    skins::enregistrer_profil(&uuid, &c.profil);
                    {
                        let mut e = a.skin.borrow_mut();
                        e.limite_signalee = false;
                        e.limite_a_montrer = false;
                    }
                    st.set_info("".into());
                    afficher_charge(&a, c, epoque).await; // confirme (ou corrige) ce qui était affiché
                    return;
                }
                Err(e) => {
                    let limite = e.downcast_ref::<skins::Limite>().map(|l| l.attente);
                    if limite.is_some() {
                        signaler_limite(&a);
                    }
                    let message = if limite.is_some() {
                        loc::t("Skin_Limite")
                    } else {
                        loc::tf("Skin_ErreurChargement", &[&e])
                    };
                    st.set_info(message.into());
                    if !affiche {
                        st.set_loading(false);
                        afficher_steve(&a, true); // rien en mémoire : Steve en attendant
                    }
                    essai += 1;
                    if essai > 8 {
                        a.skin.borrow_mut().charge = false; // on réessaiera à la prochaine ouverture
                        return;
                    }
                    let attente = limite.filter(|&n| n > 0).unwrap_or(match essai {
                        1 => 5,
                        2 => 10,
                        3 => 20,
                        4 => 40,
                        _ => 60,
                    });
                    let attente = attente.clamp(2, 120);
                    a.bg(async move {
                        tokio::time::sleep(std::time::Duration::from_secs(attente)).await
                    })
                    .await;
                    if EPOQUE.load(Ordering::SeqCst) != epoque {
                        return;
                    }
                }
            }
        }
    });
}
/// Preview in 3D: the chosen skin if any, otherwise the current skin, with the equipped cape.
fn afficher_personnage(app: &Rc<App>) {
    let fin = s(app).get_slim();
    let (cape, elytres) = tenue(app);
    let (png, generation) = {
        let mut e = app.skin.borrow_mut();
        e.generation += 1;
        let mut png = e.fichier.clone().unwrap_or_else(|| e.skin_actuel.clone());
        // pas de compte : Steve (pour essayer la cape ou les élytres Misty)
        if png.is_empty() {
            png = misty_core::media::skins::STEVE_PNG.to_vec();
        }
        (png, e.generation)
    };
    // studio en direct : il dessine tout de suite le nouveau personnage
    super::studio::definir(&png, fin, cape.as_deref(), elytres);
    let a = app.clone();
    lancer(async move {
        // La face seule, en attendant la première image du studio en direct (qui fait tourner et
        // marcher le personnage) : plus de tour précalculé de 36 images, ~10 Mo gardés pour rien
        let st = s(&a);
        let face = a
            .bloquant(move || skins::rendre_vues(&png, fin, cape.as_deref(), &[0]))
            .await;
        if a.skin.borrow().generation != generation {
            return; // a newer preview was requested meanwhile
        }
        match face.and_then(|mut v| v.pop()) {
            Some(v) => {
                st.set_has_figure(true);
                st.set_frames(modele(vec![Image::from_rgba8(images::tampon(&v))]));
            }
            None => st.set_has_figure(false),
        }
    });
}

fn afficher_capes(app: &Rc<App>) {
    let e = app.skin.borrow();
    let Some(profil) = &e.profil else { return };
    let aucune_active = !profil.capes.iter().any(|c| c.active);
    let mut elements = vec![CapeItem {
        id: "".into(),
        name: loc::t("Skin_AucuneCape").into(),
        image: Image::default(),
        has_image: false,
        active: aucune_active,
        col: 0,
        row: 0,
    }];
    for (i, cape) in profil.capes.iter().enumerate() {
        let image = e
            .capes_img
            .get(i)
            .cloned()
            .flatten()
            .and_then(|o| skins::rendre_cape(&o))
            .map(|i| Image::from_rgba8(images::tampon(&i)));
        elements.push(CapeItem {
            id: cape.id.clone().into(),
            name: cape.nom.clone().into(),
            has_image: image.is_some(),
            image: image.unwrap_or_default(),
            active: cape.active,
            col: 0,
            row: 0,
        });
    }
    for (i, el) in elements.iter_mut().enumerate() {
        el.col = (i % COLONNES) as i32;
        el.row = (i / COLONNES) as i32;
    }
    let lignes = elements.len().div_ceil(COLONNES).max(1) as i32;
    drop(e);
    let st = s(app);
    // la cape Mojang portée, pour l'emplacement « Cape » du studio
    let portee = elements.iter().skip(1).find(|c| c.active);
    st.set_worn_cape(portee.map(|c| c.name.clone()).unwrap_or_default());
    st.set_worn_cape_image(portee.map(|c| c.image.clone()).unwrap_or_default());
    st.set_cape_rows(lignes);
    st.set_capes(modele(elements));
}

// ───────────────────────── Actions ─────────────────────────

async fn choisir_fichier(app: &Rc<App>) {
    let Some(chemin) = dialogs::choisir_fichier(&loc::t("Skin_Fichier"), "PNG", &["png"]).await
    else {
        return;
    };
    let octets = match std::fs::read(&chemin) {
        Ok(o) => o,
        Err(e) => return dialogs::erreur(app, &loc::t("Skin_Erreur"), &e.to_string()).await,
    };
    if !skins::skin_valide(&octets) {
        return dialogs::erreur(app, &loc::t("Skin_Erreur"), &loc::t("Skin_Invalide")).await;
    }
    // bras fins ou larges : choisis d'après la texture (on peut toujours changer ensuite)
    let fin = skins::est_fin(&octets);
    skins::ajouter_historique(&octets, fin);
    afficher_historique(app);
    app.skin.borrow_mut().fichier = Some(octets);
    let st = s(app);
    st.set_slim(fin);
    st.set_has_file(true);
    st.set_file_name(
        chemin
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default()
            .into(),
    );
    st.set_info("".into());
    afficher_personnage(app);
}

/// « Mes skins » : la tête de chaque skin de l'historique, le skin porté marqué.
fn afficher_historique(app: &Rc<App>) {
    let actuel = {
        let e = app.skin.borrow();
        if e.skin_actuel.is_empty() {
            String::new()
        } else {
            skins::id_historique(&e.skin_actuel)
        }
    };
    let items: Vec<SkinHistoryItem> = skins::historique()
        .into_iter()
        .filter_map(|(chemin, _)| {
            let png = std::fs::read(&chemin).ok()?;
            let tete = skins::rendre_tete(&png)?;
            let id = chemin.file_stem()?.to_string_lossy().to_string();
            Some(SkinHistoryItem {
                current: id.trim_end_matches("-fin") == actuel,
                id: id.into(),
                head: Image::from_rgba8(images::tampon(&tete)),
            })
        })
        .collect();
    s(app).set_history(modele(items));
}

/// Un skin de l'historique choisi : il devient le skin à envoyer (comme un fichier choisi).
fn reprendre_historique(app: &Rc<App>, id: &str) {
    let Some((chemin, fin)) = skins::historique()
        .into_iter()
        .find(|(p, _)| p.file_stem().is_some_and(|n| n.to_string_lossy() == id))
    else {
        return;
    };
    let Ok(octets) = std::fs::read(&chemin) else {
        return;
    };
    let st = s(app);
    // le skin déjà porté : on annule simplement le fichier en attente
    if skins::id_historique(&octets) == skins::id_historique(&app.skin.borrow().skin_actuel) {
        app.skin.borrow_mut().fichier = None;
        st.set_has_file(false);
        st.set_file_name("".into());
    } else {
        app.skin.borrow_mut().fichier = Some(octets);
        st.set_has_file(true);
        st.set_file_name(loc::t("Skin_Precedent").into());
    }
    st.set_slim(fin);
    st.set_info("".into());
    afficher_personnage(app);
}

async fn appliquer(app: &Rc<App>) {
    let Some(png) = app.skin.borrow().fichier.clone() else {
        return;
    };
    let st = s(app);
    let fin = st.get_slim();
    st.set_busy(true);
    st.set_info("".into());
    let envoi = png.clone();
    match app
        .bg(async move { skins::changer_skin(envoi, fin).await })
        .await
    {
        Ok(()) => {
            {
                let mut e = app.skin.borrow_mut();
                e.skin_actuel = png.clone();
                e.fichier = None;
                if let Some(p) = e.profil.as_mut() {
                    p.fin = fin;
                }
            }
            st.set_has_file(false);
            st.set_file_name("".into());
            if let Some(s) = account::session() {
                skins::memoriser_skin_envoye(&s.uuid, &png, fin);
            }
            skins::ajouter_historique(&png, fin);
            afficher_historique(app);
            st.set_info(loc::t("Skin_Applique").into());
            afficher_personnage(app);
            // La pastille de l'accueil montre la nouvelle tête tout de suite
            if let Some(tete) = skins::rendre_tete(&png) {
                let home = app.ui.global::<HomeState>();
                home.set_has_avatar(true);
                home.set_avatar(images::rond(&Image::from_rgba8(images::tampon(&tete))));
            }
        }
        Err(e) => {
            let message = if e.downcast_ref::<skins::Limite>().is_some() {
                loc::t("Skin_LimiteEchec")
            } else {
                e.to_string()
            };
            dialogs::erreur(app, &loc::t("Skin_Erreur"), &message).await
        }
    }
    st.set_busy(false);
}

/// Applique une cape dans l'interface (sans attendre le serveur).
fn cape_localement(app: &Rc<App>, id: &str) {
    if let Some(p) = app.skin.borrow_mut().profil.as_mut() {
        for c in p.capes.iter_mut() {
            c.active = c.id == id;
        }
    }
    afficher_capes(app);
    afficher_personnage(app);
}

/// La cape change tout de suite à l'écran ; la demande part ensuite à Mojang.
/// Si l'utilisateur change encore d'avis pendant l'envoi, seule la dernière demande compte.
async fn changer_cape(app: &Rc<App>, id: String) {
    let st = s(app);
    {
        let mut e = app.skin.borrow_mut();
        if e.cape_voulue == id {
            return;
        }
        e.cape_voulue = id.clone();
    }
    st.set_info("".into());
    cape_localement(app, &id);

    if std::mem::replace(&mut app.skin.borrow_mut().envoi_cape, true) {
        return; // un envoi est déjà en cours : il enverra aussi cette dernière demande
    }
    let mut essai = 0usize;
    loop {
        // Courte pause : si l'utilisateur clique encore sur d'autres capes, une seule demande partira
        app.bg(async { tokio::time::sleep(std::time::Duration::from_millis(500)).await })
            .await;
        let voulue = app.skin.borrow().cape_voulue.clone();
        if voulue == app.skin.borrow().cape_confirmee {
            app.skin.borrow_mut().envoi_cape = false;
            return; // revenu à la cape déjà portée : rien à envoyer
        }
        let envoi = voulue.clone();
        let resultat = app
            .bg(async move {
                skins::activer_cape(if envoi.is_empty() {
                    None
                } else {
                    Some(envoi.as_str())
                })
                .await
            })
            .await;
        match resultat {
            Ok(()) => {
                let mut e = app.skin.borrow_mut();
                e.cape_confirmee = voulue.clone();
                if let (Some(p), Some(s)) = (e.profil.as_ref(), account::session()) {
                    skins::enregistrer_profil(&s.uuid, p); // dernier état connu
                }
                if e.cape_voulue == voulue {
                    e.envoi_cape = false;
                    e.limite_signalee = false;
                    drop(e);
                    st.set_info(loc::t("Skin_CapeChangee").into());
                    return;
                }
                // une autre cape a été demandée entre-temps : on l'envoie
            }
            Err(e) => {
                // Mojang limite les demandes : la cape reste affichée, on réessaie en patientant
                if let Some(limite) = e.downcast_ref::<skins::Limite>() {
                    essai += 1;
                    if essai <= 4 {
                        app.skin.borrow_mut().limite_cape = true;
                        signaler_limite(app);
                        let attente = (if limite.attente > 0 {
                            limite.attente
                        } else {
                            5u64 << (essai - 1).min(3)
                        })
                        .clamp(2, 120);
                        app.bg(async move {
                            tokio::time::sleep(std::time::Duration::from_secs(attente)).await
                        })
                        .await;
                        continue;
                    }
                }
                let (confirmee, message) = {
                    let mut etat = app.skin.borrow_mut();
                    etat.envoi_cape = false;
                    etat.cape_voulue = etat.cape_confirmee.clone();
                    let message = if e.downcast_ref::<skins::Limite>().is_some() {
                        loc::t("Skin_LimiteEchec")
                    } else {
                        e.to_string()
                    };
                    (etat.cape_confirmee.clone(), message)
                };
                cape_localement(app, &confirmee); // on revient à la cape réellement portée
                dialogs::erreur(app, &loc::t("Skin_ErreurCape"), &message).await;
                return;
            }
        }
    }
}
