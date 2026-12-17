//! The redesigned menu's settings pages ("Redesign by WhyB"): the options
//! sorted into tabs, each changed in place with Left/Right or the mouse (a
//! slider, or a button for each of up to three choices), in French or
//! English. Drawn by `larp_gpu::overlay::menuview`. The mouse and keyboard
//! options and the keys have a tab each: an option is changed like a
//! setting, a key by Enter (or a click) and then the new key.
//! `LARP_MENU_CLASSIC=1` brings the text panel back for every page.
//!
//! A value being chosen is held in the menu's `edit` and written when the
//! cursor leaves the row, at Enter, at the mouse button's release, or when
//! the menu closes; Escape drops it.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use larp_game::settings::{Page, Setting, Target, When};
use larp_gpu::overlay::advisor::{self, Diagnosis};
use larp_gpu::overlay::menuview::{self, Hit, Info, MenuView, RowKind, RowView, Tab};

use super::super::{Opt, State, ours, ours_status};
use super::{
    BACK, COMPACT, CONFIRM, ControlRow, DOWN, GLASS, LANGUAGE, LEFT, NEXT_PAGE, PREV_PAGE, RIGHT, Rebind, UP,
    apply_control_choice, change, close, control_choice_count, control_choice_text, control_current_idx,
    control_row_view, control_rows, hidden, index, pick,
};
use crate::modules::gameinput::mnk;

/// After the settings' five tabs: the mouse and keyboard options, then the keys.
const OPTIONS: usize = 5;
const KEYS: usize = 6;
const COUNT: usize = 7;
const NAMES_EN: [&str; COUNT] = ["Display", "Upscaling", "World", "Effects", "Advanced", "Controls", "Keys"];
const NAMES_FR: [&str; COUNT] = ["Affichage", "Upscaling", "Monde", "Effets", "Avancé", "Commandes", "Touches"];

const UPSCALING: &[&str] = &[
    "upscaler", "upscaler_mode", "upscaler_sharpening", "upscaler_sharpener", "ray_reconstruction", "frame_generation",
    "frame_generator", "reflex", "frame_warp", "frame_warp_reach", "neural_rendering", "neural_rendering_scale",
    "scaling_mode", "taa",
];
const WORLD: &[&str] = &["draw_scale", "crowd_density", "traffic_density", "texture_detail", "rain_fix"];
const EFFECTS: &[&str] = &[
    "depth_of_field", "motion_blur", "motion_blur_limit", "motion_blur_scale", "vignette", "aim_vignette", "dark_edges",
    "heat_haze",
];

/// The menu's state beside the text panel's.
#[derive(Default)]
pub(super) struct Ui {
    tab: usize,
    cursor: [usize; COUNT],
    mouse_down: bool,
    /// The mouse button went down on a slider or a button and is still held.
    dragging: bool,
}

/// Whether the text panel is asked for in place of the redesigned menu.
pub(super) fn classic() -> bool {
    static CLASSIC: OnceLock<bool> = OnceLock::new();
    // The tests of the text panel's own workings drive that panel.
    *CLASSIC.get_or_init(|| cfg!(test) || matches!(std::env::var("LARP_MENU_CLASSIC").as_deref().map(str::trim), Ok("1")))
}

static FRENCH: AtomicBool = AtomicBool::new(true);
static SMALL: AtomicBool = AtomicBool::new(false);
/// See-through; not kept from one run to the next.
static SEE_THROUGH: AtomicBool = AtomicBool::new(false);

fn ui_file(s: &State) -> std::path::PathBuf {
    s.path.with_file_name("menu-ui.txt")
}

/// The language and the size as last left, read once.
fn load(s: &State) {
    load_from(&ui_file(s));
}

/// As [`load`], of the menu kept beside the settings' file: the cards over
/// the game have its language from the start.
pub(in crate::settings) fn load_beside(settings: &std::path::Path) {
    load_from(&settings.with_file_name("menu-ui.txt"));
}

fn load_from(file: &std::path::Path) {
    static LOADED: AtomicBool = AtomicBool::new(false);
    if LOADED.swap(true, Relaxed) {
        return;
    }
    if let Ok(text) = std::fs::read_to_string(file) {
        for line in text.lines() {
            match line.trim() {
                "lang=en" => FRENCH.store(false, Relaxed),
                "lang=fr" => FRENCH.store(true, Relaxed),
                "size=compact" => SMALL.store(true, Relaxed),
                "size=large" => SMALL.store(false, Relaxed),
                _ => {}
            }
        }
    }
    larp_gpu::overlay::set_french(FRENCH.load(Relaxed));
}

fn save_ui(s: &State) {
    let text = format!(
        "lang={}\nsize={}\n",
        if FRENCH.load(Relaxed) { "fr" } else { "en" },
        if SMALL.load(Relaxed) { "compact" } else { "large" }
    );
    // The menu works without the file: it only remembers the two choices.
    let _ = std::fs::write(ui_file(s), text);
}

fn tab_of(def: &Setting) -> usize {
    if def.page == Page::Untested {
        4
    } else if UPSCALING.contains(&def.key) {
        1
    } else if WORLD.contains(&def.key) {
        2
    } else if EFFECTS.contains(&def.key) {
        3
    } else {
        0
    }
}

/// The options of a settings tab, by index into the state's.
fn on_tab(s: &State, tab: usize) -> Vec<usize> {
    (0..s.opts.len())
        .filter(|&i| {
            let def = s.opts[i].def;
            !def.at_launch() && !def.ini_only() && tab_of(def) == tab
        })
        .collect()
}

/// The rows of a controls tab: the keys on theirs, the options and the reset on the other.
fn controls(tab: usize) -> Vec<ControlRow> {
    control_rows().into_iter().filter(|row| matches!(row, ControlRow::Bind(_)) == (tab == KEYS)).collect()
}

/// How many rows a tab holds.
fn count(s: &State, tab: usize) -> usize {
    if tab < OPTIONS { on_tab(s, tab).len() } else { controls(tab).len() }
}

fn go(s: &mut State, tab: usize) {
    s.menu.ui.tab = tab;
}

/// The menu opens: on the tab it was left on, or on the first that holds an
/// option if that one holds none.
pub(super) fn opened(s: &mut State) {
    let tab = s.menu.ui.tab;
    if tab < OPTIONS
        && on_tab(s, tab).is_empty()
        && let Some(first) = (0..OPTIONS).find(|&t| !on_tab(s, t).is_empty())
    {
        go(s, first);
    }
}

