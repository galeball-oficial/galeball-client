import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
  normalizeChatKeyConfig,
  isTildeKey,
  isShiftRightKey,
  isChatOpenKey,
  isChatFlashKey,
  chatFlashPlan,
  CHAT_FLASH_CLOSE_MS,
  scheduleChatFlashClose,
  describeChatKey,
} from "../src/chatkey.js";

// Eventos como o navegador entrega (keydown).
const tilABNT = { key: "Dead", code: "Quote" };              // ~ no ABNT2
const circABNT = { key: "Dead", code: "Quote", shiftKey: true }; // ^ no ABNT2
const tilUS = { key: "~", code: "Backquote", shiftKey: true };   // Shift+` US
const shiftDir = { key: "Shift", code: "ShiftRight", location: 2, shiftKey: true };
const shiftEsq = { key: "Shift", code: "ShiftLeft", location: 1, shiftKey: true };

test("padrão 'ambas': ~ ^ e Shift direito abrem o chat", () => {
  for (const ev of [tilABNT, circABNT, tilUS, shiftDir]) {
    assert.equal(isChatOpenKey(ev, "ambas"), true, JSON.stringify(ev));
    assert.equal(isChatOpenKey(ev, undefined), true, "sem config = padrão");
  }
});

test("'til': só a tecla ~ ^ abre; Shift direito não", () => {
  assert.equal(isChatOpenKey(tilABNT, "til"), true);
  assert.equal(isChatOpenKey(circABNT, "til"), true);
  assert.equal(isChatOpenKey(shiftDir, "til"), false);
});

test("'shift': só o Shift direito abre; ~ ^ e Shift esquerdo não", () => {
  assert.equal(isChatOpenKey(shiftDir, "shift"), true);
  assert.equal(isChatOpenKey(tilABNT, "shift"), false);
  assert.equal(isChatOpenKey(shiftEsq, "shift"), false);
  assert.equal(isChatOpenKey(shiftEsq, "ambas"), false);
});

test("'padrao': nenhuma tecla nova abre (Tab/Enter do jogo seguem)", () => {
  for (const ev of [tilABNT, shiftDir, { key: "Enter", code: "Enter" }, { key: "Tab", code: "Tab" }]) {
    assert.equal(isChatOpenKey(ev, "padrao"), false, JSON.stringify(ev));
  }
});

test("teclas vizinhas não abrem: ´ `, Ç, letras, X de chute", () => {
  const vizinhas = [
    { key: "Dead", code: "BracketLeft" }, // ´ ` no ABNT2
    { key: "ç", code: "Semicolon" },
    { key: "'", code: "Backquote" },      // ' " no ABNT2 (posição do ` US)
    { key: "x", code: "KeyX" },
    { key: "ArrowUp", code: "ArrowUp" },
    { key: " ", code: "Space" },
  ];
  for (const ev of vizinhas) {
    assert.equal(isChatOpenKey(ev, "ambas"), false, JSON.stringify(ev));
  }
});

test("repetição e combos com Ctrl/Alt/Meta não abrem", () => {
  assert.equal(isChatOpenKey({ ...tilABNT, repeat: true }, "ambas"), false);
  assert.equal(isChatOpenKey({ ...shiftDir, repeat: true }, "ambas"), false);
  assert.equal(isChatOpenKey({ ...tilABNT, ctrlKey: true }, "ambas"), false);
  assert.equal(isChatOpenKey({ ...shiftDir, altKey: true }, "ambas"), false);
  assert.equal(isChatOpenKey({ ...tilABNT, metaKey: true }, "ambas"), false);
});

test("custom: tecla escolhida pelo jogador, por code", () => {
  assert.equal(isChatOpenKey({ key: "t", code: "KeyT" }, "custom:KeyT"), true);
  assert.equal(isChatOpenKey({ key: "T", code: "KeyT", shiftKey: true }, "custom:KeyT"), true);
  assert.equal(isChatOpenKey(tilABNT, "custom:KeyT"), false);
  assert.equal(isChatOpenKey({ key: "F9", code: "F9" }, "custom:F9"), true);
});

test("config inválida cai no padrão 'ambas'", () => {
  for (const bad of [null, undefined, "", "banana", "custom:", "custom:Key T", "custom:../x", 42]) {
    assert.equal(normalizeChatKeyConfig(bad), "ambas", String(bad));
  }
  assert.equal(normalizeChatKeyConfig(" til "), "til");
  assert.equal(normalizeChatKeyConfig("custom:ShiftRight"), "custom:ShiftRight");
});

test("isTildeKey / isShiftRightKey isolados", () => {
  assert.equal(isTildeKey({ key: "^", code: "Digit6", shiftKey: true }), true);
  assert.equal(isTildeKey(null), false);
  assert.equal(isShiftRightKey({ key: "Shift", location: 2 }), true);
  assert.equal(isShiftRightKey({ key: "Shift", location: 1 }), false);
  assert.equal(isShiftRightKey(null), false);
});

test("um toque abre e fecha rapidão (não é toggle em dois toques)", () => {
  const plan = chatFlashPlan({ typing: false, flashing: false });
  assert.deepEqual(plan.actions, ["open", "close"]);
  assert.equal(plan.closeAfterMs, CHAT_FLASH_CLOSE_MS);
  assert.equal(CHAT_FLASH_CLOSE_MS, 0, "sem timer: fecha em microtask, no mesmo frame");
  assert.equal(isChatFlashKey(tilABNT, "ambas"), true);
  assert.equal(isChatFlashKey(shiftDir, "ambas"), true);
});

test("fechamento em microtask: depois da abertura síncrona, antes de timer/pintura", async () => {
  const order = ["open"];
  const started = performance.now();
  const elapsed = await new Promise((resolve) => {
    scheduleChatFlashClose(() => {
      order.push("close");
      resolve(performance.now() - started);
    });
    order.push("handler-end");
    setTimeout(() => order.push("timer"), 0);
  });
  assert.deepEqual(order, ["open", "handler-end", "close"]);
  assert.ok(elapsed < 5, `fechou em ${elapsed.toFixed(3)} ms`);
});

test("script injetado espelha o fechamento em microtask (0 ms)", () => {
  const lib = readFileSync(new URL("../src-tauri/src/lib.rs", import.meta.url), "utf8");
  assert.match(lib, /var CHAT_FLASH_CLOSE_MS = 0;/);
  assert.match(lib, /function scheduleChatFlashClose\(fn\) \{\s+if \(typeof queueMicrotask === "function"\) queueMicrotask\(fn\);/);
  assert.match(lib, /scheduleChatFlashClose\(function \(\) \{\s+closeChat\(opened\);/);
  assert.doesNotMatch(lib, /CHAT_FLASH_CLOSE_MS = 35/);
});

test("digitando no chat, a tecla é texto: sem sequência", () => {
  assert.equal(chatFlashPlan({ typing: true, flashing: false }), null);
});

test("toque extra durante a sequência não intercala outra", () => {
  assert.equal(chatFlashPlan({ typing: false, flashing: true }), null);
  assert.equal(chatFlashPlan({ typing: true, flashing: true }), null);
  assert.deepEqual(chatFlashPlan().actions, ["open", "close"]);
});

test("describeChatKey para a UI", () => {
  assert.equal(describeChatKey("ambas"), "~ ^ + Shift direito");
  assert.equal(describeChatKey("til"), "~ ^");
  assert.equal(describeChatKey("shift"), "Shift direito");
  assert.equal(describeChatKey("padrao"), "Tab/Enter");
  assert.equal(describeChatKey("custom:KeyT"), "KeyT");
});
