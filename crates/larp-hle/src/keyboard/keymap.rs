//! The keyboard's layout as the player sees and changes it: one row per
//! thing a key does (Settings > Mapeamento de teclas, `crate::game_menu`),
//! each with the title's inputs it drives. A row's key is the code of those
//! inputs' records of ours (`super::GIVEN_KEYS` holds the inputs; the
//! codes come from here). Changed keys are kept in `teclas.txt`, in the
//! layer's data folder (`VICTORY_DATA_DIR`, else
//! `%LOCALAPPDATA%\WelcomeToVice`), read at start.
//!
//! A key is chosen by capture: Enter on a row starts it, the next key
//! pressed is the row's (Esc leaves it as it was). While it lasts, the keys
//! go neither to the title nor to the keyboard's stand-in pad.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering::*};
use std::sync::{Mutex, OnceLock};

use larp_core::pad::PadControl;

/// Which of an input's record's two codes a row's key is: the first (a
/// button's, or an axis's back/left) or the second (an axis's ahead/right).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Part {
    First,
    Second,
}
use Part::{First, Second};

/// A row: its name in the file, its group (1-based, [`GROUPS`]), its name
/// and what it does as the menu shows them, its key at first, and the
/// inputs (by name, of `GIVEN_KEYS`) and parts its key is.
pub(crate) struct Row {
    pub(crate) id: &'static str,
    pub(crate) group: usize,
    pub(crate) name: &'static str,
    pub(crate) about: &'static str,
    pub(crate) key: u8,
    pub(crate) uses: &'static [(&'static str, Part)],
}

/// The groups' titles, by number (1-based).
pub(crate) const GROUPS: [&str; 6] = ["A pé", "Veículo", "Bicicleta", "Avião e helicóptero", "Barco", "Paraquedas"];

pub(crate) const SHIFT: u8 = 0xA0;
pub(crate) const SPACE: u8 = 0x20;
pub(crate) const COMMA: u8 = 0xBC;
pub(crate) const PERIOD: u8 = 0xBE;
pub(crate) const LCTRL: u8 = 0xA2;
pub(crate) const NUM_4: u8 = 0x64;
pub(crate) const NUM_5: u8 = 0x65;
pub(crate) const NUM_6: u8 = 0x66;
pub(crate) const NUM_8: u8 = 0x68;
pub(crate) const TAB: u8 = 0x09;
pub(crate) const LALT: u8 = 0xA4;
pub(crate) const CAPS: u8 = 0x14;
pub(crate) const NUM_7: u8 = 0x67;
pub(crate) const NUM_9: u8 = 0x69;
pub(crate) const EQUALS: u8 = 0xBB;
pub(crate) const MINUS: u8 = 0xBD;
const ESCAPE: u8 = 0x1B;
/// The mouse's left and right buttons (their virtual keys).
pub(crate) const LMB: u8 = 0x01;
pub(crate) const RMB: u8 = 0x02;
pub(crate) const MMB: u8 = 0x04;

/// The mouse's buttons (virtual keys 1, 2, 4, 5, 6) as a row's key. The
/// title reads keys only, so a button is handed to it as a key no keyboard
/// here has, F13 to F17 (`crate::modules::gameinput`), which is the code of
/// the inputs' records; the row keeps the button.
pub(crate) const MOUSE_AS_KEY: [(u8, u8); 5] = [(LMB, 0x7C), (RMB, 0x7D), (0x04, 0x7E), (0x05, 0x7F), (0x06, 0x80)];

/// The code the title knows a row's key by (a mouse button's key, else itself).
pub(crate) fn title_code(vk: u8) -> u8 {
    MOUSE_AS_KEY.iter().find(|m| m.0 == vk).map_or(vk, |m| m.1)
}

/// The row's key of a code the title hands on (a mouse button for its key).
pub(crate) fn row_key(code: u8) -> u8 {
    MOUSE_AS_KEY.iter().find(|m| m.1 == code).map_or(code, |m| m.0)
}

const fn row(
    id: &'static str,
    group: usize,
    name: &'static str,
    about: &'static str,
    key: u8,
    uses: &'static [(&'static str, Part)],
) -> Row {
    Row { id, group, name, about, key, uses }
}

const _: () = assert!(ROWS.len() <= 128);

