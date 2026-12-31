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
//! Tests (lancer avec `cargo test -- --ignored --nocapture` : ils utilisent Internet).
//! Ils installent / vérifient des versions dans %LOCALAPPDATA%\Misty mais ne lancent jamais le jeu.

use crate::minecraft::{install, launch, loaders, FileProgress, McDirs};
use crate::{auth::account, systeme::loc};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

fn compteur() -> (FileProgress, Arc<AtomicUsize>) {
    let n = Arc::new(AtomicUsize::new(0));
    let n2 = n.clone();
    (
        Arc::new(move |_, _, _| {
            n2.fetch_add(1, Ordering::Relaxed);
        }),
        n,
    )
}

/// Vérifie qu'une version installée produit une commande de lancement cohérente.
async fn verifier(id: &str) {
    let dirs = McDirs::misty();
    let (prog, n) = compteur();
    let v = install::installer(&dirs, id, prog)
        .await
        .unwrap_or_else(|e| panic!("{id} : {e:#}"));
    let options = launch::Options {
        joueur: launch::Joueur {
            pseudo: "Test".into(),
            uuid: account::uuid_hors_ligne("Test"),
            jeton: "0".into(),
            xuid: String::new(),
            type_compte: "legacy".into(),
        },
        ram_mo: 2048,
        dossier_jeu: std::env::temp_dir().join("misty-test-jeu"),
        fenetre: None,
        plein_ecran: false,
        serveur: None,
        mods_en_plus: None,
        mods_ignores: Vec::new(),
    };
    let cmd = launch::preparer(&dirs, &v, &options).unwrap();
    let args: Vec<String> = cmd
        .get_args()
        .map(|a| a.to_string_lossy().to_string())
        .collect();
    let cp_index = args
        .iter()
        .position(|a| a == "-cp" || a == "-classpath")
        .expect("classpath");
    let cp = &args[cp_index + 1];
    let manquants: Vec<&str> = cp
        .split(';')
        .filter(|p| !std::path::Path::new(p).exists())
        .collect();
    let classe = v.json["mainClass"].as_str().unwrap();
    assert!(
        args.iter().any(|a| a == classe),
        "classe principale absente"
    );
    assert!(
        !args.iter().any(|a| a.contains("${")),
        "variable non remplacée : {:?}",
        args.iter().find(|a| a.contains("${"))
    );
    println!(
        "{id:<40} java={} fichiers téléchargés={} classpath={} manquants={:?} main={classe}",
        v.java.file_name().unwrap().to_string_lossy(),
        n.load(Ordering::Relaxed),
        cp.split(';').count(),
        manquants
    );
    assert!(
        manquants.is_empty(),
        "{id} : fichiers manquants dans le classpath"
    );
}

#[tokio::test]
#[ignore]
async fn versions_installees() {
    loc::initialiser();
    for id in [
        "1.21.1",
        "1.8.9",
        "1.7.10",
        "1.18.1-forge-39.1.0",
        "1.8.9-OptiFine_HD_U_M6_pre2",
        "1.8.9-forge1.8.9-11.15.1.2318-1.8.9",
    ] {
        verifier(id).await;
    }
}

#[tokio::test]
#[ignore]
async fn modes_disponibles() {
    for v in ["1.21.1", "1.20.1", "1.12.2", "1.8.9", "1.7.10"] {
        println!("{v:<8} {:?}", loaders::modes_disponibles(v).await);
    }
}

#[tokio::test]
#[ignore]
async fn fabric_et_forge() {
    loc::initialiser();
    let dirs = McDirs::misty();
    for (version, mode) in [
        ("1.21.1", loaders::FABRIC),
        ("1.21.1", loaders::QUILT),
        ("1.21.1", loaders::NEOFORGE),
        ("1.21.1", loaders::FORGE),
    ] {
        let (prog, _) = compteur();
        let nom = loaders::installer(&dirs, version, mode, None, prog)
            .await
            .unwrap_or_else(|e| panic!("{mode} : {e:#}"));
        verifier(&nom).await;
    }
}

