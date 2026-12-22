// Lógica pura dos atalhos de chat da Galeball.
// Usada pela UI, pelo script injetado (cópia embutida em lib.rs) e pelos testes em Node.
//
// Regras:
//   /e        -> /extrapolation
//   /a        -> /avatar
//   /p N      -> /extrapolation N   (N inteiro, 1..1000)
// Qualquer outra coisa retorna null (não expandir, não atrapalhar a digitação).

export function expandShortcut(text) {
  if (typeof text !== "string") return null;
  const t = text.trim();
  if (t === "/e") return "/extrapolation";
  if (t === "/a") return "/avatar";
  const m = /^\/p\s+(\d+)$/.exec(t);
  if (m) {
    const n = Number(m[1]);
    if (Number.isInteger(n) && n >= 1 && n <= 1000) {
      return `/extrapolation ${n}`;
    }
    return null; // fora do intervalo: não expande
  }
  return null;
}