pub(crate) const ROWS: [Row; 96] = [
    row("pe.frente", 1, "Andar para frente", "Anda para a frente.", b'W', &[("MOVE_UD", First)]),
    row("pe.tras", 1, "Andar para trás", "Anda para trás.", b'S', &[("MOVE_UD", Second)]),
    row("pe.esquerda", 1, "Andar para a esquerda", "Anda para a esquerda.", b'A', &[("MOVE_LR", First)]),
    row("pe.direita", 1, "Andar para a direita", "Anda para a direita.", b'D', &[("MOVE_LR", Second)]),
    row("pe.correr", 1, "Correr", "Toque seguidas vezes para correr; segurando, o personagem só trota.", SHIFT, &[("SPRINT", First)]),
    row("pe.pular", 1, "Pular", "Pula ou escala; também os avisos do A do controle.", SPACE, &[("JUMP", First)]),
    row(
        "pe.atirar",
        1,
        "Atirar",
        "Atira com a arma na mão (a pé e de dentro do veículo); sem arma, ataca.",
        LMB,
        &[
            ("ATTACK", First),
            ("VEH_ATTACK", First),
            ("VEH_CAR_ATTACK", First),
            ("VEH_PASSENGER_ATTACK", First),
            ("VEH_BOAT_ATTACK", First),
            ("PARACHUTE_ATTACK", First),
        ],
    ),
    row(
        "pe.mirar",
        1,
        "Mirar",
        "Mira enquanto segura (a pé e de dentro do veículo).",
        RMB,
        &[("AIM", First), ("VEH_AIM", First), ("VEH_CAR_AIM", First), ("VEH_PASSENGER_AIM", First), ("VEH_BOAT_AIM", First)],
    ),
    row("pe.entrar", 1, "Entrar no veículo", "Entra no veículo mais próximo (o F do GTA V).", b'F', &[("ENTER", First)]),
    row(
        "pe.interagir",
        1,
        "Interagir",
        "Faz o que o lugar oferece: abrir portas, caixas de correio, comprar, inserir código (o Y do controle; entrar no carro fica no F).",
        b'E',
        &[("CONTEXT_Y", First)],
    ),
    row(
        "pe.pegar",
        1,
        "Pegar e carregar",
        "Pega, carrega e larga pessoas e objetos grandes (o A do controle).",
        SPACE,
        &[("PICKUP_CARRIABLE", First), ("PICKUP_CARRIABLE2", First), ("DROP", First)],
    ),
    row("pe.recarregar", 1, "Recarregar", "Recarrega a arma.", b'R', &[("RELOAD", First)]),
    row("pe.golpe_leve", 1, "Golpe leve", "Soco ou golpe rápido.", b'R', &[("MELEE_ATTACK_LIGHT", First)]),
    row("pe.golpe_forte", 1, "Golpe forte", "Golpe com mais força (o X do controle, como o recarregar).", b'R', &[("MELEE_ATTACK_HEAVY", First), ("MELEE_ATTACK", First)]),
    row("pe.bloquear", 1, "Contra-atacar", "Devolve o golpe na briga (o A do controle).", SPACE, &[("MELEE_COUNTER", First)]),
    row("pe.protegerse", 1, "Proteger-se", "Entra e sai da cobertura; também os avisos do RB do controle (beber, usar o que está na mão).", b'Q', &[("COVER", First)]),
    row("pe.agachar", 1, "Agachar", "Agacha e anda escondido; também os avisos do B do controle.", LCTRL, &[("DUCK", First)]),
    row("pe.olhar_tras", 1, "Olhar para trás", "Vira a câmera para trás enquanto segura.", b'C', &[("LOOK_BEHIND", First)]),
    row("pe.camera", 1, "Trocar câmera", "Muda a distância da câmera.", b'V', &[("NEXT_CAMERA", First)]),
    row("pe.ombro", 1, "Trocar o ombro", "Passa a câmera para o outro ombro.", b'X', &[("SWITCH_SHOULDER", First)]),
    row("pe.detonar", 1, "Detonar explosivos", "Detona os explosivos colocados.", b'G', &[("DETONATE", First)]),
    row(
        "pe.acao_secundaria",
        1,
        "Interação negativa",
        "A outra opção dos avisos: provocar, recusar, empurrar, opções de loja (o X do controle).",
        b'R',
        &[("CONTEXT_X", First)],
    ),
    row(
        "pe.interacao_positiva",
        1,
        "Interação positiva",
        "Cumprimenta e acalma quem está na mira de interação (o A do controle).",
        SPACE,
        &[("INTERACT_LOCKON_POS", First)],
    ),
    row("pe.vender", 1, "Vender", "Vende na loja.", b'G', &[("SHOP_SELL", First)]),
    row("pe.menu_jogador", 1, "Menu do jogador", "Abre o menu do jogador.", b'L', &[("PLAYER_MENU", First)]),
    row(
        "pe.roda",
        1,
        "Roda de armas e itens",
        "Segure para abrir a roda de armas e itens (só a roda; guardar a arma fica no H).",
        TAB,
        &[("OPEN_WHEEL_MENU", First)],
    ),
    row(
        "pe.roda_proxima",
        1,
        "Próxima roda",
        "Com a roda aberta, passa para a outra: armas ou itens.",
        b'R',
        &[("HUD_QUICK_SELECT_NEXT_WHEEL", First), ("SELECT_NEXT_WHEEL", First)],
    ),
    row("pe.roda_item_proximo", 1, "Próximo item da roda", "Com a roda aberta, passa para o próximo item.", b'E', &[("HUD_QUICK_SELECT_NEXT_ITEM", First)]),
    row("pe.roda_item_anterior", 1, "Item anterior da roda", "Com a roda aberta, volta para o item anterior.", b'Q', &[("HUD_QUICK_SELECT_PREV_ITEM", First)]),
    row(
        "pe.uso_rapido",
        1,
        "Usar item rápido",
        "Usa na hora o item de cura (o X da roda).",
        b'I',
        &[("QUICK_USE_ITEM", First), ("HUD_QUICK_SELECT_QUICK_USE_PRIMARY", First)],
    ),
    row("pe.uso_rapido2", 1, "Usar o outro item rápido", "Usa na hora o outro item da roda (o Y da roda).", b'U', &[("HUD_QUICK_SELECT_QUICK_USE_SECONDARY", First)]),
    row("pe.menu_opcao", 1, "Opção do menu", "A opção extra dos menus do jogo (o X do controle).", SPACE, &[("GAME_MENU_OPTION", First)]),
    row("pe.menu_opcao2", 1, "Outra opção do menu", "A segunda opção extra dos menus do jogo (o Y do controle).", b'F', &[("GAME_MENU_EXTRA_OPTION", First)]),
    row("pe.menu_aba2_proxima", 1, "Próxima aba secundária", "Nos menus, passa para a próxima aba de dentro.", b'X', &[("GAME_MENU_TAB_RIGHT_SECONDARY", First)]),
    row("pe.menu_aba2_anterior", 1, "Aba secundária anterior", "Nos menus, volta para a aba de dentro anterior.", b'Z', &[("GAME_MENU_TAB_LEFT_SECONDARY", First)]),
    row("pe.trocar_personagem", 1, "Trocar de personagem", "Segure para abrir a troca e aperte Q para alternar entre Jason e Lucia. Segurar e soltar chama o outro para ajudar (a seta direita do controle).", LALT, &[("SHOW_SWITCH_CHARACTER", First)]),
    row("pe.bloquear_golpe", 1, "Bloquear", "Bloqueia ou apara um golpe na luta (o Espaço do GTA V).", SPACE, &[("MELEE_BLOCK", First)]),
    row("pe.mergulhar", 1, "Mergulhar", "Mergulha para o lado ou na água (o Espaço do GTA V).", SPACE, &[("DIVE", First)]),
    row("pe.foco", 1, "Foco", "Usa o Foco, a habilidade especial (o Caps Lock do GTA V).", CAPS, &[("SPECIAL_ABILITY", First)]),
    row("pe.celular", 1, "Celular", "Pega o celular (o botão do meio do mouse do GTA V).", MMB, &[("PHONE", First)]),
    row("pe.mapa", 1, "Mapa", "Abre o mapa (o M do RDR2).", b'M', &[("MAP", First)]),
    row("pe.contexto2", 1, "Ação do lugar 2", "A segunda ação que o lugar oferece (a seta esquerda do controle, como o trocar o ombro).", b'X', &[("CONTEXT_SECONDARY", First)]),
    row("pe.arma_especial", 1, "Ação da arma", "A ação especial da arma na mão (a seta direita do controle).", b'G', &[("WEAPON_SPECIAL_TWO", First)]),
    row("pe.pular_cena", 1, "Pular cena", "Pula a cena, onde o jogo deixa (o Espaço do GTA V).", SPACE, &[("SKIP_CUTSCENE", First)]),
    row(
        "pe.guardar_arma",
        1,
        "Guardar a arma e pegar itens",
        "Saca ou guarda a arma, pega itens do chão e abre o porta-malas (o LB do controle num toque).",
        b'H',
        &[("TOGGLE_HOLSTER", First), ("PICKUP", First)],
    ),
    row("pe.troca_rapida", 1, "Arma anterior", "Volta para a arma usada antes (o Y do controle longe de carros e avisos).", b'1', &[("QUICK_SWAP_WEAPON", First)]),
    row(
        "veiculo.acelerar",
        2,
        "Acelerar",
        "Acelera carros, motos e caminhões.",
        b'W',
        &[("VEH_ACCELERATE", First), ("VEH_CAR_ACCELERATE", First)],
    ),
    row("veiculo.frear", 2, "Frear e dar ré", "Freia; parado, dá ré.", b'S', &[("VEH_BRAKE", First), ("VEH_CAR_BRAKE", First)]),
    row(
        "veiculo.esquerda",
        2,
        "Virar à esquerda",
        "Vira para a esquerda: volante, guidão da moto e da bicicleta.",
        b'A',
        &[("VEH_MOVE_LR", First), ("VEH_MOVE_LEFT_ONLY", First), ("VEH_CAR_TURN_LR", First), ("VEH_CAR_TURN_LEFT_ONLY", First)],
    ),
    row(
        "veiculo.direita",
        2,
        "Virar à direita",
        "Vira para a direita: volante, guidão da moto e da bicicleta.",
        b'D',
        &[("VEH_MOVE_LR", Second), ("VEH_MOVE_RIGHT_ONLY", First), ("VEH_CAR_TURN_LR", Second), ("VEH_CAR_TURN_RIGHT_ONLY", First)],
    ),
    row("veiculo.freio_de_mao", 2, "Freio de mão", "Puxa o freio de mão.", SPACE, &[("VEH_HANDBRAKE", First)]),
    row("veiculo.turbo", 2, "Turbo", "Usa o turbo, nos veículos que têm.", SHIFT, &[("VEH_CAR_BOOST", First)]),
    row("veiculo.buzina", 2, "Buzina", "Toca a buzina (o E do GTA V).", b'E', &[("VEH_HORN", First)]),
    row("veiculo.farois", 2, "Faróis", "Liga e desliga os faróis (o H do GTA V).", b'H', &[("VEH_HEADLIGHT", First)]),
    row("veiculo.radio_proxima", 2, "Próxima rádio", "Muda para a próxima estação de rádio.", PERIOD, &[("VEH_NEXT_RADIO", First)]),
    row("veiculo.radio_anterior", 2, "Rádio anterior", "Volta para a estação de rádio anterior.", COMMA, &[("VEH_PREV_RADIO", First)]),
    row("veiculo.sair", 2, "Sair do veículo", "Sai do veículo (o F do GTA V, a mesma tecla de entrar).", b'F', &[("VEH_EXIT", First)]),
    row("veiculo.recarregar", 2, "Recarregar", "Recarrega a arma dentro do veículo (o X do controle).", b'R', &[("VEH_RELOAD", First)]),
    row("veiculo.abaixar", 2, "Abaixar-se", "Abaixa a cabeça no veículo (o X do GTA V).", b'X', &[("VEH_DUCK", First)]),
    row("veiculo.capota", 2, "Capota", "Abre e fecha a capota (o H do GTA V, segurando).", b'H', &[("VEH_ROOF", First)]),
    row("veiculo.pular", 2, "Pular", "Pula com o veículo, nos que pulam (o Espaço do GTA V).", SPACE, &[("VEH_JUMP", First)]),
    row("veiculo.trocar_banco", 2, "Trocar de banco", "Passa para o outro banco (o H do GTA V).", b'H', &[("VEH_SHUFFLE", First)]),
    row("veiculo.gancho", 2, "Gancho", "Usa o gancho, nos veículos que têm (o E do GTA V).", b'E', &[("VEH_GRAPPLING_HOOK", First)]),
    row("veiculo.faixa_proxima", 2, "Próxima música", "Pula a música da rádio (o = do GTA V).", EQUALS, &[("VEH_NEXT_RADIO_TRACK", First)]),
    row("veiculo.faixa_anterior", 2, "Música anterior", "Volta a música da rádio (o - do GTA V).", MINUS, &[("VEH_PREV_RADIO_TRACK", First)]),
    row("veiculo.soltar", 2, "Soltar carga", "Solta o que o veículo leva (o X do GTA V).", b'X', &[("VEH_DROP_PROJECTILE", First)]),
    row("bicicleta.pedalar", 3, "Pedalar", "Pedala. Para virar, as teclas de virar do Veículo.", b'W', &[("VEH_PUSHBIKE_PEDAL", First)]),
    row("bicicleta.frear", 3, "Frear", "Usa o freio de trás.", b'S', &[("VEH_PUSHBIKE_REAR_BRAKE", First)]),
    row("bicicleta.rapido", 3, "Pedalar mais rápido", "Pedala com força (o Caps Lock do GTA V).", CAPS, &[("VEH_PUSHBIKE_SPRINT", First)]),
    row("bicicleta.pular", 3, "Pular", "Dá um pulo com a bicicleta.", SPACE, &[("VEH_PUSHBIKE_JUMP", First)]),
    row("bicicleta.freio_frente", 3, "Freio da frente", "Usa o freio da frente (o Q do GTA V).", b'Q', &[("VEH_PUSHBIKE_FRONT_BRAKE", First)]),
    row(
        "ar.acelerar",
        4,
        "Acelerar",
        "Aumenta a força do motor; no helicóptero, sobe.",
        b'W',
        &[("VEH_PLANE_THROTTLE_UP", First), ("VEH_FLY_THROTTLE_UP", First)],
    ),
    row(
        "ar.desacelerar",
        4,
        "Desacelerar",
        "Diminui a força do motor; no helicóptero, desce.",
        b'S',
        &[("VEH_PLANE_THROTTLE_DOWN", First), ("VEH_FLY_THROTTLE_DOWN", First)],
    ),
    row(
        "ar.leme_esquerda",
        4,
        "Leme para a esquerda",
        "Gira o nariz para a esquerda.",
        b'A',
        &[("VEH_PLANE_YAW_LEFT", First), ("VEH_FLY_YAW_LEFT", First)],
    ),
    row(
        "ar.leme_direita",
        4,
        "Leme para a direita",
        "Gira o nariz para a direita.",
        b'D',
        &[("VEH_PLANE_YAW_RIGHT", First), ("VEH_FLY_YAW_RIGHT", First)],
    ),
    row(
        "ar.inclinar_esquerda",
        4,
        "Inclinar para a esquerda",
        "Inclina as asas ou o helicóptero para a esquerda.",
        NUM_4,
        &[("VEH_PLANE_ROLL_LR", First), ("VEH_PLANE_ROLL_LEFT_ONLY", First), ("VEH_FLY_ROLL_LR", First), ("VEH_FLY_ROLL_LEFT_ONLY", First)],
    ),
    row(
        "ar.inclinar_direita",
        4,
        "Inclinar para a direita",
        "Inclina as asas ou o helicóptero para a direita.",
        NUM_6,
        &[
            ("VEH_PLANE_ROLL_LR", Second),
            ("VEH_PLANE_ROLL_RIGHT_ONLY", First),
            ("VEH_FLY_ROLL_LR", Second),
            ("VEH_FLY_ROLL_RIGHT_ONLY", First),
        ],
    ),
    row(
        "ar.nariz_cima",
        4,
        "Nariz para cima",
        "Levanta o nariz.",
        NUM_5,
        &[("VEH_PLANE_PITCH_UD", Second), ("VEH_PLANE_PITCH_UP_ONLY", First), ("VEH_FLY_PITCH_UD", Second), ("VEH_FLY_PITCH_UP_ONLY", First)],
    ),
    row(
        "ar.nariz_baixo",
        4,
        "Nariz para baixo",
        "Abaixa o nariz.",
        NUM_8,
        &[
            ("VEH_PLANE_PITCH_UD", First),
            ("VEH_PLANE_PITCH_DOWN_ONLY", First),
            ("VEH_FLY_PITCH_UD", First),
            ("VEH_FLY_PITCH_DOWN_ONLY", First),
        ],
    ),
    row("ar.alvo_esquerda", 4, "Alvo à esquerda", "Escolhe o alvo à esquerda (o 7 do teclado numérico do GTA V).", NUM_7, &[("VEH_FLY_SELECT_TARGET_LEFT", First)]),
    row("ar.alvo_direita", 4, "Alvo à direita", "Escolhe o alvo à direita (o 9 do teclado numérico do GTA V).", NUM_9, &[("VEH_FLY_SELECT_TARGET_RIGHT", First)]),
    row("ar.voo_vertical", 4, "Voo vertical", "Liga e desliga o voo vertical (o E do GTA V).", b'E', &[("VEH_FLY_VERTICAL_FLIGHT_MODE", First)]),
    row("ar.atirar", 4, "Atirar", "Atira com as armas do helicóptero (o botão direito do GTA V).", RMB, &[("VEH_FLY_ATTACK", First)]),
    row("barco.acelerar", 5, "Acelerar", "Acelera o barco.", b'W', &[("VEH_BOAT_ACCELERATE", First)]),
    row("barco.re", 5, "Dar ré", "Freia; parado, dá ré.", b'S', &[("VEH_BOAT_BRAKE", First)]),
    row(
        "barco.esquerda",
        5,
        "Virar à esquerda",
        "Vira o barco para a esquerda.",
        b'A',
        &[("VEH_BOAT_TURN_LR", First), ("VEH_BOAT_TURN_LEFT_ONLY", First)],
    ),
    row(
        "barco.direita",
        5,
        "Virar à direita",
        "Vira o barco para a direita.",
        b'D',
        &[("VEH_BOAT_TURN_LR", Second), ("VEH_BOAT_TURN_RIGHT_ONLY", First)],
    ),
    row("paraquedas.abrir", 6, "Abrir o paraquedas", "Abre o paraquedas em queda livre (o A do controle).", SPACE, &[("PARACHUTE_DEPLOY", First)]),
    row("paraquedas.soltar", 6, "Soltar o paraquedas", "Solta o paraquedas (o F do GTA V).", b'F', &[("PARACHUTE_DETACH", First)]),
    row("paraquedas.fumaca", 6, "Fumaça", "Solta o rastro de fumaça (o X do GTA V).", b'X', &[("PARACHUTE_SMOKE", First)]),
    row("paraquedas.freio_esquerda", 6, "Frear à esquerda", "Puxa o lado esquerdo (o Q do GTA V).", b'Q', &[("PARACHUTE_BRAKE_LEFT", First)]),
    row("paraquedas.freio_direita", 6, "Frear à direita", "Puxa o lado direito (o E do GTA V).", b'E', &[("PARACHUTE_BRAKE_RIGHT", First)]),
    row("paraquedas.frente", 6, "Inclinar para a frente", "Desce mais rápido (o W do GTA V).", b'W', &[("PARACHUTE_PITCH_UD", First), ("PARACHUTE_PITCH_UP_ONLY", First)]),
    row("paraquedas.tras", 6, "Inclinar para trás", "Plana mais devagar (o S do GTA V).", b'S', &[("PARACHUTE_PITCH_UD", Second), ("PARACHUTE_PITCH_DOWN_ONLY", First)]),
    row("paraquedas.esquerda", 6, "Virar à esquerda", "Vira para a esquerda (o A do GTA V).", b'A', &[("PARACHUTE_TURN_LR", First), ("PARACHUTE_TURN_LEFT_ONLY", First)]),
    row("paraquedas.direita", 6, "Virar à direita", "Vira para a direita (o D do GTA V).", b'D', &[("PARACHUTE_TURN_LR", Second), ("PARACHUTE_TURN_RIGHT_ONLY", First)]),
];
const N: usize = ROWS.len();

