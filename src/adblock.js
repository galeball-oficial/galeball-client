// Matching puro de domínios de anúncios.
// Espelha a lógica Rust em src-tauri/src/lib.rs (host_matches / is_blocked_host).
// Nunca bloqueia haxball.com nem subdomínios dele.

export const NEVER_BLOCK = ["haxball.com"];

export function parseDomainList(text) {
  return String(text)
    .split(/\r?\n/)
    .map((l) => l.trim().toLowerCase())
    .filter((l) => l && !l.startsWith("#"))
    .map((l) => l.replace(/^\*\./, "").replace(/^\./, ""));
}

export function hostMatches(host, domain) {
  const h = String(host).toLowerCase();
  const d = String(domain).toLowerCase();
  return h === d || h.endsWith("." + d);
}

export function isBlockedHost(host, domains) {
  if (!host) return false;
  const h = String(host).toLowerCase();
  if (NEVER_BLOCK.some((d) => hostMatches(h, d))) return false;
  return domains.some((d) => hostMatches(h, d));
}

export function isBlockedUrl(url, domains) {
  try {
    return isBlockedHost(new URL(url).hostname, domains);
  } catch {
    return false;
  }
}
