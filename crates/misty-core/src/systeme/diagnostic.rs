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
//! Diagnostic d'un plantage : reconnaît les causes courantes dans la console de la partie
//! (mods incompatibles, mauvaise version de Java, mémoire…) pour les expliquer au joueur
//! sans qu'il ait à lire les logs. Une cause reconnue n'est pas envoyée par la télémétrie.

/// Cause reconnue d'un plantage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// Clé de traduction de l'explication (`Crash_…`).
    pub cle: &'static str,
    /// Lignes utiles de la console (mods en cause…), au plus quelques-unes.
    pub details: Vec<String>,
}

/// Lignes de détail gardées au plus.
const MAX_DETAILS: usize = 6;

fn contient(ligne: &str, motifs: &[&str]) -> bool {
    motifs.iter().any(|m| ligne.contains(m))
}

/// Ligne nettoyée pour l'affichage : sans le préfixe `[12:00:00] [main/ERROR]:` et coupée.
fn propre(ligne: &str) -> String {
    let mut t = ligne.trim();
    while let Some(reste) = t.strip_prefix('[') {
        match reste.find(']') {
            Some(i) => t = reste[i + 1..].trim_start_matches(':').trim(),
            None => break,
        }
    }
    let t = t.trim_start_matches(['-', '*', ' ', '\t']);
    if t.chars().count() > 160 {
        format!("{}…", t.chars().take(160).collect::<String>())
    } else {
        t.to_string()
    }
}

/// Les lignes qui suivent `debut` et décrivent le problème (liste de Fabric, de NeoForge…).
fn liste_apres(lignes: &[String], debut: usize, garder: impl Fn(&str) -> bool) -> Vec<String> {
    let mut details = Vec::new();
    for l in lignes.iter().skip(debut + 1).take(40) {
        if garder(l) {
            let p = propre(l);
            if !p.is_empty() && !details.contains(&p) {
                details.push(p);
            }
            if details.len() >= MAX_DETAILS {
                break;
            }
        }
    }
    details
}

/// Le fichier de mixins (donc le mod) qui n'a pas pu s'appliquer : `[xaero.mixins.json:…]` → `xaero.mixins.json`.
fn config_mixin(ligne: &str) -> Option<String> {
    let fin = ligne.find(".json")? + 5;
    let debut = ligne[..fin]
        .rfind(['[', ' ', '\'', '"', '('])
        .map(|i| i + 1)
        .unwrap_or(0);
    let nom = &ligne[debut..fin];
    (nom.len() > 5).then(|| nom.to_string())
}

/// Paquets du jeu, de Java et des loaders : jamais « le mod en cause ».
const PAQUETS_DU_JEU: [&str; 22] = [
    "net.minecraft.",
    "com.mojang.",
    "java.",
    "javax.",
    "jdk.",
    "sun.",
    "com.sun.",
    "net.fabricmc.",
    "org.quiltmc.",
    "net.neoforged.",
    "net.minecraftforge.",
    "cpw.mods.",
    "org.spongepowered.",
    "com.llamalad7.mixinextras.",
    "org.lwjgl.",
    "it.unimi.",
    "com.google.",
    "io.netty.",
    "org.apache.",
    "org.slf4j.",
    "kotlin.",
    "org.joml.",
];

/// Préfixes des méthodes ajoutées par un mixin : `handler$abc000$modid$nom`.
const MIXINS: [&str; 9] = [
    "handler",
    "redirect",
    "wrapOperation",
    "wrapMethod",
    "modify",
    "modifyExpressionValue",
    "modifyReturnValue",
    "localvar",
    "constant",
];

/// Le mod d'une ligne de pile `at knot//com.exemple.Classe.methode(…)` : son paquet, ou l'id du
/// mod dont un mixin a ajouté la méthode à une classe du jeu.
fn mod_de_la_ligne(ligne: &str) -> Option<String> {
    let t = ligne.trim().strip_prefix("at ")?;
    let t = t.rsplit_once("//").map_or(t, |(_, r)| r);
    let t = t.split('(').next()?;
    let (classe, methode) = t.rsplit_once('.')?;
    // un mixin dans une classe du jeu : l'id du mod est dans le nom de la méthode
    let parts: Vec<&str> = methode.split('$').collect();
    if parts.len() >= 4 && MIXINS.contains(&parts[0]) && !parts[2].is_empty() {
        return Some(parts[2].to_string());
    }
    if PAQUETS_DU_JEU.iter().any(|p| classe.starts_with(p)) {
        return None;
    }
    // le paquet, sans la classe ni les sous-paquets courants : `com.mr_toad.gpu_booster`
    let morceaux: Vec<&str> = classe.split('.').collect();
    let n = morceaux
        .iter()
        .position(|m| {
            m.chars().next().is_some_and(char::is_uppercase)
                || matches!(
                    *m,
                    "client" | "mixin" | "mixins" | "common" | "impl" | "api"
                )
        })
        .unwrap_or(morceaux.len())
        .clamp(1, 3);
    Some(morceaux[..n].join("."))
}

