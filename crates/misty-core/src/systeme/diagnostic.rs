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
}
