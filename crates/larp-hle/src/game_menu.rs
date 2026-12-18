//! Welcome to Vice: the title's own Settings menu gets a Graphics tab (on
//! unless `VICTORY_GAME_MENU_TAB=0`), with texts of ours that the title's
//! text lookup finds like its own. Only in memory: no file of the title
//! changes.
//!
//! The console build keeps a Graphics tab's settings (19 to 21 definitions
//! marked with the tab's hash) but never adds the tab. Opening Settings
//! (`+0x23A5490`) calls the builder of the tabs (`+0x23A5590`) from one place;
//! that call goes to us, we run the builder and then add the Graphics tab
//! with the title's own `+0x23A5790`, as the builder does for each of its
//! tabs. The title then fills the tab by itself.
//!
//! The tab's title is a text of ours: the text lookup (`+0x37580D0`) calls the
//! search in one base (`+0x3758400`) from two places; those calls come to us
//! first, and a hash of ours gets a record of the title's own text class
//! (`{vtable 0x146501A20, UTF-8 text}`), whose methods are the title's.
//!
//! Grand Theft Auto VI 1.0.2.1 only: every place is checked byte for byte
//! before anything changes, and nothing changes where one differs.
//!
//! The tab and the layer's options (`crate::settings`, the F10 menu) are one:
//! - Most items are fields of the title's settings block that the layer may
//!   set too (`Target::Field`). The menu copies the block, so it shows what
//!   the layer wrote there; what the tab saves becomes the layer's choice, so
//!   the layer does not put its old one back.
//! - Some items stand for options of the layer's own ([`SETTINGS`]): texture
//!   quality is `texture_detail`, the upscaler's quality `upscaler_mode`,
//!   sharpening `upscaler_sharpening`, and the preset moves the first two
//!   together. The title builds each item of a page from a member of its
//!   settings and the place of the value in the menu's copy of them
//!   (`+0x23A1050`, called from one place); that call comes to us, and the
//!   item is shown with the layer's value.
//! - When an item puts a new value in place it tells the title
//!   (`+0x23A3420(&value)`, one call in each class of item); those calls come
//!   to us too, and what was chosen is done once the title saves its settings
//!   ("Salvar configurações?", yes: its `settings.xml` is written; no puts the
//!   values back and writes nothing).
//! - Items that the layer decides on this PC, or that nothing reads, are left
//!   out ([`LEFT_OUT`]).
//!
//! `VICTORY_GAME_MENU_TEXTS=0`: the tab without our texts.
//! `VICTORY_GAME_MENU_ASKED=1` (diagnostics): once Settings has been opened,
//! each text hash the title asks for is logged once, with whether that base
//! had it, to learn the hashes of the tab's labels.
//! `VICTORY_GAME_MENU_DUMP=1` (diagnostics): each item the title builds for a
//! page of Settings is logged: its words, and what the title built it from
//! (the member and its attributes, with addresses in the image as `+rva`).
//! `VICTORY_GAME_MENU_SHOWHASH=<file>` (diagnostics): the text hashes listed
//! in the file (hex, one or more per line), which no base has, are shown as
//! `#hash`, so a photo of the menu tells which hash names which item.
//!
//! Brought over from the VIctory engine's own `game_menu.rs`
//! (GPL-3.0-or-later, as this program).

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

use larp_game::settings::Kind;

mod key_icons;
mod ui_tree;
pub(crate) mod menu_mouse;
mod keys_tab;
pub(crate) use keys_tab::{focused_option as option_focused, focused_row as keys_row_focused, layout_changed as keys_layout_changed, options_changed};
mod mouse_items;
mod graphics_tabs;
pub(crate) use graphics_tabs::{Press as GraphicsPress, focused as graphics_row_focused, step as graphics_step};
pub(crate) use mouse_items::{from_block as mouse_from_block, wanted as mouse_items_wanted};

/// The call of the builder of the tabs, in opening Settings.
const TABS_CALL: usize = 0x23A_551C;
const TABS: usize = 0x23A_5590;
/// Adds one tab: `(menu, &id, lowercase name hash, title text hash, page hash)`.
const ADD_TAB: usize = 0x23A_5790;
/// The text lookup's two calls of the search in one base, and the search:
/// `(resources in the base, resources, hash) -> record or 0`.
const SEARCH_CALLS: [usize; 2] = [0x375_81FA, 0x375_8283];
const SEARCH: usize = 0x375_8400;
/// The title's text record class and its method [1] (puts the text in its
/// answer, at +0x18).
const RECORD_VTABLE: usize = 0x650_1A20;
const RECORD_TEXT: usize = 0x375_6770;
/// The one call that builds an item of a page of Settings from a member of the
/// settings, and the builder: `(&{3 words the title copies}) -> item or 0`.
const ITEM_CALL: usize = 0x239_DFFF;
const ITEM: usize = 0x23A_1050;
/// The calls by which an item of each class (a list, levels, a bar, a switch)
/// tells the title, in its method [11], that it put a new value in place, and
/// the function: `(&value)`.
const CHANGED_CALLS: [usize; 4] = [0x23A_43F2, 0x23A_3402, 0x23A_3CD6, 0x23A_39A2];
const CHANGED: usize = 0x23A_3420;
/// How far past the image's base an address still counts as the image's.
const IMAGE_LEN: usize = 0xB00_0000;
/// Both functions start `push r15; push r14; push r12; push rsi; push rdi;
/// push rbp; push rbx`.
const PROLOGUE: [u8; 10] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53];

/// The title's hashes of the tab: id, lowercase name, and the page kind
/// the title's ordinary tabs use.
const GRAPHICS: u32 = joaat(b"Graphics");
const GRAPHICS_NAME: u32 = joaat(b"graphics");
const DEFAULT_PAGE: u32 = joaat(b"default");
/// Ours: the hash of the tab's title text.
const GRAPHICS_TITLE: u32 = joaat(b"wtv_menu_graphics");

/// What an item of [`SETTINGS`] is to the layer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Does {
    /// Levels from 0 (low) to [`TOP_TEXTURES`]: `texture_detail` drops the
    /// levels of texture above the one chosen.
    Textures,
    /// The upscaler's quality, 0 (native) to 4 (ultra performance):
    /// `upscaler_mode`, the render size ([`SCALES`]).
    Scale,
    /// The sharpening, from two items: whether, and how strong
    /// (`upscaler_sharpening`; the title's own never runs with an upscaler).
    SharpOn,
    SharpStrength,
    /// The graphics preset: 0 none, 1 low to 4 ultra (a bar, made to step
    /// by one up to [`PRESET_MOST`]); moves textures and the render size.
    Preset,
}

/// The title's types of a value (at +0x1C of its member's record): levels
/// (an `i32`), a number (`f32`), a switch (one byte), a whole number (an
/// `i32`: the upscaler's quality).
const LEVEL: u8 = 0x0E;
const INT: u8 = 0x06;
const FLOAT: u8 = 0x07;
const BOOL: u8 = 0x00;
/// The highest level of the textures (Ultra: none dropped).
const TOP_TEXTURES: f32 = 3.0;

/// An item of the Graphics tab that stands for an option of the layer's: its
/// member's name and record (`+rva`; the hash of the name at +0x18, the type
/// at +0x1C), what it is, and its name in the log.
struct Setting {
    name: &'static [u8],
    record: usize,
    kind: u8,
    does: Does,
    shown: &'static str,
}

const SETTINGS: [Setting; 5] = [
    Setting { name: b"textureQuality", record: 0x6C3_6F6B, kind: LEVEL, does: Does::Textures, shown: "Qualidade das texturas" },
    Setting { name: b"sharpenEnabled", record: 0x6C3_7FAC, kind: BOOL, does: Does::SharpOn, shown: "Nitidez" },
    Setting { name: b"sharpenIntensity", record: 0x6C3_7FD8, kind: FLOAT, does: Does::SharpStrength, shown: "Intensidade da nitidez" },
    Setting { name: b"fsrQuality", record: 0x6C3_6CED, kind: INT, does: Does::Scale, shown: "Qualidade do upscaler" },
    Setting { name: b"graphicsQualityPreset", record: 0x6C3_6D50, kind: FLOAT, does: Does::Preset, shown: "Predefinição gráfica" },
];
const N: usize = SETTINGS.len();
const SHARP_ON: usize = 1;
const SHARP_STRENGTH: usize = 2;
const PRESET: usize = 4;

/// The layer's options behind [`SETTINGS`].
const TEXTURE_DETAIL: &str = "texture_detail";
const UPSCALER_MODE: &str = "upscaler_mode";
const SHARPENING: &str = "upscaler_sharpening";
const UPSCALER: &str = "upscaler";
/// The render size by the place chosen in the upscaler's quality: native,
/// quality, balanced, performance, ultra performance.
const SCALES: [f64; 5] = [1.0, 2.0 / 3.0, 0.58, 0.5, 1.0 / 3.0];
/// The layer's own render size when none is chosen (performance).
const SCALE_DEFAULT: f64 = 0.5;
/// The preset's levels, 1 (low) to 4 (ultra): the texture levels dropped and
/// the render size.
const PRESET_LEVELS: [(f64, f64); 4] = [(2.0, 0.5), (1.0, 0.58), (0.0, 2.0 / 3.0), (0.0, 1.0)];
/// What else each level of the preset sets (13/12, Welcome to Vice): the
/// title's own graphics settings, by the layer's options, from low to ultra.
/// The title keeps no table of presets (its preset field has no reader, and
/// its defaults are one table): these steps are ours. Left out: what may
/// stop the title or that nothing reads (the frame rates, the queues, the
/// ray tracing, the texture quality without a reader).
const PRESET_MORE: [(&str, [f64; 4]); 19] = [
    ("directional_shadow_quality", [0.0, 1.0, 2.0, 3.0]),
    ("local_shadow_quality", [0.0, 1.0, 2.0, 3.0]),
    ("shadow_soft_shadows", [0.0, 1.0, 2.0, 3.0]),
    ("shadow_grass_shadows", [0.0, 1.0, 2.0, 3.0]),
    ("reflection_quality", [0.0, 1.0, 2.0, 3.0]),
    ("mirror_quality", [0.0, 1.0, 2.0, 3.0]),
    ("volumetrics_quality", [0.0, 1.0, 2.0, 3.0]),
    ("volumetrics_lighting_quality", [0.0, 1.0, 2.0, 3.0]),
    ("particle_quality", [0.0, 1.0, 2.0, 3.0]),
    ("water_quality", [0.0, 1.0, 2.0, 3.0]),
    ("tree_quality", [0.0, 1.0, 2.0, 3.0]),
    ("decal_quality", [0.0, 1.0, 2.0, 3.0]),
    ("pom_quality", [0.0, 1.0, 2.0, 3.0]),
    ("grass_lod", [0.5, 0.75, 1.0, 1.5]),
    ("lod_scale", [0.75, 1.0, 1.0, 1.5]),
    ("ssro_sample_count", [1.0, 2.0, 2.0, 4.0]),
    ("water_reflection_res_x", [256.0, 512.0, 1024.0, 2048.0]),
    ("water_reflection_res_y", [128.0, 256.0, 512.0, 1024.0]),
    ("water_reflection_ssr", [0.0, 1.0, 1.0, 1.0]),
];

/// The place in [`SCALES`] nearest a render size.
fn scale_place(scale: f64) -> usize {
    (0..SCALES.len()).min_by(|&a, &b| (SCALES[a] - scale).abs().total_cmp(&(SCALES[b] - scale).abs())).unwrap_or(3)
}

/// What the layer has now for an item of [`SETTINGS`], as the item counts it
/// (none: the preset, which shows the title's own value).
fn layer_now(does: Does) -> Option<f32> {
    let now = crate::settings::option_now;
    Some(match does {
        Does::Textures => now(TEXTURE_DETAIL).unwrap_or(0.0) as f32,
        // (What was chosen, though it waits for the next start.)
        Does::Scale => scale_place(crate::settings::option_chosen(UPSCALER_MODE).unwrap_or(SCALE_DEFAULT)) as f32,
        Does::SharpOn | Does::SharpStrength => now(SHARPENING).unwrap_or(0.0) as f32,
        Does::Preset => return None,
    })
}

/// What the layer's `now` is shown as, by an item whose value the title has
/// as `was`.
fn shown_as(does: Does, now: f32, was: f32) -> f32 {
    match does {
        Does::Textures => (TOP_TEXTURES - now).clamp(0.0, TOP_TEXTURES),
        Does::Scale | Does::Preset => now,
        Does::SharpOn => f32::from(u8::from(now > 0.0)),
        Does::SharpStrength if now > 0.0 => now,
        Does::SharpStrength => was,
    }
}