/// Le mod par lequel passe la dernière cause (`Caused by:`) du plantage, s'il y en a un.
fn mod_en_cause(lignes: &[String]) -> Option<String> {
    let debut = lignes.iter().position(|l| {
        contient(
            l,
            &[
                "Reported exception thrown",
                "---- Minecraft Crash Report ----",
                "Exception in thread \"main\"",
            ],
        )
    })?;
    let fin = lignes[debut..]
        .iter()
        .skip(1)
        .position(|l| l.contains("---- Minecraft Crash Report ----"))
        .map_or(lignes.len(), |i| debut + 1 + i);
    let zone = &lignes[debut..fin.min(debut + 200)];
    // la cause la plus profonde, sinon l'exception elle-même
    let cause = zone
        .iter()
        .rposition(|l| l.trim_start().starts_with("Caused by:"))
        .unwrap_or(0);
    let est_pile =
        |l: &String| l.trim_start().starts_with("at ") || l.trim_start().starts_with("...");
    zone[cause + 1..]
        .iter()
        // sans `Caused by:`, la pile suit le titre et le message de l'exception
        .skip_while(|l| !est_pile(l))
        .take_while(|l| l.trim_start().starts_with("at ") || l.trim_start().starts_with("..."))
        .take(25)
        .find_map(|l| mod_de_la_ligne(l))
}

/// La version de Minecraft que propose Fabric quand un mod en exige une autre :
/// « Replace 'Minecraft' (minecraft) 26.1 with version 26.1.2. » → `26.1.2`.
pub fn version_proposee(lignes: &[String]) -> Option<String> {
    lignes.iter().find_map(|l| {
        let reste = &l[l.find("Replace 'Minecraft' (minecraft)")?..];
        let apres = &reste[reste.find(" with version ")? + " with version ".len()..];
        let v: String = apres
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
            .collect();
        let v = v.trim_end_matches('.').to_string();
        (!v.is_empty() && v.chars().next().is_some_and(|c| c.is_ascii_digit())).then_some(v)
    })
}

