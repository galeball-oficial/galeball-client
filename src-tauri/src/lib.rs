//! Galeball — client leve (Tauri v2) para https://www.haxball.com/play
//!
//! Desktop (Windows/WebView2):
//! - Janela principal com UI local (barra superior) + webview FILHA com o HaxBall
//!   oficial logo abaixo da barra (feature `unstable` do Tauri: `Window::add_child`).
//!   Se `add_child` ficar instável numa versão futura, a alternativa documentada é
//!   uma segunda `WebviewWindow` sem moldura posicionada sobre a área do jogo,
//!   sincronizada nos eventos de mover/redimensionar da janela principal.
//! - Nada do código, netcode ou regras do jogo é alterado. Só a moldura ao redor:
//!   bloqueio de anúncios da página, atalhos de digitação no chat, boost local.
//! - Sem anúncios próprios, sem rastreadores, sem automação/vantagem no jogo.
//!
//! Android (tablet com teclado físico):
//! - Sem webview filha (`add_child` é desktop) e sem WebResourceRequested
//!   (WebView2/Windows). A webview principal navega DIRETO para o HaxBall
//!   oficial — iframe não serve, o site manda `X-Frame-Options: SAMEORIGIN`.
//! - O script injetado leva atalhos de chat, fallback CSS de anúncios e
//!   botões de toque de reserva (direcional + chute) que disparam os mesmos
//!   eventos de teclado. O essencial é o teclado físico: setas/WASD e X/espaço
//!   vão direto para a página do jogo, sem camada no meio.
//! - Paisagem/tela cheia vêm do AndroidManifest (scripts/patch-android.sh).

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{LogicalPosition, LogicalSize, Manager, WebviewUrl};

const GAME_URL: &str = "https://www.haxball.com/play";
const TOPBAR_H: f64 = 48.0;
static ADBLOCK_ON: AtomicBool = AtomicBool::new(true);

// ---------------------------------------------------------------------------
// Configurações (JSON local no diretório de configuração do app)
// ---------------------------------------------------------------------------
#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
struct Settings {
    adblock: bool,
    boost: bool,
    low: bool,
    panel: bool,
    /// Tecla que abre e fecha o chat rapidão: "ambas" (~ ^ + Shift direito), "til",
    /// "shift", "padrao" (só Tab/Enter) ou "custom:<code>".
    chat_key: String,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            adblock: true,
            boost: false,
            low: false,
            panel: false,
            chat_key: "ambas".into(),
        }
    }
}

/// Só valores conhecidos entram no eval da página do jogo.
fn valid_chat_key(key: &str) -> bool {
    matches!(key, "ambas" | "til" | "shift" | "padrao")
        || key
            .strip_prefix("custom:")
            .map(|code| {
                !code.is_empty()
                    && code.chars().next().map(|c| c.is_ascii_alphabetic()).unwrap_or(false)
                    && code.chars().all(|c| c.is_ascii_alphanumeric())
            })
            .unwrap_or(false)
}

/// Empurra a tecla do chat para o script injetado na página do jogo e
/// guarda no localStorage da origem do HaxBall (vale nas próximas cargas).
fn push_chat_key(app: &tauri::AppHandle, key: &str) {
    let key = if valid_chat_key(key) { key } else { "ambas" };
    let target = app.get_webview("haxball").or_else(|| app.get_webview("main"));
    if let Some(wv) = target {
        let quoted = serde_json::to_string(key).unwrap_or_else(|_| "\"ambas\"".into());
        let _ = wv.eval(format!(
            "window.__galeballChatKey={quoted};\
             try{{localStorage.setItem('galeball-chat-key',{quoted});}}catch(e){{}}"
        ));
    }
}

#[tauri::command]
fn set_chat_key(app: tauri::AppHandle, key: String) {
    push_chat_key(&app, &key);
}

fn settings_path(app: &tauri::AppHandle) -> Option<PathBuf> {
    app.path().app_config_dir().ok().map(|d| d.join("settings.json"))
}

#[tauri::command]
fn get_settings(app: tauri::AppHandle) -> Settings {
    if let Some(p) = settings_path(&app) {
        if let Ok(raw) = std::fs::read_to_string(p) {
            if let Ok(s) = serde_json::from_str::<Settings>(&raw) {
                ADBLOCK_ON.store(s.adblock, Ordering::Relaxed);
                return s;
            }
        }
    }
    Settings::default()
}

#[tauri::command]
fn save_settings(app: tauri::AppHandle, settings: Settings) -> Result<(), String> {
    ADBLOCK_ON.store(settings.adblock, Ordering::Relaxed);
    push_chat_key(&app, &settings.chat_key);
    let p = settings_path(&app).ok_or("sem diretório de configuração")?;
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let raw = serde_json::to_string_pretty(&settings).map_err(|e| e.to_string())?;
    std::fs::write(p, raw).map_err(|e| e.to_string())
}

// ---------------------------------------------------------------------------
// Bloqueio de anúncios — matching de domínio (espelho de src/adblock.js)
// ---------------------------------------------------------------------------
fn host_matches(host: &str, domain: &str) -> bool {
    host == domain || host.ends_with(&format!(".{domain}"))
}

fn is_blocked_host(host: &str, domains: &[String]) -> bool {
    let h = host.to_ascii_lowercase();
    if host_matches(&h, "haxball.com") {
        return false; // nunca bloquear o jogo
    }
    domains.iter().any(|d| host_matches(&h, d))
}

fn load_adblock_domains(app: &tauri::AppHandle) -> Vec<String> {
    // 1) cópia editável ao lado do executável; 2) recurso empacotado; 3) embutida.
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("adblock-domains.txt"));
        }
    }
    if let Ok(res) = app.path().resource_dir() {
        candidates.push(res.join("adblock-domains.txt"));
    }
    let raw = candidates
        .iter()
        .find_map(|p| std::fs::read_to_string(p).ok())
        .unwrap_or_else(|| include_str!("../../adblock-domains.txt").to_string());
    raw.lines()
        .map(|l| l.trim().to_ascii_lowercase())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| l.trim_start_matches("*.").trim_start_matches('.').to_string())
        .collect()
}