/// The layer's options a value chosen sets, and to what (the sharpening is
/// done from its two items together, [`sharpening`]).
fn taken_as(does: Does, chosen: f32) -> Vec<(&'static str, f64)> {
    match does {
        Does::Textures => vec![(TEXTURE_DETAIL, f64::from(TOP_TEXTURES - chosen.round()).clamp(0.0, 2.0))],
        Does::Scale => vec![(UPSCALER_MODE, SCALES[chosen.round().clamp(0.0, 4.0) as usize])],
        Does::Preset => match chosen.round() as i32 {
            level @ 1..=4 => {
                let at = level as usize - 1;
                let (drop, scale) = PRESET_LEVELS[at];
                let mut all = vec![(TEXTURE_DETAIL, drop), (UPSCALER_MODE, scale)];
                all.extend(PRESET_MORE.iter().map(|&(key, steps)| (key, steps[at])));
                all
            }
            _ => Vec::new(),
        },
        Does::SharpOn | Does::SharpStrength => Vec::new(),
    }
}

/// The fields of the title's settings block a level of the preset sets: the
/// option, the field's place and kind, and the value (the steps of
/// [`PRESET_MORE`]; none for "none").
fn preset_fields(chosen: f32) -> Vec<(&'static str, usize, Kind, f64)> {
    taken_as(Does::Preset, chosen)
        .into_iter()
        .filter_map(|(key, to)| {
            let def = larp_game::settings::SETTINGS.iter().find(|s| s.key == key)?;
            match def.target {
                larp_game::settings::Target::Field { at, kind } => Some((key, at, kind, to)),
                _ => None,
            }
        })
        .collect()
}

/// The sharpening from its two items: whether, and how strong, to the
/// layer's steps of 0.1.
fn sharpening(on: Option<f32>, strength: Option<f32>) -> f64 {
    let to = if on.is_some_and(|v| v != 0.0) { f64::from(strength.unwrap_or(0.0)) } else { 0.0 };
    ((to * 10.0).round() / 10.0).clamp(0.0, 1.0)
}

/// The upscaler the layer runs, by name.
fn upscaler_name() -> &'static str {
    match crate::settings::option_now(UPSCALER).map(|v| v.round() as i32) {
        Some(1) => "DLSS",
        Some(3) => "DittoSR",
        Some(_) => "FSR",
        None if larp_gpu::card_is_nvidia() => "DLSS",
        None => "FSR",
    }
}

/// Texts that name the upscaler the layer runs, by hash: the quality's name
/// and description, the preset's description, the sharpening's.
fn upscaler_text(hash: u32) -> Option<String> {
    const HASHES: [u32; 4] = [0x0B25_DFCF, 0xDA15_102A, 0x07BA_EF5D, 0xD822_7D6B];
    if !HASHES.contains(&hash) {
        return None;
    }
    let u = upscaler_name();
    let native = match u {
        "DLSS" => "DLAA",
        "FSR" => "FSR nativo",
        _ => "Nativo",
    };
    // (The upscaler's quality waits for the next start: changed while the
    // title runs, the remade renderer could stop it.)
    let when = "Muda ao reabrir o jogo.";
    Some(match hash {
        0x0B25_DFCF => format!("Qualidade do {u}"),
        0xDA15_102A => format!(
            "Tamanho em que o jogo desenha antes do {u} aumentar a imagem. 1 {native}: 100%. 2 Qualidade: 67%. 3 Equilibrado: 58%. 4 Desempenho: 50%. 5 Ultra desempenho: 33%. Os maiores usam mais memória de vídeo. {when}"
        ),
        0x07BA_EF5D => format!(
            "Muda juntas as texturas, a qualidade do {u}, as sombras, os reflexos, a água, a vegetação e as distâncias. 0 Personalizada: como estão. 1 Baixa. 2 Média. 3 Alta. 4 Ultra. A qualidade do {u}, as sombras, os reflexos e a luz volumétrica mudam ao reabrir o jogo; o resto vale na hora."
        ),
        _ => format!("Quanto o {u} realça a imagem depois de aumentá-la. Vale na hora."),
    })
}

/// Our texts: hash and UTF-8 text, for the title's lifetime. The tab's title,
/// and the texts the title asks for in the tab but has in no base: group
/// titles, the fourth and fifth levels, and each item's name and description
/// (which setting each item is came from the setting's record the item
/// points to). Generated from `aba_graficos/textos_pt.tsv` by `gerar_textos.py`.
const TEXTS: &[(u32, &std::ffi::CStr)] = &[
    (GRAPHICS_TITLE, c"Gráficos"),
    // The descriptions of the title's mouse items (`mouse_items`), which the title has in no base.
    (0x4075_6049, c"A sensibilidade da velocidade horizontal da ~b~câmera~b~ ao mover o ~b~mouse~b~ para olhar ao redor.~n~~n~5 é o normal, 10 é o dobro e 20 é quatro vezes mais rápido."),
    (0x0A18_1927, c"A sensibilidade da velocidade vertical da ~b~câmera~b~ ao mover o ~b~mouse~b~ para olhar ao redor.~n~~n~5 é o normal, 10 é o dobro e 20 é quatro vezes mais rápido."),
    (0xCD5E_3071, c"A sensibilidade da velocidade horizontal da ~b~câmera~b~ ao mover o ~b~mouse~b~ enquanto mira uma arma.~n~~n~5 é o normal, 10 é o dobro e 20 é quatro vezes mais rápido."),
    (0x156C_B7A1, c"A sensibilidade da velocidade vertical da ~b~câmera~b~ ao mover o ~b~mouse~b~ enquanto mira uma arma.~n~~n~5 é o normal, 10 é o dobro e 20 é quatro vezes mais rápido."),
    // generated: start
    (0x28A4_3C76, c"Saída de vídeo"),
    (0xE195_934B, c"Avançado"),
    (0x9A46_CDB1, c"Qualidade"),
    (0x50A5_E9C8, c"Ultra"),
    (0xC750_6FEE, c"Máxima"),
    (0xFF7F_05DE, c"Placa de vídeo"),
    (0xD562_56B3, c"Qual placa de vídeo desenha o jogo."),
    (0x51B0_58B3, c"Monitor"),
    (0x18EC_72D6, c"Em qual monitor o jogo aparece."),
    (0x4399_8925, c"Buffer triplo"),
    (0xD06F_3E3C, c"Usa três imagens em fila: menos travadas com a sincronização vertical, um pouco mais de atraso."),
    (0xFB0E_70C2, c"Sincronização vertical"),
    (0x690E_11F7, c"Prende os quadros ao monitor para evitar cortes na imagem. 1 Desligada. 2 Ligada: cada quadro espera uma atualização da tela. 3 Metade: espera duas. Pode aumentar o atraso. Não age com a geração de quadros. Vale na hora."),
    (0x6896_DE76, c"Luz ambiente"),
    (0x0651_DD7E, c"Qualidade da luz indireta que preenche as sombras."),
    (0x19C1_AD65, c"Filtragem anisotrópica"),
    (0xBC82_3AD0, c"Deixa as texturas vistas de lado mais nítidas. 1 Como o jogo. 2 2x. 3 4x. 4 8x. 5 16x. Muda ao reabrir o jogo."),
    (0x1861_E5A6, c"Limite de quadros"),
    (0xD933_1A9F, c"O máximo de quadros por segundo que o jogo tenta manter."),
    (0x8916_3EB1, c"Sombras do sol"),
    (0x713D_C7EB, c"Resolução das sombras do sol e da lua."),
    (0x0B25_DFCF, c"Qualidade do FSR"),
    (0xDA15_102A, c"1 Nativo: 100%, sem FSR. 2 FSR nativo: 100% com FSR. 3 Qualidade: 67%. 4 Equilibrado: 58%. 5 Desempenho: 50%. Os dois de 100% usam mais memória de vídeo. Muda ao reabrir o jogo."),
    (0x588B_587F, c"Iluminação global"),
    (0x1C34_418E, c"Qualidade da luz que rebate nas superfícies."),
    (0x727F_C65C, c"Predefinição gráfica"),
    (0x07BA_EF5D, c"Muda juntas as texturas, a qualidade do FSR e a filtragem anisotrópica. 0 Personalizada: como estão. 1 Baixa. 2 Média. 3 Alta. 4 Ultra. Muda ao reabrir o jogo."),
    (0x3E8C_994E, c"Qualidade do cabelo"),
    (0x5C7B_B3E9, c"Detalhe do cabelo dos personagens."),
    (0x3FD4_5547, c"Qualidade da iluminação"),
    (0x4C71_6B1D, c"Detalhe das luzes da cena."),
    (0x82CB_A269, c"Sombras das luzes locais"),
    (0x2FE9_195E, c"Qualidade das sombras de postes, faróis e lâmpadas."),
    (0xB96B_DA6D, c"Qualidade dos espelhos"),
    (0x104A_C344, c"Detalhe do que aparece em espelhos e retrovisores."),
    (0x544B_440F, c"Qualidade das partículas"),
    (0x965F_44B5, c"Detalhe de fumaça, fogo, faíscas e poeira."),
    (0xCD67_6AF6, c"Qualidade dos reflexos"),
    (0xE8F5_471E, c"Detalhe dos reflexos em vidros, poças e carros."),
    (0xFA0F_3DB5, c"Luz na pele"),
    (0x4E4C_6A04, c"Qualidade da luz que atravessa a pele e materiais parecidos, como cera e folhas."),
    (0x949A_6D1E, c"Suavização temporal (TAA)"),
    (0x9016_BDB5, c"Suaviza as bordas usando os quadros anteriores."),
    (0x0F98_6BB4, c"Tesselação"),
    (0x9E79_B35C, c"Relevo extra em superfícies próximas."),
    (0x78F7_6ACC, c"Qualidade das texturas"),
    (0xF3AD_0F6F, c"Detalhe das texturas. Mais alto usa mais memória de vídeo. Vale na hora."),
    (0x893E_9ED3, c"Qualidade dos volumétricos"),
    (0x3591_E44E, c"Detalhe da névoa, das nuvens e dos feixes de luz."),
    (0xC43D_3B9F, c"Qualidade da água"),
    (0x0026_E7F8, c"Detalhe da superfície da água."),
    (0xD1CC_B6DE, c"Computação assíncrona"),
    (0x133D_DF31, c"Deixa a placa fazer cálculos em paralelo com o desenho. Pode ajudar ou atrapalhar."),
    (0x21EA_1218, c"Luz através de superfícies finas"),
    (0x328D_C9F4, c"Estrutura do RT"),
    (0xCB87_DFF1, c"Detalhe da estrutura que os efeitos de traçado de raios (RT) usam para achar os objetos."),
    (0x29CB_2E71, c"Modelos de dano"),
    (0xA16C_8C72, c"Amassados e estragos visíveis nos veículos e objetos."),
    (0xC527_C1E7, c"Qualidade das marcas"),
    (0xDBB5_0DA8, c"Detalhe de marcas de tiro, pneus, sangue e sujeira."),
    (0x32AC_BB73, c"Chão que afunda"),
    (0x0406_AE28, c"Qualidade da neve, da lama e da areia que se deformam com passos e pneus."),
    (0x053F_8E3B, c"Sombras de contato do sol"),
    (0x64B6_7320, c"Sombras finas calculadas na tela, perto dos objetos."),
    (0x1E97_CF85, c"Nitidez do FSR"),
    (0xF45E_FB84, c"Quanto o FSR realça a imagem depois de aumentá-la."),
    (0x79FB_2767, c"Qualidade dos pelos"),
    (0xBED6_0833, c"Detalhe dos pelos de animais e de roupas peludas."),
    (0x2AA5_ADDA, c"Distância da grama"),
    (0xEE79_4B6C, c"Até onde a grama é desenhada com detalhe."),
    (0xF77D_32F9, c"Memória do cabelo"),
    (0x75F8_0ED6, c"Quanta memória de vídeo o cabelo dos personagens pode usar."),
    (0x8DF8_8222, c"Simulação do cabelo"),
    (0x4CAD_0ABE, c"Movimento do cabelo dos personagens."),
    (0xB95F_C799, c"Distância de detalhe"),
    (0x3A79_F82A, c"Até onde os objetos mantêm o detalhe. Mais alto pesa no processador e na placa."),
    (0xD6CE_6581, c"Desfoque de movimento"),
    (0xBE0D_49F4, c"Borra a imagem nos movimentos rápidos."),
    (0x4D02_1B51, c"Luz das partículas"),
    (0x17FF_61DF, c"Qualidade da luz em fumaça, poeira e faíscas."),
    (0x601B_87D8, c"Relevo das superfícies"),
    (0x58C6_A7B7, c"Dá profundidade a chão, paredes e pedras sem mais polígonos (paralaxe)."),
    (0x1501_C237, c"Sombras do sol por RT"),
    (0x24E6_FD43, c"Sombras das luzes locais por RT"),
    (0x7EB7_28DD, c"Sombras das luzes distantes por RT"),
    (0x8EF0_E277, c"Sombras dinâmicas por RT"),
    (0x0BF6_1C5C, c"Escala de resolução do jogo"),
    (0xC463_1129, c"Tamanho em que o próprio jogo desenha. Com DLSS ou FSR ligado, vale a qualidade deles no lugar desta."),
    (0x75C7_0485, c"Ajuste desconhecido"),
    (0xD196_8C6C, c"O jogo não traz o nome deste ajuste; ainda não sabemos o que ele muda."),
    (0xE0B5_F504, c"Sombras de recortes"),
    (0xAA79_3D00, c"Qualidade das sombras de folhas, grades e outros recortes."),
    (0xE79C_3F8F, c"Sombras coloridas"),
    (0x9D5C_3548, c"Vidros coloridos e transparências tingem a sombra."),
    (0x2282_ABF1, c"Sombras da grama"),
    (0xAF06_FC15, c"A grama projeta sombra."),
    (0xE0FD_16F8, c"Sombras longas"),
    (0x29C3_9892, c"Sombras compridas de manhã e no fim da tarde."),
    (0x6834_D987, c"Sombras das partículas"),
    (0x41F7_2F8C, c"Fumaça e poeira projetam sombra."),
    (0x73C2_58A0, c"Sombras suaves"),
    (0xB520_3DB4, c"Bordas mais suaves nas sombras."),
    (0x9FC8_6F40, c"Intensidade da nitidez"),
    (0xD822_7D6B, c"Quanto a imagem é realçada."),
    (0x9C47_EA42, c"Qualidade do terreno"),
    (0x6ABA_C474, c"Detalhe do chão e do relevo."),
    (0x0A00_2F12, c"Sombras do terreno"),
    (0xDB35_8169, c"Qualidade das sombras do relevo."),
    (0xBA2B_2657, c"Qualidade das árvores"),
    (0xFFEB_863E, c"Detalhe das árvores e da vegetação."),
    (0xA178_3CB0, c"Tesselação das árvores"),
    (0x2468_2E0B, c"Relevo extra nos troncos e galhos."),
    (0x479C_9364, c"Detalhe dos veículos"),
    (0x4CC0_BC67, c"Até onde os veículos mantêm o detalhe."),
    (0xAADB_87CF, c"Luz volumétrica"),
    (0x0612_7053, c"Qualidade dos feixes de luz na névoa e na poeira."),
    (0x8A44_6CC3, c"Precisão dos volumétricos"),
    (0xD683_24F2, c"Quantos passos a névoa e as nuvens usam no cálculo."),
    (0xDAF1_5DE8, c"Volumétricos em resolução cheia"),
    (0x7BE6_9FCF, c"Calcula a névoa e as nuvens sem limitar a resolução. Pesado."),
    (0x0BD3_A384, c"Luz da água"),
    (0x70A9_F115, c"Qualidade da luz e do brilho sobre a água."),
    (0x5E40_2366, c"Reflexos da água pela tela"),
    (0xD517_62C0, c"A água reflete o que está visível na tela."),
    (0x24CB_1F6C, c"Qualidade dos reflexos da água"),
    (0x4D14_A412, c"Detalhe do que a água reflete."),
    (0x3DF5_6743, c"Refração da água"),
    (0xCF76_9761, c"Como a água distorce o que está embaixo dela."),
    (0xD5C4_A187, c"Simulação da água"),
    (0xA7F0_9A54, c"Ondas e movimento da água."),
    (0x4B91_C0F1, c"Ondas da água"),
    (0x0E57_FD01, c"Qualidade da simulação das ondas na superfície da água."),
    (0xCA83_AA05, c"Tesselação da água"),
    (0x8956_DA84, c"Relevo extra nas ondas."),
    (0xAC7D_CA88, c"Sombras do relevo distante"),
    (0x7444_526C, c"Sombras de prédios e morros vistos de longe."),
    (0x9781_55A1, c"Suavização do mapa (MSAA)"),
    (0x8D01_BF56, c"Suaviza as bordas no mapa."),
    // generated: end
];

