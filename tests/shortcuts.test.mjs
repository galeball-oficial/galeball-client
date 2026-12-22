import { test } from "node:test";
import assert from "node:assert/strict";
import { expandShortcut } from "../src/shortcuts.js";

test("/e expande para /extrapolation", () => {
  assert.equal(expandShortcut("/e"), "/extrapolation");
});

test("/a expande para /avatar", () => {
  assert.equal(expandShortcut("/a"), "/avatar");
});

test("/p N expande para /extrapolation N", () => {
  assert.equal(expandShortcut("/p 1"), "/extrapolation 1");
  assert.equal(expandShortcut("/p 50"), "/extrapolation 50");
  assert.equal(expandShortcut("/p 1000"), "/extrapolation 1000");
});

test("limites: 0 e 1001 não expandem", () => {
  assert.equal(expandShortcut("/p 0"), null);
  assert.equal(expandShortcut("/p 1001"), null);
  assert.equal(expandShortcut("/p 99999"), null);
});

test("não expande texto normal nem comandos parciais", () => {
  assert.equal(expandShortcut("oi pessoal"), null);
  assert.equal(expandShortcut("/extrapolation"), null);
  assert.equal(expandShortcut("/avatar 3"), null);
  assert.equal(expandShortcut("/e 50"), null);
  assert.equal(expandShortcut("/p"), null);
  assert.equal(expandShortcut("/p abc"), null);
  assert.equal(expandShortcut("/p -5"), null);
  assert.equal(expandShortcut("/p 1.5"), null);
  assert.equal(expandShortcut(""), null);
  assert.equal(expandShortcut(null), null);
  assert.equal(expandShortcut(undefined), null);
});

test("espaços ao redor são tolerados", () => {
  assert.equal(expandShortcut("  /e  "), "/extrapolation");
  assert.equal(expandShortcut("/p   200"), "/extrapolation 200");
});