/// The choice an option shows: the file's, or Quality where a saved Native
/// cannot be used here.
fn current(opt: &Opt) -> usize {
    let at = index(opt.wanted);
    if hidden(opt.def, at) { index(opt.def.choices.iter().position(|c| c.text == "quality")) } else { at }
}

fn selected(s: &State) -> Option<usize> {
    let tab = s.menu.ui.tab;
    let list = on_tab(s, tab);
    list.get(s.menu.ui.cursor[tab].min(list.len().saturating_sub(1))).copied()
}

/// Writes the value being chosen, if one is.
pub(super) fn commit(s: &mut State) {
    let Some(e) = s.menu.edit.take() else { return };
    let tab = s.menu.ui.tab;
    if tab >= OPTIONS {
        let rows = controls(tab);
        if let Some(&row) = rows.get(s.menu.ui.cursor[tab].min(rows.len().saturating_sub(1))) {
            apply_control_choice(s, row, e);
        }
        return;
    }
    let Some(o) = selected(s) else { return };
    if !hidden(s.opts[o].def, e) {
        change(s, o, pick(e));
    }
}

/// One choice further (or back) on an option of the controls.
fn step_control(s: &mut State, row: ControlRow, forward: bool) {
    let n = control_choice_count(row);
    if n == 0 {
        return;
    }
    let from = s.menu.edit.unwrap_or_else(|| control_current_idx(row)).min(n - 1);
    s.menu.edit = Some(if forward { (from + 1).min(n - 1) } else { from.saturating_sub(1) });
}

/// Enter or a click on a row of the controls that has no choices: a key
/// listens for its new one, the reset resets.
fn press(s: &mut State, row: ControlRow) {
    let fr = FRENCH.load(Relaxed);
    match row {
        ControlRow::Bind(_) if !mnk::enabled() => {
            s.menu.note = Some(
                (if fr {
                    "Souris et clavier inactifs (vérifie Enabled=1 dans bindings.ini)."
                } else {
                    "Mouse & Keyboard inactive (check Enabled=1 or bindings.ini syntax)."
                })
                .to_owned(),
            );
        }
        ControlRow::Bind(i) => s.menu.rebind = Some(Rebind { control_idx: i, wait_release: true, ignored: Vec::new() }),
        ControlRow::ResetDefaults => {
            s.menu.note = Some(match (mnk::reset_defaults(), fr) {
                (Ok(_), true) => "Commandes remises par défaut.".to_owned(),
                (Ok(_), false) => "Controls reset to defaults.".to_owned(),
                (Err(e), true) => format!("Impossible de réinitialiser bindings.ini ({e})."),
                (Err(e), false) => format!("Could not reset bindings.ini ({e})."),
            });
        }
        _ => {}
    }
}

fn fixed_note(s: &mut State, o: usize) -> bool {
    let opt = &s.opts[o];
    let Some(var) = opt.def.env.filter(|_| opt.env.is_some()) else { return false };
    s.menu.note = Some(if FRENCH.load(Relaxed) {
        format!("Fixé par {var} dans l'environnement : non modifiable ici.")
    } else {
        format!("Fixed by {var} in the environment: not changed here.")
    });
    true
}

/// Shows the first-person view at the angle being chosen, before it is
/// written (`None`: back at the written one).
fn preview(s: &State, o: usize, chosen: Option<usize>) {
    let opt = &s.opts[o];
    if opt.def.target == Target::FirstPersonFov {
        ours(opt.def.target, chosen.map_or(opt.written(), |e| pick(e).map(|i| opt.def.choices[i].value)));
    }
}

/// One choice further (or back) on the option's slider, past those the menu
/// leaves out; the ends hold.
fn step(s: &mut State, o: usize, forward: bool) {
    if fixed_note(s, o) {
        return;
    }
    let opt = &s.opts[o];
    let def = opt.def;
    let n = def.choices.len() + 1;
    let from = s.menu.edit.unwrap_or_else(|| current(opt));
    let mut to = from;
    loop {
        let next = if forward { to + 1 } else { to.wrapping_sub(1) };
        if next >= n {
            to = from;
            break;
        }
        to = next;
        if !hidden(def, to) {
            break;
        }
    }
    s.menu.edit = Some(to);
    preview(s, o, Some(to));
}

/// The redesigned menu's share of the actions pressed.
pub(super) fn act(s: &mut State, act: u32) {
    let tab = s.menu.ui.tab;
    let n = count(s, tab);
    let at = s.menu.ui.cursor[tab].min(n.saturating_sub(1));
    s.menu.note = None;
    if act & LANGUAGE != 0 {
        larp_gpu::overlay::set_french(!FRENCH.fetch_xor(true, Relaxed));
        save_ui(s);
    } else if act & COMPACT != 0 {
        SMALL.fetch_xor(true, Relaxed);
        save_ui(s);
    } else if act & GLASS != 0 {
        SEE_THROUGH.fetch_xor(true, Relaxed);
    } else if act & (LEFT | RIGHT) != 0 {
        if tab < OPTIONS {
            if let Some(&o) = on_tab(s, tab).get(at) {
                step(s, o, act & RIGHT != 0);
            }
        } else if let Some(&row) = controls(tab).get(at) {
            step_control(s, row, act & RIGHT != 0);
        }
    } else if act & CONFIRM != 0 {
        if s.menu.edit.is_some() {
            commit(s);
        } else if tab >= OPTIONS
            && let Some(&row) = controls(tab).get(at)
        {
            press(s, row);
        }
    } else if act & BACK != 0 {
        if s.menu.edit.take().is_none() {
            close(s);
        } else if let Some(o) = selected(s).filter(|_| tab < OPTIONS) {
            preview(s, o, None);
        }
    } else if act & (UP | DOWN) != 0 {
        commit(s);
        if n > 0 {
            s.menu.ui.cursor[tab] = if act & UP != 0 { (at + n - 1) % n } else { (at + 1) % n };
        }
    } else if act & (PREV_PAGE | NEXT_PAGE) != 0 {
        commit(s);
        go(s, if act & NEXT_PAGE != 0 { (tab + 1) % COUNT } else { (tab + COUNT - 1) % COUNT });
    }
}

/// A click on a choice of a row: taken as the value being chosen, or, on a
/// key or a button, as Enter. Returns whether the button's hold drags a slider.
fn choose(s: &mut State, tab: usize, row: usize, choice: usize) -> bool {
    if row >= count(s, tab) {
        return false;
    }
    s.menu.ui.cursor[tab] = row;
    if tab >= OPTIONS {
        let control = controls(tab)[row];
        let n = control_choice_count(control);
        if n == 0 {
            press(s, control);
            return false;
        }
        if choice < n {
            s.menu.edit = Some(choice);
        }
        return true;
    }
    let o = on_tab(s, tab)[row];
    if !fixed_note(s, o) && !hidden(s.opts[o].def, choice) && choice <= s.opts[o].def.choices.len() {
        s.menu.edit = Some(choice);
        preview(s, o, Some(choice));
    }
    true
}