/// The title's hash of a name (Jenkins one-at-a-time).
pub(crate) const fn joaat(name: &[u8]) -> u32 {
    let mut h: u32 = 0;
    let mut i = 0;
    while i < name.len() {
        h = h.wrapping_add(name[i] as u32);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
        i += 1;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

static BASE: AtomicUsize = AtomicUsize::new(0);
/// Our text records `{vtable, text}`, by hash; they never move.
static RECORDS: OnceLock<Vec<(u32, Box<[usize; 2]>)>> = OnceLock::new();
/// Records made as the title runs (texts that name the upscaler, `#hash`),
/// by text; never freed: the title keeps what the search gives it.
static MADE: Mutex<Option<HashMap<String, usize>>> = Mutex::new(None);
static OPENED: AtomicBool = AtomicBool::new(false);
/// The keyboard tab is in place (`keys_tab`).
static KEYS_TAB: AtomicBool = AtomicBool::new(false);
/// Welcome to Vice (16/12): the two Graphics tabs in our sections
/// (`graphics_tabs`; `WTV_GRAPHICS_TABS=0` leaves the one tab as before).
static GRAPHICS_TABS: AtomicBool = AtomicBool::new(false);

/// Whether the two Graphics tabs are in place.
fn graphics_tabs_on() -> bool {
    GRAPHICS_TABS.load(Ordering::Acquire)
}
/// The layer does the values of [`SETTINGS`] (all calls in place).
static VALUES: AtomicBool = AtomicBool::new(false);
/// `VICTORY_GAME_MENU_DUMP`.
static DUMP: AtomicBool = AtomicBool::new(false);
static ASKED: AtomicBool = AtomicBool::new(false);
static ASKED_SEEN: Mutex<Option<HashSet<(u32, bool)>>> = Mutex::new(None);
/// At most this many hashes logged by `VICTORY_GAME_MENU_ASKED`.
const ASKED_MAX: usize = 4000;
/// Items logged by `VICTORY_GAME_MENU_DUMP`, and at most this many.
static DUMPED: AtomicUsize = AtomicUsize::new(0);
const DUMP_MAX: usize = 3000;
/// `VICTORY_GAME_MENU_SHOWHASH`: the hashes to show.
static SHOWN: OnceLock<HashSet<u32>> = OnceLock::new();

/// Settings as last opened: the menu, where each value of [`SETTINGS`] is in
/// the menu's copy, the value each was shown with and the one chosen, the
/// fields the layer also sets that were chosen (the option and the value),
/// and when the title's settings were last saved.
struct Open {
    menu: usize,
    at: Vec<(usize, usize)>,
    shown: [Option<f32>; N],
    chosen: [Option<f32>; N],
    fields: Vec<(&'static str, f64)>,
    saved: Option<std::time::SystemTime>,
}
static OPEN: Mutex<Open> =
    Mutex::new(Open { menu: 0, at: Vec::new(), shown: [None; N], chosen: [None; N], fields: Vec::new(), saved: None });

/// In the menu (`+0x23A5490` opens it): the copy of the settings it changes,
/// and the copy of them as they were when it opened, of this many bytes
/// ("no" puts the second back in the first, `+0x23A7180`). The title asks
/// "Salvar configurações?" if the first differs from the title's settings
/// ([`title_settings`]) when Settings is left. The bytes are the block the
/// layer's fields are counted in.
const WORKING: usize = 0x10;
const BEFORE: usize = 0x708;
const SETTINGS_BYTES: usize = 0x6F8;
/// The thread that waits for the title to save what was chosen.
static WAITER: std::sync::Once = std::sync::Once::new();
/// Changes told, logged at most this many.
static TOLD: AtomicUsize = AtomicUsize::new(0);
const TOLD_MAX: usize = 400;
/// The title's settings: `[[this] + 8]`, whose method 9 gives them (as
/// `+0x23A5490` asks before it copies them).
const SETTINGS_MANAGER: usize = 0xAAD_3CE0;

fn open_settings() -> std::sync::MutexGuard<'static, Open> {
    OPEN.lock().unwrap_or_else(|e| e.into_inner())
}

fn on(key: &str) -> bool {
    std::env::var_os(key).is_some_and(|v| v == "1")
}

/// Changes the title's code at `base` for the Graphics tab, unless asked not
/// to. Called once the image is mapped, before any of its code runs.
pub(crate) fn start(base: usize) {
    if base == 0 || std::env::var_os("VICTORY_GAME_MENU_TAB").is_some_and(|v| v == "0") {
        return;
    }
    let texts = std::env::var_os("VICTORY_GAME_MENU_TEXTS").is_none_or(|v| v != "0");
    ORDER.store(std::env::var_os("VICTORY_GAME_MENU_ORDER").is_none_or(|v| v != "0"), Ordering::Relaxed);
    ASKED.store(on("VICTORY_GAME_MENU_ASKED"), Ordering::Relaxed);
    if let Some(file) = std::env::var_os("VICTORY_GAME_MENU_SHOWHASH") {
        let listed = std::fs::read_to_string(&file).unwrap_or_default();
        let hashes: HashSet<u32> = listed
            .split(|c: char| c.is_whitespace() || c == ',')
            .filter_map(|w| u32::from_str_radix(w.trim_start_matches("0x"), 16).ok())
            .filter(|&h| h > 0xFFFF)
            .collect();
        tracing::info!(hashes = hashes.len(), "the title's Settings menu: hashes shown as #hash (VICTORY_GAME_MENU_SHOWHASH)");
        let _ = SHOWN.set(hashes);
    }
    BASE.store(base, Ordering::Release);
    // SAFETY: the image is mapped for the whole run and none of its code runs
    // yet (we are called before its main thread starts).
    let (tab, text, values) = unsafe { install(base, texts) };
    DUMP.store(on("VICTORY_GAME_MENU_DUMP"), Ordering::Relaxed);
    VALUES.store(values, Ordering::Release);
    tracing::info!(tab, text, values, "the title's Settings menu: Graphics tab");
}

/// Whether the tab shows the option `key` (whose place is `target`) and
/// does its values: our F1 menu leaves such an option out. None without
/// the tab in place.
pub(crate) fn covers(key: &str, target: &larp_game::settings::Target) -> bool {
    works() && on_the_tab(key, target)
}

/// Whether the tab is in place and does its values.
pub(crate) fn works() -> bool {
    VALUES.load(Ordering::Acquire)
}

/// Whether the tab, when the title lets it be put in, has a row for the
/// option: the launcher shows it on its Imagem page (`settings::catalog`).
pub(crate) fn would_cover(key: &str, target: &larp_game::settings::Target) -> bool {
    !std::env::var_os("VICTORY_GAME_MENU_TAB").is_some_and(|v| v == "0") && on_the_tab(key, target)
}

/// Whether the tab has a row for the option `key` (whose place is `target`).
fn on_the_tab(key: &str, target: &larp_game::settings::Target) -> bool {
    match *target {
        larp_game::settings::Target::Field { at, .. } => MEMBERS.iter().any(|m| m.0 == at),
        _ => [TEXTURE_DETAIL, UPSCALER_MODE, SHARPENING].contains(&key),
    }
}

/// Whether the tab, our texts and the values done by the layer are in place.
///
/// # Safety
/// As [`start`].
unsafe fn install(base: usize, texts: bool) -> (bool, bool, bool) {
    // SAFETY: by the caller: everything read lies in the mapped image.
    let same = |rva: usize, bytes: &[u8]| unsafe { std::slice::from_raw_parts((base + rva) as *const u8, bytes.len()) == bytes };
    if !same(ADD_TAB, &PROLOGUE) || !same(SEARCH, &PROLOGUE) {
        tracing::warn!("the title's Settings menu: not the build we know (no Graphics tab)");
        return (false, false, false);
    }
    let Some(mut room) = Room::near(base + TABS_CALL) else {
        tracing::warn!("the title's Settings menu: no memory near the title's code");
        return (false, false, false);
    };
    // SAFETY: places of the title's code, checked by `retarget` before they change.
    let tab = unsafe { retarget(base + TABS_CALL, base + TABS, tabs as Tabs as usize, &mut room) };
    let mut text = false;
    // SAFETY: the record class's table lies in the image's data.
    let vtable_ok = unsafe { ((base + RECORD_VTABLE + 8) as *const usize).read_unaligned() } == base + RECORD_TEXT;
    if tab && texts && vtable_ok {
        let records: Vec<(u32, Box<[usize; 2]>)> = TEXTS
            .iter()
            .copied()
            .chain(named_texts())
            .map(|(hash, text)| (hash, Box::new([base + RECORD_VTABLE, text.as_ptr() as usize])))
            .collect();
        let _ = RECORDS.set(records);
        // SAFETY: as above; both calls are checked first.
        text = SEARCH_CALLS
            .iter()
            .all(|&at| unsafe { retarget(base + at, base + SEARCH, search as Search as usize, &mut room) });
    } else if tab && texts {
        tracing::warn!("the title's Settings menu: the text record class is not where we know it (no texts of ours)");
    }
    // SAFETY: as above; each call is checked first. (All of the calls told
    // of, or none.)
    let known = CHANGED_CALLS.iter().all(|&at| unsafe { calls(base + at, base + CHANGED) });
    let values = tab
        && known
        && unsafe { retarget(base + ITEM_CALL, base + ITEM, item as Item as usize, &mut room) }
        && CHANGED_CALLS.iter().all(|&at| unsafe { retarget(base + at, base + CHANGED, changed as Changed as usize, &mut room) });
    if tab && !known {
        tracing::warn!("the title's Settings menu: the calls that tell of a new value are not those we know (the layer does none)");
    }
    let graphics = values && std::env::var("WTV_GRAPHICS_TABS").ok().as_deref().map(str::trim) != Some("0");
    if tab && text && (keys_tab::wanted() || graphics) {
        // SAFETY: as above.
        let walked = unsafe { keys_tab::install(base, &mut room, keys_tab::wanted()) };
        KEYS_TAB.store(walked && keys_tab::wanted(), Ordering::Release);
        GRAPHICS_TABS.store(walked && graphics, Ordering::Release);
    }
    if crate::keyboard::mode() == crate::keyboard::Mode::On {
        // SAFETY: as above.
        let _ = unsafe { key_icons::install(base, &mut room) };
        if ui_tree::wanted() {
            // SAFETY: as above.
            let _ = unsafe { ui_tree::install(base, &mut room) };
        }
        if menu_mouse::wanted() {
            // SAFETY: as above.
            let _ = unsafe { menu_mouse::install(base, &mut room) };
        }
    }
    room.seal();
    if values {
        // SAFETY: as above.
        unsafe { preset_gets_its_steps(base) };
    }
    (tab, text, values)
}

/// Code memory within reach of a `call rel32` from the title's code.
struct Room {
    at: usize,
    used: usize,
}

impl Room {
    const LEN: usize = 4096;

    fn near(at: usize) -> Option<Room> {
        use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc};
        let at = at & !0xffff;
        (0x10_0000..0x7000_0000)
            .step_by(0x10_0000)
            .flat_map(|d| [at.checked_sub(d), at.checked_add(d)])
            .flatten()
            .find_map(|place| {
                // SAFETY: takes free memory at that address or fails.
                let got = unsafe { VirtualAlloc(place as *const _, Self::LEN, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE) } as usize;
                (got != 0).then_some(Room { at: got, used: 0 })
            })
    }

    /// Puts `jmp [rip]; dq to` in the room: where.
    fn jump(&mut self, to: usize) -> Option<usize> {
        if self.used + 16 > Self::LEN {
            return None;
        }
        let place = self.at + self.used;
        let mut code = [0xCCu8; 16];
        code[..6].copy_from_slice(&[0xFF, 0x25, 0, 0, 0, 0]);
        code[6..14].copy_from_slice(&(to as u64).to_le_bytes());
        // SAFETY: inside our own memory, writable until sealed.
        unsafe { std::ptr::copy_nonoverlapping(code.as_ptr(), place as *mut u8, 16) };
        self.used += 16;
        Some(place)
    }

    /// Makes the room code that cannot be changed any more.
    fn seal(&self) {
        use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
        use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READ, VirtualProtect};
        use windows_sys::Win32::System::Threading::GetCurrentProcess;
        let mut old = 0;
        // SAFETY: our own memory.
        unsafe {
            VirtualProtect(self.at as *const _, Self::LEN, PAGE_EXECUTE_READ, &mut old);
            FlushInstructionCache(GetCurrentProcess(), self.at as *const _, Self::LEN);
        }
    }
}

