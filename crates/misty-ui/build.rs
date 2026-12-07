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
// build.rs — compile l'interface Slint (ui/main.slint et tous les fichiers qu'il importe).

fn main() {
    // Curseurs personnalisés (main du studio de skin) : encore une fonction expérimentale de Slint.
    // Depuis Slint 1.19, la variable nomme les fonctions voulues (« 1 » est refusé).
    std::env::set_var("SLINT_ENABLE_EXPERIMENTAL_FEATURES", "custom-mouse-cursor");
    slint_build::compile("ui/main.slint").expect("compilation de l'interface Slint");
}