/// The rows' keys now, read from the file once.
fn keys() -> &'static [AtomicU8; N] {
    static KEYS: OnceLock<[AtomicU8; N]> = OnceLock::new();
    KEYS.get_or_init(|| {
        let keys: [AtomicU8; N] = std::array::from_fn(|i| AtomicU8::new(ROWS[i].key));
        if let Some(path) = file()
            && let Ok(text) = std::fs::read_to_string(&path)
        {
            let read = read_file(&text);
            for &(i, k) in &read {
                keys[i].store(k, Relaxed);
            }
            tracing::info!(path = %path.display(), changed = read.len(), "the keyboard's layout: keys read");
        }
        keys
    })
}

/// The gamepad control whose icon the title shows for each row's input (its
/// own pad binding, seen with `~INPUT_<name>~` in the keys' tab, run A11), in
/// [`ROWS`]' order; `None` where it shows none, or one we do not tell apart.
/// The prompts' key caps are drawn for these controls ([`super::prompt_keys`]).
pub(crate) const PADS: [Option<PadControl>; ROWS.len()] = {
    use PadControl as C;
    [
        // A pé
        Some(C::LeftStickUp),
        Some(C::LeftStickDown),
        Some(C::LeftStickLeft),
        Some(C::LeftStickRight),
        Some(C::LeftStick),
        Some(C::A),
        Some(C::RightTrigger),
        Some(C::LeftTrigger),
        Some(C::Y),
        Some(C::Y),
        None,
        Some(C::X),
        Some(C::X),
        Some(C::X),
        None,
        Some(C::RightShoulder),
        Some(C::B),
        Some(C::RightStick),
        Some(C::X),
        None,
        Some(C::Right),
        Some(C::X),
        None,
        None,
        None,
        Some(C::LeftShoulder),
        Some(C::RightShoulder),
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        Some(C::A),
        Some(C::RightShoulder),
        Some(C::LeftStick),
        Some(C::Up),
        Some(C::View),
        Some(C::Left),
        Some(C::Right),
        Some(C::A),
        Some(C::LeftShoulder),
        Some(C::Y),
        // Veículo
        Some(C::RightTrigger),
        Some(C::LeftTrigger),
        Some(C::LeftStickLeft),
        Some(C::LeftStickRight),
        Some(C::A),
        Some(C::B),
        Some(C::LeftStick),
        Some(C::Right),
        None,
        None,
        Some(C::Y),
        Some(C::X),
        Some(C::B),
        Some(C::Right),
        Some(C::A),
        Some(C::Left),
        Some(C::Right),
        None,
        None,
        Some(C::A),
        // Bicicleta
        None,
        Some(C::RightShoulder),
        None,
        Some(C::B),
        Some(C::LeftTrigger),
        // Avião e helicóptero
        Some(C::RightTrigger),
        Some(C::LeftTrigger),
        Some(C::X),
        Some(C::B),
        Some(C::LeftStickLeft),
        Some(C::LeftStickRight),
        Some(C::LeftStickUp),
        Some(C::LeftStickDown),
        Some(C::LeftShoulder),
        Some(C::RightShoulder),
        Some(C::Right),
        Some(C::RightShoulder),
        // Barco
        Some(C::RightTrigger),
        Some(C::LeftTrigger),
        Some(C::LeftStickLeft),
        Some(C::LeftStickRight),
        // Paraquedas
        Some(C::A),
        Some(C::Y),
        Some(C::A),
        Some(C::LeftTrigger),
        Some(C::RightTrigger),
        Some(C::LeftStickUp),
        Some(C::LeftStickDown),
        Some(C::LeftStickLeft),
        Some(C::LeftStickRight),
    ]
};