/// Cherche une cause connue dans la console d'une partie plantée (lignes dans l'ordre).
pub fn analyser(lignes: &[String]) -> Option<Diagnostic> {
    let d = |cle, details| Some(Diagnostic { cle, details });
    // les causes les plus précises d'abord
    for (i, l) in lignes.iter().enumerate() {
        // Fabric : liste des mods incompatibles ou des dépendances manquantes
        if contient(
            l,
            &[
                "Incompatible mods found!",
                "Incompatible mod set!",
                "Mod resolution encountered an incompatible mod set",
            ],
        ) {
            let details = liste_apres(lignes, i, |s| {
                contient(
                    s,
                    &[
                        "Mod '",
                        "requires",
                        "is incompatible",
                        "Replace",
                        "Remove",
                        "Install",
                    ],
                )
            });
            // un mod prévu pour une autre version de Minecraft
            let version = details.iter().any(|s| {
                let s = s.to_lowercase();
                s.contains("of 'minecraft'")
                    || s.contains("of minecraft")
                    || s.contains("'minecraft'")
            });
            return d(
                if version {
                    "Crash_VersionIncompatible"
                } else {
                    "Crash_ModsIncompatibles"
                },
                details,
            );
        }
        if contient(
            l,
            &[
                "Found duplicate mods",
                "duplicate mods found",
                "Duplicate mods",
                "Found 2 mods with the same id",
            ],
        ) {
            return d(
                "Crash_ModsDoublons",
                liste_apres(lignes, i, |s| s.contains(".jar") || s.contains("Mod ID")),
            );
        }
        // NeoForge / Forge : dépendances manquantes ou version de Minecraft non prise en charge
        if contient(
            l,
            &[
                "Missing or unsupported mandatory dependencies",
                "Missing mandatory dependencies",
                "Mod loading has failed",
            ],
        ) {
            let details = liste_apres(lignes, i, |s| {
                contient(
                    s,
                    &[
                        "Mod ID:",
                        "Requested by:",
                        "Expected range:",
                        "Actual version:",
                        "requires",
                    ],
                )
            });
            let version = details
                .iter()
                .any(|s| s.contains("'minecraft'") || s.contains("Mod ID: 'minecraft'"));
            return d(
                if version {
                    "Crash_VersionIncompatible"
                } else {
                    "Crash_ModsIncompatibles"
                },
                details,
            );
        }
        if contient(
            l,
            &[
                "is not a valid mod file",
                "needs language provider",
                "mods.toml missing metadata",
                "File is not a valid mod",
            ],
        ) {
            return d("Crash_VersionIncompatible", vec![propre(l)]);
        }
        // Java trop ancien pour le jeu ou un mod
        if contient(
            l,
            &[
                "UnsupportedClassVersionError",
                "has been compiled by a more recent version of the Java Runtime",
            ],
        ) {
            return d("Crash_Java", vec![propre(l)]);
        }
        // trop de mémoire demandée (ou Java 32 bits)
        if contient(
            l,
            &[
                "Could not reserve enough space for",
                "Invalid maximum heap size",
                "Initial heap size set to a larger value",
            ],
        ) {
            return d("Crash_MemoireReservee", vec![]);
        }
        if contient(
            l,
            &[
                "java.lang.OutOfMemoryError",
                "OutOfMemoryError: Java heap space",
            ],
        ) {
            return d("Crash_Memoire", vec![]);
        }
        // un mod qui modifie le jeu (mixin) n'a pas pu s'appliquer : mod pas fait pour cette version
        if contient(
            l,
            &[
                "Mixin apply failed",
                "MixinApplyError",
                "InvalidInjectionException",
                "Mixin prepare failed",
                "MixinTransformerError",
            ],
        ) {
            let details = lignes[i..]
                .iter()
                .take(10)
                .find_map(|s| config_mixin(s))
                .into_iter()
                .collect();
            return d("Crash_Mixin", details);
        }
        // carte graphique / pilotes
        if contient(
            l,
            &[
                "GLFW error 65542",
                "GLFW error 65543",
                "WGL: The driver does not appear to support OpenGL",
                "Pixel format not accelerated",
                "No OpenGL context",
                "Failed to create the GLFW window",
                "OpenGL 3.2 or later is required",
            ],
        ) {
            return d("Crash_Pilotes", vec![propre(l)]);
        }
        // la carte graphique a cessé de répondre pendant la partie (Vulkan, pilote planté)
        if contient(
            l,
            &[
                "VK_ERROR_DEVICE_LOST",
                "GpuDeviceLossException",
                "DXGI_ERROR_DEVICE_REMOVED",
            ],
        ) {
            return d("Crash_GpuPerdue", vec![]);
        }
        if l.contains("EXCEPTION_ACCESS_VIOLATION") {
            let pilote = lignes[i..].iter().take(30).any(|s| {
                contient(
                    s,
                    &[
                        "atio6axx", "atioglxx", "nvoglv", "ig9icd", "ig7icd", "ig75icd", "ig8icd",
                        "amdxx",
                    ],
                )
            });
            if pilote {
                return d("Crash_Pilotes", vec![]);
            }
        }
    }
    // la cause du plantage passe par le code d'un mod : il est sûrement en cause
    if let Some(m) = mod_en_cause(lignes) {
        return d("Crash_ModFautif", vec![m]);
    }
    // classe ou méthode absente : le plus souvent un mod pour une autre version, ou une dépendance manquante
    for l in lignes {
        if contient(
            l,
            &[
                "java.lang.NoSuchMethodError",
                "java.lang.NoClassDefFoundError",
                "java.lang.NoSuchFieldError",
                "java.lang.ClassNotFoundException",
            ],
        ) {
            return d("Crash_ClasseManquante", vec![propre(l)]);
        }
    }
    None
}

/// Ce qui n'est pas un mod du profil : le jeu, Java, les loaders.
const PAS_DES_MODS: [&str; 8] = [
    "minecraft",
    "java",
    "fabricloader",
    "fabric-loader",
    "quilt_loader",
    "neoforge",
    "forge",
    "fml",
];