/// Instala o filtro WebResourceRequested no WebView2 (só Windows).
/// Requisições para domínios da lista recebem resposta vazia 204 e não saem.
/// Qualquer falha aqui é silenciosa: o jogo carrega normal (fallback é o CSS).
#[cfg(windows)]
fn install_adblock_filter(webview: &tauri::Webview, domains: Vec<String>) {
    use webview2_com::Microsoft::Web::WebView2::Win32::*;
    use webview2_com::{take_pwstr, WebResourceRequestedEventHandler};
    use windows::core::{w, Interface};

    let _ = webview.with_webview(move |wv| unsafe {
        let controller = wv.controller();
        let Ok(core) = controller.CoreWebView2() else { return };
        if core
            .AddWebResourceRequestedFilter(w!("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)
            .is_err()
        {
            return;
        }
        let handler = WebResourceRequestedEventHandler::create(Box::new(move |sender, args| {
            if !ADBLOCK_ON.load(Ordering::Relaxed) {
                return Ok(());
            }
            let (Some(core), Some(args)) = (sender, args) else { return Ok(()) };
            let Ok(request) = args.Request() else { return Ok(()) };
            // Uri() nesta versão recebe *mut PWSTR de saída (CoTaskMem).
            let mut uri_pwstr = windows::core::PWSTR::null();
            if request.Uri(&mut uri_pwstr).is_err() {
                return Ok(());
            }
            // take_pwstr copia o PWSTR e libera a alocação.
            let uri = take_pwstr(uri_pwstr);
            let host = uri
                .split("://")
                .nth(1)
                .unwrap_or("")
                .split(['/', ':', '?', '#'])
                .next()
                .unwrap_or("");
            if !is_blocked_host(host, &domains) {
                return Ok(());
            }
            // Resposta vazia: a requisição de anúncio nunca sai da máquina.
            if let Ok(core2) = core.cast::<ICoreWebView2_2>() {
                if let Ok(env) = core2.Environment() {
                    if let Ok(resp) =
                        env.CreateWebResourceResponse(None, 204, w!("No Content"), w!(""))
                    {
                        let _ = args.SetResponse(&resp);
                    }
                }
            }
            Ok(())
        }));
        let mut token: i64 = 0;
        let _ = core.add_WebResourceRequested(&handler, &mut token);
    });
}

#[cfg(not(windows))]
fn install_adblock_filter(_webview: &tauri::Webview, _domains: Vec<String>) {
    // Fora do Windows vale só o fallback em CSS/JS injetado.
}

/// F11 alterna a tela cheia e Esc sai dela, mesmo com o foco dentro do jogo.
/// O WebView2 entrega essas teclas como "accelerator keys" ao controller antes
/// da página; marcamos Handled para não vazar para o chat/jogo. Esc fora de
/// tela cheia NÃO é interceptado (o jogo usa Esc nos menus).
#[cfg(windows)]
fn install_fullscreen_keys(webview: &tauri::Webview, window: tauri::Window) {
    use webview2_com::AcceleratorKeyPressedEventHandler;
    const VK_F11: u32 = 0x7A;
    let _ = webview.with_webview(move |wv| unsafe {
        let controller = wv.controller();
        let win = window.clone();
        let handler = AcceleratorKeyPressedEventHandler::create(Box::new(move |_sender, args| {
            let Some(args) = args else { return Ok(()) };
            let mut kind = webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN;
            if args.KeyEventKind(&mut kind).is_err() {
                return Ok(());
            }
            use webview2_com::Microsoft::Web::WebView2::Win32::{
                COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN as KD,
                COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN as SKD,
            };
            if kind != KD && kind != SKD {
                return Ok(()); // só no apertar, não no soltar/repetir solto
            }
            let mut key: u32 = 0;
            if args.VirtualKey(&mut key).is_err() {
                return Ok(());
            }
            // Segurar a tecla repete o evento: ignora repetições < 350 ms.
            static LAST: std::sync::Mutex<Option<std::time::Instant>> =
                std::sync::Mutex::new(None);
            {
                let now = std::time::Instant::now();
                let mut last = LAST.lock().unwrap();
                if last.map(|t| now.duration_since(t).as_millis() < 350).unwrap_or(false) {
                    return Ok(());
                }
                *last = Some(now);
            }
            match key {
                VK_F11 => {
                    let _ = args.SetHandled(true);
                    toggle_fullscreen_window(&win);
                }
                // Esc NÃO sai da tela cheia (pedido do Márcio): só F11/botão alternam.
                _ => {}
            }
            Ok(())
        }));
        let mut token: i64 = 0;
        let _ = controller.add_AcceleratorKeyPressed(&handler, &mut token);
    });
}

#[cfg(not(windows))]
fn install_fullscreen_keys(_webview: &tauri::Webview, _window: tauri::Window) {}

#[tauri::command]
fn set_adblock(app: tauri::AppHandle, enabled: bool) {
    ADBLOCK_ON.store(enabled, Ordering::Relaxed);
    // Avisa o script injetado na página do jogo para ligar/desligar também o
    // fallback visual (esconder containers), não só a interceptação de rede.
    let target = app.get_webview("haxball").or_else(|| app.get_webview("main"));
    if let Some(wv) = target {
        let _ = wv.eval(format!(
            "window.__galeballAdblock={enabled};window.dispatchEvent(new Event('galeball-adblock'));"
        ));
    }
}

// ---------------------------------------------------------------------------
// GAME BOOST — só ações seguras e locais
// ---------------------------------------------------------------------------
#[tauri::command]
fn set_boost(enabled: bool) {
    // Prioridade do PRÓPRIO processo. Nunca mexe em processos do Windows,
    // segurança ou rede. Animações da UI são desligadas no frontend.
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Threading::{
            GetCurrentProcess, SetPriorityClass, ABOVE_NORMAL_PRIORITY_CLASS,
            NORMAL_PRIORITY_CLASS,
        };
        let class = if enabled { ABOVE_NORMAL_PRIORITY_CLASS } else { NORMAL_PRIORITY_CLASS };
        let _ = SetPriorityClass(GetCurrentProcess(), class);
    }
    #[cfg(not(windows))]
    let _ = enabled;
}

// ---------------------------------------------------------------------------
// Métricas do processo (só chamadas quando o painel está ligado)
// ---------------------------------------------------------------------------
#[derive(Serialize)]
struct Metrics {
    ram_mb: Option<f64>,
    cpu_percent: Option<f64>,
}

#[tauri::command]
fn process_metrics() -> Metrics {
    #[cfg(windows)]
    unsafe {
        use std::sync::Mutex;
        use windows::Win32::System::ProcessStatus::{
            GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
        };
        use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
        use windows::Win32::Foundation::FILETIME;

        static LAST: Mutex<Option<(u64, std::time::Instant)>> = Mutex::new(None);
        let proc = GetCurrentProcess();
        let mut counters = PROCESS_MEMORY_COUNTERS::default();
        counters.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        let ram_mb = if GetProcessMemoryInfo(proc, &mut counters, counters.cb).is_ok() {
            Some(counters.WorkingSetSize as f64 / 1_048_576.0)
        } else {
            None
        };
        let ft = |t: FILETIME| ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64;
        let (mut c, mut e, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
        let cpu_percent = if GetProcessTimes(proc, &mut c, &mut e, &mut k, &mut u).is_ok() {
            let total_100ns = ft(k) + ft(u);
            let now = std::time::Instant::now();
            let mut last = LAST.lock().unwrap();
            let pct = match *last {
                Some((prev, prev_t)) => {
                    let wall = now.duration_since(prev_t).as_secs_f64();
                    if wall > 0.0 {
                        Some(((total_100ns - prev) as f64 / 10_000_000.0 / wall) * 100.0)
                    } else {
                        None
                    }
                }
                None => None,
            };
            *last = Some((total_100ns, now));
            pct
        } else {
            None
        };
        return Metrics { ram_mb, cpu_percent };
    }
    #[cfg(not(windows))]
    Metrics { ram_mb: None, cpu_percent: None }
}

// ---------------------------------------------------------------------------
// Janela / jogo
// ---------------------------------------------------------------------------
/// Abre a URL de download da atualização no navegador padrão.
/// Só aceita releases do repositório oficial — a UI nunca abre URL arbitrária.
#[tauri::command]
fn open_external(url: String) -> Result<(), String> {
    const PREFIX: &str = "https://github.com/galeball-oficial/galeball-client/releases/";
    if !url.starts_with(PREFIX) || url.contains(|c: char| c.is_whitespace() || c == '"' || c == '\'') {
        return Err("URL não permitida".into());
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", &url])
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        // Android: a UI local nem aparece (webview única no jogo); o aviso
        // de atualização lá é o banner injetado (UPDATE_SCRIPT).
        let _ = &url;
        Err("abertura externa só no desktop".into())
    }
}

/// Android: sem barra superior (webview única no HaxBall), o aviso de
/// atualização é um banner discreto injetado na página do jogo. Consulta a
/// release mais recente do GitHub e, se for maior que a versão do app,
/// mostra "Atualização disponível" com link direto para o APK. Dispensável
/// e lembrado por versão na sessão. Silencioso em qualquer erro.
#[cfg(mobile)]
const UPDATE_SCRIPT: &str = concat!(
    r#"
(function () {
  if (window.__galeballUpdate) return;
  window.__galeballUpdate = true;
  var CURRENT = ""#,
    env!("CARGO_PKG_VERSION"),
    r#"";
  function parts(v) { var m = String(v).replace(/^v/i, "").match(/^(\d+)\.(\d+)\.(\d+)/); return m ? [+m[1], +m[2], +m[3]] : null; }
  function newer(a, b) { var pa = parts(a), pb = parts(b); if (!pa || !pb) return false;
    for (var i = 0; i < 3; i++) { if (pa[i] !== pb[i]) return pa[i] > pb[i]; } return false; }
  fetch("https://api.github.com/repos/galeball-oficial/galeball-client/releases/latest",
        { headers: { Accept: "application/vnd.github+json" }, cache: "no-store" })
    .then(function (r) { return r.ok ? r.json() : null; })
    .then(function (rel) {
      if (!rel || rel.draft || rel.prerelease || !newer(rel.tag_name, CURRENT)) return;
      if (sessionStorage.getItem("galeball-update-dismissed") === rel.tag_name) return;
      var apk = (rel.assets || []).filter(function (a) { return /\.apk$/i.test(a.name || ""); })[0];
      var url = apk ? apk.browser_download_url : rel.html_url;
      var bar = document.createElement("div");
      bar.style.cssText = "position:fixed;top:8px;left:50%;transform:translateX(-50%);z-index:99999;" +
        "background:#121826;color:#ffb020;border:1px solid #ffb020;border-radius:10px;" +
        "padding:8px 12px;font:600 13px system-ui,sans-serif;display:flex;gap:10px;align-items:center";
      var link = document.createElement("a");
      link.href = url; link.target = "_blank"; link.rel = "noopener";
      link.textContent = "Atualização disponível: Galeball " + rel.tag_name + " — baixar";
      link.style.cssText = "color:#ffb020;text-decoration:none";
      var close = document.createElement("button");
      close.textContent = "✕";
      close.style.cssText = "background:none;border:none;color:#8b98b8;font-size:14px;cursor:pointer";
      close.onclick = function () {
        sessionStorage.setItem("galeball-update-dismissed", rel.tag_name);
        bar.remove();
      };
      bar.appendChild(link); bar.appendChild(close);
      document.body.appendChild(bar);
    })
    .catch(function () { /* offline/rate limit: silêncio, jogo primeiro */ });
})();
"#
);

#[tauri::command]
fn reload_game(app: tauri::AppHandle) {
    // Desktop: webview filha "haxball". Android: a principal é o próprio jogo.
    let target = app.get_webview("haxball").or_else(|| app.get_webview("main"));
    if let Some(wv) = target {
        let _ = wv.eval("location.reload()");
    }
}

/// Alterna a tela cheia da janela principal e reposiciona o jogo na hora
/// (em tela cheia o jogo ocupa a altura toda, sem a barra de 48px).
/// Usado pelo botão da barra, pelo F11 e pelo Esc (só sai, se estiver cheia).
#[cfg(desktop)]
fn set_fullscreen(window: &tauri::Window, full: bool) {
    let _ = window.set_fullscreen(full);
    // Fallback (ex.: Windows ARM emulado): se a tela cheia nativa não pegou,
    // maximiza sem bordas para o jogo ocupar a tela toda do mesmo jeito.
    if full && !window.is_fullscreen().unwrap_or(false) {
        let _ = window.set_decorations(false);
        let _ = window.maximize();
    }
    if !full {
        let _ = window.set_decorations(true);
        let _ = window.unmaximize();
    }
    if let Some(game) = window.app_handle().get_webview("haxball") {
        layout_game(window, &game);
    }
    // O resize do SO pode chegar depois; reposiciona de novo em seguida.
    let win = window.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(120));
        if let Some(game) = win.app_handle().get_webview("haxball") {
            layout_game(&win, &game);
        }
    });
}