/// Makes `len` bytes at `at` writable (code: still runnable): the protection
/// to put back. A view of the title's file may only be written as a copy.
///
/// # Safety
/// `at` lies in memory that stays mapped.
unsafe fn unprotect(at: usize, len: usize, code: bool) -> Option<u32> {
    use windows_sys::Win32::System::Memory::{
        PAGE_EXECUTE_READWRITE, PAGE_EXECUTE_WRITECOPY, PAGE_READWRITE, PAGE_WRITECOPY, VirtualProtect,
    };
    let tries = if code { [PAGE_EXECUTE_READWRITE, PAGE_EXECUTE_WRITECOPY] } else { [PAGE_READWRITE, PAGE_WRITECOPY] };
    let mut old = 0;
    // SAFETY: by the caller.
    tries.into_iter().any(|p| unsafe { VirtualProtect(at as *const _, len, p, &mut old) } != 0).then_some(old)
}

/// The protection `old` back on `len` bytes at `at`.
///
/// # Safety
/// As [`unprotect`].
unsafe fn protect(at: usize, len: usize, old: u32) {
    use windows_sys::Win32::System::Memory::VirtualProtect;
    let mut was = 0;
    // SAFETY: by the caller.
    unsafe { VirtualProtect(at as *const _, len, old, &mut was) };
}

/// The `call rel32` at `at` goes to `to`, through a jump in `room`, instead of
/// to `was`: whether it does (it must call `was` now).
///
/// # Safety
/// `at` lies in code that stays mapped and that no thread runs yet.
unsafe fn retarget(at: usize, was: usize, to: usize, room: &mut Room) -> bool {
    use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    // SAFETY: by the caller.
    if !unsafe { calls(at, was) } {
        return false;
    }
    let Some(stub) = room.jump(to) else {
        return false;
    };
    let Ok(new) = i32::try_from(stub as i64 - (at as i64 + 5)) else {
        return false;
    };
    // SAFETY: the call's four bytes of target, made writable for the store and
    // put back; no thread runs them yet.
    unsafe {
        let Some(old) = unprotect(at, 5, true) else {
            tracing::warn!(at = format_args!("{at:#x}"), "the title's Settings menu: the title's code cannot be changed");
            return false;
        };
        std::ptr::write_unaligned((at + 1) as *mut i32, new);
        protect(at, 5, old);
        FlushInstructionCache(GetCurrentProcess(), at as *const _, 5);
    }
    true
}

/// Whether the code at `at` is `call was` (`E8 rel32`).
///
/// # Safety
/// Five bytes at `at` lie in mapped code.
unsafe fn calls(at: usize, was: usize) -> bool {
    // SAFETY: by the caller.
    let code: [u8; 5] = unsafe { std::ptr::read_unaligned(at as *const _) };
    let rel = i32::from_le_bytes([code[1], code[2], code[3], code[4]]);
    let known = code[0] == 0xE8 && (at as i64 + 5 + i64::from(rel)) as usize == was;
    if !known {
        tracing::warn!(at = format_args!("{at:#x}"), code = format_args!("{code:02x?}"), "the title's Settings menu: not the call we know");
    }
    known
}

/// The builder of the tabs (the title's and ours), the search in one base
/// (the title's and ours), the builder of an item and the word of a change.
type Tabs = unsafe extern "system" fn(*mut u8);
type Search = unsafe extern "system" fn(u64, u64, u64) -> u64;
type Item = unsafe extern "system" fn(*const [usize; 3]) -> usize;
type Changed = unsafe extern "system" fn(usize);

/// In place of the title's builder of the tabs: the title's tabs, then ours.
unsafe extern "system" fn tabs(menu: *mut u8) {
    type Add = unsafe extern "system" fn(*mut u8, *const u32, u32, u32, u32) -> u64;
    let base = BASE.load(Ordering::Acquire);
    // (What was chosen before and saved is done; what was not, was undone.)
    saved();
    {
        let mut open = open_settings();
        open.menu = menu as usize;
        open.at.clear();
        open.shown = [None; N];
        open.chosen = [None; N];
        open.fields.clear();
        open.saved = saved_at();
    }
    // SAFETY: the title's own functions, as its code calls them.
    unsafe {
        std::mem::transmute::<usize, Tabs>(base + TABS)(menu);
        let id = GRAPHICS;
        std::mem::transmute::<usize, Add>(base + ADD_TAB)(menu, &id, GRAPHICS_NAME, GRAPHICS_TITLE, DEFAULT_PAGE);
        if graphics_tabs_on() {
            let (id, name, title) = graphics_tabs::ADVANCED_TAB;
            std::mem::transmute::<usize, Add>(base + ADD_TAB)(menu, &id, name, title, DEFAULT_PAGE);
        }
        if KEYS_TAB.load(Ordering::Acquire) {
            for (id, name, title) in keys_tab::TABS {
                std::mem::transmute::<usize, Add>(base + ADD_TAB)(menu, &id, name, title, DEFAULT_PAGE);
            }
        }
    }
    OPENED.store(true, Ordering::Relaxed);
    tracing::info!(menu = format_args!("{:#x}", menu as usize), "the title's Settings menu opened: Graphics tab added");
}

/// In place of the title's search in one base: our texts first.
unsafe extern "system" fn search(count: u64, resources: u64, hash: u64) -> u64 {
    let wanted = hash as u32;
    let base = BASE.load(Ordering::Acquire);
    if let Some(records) = RECORDS.get() {
        if graphics_tabs_on()
            && let Some(text) = graphics_tabs::text(wanted)
        {
            return text_record(base, text) as u64;
        }
        if KEYS_TAB.load(Ordering::Relaxed)
            && let Some(text) = keys_tab::text(wanted)
        {
            return text_record(base, text) as u64;
        }
        if let Some(text) = upscaler_text(wanted) {
            return text_record(base, text) as u64;
        }
        if REORDERED.load(Ordering::Relaxed)
            && let Some(title) = group_title(wanted)
        {
            return text_record(base, title.to_owned()) as u64;
        }
        if let Some((_, record)) = records.iter().find(|(h, _)| *h == wanted) {
            return record.as_ptr() as u64;
        }
    }
    // SAFETY: the title's own function, with what the title passed.
    let found = unsafe { std::mem::transmute::<usize, Search>(base + SEARCH)(count, resources, hash) };
    if ASKED.load(Ordering::Relaxed) && OPENED.load(Ordering::Relaxed) {
        asked(wanted, found != 0);
    }
    if found == 0
        && let Some(shown) = SHOWN.get()
        && shown.contains(&wanted)
    {
        return text_record(base, format!("#{wanted:08x}")) as u64;
    }
    found
}

/// A record of the title's text class with `text`, made once per text and
/// never freed.
fn text_record(base: usize, text: String) -> usize {
    let mut made = MADE.lock().unwrap_or_else(|e| e.into_inner());
    *made.get_or_insert_with(Default::default).entry(text).or_insert_with_key(|text| {
        let text = std::ffi::CString::new(text.as_str()).unwrap_or_default().into_raw() as usize;
        Box::leak(Box::new([base + RECORD_VTABLE, text])).as_ptr() as usize
    })
}

/// Items left out of the tab, by the hash of their member's name and their
/// record: the frame target, which nothing reads; the filtering along a
/// slant, whose list has no choices; the card, the display, the vertical
/// sync and triple buffering, which the layer's presentation decides on this
/// PC (the title's sync interval is the layer's `sync_interval`, of its own
/// menu); and a level of the advanced part whose name is not known (between
/// `scalingMode` and `shadowAlphaShadowQuality`, at 0x598 of the block),
/// which nothing known reads.
const LEFT_OUT: [(u32, usize); 14] = [
    (joaat(b"desiredFPS"), 0x6C3_6C8A),
    (joaat(b"anisotropicFiltering"), 0x6C3_6C5E),
    (joaat(b"adapterIndex"), 0x6C3_8975),
    (joaat(b"outputIndex"), 0x6C3_89A1),
    (joaat(b"vSync"), 0x6C3_8ADD),
    (joaat(b"tripleBuffered"), 0x6C3_8A85),
    (0x909D_3A13, 0x6C3_7E4C),
    // (13/12, Welcome to Vice: what may stop the title or that this PC decides: the queues, and ray tracing,
    // which runs no rays here.)
    (joaat(b"asyncComputeEnabled"), 0x6C3_7643),
    (joaat(b"transferQueuesEnabled"), 0x6C3_809E),
    (joaat(b"bvhQuality"), 0x6C3_76A6),
    (joaat(b"rtDirectionalShadows"), 0x6C3_7D4F),
    (joaat(b"rtLocalShadows"), 0x6C3_7D86),
    (joaat(b"rtLODLightShadows"), 0x6C3_7DBD),
    (joaat(b"rtDynamicShadows"), 0x6C3_7DE9),
];

/// Whether an item is built from one of [`LEFT_OUT`] (`list`: as in
/// [`setting_of`]).
fn left_out(base: usize, list: usize) -> bool {
    let Some(record) = list.checked_add(8).and_then(|at| read_words::<usize>(at, 1)).and_then(|w| w.first().copied()) else {
        return false;
    };
    LEFT_OUT.iter().any(|&(hash, rva)| base + rva == record && read_words::<u32>(record + 0x18, 1).is_some_and(|w| w[0] == hash))
}

/// Names and descriptions of ours for items whose member the title gave none
/// (an item keeps the hash of its name at +0x1C and of its description at
/// +0x20; 0 is none), by the place of the value in the settings block (the
/// layer's names of these fields).
const NAMES: [(usize, Option<&std::ffi::CStr>, &std::ffi::CStr); 13] = [
    (0x4F4, None, c"Qualidade da luz que passa por folhas, tecidos e outras superfícies finas."),
    (0x564, Some(c"Carregamento das texturas"), c"Qualidade com que as texturas são carregadas enquanto você anda pela cidade."),
    (
        0x568,
        Some(c"Resolução do brilho na lente"),
        c"O brilho das luzes na lente da câmera é calculado em resolução menor a cada passo: 0 é a resolução cheia.",
    ),
    (0x57C, Some(c"Texturas das pessoas"), c"Qualidade mais alta das texturas dos personagens."),
    (0x580, Some(c"Texturas dos acessórios"), c"Qualidade mais alta das texturas de chapéus, óculos e outros acessórios dos personagens."),
    (0x588, None, c"Sombras do sol calculadas por traçado de raios (RT)."),
    (0x58C, None, c"Sombras de postes, faróis e lâmpadas calculadas por traçado de raios (RT)."),
    (0x590, None, c"Sombras das luzes distantes calculadas por traçado de raios (RT)."),
    (0x591, None, c"Sombras de objetos em movimento calculadas por traçado de raios (RT)."),
    (0x5B0, Some(c"Nitidez"), c"Liga o realce da imagem depois do DLSS ou do FSR; a força fica em Intensidade da nitidez. Vale na hora."),
    (0x5D0, Some(c"Objetos distantes"), c"Qualidade das versões simplificadas de prédios e objetos vistos de longe."),
    (0x5F0, Some(c"Largura do reflexo da água"), c"Resolução do reflexo na água, na horizontal."),
    (0x5F4, Some(c"Altura do reflexo da água"), c"Resolução do reflexo na água, na vertical."),
];