/// The key of row `i` now.
pub(crate) fn key(i: usize) -> u8 {
    keys().get(i).map_or(0, |k| k.load(Relaxed))
}

/// Whether some row has `vk` now.
pub(crate) fn has(vk: u8) -> bool {
    let vk = row_key(vk);
    keys().iter().any(|k| k.load(Relaxed) == vk)
}

/// The two codes of the record of the input `name` now: the first part's
/// key and the second's, or `none` where no row is that part.
pub(crate) fn codes(name: &str, none: u32) -> (u32, u32) {
    let mut codes = (none, none);
    for (i, r) in ROWS.iter().enumerate() {
        for &(input, part) in r.uses {
            if input == name {
                let k = u32::from(title_code(key(i)));
                match part {
                    First => codes.0 = k,
                    Second => codes.1 = k,
                }
            }
        }
    }
    codes
}

/// The rows whose key changed and whose inputs are not yet told, as bits.
static TOLD: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];
/// Each change of a key or of the capture, counted (the menu's texts follow).
static VERSION: AtomicU32 = AtomicU32::new(0);
/// The row being captured, plus one (0: none).
static CAPTURE: AtomicUsize = AtomicUsize::new(0);
/// The key that ended a capture, until it is let go (it goes nowhere).
static SWALLOWED: AtomicU8 = AtomicU8::new(0);