/// The mouse over the menu: where it is (each way from 0 to 1 across the
/// window, `None` outside it) and whether its left button is held. Returns
/// whether the menu is to be drawn again.
pub(super) fn pointer(s: &mut State, at: Option<(f32, f32)>, down: bool) -> bool {
    let pressed = down && !s.menu.ui.mouse_down;
    let released = !down && s.menu.ui.mouse_down;
    s.menu.ui.mouse_down = down;
    let hit = at.and_then(|(x, y)| menuview::hit(x, y));
    let tab = s.menu.ui.tab;
    if pressed {
        s.menu.note = None;
        match hit {
            Some(Hit::Tab(t)) if t < COUNT => {
                commit(s);
                go(s, t);
            }
            Some(Hit::Row(row)) if row < count(s, tab) => {
                commit(s);
                s.menu.ui.cursor[tab] = row;
            }
            Some(Hit::Choice(row, choice)) => {
                commit(s);
                s.menu.ui.dragging = choose(s, tab, row, choice);
            }
            Some(Hit::Language) => {
                larp_gpu::overlay::set_french(!FRENCH.fetch_xor(true, Relaxed));
                save_ui(s);
            }
            Some(Hit::Size) => {
                SMALL.fetch_xor(true, Relaxed);
                save_ui(s);
            }
            Some(Hit::Glass) => {
                SEE_THROUGH.fetch_xor(true, Relaxed);
            }
            _ => return false,
        }
        return true;
    }
    if s.menu.ui.dragging && down {
        if let Some(Hit::Choice(row, choice)) = hit
            && row == s.menu.ui.cursor[tab]
            && s.menu.edit != Some(choice)
        {
            choose(s, tab, row, choice);
            return true;
        }
        return false;
    }
    if s.menu.ui.dragging && released {
        s.menu.ui.dragging = false;
        commit(s);
        return true;
    }
    false
}

/// The mouse wheel over the menu: each notch turns the tab's list a page,
/// up towards its first, and the cursor goes to the page's first row.
/// Returns whether the menu is to be drawn again.
pub(super) fn wheel(s: &mut State, notches: i32) -> bool {
    let tab = s.menu.ui.tab;
    let n = count(s, tab);
    let per_page = menuview::visible(SMALL.load(Relaxed));
    if n <= per_page {
        return false;
    }
    let page = s.menu.ui.cursor[tab].min(n - 1) / per_page;
    let last = (n - 1) / per_page;
    let to = (page as i64 - i64::from(notches)).clamp(0, last as i64) as usize;
    if to == page {
        return false;
    }
    commit(s);
    s.menu.note = None;
    s.menu.ui.cursor[tab] = to * per_page;
    true
}

/// A choice's text in the menu's language.
fn word(text: &str, fr: bool) -> String {
    let (en, french) = match text {
        "default" => ("Default", "Défaut"),
        "off" => ("Off", "Désactivé"),
        "on" => ("On", "Activé"),
        "auto" => ("Auto", "Auto"),
        "always" => ("Always", "Toujours"),
        "launcher" => ("Launcher", "Launcher"),
        "low" => ("Low", "Bas"),
        "medium" => ("Medium", "Moyen"),
        "high" => ("High", "Élevé"),
        "ultra" => ("Ultra", "Ultra"),
        "borderless" => ("Borderless", "Sans bordure"),
        "windowed" => ("Windowed", "Fenêtré"),
        "native" => ("Native", "Natif"),
        "ultra quality" => ("Ultra quality", "Ultra qualité"),
        "quality" => ("Quality", "Qualité"),
        "balanced" => ("Balanced", "Équilibré"),
        "performance" => ("Performance", "Performance"),
        "ultra performance" => ("Ultra perf.", "Ultra perf."),
        "boost" => ("Boost", "Boost"),
        "full" => ("Full", "Complet"),
        "1 level down" => ("1 level down", "-1 niveau"),
        "2 levels down" => ("2 levels down", "-2 niveaux"),
        "dlss" => ("DLSS", "DLSS"),
        "fsr" => ("FSR", "FSR"),
        "xess" => ("XeSS", "XeSS"),
        "rcas" => ("RCAS", "RCAS"),
        "cas" => ("CAS", "CAS"),
        other => return other.to_owned(),
    };
    (if fr { french } else { en }).to_owned()
}

/// Every choice of an option as the menu shows it, the default first.
fn choices(def: &Setting, fr: bool) -> Vec<String> {
    let mut all = vec![word("default", fr)];
    all.extend(def.choices.iter().map(|c| {
        if matches!(def.target, Target::Upscaler) && c.text == "off" {
            (if fr { "Jeu (TAAU)" } else { "Game (TAAU)" }).to_owned()
        } else {
            word(c.text, fr)
        }
    }));
    all
}

