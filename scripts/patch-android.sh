#!/usr/bin/env bash
# Patches no projeto Android gerado por `tauri android init`
# (src-tauri/gen/android). Rodado pelo workflow build-android.yml logo após
# o init, porque o gen/android NÃO é versionado neste repositório.
# Idempotente: rodar duas vezes não duplica nada.
set -euo pipefail

MANIFEST="src-tauri/gen/android/app/src/main/AndroidManifest.xml"
if [ ! -f "$MANIFEST" ]; then
  echo "ERRO: $MANIFEST não existe. Rode 'npx tauri android init' antes." >&2
  exit 1
fi

# 1) Identidade: garante o applicationId/namespace com.galeball.client
#    (vem do identifier do tauri.conf.json, aqui é só conferência).
if ! grep -rq "com.galeball.client" src-tauri/gen/android/app/build.gradle* 2>/dev/null \
   && ! grep -q "com.galeball.client" "$MANIFEST"; then
  echo "AVISO: com.galeball.client não encontrado no projeto gerado;" >&2
  echo "       confira o identifier em src-tauri/tauri.conf.json." >&2
fi

# 2) Tablet com teclado: paisagem fixa na activity principal, sem recriar a
#    activity ao girar/conectar teclado (configChanges amplo) e tela cheia
#    imersiva via tema fullscreen quando o atributo ainda não existe.
python3 - "$MANIFEST" <<'PY'
import re, sys
path = sys.argv[1]
xml = open(path, encoding="utf-8").read()

def ensure_attr(tag_match, attr, value):
    tag = tag_match.group(0)
    if f"android:{attr}=" in tag:
        return re.sub(rf'android:{attr}="[^"]*"', f'android:{attr}="{value}"', tag)
    return tag[:-1].rstrip() + f'\n            android:{attr}="{value}">'

# Aplica só na primeira <activity ...> (a principal gerada pelo Tauri).
pattern = re.compile(r"<activity\b[^>]*>", re.S)
m = pattern.search(xml)
if not m:
    print("ERRO: nenhuma <activity> no AndroidManifest.xml", file=sys.stderr)
    sys.exit(1)

tag = m.group(0)
for attr, value in [
    ("screenOrientation", "landscape"),
    ("configChanges",
     "orientation|screenSize|screenLayout|keyboard|keyboardHidden|"
     "smallestScreenSize|density|uiMode"),
    ("windowSoftInputMode", "adjustResize"),
    ("hardwareAccelerated", "true"),
]:
    tag = ensure_attr(type("M", (), {"group": lambda self, i=0, t=tag: t})(), attr, value)

xml = xml[:m.start()] + tag + xml[m.end():]
# Tela cheia imersiva + aceleração de hardware no <application>
import re as _re
am = _re.search(r"<application\b[^>]*>", xml, _re.S)
if am:
    atag = am.group(0)
    for attr, value in [("hardwareAccelerated", "true")]:
        if f"android:{attr}=" not in atag:
            atag = atag[:-1].rstrip() + f'\n        android:{attr}="{value}">'
    xml = xml[:am.start()] + atag + xml[am.end():]
open(path, "w", encoding="utf-8").write(xml)
print("AndroidManifest.xml: paisagem + configChanges aplicados.")
PY

# 3) Ícone do app: usa o icon.png do projeto se o gerado for o padrão.
#    (O tauri android init já copia os ícones do bundle quando existem;
#    nada a fazer aqui além de registrar.)
echo "patch-android: OK"
