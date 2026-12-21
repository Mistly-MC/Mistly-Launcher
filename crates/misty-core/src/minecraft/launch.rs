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
//! Construction de la ligne de commande Java qui lance Minecraft.

use super::install::{self, VersionInstallee};
use super::version::{self, regles_ok};
use super::McDirs;
use crate::{systeme::app_info, systeme::paths};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::process::{Child, Command};

/// Compte utilisé pour la partie.
pub struct Joueur {
    pub pseudo: String,
    pub uuid: String,
    pub jeton: String,
    pub xuid: String,
    /// "msa" (compte Microsoft) ou "legacy" (hors-ligne).
    pub type_compte: String,
}

pub struct Options {
    pub joueur: Joueur,
    pub ram_mo: u32,
    /// Dossier de jeu (mods, options, mondes…).
    pub dossier_jeu: PathBuf,
    /// Taille de la fenêtre du jeu (--width / --height), None : celle du jeu
    pub fenetre: Option<(u32, u32)>,
    /// Le jeu s'ouvre en plein écran (--fullscreen)
    pub plein_ecran: bool,
    /// Serveur à rejoindre dès l'ouverture du jeu ("hote" ou "hote:port", page Serveurs)
    pub serveur: Option<String>,
    /// Fabric : dossier de mods chargé en plus de `<dossier_jeu>/mods` (`-Dfabric.addMods`) : celui
    /// de Mistly Client et du pack d'optimisation au jeu rapide (`client::dossier_a_part`)
    pub mods_en_plus: Option<PathBuf>,
}

impl Options {
    /// Arguments de la fenêtre du jeu, ajoutés après ceux de la version.
    fn arguments_fenetre(&self) -> Vec<String> {
        if self.plein_ecran {
            return vec!["--fullscreen".into()];
        }
        match self.fenetre {
            Some((l, h)) if l > 0 && h > 0 => vec![
                "--width".into(),
                l.to_string(),
                "--height".into(),
                h.to_string(),
            ],
            _ => Vec::new(),
        }
    }
}

/// Arguments qui font rejoindre un serveur dès l'ouverture : « Quick Play » depuis la 1.20 (le
/// JSON de la version le mentionne), --server / --port avant.
fn arguments_serveur(json: &Value, serveur: &str) -> Vec<String> {
    let Some((hote, port)) = crate::social::serveurs::decouper(serveur) else {
        return Vec::new();
    };
    if json.to_string().contains("quickPlayMultiplayer") {
        return vec!["--quickPlayMultiplayer".into(), format!("{hote}:{port}")];
    }
    vec!["--server".into(), hote, "--port".into(), port.to_string()]
}

/// Prépare les natives et lance le jeu. Renvoie le processus Java, sa sortie branchée sur des
/// tubes (lus par la console : voir systeme::journal).
pub fn lancer(dirs: &McDirs, v: &VersionInstallee, options: &Options) -> anyhow::Result<Child> {
    use std::process::Stdio;
    crate::systeme::system_info::avant_processus();
    Ok(preparer(dirs, v, options)?
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .stdin(Stdio::null())
        .spawn()?)
}