/// Les versions de Mistly Client qui ne sont pas en Fabric récent : Forge 1.7.10, 1.8.9 et 1.12.2,
/// et Fabric 1.16.5 (lancée avec Java 17), installées comme le fait JOUER.
#[tokio::test]
#[ignore]
async fn mistly_client_anciennes_versions() {
    loc::initialiser();
    let dirs = McDirs::misty();
    for (version, mode) in [
        ("1.7.10", loaders::FORGE),
        ("1.8.9", loaders::FORGE),
        ("1.12.2", loaders::FORGE),
        ("1.16.5", loaders::FABRIC),
    ] {
        let (prog, _) = compteur();
        let nom = loaders::installer(&dirs, version, mode, None, prog)
            .await
            .unwrap_or_else(|e| panic!("{version} {mode} : {e:#}"));
        verifier(&nom).await;
    }
    let (prog, _) = compteur();
    let java = crate::minecraft::java::assurer(
        &dirs,
        crate::minecraft::java::composant_pour(17),
        17,
        &prog,
    )
    .await
    .unwrap();
    assert!(java.is_file());
}

/// Dev tool: MISTY_SKIN=<skin.png> MISTY_OUT=<out.png> cargo test apercu_3d -- --ignored
#[test]
#[ignore]
fn apercu_3d() {
    let png = std::fs::read(std::env::var("MISTY_SKIN").unwrap()).unwrap();
    let mut cape = image::RgbaImage::from_pixel(64, 32, image::Rgba([60, 200, 240, 255]));
    for x in 0..64 {
        cape.put_pixel(x, 5, image::Rgba([255, 255, 255, 255]));
    }
    let mut octets = std::io::Cursor::new(Vec::new());
    cape.write_to(&mut octets, image::ImageFormat::Png).unwrap();
    let vues = crate::media::skins::rendre_tour(&png, false, Some(&octets.into_inner())).unwrap();
    let choix = [0usize, 5, 9, 14, 18, 27];
    let mut feuille = image::RgbaImage::from_pixel(
        160 * choix.len() as u32,
        320,
        image::Rgba([90, 120, 160, 255]),
    );
    for (i, k) in choix.iter().enumerate() {
        image::imageops::overlay(&mut feuille, &vues[*k], 160 * i as i64, 0);
    }
    feuille.save(std::env::var("MISTY_OUT").unwrap()).unwrap();
}

/// Prépare un build d'Horizon déjà installé par Misty (MISTY_HZ_TAG, sinon le premier) comme le fait
/// JOUER : Minecraft et son Java, le server.jar, puis horizon-prepare. Ne lance pas le jeu.
#[tokio::test]
#[ignore]
async fn horizon_preparation() {
    use crate::social::horizon;
    loc::initialiser();
    let tag = std::env::var("MISTY_HZ_TAG")
        .ok()
        .or_else(|| horizon::installes().into_iter().next())
        .expect("aucun build installé");
    let build = horizon::dossier_build(&tag).expect("dossier du build");
    let ex = horizon::exigences(&build).unwrap();
    println!("{tag} : {ex:?}");
    let dirs = McDirs::misty();
    let (prog, _) = compteur();
    let v = install::installer(&dirs, &ex.minecraft, prog)
        .await
        .unwrap_or_else(|e| panic!("{e:#}"));
    let jar = horizon::server_jar(&v.json, &ex.minecraft).await.unwrap();
    horizon::manifeste_epingle(&build, &ex).await.unwrap();
    let java_home = v
        .java
        .parent()
        .and_then(|b| b.parent())
        .unwrap()
        .to_path_buf();
    println!("java {}  server {}", java_home.display(), jar.display());
    if !horizon::est_prepare(&build, &ex) {
        horizon::preparer(&build, &ex, &dirs.root, &jar, &java_home, |f, m| {
            println!("{:>3.0}% {m}", f * 100.0)
        })
        .unwrap_or_else(|e| panic!("{e:#}"));
    }
    assert!(
        horizon::est_prepare(&build, &ex),
        "pas prêt après la préparation"
    );
}

