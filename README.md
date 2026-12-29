# Galeball

Client leve e moderno para o [HaxBall](https://www.haxball.com/play), feito com
**Tauri v2 (Rust + WebView2)** — sem Electron. A Galeball carrega o HaxBall
oficial numa webview filha e só modifica a moldura ao redor dele: nada do
código, do netcode ou das regras do jogo é alterado.

## Recursos

- **Bloqueio de anúncios da página** (liga/desliga): interceptação de
  requisições no WebView2 (`WebResourceRequested`) com lista editável
  `adblock-domains.txt`, mais fallback em CSS que esconde os espaços vazios.
  `haxball.com` nunca é bloqueado. Sem anúncios próprios, sem rastreadores.
- **Atalhos de chat**: `/e` → `/extrapolation`, `/a` → `/avatar`,
  `/p N` (1–1000) → `/extrapolation N`. Expande no Tab ou no primeiro Enter
  (que só expande, não envia). Fora do intervalo, não expande.
- **Tecla do chat**: além do Tab/Enter do jogo, um toque na tecla `~ ^`
  (til/circunflexo) ou no Shift direito abre e fecha o chat rapidão na
  sala (sequência rápida, como dois cliques ao mesmo tempo). Dá para trocar
  no seletor **Chat** da barra superior (só `~ ^`, só Shift direito, só
  Tab/Enter ou outra tecla à escolha); no Android, no painel ⚙.
- **GAME BOOST** (liga/desliga): eleva a prioridade do próprio processo e
  desliga animações da interface. Nunca encerra processos do Windows, não
  mexe em segurança nem limita a internet.
- **LOW RESOURCE**: sem animações, atualizações mínimas da interface.
- **Painel de monitoramento** (desligado por padrão, zero monitoramento quando
  desligado): FPS da UI, RAM/CPU do processo e estimativa de rede até o site
  (ping/jitter/perda do HEAD até haxball.com — **não** é o ping da sala; o
  ping real da partida é o que o próprio jogo mostra).
- Configurações salvas localmente em JSON.
- **Aviso de atualização**: ao abrir, consulta a release mais recente do
  GitHub; se houver versão maior, aparece um botão discreto na barra
  (no Android, um banner) que baixa o instalador/APK em um clique. Nada é
  instalado sozinho nem durante partida, e nenhum dado é coletado.
- Sem automação ou qualquer recurso que dê vantagem no jogo.

## Compilar no Windows 11

Pré-requisitos:

1. [Rust](https://rustup.rs/) (toolchain `x86_64-pc-windows-msvc`) +
   Visual Studio Build Tools (workload C++).
2. Node 20+ (só para a CLI do Tauri e os testes JS).
3. WebView2 Runtime — já vem no Windows 11; o instalador usa o bootstrapper
   oficial da Microsoft caso falte.

```powershell
npm install
node --test          # testes da lógica JS
npx tauri dev        # rodar em desenvolvimento
npx tauri build      # gera o instalador NSIS em src-tauri/target/release/bundle/nsis/
```

O binário portátil é `src-tauri/target/release/galeball.exe` acompanhado de
`adblock-domains.txt` na mesma pasta.

## Compilar pelo GitHub Actions (sem instalar nada)

O workflow `.github/workflows/build-windows.yml` roda em `windows-latest`,
executa os testes JS, compila e publica dois artefatos: o instalador NSIS
`.exe` e `Galeball-portatil.zip`. Dispare manualmente (workflow_dispatch) ou
empurrando uma tag `v*`.

## Metas de desempenho e como medir

| Meta | Como medir | Observação |
| --- | --- | --- |
| Instalador < 15 MB | tamanho do `*-setup.exe` | Provável com Tauri (sem Chromium embutido, usa o WebView2 do sistema); só confirma no build Windows |
| Abertura ≤ 2 s | cronômetro do clique até a tela do jogo | Depende da máquina e da rede |
| RAM em jogo mínima | Gerenciador de Tarefas / painel da Galeball | O grosso é do WebView2 (processos `msedgewebview2.exe`), igual ao Edge; compare com o HaxBall numa aba do Chrome somando os processos |
| CPU ociosa ~0 | Gerenciador de Tarefas parado na tela inicial | Sem painel ligado, a UI não roda timers |
| FPS estável | painel da Galeball + contador do jogo | O FPS do painel é o da UI, não o da partida |

Compare sempre nas mesmas condições: mesma sala, mesmo mapa, mesmo tempo de
sessão, Chrome limpo vs Galeball.

## Limitações honestas

- A webview filha usa a feature `unstable` do Tauri (`Window::add_child`).
  Se ela regredir, a alternativa é uma segunda janela sem moldura sobre a
  área do jogo (documentado em `src-tauri/src/lib.rs`).
- O bloqueio por interceptação só existe no Windows (WebView2). O fallback
  em CSS esconde containers conhecidos, mas anúncio novo pode escapar até a
  lista/seletores serem atualizados — por isso `adblock-domains.txt` é editável.
- O limite real aceito por `/extrapolation` é do jogo; a Galeball aceita
  1–1000 na expansão e o jogo pode recusar valores altos. Teste em sala.
- Ping/jitter/perda do painel são estimativa até o site, nunca o ping da sala.

## Estrutura

```
src/                  UI local (HTML/CSS/JS, sem framework)
  shortcuts.js        lógica pura dos atalhos (testável)
  adblock.js          matching puro de domínios (testável)
  assets/logo.webp    logo otimizada · logo.svg vetor simples
src-tauri/            núcleo Rust (janela, webview filha, bloqueio, boost)
tests/                testes Node da lógica pura
adblock-domains.txt   lista editável de domínios de anúncios
.github/workflows/    build Windows (NSIS + portátil)
```

## Android (tablet com teclado físico)

A mesma Galeball também gera APK para Android, pensado para **tablet com
teclado físico** (Bluetooth ou USB): paisagem fixa, tela cheia e o teclado
falando direto com a página do HaxBall — setas/WASD movem, `X` ou espaço
chuta, igual no PC. Sem teclado, dá para jogar no toque: **joystick
analógico virtual** no canto inferior esquerdo (8 direções, com diagonais)
e **botão grande de CHUTAR** no canto inferior direito — os dois ao mesmo
tempo (multitoque). Os controles de toque existem **só no Android** (no
Windows nada aparece na tela) e somem tocando no `×`.

Diferenças para o Windows, sem maquiagem:

- **Sem webview filha e sem barra superior**: no Android a webview principal
  abre o HaxBall oficial direto (iframe não funciona: o site manda
  `X-Frame-Options: SAMEORIGIN`). Os toggles da barra (boost/painel) não
  existem nessa versão.
- **Bloqueio de anúncios só pelo fallback CSS/JS** (esconde os containers
  conhecidos). A interceptação de requisições é do WebView2/Windows e não
  existe no Android; anúncio novo pode escapar até os seletores atualizarem.
- **Atalhos de chat funcionam igual** (`/e`, `/a`, `/p N`), via script
  injetado a cada carga da página do jogo.
- GAME BOOST/prioridade de processo e métricas RAM/CPU são só Windows.

### Baixar e instalar o APK

1. No GitHub, aba **Actions** → workflow **Build Galeball (Android)** →
   execução mais recente → artefato `galeball-android` (ou a release, quando
   o APK for anexado nela). Baixe e descompacte até achar o `.apk`.
2. Passe o `.apk` para o tablet e toque nele para instalar. O Android vai
   pedir permissão para instalar de **fontes desconhecidas** (o navegador ou
   gerenciador de arquivos que abriu o APK): permita só para esse app.
   É um APK **debug, sem assinatura de loja** — normal para uso próprio;
   o Play Protect pode mostrar um aviso, é só confirmar que quer instalar.
3. Conecte o teclado, abra a Galeball (ela já abre em paisagem no HaxBall),
   entre na sala e jogue. Se o teclado não responder, toque uma vez no
   campo do jogo para dar foco à página.

### Compilar o Android

Pelo GitHub Actions (recomendado): o workflow
`.github/workflows/build-android.yml` instala JDK 17, Android SDK/NDK e os
targets Rust, roda `tauri android init` (o `src-tauri/gen/android` é gerado
na hora, não é versionado), aplica `scripts/patch-android.sh` (paisagem
fixa, `configChanges` para não recriar a tela ao conectar o teclado) e
publica o APK debug como artefato. Dispare manualmente ou com tag `v*`.

Localmente, com Android Studio/SDK+NDK, JDK 17 e Rust instalados:

```bash
npm install
npx tauri android init
bash scripts/patch-android.sh
npx tauri android build --debug --apk --target aarch64
```

Limitações honestas: primeiro build Android pode exigir ajuste fino (versões
de SDK/NDK/CLI), igual aconteceu no Windows; APK debug não vai para a Play
Store sem keystore de release; desempenho depende do WebView do tablet.

## v0.1.1 — correções

- Anúncio lateral da sala (banner vertical) não aparece mais: lista de
  domínios ampliada, CSS amplo, observer contínuo (antes desligava em 30 s),
  remoção de iframes externos (captcha/login preservados) e colapso do
  espaço para o jogo ocupar a largura toda. Vale também no Android
  (mesmo script injetado).
- F11 alterna a tela cheia (mesmo com o foco no jogo) e Esc sai dela;
  em tela cheia o jogo ocupa a altura toda. O botão da barra faz o mesmo.
- Barra de navegação do site (HaxBall | News | Play | About | Community)
  removida: o jogo ocupa a tela toda, no Windows e no Android. Menus do
  jogo, Settings e chat não são afetados.