/// Prépare les natives et construit la commande, sans la lancer.
pub fn preparer(dirs: &McDirs, v: &VersionInstallee, options: &Options) -> anyhow::Result<Command> {
    std::fs::create_dir_all(&options.dossier_jeu)?;

    let libs = version::bibliotheques(dirs, &v.json);
    let natives = dirs.natives(&v.id);
    install::extraire_natives(&libs, &natives)?;
    if v.map_to_resources {
        install::copier_resources(&v.game_assets, &options.dossier_jeu);
    }

    // Classpath : bibliothèques (sans doublons, la première l'emporte) puis le jar du jeu
    let mut vus = HashSet::new();
    let mut classpath: Vec<String> = Vec::new();
    for lib in libs.iter().filter(|l| !l.natif_seul) {
        if vus.insert(lib.cle.clone()) {
            classpath.push(lib.chemin.to_string_lossy().to_string());
        }
    }
    classpath.push(v.jar.to_string_lossy().to_string());

    let j = &options.joueur;
    let valeurs: HashMap<&str, String> = HashMap::from([
        ("auth_player_name", j.pseudo.clone()),
        ("version_name", v.id.clone()),
        (
            "game_directory",
            options.dossier_jeu.to_string_lossy().to_string(),
        ),
        ("assets_root", dirs.assets().to_string_lossy().to_string()),
        ("game_assets", v.game_assets.to_string_lossy().to_string()),
        ("assets_index_name", v.assets_index.clone()),
        ("auth_uuid", j.uuid.clone()),
        ("auth_access_token", j.jeton.clone()),
        ("auth_session", j.jeton.clone()),
        ("auth_xuid", j.xuid.clone()),
        ("clientid", String::new()),
        ("user_type", j.type_compte.clone()),
        ("user_properties", "{}".into()),
        (
            "version_type",
            v.json
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("release")
                .to_string(),
        ),
        ("natives_directory", natives.to_string_lossy().to_string()),
        ("launcher_name", "Mistly".into()),
        ("launcher_version", app_info::VERSION.into()),
        ("classpath", classpath.join(super::SEPARATEUR_CLASSPATH)),
        ("classpath_separator", super::SEPARATEUR_CLASSPATH.into()),
        (
            "library_directory",
            dirs.libraries().to_string_lossy().to_string(),
        ),
    ]);
    let remplacer = |texte: &str| -> String {
        let mut resultat = texte.to_string();
        // Plusieurs ${...} possibles dans le même argument ; on avance après chaque remplacement
        let mut pos = 0;
        while let Some(i) = resultat[pos..].find("${") {
            let debut = pos + i;
            let Some(fin) = resultat[debut..].find('}') else {
                break;
            };
            let cle = resultat[debut + 2..debut + fin].to_string();
            let valeur = valeurs.get(cle.as_str()).cloned().unwrap_or_default();
            resultat.replace_range(debut..debut + fin + 1, &valeur);
            pos = debut + valeur.len();
        }
        resultat
    };

    let mut args: Vec<String> = vec![
        format!("-Xmx{}M", options.ram_mo),
        "-XX:+UnlockExperimentalVMOptions".into(),
        "-XX:+UseG1GC".into(),
        "-XX:G1NewSizePercent=20".into(),
        "-XX:G1ReservePercent=20".into(),
        "-XX:MaxGCPauseMillis=50".into(),
        "-XX:G1HeapRegionSize=16M".into(),
        "-Dlog4j2.formatMsgNoLookups=true".into(),
        "-Dminecraft.launcher.brand=misty".into(),
        format!("-Dminecraft.launcher.version={}", app_info::VERSION),
        // Lu par Misty Client (le mod) pour trouver client.json : voir minecraft::client
        format!(
            "-Dmisty.launcher.dir={}",
            paths::data_dir().to_string_lossy()
        ),
    ];
    args.extend(protection_base64(version::java_requis(&v.json).1).map(String::from));
    if let Some(dossier) = &options.mods_en_plus {
        args.push(format!("-Dfabric.addMods={}", dossier.to_string_lossy()));
    }

    let arguments = v.json.get("arguments");
    match arguments
        .and_then(|a| a.get("jvm"))
        .and_then(Value::as_array)
    {
        Some(jvm) => args.extend(lire_arguments(jvm).iter().map(|a| remplacer(a))),
        None => {
            // Anciennes versions : arguments Java par défaut
            if cfg!(windows) {
                args.push("-XX:HeapDumpPath=MojangTricksIntelDriversForPerformance_javaw.exe_minecraft.exe.heapdump".into());
            }
            args.push(remplacer("-Djava.library.path=${natives_directory}"));
            args.push("-cp".into());
            args.push(remplacer("${classpath}"));
        }
    }
    if let Some((argument, chemin)) = &v.logging {
        args.push(argument.replace("${path}", &chemin.to_string_lossy()));
    }

    let classe = v
        .json
        .get("mainClass")
        .and_then(Value::as_str)
        .ok_or(crate::minecraft::InstallErreur::MainClassManquante)?;
    args.push(classe.to_string());

    match arguments
        .and_then(|a| a.get("game"))
        .and_then(Value::as_array)
    {
        Some(game) => args.extend(lire_arguments(game).iter().map(|a| remplacer(a))),
        None => {
            let ligne = v
                .json
                .get("minecraftArguments")
                .and_then(Value::as_str)
                .unwrap_or_default();
            args.extend(ligne.split_whitespace().map(remplacer));
        }
    }
    args.extend(options.arguments_fenetre());
    if let Some(serveur) = &options.serveur {
        args.extend(arguments_serveur(&v.json, serveur));
    }

    let mut commande = Command::new(&v.java);
    commande.args(&args).current_dir(&options.dossier_jeu);
    // Changer de compte en jeu (Mistly Client), depuis un compte Microsoft ou hors ligne
    if let Some(lien) = crate::auth::lien_jeu::valeur() {
        commande.env(crate::auth::lien_jeu::VARIABLE, lien);
    }
    super::sans_console(&mut commande);
    Ok(commande)
}

