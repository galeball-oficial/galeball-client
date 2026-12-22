// Verificador de atualização da Galeball.
//
// Consulta a release mais recente do GitHub e, se houver versão maior que a
// atual, a UI mostra um botão discreto "Atualização disponível" que baixa o
// instalador (Windows) ou o APK (Android) em um clique. Nada é instalado
// sozinho, nada trava o jogo e nenhum dado do usuário é enviado: é um GET
// público à API do GitHub, sem token e sem identificação além do padrão do
// navegador/webview.
//
// Por que não o plugin oficial tauri-plugin-updater? Ele exige assinar cada
// release com chave privada (guardada fora do repositório, ex.: secret do
// GitHub Actions) e gerar o latest.json assinado no workflow. Sem essa
// infraestrutura de assinatura montada, o aviso com download em um clique é
// o caminho seguro — e funciona igual no Android, onde o updater do Tauri
// nem é suportado.

// Manter em sincronia com package.json / tauri.conf.json / Cargo.toml.
// (Em runtime, a UI tenta ler a versão real via Tauri antes de usar isto.)
export const CURRENT_VERSION = "0.1.3";

export const RELEASES_API =
  "https://api.github.com/repos/galeball-oficial/galeball-client/releases/latest";

/** "v0.1.3" / "0.1.3" -> [0, 1, 1]; inválido -> null. */
export function parseVersion(v) {
  if (typeof v !== "string") return null;
  const m = v.trim().match(/^v?(\d+)\.(\d+)\.(\d+)(?:[-+].*)?$/);
  if (!m) return null;
  return [Number(m[1]), Number(m[2]), Number(m[3])];
}

/** >0 se a>b, <0 se a<b, 0 se iguais; null se alguma for inválida. */
export function compareVersions(a, b) {
  const pa = parseVersion(a);
  const pb = parseVersion(b);
  if (!pa || !pb) return null;
  for (let i = 0; i < 3; i++) {
    if (pa[i] !== pb[i]) return pa[i] - pb[i];
  }
  return 0;
}

export function isNewerVersion(candidate, current) {
  const c = compareVersions(candidate, current);
  return c !== null && c > 0;
}

/** Escolhe o asset da plataforma; sem asset, cai para a página da release. */
export function pickAsset(release, platform) {
  const assets = Array.isArray(release?.assets) ? release.assets : [];
  const byName = (re) =>
    assets.find((a) => re.test(a?.name || "") && a?.browser_download_url);
  const asset =
    platform === "android"
      ? byName(/\.apk$/i)
      : byName(/setup\.exe$/i) || byName(/\.exe$/i);
  return asset?.browser_download_url || release?.html_url || null;
}

export function detectPlatform(userAgent = "") {
  return /android/i.test(userAgent) ? "android" : "windows";
}

/**
 * Retorna { version, url, pageUrl } se houver atualização, senão null.
 * Qualquer erro (offline, rate limit, JSON estranho) vira null: o
 * verificador nunca pode atrapalhar abrir/jogar.
 */
export async function checkForUpdate({
  currentVersion = CURRENT_VERSION,
  platform = "windows",
  fetchFn = globalThis.fetch,
} = {}) {
  try {
    const res = await fetchFn(RELEASES_API, {
      headers: { Accept: "application/vnd.github+json" },
      cache: "no-store",
    });
    if (!res?.ok) return null;
    const release = await res.json();
    if (!release || release.draft || release.prerelease) return null;
    const version = String(release.tag_name || "").replace(/^v/i, "");
    if (!isNewerVersion(version, currentVersion)) return null;
    const url = pickAsset(release, platform);
    if (!url) return null;
    return { version, url, pageUrl: release.html_url || url };
  } catch {
    return null;
  }
}