/// Whether `vk` ended a capture and is still held.
pub(crate) fn swallowed(vk: u8) -> bool {
    vk != 0 && SWALLOWED.load(Acquire) == vk
}

/// `vk` was let go.
pub(crate) fn released(vk: u8) {
    let _ = SWALLOWED.compare_exchange(vk, 0, AcqRel, Relaxed);
}

/// How many changes there have been (keys and captures).
pub(crate) fn version() -> u32 {
    VERSION.load(Acquire)
}

/// The row being captured.
pub(crate) fn capturing() -> Option<usize> {
    CAPTURE.load(Acquire).checked_sub(1)
}

/// Starts capturing row `i`'s key.
pub(crate) fn capture(i: usize) {
    if i < N {
        CAPTURE.store(i + 1, Release);
        VERSION.fetch_add(1, AcqRel);
        tracing::info!(row = ROWS[i].id, "the keyboard's layout: waiting for a key");
    }
}

/// Keys that cannot be a row's: the menus' own and the layer's.
fn kept(vk: u8) -> bool {
    matches!(vk, 0x08 | 0x0D | ESCAPE | 0x25..=0x28 | 0x70..=0x7B | 0x5B | 0x5C) || vk < 0x08
}

/// What a key pressed while capturing does: Esc leaves the row as it was,
/// a key of the menus' or the layer's is not taken (the capture goes on),
/// any other becomes the row's. Whether the capture is over.
pub(crate) fn pressed(vk: u8) -> bool {
    let Some(i) = capturing() else { return true };
    if vk == ESCAPE {
        SWALLOWED.store(vk, Release);
        CAPTURE.store(0, Release);
        VERSION.fetch_add(1, AcqRel);
        tracing::info!(row = ROWS[i].id, "the keyboard's layout: capture left");
        return true;
    }
    if kept(vk) {
        return false;
    }
    SWALLOWED.store(vk, Release);
    choose(i, row_key(vk));
    true
}