#[cfg(desktop)]
fn toggle_fullscreen_window(window: &tauri::Window) {
    let full = window.is_fullscreen().unwrap_or(false);
    set_fullscreen(window, !full);
}

#[tauri::command]
fn exit_fullscreen(app: tauri::AppHandle) {
    #[cfg(mobile)]
    let _ = &app;
    #[cfg(desktop)]
    if let Some(win) = app.get_window("main") {
        if win.is_fullscreen().unwrap_or(false) {
            set_fullscreen(&win, false);
        }
    }
}

#[tauri::command]
fn toggle_fullscreen(app: tauri::AppHandle) {
    #[cfg(mobile)]
    let _ = &app; // Android: paisagem imersiva vem do manifest/tema.
    #[cfg(desktop)]
    if let Some(win) = app.get_window("main") {
        toggle_fullscreen_window(&win);
    }
}

/// Script injetado na página do HaxBall (só roda em haxball.com):
/// 1) atalhos de chat /e, /a, /p N — expandem no Tab ou no 1º Enter (sem enviar);
///    tecla configurável que abre e fecha o chat rapidão (~ ^ e/ou Shift direito);
/// 2) fallback visual do bloqueio: CSS amplo + observer contínuo + remoção
///    de iframes externos + colapso do espaço (o anúncio nunca aparece);
/// 3) remoção da barra de navegação do site (HaxBall | News | Play |
///    About | Community) para o jogo ocupar a tela toda.
const INJECTED_SCRIPT: &str = r#"
(function () {
  if (!/(^|\.)haxball\.com$/.test(location.hostname)) return;
  // Android reinjeta a cada carga: sem esta trava, observers/intervalos
  // empilham e travam o WebView do celular.
  if (window.__galeballInjected) return;
  window.__galeballInjected = true;

  function expandShortcut(text) {
    var t = String(text).trim();
    if (t === "/e") return "/extrapolation";
    if (t === "/a") return "/avatar";
    var m = /^\/p\s+(\d+)$/.exec(t);
    if (m) {
      var n = Number(m[1]);
      if (Number.isInteger(n) && n >= 1 && n <= 1000) return "/extrapolation " + n;
    }
    return null;
  }

  document.addEventListener("keydown", function (ev) {
    if (ev.key !== "Tab" && ev.key !== "Enter") return;
    var el = document.activeElement;
    if (!el || (el.tagName !== "INPUT" && el.tagName !== "TEXTAREA")) return;
    var expanded = expandShortcut(el.value || "");
    if (!expanded) return; // fora do intervalo / texto normal: não atrapalha
    ev.preventDefault();
    ev.stopPropagation();
    el.value = expanded;
    el.dispatchEvent(new Event("input", { bubbles: true }));
    // Enter aqui só expande; enviar continua sendo decisão do jogador.
  }, true);

  // ---- Tecla do chat: ~ ^ e/ou Shift direito (configurável) ----
  // Pedido do Márcio: além do Tab/Enter do próprio jogo, um toque nessa
  // tecla abre e fecha o chat rapidão (sequência rápida, como dois cliques
  // ao mesmo tempo — não é toggle em dois toques). Configuração salva em
  // localStorage ("galeball-chat-key") e empurrada pela barra superior:
  // "ambas" (padrão), "til", "shift", "padrao" (nenhuma nova) ou
  // "custom:<code>" com a tecla escolhida pelo jogador.
  // A tecla ~ ^ do ABNT2 é dead key: keydown com key "Dead", code "Quote".
  // Em layout americano o til é Shift+` e chega com key "~".
  function normalizeChatKeyConfig(v) {
    if (v === "ambas" || v === "til" || v === "shift" || v === "padrao") return v;
    if (typeof v === "string" && /^custom:[A-Za-z][A-Za-z0-9]*$/.test(v)) return v;
    return "ambas";
  }
  function chatKeyConfig() {
    try {
      return normalizeChatKeyConfig(
        window.__galeballChatKey || localStorage.getItem("galeball-chat-key"));
    } catch (e) { return "ambas"; }
  }
  function isTildeKey(ev) {
    if (ev.key === "~" || ev.key === "^") return true;
    return ev.key === "Dead" && ev.code === "Quote";
  }
  function isShiftRightKey(ev) {
    return ev.code === "ShiftRight" || (ev.key === "Shift" && ev.location === 2);
  }
  function isChatOpenKey(ev, cfg) {
    if (ev.repeat || ev.ctrlKey || ev.altKey || ev.metaKey) return false;
    if (cfg === "padrao") return false;
    if (cfg === "til") return isTildeKey(ev);
    if (cfg === "shift") return isShiftRightKey(ev);
    if (cfg === "ambas") return isTildeKey(ev) || isShiftRightKey(ev);
    return ev.code === cfg.slice("custom:".length);
  }
  function isTypingTarget(el) {
    return !!(el && (el.tagName === "INPUT" || el.tagName === "TEXTAREA" ||
      el.tagName === "SELECT" || el.isContentEditable));
  }
  // Um toque = abre e fecha rapidão. Sem timer: o fechamento vai numa
  // microtask (0 ms de espera), ainda no mesmo frame e antes da pintura,
  // mas depois que a abertura síncrona já registrou o foco no chat.
  var CHAT_FLASH_CLOSE_MS = 0;
  function scheduleChatFlashClose(fn) {
    if (typeof queueMicrotask === "function") queueMicrotask(fn);
    else if (typeof Promise === "function") Promise.resolve().then(fn);
    else setTimeout(fn, CHAT_FLASH_CLOSE_MS);
  }
  var chatFlashing = false;
  function openChat() {
    // O chat mora no frame do jogo; no documento de cima, mirar nele.
    var doc = gameDocument() || document;
    var win = doc.defaultView || window;
    // Enter sintético: mesmo caminho do Enter físico que abre o chat.
    ["keydown", "keyup"].forEach(function (type) {
      var ev = new win.KeyboardEvent(type,
        { key: "Enter", code: "Enter", bubbles: true, cancelable: true });
      try {
        Object.defineProperty(ev, "keyCode", { value: 13 });
        Object.defineProperty(ev, "which", { value: 13 });
      } catch (e) {}
      ev.__galeballSynthetic = true; // não reentrar no listener abaixo
      (doc.activeElement || doc.body || doc).dispatchEvent(ev);
    });
    // Se o jogo não focou o chat, foca já (sem espera) o único campo de
    // texto visível do frame: na sala é o chat; no lobby há nick + busca,
    // então não mexe. Síncrono para o fechamento logo depois não ser
    // desfeito por um foco atrasado.
    try {
      if (!isTypingTarget(doc.activeElement)) {
        var inputs = Array.prototype.filter.call(
          doc.querySelectorAll("input[type='text'],input:not([type])"),
          function (i) {
            var r = i.getBoundingClientRect();
            return r.width > 0 && r.height > 0 && !i.disabled && !i.readOnly;
          });
        if (inputs.length === 1) inputs[0].focus();
      }
    } catch (e) { /* nunca quebrar a página */ }
    return isTypingTarget(doc.activeElement) ? doc.activeElement : null;
  }
  function closeChat(opened) {
    // Fecha desfocando o chat: o teclado volta pro jogo na hora. Sem Enter
    // (não envia nada) e sem Esc (não abre menu do jogo).
    try {
      var doc = gameDocument() || document;
      var el = (opened && isTypingTarget(opened)) ? opened
        : (isTypingTarget(doc.activeElement) ? doc.activeElement
          : (isTypingTarget(document.activeElement) ? document.activeElement : null));
      if (el && el.blur) el.blur();
      var canvas = doc.querySelector ? doc.querySelector("canvas") : null;
      if (canvas && canvas.focus) canvas.focus();
      else if (doc.body && doc.body.focus) doc.body.focus();
    } catch (e) { /* nunca quebrar a página */ }
  }
  function flashChat() {
    // Sequência de um toque só: abre agora, fecha rapidão.
    if (chatFlashing) return;
    chatFlashing = true;
    var opened = openChat();
    scheduleChatFlashClose(function () {
      closeChat(opened);
      chatFlashing = false;
    });
  }
  document.addEventListener("keydown", function (ev) {
    if (ev.__galeballSynthetic) return;
    if (!isChatOpenKey(ev, chatKeyConfig())) return;
    if (chatFlashing) {
      // Toque extra durante a sequência: ignora sem digitar no chat aberto.
      ev.preventDefault();
      ev.stopPropagation();
      return;
    }
    // Digitando no chat/campo: a tecla é texto, não comando (Enter envia).
    if (isTypingTarget(document.activeElement)) return;
    var gd = gameDocument();
    if (gd && isTypingTarget(gd.activeElement)) return;
    ev.preventDefault();
    ev.stopPropagation();
    flashChat();
  }, true);

  // ---- Barra de navegação do site: fora, sempre ----
  // "HaxBall | News | Play | About | Community" (.header do site) rouba
  // altura do jogo. Some independente do toggle de anúncios, colapsando o
  // espaço. Só no documento principal: dentro do frame do jogo nada aqui
  // roda, então menus, Settings e chat ficam intactos.
  var IS_TOP = (window.top === window.self);
  var CHROME_CSS = [
    "body>.header,body>header,body>nav,.header,header.site-header,.rightbar{display:none!important;height:0!important;width:0!important;visibility:hidden!important;",
    "min-height:0!important;margin:0!important;padding:0!important;border:0!important}",
    // O frame do jogo passa a ocupar a altura toda que a barra liberou.
    ".gameframe{height:100%!important;max-height:100%!important;margin-top:0!important}",
    "html,body{height:100%!important;margin:0!important;padding-top:0!important}"
  ].join("");
  var chromeStyle = null;
  function applyChromeCss() {
    if (!IS_TOP) return;
    if (!chromeStyle) {
      chromeStyle = document.createElement("style");
      chromeStyle.id = "galeball-chrome";
      chromeStyle.textContent = CHROME_CSS;
    }
    var root = document.head || document.documentElement;
    if (root && chromeStyle.parentNode !== root) root.appendChild(chromeStyle);
  }
  function hideSiteChrome() {
    if (!IS_TOP) return;
    try {
      applyChromeCss();
      if (!document.body) return;
      // Fallback estrutural: se o site trocar a classe, a barra ainda some
      // pelos links dela — bloco no topo, baixo, com News/About/Community
      // e sem canvas/chat/controles dentro.
      Array.prototype.forEach.call(document.body.children, function (n) {
        if (n.getAttribute("data-galeball-chrome")) return;
        if (n.querySelector && n.querySelector("canvas,input,textarea,select,iframe")) return;
        var links = n.querySelectorAll ? n.querySelectorAll("a") : [];
        if (links.length < 3) return;
        var texts = Array.prototype.map.call(links, function (a) {
          return (a.textContent || "").trim().toLowerCase();
        });
        var isSiteNav = texts.indexOf("news") !== -1 &&
          texts.indexOf("about") !== -1 && texts.indexOf("community") !== -1;
        if (!isSiteNav) return;
        var r = n.getBoundingClientRect();
        if (r.top > 8 || r.height > 120) return; // só a barra do topo
        n.style.setProperty("display", "none", "important");
        n.style.setProperty("height", "0", "important");
        n.style.setProperty("margin", "0", "important");
        n.style.setProperty("padding", "0", "important");
        n.setAttribute("data-galeball-chrome", "1");
      });
    } catch (e) { /* nunca quebrar a página */ }
  }

  // ---- Bloqueio visual de anúncios (fallback + colapso do espaço) ----
  // Por que a v0.1.0 falhou: seletores estreitos e observer que desligava
  // após 30 s — o anúncio da sala (ex.: banner vertical na lateral direita)
  // entra depois, com container próprio da rede de anúncios. Agora:
  // CSS amplo injetado, observer CONTÍNUO (nunca desliga), remoção de
  // iframes externos, heurística estrutural para banners laterais/topo e
  // colapso do espaço para o jogo ocupar a largura toda.
  if (typeof window.__galeballAdblock === "undefined") window.__galeballAdblock = true;
  var AD_CSS = [
    "ins.adsbygoogle,[id^='google_ads'],[id*='div-gpt-ad'],[id*='gpt-ad'],",
    "[class*='adsbygoogle'],iframe[src*='doubleclick'],iframe[src*='googlesyndication'],",
    "iframe[src*='googleadservices'],iframe[src*='taboola'],iframe[src*='outbrain'],",
    "iframe[src*='criteo'],iframe[src*='adnxs'],iframe[src*='amazon-adsystem'],",
    "iframe[src*='cpmstar'],iframe[src*='freestar'],iframe[src*='adinplay'],",
    "iframe[src*='venatus'],iframe[src*='pub.network'],iframe[src*='mgid'],",
    "iframe[src*='revcontent'],iframe[src*='propeller'],iframe[src*='adsterra'],",
    ".ad-container,.ad-slot,.ad-banner,.ad-wrapper,.ads-container,.advertisement,",
    "[id^='ad-'],[id$='-ad'],[class^='ad-'],[class*=' ad-'],[data-ad-slot],[data-ad-client],",
    "[id*='banner-ad'],[class*='banner-ad'],[id*='side-ad'],[class*='side-ad'],",
    "[id*='ad-container'],[class*='ad-container']",
    "{display:none!important;width:0!important;height:0!important;",
    "min-width:0!important;min-height:0!important;margin:0!important;padding:0!important}",
    // Jogo ocupa tudo que sobrar depois do colapso.
    "html,body{width:100%!important;height:100%!important;margin:0!important;overflow:hidden!important}"
  ].join("");
  var adStyle = null;
  function applyAdCss() {
    if (!window.__galeballAdblock) {
      if (adStyle) { adStyle.remove(); adStyle = null; }
      return;
    }
    if (!adStyle) {
      adStyle = document.createElement("style");
      adStyle.id = "galeball-adblock";
      adStyle.textContent = AD_CSS;
    }
    var root = document.head || document.documentElement;
    if (root && adStyle.parentNode !== root) root.appendChild(adStyle);
  }
  // Hosts externos permitidos em iframe (captcha/login): nunca remover.
  var ALLOWED_FRAME = /(^|\.)(google\.com|gstatic\.com|hcaptcha\.com|cloudflare\.com|haxball\.com)$/;
  function frameHost(src) {
    try { return new URL(src, location.href).hostname; } catch (e) { return ""; }
  }
  function isGameNode(n) {
    // Nunca tocar em algo que contenha o jogo, o chat ou controles.
    return !!(n.querySelector && n.querySelector("canvas,input,textarea,button,select"));
  }
  function collapse(n) {
    n.style.setProperty("display", "none", "important");
    n.style.setProperty("width", "0", "important");
    n.style.setProperty("height", "0", "important");
    n.style.setProperty("flex", "0 0 0", "important");
    n.setAttribute("data-galeball-ad", "1");
  }
  function hideAds() {
    if (!window.__galeballAdblock) return;
    try {
      applyAdCss();
      var vw = window.innerWidth || 0, vh = window.innerHeight || 0;
      // 1) Qualquer iframe externo (anúncio) some; captcha/login ficam.
      document.querySelectorAll("iframe").forEach(function (f) {
        var host = frameHost(f.getAttribute("src") || "");
        if (host && !ALLOWED_FRAME.test(host)) {
          var box = f;
          // Sobe até o container do slot (sem engolir o jogo).
          for (var i = 0; i < 4 && box.parentElement && box.parentElement !== document.body; i++) {
            if (isGameNode(box.parentElement)) break;
            box = box.parentElement;
          }
          collapse(box);
          if (f.parentNode) f.remove();
        }
      });
      // 2) Heurística estrutural: bloco lateral alto e estreito encostado na
      //    borda, ou bloco de topo, sem canvas/chat dentro = banner.
      if (vw && vh && document.body) {
        Array.prototype.forEach.call(document.body.children, function (n) {
          if (n.getAttribute("data-galeball-ad") || isGameNode(n)) return;
          if (!n.querySelector("iframe,img")) return; // banner tem mídia; placar/UI não
          var r = n.getBoundingClientRect();
          if (!r.width || !r.height) return;
          var sideBanner = r.width >= 100 && r.width <= 460 && r.height >= vh * 0.45 &&
            (r.right >= vw - 4 || r.left <= 4);
          var topBanner = r.height >= 40 && r.height <= 200 && r.width >= vw * 0.6 && r.top <= 4;
          var cornerBox = r.width <= 220 && r.height <= 220 && r.top <= 4 && r.left <= 4 &&
            /^(DIV|ASIDE|SECTION)$/.test(n.tagName);
          if (sideBanner || topBanner || cornerBox) collapse(n);
        });
      }
      // 3) Avisa o jogo que o espaço mudou — só quando algo colapsou nesta
      //    varredura (resize a cada sweep travava o Android em loop).
      if (document.querySelector("[data-galeball-ad]:not([data-galeball-resized])")) {
        document.querySelectorAll("[data-galeball-ad]").forEach(function (n) {
          n.setAttribute("data-galeball-resized", "1");
        });
        window.dispatchEvent(new Event("resize"));
      }
    } catch (e) { /* nunca quebrar a página */ }
  }
  function sweep() { hideSiteChrome(); hideAds(); }
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", sweep);
  } else { sweep(); }
  var timer = null;
  var observer = new MutationObserver(function () {
    clearTimeout(timer);
    timer = setTimeout(sweep, 350); // debounce curto, sem loop apertado
  });
  // Observer contínuo: anúncio de sala entra minutos depois do load.
  // No initialization_script do WebView2 o documento pode ainda não ter
  // documentElement: observar sem ele lançava exceção e matava o resto do
  // script (controles de toque nunca registravam). Adia até existir.
  function startObserver() {
    if (document.documentElement) {
      observer.observe(document.documentElement, { childList: true, subtree: true });
    } else {
      document.addEventListener("DOMContentLoaded", startObserver);
    }
  }
  startObserver();
  setInterval(sweep, 4000); // rede de segurança barata
  window.addEventListener("galeball-adblock", hideAds);

  // Controles de toque SÓ no Android (tablet): joystick analógico virtual +
  // botão de CHUTAR, disparando os mesmos eventos de tecla que o jogo escuta.
  // No Windows nada aparece (teclado físico manda). Dá para escondê-los no "×".
  // Não é automação: é o dedo do jogador.
  // O jogo roda dentro do iframe .gameframe (mesma origem). No Android o
  // script é injetado no documento principal: disparar a tecla só aqui em
  // cima nunca chega ao jogo — joystick/CHUTAR pareciam mortos. A tecla vai
  // para o documento do frame (e também para o principal, por segurança).
  function gameDocument() {
    try {
      var f = document.querySelector("iframe.gameframe");
      return f && f.contentDocument ? f.contentDocument : null;
    } catch (e) { return null; }
  }
  function sendKey(key, code, type) {
    var gd = gameDocument();
    if (gd) {
      var gev = new gd.defaultView.KeyboardEvent(type,
        { key: key, code: code, bubbles: true, cancelable: true });
      (gd.activeElement || gd.body || gd).dispatchEvent(gev);
    }
    var ev = new KeyboardEvent(type, { key: key, code: code, bubbles: true, cancelable: true });
    (document.activeElement || document.body).dispatchEvent(ev);
    document.dispatchEvent(ev);
  }
  function typingInChat() {
    var gd = gameDocument();
    var el = (gd && gd.activeElement) || document.activeElement;
    return !!(el && (el.tagName === "INPUT" || el.tagName === "TEXTAREA"));
  }
  function addTouchControls() {
    if (!/Android/i.test(navigator.userAgent)) return; // Windows: sem controles
    if (!document.body || document.getElementById("galeball-touch")) return;
    var wrap = document.createElement("div");
    wrap.id = "galeball-touch";
    document.body.appendChild(wrap);

    // --- Joystick (canto inferior esquerdo) ---
    var R = 65; // raio da base (130px)
    var base = document.createElement("div");
    base.setAttribute("style", "position:fixed;z-index:99999;left:18px;bottom:18px;" +
      "width:130px;height:130px;border-radius:50%;" +
      "border:1px solid rgba(255,255,255,.35);background:rgba(18,24,38,.55);" +
      "touch-action:none;user-select:none;-webkit-user-select:none;");
    var knob = document.createElement("div");
    knob.setAttribute("style", "position:absolute;left:50%;top:50%;width:56px;height:56px;" +
      "border-radius:50%;background:rgba(34,211,166,.75);" +
      "border:1px solid rgba(255,255,255,.5);transform:translate(-50%,-50%);" +
      "touch-action:none;pointer-events:none;");
    base.appendChild(knob);
    wrap.appendChild(base);

    var joyId = null;      // identifier do toque do joystick (multitoque)
    var pressed = {};      // teclas direcionais atualmente pressionadas
    function setDirs(dirs) {
      ["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight"].forEach(function (k) {
        var want = dirs.indexOf(k) !== -1;
        if (want && !pressed[k]) { pressed[k] = true; sendKey(k, k, "keydown"); }
        if (!want && pressed[k]) { delete pressed[k]; sendKey(k, k, "keyup"); }
      });
    }
    function joyMove(t) {
      var r = base.getBoundingClientRect();
      var dx = t.clientX - (r.left + R), dy = t.clientY - (r.top + R);
      var dist = Math.hypot(dx, dy), max = R - 28;
      if (dist > max) { dx = dx / dist * max; dy = dy / dist * max; dist = max; }
      knob.style.transform = "translate(calc(-50% + " + dx + "px), calc(-50% + " + dy + "px))";
      if (dist < R * 0.18) { setDirs([]); return; } // zona morta ~18%
      // 8 direções: setor de 45° a partir do ângulo do knob.
      var sector = Math.round(Math.atan2(dy, dx) / (Math.PI / 4));
      var dirs = [
        ["ArrowRight"], ["ArrowRight", "ArrowDown"], ["ArrowDown"],
        ["ArrowLeft", "ArrowDown"], ["ArrowLeft"], ["ArrowLeft", "ArrowUp"],
        ["ArrowUp"], ["ArrowRight", "ArrowUp"]
      ][(sector + 8) % 8];
      setDirs(dirs);
    }
    function joyEnd() {
      joyId = null;
      knob.style.transform = "translate(-50%,-50%)";
      setDirs([]);
    }
    base.addEventListener("touchstart", function (e) {
      e.preventDefault();
      if (joyId !== null || typingInChat()) return;
      joyId = e.changedTouches[0].identifier;
      joyMove(e.changedTouches[0]);
    }, { passive: false });
    base.addEventListener("touchmove", function (e) {
      e.preventDefault();
      for (var i = 0; i < e.changedTouches.length; i++) {
        if (e.changedTouches[i].identifier === joyId) joyMove(e.changedTouches[i]);
      }
    }, { passive: false });
    var joyUp = function (e) {
      e.preventDefault();
      for (var i = 0; i < e.changedTouches.length; i++) {
        if (e.changedTouches[i].identifier === joyId) joyEnd();
      }
    };
    base.addEventListener("touchend", joyUp, { passive: false });
    base.addEventListener("touchcancel", joyUp, { passive: false });

    // --- Botão CHUTAR (canto inferior direito) ---
    var kick = document.createElement("button");
    kick.textContent = "CHUTAR";
    kick.setAttribute("style", "position:fixed;z-index:99999;right:18px;bottom:24px;" +
      "width:84px;height:84px;border-radius:50%;" +
      "border:1px solid rgba(255,255,255,.4);background:rgba(255,176,32,.6);" +
      "color:#0a0e17;font-size:14px;font-weight:700;" +
      "touch-action:none;user-select:none;-webkit-user-select:none;" +
      "transition:transform .06s,opacity .06s;");
    var kickId = null; // identifier próprio: chute + joystick simultâneos
    kick.addEventListener("touchstart", function (e) {
      e.preventDefault();
      if (kickId !== null || typingInChat()) return;
      kickId = e.changedTouches[0].identifier;
      kick.style.transform = "scale(.92)"; kick.style.opacity = ".85";
      sendKey("x", "KeyX", "keydown");
    }, { passive: false });
    var kickUp = function (e) {
      e.preventDefault();
      for (var i = 0; i < e.changedTouches.length; i++) {
        if (e.changedTouches[i].identifier === kickId) {
          kickId = null;
          kick.style.transform = ""; kick.style.opacity = "";
          sendKey("x", "KeyX", "keyup");
        }
      }
    };
    kick.addEventListener("touchend", kickUp, { passive: false });
    kick.addEventListener("touchcancel", kickUp, { passive: false });
    wrap.appendChild(kick);

    // --- Setas (alternativa ao joystick, escolha salva) ---
    var dpad = document.createElement("div");
    dpad.setAttribute("style", "position:fixed;z-index:99999;left:18px;bottom:18px;" +
      "display:none;grid-template-columns:46px 46px 46px;grid-template-rows:46px 46px 46px;");
    [["ArrowUp","▲",2,1],["ArrowLeft","◀",1,2],["ArrowRight","▶",3,2],["ArrowDown","▼",2,3]].forEach(function (cfg) {
      var b = document.createElement("button");
      b.textContent = cfg[1];
      b.setAttribute("style", "grid-column:" + cfg[2] + ";grid-row:" + cfg[3] + ";" +
        "background:rgba(18,24,38,.6);color:#22d3a6;border:1px solid rgba(34,211,166,.7);" +
        "font-size:20px;touch-action:none;user-select:none;-webkit-user-select:none;");
      b.addEventListener("touchstart", function (e) {
        e.preventDefault(); if (typingInChat()) return;
        if (!pressed[cfg[0]]) { pressed[cfg[0]] = true; sendKey(cfg[0], cfg[0], "keydown"); }
      }, { passive: false });
      var up = function (e) {
        e.preventDefault();
        if (pressed[cfg[0]]) { delete pressed[cfg[0]]; sendKey(cfg[0], cfg[0], "keyup"); }
      };
      b.addEventListener("touchend", up, { passive: false });
      b.addEventListener("touchcancel", up, { passive: false });
      dpad.appendChild(b);
    });
    wrap.appendChild(dpad);
    var toggle = document.createElement("button");
    toggle.setAttribute("style", "position:fixed;z-index:99999;left:52px;bottom:160px;" +
      "height:32px;padding:0 14px;border-radius:999px;border:1px solid rgba(34,211,166,.7);" +
      "background:rgba(18,24,38,.7);color:#e6edf7;font-size:13px;font-weight:700;");
    function setCtrl(arrows) {
      base.style.display = arrows ? "none" : "block";
      dpad.style.display = arrows ? "grid" : "none";
      toggle.textContent = arrows ? "Joystick" : "Setas";
      joyEnd();
      try { localStorage.setItem("galeball-ctrl", arrows ? "setas" : "joystick"); } catch (e) {}
    }
    var arrowsMode = false;
    try { arrowsMode = localStorage.getItem("galeball-ctrl") === "setas"; } catch (e) {}
    toggle.addEventListener("click", function () { arrowsMode = !arrowsMode; setCtrl(arrowsMode); });
    wrap.appendChild(toggle);
    setCtrl(arrowsMode);

    // --- Personalização: modo, transparência e tamanho (salvo) ---
    var cfg = { mode: arrowsMode ? "setas" : "joystick", opacity: 0.85, size: 1 };
    try { var saved = JSON.parse(localStorage.getItem("galeball-ctrl-cfg") || "null"); if (saved) cfg = saved; } catch (e) {}
    function applyCfg() {
      [base, dpad, kick].forEach(function (el) {
        el.style.opacity = cfg.opacity;
        el.style.transform = "scale(" + cfg.size + ")";
        el.style.transformOrigin = el === kick ? "bottom right" : "bottom left";
      });
      base.style.display = cfg.mode === "joystick" ? "block" : "none";
      dpad.style.display = cfg.mode === "joystick" ? "none" : "grid";
      dpad.style.borderRadius = cfg.mode === "botoes" ? "50%" : "0";
      Array.prototype.forEach.call(dpad.children, function (b) {
        b.style.borderRadius = cfg.mode === "botoes" ? "50%" : "6px";
      });
      toggle.textContent = cfg.mode === "joystick" ? "Setas" : (cfg.mode === "setas" ? "Botões" : "Joystick");
      try { localStorage.setItem("galeball-ctrl-cfg", JSON.stringify(cfg)); } catch (e) {}
    }
    toggle.onclick = function () {
      cfg.mode = cfg.mode === "joystick" ? "setas" : (cfg.mode === "setas" ? "botoes" : "joystick");
      joyEnd(); applyCfg();
    };
    var gear = document.createElement("button");
    gear.textContent = "⚙";
    gear.setAttribute("style", "position:fixed;z-index:99999;left:150px;bottom:160px;" +
      "width:32px;height:32px;border-radius:50%;border:1px solid rgba(34,211,166,.7);" +
      "background:rgba(18,24,38,.7);color:#e6edf7;font-size:16px;");
    var panel = document.createElement("div");
    panel.setAttribute("style", "position:fixed;z-index:100000;left:18px;bottom:202px;display:none;" +
      "background:rgba(10,14,23,.92);color:#e6edf7;border:1px solid #22d3a6;border-radius:14px;" +
      "padding:14px;font:14px sans-serif;width:230px;");
    panel.innerHTML = "<b>Controles</b><br><br>" +
      "Modo: <button data-m='joystick'>Joystick</button> <button data-m='setas'>Setas</button> <button data-m='botoes'>Botões</button><br><br>" +
      "Transparência<br><input id='gb-op' type='range' min='20' max='100' style='width:100%'><br>" +
      "Tamanho<br><input id='gb-sz' type='range' min='60' max='150' style='width:100%'><br><br>" +
      "Tecla do chat (abre e fecha)<br><select id='gb-chatkey' style='width:100%'>" +
      "<option value='ambas'>~ ^ + Shift direito</option>" +
      "<option value='til'>~ ^</option>" +
      "<option value='shift'>Shift direito</option>" +
      "<option value='padrao'>Tab/Enter</option></select>";
    gear.addEventListener("click", function () {
      panel.style.display = panel.style.display === "none" ? "block" : "none";
    });
    panel.querySelectorAll("button[data-m]").forEach(function (b) {
      b.addEventListener("click", function () { cfg.mode = b.getAttribute("data-m"); joyEnd(); applyCfg(); });
    });
    var op = panel.querySelector('#gb-op'), sz = panel.querySelector('#gb-sz');
    op.value = Math.round(cfg.opacity * 100); sz.value = Math.round(cfg.size * 100);
    op.addEventListener("input", function () { cfg.opacity = op.value / 100; applyCfg(); });
    sz.addEventListener("input", function () { cfg.size = sz.value / 100; applyCfg(); });
    var ck = panel.querySelector('#gb-chatkey');
    ck.value = chatKeyConfig();
    if (ck.selectedIndex < 0) ck.value = "ambas"; // custom: só pela barra do PC
    ck.addEventListener("change", function () {
      window.__galeballChatKey = ck.value;
      try { localStorage.setItem("galeball-chat-key", ck.value); } catch (e) {}
    });
    wrap.appendChild(gear); wrap.appendChild(panel);
    applyCfg();

    var hide = document.createElement("button");
    hide.textContent = "×";
    hide.setAttribute("style", "position:fixed;z-index:99999;left:12px;bottom:160px;" +
      "width:32px;height:32px;border-radius:50%;border:1px solid rgba(255,255,255,.35);" +
      "background:rgba(18,24,38,.55);color:#e6edf7;font-size:16px;");
    hide.addEventListener("click", function () {
      joyEnd();
      if (kickId !== null) { kickId = null; sendKey("x", "KeyX", "keyup"); }
      wrap.style.display = "none";
    });
    wrap.appendChild(hide);
  }
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", addTouchControls);
  } else { addTouchControls(); }
})();
"#;

