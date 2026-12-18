//! Welcome to Vice (17/12): the F1 menu's texts in Brazilian Portuguese, when
//! the player's language is (`larp_core::i18n`, from Windows'). The menu is
//! written in English; each text is looked up here by its English, and one
//! not here stays English.

/// Whether the menu speaks Portuguese.
pub(super) fn portuguese() -> bool {
    larp_core::i18n::language() == "pt-BR"
}

/// `en` in the player's language.
pub(super) fn t(en: &str) -> &str {
    if portuguese() { text(en).unwrap_or(en) } else { en }
}

/// A value as a row shows it ("on", "auto (1.5s)", "75 deg"), its words in
/// the player's language.
pub(super) fn value(en: &str) -> String {
    if !portuguese() {
        return en.to_owned();
    }
    if let Some(whole) = text(en) {
        return whole.to_owned();
    }
    let mut out = String::with_capacity(en.len());
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String| {
        if !word.is_empty() {
            out.push_str(word_of(word).unwrap_or(word));
            word.clear();
        }
    };
    for c in en.chars() {
        if c.is_alphanumeric() || c == '.' || c == '-' {
            word.push(c);
        } else {
            flush(&mut word, &mut out);
            out.push(c);
        }
    }
    flush(&mut word, &mut out);
    out
}

fn word_of(en: &str) -> Option<&'static str> {
    Some(match en {
        "on" => "ligado",
        "off" => "desligado",
        "auto" => "automático",
        "default" => "padrão",
        "deg" => "graus",
        "none" => "nenhuma",
        "keys" => "teclas",
        "small" => "pequeno",
        "medium" => "médio",
        "large" => "grande",
        "tap" => "toque",
        "hold" => "segurar",
        "holda" => "segurar A",
        "click" => "clique",
        "fixed" => "fixado",
        _ => return None,
    })
}

