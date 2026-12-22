# Galeball — Relatório de construção e testes

Data: 2026-12-21 · Ambiente de construção: Linux (sem cargo/rustc, sem Windows)

## O que foi feito

- Projeto Tauri v2 completo em `galeball-client/` (Rust + WebView2, sem Electron):
  UI local com barra superior fina (Anúncios, GAME BOOST, LOW, Painel,
  Recarregar, Tela cheia) e webview filha carregando
  `https://www.haxball.com/play` abaixo da barra, com reposicionamento no resize.
- Tema escuro da especificação (#0A0E17 / #121826 / #22D3A6 / #FFB020 / #E6EDF7),
  fontes do sistema, ícones SVG inline, cantos arredondados.
- Logo: `~/workspace/galeball/logo-g-furacao.png` (original intacta) convertida
  para `src/assets/logo.webp` 512×512 (21 KB, PIL, qualidade 85); `icon.ico`
  multi-tamanho (16–256) gerado da mesma imagem; `logo.svg` simples criado.
- Bloqueio de anúncios em 3 camadas: (1) interceptação `WebResourceRequested`
  no WebView2 via `webview2-com` (cfg windows), respondendo 204 vazio para
  hosts da lista; (2) lista editável `adblock-domains.txt` (ao lado do exe,
  recurso empacotado ou embutida, nessa ordem); (3) fallback CSS/JS injetado
  escondendo containers conhecidos, com MutationObserver com debounce que se
  desconecta após 30 s. `haxball.com` nunca é bloqueado. Botão liga/desliga
  persistido; falha na interceptação é silenciosa e o jogo carrega normal.
- Atalhos de chat via script injetado só em haxball.com: `/e`, `/a`, `/p N`
  (1–1000), expansão no Tab ou no primeiro Enter sem enviar. Lógica pura em
  `src/shortcuts.js`.
- GAME BOOST: `SetPriorityClass` (acima do normal / normal) só no próprio
  processo + animações da UI desligadas. LOW RESOURCE: sem animações e painel
  mais espaçado. Configurações em JSON no diretório de configuração do app.
- Painel desligado por padrão; ligado, mede FPS da UI (rAF), RAM/CPU do
  processo (Win32) e RTT de HEAD até haxball.com com jitter/perda, rotulado
  na UI como estimativa até o site, não ping da sala. Desligado, nenhum timer roda.
- `tauri.conf.json`: NSIS (usuário atual, PT-BR/EN), identifier
  `com.galeball.client`, janela 1280×800, CSP restrita, sem updater.
- Workflow GitHub Actions `build-windows.yml`: windows-latest, testes JS,
  `tauri build`, artefatos instalador NSIS + zip portátil.

## Testes executados aqui (saída real)

`node --test` (Node v24.22.1) — **12 testes, 12 passando, 0 falhas**:

```
✔ parseDomainList ignora comentários e vazios, remove *. 
✔ hostMatches: exato e subdomínio, sem falso positivo
✔ bloqueia hosts de anúncios e subdomínios
✔ nunca bloqueia haxball.com
✔ não bloqueia hosts comuns
✔ isBlockedUrl extrai o host e tolera URL inválida
✔ /e expande para /extrapolation
✔ /a expande para /avatar
✔ /p N expande para /extrapolation N
✔ limites: 0 e 1001 não expandem
✔ não expande texto normal nem comandos parciais
✔ espaços ao redor são tolerados
ℹ tests 12 · pass 12 · fail 0
```

Também validados: sintaxe JS (`node --check` nos 3 arquivos) e JSON
(`tauri.conf.json`, `package.json`, `capabilities/default.json`).

## O que NÃO foi possível medir/testar aqui

Sem Windows e sem toolchain Rust neste ambiente, **nada foi compilado** e
nenhuma medição de desempenho foi feita — nenhum número deste relatório é
medição. Ficam pendentes para o primeiro build no Windows:

1. Compilação (`npx tauri build` ou workflow) e tamanho real do instalador
   (meta < 15 MB é provável com Tauri, não confirmada).
2. Abertura ≤ 2 s, RAM/CPU em jogo vs HaxBall no Chrome, FPS, sessão longa.
3. Bloqueio ligado/desligado em várias salas (jogo, login e conexão intactos)
   e se os anúncios atuais da página somem com a lista atual.
4. Atalhos dentro do chat real e o limite que `/extrapolation` aceita
   (a expansão permite 1–1000; o jogo pode recusar valores altos).
5. Resoluções/DPI variados e comportamento da webview filha (feature
   `unstable` do Tauri) ao redimensionar/maximizar/tela cheia.
6. Versões exatas das crates (`webview2-com 0.38`, `windows 0.61`) podem
   precisar de ajuste fino de API na primeira compilação — o código Windows
   foi escrito pela documentação, sem compilador para conferir.

## Passos para validar

1. Subir o projeto para um repositório GitHub e rodar o workflow
   (ou compilar local no Windows 11 seguindo o README).
2. Instalar, abrir, entrar em salas com o bloqueio ligado e desligado.
3. Medir instalador, abertura, RAM/CPU (Galeball vs Chrome, mesma sala) e
   registrar os números antes/depois.
4. Testar `/e`, `/a`, `/p 1`, `/p 1000`, `/p 1001` no chat.
5. Ajustar `adblock-domains.txt` se algum anúncio escapar.