/// Our hashes of the name and description of the item at `off` of the block.
const fn name_hash(off: usize) -> u32 {
    0x5754_0000 | off as u32
}
const fn about_hash(off: usize) -> u32 {
    0x5755_0000 | off as u32
}

/// The texts of [`NAMES`], by our hashes.
fn named_texts() -> impl Iterator<Item = (u32, &'static std::ffi::CStr)> {
    NAMES.iter().flat_map(|&(off, name, about)| name.map(|n| (name_hash(off), n)).into_iter().chain([(about_hash(off), about)]))
}

/// An item just built for the value at `at`: where the title gave it no name
/// or no description, it gets ours ([`NAMES`]).
fn name_item(made: usize, at: usize) {
    let menu = open_settings().menu;
    let Some(off) = offset_of(menu, at, 1) else {
        return;
    };
    let Some(&(_, name, _)) = NAMES.iter().find(|n| n.0 == off) else {
        return;
    };
    for (place, ours) in [(made + 0x1C, name.map(|_| name_hash(off))), (made + 0x20, Some(about_hash(off)))] {
        let Some(ours) = ours else { continue };
        if read_words::<u32>(place, 1).is_some_and(|w| w[0] == 0) {
            // SAFETY: the item the title has just built, readable; it is ours
            // to change until it is returned.
            unsafe { (place as *mut u32).write_unaligned(ours) };
        }
    }
}

/// The tab in an order of ours (`VICTORY_GAME_MENU_ORDER=0`: the title's).
///
/// The title builds the items of a group from its members in the order of
/// its list of members (by the place of their values in the block: nearly
/// the alphabetical order of their names), one call of the item builder
/// each, and each call is a place in the tab. A call for one of a group's
/// members ([`Group::slots`], in the title's order) builds instead the item
/// that goes in that place ([`Group::shown`], by the place of its value in
/// the block), from that member's own entry in the list and its own value;
/// past the items of a group a place stays empty. The groups the tab shows
/// first and second are the advanced part's (54 calls) and the graphics
/// part's (19 calls); their titles become "Imagem" and "Água e avançado".
/// Read from the items built, 7/12 (`VICTORY_GAME_MENU_DUMP`).
struct Group {
    slots: &'static [usize],
    shown: &'static [usize],
}

/// The members of the tab: the place of the value in the block and the
/// member's record (`+rva`).
const MEMBERS: [(usize, usize); 70] = [
    (0x494, 0x6C3_6C27), (0x4A0, 0x6C3_6CB6), (0x4A4, 0x6C3_6CED), (0x4A8, 0x6C3_6D19), (0x4AC, 0x6C3_6D50),
    (0x4B0, 0x6C3_6D7C), (0x4B4, 0x6C3_6DB3), (0x4B8, 0x6C3_6DEA), (0x4BC, 0x6C3_6E21), (0x4C0, 0x6C3_6E58),
    (0x4C4, 0x6C3_6E8F), (0x4C8, 0x6C3_6EC6), (0x4CC, 0x6C3_6EFD), (0x4D0, 0x6C3_6F34), (0x4D4, 0x6C3_6F6B),
    (0x4D8, 0x6C3_6FA2), (0x4DC, 0x6C3_6FD9),
    (0x4F0, 0x6C3_7643), (0x4F4, 0x6C3_766F), (0x4F8, 0x6C3_76A6), (0x4FC, 0x6C3_76DD), (0x500, 0x6C3_7709),
    (0x508, 0x6C3_776C), (0x50C, 0x6C3_77A3), (0x510, 0x6C3_77CF), (0x514, 0x6C3_77FB), (0x518, 0x6C3_7832),
    (0x51C, 0x6C3_785E), (0x520, 0x6C3_7895), (0x524, 0x6C3_78CC), (0x564, 0x6C3_7B8C), (0x568, 0x6C3_7BC3),
    (0x56C, 0x6C3_7BEF), (0x578, 0x6C3_7C73), (0x57C, 0x6C3_7CAA), (0x580, 0x6C3_7CE1), (0x584, 0x6C3_7D18),
    (0x588, 0x6C3_7D4F), (0x58C, 0x6C3_7D86), (0x590, 0x6C3_7DBD), (0x591, 0x6C3_7DE9), (0x594, 0x6C3_7E15),
    (0x59C, 0x6C3_7E83), (0x5A0, 0x6C3_7EBA), (0x5A4, 0x6C3_7EE6), (0x5A8, 0x6C3_7F1D), (0x5A9, 0x6C3_7F49),
    (0x5AC, 0x6C3_7F75), (0x5B0, 0x6C3_7FAC), (0x5B4, 0x6C3_7FD8), (0x5BC, 0x6C3_8030), (0x5C0, 0x6C3_8067),
    (0x5C8, 0x6C3_80CA), (0x5CC, 0x6C3_8101), (0x5D0, 0x6C3_812D), (0x5D4, 0x6C3_8164), (0x5E0, 0x6C3_81F3),
    (0x5E4, 0x6C3_822A), (0x5E8, 0x6C3_8261), (0x5EC, 0x6C3_828D), (0x5F0, 0x6C3_82C4), (0x5F4, 0x6C3_82F0),
    (0x5F8, 0x6C3_831C), (0x5FC, 0x6C3_8348), (0x600, 0x6C3_837F), (0x604, 0x6C3_83B6), (0x608, 0x6C3_83ED),
    (0x60C, 0x6C3_8424), (0x614, 0x6C3_8492), (0x618, 0x6C3_84BE),
];

/// The advanced part's calls, in the title's order (with the member of
/// unknown name at 0x598, `0x6C37E4C`).
const ADVANCED_SLOTS: [usize; 54] = [
    0x6C3_7643, 0x6C3_766F, 0x6C3_76A6, 0x6C3_76DD, 0x6C3_7709, 0x6C3_776C, 0x6C3_77A3, 0x6C3_77CF, 0x6C3_77FB,
    0x6C3_7832, 0x6C3_785E, 0x6C3_7895, 0x6C3_78CC, 0x6C3_7B8C, 0x6C3_7BC3, 0x6C3_7BEF, 0x6C3_7C73, 0x6C3_7CAA,
    0x6C3_7CE1, 0x6C3_7D18, 0x6C3_7D4F, 0x6C3_7D86, 0x6C3_7DBD, 0x6C3_7DE9, 0x6C3_7E15, 0x6C3_7E4C, 0x6C3_7E83,
    0x6C3_7EBA, 0x6C3_7EE6, 0x6C3_7F1D, 0x6C3_7F49, 0x6C3_7F75, 0x6C3_7FAC, 0x6C3_7FD8, 0x6C3_8030, 0x6C3_8067,
    0x6C3_80CA, 0x6C3_8101, 0x6C3_812D, 0x6C3_8164, 0x6C3_81F3, 0x6C3_822A, 0x6C3_8261, 0x6C3_828D, 0x6C3_82C4,
    0x6C3_82F0, 0x6C3_831C, 0x6C3_8348, 0x6C3_837F, 0x6C3_83B6, 0x6C3_83ED, 0x6C3_8424, 0x6C3_8492, 0x6C3_84BE,
];

/// The graphics part's calls, in the title's order (with the filtering along
/// a slant and the frame target, left out).
const GRAPHICS_SLOTS: [usize; 19] = [
    0x6C3_6C27, 0x6C3_6C5E, 0x6C3_6C8A, 0x6C3_6CB6, 0x6C3_6CED, 0x6C3_6D19, 0x6C3_6D50, 0x6C3_6D7C, 0x6C3_6DB3,
    0x6C3_6DEA, 0x6C3_6E21, 0x6C3_6E58, 0x6C3_6E8F, 0x6C3_6EC6, 0x6C3_6EFD, 0x6C3_6F34, 0x6C3_6F6B, 0x6C3_6FA2,
    0x6C3_6FD9,
];

/// "Imagem": the main things first, then light, shadows, RT, distance and
/// detail, effects and the characters.
const IMAGE: [usize; 53] = [
    // Preset, upscaler, sharpening, textures, anti-aliasing, motion blur.
    0x4AC, 0x4A4, 0x5B0, 0x5B4, 0x4D4, 0x4CC, 0x56C,
    // Light.
    0x4B4, 0x494, 0x4A8, 0x5E0, 0x4F4, 0x4C8,
    // Shadows.
    0x4A0, 0x4B8, 0x5AC, 0x50C, 0x5A8, 0x59C, 0x5A0, 0x5A4, 0x5A9, 0x5C0, 0x614,
    // Ray tracing.
    0x4F8, 0x588, 0x58C, 0x590, 0x591,
    // Distance and detail.
    0x524, 0x518, 0x5D4, 0x5D0, 0x5C8, 0x5BC, 0x4D0, 0x5CC, 0x584,
    // Effects.
    0x4C0, 0x578, 0x4D8, 0x5E4, 0x5E8, 0x4C4, 0x4BC, 0x500, 0x4FC, 0x508,
    // Characters.
    0x4B0, 0x520, 0x514, 0x57C, 0x580,
];

/// "Água e avançado": the water, then what is seldom changed.
const WATER_AND_MORE: [usize; 17] = [
    0x4DC, 0x5EC, 0x5F8, 0x5FC, 0x5F0, 0x5F4, 0x600, 0x604, 0x608, 0x60C,
    0x594, 0x510, 0x51C, 0x564, 0x568, 0x4F0, 0x618,
];

const GROUPS: [Group; 2] = [Group { slots: &ADVANCED_SLOTS, shown: &IMAGE }, Group { slots: &GRAPHICS_SLOTS, shown: &WATER_AND_MORE }];

/// The titles of the two groups (the texts of the advanced and the graphics
/// parts) once the tab is in our order.
fn group_title(hash: u32) -> Option<&'static str> {
    match hash {
        0xE195_934B => Some("Imagem"),
        0x9A46_CDB1 => Some("Água e avançado"),
        _ => None,
    }
}

/// `VICTORY_GAME_MENU_ORDER`, and whether the tab was put in our order.
static ORDER: AtomicBool = AtomicBool::new(true);
static REORDERED: AtomicBool = AtomicBool::new(false);
/// The entries of the list of members, by record (`+rva`), found once near
/// the first one seen: none if one is missing.
static ENTRIES: Mutex<Option<Option<HashMap<usize, usize>>>> = Mutex::new(None);

/// The entries of the list of members near `near` (16 bytes each: the
/// member's class and its record), if every member of [`GROUPS`] is there.
fn find_entries(base: usize, near: usize) -> Option<HashMap<usize, usize>> {
    const SPAN: usize = 0x1000;
    let start = (near & !0xF).checked_sub(SPAN / 2)?;
    let words = read_words::<usize>(start, SPAN / 8)?;
    let image = base..base + IMAGE_LEN;
    let found: HashMap<usize, usize> = words
        .chunks_exact(2)
        .enumerate()
        .filter(|(_, pair)| image.contains(&pair[0]) && image.contains(&pair[1]))
        .map(|(k, pair)| (pair[1] - base, start + 16 * k))
        .collect();
    let mut wanted = MEMBERS.iter().map(|m| m.1).chain(GROUPS.iter().flat_map(|g| g.slots.iter().copied()));
    wanted.all(|r| found.contains_key(&r)).then_some(found)
}

/// The item a call of the builder builds in our order: none, if `words` is
/// not of a member of [`GROUPS`] (the title's item); the words of the item
/// that goes in its place, or none if that place stays empty.
fn reorder(base: usize, words: [usize; 3]) -> Option<Option<[usize; 3]>> {
    if !ORDER.load(Ordering::Relaxed) {
        return None;
    }
    let record = read_words::<usize>(words[0].checked_add(8)?, 1)?.first()?.checked_sub(base)?;
    let (g, i) = GROUPS.iter().enumerate().find_map(|(k, g)| g.slots.iter().position(|&s| s == record).map(|i| (k, i)))?;
    // (Welcome to Vice: each of the two Graphics tabs builds its own members.)
    let shown = graphics_tabs::shown_in(g).unwrap_or(GROUPS[g].shown);
    let menu = open_settings().menu;
    // (Only in Settings: the value is in the menu's copy.)
    offset_of(menu, words[2], 1)?;
    let mut known = ENTRIES.lock().unwrap_or_else(|e| e.into_inner());
    let entries = known
        .get_or_insert_with(|| {
            let found = find_entries(base, words[0]);
            tracing::info!(ours = found.is_some(), "the title's Settings menu: the Graphics tab's order (VICTORY_GAME_MENU_ORDER)");
            found
        })
        .as_ref()?;
    REORDERED.store(true, Ordering::Relaxed);
    let Some(&off) = shown.get(i) else {
        return Some(None);
    };
    let record = MEMBERS.iter().find(|m| m.0 == off)?.1;
    Some(Some([*entries.get(&record)?, words[1], menu + WORKING + off]))
}