/// Les mods que nomme un diagnostic (id, paquet Java ou fichier de mixins), pour les retrouver
/// parmi les mods du profil et proposer de les désactiver ou d'en changer la version.
pub fn mods_cites(d: &Diagnostic) -> Vec<String> {
    let mut cites: Vec<String> = Vec::new();
    let mut ajouter = |c: &str| {
        let c = c.trim();
        if !c.is_empty()
            && !PAS_DES_MODS.contains(&c.to_lowercase().as_str())
            && !cites.iter().any(|x| x == c)
        {
            cites.push(c.to_string());
        }
    };
    for l in &d.details {
        // le mod en cause, ou son fichier de mixins : la ligne entière
        if matches!(d.cle, "Crash_ModFautif" | "Crash_Mixin") {
            ajouter(l);
            continue;
        }
        // Fabric : « Mod 'Sodium Extra' (sodium-extra) 0.5 requires … »
        for (i, _) in l.match_indices("' (") {
            if let Some(f) = l[i + 3..].find(')') {
                ajouter(&l[i + 3..i + 3 + f]);
            }
        }
        // NeoForge : « Mod ID: 'xaero', Requested by: 'autre' »
        for motif in ["Mod ID: '", "Requested by: '"] {
            for (i, _) in l.match_indices(motif) {
                let reste = &l[i + motif.len()..];
                if let Some(f) = reste.find('\'') {
                    ajouter(&reste[..f]);
                }
            }
        }
    }
    cites
}