#[cfg(desktop)]
fn layout_game(window: &tauri::Window, game: &tauri::Webview) {
    if let Ok(size) = window.inner_size() {
        let scale = window.scale_factor().unwrap_or(1.0);
        // Em tela cheia o jogo cobre a janela inteira (barra some atrás dele);
        // fora dela, fica abaixo da barra superior de 48px.
        let top = if window.is_fullscreen().unwrap_or(false) { 0.0 } else { TOPBAR_H };
        let w = size.width as f64 / scale;
        let h = (size.height as f64 / scale - top).max(0.0);
        let _ = game.set_position(LogicalPosition::new(0.0, top));
        let _ = game.set_size(LogicalSize::new(w, h));
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Android: injeta atalhos/adblock CSS/toque a cada carga do jogo.
        // (No desktop o script já entra como initialization_script da filha.)
        .on_page_load(|webview, payload| {
            #[cfg(mobile)]
            if payload.url().host_str().map(|h| host_matches(h, "haxball.com")).unwrap_or(false) {
                let _ = webview.eval(INJECTED_SCRIPT);
                let _ = webview.eval(UPDATE_SCRIPT);
            }
            #[cfg(desktop)]
            if payload.url().host_str().map(|h| host_matches(h, "haxball.com")).unwrap_or(false) {
                // Rede de segurança: além do initialization_script, reinjeta
                // a cada carga para a barra do site e os anúncios sumirem.
                let _ = webview.eval(INJECTED_SCRIPT);
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            save_settings,
            set_chat_key,
            set_adblock,
            set_boost,
            process_metrics,
            reload_game,
            open_external,
            toggle_fullscreen,
            exit_fullscreen
        ])
        .setup(|app| {
            #[cfg(mobile)]
            {
                // Android: webview única direto no HaxBall oficial (iframe é
                // bloqueado por X-Frame-Options). Atalhos, fallback de
                // anúncios e botões de toque vão no script injetado; o
                // teclado físico fala direto com a página do jogo.
                let url: tauri::Url = GAME_URL.parse().expect("URL do jogo");
                if let Some(wv) = app.get_webview("main") {
                    let _ = wv.navigate(url);
                }
                return Ok(());
            }
            #[cfg(desktop)]
            {
            let window = app.get_window("main").expect("janela main");
            let domains = load_adblock_domains(app.handle());
            let url: tauri::Url = GAME_URL.parse().expect("URL do jogo");
            let builder = tauri::webview::WebviewBuilder::new("haxball", WebviewUrl::External(url))
                .initialization_script(INJECTED_SCRIPT)
                .on_navigation(|u| {
                    // A moldura só navega no HaxBall; links externos não tomam a janela.
                    u.host_str().map(|h| host_matches(h, "haxball.com")).unwrap_or(false)
                });
            let game = window.add_child(
                builder,
                LogicalPosition::new(0.0, TOPBAR_H),
                LogicalSize::new(1280.0, 800.0 - TOPBAR_H),
            )?;
            layout_game(&window, &game);
            install_adblock_filter(&game, domains);
            install_fullscreen_keys(&game, window.clone());

            let win2 = window.clone();
            window.on_window_event(move |event| {
                if let tauri::WindowEvent::Resized(_) = event {
                    if let Some(game) = win2.app_handle().get_webview("haxball") {
                        layout_game(&win2, &game);
                    }
                }
            });
            Ok(())
            }
        })
        .run(tauri::generate_context!())
        .expect("erro ao iniciar a Galeball");
}