/// The preset's bar: its object of attributes, its class and the class's
/// lookup of an attribute by its hash (method [1]: `(this, hash) -> &value or
/// 0`), and where the title keeps the hashes of its lowest, highest and step
/// (`f32`s; the title's are 0 to 1 by 0.05).
const PRESET_BAR: (usize, usize, usize) = (0x6C3_6910, 0x655_78A0, 0x3E3_56C0);
const BAR_NAMES: [usize; 3] = [0x98D_4AC8, 0x98D_4ACC, 0xABC_D7B0];
/// The preset's highest: ultra.
const PRESET_MOST: f32 = 4.0;
static BAR_VALUES: [f32; 3] = [0.0, PRESET_MOST, 1.0];
static BAR_LOOKUP: AtomicUsize = AtomicUsize::new(0);

type Lookup = unsafe extern "system" fn(usize, u32) -> usize;

/// In place of the preset bar's lookup of an attribute: its lowest, highest
/// and step are ours; the rest the title's.
unsafe extern "system" fn bar_attribute(this: usize, hash: u32) -> usize {
    let base = BASE.load(Ordering::Acquire);
    if hash != 0 {
        for (name, value) in BAR_NAMES.iter().zip(&BAR_VALUES) {
            // SAFETY: a word of the image's data.
            if hash == unsafe { ((base + name) as *const u32).read_volatile() } {
                return value as *const f32 as usize;
            }
        }
    }
    // SAFETY: the title's own lookup, with what the title passed.
    unsafe { std::mem::transmute::<usize, Lookup>(BAR_LOOKUP.load(Ordering::Acquire))(this, hash) }
}

/// The preset's bar steps by one from 0 (none) to [`PRESET_MOST`]. Each
/// place is checked first: the record's first word, the object's class and
/// the class's lookup. The object gets a copy of its class whose lookup is
/// [`bar_attribute`].
///
/// # Safety
/// `base` is the title's image.
unsafe fn preset_gets_its_steps(base: usize) -> bool {
    let s = &SETTINGS[PRESET];
    let (attributes, class, lookup) = PRESET_BAR;
    let record = base + s.record;
    if read_words::<usize>(record, 1).as_deref() != Some(&[base + attributes])
        || read_words::<usize>(base + attributes, 1).as_deref() != Some(&[base + class])
        || read_words::<usize>(base + class + 8, 1).as_deref() != Some(&[base + lookup])
        || read_words::<u32>(record + 0x18, 1).as_deref() != Some(&[joaat(s.name)])
    {
        tracing::warn!("the title's Settings menu: the preset's attributes are not where we know them (it stays as the title has it)");
        return false;
    }
    let Some(mut ours) = read_words::<usize>(base + class, 16) else { return false };
    BAR_LOOKUP.store(base + lookup, Ordering::Release);
    ours[1] = bar_attribute as Lookup as usize;
    let ours = Box::leak(ours.into_boxed_slice()).as_ptr() as usize;
    let at = base + attributes;
    // SAFETY: the object's first word, in the image's data; its protection is put back.
    unsafe {
        let Some(old) = unprotect(at, 8, false) else {
            return false;
        };
        (at as *mut usize).write_volatile(ours);
        protect(at, 8, old);
    }
    tracing::info!(most = PRESET_MOST, "the title's Settings menu: the preset steps by one");
    true
}

/// In place of the title's builder of an item: the title's item, with the
/// layer's value if it is one of [`SETTINGS`] (put in place before the title
/// builds the item and reads the value), and logged if asked. None for
/// [`LEFT_OUT`]: the title then adds no item there (its one caller,
/// `+0x239E004`, skips a 0).
unsafe extern "system" fn item(from: *const [usize; 3]) -> usize {
    // SAFETY: the title's copy on its stack, alive during the call.
    let mut words = unsafe { from.read() };
    let base = BASE.load(Ordering::Acquire);
    if keys_tab::leaves_out(base, words[0]) {
        return 0;
    }
    match reorder(base, words) {
        Some(None) => return 0,
        Some(Some(ours)) => words = ours,
        None if left_out(base, words[0]) => return 0,
        None => {}
    }
    if VALUES.load(Ordering::Acquire) {
        show_layers(base, words);
    }
    // SAFETY: the title's own function, with the title's words or those of
    // the member that goes in this place (the builder copies them).
    let made = unsafe { std::mem::transmute::<usize, Item>(base + ITEM)(&words) };
    if made != 0 && RECORDS.get().is_some() {
        name_item(made, words[2]);
    }
    if made != 0
        && graphics_tabs::building() != graphics_tabs::Building::Neither
        && let Some(off) = offset_of(open_settings().menu, words[2], 1)
    {
        graphics_tabs::built(made, off);
    }
    mouse_items::built(base, made, words[2]);
    if DUMP.load(Ordering::Relaxed) {
        let n = DUMPED.fetch_add(1, Ordering::Relaxed);
        if n < DUMP_MAX {
            dump(base, n, made, words);
        }
    }
    made
}

/// Which of [`SETTINGS`] an item is built from: `list` is its member's place
/// in the list of the settings' members (`[list + 8]`: the member's record).
fn setting_of(base: usize, list: usize) -> Option<usize> {
    let record = *read_words::<usize>(list.checked_add(8)?, 1)?.first()?;
    let i = SETTINGS.iter().position(|s| base + s.record == record)?;
    let words = read_words::<u32>(record + 0x18, 2)?;
    (words[0] == joaat(SETTINGS[i].name) && words[1] as u8 == SETTINGS[i].kind).then_some(i)
}

fn value_len(kind: u8) -> usize {
    if kind == BOOL { 1 } else { 4 }
}

/// # Safety
/// `value_len(kind)` bytes at `at` can be read.
unsafe fn read_value(at: usize, kind: u8) -> f32 {
    // SAFETY: by the caller.
    unsafe {
        match kind {
            LEVEL | INT => (at as *const i32).read_unaligned() as f32,
            FLOAT => (at as *const f32).read_unaligned(),
            _ => f32::from(u8::from((at as *const u8).read() != 0)),
        }
    }
}

/// # Safety
/// `value_len(kind)` bytes at `at` can be written.
unsafe fn write_value(at: usize, kind: u8, value: f32) {
    // SAFETY: by the caller.
    unsafe {
        match kind {
            LEVEL | INT => (at as *mut i32).write_unaligned(value.round() as i32),
            FLOAT => (at as *mut f32).write_unaligned(value),
            _ => (at as *mut u8).write(u8::from(value != 0.0)),
        }
    }
}

fn field_len(kind: Kind) -> usize {
    if kind == Kind::Bool { 1 } else { 4 }
}

/// Puts a value in a field of the title's settings as the layer counts it,
/// if it can be written there (as the layer's own `settings::write`).
fn write_field(at: usize, kind: Kind, v: f64) -> bool {
    if !readable(at, field_len(kind)) {
        return false;
    }
    // SAFETY: readable, `field_len` bytes, in a copy of the settings the
    // title writes too.
    unsafe {
        match kind {
            Kind::Bool => (at as *mut u8).write(u8::from(v != 0.0)),
            Kind::U32 => (at as *mut u32).write_unaligned(v as u32),
            Kind::I32 => (at as *mut i32).write_unaligned(v as i32),
            Kind::F32 => (at as *mut f32).write_unaligned(v as f32),
        }
    }
    true
}

/// A field of the title's settings as the layer counts it, if it can be read.
fn read_field(at: usize, kind: Kind) -> Option<f64> {
    let len = if kind == Kind::Bool { 1 } else { 4 };
    if !readable(at, len) {
        return None;
    }
    // SAFETY: readable, `len` bytes.
    Some(unsafe {
        match kind {
            Kind::Bool => f64::from(u8::from((at as *const u8).read() != 0)),
            Kind::U32 => f64::from((at as *const u32).read_unaligned()),
            Kind::I32 => f64::from((at as *const i32).read_unaligned()),
            Kind::F32 => f64::from((at as *const f32).read_unaligned()),
        }
    })
}

/// An item of [`SETTINGS`] about to be built: its value in the menu's copy
/// (`from[2]`) becomes the layer's, the first time it is built since
/// Settings was opened (after that it holds what was chosen); and so in the
/// copy of before and in the title's settings, where they still have the
/// value the menu copied, for the title to see no change where nothing was
/// chosen.
fn show_layers(base: usize, from: [usize; 3]) {
    let Some(i) = setting_of(base, from[0]) else {
        return;
    };
    let (s, at) = (&SETTINGS[i], from[2]);
    let len = value_len(s.kind);
    if !readable(at, len) {
        return;
    }
    let mut open = open_settings();
    if !open.at.iter().any(|&(a, _)| a == at) {
        open.at.push((at, i));
    }
    if open.shown[i].is_some() {
        return;
    }
    let menu = open.menu;
    drop(open);
    let Some(now) = layer_now(s.does) else {
        return;
    };
    // SAFETY: the menu's copy of the value, readable; the title writes it there too.
    let was = unsafe { read_value(at, s.kind) };
    let shown = shown_as(s.does, now, was);
    // SAFETY: as above.
    unsafe { write_value(at, s.kind, shown) };
    open_settings().shown[i] = Some(shown);
    let same_place = |other: Option<usize>| {
        other.filter(|&o| readable(o, len)).map(|o| {
            // SAFETY: readable, and the title writes the value there too.
            let other_was = unsafe { read_value(o, s.kind) };
            if other_was == was {
                // SAFETY: as above.
                unsafe { write_value(o, s.kind, shown) };
            }
            other_was
        })
    };
    let before_was = same_place(before_of(menu, at, len));
    let title_was = same_place(offset_of(menu, at, len).and_then(|off| title_settings(base)?.checked_add(off)));
    tracing::info!(setting = s.shown, was, shown, ?before_was, ?title_was, "the title's Settings menu: shown as the layer has it");
}

/// Where the value at `at` is in the menu's copy of the settings, if it is.
fn offset_of(menu: usize, at: usize, len: usize) -> Option<usize> {
    let off = at.checked_sub(menu.checked_add(WORKING)?)?;
    (menu != 0 && off + len <= SETTINGS_BYTES).then_some(off)
}

/// The place in the menu's copy of before of the value at `at` in the copy
/// it changes, if `at` is in that copy.
fn before_of(menu: usize, at: usize, len: usize) -> Option<usize> {
    let before = menu.checked_add(BEFORE + offset_of(menu, at, len)?)?;
    readable(before, len).then_some(before)
}

/// The title's settings (`+0x23A5490` copies them when Settings opens), if
/// its manager is in place and its method lies in the image.
fn title_settings(base: usize) -> Option<usize> {
    type Get = unsafe extern "system" fn(usize) -> usize;
    let manager = *read_words::<usize>(base + SETTINGS_MANAGER, 1)?.first()?;
    let object = *read_words::<usize>(manager.checked_add(8)?, 1)?.first()?;
    let table = *read_words::<usize>(object, 1)?.first()?;
    let get = *read_words::<usize>(table.checked_add(0x48)?, 1)?.first()?;
    if !(base..base + 0x1000_0000).contains(&get) {
        return None;
    }
    // SAFETY: the title's own method, called as its code calls it (on the
    // thread that builds the menu).
    let at = unsafe { std::mem::transmute::<usize, Get>(get)(object) };
    readable(at, SETTINGS_BYTES).then_some(at)
}

/// In place of the title's word that an item put a new value in place: the
/// title's word, and the value kept until the settings are saved: one of
/// [`SETTINGS`], or a field the layer also sets.
unsafe extern "system" fn changed(at: usize) {
    let base = BASE.load(Ordering::Acquire);
    // SAFETY: the title's own function, with what the title passed.
    unsafe { std::mem::transmute::<usize, Changed>(base + CHANGED)(at) };
    let mut open = open_settings();
    if let Some(&(_, i)) = open.at.iter().find(|&&(a, _)| a == at) {
        let s = &SETTINGS[i];
        if !readable(at, value_len(s.kind)) {
            return;
        }
        // SAFETY: the value the title has just put in place.
        let value = unsafe { read_value(at, s.kind) };
        open.chosen[i] = Some(value);
        drop(open);
        if TOLD.fetch_add(1, Ordering::Relaxed) < TOLD_MAX {
            tracing::info!(setting = s.shown, value, "the title's Settings menu: chosen (done once the settings are saved)");
        }
        if i == PRESET {
            preset_shown(value);
        }
    } else {
        let menu = open.menu;
        drop(open);
        let Some(off) = menu.checked_add(WORKING).and_then(|w| at.checked_sub(w)).filter(|&o| menu != 0 && o < SETTINGS_BYTES) else {
            return;
        };
        let Some((key, _, kind)) = crate::settings::field_at(off) else {
            return;
        };
        let Some(value) = read_field(at, kind) else {
            return;
        };
        {
            let mut open = open_settings();
            open.fields.retain(|&(k, _)| k != key);
            open.fields.push((key, value));
        }
        if TOLD.fetch_add(1, Ordering::Relaxed) < TOLD_MAX {
            tracing::info!(key, off = format_args!("{off:#x}"), value, "the title's Settings menu: chosen, an option of the layer's too");
        }
    }
    WAITER.call_once(|| {
        let waiting = std::thread::Builder::new().name("wtv-title-settings".into()).spawn(|| {
            loop {
                std::thread::sleep(std::time::Duration::from_millis(300));
                saved();
            }
        });
        if let Err(e) = waiting {
            tracing::warn!(%e, "the title's Settings menu: no thread to wait for the settings to be saved");
        }
    });
}