/// Mistly Client a pu causer le plantage : partie Fabric ou NeoForge avec le mod.
pub fn conseiller_sans_misty(loader: &str, avec_misty: bool) -> bool {
    avec_misty
        && matches!(
            loader.to_lowercase().as_str(),
            "fabric" | "neoforge" | "quilt"
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(t: &str) -> Vec<String> {
        t.lines().map(str::to_string).collect()
    }

    #[test]
    fn fabric_mods_incompatibles() {
        let d = analyser(&l("[12:00:00] [main/ERROR]: Incompatible mods found!\n net.fabricmc.loader.impl.FormattedException: Some of your mods are incompatible\nA potential solution has been determined:\n\t - Install fabric-api, any version.\nMore details:\n\t - Mod 'Sodium Extra' (sodium-extra) 0.5 requires any version of fabric-api, which is missing!")).unwrap();
        assert_eq!(d.cle, "Crash_ModsIncompatibles");
        assert!(d
            .details
            .iter()
            .any(|s| s.starts_with("Mod 'Sodium Extra'")));
        assert!(d
            .details
            .iter()
            .any(|s| s == "Install fabric-api, any version."));
    }

    #[test]
    fn fabric_mauvaise_version() {
        let d = analyser(&l("Incompatible mods found!\n\t - Mod 'Iris' (iris) 1.7 requires version 1.21 of 'Minecraft' (minecraft), but only the wrong version is present: 1.20.1!")).unwrap();
        assert_eq!(d.cle, "Crash_VersionIncompatible");
    }

    #[test]
    fn neoforge_dependances() {
        let d = analyser(&l("Missing or unsupported mandatory dependencies:\n\tMod ID: 'geckolib', Requested by: 'mowziesmobs', Expected range: '[4.4,)', Actual version: '[MISSING]'")).unwrap();
        assert_eq!(d.cle, "Crash_ModsIncompatibles");
        assert_eq!(d.details.len(), 1);
    }

    #[test]
    fn java_memoire_mixin_pilotes() {
        assert_eq!(analyser(&l("Exception java.lang.UnsupportedClassVersionError: x has been compiled by a more recent version")).unwrap().cle, "Crash_Java");
        assert_eq!(analyser(&l("Error occurred during initialization of VM\nCould not reserve enough space for 8388608KB object heap")).unwrap().cle, "Crash_MemoireReservee");
        assert_eq!(
            analyser(&l("java.lang.OutOfMemoryError: Java heap space"))
                .unwrap()
                .cle,
            "Crash_Memoire"
        );
        let m = analyser(&l("org.spongepowered.asm.mixin.transformer.throwables.MixinTransformerError: An unexpected critical error\nCaused by: InvalidInjectionException: Critical injection failure in [xaerominimap.mixins.json:MixinGui] from mod xaerominimap")).unwrap();
        assert_eq!(m.cle, "Crash_Mixin");
        assert_eq!(m.details, vec!["xaerominimap.mixins.json".to_string()]);
        assert_eq!(
            analyser(&l(
                "GLFW error 65542: WGL: The driver does not appear to support OpenGL."
            ))
            .unwrap()
            .cle,
            "Crash_Pilotes"
        );
        assert_eq!(
            analyser(&l(
                "# EXCEPTION_ACCESS_VIOLATION (0xc0000005)\n# C  [atio6axx.dll+0x1234]"
            ))
            .unwrap()
            .cle,
            "Crash_Pilotes"
        );
    }

    #[test]
    fn carte_graphique_perdue() {
        let d = analyser(&l("[03:14:19] [Render thread/FATAL]: Reported exception thrown!\nnet.minecraft.ReportedException: Render Frame\n\tat knot//net.minecraft.client.Minecraft.runTick(Minecraft.java:1301)\nCaused by: com.mojang.renderpearl.api.device.GpuDeviceLossException: VK_ERROR_DEVICE_LOST: Failed to present image\n\tat knot//com.mojang.renderpearl.backend.vulkan.VulkanUtils.crashIfFailure(VulkanUtils.java:37)")).unwrap();
        assert_eq!(d.cle, "Crash_GpuPerdue");
    }

    #[test]
    fn mod_dans_la_cause() {
        // GPU Booster : sa classe est dans la cause
        let d = analyser(&l("[20:34:43] [Render thread/FATAL]: Reported exception thrown!\nnet.minecraft.class_148: Rendering entity in world\n\tat knot//net.minecraft.class_898.method_72976(class_898.java:180)\n\tat knot//net.minecraft.class_757.wrapMethod$eje000$sodium-extra$sodiumExtra$renderPaniniWorld(class_757.java:11001)\nCaused by: java.lang.ArrayIndexOutOfBoundsException: Index 36 out of bounds for length 32\n\tat knot//com.mr_toad.gpu_booster.client.rendering.RenderTypesCache.getOrCreateType(RenderTypesCache.java:44)\n\tat knot//net.minecraft.class_12249.handler$cdp000$gpu_booster$cachedOutline(class_12249.java:1413)\n\t... 12 more")).unwrap();
        assert_eq!(
            (d.cle, d.details[0].as_str()),
            ("Crash_ModFautif", "com.mr_toad.gpu_booster")
        );
        // un mixin dans une classe du jeu : l'id du mod
        let d = analyser(&l("---- Minecraft Crash Report ----\njava.lang.NullPointerException: x\n\tat knot//net.minecraft.class_1.handler$zza000$coolmod$tick(class_1.java:3)\n\tat knot//net.minecraft.class_2.run(class_2.java:9)")).unwrap();
        assert_eq!(d.details, vec!["coolmod".to_string()]);
        // que du jeu : rien à accuser
        assert!(analyser(&l("[12:53:52] [Render thread/FATAL]: Reported exception thrown!\nnet.minecraft.ReportedException: Render Frame\nCaused by: java.lang.NullPointerException: Block models not yet initialized\n\tat java.base/java.util.Objects.requireNonNull(Objects.java:246)\n\tat knot//net.minecraft.client.resources.model.ModelManager.getBlockStateModelSet(ModelManager.java:89)")).is_none());
    }

    #[test]
    fn mods_nommes() {
        let d = analyser(&l("[12:00:00] [main/ERROR]: Incompatible mods found!\nMore details:\n\t - Mod 'Sodium Extra' (sodium-extra) 0.5 requires any version of fabric-api, which is missing!\n\t - Mod 'Iris' (iris) 1.8 requires version 0.6 or later of 'minecraft', but only the wrong version is present: 1.20!")).unwrap();
        assert_eq!(mods_cites(&d), vec!["sodium-extra", "iris"]);
        let d = Diagnostic {
            cle: "Crash_ModFautif",
            details: vec!["com.mr_toad.gpu_booster".into()],
        };
        assert_eq!(mods_cites(&d), vec!["com.mr_toad.gpu_booster"]);
        let d = Diagnostic {
            cle: "Crash_ModsIncompatibles",
            details: vec![
                "Mod ID: 'minecraft', Requested by: 'create', Expected range: '[1.21]'".into(),
            ],
        };
        assert_eq!(mods_cites(&d), vec!["create"]);
    }

    #[test]
    fn inconnu() {
        assert!(analyser(&l(
            "java.lang.NullPointerException: x\n\tat net.minecraft.Foo"
        ))
        .is_none());
        assert_eq!(
            analyser(&l(
                "java.lang.NoSuchMethodError: 'void net.minecraft.Foo.bar()'"
            ))
            .unwrap()
            .cle,
            "Crash_ClasseManquante"
        );
    }

    #[test]
    fn conseil_misty() {
        assert!(conseiller_sans_misty("fabric", true));
        assert!(conseiller_sans_misty("NeoForge", true));
        assert!(!conseiller_sans_misty("vanilla", true));
        assert!(!conseiller_sans_misty("fabric", false));
    }

    #[test]
    fn version_proposee_par_fabric() {
        let lignes = l("A potential solution has been determined, this may resolve your problem:\n\t - Replace 'Minecraft' (minecraft) 26.1 with version 26.1.2.\nMore details:");
        assert_eq!(version_proposee(&lignes).as_deref(), Some("26.1.2"));
        assert_eq!(version_proposee(&l("Incompatible mods found!")), None);
    }
}