/// An option's label and what it does, in French.
fn french(key: &str) -> Option<(&'static str, &'static str)> {
    Some(match key {
        "display_mode" => ("Mode fenêtre", "Sans bordure : remplit tout l'écran avec un Alt+Tab instantané. Fenêtré : fenêtre déplaçable. Alt+Entrée bascule en jeu."),
        "hdr" => ("HDR10", "Sortie HDR10. Le HDR de Windows doit être activé pour l'écran ; sinon retour automatique en SDR."),
        "hdr_peak_brightness" => ("Luminosité maximale HDR", "Hautes lumières les plus vives en HDR, en nits. À régler sur la luminosité maximale de ton écran. Valeur du jeu : 1000."),
        "hdr_black_level" => ("Niveau de noir HDR", "Profondeur des ombres en HDR. Plus bas = noirs plus profonds. Valeur du jeu : 50."),
        "hdr_brightness" => ("Luminosité HDR", "Luminosité générale de l'image en HDR. Les hautes lumières restent sous la luminosité maximale. Valeur du jeu : 50."),
        "hdr_paper_white" => ("Luminosité de l'interface HDR", "Luminosité de l'interface du jeu, de ses menus et des overlays F7 et F10 en HDR, en nits. Défaut : 150."),
        "perf_alerts" => ("Alertes de performances", "Auto : prévient seulement quand la mémoire ou la compilation des shaders fait chuter les fps (Ctrl+F11 la masque). Toujours : affiche en haut ce qui limite les fps."),
        "neural_rendering" => ("Neural Rendering (DLSS 5)", "Désactivé par défaut. Nécessite un upscaler et les runtimes téléchargés dans le launcher."),
        "neural_rendering_scale" => ("Résolution du Neural Rendering", "Résolution du modèle. Plus bas = moins de travail pour la carte graphique et moins de détails fins. La résolution d'affichage ne change pas."),
        "frame_warp" => ("Reflex 2 Frame Warp", "Expérimental. Décale l'image 3D selon ta visée. Carte RTX, nvngx_latewarp.dll et un upscaler requis. Seul ou avec la génération DLSS, pas avec FSR ou XeSS."),
        "frame_warp_reach" => ("Portée de Frame Warp", "Degrés dont Frame Warp peut tourner une image. Au-dessus de 1.9, les bords bavent davantage."),
        "rain_fix" => ("Correctif de pluie", "Défaut : suit le launcher. Activé ou désactivé : prend le dessus aussitôt. Les missions et les cinématiques gardent leur pluie."),
        "frame_rate" => ("Limite d'images par seconde", "Nombre d'images par seconde visé par le jeu. Une limite basse mais stable laisse plus de marge à la génération d'images."),
        "sync_interval" => ("Intervalle de synchro", "Rafraîchissements d'écran par image. N'agit sur les fps que si la limite d'images est à 0."),
        "gamma" => ("Gamma", "Gamma de l'image. La valeur du jeu est 15."),
        "first_person_fov" => ("Champ de vision (1re personne)", "Champ de vision horizontal de base en 16:9, de 70° à 120°. Le zoom fonctionne toujours. Défaut : la vue d'origine du jeu."),
        "panel_scale" => ("Taille de l'overlay F7", "Agrandit ou réduit l'overlay de performances F7 et son texte. Les grandes tailles sont réduites pour tenir à l'écran."),
        "first_person" => ("Vue à la première personne", "Active la caméra à la première personne (Ctrl+F7 en jeu)."),
        "upscaler" => ("Upscaler", "Ce qui agrandit l'image : NVIDIA DLSS, AMD FSR ou Intel XeSS, à la place de l'upscaler du jeu, qui rend aux deux tiers de la sortie."),
        "upscaler_mode" => ("Mode de l'upscaler", "Taille de rendu avant agrandissement : d'ultra performance (un tiers de la sortie) à natif. Plus bas = plus rapide et plus flou. Défaut : qualité en Series S, performance en Series X."),
        "upscaler_sharpening" => ("Netteté de l'upscaler", "Force du filtre de netteté appliqué après l'agrandissement."),
        "upscaler_sharpener" => ("Filtre de netteté DLSS", "Filtre de netteté utilisé avec DLSS : AMD RCAS (par défaut) ou AMD CAS."),
        "ray_reconstruction" => ("Ray Reconstruction", "Utilise DLSS pour débruiter les reflets et les ombres en ray tracing."),
        "frame_generation" => ("Génération d'images", "Images générées entre celles du jeu : une, deux ou trois pour chacune. Nécessite l'upscaling DLSS, FSR ou XeSS."),
        "frame_generator" => ("Générateur d'images", "Ce qui génère les images supplémentaires : NVIDIA DLSS, AMD FSR (2x sur toute carte) ou Intel XeSS."),
        "reflex" => ("NVIDIA Reflex", "Démarre chaque image du jeu le plus tard possible pour réduire la latence. Boost maintient aussi la carte à sa fréquence maximale."),
        "scaling_mode" => ("Échelle de rendu (du jeu)", "L'échelle de rendu propre au jeu, utilisée quand aucun upscaler ne la remplace."),
        "taa" => ("Anticrénelage temporel", "Niveau d'anticrénelage temporel du jeu."),
        "draw_scale" => ("Distance d'affichage", "Règle la distance de détail des objets et de l'herbe. En dessous de 100 %, réduit la charge processeur."),
        "crowd_density" => ("Densité des piétons", "Nombre de piétons générés par le jeu."),
        "traffic_density" => ("Densité du trafic", "Nombre de véhicules générés par le jeu."),
        "texture_detail" => ("Détail des textures", "Textures chargées un ou deux niveaux plus bas. Chaque niveau libère environ les trois quarts de la mémoire vidéo des textures proches."),
        "depth_of_field" => ("Profondeur de champ", "Expérimental. Désactivé : supprime le flou de profondeur, tout reste net."),
        "motion_blur" => ("Flou de mouvement", "Flou de mouvement de la caméra et des objets."),
        "motion_blur_limit" => ("Limite du flou de mouvement", "Longueur maximale du flou de mouvement."),
        "motion_blur_scale" => ("Intensité du flou de mouvement", "Multiplicateur de la force du flou de mouvement."),
        "vignette" => ("Vignettage", "Expérimental. Désactivé : supprime l'assombrissement des coins de l'image."),
        "aim_vignette" => ("Vignettage de visée et de vitesse", "Expérimental. Désactivé : supprime l'assombrissement et le changement d'exposition en visant ou à grande vitesse."),
        "dark_edges" => ("Bords d'écran sombres", "Expérimental, partiel. Désactivé : supprime les dégradés sombres sur les bords de l'écran."),
        "heat_haze" => ("Brume de chaleur", "Expérimental. Désactivé : supprime l'ondulation de chaleur en gardant le ciel et l'atmosphère."),
        "desired_fps" => ("Fréquence d'images souhaitée", "La fréquence d'images que le jeu cherche à tenir."),
        "directional_shadow_quality" => ("Qualité des ombres du soleil", "Qualité des ombres projetées par le soleil."),
        "global_illumination_quality" => ("Illumination globale", "Qualité de l'illumination globale."),
        "graphics_quality_preset" => ("Préréglage graphique", "Numéro du préréglage graphique du jeu ; aucun lecteur de cette valeur n'a été trouvé."),
        "lighting_quality" => ("Qualité de l'éclairage", "Qualité générale de l'éclairage."),
        "local_shadow_quality" => ("Qualité des ombres locales", "Qualité des ombres des lumières locales."),
        "mirror_quality" => ("Qualité des miroirs", "Qualité des reflets dans les miroirs."),
        "particle_quality" => ("Qualité des particules", "Qualité des effets de particules."),
        "reflection_quality" => ("Qualité des reflets", "Qualité des reflets."),
        "subsurface_scatter_quality" => ("Diffusion sous la surface", "Qualité de la diffusion de la lumière sous la peau et les matières translucides."),
        "tessellation" => ("Tessellation", "Niveau de tessellation."),
        "texture_quality" => ("Qualité des textures", "Réglage de qualité des textures du jeu ; aucun lecteur de cette valeur n'a été trouvé."),
        "volumetrics_quality" => ("Qualité des volumétriques", "Qualité du brouillard et de la lumière volumétrique."),
        "water_quality" => ("Qualité de l'eau", "Qualité du rendu de l'eau."),
        "async_compute_enabled" => ("Calcul asynchrone", "Calcul GPU asynchrone du jeu."),
        "alpha_transmission" => ("Lumière à travers les surfaces fines", "Qualité de la lumière traversant les surfaces fines."),
        "bvh_quality" => ("Qualité de la structure de ray tracing", "Qualité de la structure d'accélération du ray tracing."),
        "damage_models_enabled" => ("Modèles de dégâts", "Modèles de dégâts des véhicules et des objets."),
        "decal_quality" => ("Qualité des décalques", "Qualité des décalques (impacts, traces, marquages)."),
        "decoration_resolution_shift" => ("Décalage de résolution des décorations", "Réduction de résolution des textures de décoration."),
        "deepsurface_quality" => ("Qualité des surfaces profondes", "Qualité des surfaces profondes (boue, sable, neige)."),
        "directional_screen_space_shadow_quality" => ("Ombres du soleil en espace écran", "Qualité des ombres du soleil calculées en espace écran."),
        "fur_display_quality" => ("Qualité de la fourrure", "Qualité d'affichage de la fourrure."),
        "grass_lod" => ("Distance de détail de l'herbe", "Multiplicateur de la distance d'affichage de l'herbe."),
        "hair_gpu_memory_budget" => ("Budget mémoire des cheveux", "Mémoire vidéo allouée aux cheveux."),
        "hair_simulation_quality" => ("Simulation des cheveux", "Qualité de la simulation des cheveux."),
        "lod_scale" => ("Distance de détail des objets", "Multiplicateur de la distance à laquelle les objets gardent leur détail."),
        "tex_lod_scale_global" => ("Distance des textures, toutes", "Multiplicateur de distance de détail de toutes les textures."),
        "tex_lod_scale_mat_high" => ("Distance des textures, mat. élevés", "Distance de détail des textures des matériaux de priorité élevée."),
        "tex_lod_scale_mat_med" => ("Distance des textures, mat. moyens", "Distance de détail des textures des matériaux de priorité moyenne."),
        "tex_lod_scale_mat_low" => ("Distance des textures, mat. bas", "Distance de détail des textures des matériaux de priorité basse."),
        "tex_lod_scale_buildings" => ("Distance des textures, bâtiments", "Distance de détail des textures des bâtiments."),
        "tex_lod_scale_objects" => ("Distance des textures, objets", "Distance de détail des textures des objets."),
        "tex_lod_scale_hd" => ("Distance des textures, modèles HD", "Distance de détail des textures des modèles haute définition."),
        "tex_lod_scale_orphan_hd" => ("Distance des textures, HD isolés", "Distance de détail des textures des modèles HD isolés."),
        "tex_lod_scale_lod" => ("Distance des textures, lointain", "Distance de détail des textures des modèles lointains."),
        "tex_lod_scale_slod1" => ("Distance des textures, très loin 1", "Distance de détail des textures du premier niveau très lointain."),
        "tex_lod_scale_slod2" => ("Distance des textures, très loin 2", "Distance de détail des textures du deuxième niveau très lointain."),
        "tex_lod_scale_slod3" => ("Distance des textures, très loin 3", "Distance de détail des textures du troisième niveau très lointain."),
        "tex_lod_scale_slod4" => ("Distance des textures, très loin 4", "Distance de détail des textures du quatrième niveau très lointain."),
        "small_cull_threshold" => ("Taille d'élimination des petits objets", "Taille à l'écran sous laquelle les petits objets ne sont plus dessinés."),
        "max_tex_upgrades_per_frame" => ("Améliorations de textures par image", "Nombre maximal de textures affinées par image."),
        "texture_streaming_quality" => ("Qualité du chargement des textures", "Qualité du chargement progressif des textures."),
        "lens_flares_screen_res_div_exponent" => ("Résolution des reflets d'objectif", "Réduction de résolution des reflets d'objectif."),
        "ped_max_texture_quality" => ("Limite de textures des personnages", "Qualité maximale des textures des personnages."),
        "ped_prop_max_texture_quality" => ("Limite de textures des accessoires", "Qualité maximale des textures des accessoires des personnages."),
        "pom_quality" => ("Occlusion de parallaxe", "Qualité du relief par occlusion de parallaxe."),
        "rt_directional_shadows" => ("Ombres du soleil en ray tracing", "Ombres du soleil calculées en ray tracing."),
        "rt_local_shadows" => ("Ombres locales en ray tracing", "Ombres des lumières locales calculées en ray tracing."),
        "rt_lod_light_shadows" => ("Lumières lointaines en ray tracing", "Ombres des lumières lointaines calculées en ray tracing."),
        "rt_dynamic_shadows" => ("Ombres mobiles en ray tracing", "Ombres des objets en mouvement calculées en ray tracing."),
        "shadow_alpha_shadow_quality" => ("Ombres des surfaces ajourées", "Qualité des ombres des surfaces partiellement transparentes."),
        "shadow_alpha_tinted_shadows" => ("Ombres teintées", "Ombres colorées par les surfaces transparentes."),
        "shadow_grass_shadows" => ("Ombres de l'herbe", "Qualité des ombres de l'herbe."),
        "shadow_long_shadows" => ("Ombres longues", "Ombres allongées au lever et au coucher du soleil."),
        "shadow_particle_shadows" => ("Ombres des particules", "Ombres projetées par les particules."),
        "shadow_soft_shadows" => ("Ombres douces", "Qualité de l'adoucissement des ombres."),
        "sharpen_intensity" => ("Force de la netteté (avancé)", "Force du filtre de netteté du jeu."),
        "ssro_sample_count" => ("Échantillons en espace écran", "Nombre d'échantillons des effets en espace écran."),
        "transfer_queues_enabled" => ("Files de transfert", "Files de transfert GPU du jeu."),
        "tree_quality" => ("Qualité des arbres", "Qualité des arbres."),
        "tree_tessellation_enabled" => ("Tessellation des arbres", "Tessellation des troncs et des branches."),
        "imposter_quality" => ("Qualité des imposteurs", "Qualité des images qui remplacent les objets lointains."),
        "vehicle_lod_bias" => ("Biais de détail des véhicules", "Décale le niveau de détail des véhicules."),
        "vehicle_max_texture_quality" => ("Limite de textures des véhicules", "Qualité maximale des textures des véhicules."),
        "vehicle_hd_count" => ("Véhicules en haute définition", "Nombre de véhicules affichés simultanément avec leur modèle haute définition."),
        "volumetrics_lighting_quality" => ("Éclairage volumétrique", "Qualité de l'éclairage volumétrique."),
        "volumetrics_raymarch_resolution_unclamped" => ("Volumétriques en pleine résolution", "Calcule les volumétriques à pleine résolution."),
        "water_lighting_quality" => ("Éclairage de l'eau", "Qualité de l'éclairage de l'eau."),
        "water_reflection_res_x" => ("Largeur des reflets de l'eau", "Largeur de l'image des reflets de l'eau."),
        "water_reflection_res_y" => ("Hauteur des reflets de l'eau", "Hauteur de l'image des reflets de l'eau."),
        "water_reflection_ssr" => ("Reflets de l'eau en espace écran", "Reflets de l'eau calculés en espace écran."),
        "water_simulation_quality" => ("Simulation de l'eau", "Qualité de la simulation de l'eau."),
        "water_surface_wave_sim_quality" => ("Simulation des vagues", "Qualité de la simulation des vagues."),
        "water_tessellation_quality" => ("Tessellation de l'eau", "Qualité de la tessellation de la surface de l'eau."),
        "weapon_max_texture_quality" => ("Limite de textures des armes", "Qualité maximale des textures des armes."),
        "world_height_shadow_quality" => ("Ombres de la carte des hauteurs", "Qualité des ombres calculées depuis la carte des hauteurs."),
        "map_msaa" => ("Multi-échantillonnage de la carte", "Anticrénelage par multi-échantillonnage de la carte."),
        "vrs_enabled" => ("Ombrage à taux variable", "Ombrage à taux variable (VRS)."),
        "timecycle_quality" => ("Qualité du cycle jour-nuit", "Qualité du cycle jour-nuit."),
        "manual_mip_bias" => ("Biais de niveau des textures", "Décale le niveau de détail des textures : négatif = plus net, positif = plus flou."),
        _ => return None,
    })
}

