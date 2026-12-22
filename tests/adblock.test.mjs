import { test } from "node:test";
import assert from "node:assert/strict";
import { parseDomainList, hostMatches, isBlockedHost, isBlockedUrl } from "../src/adblock.js";

const domains = parseDomainList(`
# comentário
doubleclick.net
*.googlesyndication.com
googleadservices.com

taboola.com
`);

test("parseDomainList ignora comentários e vazios, remove *.", () => {
  assert.deepEqual(domains, [
    "doubleclick.net",
    "googlesyndication.com",
    "googleadservices.com",
    "taboola.com",
  ]);
});

test("hostMatches: exato e subdomínio, sem falso positivo", () => {
  assert.equal(hostMatches("doubleclick.net", "doubleclick.net"), true);
  assert.equal(hostMatches("ads.doubleclick.net", "doubleclick.net"), true);
  assert.equal(hostMatches("notdoubleclick.net", "doubleclick.net"), false);
  assert.equal(hostMatches("doubleclick.net.evil.com", "doubleclick.net"), false);
});

test("bloqueia hosts de anúncios e subdomínios", () => {
  assert.equal(isBlockedHost("pagead2.googlesyndication.com", domains), true);
  assert.equal(isBlockedHost("www.googleadservices.com", domains), true);
  assert.equal(isBlockedHost("cdn.taboola.com", domains), true);
});

test("nunca bloqueia haxball.com", () => {
  assert.equal(isBlockedHost("www.haxball.com", domains), false);
  assert.equal(isBlockedHost("haxball.com", ["haxball.com"]), false);
  assert.equal(isBlockedHost("p2p.haxball.com", ["haxball.com"]), false);
});

test("não bloqueia hosts comuns", () => {
  assert.equal(isBlockedHost("example.com", domains), false);
  assert.equal(isBlockedHost("", domains), false);
});

test("isBlockedUrl extrai o host e tolera URL inválida", () => {
  assert.equal(isBlockedUrl("https://ads.doubleclick.net/x.js", domains), true);
  assert.equal(isBlockedUrl("https://www.haxball.com/play", domains), false);
  assert.equal(isBlockedUrl("não é url", domains), false);
});

import { readFileSync } from "node:fs";
const realDomains = parseDomainList(readFileSync(new URL("../adblock-domains.txt", import.meta.url), "utf8"));
const libRs = readFileSync(new URL("../src-tauri/src/lib.rs", import.meta.url), "utf8");

test("lista real bloqueia redes que servem banner em jogo (Tibia e afins)", () => {
  for (const host of [
    "pagead2.googlesyndication.com", "securepubads.g.doubleclick.net",
    "ads.cpmstar.com", "a.pub.network", "cdn.adinplay.com",
    "hb.venatus.com", "s.amazon-adsystem.com", "ads.revcontent.com",
  ]) assert.equal(isBlockedHost(host, realDomains), true, host);
  assert.equal(isBlockedHost("www.haxball.com", realDomains), false);
  assert.equal(isBlockedHost("p2p.haxball.com", realDomains), false);
});

test("fallback visual é contínuo e colapsa o espaço (sem desligar em 30s)", () => {
  assert.ok(!libRs.includes("observer.disconnect"), "observer não pode desligar");
  assert.ok(libRs.includes("setInterval(sweep"), "rede de segurança periódica");
  assert.ok(libRs.includes("ALLOWED_FRAME"), "captcha/login preservados");
  assert.ok(libRs.includes("sideBanner"), "heurística do banner lateral");
});

test("F11 alterna e Esc NÃO sai da tela cheia", () => {
  assert.ok(libRs.includes("VK_F11") && !libRs.includes("VK_ESCAPE"));
  assert.ok(libRs.includes("add_AcceleratorKeyPressed"));
  const mainJs = readFileSync(new URL("../src/main.js", import.meta.url), "utf8");
  assert.ok(mainJs.includes('"F11"') && !mainJs.includes("exit_fullscreen"));
});

test("barra de navegação do site some e o jogo ocupa a tela toda", () => {
  assert.ok(libRs.includes("hideSiteChrome"), "função que remove a barra do site");
  assert.ok(libRs.includes("body>.header"), "CSS esconde o .header do site");
  assert.ok(libRs.includes(".gameframe{height:100%"), "frame do jogo ocupa a altura toda");
  // Fallback estrutural pelos links, só no documento principal (menus do
  // jogo, Settings e chat ficam intactos dentro do frame).
  assert.ok(libRs.includes('"news"') && libRs.includes('"about"') && libRs.includes('"community"'));
  assert.ok(libRs.includes("window.top === window.self"), "só no documento principal");
  assert.ok(libRs.includes("data-galeball-chrome"));
});
