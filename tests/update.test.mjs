import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
  CURRENT_VERSION,
  parseVersion,
  compareVersions,
  isNewerVersion,
  pickAsset,
  detectPlatform,
  checkForUpdate,
} from "../src/update.js";

test("parseVersion aceita com/sem v e rejeita lixo", () => {
  assert.deepEqual(parseVersion("v0.1.1"), [0, 1, 1]);
  assert.deepEqual(parseVersion("1.2.3"), [1, 2, 3]);
  assert.equal(parseVersion("latest"), null);
  assert.equal(parseVersion(""), null);
  assert.equal(parseVersion(null), null);
});

test("compareVersions ordena por major/minor/patch, não por texto", () => {
  assert.ok(compareVersions("0.1.1", "0.1.0") > 0);
  assert.ok(compareVersions("0.2.0", "0.1.9") > 0);
  assert.ok(compareVersions("0.10.0", "0.9.9") > 0); // 10 > 9 numericamente
  assert.ok(compareVersions("1.0.0", "0.9.9") > 0);
  assert.equal(compareVersions("v0.1.1", "0.1.1"), 0);
  assert.ok(compareVersions("0.1.0", "0.1.1") < 0);
  assert.equal(compareVersions("lixo", "0.1.1"), null);
});

test("isNewerVersion: só avisa se for maior de verdade", () => {
  assert.equal(isNewerVersion("0.1.2", "0.1.1"), true);
  assert.equal(isNewerVersion("0.1.1", "0.1.1"), false);
  assert.equal(isNewerVersion("0.1.0", "0.1.1"), false);
  assert.equal(isNewerVersion("", "0.1.1"), false);
});

const release = {
  tag_name: "v0.2.0",
  html_url: "https://github.com/galeball-client/galeball-client/releases/tag/v0.2.0",
  assets: [
    { name: "Galeball-portatil.zip", browser_download_url: "https://x/portatil.zip" },
    { name: "Galeball_0.2.0_x64-setup.exe", browser_download_url: "https://x/setup.exe" },
    { name: "Galeball-android.apk", browser_download_url: "https://x/app.apk" },
  ],
};

test("pickAsset escolhe instalador no Windows e APK no Android", () => {
  assert.equal(pickAsset(release, "windows"), "https://x/setup.exe");
  assert.equal(pickAsset(release, "android"), "https://x/app.apk");
  assert.equal(pickAsset({ html_url: "https://x/rel", assets: [] }, "windows"), "https://x/rel");
  assert.equal(pickAsset(null, "windows"), null);
});

test("detectPlatform", () => {
  assert.equal(detectPlatform("Mozilla/5.0 (Linux; Android 13)"), "android");
  assert.equal(detectPlatform("Mozilla/5.0 (Windows NT 10.0)"), "windows");
});

const fakeFetch = (body, ok = true) => async () => ({ ok, json: async () => body });

test("checkForUpdate avisa quando a release é mais nova", async () => {
  const up = await checkForUpdate({
    currentVersion: "0.1.1", platform: "windows", fetchFn: fakeFetch(release),
  });
  assert.equal(up.version, "0.2.0");
  assert.equal(up.url, "https://x/setup.exe");
});

test("checkForUpdate cala na mesma versão, em prerelease e em erro", async () => {
  assert.equal(await checkForUpdate({
    currentVersion: "0.2.0", fetchFn: fakeFetch(release),
  }), null);
  assert.equal(await checkForUpdate({
    currentVersion: "0.1.1", fetchFn: fakeFetch({ ...release, prerelease: true }),
  }), null);
  assert.equal(await checkForUpdate({
    currentVersion: "0.1.1", fetchFn: fakeFetch({}, false),
  }), null);
  assert.equal(await checkForUpdate({
    currentVersion: "0.1.1",
    fetchFn: async () => { throw new Error("offline"); },
  }), null);
});

test("CURRENT_VERSION bate com package.json e tauri.conf.json", () => {
  const pkg = JSON.parse(readFileSync(new URL("../package.json", import.meta.url), "utf8"));
  const conf = JSON.parse(readFileSync(new URL("../src-tauri/tauri.conf.json", import.meta.url), "utf8"));
  assert.equal(CURRENT_VERSION, pkg.version);
  assert.equal(CURRENT_VERSION, conf.version);
});

test("UI tem botão de atualização e CSP libera a API do GitHub", () => {
  const html = readFileSync(new URL("../src/index.html", import.meta.url), "utf8");
  const main = readFileSync(new URL("../src/main.js", import.meta.url), "utf8");
  const conf = readFileSync(new URL("../src-tauri/tauri.conf.json", import.meta.url), "utf8");
  assert.ok(html.includes('id="btn-update"'));
  assert.ok(main.includes("checkForUpdate") && main.includes("open_external"));
  assert.ok(conf.includes("https://api.github.com"));
});