fn label(def: &Setting, fr: bool) -> &'static str {
    if fr { french(def.key).map_or(def.label, |t| t.0) } else { def.label }
}

fn about(def: &Setting, fr: bool) -> &'static str {
    if fr { french(def.key).map_or(def.about, |t| t.1) } else { def.about }
}

/// A control's label and what it does, in the menu's language.
fn control_text(row: ControlRow, fr: bool) -> (String, String) {
    let (label, _, _, about) = control_row_view(row);
    if !fr {
        return (label.to_owned(), about.to_owned());
    }
    let (label, about): (&str, &str) = match row {
        ControlRow::AimSensitivity => ("Sensibilité de visée", "Sensibilité de la souris en visée. Les touches [ et ] l'ajustent en jeu."),
        ControlRow::StickSensitivity => ("Sensibilité du stick", "Vitesse de la souris quand elle remplace le stick droit (roue des armes, Alt)."),
        ControlRow::InvertY => ("Inverser l'axe vertical", "Inverse la visée verticale à la souris."),
        ControlRow::SprintMode => ("Mode de sprint", "Sprint automatique : tap (appuis répétés), holda (maintenu), click ou hold (clic du stick gauche)."),
        ControlRow::KeyboardDriving => ("Conduite au clavier", "W et S pour accélérer et freiner, Espace pour le frein à main, Q et E pour le lacet en avion. Ctrl+F5 bascule en jeu."),
        ControlRow::VehicleAutoCenter => ("Recentrage de la caméra en véhicule", "Caméra de poursuite : auto (après 1,5 s sans bouger la souris), off (jamais), on (comme le jeu). Ctrl+F8 change en jeu."),
        ControlRow::NativeActions => ("Actions PC ajoutées", "Molette pour les armes, H phares, G lancer rapide, X changer d'épaule, Ctrl plonger, clic droit pour viser en voiture."),
        ControlRow::WheelWeaponSwitch => ("Molette : changer d'arme", "La molette fait défiler les armes à pied et dans la roue des armes."),
        ControlRow::AutoPadLayout => ("Disposition manette automatique", "Adapte les touches à pied à la disposition de la manette. Désactive pour envoyer exactement les boutons que tu as réglés."),
        ControlRow::PromptStyle => ("Icônes des touches", "Style des icônes à l'écran : auto, keys (clavier), xbox ou playstation."),
        ControlRow::ResetDefaults => ("Tout remettre par défaut", "Restaure les réglages souris-clavier et toutes les touches par défaut (bindings.ini)."),
        ControlRow::Bind(i) => {
            let m = mnk::CONTROLS[i];
            let label = match m.key {
                "MoveUp" => "Avancer / Accélérer",
                "MoveDown" => "Reculer / Freiner",
                "MoveLeft" => "Aller à gauche",
                "MoveRight" => "Aller à droite",
                "Sprint" => "Sprint automatique (option)",
                "RT" => "Tirer",
                "LT" => "Viser",
                "A" => "Sprinter / Valider",
                "B" => "Recharger / Annuler",
                "X" => "Sauter / Corps à corps",
                "Y" => "Monter ou descendre du véhicule",
                "LB" => "Roue des armes",
                "RB" => "Se mettre à couvert / Tirer en voiture",
                "LS" => "S'accroupir / Klaxon",
                "RS" => "Regarder derrière",
                "Focus" => "Concentration / Spécial",
                "Menu" => "Pause",
                "View" => "Caméra / Carte",
                "DpadUp" => "Téléphone",
                "DpadDown" => "Croix : bas",
                "DpadLeft" => "Croix : gauche",
                "DpadRight" => "Interagir",
                "Handbrake" => "Frein à main",
                "AircraftYawLeft" => "Avion : lacet à gauche",
                "AircraftYawRight" => "Avion : lacet à droite",
                "Headlights" => "Phares",
                "QuickThrow" => "Lancer rapide / Détoner",
                "SwitchShoulder" => "Changer d'épaule",
                "Dive" => "Plonger",
                "VehicleAim" => "Viser en véhicule",
                "RightStickMouse" => "Souris comme stick droit",
                "LookUp" => "Stick droit : haut (mini-jeu)",
                "LookDown" => "Stick droit : bas (mini-jeu)",
                "LookLeft" => "Stick droit : gauche (mini-jeu)",
                "LookRight" => "Stick droit : droite (mini-jeu)",
                _ => m.label,
            };
            return (label.to_owned(), "Entrée ou un clic, puis la nouvelle touche ou un bouton de la souris. Suppr efface la touche, Échap annule.".to_owned());
        }
    };
    (label.to_owned(), about.to_owned())
}