/// A mouse button (its virtual key) pressed while capturing, from the
/// menu's cursor: it becomes the row's key, as a key would.
pub(crate) fn pressed_mouse(vk: u8) -> bool {
    let Some(i) = capturing() else { return false };
    if !MOUSE_AS_KEY.iter().any(|m| m.0 == vk) {
        return false;
    }
    choose(i, vk);
    true
}

/// Row `i` gets the key `vk`; the capture is over.
fn choose(i: usize, vk: u8) {
    let was = keys()[i].swap(vk, AcqRel);
    CAPTURE.store(0, Release);
    TOLD[i / 64].fetch_or(1 << (i % 64), AcqRel);
    VERSION.fetch_add(1, AcqRel);
    tracing::info!(row = ROWS[i].id, was = format_args!("{was:#04x}"), now = format_args!("{vk:#04x}"), "the keyboard's layout: key chosen");
    save();
}

/// The rows changed since last asked (their inputs' actions follow them).
pub(crate) fn take_changed() -> u128 {
    u128::from(TOLD[0].swap(0, AcqRel)) | u128::from(TOLD[1].swap(0, AcqRel)) << 64
}

/// Where the keys are kept (none in tests).
fn file() -> Option<PathBuf> {
    data_file("teclas.txt")
}

/// A file of the layer's data folder (`VICTORY_DATA_DIR`, else
/// `%LOCALAPPDATA%\WelcomeToVice`); none in tests.
pub(crate) fn data_file(name: &str) -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    let dir = std::env::var_os("VICTORY_DATA_DIR")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("WelcomeToVice")))?;
    Some(dir.join(name))
}