#[rustfmt::skip]
fn text(en: &str) -> Option<&'static str> {
    Some(match en {
        // The title and the pages.
        "Settings" => "Configurações",
        "Game" => "Jogo",
        "Controls" => "Controles",
        "Keys" => "Teclas",
        "Pill" => "Pílula",
        "Limiter:" => "Limite:",
        "Camera and the city's people and traffic. Picture: game Settings > Graphics." => "Câmera, pessoas e trânsito da cidade. Imagem: Configurações do jogo > Gráficos.",
        "The performance pill (F3 or F9) and its alerts." => "A pílula de desempenho (F3 ou F9) e os seus avisos.",
        "Mouse, aiming, driving and button prompts." => "Mouse, mira, direção e os ícones dos botões.",
        "Each action's key or mouse button (Enter to change)." => "A tecla ou o botão do mouse de cada ação (Enter para trocar).",
        // The hints.
        "Up/Down move   Left/Right page   A/Enter change   B/Esc close   F1 hide" => "Setas: mover e trocar de página   A/Enter trocar   B/Esc fechar   F1 esconder",
        "Up/Down move  Left/Right tab  Enter edit/rebind  Esc close  F1 hide" => "Setas: mover e trocar de página   Enter trocar   Esc fechar   F1 esconder",
        "Left/Right choose   A/Enter set   B/Esc cancel" => "Esquerda/Direita escolher   A/Enter confirmar   B/Esc cancelar",
        "Left/Right adjust   Down reset   A/Enter save   B/Esc cancel" => "Esquerda/Direita ajustar   Baixo: padrão   A/Enter salvar   B/Esc cancelar",
        "Press key or Mouse1-5   Esc cancel   Delete clear" => "Aperte uma tecla ou Mouse1-5   Esc cancela   Delete limpa",
        // When a change takes effect.
        "now" => "na hora",
        "now, resets" => "na hora",
        "next start" => "ao reabrir",
        "rebind" => "trocar",
        "environment" => "variável",
        "listening" => "esperando",
        "[ Press key... ]" => "[ Aperte uma tecla... ]",
        "Takes effect at once." => "Vale na hora.",
        "Takes effect at once: the title makes its renderer's resources again." => "Vale na hora: o jogo refaz a imagem.",
        "This run:" => "Agora no jogo:",
        "No hooks for this build: the title's settings are not changed." => "Sem ganchos para esta versão do jogo: nada muda aqui.",
        "Could not save settings.ini. Check file access and try again." => "Não foi possível salvar o settings.ini. Confira o acesso ao arquivo e tente de novo.",
        // The game's page.
        "First-person view" => "Visão em primeira pessoa",
        "Switches to the character's view on foot and while driving. F7 also toggles it. Game build 1.0.2.1 only." => "A visão dos olhos do personagem, a pé e dirigindo. O F7 também liga e desliga.",
        "First-person FOV" => "Campo de visão (primeira pessoa)",
        "Base horizontal field of view at 16:9. Zoom still works." => "O campo de visão horizontal em 16:9. O zoom continua funcionando.",
        "Game default" => "Padrão do jogo",
        "[Reset]" => "[Padrão]",
        "Crowd density" => "Pessoas na rua",
        "Scales ambient pedestrian and scenario spawn density live (0% to 150%) to cut CPU AI and draw load (1.0.2.1)." => "Quantas pessoas aparecem na rua (0% a 150%). Menos pessoas aliviam o processador e a placa.",
        "Traffic density" => "Carros na rua",
        "Scales road and parked vehicle spawn density live (0% to 150%) to cut CPU simulation and draw load (1.0.2.1)." => "Quantos carros aparecem andando e estacionados (0% a 150%). Menos carros aliviam o processador e a placa.",
        // The pill's page.
        "Performance overlay size" => "Tamanho da pílula",
        "Resize the F9 performance overlay and its text. Large sizes shrink to fit the screen." => "O tamanho da pílula de desempenho (F3 ou F9) e do seu texto.",
        "Perf Alerts" => "Avisos de desempenho",
        "Auto warns only when VRAM, memory or shader compiling hurts FPS (F11 hides it). Always shows what limits FPS at the top. Off: none." => "Avisa quando a memória da placa, a RAM ou a preparação de shaders derrubam o FPS (F11 esconde). Desligado: nenhum aviso.",
        // The controls' page.
        "Live Mouse & Keyboard (set in-game Controls preset to Classic)." => "Mouse e teclado ao vivo (no jogo, use a predefinição de controles Clássica).",
        "Aim sensitivity" => "Sensibilidade da mira",
        "1:1 native mouse sensitivity (rad/count). Hotkeys: [ / ] adjust live." => "Sensibilidade do mouse 1:1 ao mirar. Atalhos: [ e ] ajustam na hora.",
        "Stick sensitivity" => "Sensibilidade do analógico",
        "Mouse-to-right-stick speed (used on weapon wheel and Alt RightStickMouse)." => "A velocidade do mouse como analógico direito (roda de armas e Alt).",
        "Invert Y" => "Inverter eixo Y",
        "Invert vertical 1:1 mouse aiming." => "Inverte o sobe e desce do mouse ao mirar.",
        "Sprint mode" => "Modo de corrida",
        "Optional Auto-Sprint mode: tap (auto-tap A), holda (hold A), click/hold (LS for Standard FPS)." => "Corrida automática: toque (aperta A sozinho), segurar A, clique ou segurar (L3).",
        "Keyboard driving" => "Dirigir pelo teclado",
        "W/S gas/brake or throttle, Shift/Ctrl lean or pitch, Space handbrake/boat jump, Q/E yaw, G gear. F5 toggles." => "W/S acelera e freia, Shift/Ctrl inclina, Espaço freio de mão, Q/E gira, G trem de pouso. O F5 liga e desliga.",
        "Vehicle auto-center" => "Câmera do veículo centraliza",
        "Vehicle follow camera: auto (1.5s mouse hold), off (never), or on (stock). F8 cycles live." => "A câmera volta para trás do veículo: automático (1,5 s parado), desligado ou ligado. O F8 troca.",
        "Native PC actions" => "Ações nativas do PC",
        "Direct PC native controls: wheel weapon switch, H headlights, G quick-throw, X shoulder, Ctrl dive, RMB car aim." => "Controles próprios do PC: roda troca arma, H faróis, G arremesso, X ombro, Ctrl mergulho, botão direito mira no carro.",
        "Wheel weapon switch" => "Roda do mouse troca arma",
        "Scroll wheel cycles weapons on foot and items inside Weapon Wheel (Map zoom and Menus unaffected)." => "A roda do mouse troca de arma a pé e na roda de armas (o mapa e os menus não mudam).",
        "Automatic controller layout" => "Botões automáticos",
        "Adapt on-foot keys to the controller layout. Turn off to send the buttons you mapped." => "Adapta as teclas a pé ao esquema do controle. Desligado: vale o que você mapeou.",
        "Button prompts" => "Ícones dos botões",
        "On-screen icon style: auto (PC key caps with bindings.ini), keys, xbox, or playstation." => "Os ícones na tela: automático (teclas do PC), teclas, Xbox ou PlayStation.",
        "Reset controls to defaults" => "Restaurar os controles",
        "Restore all default Mouse & Keyboard settings and bindings in bindings.ini." => "Volta todas as opções e teclas de mouse e teclado ao padrão (bindings.ini).",
        "press Enter" => "aperte Enter",
        "Applies immediately and saves to bindings.ini. Hotkeys: F5 on-foot, F6 cursor, F8 auto-center, [/] sens." => "Vale na hora e fica salvo no bindings.ini. Atalhos: F5 a pé, F6 cursor, F8 câmera, [ e ] sensibilidade.",
        "Press any keyboard key or Mouse1..Mouse5 to bind. Esc cancels; Delete clears." => "Aperte uma tecla ou Mouse1 a Mouse5. Esc cancela; Delete limpa.",
        "Applies immediately and saves to bindings.ini." => "Vale na hora e fica salvo no bindings.ini.",
        "Default:" => "Padrão:",
        "File:" => "Arquivo:",
        "Inactive: Mouse & Keyboard disabled (LARP_MNK=0, Enabled=0, or invalid bindings.ini)." => "Desligado: mouse e teclado do LARP fora (LARP_MNK=0, Enabled=0 ou bindings.ini com erro).",
        "Mouse & Keyboard inactive (check Enabled=1 or bindings.ini syntax)." => "Mouse e teclado desligados (confira Enabled=1 e o bindings.ini).",
        "Reset controls to defaults:" => "Controles restaurados:",
        "Could not reset bindings.ini:" => "Não foi possível restaurar o bindings.ini:",
        // The keys' page.
        "Move / Gas (LS Up)" => "Andar / Acelerar",
        "Move forward on foot, accelerate in vehicles when KeyboardDriving=1." => "Anda para a frente; no veículo acelera (com Dirigir pelo teclado).",
        "Back / Brake (LS Down)" => "Voltar / Frear",
        "Move backward on foot, brake/reverse in vehicles when KeyboardDriving=1." => "Anda para trás; no veículo freia e dá ré (com Dirigir pelo teclado).",
        "Strafe / Steer Left" => "Esquerda",
        "Strafe / Steer Right" => "Direita",
        "Left stick left." => "Analógico esquerdo para a esquerda.",
        "Left stick right." => "Analógico esquerdo para a direita.",
        "Auto-Sprint (Optional)" => "Correr (opcional)",
        "Optional dedicated sprint key while moving (uses SprintMode: tap/holda/click/hold). Default none since A = Shift, Enter." => "Tecla própria para correr (segue o Modo de corrida). Padrão: nenhuma, porque o A já é Shift e Enter.",
        "Shoot / Right Trigger" => "Atirar (RT)",
        "Hold O for half RT. Add Alt (RightStickMouse) outside paired prompts or in vehicles. Top-row 9/0 lower/raise. Release O to reset. Free keys only." => "Segure O para meio RT; 9 e 0 baixam e sobem. Solte o O para voltar.",
        "Aim / Left Trigger" => "Mirar (LT)",
        "Hold U for half LT. Add Alt (RightStickMouse) outside paired prompts or in vehicles. Top-row 7/8 lower/raise. Release U to reset. Free keys only." => "Segure U para meio LT; 7 e 8 baixam e sobem. Solte o U para voltar.",
        "Sprint / Confirm (A)" => "Correr / Confirmar (A)",
        "Xbox A button: sprint/run, swim faster, confirm in menus (Shift + Enter by default)." => "O botão A: correr, nadar mais rápido e confirmar nos menus.",
        "Reload / Cancel (B)" => "Recarregar / Voltar (B)",
        "Xbox B button (reload, cancel/back)." => "O botão B: recarregar e voltar.",
        "Jump / Melee (X)" => "Pular / Corpo a corpo (X)",
        "Xbox X button (jump, climb, boat jump, Auto Drive, Camera 1/2/3 on Hold Down, drive-by weapon switch)." => "O botão X: pular, escalar e trocar a arma no carro.",
        "Enter / Exit Vehicle (Y)" => "Entrar / Sair do veículo (Y)",
        "Xbox Y button." => "O botão Y.",
        "Weapon Wheel / Loadout (LB)" => "Roda de armas (LB)",
        "Xbox Left Bumper." => "O botão LB.",
        "Cover / Car Fire (RB)" => "Cobertura / Atirar do carro (RB)",
        "Xbox Right Bumper." => "O botão RB.",
        "Crouch / Gear (LS)" => "Agachar (L3)",
        "Crouch on foot. Driving uses Shift/Ctrl to lean. In flight dedicated pitch keys take priority." => "Agacha a pé. Dirigindo, Shift e Ctrl inclinam.",
        "Look Behind (RS)" => "Olhar para trás (R3)",
        "Xbox Right Stick click." => "O clique do analógico direito.",
        "Focus / Special (LS+RS)" => "Foco / Especial (L3+R3)",
        "1-button LS + RS press simultaneously." => "L3 e R3 juntos numa tecla.",
        "Pause / Menu (Start)" => "Pausa / Menu (Start)",
        "Open pause menu." => "Abre o menu de pausa.",
        "Map / View" => "Mapa (View)",
        "Sends the View button to open the map. For Quick Navigation, hold D-Pad Down and press Space to cycle cameras. Press F7 for first-person view." => "O botão View: abre o mapa. O F7 liga a primeira pessoa.",
        "D-Pad Up (Phone)" => "Direcional cima (celular)",
        "D-Pad Up / Cellphone." => "Direcional para cima: o celular.",
        "D-Pad Down" => "Direcional baixo",
        "Hold for Quick Navigation. Press Space while holding to cycle cameras." => "Segure para a navegação rápida; com Espaço troca a câmera.",
        "D-Pad Left" => "Direcional esquerda",
        "D-Pad Left / Vehicle Menu." => "Direcional para a esquerda: menu do veículo.",
        "D-Pad Right / Interact" => "Direcional direita / Interagir",
        "D-Pad Right / Context Interact / Partner Menu." => "Direcional para a direita: interagir e menu do parceiro.",
        "Horn" => "Buzina",
        "Sound the horn while driving. Ctrl and Shift are reserved for leaning by default." => "Buzina dirigindo.",
        "Driving Handbrake (A)" => "Freio de mão (A)",
        "Land-vehicle handbrake when KeyboardDriving=1 (boats keep Space=X to jump)." => "Freio de mão (com Dirigir pelo teclado; no barco o Espaço pula).",
        "Aircraft Yaw Left (X)" => "Avião: girar à esquerda (X)",
        "Yaw left in aircraft when KeyboardDriving=1 (Space fires RB when Q is yaw)." => "Gira o avião para a esquerda (com Dirigir pelo teclado).",
        "Aircraft Yaw Right (B)" => "Avião: girar à direita (B)",
        "Yaw right in aircraft when KeyboardDriving=1 (default E; Delete disables)." => "Gira o avião para a direita (com Dirigir pelo teclado).",
        "Aircraft Pitch Forward" => "Avião: bico para baixo",
        "Lower the nose. Bind both pitch directions to use forward/back for throttle." => "Abaixa o bico do avião.",
        "Aircraft Pitch Back" => "Avião: bico para cima",
        "Raise the nose. Clear either pitch direction to restore forward/back for pitch." => "Levanta o bico do avião.",
        "Aircraft Landing Gear (LS)" => "Avião: trem de pouso (L3)",
        "Toggle landing gear while piloting. This key takes priority over Quick Throw." => "Sobe e desce o trem de pouso.",
        "Vehicle Headlights (Native)" => "Faróis do veículo",
        "Native PC headlights toggle in cars without ducking (requires NativeActions=1)." => "Liga e desliga os faróis (com Ações nativas do PC).",
        "Quick Throw / Detonate" => "Arremesso rápido / Detonar",
        "Native PC quick-throw while aiming and detonate explosives (requires NativeActions=1)." => "Arremessa mirando e detona explosivos (com Ações nativas do PC).",
        "Switch Shoulder (Aiming)" => "Trocar de ombro (mirando)",
        "Native PC camera shoulder swap while aiming on foot without jumping (requires NativeActions=1)." => "Passa a câmera para o outro ombro ao mirar (com Ações nativas do PC).",
        "Swim Dive (Native)" => "Mergulhar",
        "Native PC underwater dive key while swimming (requires NativeActions=1)." => "Mergulha nadando (com Ações nativas do PC).",
        "Vehicle Drive-By Aim" => "Mirar do veículo",
        "Native PC car/boat drive-by aim without braking or opening Weapon Wheel (requires NativeActions=1)." => "Mira de dentro do carro ou barco sem frear (com Ações nativas do PC).",
        "Mouse -> Right Stick" => "Mouse como analógico direito",
        "Hold under NativeAim=1 for a steady 360-degree Right Stick with mouse (hotwiring/lockpicking/fishing)." => "Segure para o mouse virar o analógico direito (ligação direta, fechaduras, pesca).",
        "Right Stick Up (Minigame)" => "Analógico direito: cima",
        "Keyboard Right Stick up fallback. Hold the mouse right-stick modifier (default Alt) for full WASD in vehicles." => "O analógico direito para cima pelo teclado (minijogos).",
        "Right Stick Down (Minigame)" => "Analógico direito: baixo",
        "Keyboard Right Stick down fallback (hotwiring/lockpicking)." => "O analógico direito para baixo pelo teclado (minijogos).",
        "Right Stick Left (Minigame)" => "Analógico direito: esquerda",
        "Keyboard Right Stick left fallback (hotwiring/lockpicking)." => "O analógico direito para a esquerda pelo teclado (minijogos).",
        "Right Stick Right (Minigame)" => "Analógico direito: direita",
        "Keyboard Right Stick right fallback (hotwiring/lockpicking)." => "O analógico direito para a direita pelo teclado (minijogos).",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every key of the F1 menu has its Portuguese, and the texts fit.
    #[test]
    fn the_keys_have_their_portuguese() {
        for m in crate::modules::gameinput::mnk::CONTROLS {
            assert!(text(m.label).is_some(), "{}", m.label);
            assert!(text(m.about).is_some(), "{}", m.about);
        }
        assert_eq!(word_of("on"), Some("ligado"));
        assert!(text("Settings").is_some());
    }
}