/// A level of the preset just chosen: the items it moves show it at once
/// (13/12, Welcome to Vice). Its values go in the menu's copy of the
/// settings, which the title builds the items of a page from and saves on
/// "yes"; without them the items kept their old values, and the title saved
/// those, until the next start. What was chosen in those items before gives
/// way to the preset. The copy of before stays: "no" puts everything back.
fn preset_shown(chosen: f32) {
    let steps = taken_as(Does::Preset, chosen);
    if steps.is_empty() {
        return;
    }
    let fields: Vec<_> = preset_fields(chosen).into_iter().filter(|f| !crate::settings::fixed(f.0)).collect();
    let free = |key: &str| !crate::settings::fixed(key);
    let (textures, scale) = (free(TEXTURE_DETAIL), free(UPSCALER_MODE));
    let mut open = open_settings();
    let menu = open.menu;
    let items = open.at.clone();
    open.fields.retain(|&(k, _)| !fields.iter().any(|f| f.0 == k));
    for (i, s) in SETTINGS.iter().enumerate() {
        if (s.does == Does::Textures && textures) || (s.does == Does::Scale && scale) {
            open.chosen[i] = None;
        }
    }
    drop(open);
    if menu == 0 {
        return;
    }
    let mut put = 0;
    for &(_, at, kind, to) in &fields {
        if at + field_len(kind) <= SETTINGS_BYTES && write_field(menu + WORKING + at, kind, to) {
            put += 1;
        }
    }
    let step = |key: &str| steps.iter().find(|k| k.0 == key).map(|k| k.1);
    for (place, i) in items {
        let s = &SETTINGS[i];
        let now = match s.does {
            Does::Textures if textures => step(TEXTURE_DETAIL).map(|d| d as f32),
            Does::Scale if scale => step(UPSCALER_MODE).map(|v| scale_place(v) as f32),
            _ => None,
        };
        if let Some(now) = now
            && readable(place, value_len(s.kind))
        {
            // SAFETY: the menu's copy of the value, readable; the title writes it there too.
            unsafe { write_value(place, s.kind, shown_as(s.does, now, 0.0)) };
            put += 1;
        }
    }
    tracing::info!(level = chosen, put, "the title's Settings menu: the preset's values put in its items");
}

/// When the title last wrote its settings (`settings\settings.xml` in its
/// storage): it does on "yes" to "Salvar configurações?".
fn saved_at() -> Option<std::time::SystemTime> {
    static FILE: OnceLock<std::path::PathBuf> = OnceLock::new();
    let file = match FILE.get() {
        Some(file) => file,
        None => {
            let storage = crate::runtime::title().storage;
            if storage.as_os_str().is_empty() {
                return None;
            }
            FILE.get_or_init(|| storage.join("settings").join("settings.xml"))
        }
    };
    std::fs::metadata(file).and_then(|m| m.modified()).ok()
}

/// What was chosen is done, if the title saved its settings since Settings
/// was opened.
fn saved() {
    let mut open = open_settings();
    if open.chosen.iter().all(Option::is_none) && open.fields.is_empty() {
        return;
    }
    let now = saved_at();
    if now.is_none() || now == open.saved {
        return;
    }
    open.saved = now;
    let chosen = std::mem::replace(&mut open.chosen, [None; N]);
    let fields = std::mem::take(&mut open.fields);
    for (shown, c) in open.shown.iter_mut().zip(chosen) {
        if c.is_some() {
            *shown = c;
        }
    }
    let shown = open.shown;
    drop(open);
    done(&chosen, &shown, &fields);
}

/// The layer does what was chosen (`now`: each value of [`SETTINGS`] as the
/// tab has it; `fields`: the fields the layer also sets).
fn done(chosen: &[Option<f32>; N], now: &[Option<f32>; N], fields: &[(&'static str, f64)]) {
    let mut later = Vec::new();
    let mut set = |key: &'static str, to: f64, slack: f64, what: &str| {
        let waits = crate::settings::option_set(key, Some(to), slack);
        tracing::info!(setting = what, key, to, ?waits, "the title's Settings menu: saved, done by the layer");
        if waits == Some(true) {
            later.push(key);
        }
    };
    // (The preset first: what was chosen of its own in the same save wins.)
    let order = std::iter::once(PRESET).chain((0..N).filter(|&i| i != PRESET));
    for i in order {
        let (s, Some(c)) = (&SETTINGS[i], chosen[i]) else { continue };
        for (key, to) in taken_as(s.does, c) {
            set(key, to, 0.01, s.shown);
        }
    }
    if chosen[SHARP_ON].is_some() || chosen[SHARP_STRENGTH].is_some() {
        set(SHARPENING, sharpening(now[SHARP_ON], now[SHARP_STRENGTH]), 0.051, "Nitidez");
    }
    for &(key, value) in fields {
        // (Only where the layer writes a value of its own: elsewhere the
        // title's stands. A value that is none of the option's choices makes
        // it the title's own.)
        if crate::settings::option_now(key).is_some() {
            set(key, value, 1e-4, "field");
        }
    }
    if !later.is_empty() {
        tracing::info!(?later, "the title's Settings menu: takes effect at the next start");
    }
}

/// Diagnostics: one item built, with what it was built from, two levels deep,
/// only where memory can be read.
fn dump(base: usize, n: usize, made: usize, from: [usize; 3]) {
    use std::fmt::Write;
    let show = |v: usize, out: &mut String| {
        let _ = if v >= base && v < base + IMAGE_LEN { write!(out, "+{:#x}", v - base) } else { write!(out, "{v:#x}") };
    };
    let mut item = String::new();
    if let Some(words) = read_words::<u32>(made, 0x30) {
        for v in words {
            let _ = write!(item, "{v:08x} ");
        }
    }
    let mut parts = String::new();
    for (i, &p) in from.iter().enumerate() {
        let _ = write!(parts, "[{i}] ");
        show(p, &mut parts);
        if let Some(first) = read_words::<usize>(p, 8) {
            parts.push_str(" = {");
            for v in first {
                show(v, &mut parts);
                if !(v >= base && v < base + IMAGE_LEN)
                    && let Some(second) = read_words::<usize>(v, 4)
                {
                    parts.push_str(" -> (");
                    for w in second {
                        show(w, &mut parts);
                        parts.push(' ');
                    }
                    parts.push(')');
                }
                parts.push(' ');
            }
            parts.push('}');
        }
        parts.push_str("; ");
    }
    tracing::info!(n, made = format_args!("{made:#x}"), item = %item, from = %parts, "the title's Settings menu: item built");
}

/// `count` words at `at`, if all of them can be read.
fn read_words<T: Copy>(at: usize, count: usize) -> Option<Vec<T>> {
    let len = count.checked_mul(size_of::<T>())?;
    // SAFETY: only read after the pages were found committed and readable.
    readable(at, len).then(|| (0..count).map(|i| unsafe { ((at + i * size_of::<T>()) as *const T).read_unaligned() }).collect())
}

/// Whether `len` bytes at `at` lie in one committed region that can be read.
fn readable(at: usize, len: usize) -> bool {
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE, PAGE_GUARD, PAGE_NOACCESS, VirtualQuery,
    };
    let Some(end) = at.checked_add(len) else {
        return false;
    };
    if at < 0x1_0000 {
        return false;
    }
    // SAFETY: plain data, filled by VirtualQuery.
    let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: asks about an address; reads nothing there.
    let got = unsafe { VirtualQuery(at as *const _, &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) };
    got != 0
        && info.State == MEM_COMMIT
        && info.Protect != 0
        && info.Protect & (PAGE_NOACCESS | PAGE_GUARD | PAGE_EXECUTE) == 0
        && end <= info.BaseAddress as usize + info.RegionSize
}