/// The rows' keys in the file's text: `id=0x57`, one per line; unknown ids,
/// bad codes and keys that cannot be a row's are skipped.
fn read_file(text: &str) -> Vec<(usize, u8)> {
    text.lines()
        .filter_map(|l| {
            let (id, code) = l.split_once('=')?;
            let i = ROWS.iter().position(|r| r.id == id.trim())?;
            let code = code.trim();
            let vk = u8::from_str_radix(code.strip_prefix("0x").or_else(|| code.strip_prefix("0X"))?, 16).ok()?;
            (!kept(vk) || MOUSE_AS_KEY.iter().any(|m| m.0 == vk)).then_some((i, vk))
        })
        .collect()
}

fn file_text() -> String {
    file_text_of(key)
}

/// The file's text for the keys `key` gives: only the rows whose key is
/// not their own (10/12: a file that kept every row held the keys of the
/// day it was written, his E to enter a car after the rows took GTA V's F).
fn file_text_of(key: impl Fn(usize) -> u8) -> String {
    let mut text = String::from("# Welcome to Vice: as teclas trocadas (Configurações > Mapeamento de teclas); as outras são as de fábrica.\n");
    for (i, r) in ROWS.iter().enumerate() {
        if key(i) != r.key {
            text.push_str(&format!("{}=0x{:02x}\n", r.id, key(i)));
        }
    }
    text
}