/// Java4Shell (CVE-2026-114938) : le décodeur Base64 accéléré de Java (instructions AVX-512) a une
/// faille qu'un serveur peut exploiter pendant un ping ou une connexion (exécution de code à
/// distance). On désactive ce décodeur accéléré, comme le recommande l'avis de sécurité, en attendant
/// un Java corrigé. L'option n'existe qu'à partir de Java 11 : Java 8 (anciennes versions du jeu),
/// qui n'a pas ce décodeur, refuserait de démarrer avec une option inconnue.
fn protection_base64(java_majeure: u32) -> Option<&'static str> {
    (java_majeure >= 11).then_some("-XX:-UseBASE64Intrinsics")
}

/// Arguments du JSON (texte simple, ou objet avec règles et valeur(s)).
fn lire_arguments(liste: &[Value]) -> Vec<String> {
    let mut resultat = Vec::new();
    for arg in liste {
        match arg {
            Value::String(s) => resultat.push(s.clone()),
            Value::Object(o) => {
                if !regles_ok(o.get("rules")) {
                    continue;
                }
                match o.get("value") {
                    Some(Value::String(s)) => resultat.push(s.clone()),
                    Some(Value::Array(a)) => {
                        resultat.extend(a.iter().filter_map(|v| v.as_str().map(str::to_string)))
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    resultat
}

#[cfg(test)]
mod tests {
    use super::{arguments_serveur, protection_base64};

    #[test]
    fn rejoindre_un_serveur() {
        let recente = serde_json::json!({ "arguments": { "game": [
            { "rules": [ { "action": "allow", "features": { "is_quick_play_multiplayer": true } } ],
              "value": [ "--quickPlayMultiplayer", "${quickPlayMultiplayer}" ] }
        ] } });
        assert_eq!(
            arguments_serveur(&recente, "Play.Ex.net"),
            ["--quickPlayMultiplayer", "play.ex.net:25565"]
        );
        let ancienne =
            serde_json::json!({ "minecraftArguments": "--username ${auth_player_name}" });
        assert_eq!(
            arguments_serveur(&ancienne, "ex.net:25570"),
            ["--server", "ex.net", "--port", "25570"]
        );
    }

    #[test]
    fn protection_base64_selon_java() {
        // Java 8 ne connaît pas l'option : elle l'empêcherait de démarrer
        assert_eq!(protection_base64(8), None);
        for java in [11, 16, 17, 21, 25] {
            assert_eq!(protection_base64(java), Some("-XX:-UseBASE64Intrinsics"));
        }
    }
}