/// Mises à jour et côté client / serveur du contenu de chaque profil (réseau).
#[tokio::test]
#[ignore]
async fn majs_et_environnement() {
    use crate::{contenu::content, minecraft::instances};
    loc::initialiser();
    println!("CurseForge : {}", crate::contenu::curseforge::disponible());
    for inst in instances::lister() {
        let contenus = content::identifier(&inst, content::lister(&inst))
            .await
            .unwrap();
        let (majs, contenus) = content::verifier(&inst, contenus)
            .await
            .unwrap_or_else(|e| panic!("{} : {e:#}", inst.nom));
        println!(
            "== {} ({} {} {}) : {} fichiers, {} mises à jour",
            inst.nom,
            inst.version_mc,
            inst.loader,
            inst.id,
            contenus.len(),
            majs.len()
        );
        for c in &contenus {
            let rel = content::relatif(&inst, &c.chemin_fichier);
            let src = c
                .meta
                .as_ref()
                .map(|m| m.source().to_string())
                .unwrap_or_default();
            println!(
                "  {:<40} {:<10} {:?} {}",
                c.titre(),
                src,
                c.environnement(),
                majs.get(&rel)
                    .map(|m| format!("-> {}", m.version_nom))
                    .unwrap_or_default()
            );
        }
    }
}

/// Démarre vraiment le jeu (Fabric + pack d'optimisation + Mistly Client) dans un dossier de
/// données temporaire, sous Linux avec xvfb-run, et vérifie que Fabric charge les mods (la
/// résolution des mods se fait avant la fenêtre : c'est là que 26.1 refusait Sodium 0.9.2).
/// `MISTY_VERSIONS="26.1 26.1.1"` choisit les versions (26.1 par défaut).
#[cfg(not(windows))]
#[tokio::test]
#[ignore]
async fn demarre_avec_le_pack() {
    use crate::minecraft::{client, java, optimisation};
    use crate::systeme::contexte;
    use std::io::{BufRead, BufReader};
    use std::process::Stdio;

    loc::initialiser();
    let racine = std::env::temp_dir().join("misty-demarrage");
    let _garde = contexte::pour_test(&racine);
    let versions = std::env::var("MISTY_VERSIONS").unwrap_or_else(|_| "26.1".into());
    client::actualiser().await.unwrap();
    let mut ratees = Vec::new();
    for version in versions.split_whitespace() {
        let dirs = McDirs::misty();
        let (prog, _) = compteur();
        let id = loaders::installer(&dirs, version, loaders::FABRIC, None, prog)
            .await
            .unwrap_or_else(|e| panic!("{version} : {e:#}"));
        let (prog, _) = compteur();
        let v = install::installer(&dirs, &id, prog).await.unwrap();
        let (_, majeure) = crate::minecraft::version::java_requis(&v.json);
        let (prog, _) = compteur();
        let _ = java::assurer(&dirs, java::composant_pour(majeure), majeure, &prog).await;
        let jeu = racine.join(format!("jeu-{version}"));
        let mods = jeu.join("mods");
        let _ = std::fs::remove_dir_all(&mods);
        std::fs::create_dir_all(&mods).unwrap();
        let mut jars = optimisation::telecharger(version, loaders::FABRIC)
            .await
            .unwrap();
        jars.push(client::telecharger(version, loaders::FABRIC).await.unwrap());
        for jar in &jars {
            std::fs::copy(jar, mods.join(jar.file_name().unwrap())).unwrap();
        }
        let options = launch::Options {
            joueur: launch::Joueur {
                pseudo: "Test".into(),
                uuid: account::uuid_hors_ligne("Test"),
                jeton: "0".into(),
                xuid: String::new(),
                type_compte: "legacy".into(),
            },
            ram_mo: 2048,
            dossier_jeu: jeu,
            fenetre: None,
            plein_ecran: false,
            serveur: None,
            mods_en_plus: None,
            mods_ignores: Vec::new(),
        };
        let cmd = launch::preparer(&dirs, &v, &options).unwrap();
        let mut xvfb = std::process::Command::new("xvfb-run");
        xvfb.arg("-a")
            .arg(cmd.get_program())
            .args(cmd.get_args())
            .current_dir(cmd.get_current_dir().unwrap())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // groupe de processus à part : xvfb-run, Xvfb et java s'arrêtent ensemble à la fin
        std::os::unix::process::CommandExt::process_group(&mut xvfb, 0);
        let mut enfant = xvfb.spawn().unwrap();
        let sortie = enfant.stdout.take().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for ligne in BufReader::new(sortie).lines().map_while(Result::ok) {
                if tx.send(ligne).is_err() {
                    break;
                }
            }
        });
        let fin = std::time::Instant::now() + std::time::Duration::from_secs(240);
        let mut verdict = None;
        while verdict.is_none() && std::time::Instant::now() < fin {
            match rx.recv_timeout(std::time::Duration::from_secs(5)) {
                Ok(l) => {
                    if l.contains("Incompatible mods") || l.contains("Mod resolution failed") {
                        // la raison suit : quelques lignes de plus
                        let mut raison = l;
                        while let Ok(suite) = rx.recv_timeout(std::time::Duration::from_secs(3)) {
                            if suite.contains("CDATA") || suite.contains(" - ") {
                                raison.push('\n');
                                raison.push_str(suite.trim());
                            }
                            if raison.len() > 3000 {
                                break;
                            }
                        }
                        verdict = Some(Err(raison));
                    } else if l.contains("Loading") && l.contains("mods:") {
                        println!("{version} : {l}");
                    } else if l.contains("Mistly") || l.contains("Misty Client") {
                        println!("{version} : {l}");
                        if l.contains("Backend library") || l.contains("Setting user") {
                            verdict = Some(Ok(()));
                        }
                    } else if l.contains("Setting user") || l.contains("Backend library") {
                        verdict = Some(Ok(()));
                    }
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(_) => break,
            }
        }
        let groupe = format!("-{}", enfant.id());
        let _ = std::process::Command::new("kill")
            .args(["-TERM", "--", &groupe])
            .status();
        let fin = std::time::Instant::now() + std::time::Duration::from_secs(15);
        while matches!(enfant.try_wait(), Ok(None)) && std::time::Instant::now() < fin {
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        let _ = std::process::Command::new("kill")
            .args(["-KILL", "--", &groupe])
            .status();
        let _ = enfant.kill();
        let _ = enfant.wait();
        match verdict {
            Some(Ok(())) => println!("{version} : démarre"),
            Some(Err(l)) => ratees.push(format!("{version} : {l}")),
            None => ratees.push(format!("{version} : pas de verdict en 4 minutes")),
        }
    }
    assert!(ratees.is_empty(), "{ratees:#?}");
}