/// Diagnostics: a text hash asked for, logged once with whether that base had it.
fn asked(hash: u32, found: bool) {
    let mut seen = ASKED_SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let seen = seen.get_or_insert_with(Default::default);
    if seen.len() >= ASKED_MAX {
        ASKED.store(false, Ordering::Relaxed);
        return;
    }
    if seen.insert((hash, found)) {
        tracing::info!(hash = format_args!("{hash:#010x}"), found, "the title's Settings menu: text asked");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_titles_hashes() {
        assert_eq!(joaat(b"RadioToggle"), 0x9933_7444);
        assert_eq!(GRAPHICS, 0x7A62_CA2D);
        assert_eq!(GRAPHICS_NAME, 0xBC09_8ED9);
        assert_eq!(DEFAULT_PAGE, 0xE4DF_46D5);
        assert_eq!(GRAPHICS_TITLE, 0xB8B2_1159);
    }

    /// The names hash to what the members' records have at +0x18 (read from
    /// the image, 3/12).
    #[test]
    fn the_settings_are_those_of_the_records() {
        let hashes: Vec<u32> = SETTINGS.iter().map(|s| joaat(s.name)).collect();
        assert_eq!(hashes, [0x8605_863E, 0x9F90_65EE, 0xBFA8_9537, 0x7CEF_DA56, 0x6FA3_00DC]);
        let left: Vec<u32> = LEFT_OUT.iter().map(|l| l.0).collect();
        // (Read from the image at +0x18 of each record, 7/12.)
        assert_eq!(left, [0x64C0_D88E, 0xC46A_B757, 0x7C9E_4CAC, 0xE666_7002, 0xE9E6_7B25, 0x492F_95E8, 0x909D_3A13, 0x2FCE_5D4F, 0x53AE_4AF3, 0x6308_04F1, 0x8705_A3E2, 0xDBFC_D010, 0x513D_0A6C, 0xF8D9_E6C0]);
        assert_eq!((SETTINGS[SHARP_ON].does, SETTINGS[SHARP_STRENGTH].does), (Does::SharpOn, Does::SharpStrength));
        assert_eq!(SETTINGS[PRESET].does, Does::Preset);
        for s in &SETTINGS {
            assert_eq!(value_len(s.kind), if s.does == Does::SharpOn { 1 } else { 4 }, "{}", s.shown);
        }
    }

    /// What the layer has is shown, and what is chosen is taken back the same.
    #[test]
    fn values_go_both_ways() {
        // Textures: none dropped is Ultra; Baixa drops what the layer can (two).
        assert_eq!((shown_as(Does::Textures, 0.0, 1.0), shown_as(Does::Textures, 2.0, 1.0), shown_as(Does::Textures, 9.0, 1.0)), (3.0, 1.0, 0.0));
        assert_eq!(taken_as(Does::Textures, 3.0), [(TEXTURE_DETAIL, 0.0)]);
        assert_eq!(taken_as(Does::Textures, 1.0), [(TEXTURE_DETAIL, 2.0)]);
        assert_eq!(taken_as(Does::Textures, 0.0), [(TEXTURE_DETAIL, 2.0)]);
        // The upscaler's quality by place, and back.
        for (i, &scale) in SCALES.iter().enumerate() {
            assert_eq!(scale_place(scale), i);
            assert_eq!(taken_as(Does::Scale, i as f32), [(UPSCALER_MODE, scale)]);
        }
        assert_eq!((scale_place(SCALE_DEFAULT), scale_place(0.77)), (3, 1));
        assert_eq!(taken_as(Does::Scale, 9.0), [(UPSCALER_MODE, SCALES[4])]);
        // The preset: none does nothing; ultra is all textures and native.
        assert!(taken_as(Does::Preset, 0.0).is_empty());
        assert_eq!(taken_as(Does::Preset, 1.0)[..2], [(TEXTURE_DETAIL, 2.0), (UPSCALER_MODE, 0.5)]);
        assert_eq!(taken_as(Does::Preset, 4.2)[..2], [(TEXTURE_DETAIL, 0.0), (UPSCALER_MODE, 1.0)]);
        assert_eq!(taken_as(Does::Preset, 2.0).len(), 2 + PRESET_MORE.len());
        assert!(taken_as(Does::Preset, 1.0).contains(&("directional_shadow_quality", 0.0)));
        assert!(taken_as(Does::Preset, 4.0).contains(&("water_reflection_res_x", 2048.0)));
        // Each key is an option of the layer's, and each step one of its choices.
        for (key, steps) in PRESET_MORE {
            let def = larp_game::settings::SETTINGS.iter().find(|s| s.key == key).unwrap_or_else(|| panic!("{key}"));
            for v in steps {
                assert!(def.choices.iter().any(|c| (c.value - v).abs() < 1e-6), "{key} {v}");
            }
        }
        // Each step of the preset but the first two is a field of the
        // block the menu copies, so the items show it once chosen.
        for level in 1..=4 {
            let fields = preset_fields(level as f32);
            assert_eq!(fields.len(), PRESET_MORE.len(), "{level}");
            assert!(fields.iter().all(|f| f.1 + field_len(f.2) <= SETTINGS_BYTES), "{level}");
        }
        assert!(preset_fields(0.0).is_empty());
        let mut copy = vec![0u8; SETTINGS_BYTES];
        let c = copy.as_mut_ptr() as usize;
        for &(_, at, kind, to) in &preset_fields(4.0) {
            assert!(write_field(c + at, kind, to));
            assert_eq!(read_field(c + at, kind), Some(to));
        }
        // Sharpening: off shows the title's strength; on, the layer's.
        assert_eq!((shown_as(Does::SharpOn, 0.0, 1.0), shown_as(Does::SharpStrength, 0.0, 0.6)), (0.0, 0.6));
        assert_eq!((shown_as(Does::SharpOn, 0.4, 0.0), shown_as(Does::SharpStrength, 0.4, 0.6)), (1.0, 0.4));
        assert_eq!((sharpening(Some(1.0), Some(0.62)), sharpening(Some(0.0), Some(0.6)), sharpening(None, Some(0.6))), (0.6, 0.0, 0.0));
        assert_eq!(sharpening(Some(1.0), Some(3.0)), 1.0);
        assert!(taken_as(Does::SharpOn, 1.0).is_empty());
    }

    #[test]
    fn the_copy_of_before_is_where_the_title_keeps_it() {
        let menu = vec![0u8; 0x1000];
        let m = menu.as_ptr() as usize;
        assert_eq!(before_of(m, m + WORKING + 0x174, 4), Some(m + BEFORE + 0x174));
        assert_eq!(before_of(m, m + WORKING + SETTINGS_BYTES - 4, 4), Some(m + BEFORE + SETTINGS_BYTES - 4));
        assert_eq!(before_of(m, m + WORKING + SETTINGS_BYTES - 3, 4), None);
        assert_eq!(before_of(m, m + 8, 4), None);
        assert_eq!(before_of(0, WORKING + 4, 4), None);
    }

    #[test]
    fn values_are_kept_as_the_title_keeps_them() {
        let place = Box::into_raw(Box::new([0u8; 8]));
        let at = place as usize;
        // SAFETY: eight bytes of the test's, freed at the end.
        unsafe {
            write_value(at, LEVEL, 2.0);
            assert_eq!((read_value(at, LEVEL), (at as *const i32).read_unaligned()), (2.0, 2));
            assert_eq!((read_field(at, Kind::I32), read_field(at, Kind::U32)), (Some(2.0), Some(2.0)));
            write_value(at, FLOAT, 0.75);
            assert_eq!((read_value(at, FLOAT), read_field(at, Kind::F32)), (0.75, Some(0.75)));
            std::ptr::write_bytes(at as *mut u8, 0xAA, 8);
            write_value(at, BOOL, 0.0);
            assert_eq!((read_value(at, BOOL), *(at as *const u8).add(1)), (0.0, 0xAA));
            write_value(at, BOOL, 1.0);
            assert_eq!((read_value(at, BOOL), *(at as *const u8), read_field(at, Kind::Bool)), (1.0, 1, Some(1.0)));
            drop(Box::from_raw(place));
        }
        assert_eq!(read_field(0x100, Kind::U32), None);
    }

    #[test]
    fn each_text_hash_once() {
        let mut seen = HashSet::new();
        for (hash, text) in TEXTS.iter().copied().chain(named_texts()) {
            assert!(seen.insert(hash), "{hash:#010x} twice");
            assert!(!text.is_empty(), "{hash:#010x} empty");
        }
        assert!(TEXTS.len() > 100);
        assert_eq!(named_texts().count(), 21);
        assert_eq!((name_hash(0x5B0), about_hash(0x5B0)), (0x5754_05B0, 0x5755_05B0));
    }

    /// The tests that set the menu that is open, one at a time.
    static MENU: Mutex<()> = Mutex::new(());

    /// Each member of the tab has one place of ours, and each group has
    /// places enough.
    #[test]
    fn every_member_has_one_place_of_ours() {
        let mut seen = HashSet::new();
        for g in &GROUPS {
            assert!(g.shown.len() <= g.slots.len());
            assert!(g.slots.windows(2).all(|w| w[0] < w[1]), "the title's order");
            for &off in g.shown {
                assert!(seen.insert(off), "{off:#x} twice");
                assert!(MEMBERS.iter().any(|m| m.0 == off), "{off:#x} is no member");
            }
        }
        assert_eq!(seen.len(), MEMBERS.len());
        assert!(MEMBERS.windows(2).all(|w| w[0].0 < w[1].0 && w[0].1 < w[1].1));
        for m in &MEMBERS {
            assert!(GROUPS.iter().any(|g| g.slots.contains(&m.1)), "{:#x} is no call", m.0);
        }
        // (The places of the members left out of the two parts are ours.)
        assert!(GRAPHICS_SLOTS.contains(&LEFT_OUT[0].1) && GRAPHICS_SLOTS.contains(&LEFT_OUT[1].1));
        assert!(ADVANCED_SLOTS.contains(&LEFT_OUT[6].1));
        assert_eq!((IMAGE[0], IMAGE[1], WATER_AND_MORE[0]), (0x4AC, 0x4A4, 0x4DC));
        assert_eq!((group_title(0xE195_934B), group_title(0x9A46_CDB1), group_title(0x28A4_3C76)), (Some("Imagem"), Some("Água e avançado"), None));
    }

    /// In a list like the title's, a call for a place builds the member that
    /// goes there, from its own entry and value; past a group's items the
    /// place stays empty; other members are the title's.
    #[test]
    fn a_place_builds_the_member_that_goes_there() {
        let _one = MENU.lock().unwrap_or_else(|e| e.into_inner());
        let base = 0x1_4000_0000usize;
        let records: Vec<usize> =
            MEMBERS.iter().map(|m| m.1).chain(GROUPS.iter().flat_map(|g| g.slots.iter().copied())).collect::<HashSet<_>>().into_iter().collect();
        let mut room = vec![0usize; 0x2000];
        for (k, &r) in records.iter().enumerate() {
            room[0x800 + 2 * k] = base + 0x659_E6C0;
            room[0x800 + 2 * k + 1] = base + r;
        }
        let entry = |r: usize| room.as_ptr() as usize + 8 * (0x800 + 2 * records.iter().position(|&x| x == r).unwrap());
        let found = find_entries(base, entry(records[5])).unwrap();
        assert_eq!(found.get(&0x6C3_7643), Some(&entry(0x6C3_7643)));
        let menu = vec![0u8; 0x800];
        let m = menu.as_ptr() as usize;
        open_settings().menu = m;
        let at = |off: usize| m + WORKING + off;
        let call = |r: usize, off: usize| reorder(base, [entry(r), 0, at(off)]);
        assert_eq!(call(0x6C3_7643, 0x4F0), Some(Some([entry(0x6C3_6D50), 0, at(0x4AC)])));
        assert_eq!(call(0x6C3_84BE, 0x618), Some(None));
        assert_eq!(call(0x6C3_6C27, 0x494), Some(Some([entry(0x6C3_6FD9), 0, at(0x4DC)])));
        assert_eq!(call(0x6C3_6FA2, 0x4D8), Some(None));
        assert_eq!(reorder(base, [entry(0x6C3_7643), 0, 0x1234]), None);
        assert!(REORDERED.load(Ordering::Relaxed));
        open_settings().menu = 0;
    }

    /// An item with no name and no description gets ours; one with its own
    /// keeps it.
    #[test]
    fn a_nameless_item_gets_ours() {
        let _one = MENU.lock().unwrap_or_else(|e| e.into_inner());
        let menu = vec![0u8; 0x800];
        let m = menu.as_ptr() as usize;
        open_settings().menu = m;
        let mut item = [0u32; 12];
        let made = item.as_mut_ptr() as usize;
        name_item(made, m + WORKING + 0x5D0);
        // (The item is changed behind the borrow, as the title's would be.)
        let item = unsafe { (made as *const [u32; 12]).read() };
        assert_eq!((item[7], item[8]), (name_hash(0x5D0), about_hash(0x5D0)));
        let mut own = [0u32; 12];
        own[7] = 0x1234;
        let made = own.as_mut_ptr() as usize;
        name_item(made, m + WORKING + 0x588);
        let own = unsafe { (made as *const [u32; 12]).read() };
        assert_eq!((own[7], own[8]), (0x1234, about_hash(0x588)));
        let mut far = [0u32; 12];
        let made = far.as_mut_ptr() as usize;
        name_item(made, m + WORKING + 0x4C8);
        let far = unsafe { (made as *const [u32; 12]).read() };
        assert_eq!((far[7], far[8]), (0, 0));
        open_settings().menu = 0;
    }

    /// Our F1 leaves out what the tab shows: its fields and the layer's
    /// options it does, not the others.
    #[test]
    fn the_tab_says_what_it_shows() {
        use larp_game::settings::{Kind, Target};
        let field = |at| Target::Field { at, kind: Kind::I32 };
        assert!(on_the_tab("taa", &field(0x4CC)));
        assert!(on_the_tab("scaling_mode", &field(0x594)));
        assert!(on_the_tab("motion_blur", &field(0x56C)));
        assert!(!on_the_tab("gamma", &field(0x490)));
        assert!(!on_the_tab("motion_blur_limit", &field(0x570)));
        assert!(!on_the_tab("frame_rate", &field(0x660)));
        assert!(on_the_tab(TEXTURE_DETAIL, &Target::TextureDetail));
        assert!(on_the_tab(UPSCALER_MODE, &Target::UpscalerScale));
        assert!(on_the_tab(SHARPENING, &Target::Sharpening));
        assert!(!on_the_tab(UPSCALER, &Target::Upscaler));
        assert!(!on_the_tab("reflex", &Target::Reflex));
    }

    #[test]
    fn only_readable_memory_is_read() {
        let local = [1usize, 2, 3];
        assert_eq!(read_words::<usize>(local.as_ptr() as usize, 3), Some(vec![1, 2, 3]));
        assert!(!readable(0, 8));
        assert!(!readable(0x1000, 8));
        assert!(!readable(usize::MAX - 4, 8));
    }

    #[test]
    fn a_text_is_one_record_of_the_titles_class() {
        let at = text_record(0x1000_0000, "#12345678".to_owned());
        // SAFETY: a record just made, never freed.
        let [table, text] = unsafe { (at as *const [usize; 2]).read() };
        assert_eq!(table, 0x1000_0000 + RECORD_VTABLE);
        // SAFETY: its text, never freed.
        assert_eq!(unsafe { std::ffi::CStr::from_ptr(text as *const std::ffi::c_char) }, c"#12345678");
        assert_eq!(text_record(0x1000_0000, "#12345678".to_owned()), at);
    }

    /// A call in code of a test's goes, retargeted, to another function, which
    /// still reaches the first.
    #[test]
    fn a_retargeted_call_runs_ours() {
        use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc};
        // At 0: `call 16; ret` (sub rsp keeps the stack as a call wants it);
        // at 16: `mov eax, 7; ret`.
        let code: [u8; 22] = [
            0x48, 0x83, 0xEC, 0x28, // sub rsp, 28h
            0xE8, 7, 0, 0, 0, // call +16
            0x48, 0x83, 0xC4, 0x28, // add rsp, 28h
            0xC3, 0xCC, 0xCC, // ret
            0xB8, 7, 0, 0, 0, 0xC3, // mov eax, 7; ret
        ];
        static WAS: AtomicUsize = AtomicUsize::new(0);
        type Ours = unsafe extern "system" fn() -> u32;
        unsafe extern "system" fn ours() -> u32 {
            // SAFETY: the test's own function.
            unsafe { std::mem::transmute::<usize, Ours>(WAS.load(Ordering::Relaxed))() + 100 }
        }
        let ours = ours as Ours as usize;
        // SAFETY: fresh memory for code, changed before it runs.
        unsafe {
            let place = VirtualAlloc(std::ptr::null(), 0x1000, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE) as usize;
            assert_ne!(place, 0);
            std::ptr::copy_nonoverlapping(code.as_ptr(), place as *mut u8, code.len());
            let run = std::mem::transmute::<usize, unsafe extern "system" fn() -> u32>(place);
            assert_eq!(run(), 7);
            WAS.store(place + 16, Ordering::Relaxed);
            let mut room = Room::near(place).unwrap();
            assert!(!retarget(place, place + 17, ours, &mut room), "not a call: left alone");
            assert!(retarget(place + 4, place + 16, ours, &mut room));
            room.seal();
            assert_eq!(run(), 107);
        }
    }
}