/// What limits the frame rate now, in a few words (the text panel's
/// `Limiter:` row); empty before the first figures.
fn limiter(fr: bool) -> String {
    let gb = |bytes: u64| bytes as f64 / (1u64 << 30) as f64;
    let Some(now) = advisor::latest() else { return String::new() };
    if !fr {
        return match now {
            Diagnosis::Measuring => String::new(),
            _ => format!("Limited by: {}. ", now.short()),
        };
    }
    let what = match now {
        Diagnosis::Measuring => return String::new(),
        Diagnosis::VramFull { usage: Some(u), .. } => {
            format!("mémoire vidéo pleine ({:.1}/{:.1} Go)", gb(u.used), gb(u.budget))
        }
        Diagnosis::VramFull { usage: None, .. } => "mémoire vidéo pleine".to_owned(),
        Diagnosis::LowMemory { left, .. } => format!("mémoire presque pleine ({:.1} Go libres)", gb(left)),
        Diagnosis::CompilingShaders { left } => format!("compilation des shaders ({left})"),
        Diagnosis::FrameCap { cap } => format!("limite de {cap} fps"),
        Diagnosis::GpuBound { busy, .. } => format!("carte graphique ({busy:.0} %)"),
        Diagnosis::CpuBound { busy, .. } => format!("processeur (carte graphique à {busy:.0} %)"),
    };
    format!("Fps limités par : {what}. ")
}