/// Writes the keys down (on a thread of its own: called on the title's).
fn save() {
    static SAVING: Mutex<()> = Mutex::new(());
    let Some(path) = file() else { return };
    let text = file_text();
    std::thread::spawn(move || {
        let _one = SAVING.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        match std::fs::write(&path, text) {
            Ok(()) => tracing::info!(path = %path.display(), "the keyboard's layout: keys written"),
            Err(error) => tracing::warn!(path = %path.display(), %error, "the keyboard's layout: keys not written"),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_read_as_written() {
        // Only the rows changed are written: none, then the jump's.
        assert!(read_file(&file_text_of(|i| ROWS[i].key)).is_empty());
        let jump = ROWS.iter().position(|r| r.id == "pe.pular").unwrap_or(0);
        let text = file_text_of(|i| if i == jump { b'Q' } else { ROWS[i].key });
        assert_eq!(read_file(&text), vec![(jump, b'Q')]);
        // A file of every row (as before 10/12) is still read whole.
        let every: String = ROWS.iter().map(|r| format!("{}=0x{:02x}\n", r.id, r.key)).collect();
        let read = read_file(&every);
        assert_eq!(read.len(), N);
        assert!(read.iter().all(|&(i, k)| ROWS[i].key == k));
        assert_eq!(read_file("pe.pular=0x51\nnada=0x41\npe.correr=zz\npe.frente=0x1b\n"), vec![(5, 0x51)]);
    }

    #[test]
    fn ids_are_unique_and_groups_known() {
        let mut ids: Vec<&str> = ROWS.iter().map(|r| r.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), N);
        assert!(ROWS.iter().all(|r| (1..=GROUPS.len()).contains(&r.group)));
        assert!(ROWS.iter().all(|r| !kept(r.key) || MOUSE_AS_KEY.iter().any(|m| m.0 == r.key)));
    }

    #[test]
    fn a_mouse_button_is_a_key_of_its_own_to_the_title() {
        assert_eq!(title_code(LMB), 0x7C);
        assert_eq!(row_key(0x7D), RMB);
        assert_eq!(title_code(b'W'), b'W');
        assert_eq!(codes("ATTACK", 0), (0x7C, 0));
        assert!(has(0x7C) && has(LMB));
        assert_eq!(read_file("pe.atirar=0x02
pe.mirar=0x01
"), vec![(6, RMB), (7, LMB)]);
    }
}