/// Deux versions de Mistly en même temps au jeu rapide (même dossier de jeu) : chacune charge son
/// Mistly Client et son pack depuis son dossier à part (`client::dossier_a_part`,
/// `-Dfabric.addMods`). Le test s'arrête dès que Fabric a listé les mods de chaque partie.
/// `MISTY_VERSIONS="1.21.11 26.4"` (par défaut). Lance de vrais jeux : à faire à la main.
#[tokio::test]
#[ignore]
async fn deux_versions_en_meme_temps() {
    use crate::minecraft::{client, java, optimisation};
    use std::io::{BufRead, BufReader};
    use std::process::Stdio;

    loc::initialiser();
    let versions = std::env::var("MISTY_VERSIONS").unwrap_or_else(|_| "1.21.11 26.4".into());
    client::actualiser().await.unwrap();
    let jeu = std::env::temp_dir().join("misty-deux-versions");
    let _ = std::fs::remove_dir_all(&jeu);
    std::fs::create_dir_all(jeu.join("mods")).unwrap();
    let mut parties = Vec::new();
    for version in versions.split_whitespace() {
        let dirs = McDirs::misty();
        let (prog, _) = compteur();
        let id = loaders::installer(&dirs, version, loaders::FABRIC, None, prog)
            .await
            .unwrap_or_else(|e| panic!("{version} : {e:#}"));
        let (prog, _) = compteur();
        let v = install::installer(&dirs, &id, prog).await.unwrap();
        let (_, majeure) = crate::minecraft::version::java_requis(&v.json);
        let (prog, _) = compteur();
        let _ = java::assurer(&dirs, java::composant_pour(majeure), majeure, &prog).await;
        // comme lancer_jeu au jeu rapide Fabric
        let a_part = client::dossier_a_part(version);
        let jar =
            std::fs::read(client::telecharger(version, loaders::FABRIC).await.unwrap()).unwrap();
        client::preparer(&a_part, version, loaders::FABRIC, true, Some(&jar), None);
        let pack = optimisation::telecharger(version, loaders::FABRIC)
            .await
            .unwrap();
        let pose = optimisation::preparer(&a_part, &jeu, true, Some(&pack), &[]);
        assert!(pose.bloques.is_empty());
        let options = launch::Options {
            joueur: launch::Joueur {
                pseudo: "Test".into(),
                uuid: account::uuid_hors_ligne("Test"),
                jeton: "0".into(),
                xuid: String::new(),
                type_compte: "legacy".into(),
            },
            ram_mo: 2048,
            dossier_jeu: jeu.clone(),
            fenetre: None,
            plein_ecran: false,
            serveur: None,
            mods_en_plus: Some(a_part.join("mods")),
            mods_ignores: Vec::new(),
        };
        let mut cmd = launch::preparer(&dirs, &v, &options).unwrap();
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut enfant = cmd.spawn().unwrap();
        let sortie = enfant.stdout.take().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for ligne in BufReader::new(sortie).lines().map_while(Result::ok) {
                if tx.send(ligne).is_err() {
                    break;
                }
            }
        });
        // la liste des mods (« Loading 12 mods: » puis une ligne par mod), ou l'erreur de Fabric
        let fin = std::time::Instant::now() + std::time::Duration::from_secs(120);
        let mut liste = String::new();
        let mut erreur = None;
        while std::time::Instant::now() < fin {
            match rx.recv_timeout(std::time::Duration::from_secs(5)) {
                Ok(l) if l.contains("Incompatible mods") || l.contains("Mod resolution failed") => {
                    erreur = Some(l);
                    break;
                }
                Ok(l) if l.contains("Loading") && l.contains("mods:") => liste.push_str(&l),
                // le message (log4j XML) se termine par « ]]> »
                Ok(l) if !liste.is_empty() => {
                    liste.push('\n');
                    liste.push_str(l.trim());
                    if l.contains("]]>") {
                        break;
                    }
                }
                Ok(_) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(_) => break,
            }
        }
        println!("== {version}\n{liste}");
        // la partie reste ouverte pendant que la suivante démarre
        parties.push((version.to_string(), enfant, liste, erreur));
    }
    for (_, enfant, _, _) in parties.iter_mut() {
        let _ = enfant.kill();
        let _ = enfant.wait();
    }
    for (version, _, liste, erreur) in &parties {
        assert!(erreur.is_none(), "{version} : {erreur:?}");
        let liste = liste.to_lowercase();
        assert!(liste.contains("sodium"), "{version} : pack absent\n{liste}");
        assert!(
            liste.contains("mistly") || liste.contains("misty"),
            "{version} : Mistly Client absent\n{liste}"
        );
        // aucune autre version de Minecraft dans la liste de celle-ci
        for (autre, _, _, _) in &parties {
            if autre != version {
                assert!(
                    !liste.contains(&format!("+{autre}"))
                        && !liste.contains(&format!("mc{autre} ")),
                    "{version} charge des mods de {autre}\n{liste}"
                );
            }
        }
    }
    let _ = std::fs::remove_dir_all(&jeu);
}