/// The view around a tab's rows: the tabs, the heading and the hints.
#[allow(clippy::too_many_arguments)]
fn view(s: &State, fr: bool, compact: bool, tab: usize, rows: Vec<RowView>, at: usize, info: Info, hints: &[(&str, &str)]) -> MenuView {
    let per_page = menuview::visible(compact);
    let first = at / per_page * per_page;
    let names = if fr { NAMES_FR } else { NAMES_EN };
    MenuView {
        fr,
        compact,
        glass: SEE_THROUGH.load(Relaxed),
        subtitle: (if fr { "Réglages en jeu" } else { "In-game settings" }).to_owned(),
        tabs: (0..COUNT)
            .map(|t| Tab {
                text: names[t].to_owned(),
                changed: if t >= OPTIONS {
                    0
                } else {
                    on_tab(s, t).iter().filter(|&&o| s.opts[o].wanted.is_some()).count() as u32
                },
            })
            .collect(),
        tab,
        heading: names[tab].to_owned(),
        heading_note: if rows.is_empty() {
            String::new()
        } else {
            let note = format!("{}–{} / {}", first + 1, (first + per_page).min(rows.len()), rows.len());
            if tab == 4 { format!("{} · {note}", if fr { "Effet non confirmé" } else { "Effect unconfirmed" }) } else { note }
        },
        rows,
        selected: at,
        info,
        file_note: limiter(fr) + match (tab >= OPTIONS, fr) {
            (false, true) => "Chaque changement est écrit aussitôt dans settings.ini.",
            (false, false) => "Every change is written to settings.ini at once.",
            (true, true) => "Chaque changement est écrit aussitôt dans bindings.ini.",
            (true, false) => "Every change is written to bindings.ini at once.",
        },
        hints: hints.iter().map(|(cap, what)| ((*cap).to_owned(), (*what).to_owned())).collect(),
    }
}

/// Shows a controls tab: the options as sliders and buttons, the keys as key caps.
fn show_controls(s: &State, fr: bool, compact: bool, tab: usize) {
    let list = controls(tab);
    let at = s.menu.ui.cursor[tab].min(list.len().saturating_sub(1));
    let rows: Vec<RowView> = list
        .iter()
        .enumerate()
        .map(|(n, &row)| {
            let (label, _) = control_text(row, fr);
            let count = control_choice_count(row);
            let choices: Vec<String> = (0..count).map(|i| word(&control_choice_text(row, i), fr)).collect();
            let choice = s.menu.edit.filter(|_| n == at).unwrap_or_else(|| control_current_idx(row)).min(count.saturating_sub(1));
            let (kind, value) = match row {
                ControlRow::Bind(i) if s.menu.rebind.as_ref().is_some_and(|r| r.control_idx == i) => (
                    RowKind::Key { listening: true },
                    (if fr { "Appuie sur une touche…" } else { "Press a key…" }).to_owned(),
                ),
                ControlRow::Bind(i) => {
                    let bound = mnk::format_binding(mnk::CONTROLS[i].key);
                    (RowKind::Key { listening: false }, if bound.trim().is_empty() { "—".to_owned() } else { bound })
                }
                ControlRow::ResetDefaults => (RowKind::Button, (if fr { "Réinitialiser" } else { "Reset" }).to_owned()),
                _ => (RowKind::Choices, choices.get(choice).cloned().unwrap_or_default()),
            };
            RowView { kind, label, value, choices, at: choice, changed: true, fixed: false }
        })
        .collect();
    let info = list.get(at).map_or_else(Info::default, |&row| {
        let (label, about) = control_text(row, fr);
        let shown = &rows[at];
        let mut facts = Vec::new();
        match row {
            ControlRow::Bind(i) => {
                let m = mnk::CONTROLS[i];
                facts.push(((if fr { "Par défaut" } else { "Default" }).to_owned(), m.default_text.to_owned(), false));
                facts.push(((if fr { "Clé" } else { "Key" }).to_owned(), m.key.to_owned(), false));
            }
            ControlRow::ResetDefaults => {}
            _ => {
                let later = control_row_view(row).2 == "next start";
                facts.push((
                    (if fr { "Prise d'effet" } else { "Takes effect" }).to_owned(),
                    match (later, fr) {
                        (false, true) => "Immédiate",
                        (false, false) => "At once",
                        (true, true) => "Au prochain lancement",
                        (true, false) => "At the next start",
                    }
                    .to_owned(),
                    later,
                ));
            }
        }
        Info {
            label,
            value: shown.value.clone(),
            about,
            options_title: (if fr { "Options disponibles" } else { "Available options" }).to_owned(),
            options: shown.choices.iter().enumerate().map(|(i, text)| (text.clone(), i == shown.at)).collect(),
            facts,
            note: s.menu.note.clone().unwrap_or_default(),
        }
    });
    let hints: &[(&str, &str)] = match (tab == KEYS, fr) {
        (true, true) => &[("↑ ↓", "Naviguer"), ("Entrée", "Changer la touche"), ("Suppr", "Effacer"), ("Tab", "Catégorie"), ("F10", "Fermer")],
        (true, false) => &[("↑ ↓", "Navigate"), ("Enter", "Change the key"), ("Del", "Clear"), ("Tab", "Category"), ("F10", "Close")],
        (false, true) => &[("↑ ↓", "Naviguer"), ("← →", "Régler"), ("Entrée", "Valider"), ("Tab", "Catégorie"), ("L", "Langue"), ("C", "Compact"), ("F10", "Fermer")],
        (false, false) => &[("↑ ↓", "Navigate"), ("← →", "Adjust"), ("Enter", "Apply"), ("Tab", "Category"), ("L", "Language"), ("C", "Compact"), ("F10", "Close")],
    };
    menuview::show(view(s, fr, compact, tab, rows, at, info, hints));
}

