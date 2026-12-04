# WelcomeToVice

<p align="center">
  <img src="https://raw.githubusercontent.com/oliedevofc/WelcomeToVice/imagens/readme/01_por_do_sol.jpg" alt="Jason na varanda de casa, ao pôr do sol" width="100%">
</p>

Um fork do [VIctory](https://github.com/Marvisak/VIctory) para rodar um título
de Xbox Series no Windows, ajustado para **RTX 5070, Ryzen 7 7800X3D e 16 GB de
RAM**. Vem com um launcher que instala tudo pelo assistente do Windows, sem
compilar nada no seu PC.

![GPU](https://img.shields.io/badge/GPU-RTX%205070-444?style=flat-square)
![CPU](https://img.shields.io/badge/CPU-Ryzen%207%207800X3D-444?style=flat-square)
![RAM](https://img.shields.io/badge/RAM-16%20GB-444?style=flat-square)
![Licença](https://img.shields.io/badge/licen%C3%A7a-GPL--3.0-444?style=flat-square)

> **Sem arquivos do jogo.** Este repositório não tem nenhum arquivo, código ou
> asset do jogo. Você precisa da sua própria cópia, tirada do seu próprio
> console. Não distribuímos nem aprovamos a distribuição não autorizada de
> material protegido. O projeto não tem vínculo com a desenvolvedora nem com a
> distribuidora do jogo.

> **A versão 0.6.0 ainda não saiu.** Este README já mostra o que chega com ela: o
> launcher das imagens, o motor pronto (sem compilar nada no seu PC) e os ajustes
> de memória. Por enquanto, a versão em
> [Releases](https://github.com/oliedevofc/WelcomeToVice/releases) é a 0.4.0,
> que compila o motor no seu PC.

## Como fica

<table>
  <tr>
    <td width="50%"><img src="https://raw.githubusercontent.com/oliedevofc/WelcomeToVice/imagens/readme/02_cidade.jpg" alt="Jason numa rua da cidade, de dia"></td>
    <td width="50%"><img src="https://raw.githubusercontent.com/oliedevofc/WelcomeToVice/imagens/readme/03_noite.jpg" alt="A casa à noite, com as luzes acesas"></td>
  </tr>
  <tr>
    <td align="center">Na cidade, de dia</td>
    <td align="center">Em casa, à noite</td>
  </tr>
</table>

As imagens são do jogo rodando neste PC (RTX 5070, 1920×1080 com DLSS), sem
edição. O número no canto é o overlay do projeto.

## Como funciona

```mermaid
flowchart LR
    A["Sua cópia do jogo"] --> B["WelcomeToVice<br/>traduz o código e os shaders"]
    B --> C["Direct3D 12"]
    C --> D["DLSS"]
    D --> E["Tela"]
```

## Desempenho

<p align="center">
  <img src="https://raw.githubusercontent.com/oliedevofc/WelcomeToVice/imagens/readme/04_desempenho.jpg" alt="O overlay do projeto: FPS, tempo de quadro, placa, processador, VRAM, RAM e DLSS" width="100%">
</p>

O overlay do projeto (**F1 > Overlay**) mostra o FPS, o tempo de cada quadro, o
uso da placa e do processador, a VRAM, a RAM e a resolução do DLSS.

A meta agora é **30 FPS estáveis**, 33,3 ms em todos os quadros. Parado, o jogo
já fica perto disso. Andando pela cidade, com 16 GB de RAM, ainda há quedas.

A mesma cena, parado, perfil Series S com DLSS (30/11/2026):

| | Tempo de quadro | FPS |
|---|---|---|
| Sem ray tracing | 31,8 ms | cerca de 31 |
| Ray tracing pelos núcleos de RT da placa | 34,1 ms | cerca de 29 |
| Ray tracing emulado (como era antes) | cerca de 42 ms | cerca de 24 |

## O que este fork tem

- **DLSS** no lugar do upscaler do jogo, com geração de quadros opcional.
- **Luz nova sem ray tracing**: luz rebatida e reflexos por voxels, perto da do
  ray tracing, por cerca de 0,4 ms da placa. É a luz padrão.
- **Ray tracing pelos núcleos de RT da placa**, como opção, mais rápido que o
  emulado.
- **Ritmo dos quadros**: os quadros deixam de alternar entre longos e curtos.
- **Menu F1** dentro do jogo, com teclado, mouse e controle: DLSS, ray tracing,
  luz, distância de detalhe, texturas, efeitos, cores, tela, overlay, perfis e
  teleporte.
- **Ajustes de memória** para 16 GB de RAM e 12 GB de VRAM. A memória do motor
  quase para de crescer nas partidas longas, e as texturas que o Windows tira da
  RAM voltam antes do uso (bem menos texturas pretas).
- **Tela**: tela cheia exclusiva, tela cheia em janela ou janela, com a
  resolução e a taxa escolhidas no launcher.
- **Conquistas guardadas no PC**, com aviso dentro do jogo e a lista no launcher.
- **Launcher com instalador**, no estilo do modo Xbox (veja abaixo).

## O launcher

<table>
  <tr>
    <td width="50%"><img src="https://raw.githubusercontent.com/oliedevofc/WelcomeToVice/imagens/readme/10_launcher_inicio.jpg" alt="Launcher: Início"></td>
    <td width="50%"><img src="https://raw.githubusercontent.com/oliedevofc/WelcomeToVice/imagens/readme/11_launcher_para_jogar.jpg" alt="Launcher: Para jogar"></td>
  </tr>
  <tr>
    <td align="center">Início: <b>Jogar</b> e <b>Preparar tudo</b></td>
    <td align="center">Para jogar: o que é obrigatório e o que é opcional</td>
  </tr>
  <tr>
    <td width="50%"><img src="https://raw.githubusercontent.com/oliedevofc/WelcomeToVice/imagens/readme/12_launcher_creditos.jpg" alt="Launcher: Créditos"></td>
    <td width="50%"><img src="https://raw.githubusercontent.com/oliedevofc/WelcomeToVice/imagens/readme/13_launcher_conquistas.jpg" alt="Launcher: Conquistas"></td>
  </tr>
  <tr>
    <td align="center">Créditos: o VIctory e os forks de onde vieram ideias</td>
    <td align="center">Conquistas guardadas no PC</td>
  </tr>
</table>

- Instala pelo assistente do Windows o motor já pronto: nada é compilado no seu
  PC (não precisa de Rust nem das ferramentas C++).
- Funciona com controle (A, B, LB/RB e o direcional), teclado e mouse.
- Reconhece a placa (NVIDIA, AMD ou Intel) e a geração dela, prepara shaders e
  pipelines, atualiza mantendo o que é seu e avisa quando sai um driver novo.
- A arte do fundo vem da sua cópia do jogo, lida na hora. Nada do jogo está no
  launcher. Nas imagens daqui ela aparece borrada.

## O que ainda falta

- Com ray tracing: reflexos com falhas (no prólogo eles atravessam paredes),
  chão com aspecto "oleoso" e sombras granuladas.
- Com ray tracing a VRAM fica no limite e às vezes faltam texturas.
- Com 16 GB de RAM a cidade engasga ao andar.
- Sem ray tracing: debaixo da água fica preto e alguns vidros somem por um
  quadro.

## Como jogar

Você precisa do Windows 10 ou 11, de uma placa Direct3D 12 com shader model 6.6,
de uns 30 GB livres num disco rápido e da sua própria cópia do jogo. O resto o
launcher confere e prepara.

```mermaid
flowchart LR
    A["Instalador"] --> B["Escolher<br/>as pastas"]
    B --> C["Para jogar:<br/>o que falta"]
    C --> D["Preparar tudo"]
    D --> E["Primeira partida"]
    E --> F["Jogar"]
```

### 1. Instale

1. Baixe o `WelcomeToVice-Instalador.exe` em
   [Releases](https://github.com/oliedevofc/WelcomeToVice/releases/latest).
2. Abra o arquivo normalmente, não como administrador. Abre o assistente do
   Windows: **Bem-vindo**, **Onde instalar** (a padrão é `C:\WelcomeToVice`; 1 GB
   livre basta), **Instalando** e **Pronto**.
3. No fim, deixe marcado **Abrir o WelcomeToVice agora**. O launcher inteiro só
   abre depois de instalado.

O instalador baixa da Release o pacote `WelcomeToVice-Motor.zip`: o motor pronto
(o VIctory com as mudanças do projeto), os ajustes, a licença e os créditos. Nada
do jogo vem nele. Antes de pôr qualquer arquivo no lugar, ele confere a soma
SHA-256 do pacote, que está nas notas da Release. Ele põe o launcher junto, cria
atalhos na Área de Trabalho e no Menu Iniciar e coloca o WelcomeToVice em
**Configurações > Aplicativos**, de onde você pode desinstalar.

O `.exe` não é assinado, e o Windows pode avisar. A soma SHA-256 dele também está
nas notas de cada Release, e o launcher confere essa soma quando se atualiza.

Para quem mexe no código: `git clone` e `WelcomeToVice.cmd` compilam o launcher a
partir do código (precisa do Rust), e o motor sai da compilação na pasta
`target\diag`, que o launcher também acha.

### 2. Escolha as pastas

Na página **Pastas**:

| Pasta | O que escolher |
|---|---|
| Projeto | A pasta onde você instalou. O launcher já vem apontando para ela |
| Jogo | A sua cópia, tirada do seu console. Se houver mais de um executável, escolha o do jogo no botão ao lado |
| Cache | Shaders e pipelines. Disco rápido, 30 GB ou mais |
| Saves | Saves, configurações do jogo e o `crashes.log` |
| Streamline | Para o DLSS. A página **Para jogar** preenche sozinha |
| Ajustes e Mudanças | Pode deixar como estão |

As pastas Jogo, Cache e Saves têm de ficar **fora** da pasta do projeto.

### 3. Veja o que falta

A página **Para jogar** separa o que é obrigatório do que é opcional, cada item com
o estado e, quando dá, um botão:

| Obrigatório | O que confere |
|---|---|
| Windows | 10 ou 11, 64 bits |
| Placa | Direct3D 12 e o driver; diz o fabricante e a geração |
| Cópia do jogo | A sua, escolhida em **Pastas** |
| Motor | O do pacote da versão. Se faltar, **Atualizar** baixa de novo |
| Espaço livre | Para o cache de shaders e pipelines |

| Opcional | De onde vem |
|---|---|
| DLSS | O SDK Streamline 2.14.16, do GitHub da própria NVIDIA (263 MB). O launcher confere o arquivo antes de usar. Só para placas NVIDIA RTX |
| FSR e geração de quadros da AMD | Ainda não: depende do motor |
| RivaTuner | Só um aviso: fechar o overlay com o jogo aberto derruba o jogo |
| Driver da placa | Placas NVIDIA: o launcher consulta o site da NVIDIA e avisa se há um driver mais novo para a sua placa. Outras placas: abre o site do fabricante |
| Arquivo de paginação | Abre a tela do Windows. Somado à RAM, o bom é 56 GB ou mais |

Nada é instalado sem você confirmar. O DLSS é da NVIDIA e vem com a licença
própria dele. Para consultar o driver, o launcher só envia à NVIDIA os números
que identificam a sua placa na lista do próprio site dela.

### 4. Prepare tudo

No **Início**, clique em **Preparar tudo**. O launcher faz, nesta ordem:

| Etapa | O que faz | Quanto leva |
|---|---|---|
| Verificar o PC | Confere o passo 3 e oferece instalar o que faltou | Segundos |
| Shaders | Traduz os shaders da sua cópia | Uns 10 minutos |
| Pipelines | Só a partir da segunda vez, depois de você jogar | Varia |

No fim, ele pergunta se pode abrir o jogo. Dá para **Parar** quando quiser, e o que
está acontecendo aparece na página **Registro**.

### 5. Faça a primeira partida

Responda **Sim**, ou clique em **Jogar** quando quiser. A primeira partida é lenta:
tela preta e 1 a 2 FPS por um tempo são normais, porque o programa está anotando as
pipelines. Jogue alguns minutos e feche o jogo.

Quando você fecha o jogo, o launcher prepara sozinho as pipelines daquela partida,
e é isso que evita engasgos na próxima. Esse passo se liga e desliga em
**Preparar > Depois de jogar**, que vem ligado.

### 6. Mantenha em dia

A página **Atualizações** (o cartão no **Início**, ou o menu com **F1** ou
**Start**) mostra o que há de novo:

| Linha | O que mostra |
|---|---|
| Versão | A desta pasta e a mais nova do GitHub. Quando há uma nova, o botão **Atualizar** se acende |
| Driver da placa | O seu driver e o mais novo da NVIDIA para a sua placa. **Baixar** abre a página dele |
| Motor | A versão do motor desta pasta |
| DLSS | A versão do Streamline e do DLSS |
| Novidades | As notas das últimas versões. **Todas** abre a página de Releases |
| Feito aqui | O histórico do que foi instalado e atualizado neste PC |

Quando você clica em **Atualizar**, o launcher:

- troca só os arquivos do projeto que mudaram e tira os que saíram da versão;
- não mexe no que é seu: o `victory.toml`, as suas mudanças de ajustes, o cache,
  os saves e o jogo;
- guarda antes uma cópia do que trocou em
  `%LOCALAPPDATA%\WelcomeToVice\atualizacoes`;
- troca o motor pelo do pacote novo e o próprio launcher, depois de conferir a
  soma SHA-256 de cada um, e reabre sozinho.

### 7. Jogue e ajuste

Daí em diante é só abrir o launcher e clicar em **Jogar**.

- **Todos os ajustes** ficam na página **Ajustes**: o que cada um faz aparece ao
  lado, e valem na próxima vez que abrir o jogo.
- A página **Tela** escolhe o modo (tela cheia exclusiva, tela cheia em janela ou
  janela), a resolução e a taxa.
- **Dentro do jogo**, a tecla **F1** abre o menu.

| Quando | O que fazer |
|---|---|
| Atualizou o driver da placa | **Preparar > Pipelines usadas** |
| Passou por lugares novos e engasgou | Nada, se **Depois de jogar** estiver ligado. Se não estiver, **Preparar > Pipelines usadas** |
| Atualizou o projeto | Se algo aparecer "a preparar", **Preparar > Tudo, na ordem** |
| "Shaders" voltou a aparecer "a preparar" | **Preparar > Preparar os shaders** |
| O jogo fechou sozinho | Veja o `crashes.log` na pasta dos saves e o botão **Pasta dos logs**, na página Registro |

Se algo falhar, abra uma
[issue](https://github.com/oliedevofc/WelcomeToVice/issues) com o texto da página
Registro, sem arquivos do jogo.

### Como desinstalar

Vá em **Configurações > Aplicativos > WelcomeToVice > Desinstalar**. Saem os
arquivos que o instalador pôs (o motor e os ajustes), o programa que versões
antigas compilavam (pasta `target`), o launcher, os atalhos e a entrada no
Windows. Fica o que é seu: o `victory.toml`, a sua cópia do jogo, o
cache, os saves e a pasta `%LOCALAPPDATA%\WelcomeToVice`, que guarda o registro e
as cópias das atualizações.

<details>
<summary>Sem o launcher, pelo terminal</summary>

Precisa do Rust e das ferramentas de compilação MSVC.

```powershell
git clone https://github.com/oliedevofc/WelcomeToVice
cd WelcomeToVice
copy victory.example.toml victory.toml      # depois ajuste os caminhos
cargo build --locked --profile diag -p victory --features diagnostics
scripts\play.ps1 -Exe <caminho do executável da sua cópia>
```

Para o DLSS, baixe o SDK do NVIDIA Streamline e aponte `VICTORY_STREAMLINE_DIR`
para a pasta `bin\x64` dele.

</details>

Os detalhes técnicos ficam em [docs/](docs/): comandos e chaves em
[README-fxceless.md](docs/README-fxceless.md), medições em
[findings.md](docs/findings.md) e o ray tracing em
[fork-ray-tracing.md](docs/fork-ray-tracing.md).

## Créditos

Este projeto é trabalho de outras pessoas com o nosso por cima. O histórico da
base está mantido, e quando uma ideia de outro fork virou código aqui, o
comentário no código cita o repositório e o commit de origem.

**Base**

| Projeto | Papel |
|---|---|
| [Marvisak/VIctory](https://github.com/Marvisak/VIctory) | O projeto original |
| [avatarmanz/VIctory-7900XTX](https://github.com/avatarmanz/VIctory-7900XTX) | O fork de onde este partiu |
| [fxceless/victory-fork](https://github.com/fxceless/victory-fork) | O fork de onde a base partiu |

**Forks consultados e estudados**

| Fork | O que aprendemos com ele |
|---|---|
| [trustno1-coder/VIctory-NVIDIA](https://github.com/trustno1-coder/VIctory-NVIDIA) | Memória em 16 GB e a thread de envio |
| [ProjectLeonida/mandy](https://github.com/ProjectLeonida/mandy) (Leonida) | Luz ambiente e ajustes de CPU |
| [DoubleGhosty/cool_fox](https://github.com/DoubleGhosty/cool_fox) | Memória da placa, áudio e consertos de textura |
| [DexNom/VIctory](https://github.com/DexNom/VIctory) | Ray tracing e a ideia de trocar o upscaler, que aqui virou o DLSS |
| [KyleS98/VIctory-Neo](https://github.com/KyleS98/VIctory-Neo) | Medidas da luz ambiente |
| [lepotane/VIctory-leonida](https://github.com/lepotane/VIctory-leonida) | Medidas da luz ambiente |
| [maren-halv/VIctory-DXR](https://github.com/maren-halv/VIctory-DXR) | Luz ambiente, pela mandy |
| [TaynanGT/Vice-Tay](https://github.com/TaynanGT/Vice-Tay) e [Fayberr/Victory-United](https://github.com/Fayberr/Victory-United) | Profundidade e threads ajudantes |
| [readmet3xt-lab/foxhound](https://github.com/readmet3xt-lab/foxhound) | Medidas na mesma CPU que a nossa |
| [borntofrag34/VIctory-7900XTX](https://github.com/borntofrag34/VIctory-7900XTX) | Diário de centenas de rodadas na mesma base |

Também lidos, pelas medidas em outros PCs:
[VIctory-lap](https://github.com/ReZOnGithub/VIctory-lap),
[VIctory-Fast](https://github.com/maren-halv/VIctory-Fast),
[victory-but-faster](https://github.com/theinkbit/victory-but-faster),
[VIctory-LITE](https://github.com/vix0e0e/VIctory-LITE),
[VIctory-Lite](https://github.com/didgori-1121/VIctory-Lite) e
[RAZDA4A-XEN](https://github.com/crossducking/RAZDA4A-XEN).

<details>
<summary>Créditos herdados da base</summary>

- [Belobug/VIctory-Belobug-AMD](https://github.com/Belobug/VIctory-Belobug-AMD):
  a ideia da luz ambiente, os trabalhadores de pipeline e o trabalho de
  romainhedouin.
- [FQY55kai/ZJOU-VICTORY](https://github.com/FQY55kai/ZJOU-VICTORY).
- [myokex/victory-amd](https://github.com/myokex/victory-amd): a guarda sobre
  todas as vistas de uma página (com Spexivus, joroyt e tightfall) e as leituras
  de Joshua Odom na memória do título.
- Geckomacabre e cxy0072019-sketch: a leitura de volta das texturas.
- [XCL](https://github.com/ivall/xcl) (GPL-2.0-only): o decodificador das
  instruções que só o processador do console tem veio dele, pela base
  (`crates/victory-loader/src/console_insn_decode.rs`).

</details>

Feito com [Claude Code](https://claude.com/claude-code). O DLSS e o Streamline
são da NVIDIA e o SDK não está neste repositório.

## Licença

GPL-3.0-or-later, como o VIctory. Veja [LICENSE](LICENSE); o único arquivo que
não é coberto está indicado em [docs/asset-policy.md](docs/asset-policy.md).