/// Pareil sur les anciens Forge (1.7.10, 1.8.9, 1.12.2) : Mistly Client et le pack de chaque
/// version passent par `--mods` depuis son dossier à part. Mistly Client est un tweaker Mixin : la
/// ligne « SpongePowered MIXIN Subsystem … Source=… » dit de quel jar il a été chargé. Le test
/// attend que FML ait compté les mods de chaque partie (« Forge Mod Loader has identified »).
/// `MISTY_VERSIONS="1.8.9 1.12.2"` (par défaut). Lance de vrais jeux : à faire à la main.
#[tokio::test]
#[ignore]
async fn deux_versions_forge_en_meme_temps() {
    use crate::minecraft::{client, java, optimisation};
    use std::io::{BufRead, BufReader};
    use std::process::Stdio;

    loc::initialiser();
    let versions = std::env::var("MISTY_VERSIONS").unwrap_or_else(|_| "1.8.9 1.12.2".into());
    client::actualiser().await.unwrap();
    let jeu = std::env::temp_dir().join("misty-deux-versions-forge");
    let _ = std::fs::remove_dir_all(&jeu);
    std::fs::create_dir_all(jeu.join("mods")).unwrap();
    let mut parties = Vec::new();
    for version in versions.split_whitespace() {
        let dirs = McDirs::misty();
        let (prog, _) = compteur();
        let id = loaders::installer(&dirs, version, loaders::FORGE, None, prog)
            .await
            .unwrap_or_else(|e| panic!("{version} : {e:#}"));
        let (prog, _) = compteur();
        let v = install::installer(&dirs, &id, prog).await.unwrap();
        let (_, majeure) = crate::minecraft::version::java_requis(&v.json);
        let (prog, _) = compteur();
        let _ = java::assurer(&dirs, java::composant_pour(majeure), majeure, &prog).await;
        // comme lancer_jeu au jeu rapide Forge d'une version de Mistly Client
        let a_part = client::dossier_a_part(version);
        let jar =
            std::fs::read(client::telecharger(version, loaders::FORGE).await.unwrap()).unwrap();
        client::preparer(&a_part, version, loaders::FORGE, true, Some(&jar), None);
        let pack = optimisation::telecharger(version, loaders::FORGE)
            .await
            .unwrap();
        let pose = optimisation::preparer(&a_part, &jeu, true, Some(&pack), &[]);
        assert!(pose.bloques.is_empty());
        let options = launch::Options {
            joueur: launch::Joueur {
                pseudo: "Test".into(),
                uuid: account::uuid_hors_ligne("Test"),
                jeton: "0".into(),
                xuid: String::new(),
                type_compte: "legacy".into(),
            },
            ram_mo: 2048,
            dossier_jeu: jeu.clone(),
            fenetre: None,
            plein_ecran: false,
            serveur: None,
            mods_en_plus: Some(a_part.join("mods")),
            mods_ignores: Vec::new(),
        };
        let mut cmd = launch::preparer(&dirs, &v, &options).unwrap();
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut enfant = cmd.spawn().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        // les deux sorties : FML écrit aussi ses erreurs sur stderr
        let sortie = enfant.stdout.take().unwrap();
        let tx_err = tx.clone();
        std::thread::spawn(move || {
            for ligne in BufReader::new(sortie).lines().map_while(Result::ok) {
                if tx.send(ligne).is_err() {
                    break;
                }
            }
        });
        let erreurs = enfant.stderr.take().unwrap();
        std::thread::spawn(move || {
            for ligne in BufReader::new(erreurs).lines().map_while(Result::ok) {
                if tx_err.send(ligne).is_err() {
                    break;
                }
            }
        });
        let fin = std::time::Instant::now() + std::time::Duration::from_secs(240);
        let (mut mixin, mut compte) = (None, None);
        let mut dernieres = std::collections::VecDeque::new();
        while std::time::Instant::now() < fin {
            let recu = rx.recv_timeout(std::time::Duration::from_secs(5));
            if let Ok(l) = &recu {
                dernieres.push_back(l.clone());
                if dernieres.len() > 25 {
                    dernieres.pop_front();
                }
            }
            match recu {
                Ok(l) if l.contains("SpongePowered MIXIN Subsystem") && mixin.is_none() => {
                    mixin = Some(l)
                }
                Ok(l) if l.contains("Forge Mod Loader has identified") => {
                    compte = Some(l);
                    break;
                }
                Ok(l) if l.contains("Exception in thread") => {
                    compte = Some(l);
                    break;
                }
                Ok(_) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(_) => break,
            }
        }
        println!("== {version}\n{mixin:?}\n{compte:?}");
        if compte.is_none() {
            println!("dernières lignes :\n{}", Vec::from(dernieres).join("\n"));
        }
        // la partie reste ouverte pendant que la suivante démarre
        parties.push((version.to_string(), enfant, mixin, compte));
    }
    for (_, enfant, _, _) in parties.iter_mut() {
        let _ = enfant.kill();
        let _ = enfant.wait();
    }
    for (version, _, mixin, compte) in &parties {
        let compte = compte.as_deref().unwrap_or_default();
        assert!(
            compte.contains("Forge Mod Loader has identified"),
            "{version} : FML n'a pas fini ({compte})"
        );
        // Mistly Client chargé depuis le dossier à part de cette version, pas d'un autre
        let source = mixin.as_deref().unwrap_or_default().replace('\\', "/");
        assert!(
            source.contains(&format!("jeu-rapide/{version}/mods/")),
            "{version} : Mistly Client pas chargé depuis son dossier ({source})"
        );
    }
    let _ = std::fs::remove_dir_all(&jeu);
}