/// Shows the tab the cursor is on.
pub(super) fn show(s: &State) {
    load(s);
    let fr = FRENCH.load(Relaxed);
    let compact = SMALL.load(Relaxed);
    let tab = s.menu.ui.tab.min(COUNT - 1);
    if tab >= OPTIONS {
        show_controls(s, fr, compact, tab);
        return;
    }
    let list = on_tab(s, tab);
    let at = s.menu.ui.cursor[tab].min(list.len().saturating_sub(1));
    // The choice a row shows, and whether the environment fixes it.
    let shown = |row: usize, o: usize| -> (usize, bool) {
        let opt = &s.opts[o];
        match &opt.env {
            Some((text, _)) => (index(opt.def.choices.iter().position(|c| c.text == text.as_str())), true),
            None => (s.menu.edit.filter(|_| row == at).unwrap_or_else(|| current(opt)), false),
        }
    };
    let rows: Vec<RowView> = list
        .iter()
        .enumerate()
        .map(|(row, &o)| {
            let opt = &s.opts[o];
            let all = choices(opt.def, fr);
            let (choice, fixed) = shown(row, o);
            let value = match &opt.env {
                Some((text, _)) if choice == 0 => text.clone(),
                _ => all[choice.min(all.len() - 1)].clone(),
            };
            RowView {
                kind: RowKind::Choices,
                label: label(opt.def, fr).to_owned(),
                value,
                choices: all,
                at: choice,
                changed: choice != 0,
                fixed,
            }
        })
        .collect();
    let info = list.get(at).map_or_else(Info::default, |&o| {
        let opt = &s.opts[o];
        let def = opt.def;
        let row = &rows[at];
        let when = opt.when(s.live);
        let pending = s.menu.edit.is_some_and(|e| e != current(opt));
        // Intel's generation is its own swap chain, taken at startup: with
        // it asked for or running, the generation's rows wait for a start.
        let xess = matches!(def.key, "frame_generation" | "frame_generator")
            && s.opts.iter().any(|o| o.def.key == "frame_generator" && (o.text(o.wanted) == "xess" || o.text(o.running) == "xess"));
        let mut facts = vec![(
            (if fr { "Prise d'effet" } else { "Takes effect" }).to_owned(),
            match (when, fr) {
                _ if xess && fr => "Au prochain lancement (XeSS)",
                _ if xess => "At the next start (XeSS)",
                (When::Now, true) => "Immédiate",
                (When::Now, false) => "At once",
                (When::Reset, true) => "Immédiate (réinit. du rendu)",
                (When::Reset, false) => "At once (renderer reset)",
                (When::Start(_), true) => "Au prochain lancement",
                (When::Start(_), false) => "At the next start",
            }
            .to_owned(),
            xess || matches!(when, When::Start(_)),
        )];
        let state = match (def.env.filter(|_| opt.env.is_some()), fr) {
            (Some(var), true) => (format!("Fixé par {var}"), true),
            (Some(var), false) => (format!("Fixed by {var}"), true),
            (None, true) if pending => ("Entrée pour valider".to_owned(), true),
            (None, false) if pending => ("Enter to apply".to_owned(), true),
            (None, true) if opt.wanted.is_some() => ("Modifié".to_owned(), false),
            (None, false) if opt.wanted.is_some() => ("Changed".to_owned(), false),
            (None, true) => ("Valeur du jeu".to_owned(), false),
            (None, false) => ("Game's value".to_owned(), false),
        };
        facts.push(((if fr { "État" } else { "State" }).to_owned(), state.0, state.1));
        if let Some(ours) = def.target.layer_default() {
            facts.push(((if fr { "Valeur par défaut" } else { "Default value" }).to_owned(), word(ours, fr), false));
        } else if def.target == Target::UpscalerScale {
            // Quality on Series S, performance on Series X.
            let ours = opt.number(f64::from(larp_gpu::dlss::default_scale(crate::console::current())));
            facts.push(((if fr { "Valeur par défaut" } else { "Default value" }).to_owned(), word(&ours, fr), false));
        } else if let Some(v) = opt.title {
            facts.push(((if fr { "Valeur du jeu" } else { "Game's own value" }).to_owned(), word(&opt.number(v), fr), false));
        }
        if opt.wanted != opt.running && matches!(when, When::Start(_)) && opt.env.is_none() {
            facts.push((
                (if fr { "Cette session" } else { "This run" }).to_owned(),
                opt.running.map_or_else(|| word("default", fr), |i| word(def.choices[i].text, fr)),
                false,
            ));
        }
        facts.push(((if fr { "Clé" } else { "Key" }).to_owned(), def.key.to_owned(), false));
        let note = match &s.menu.note {
            Some(note) => note.clone(),
            None if s.manager.is_none() && def.target.in_block() => (if fr {
                "Aucun point d'accroche pour cette version du jeu : ses réglages ne sont pas modifiés."
            } else {
                "No hooks for this build: the title's settings are not changed."
            })
            .to_owned(),
            None => ours_status(def),
        };
        Info {
            label: row.label.clone(),
            value: row.value.clone(),
            about: about(def, fr).to_owned(),
            options_title: (if fr { "Options disponibles" } else { "Available options" }).to_owned(),
            options: row
                .choices
                .iter()
                .enumerate()
                .filter(|(i, _)| !hidden(def, *i))
                .map(|(i, text)| (text.clone(), i == row.at))
                .collect(),
            facts,
            note,
        }
    });
    let hints: &[(&str, &str)] = if fr {
        &[("↑ ↓", "Naviguer"), ("← →", "Régler"), ("Entrée", "Valider"), ("Tab", "Catégorie"), ("L", "Langue"), ("C", "Compact"), ("F10", "Fermer")]
    } else {
        &[("↑ ↓", "Navigate"), ("← →", "Adjust"), ("Enter", "Apply"), ("Tab", "Category"), ("L", "Language"), ("C", "Compact"), ("F10", "Close")]
    };
    menuview::show(view(s, fr, compact, tab, rows, at, info, hints));
}
