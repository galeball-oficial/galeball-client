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

# 4) Assinatura de release ESTÁVEL. APK debug do CI é assinado com chave
#    debug gerada na hora em cada runner: cada versão sai com certificado
#    diferente e o Android recusa atualizar por cima (foi o travamento de
#    instalação/atualização relatado em 22/12). Com keystore.properties
#    presente (workflow grava a partir dos secrets), injeta signingConfig
#    de release no build.gradle.kts gerado. Sem o arquivo, não inventa:
#    o workflow é quem deve falhar antes de publicar debug de novo.
KEYSTORE_PROPS="src-tauri/gen/android/keystore.properties"
GRADLE_KTS="src-tauri/gen/android/app/build.gradle.kts"
if [ -f "$KEYSTORE_PROPS" ] && [ -f "$GRADLE_KTS" ]; then
  python3 - "$GRADLE_KTS" <<'PY'
import re, sys
path = sys.argv[1]
gradle = open(path, encoding="utf-8").read()
if "galeball-release" in gradle:
    print("build.gradle.kts: assinatura de release já presente.")
    sys.exit(0)
signing = '''
val keystorePropertiesFile = rootProject.file("keystore.properties")
val keystoreProperties = Properties()
if (keystorePropertiesFile.exists()) {
    keystoreProperties.load(FileInputStream(keystorePropertiesFile))
}
'''
gradle = signing + gradle
if "import java.util.Properties" not in gradle:
    gradle = "import java.util.Properties\nimport java.io.FileInputStream\n" + gradle
# signingConfigs dentro do bloco android { ... }
config = '''
    signingConfigs {
        create("galeball-release") {
            keyAlias = keystoreProperties["keyAlias"] as String
            keyPassword = keystoreProperties["keyPassword"] as String
            storeFile = rootProject.file(keystoreProperties["storeFile"] as String)
            storePassword = keystoreProperties["storePassword"] as String
        }
    }
'''
gradle, n = re.subn(r"(android\s*\{)", r"\1" + config, gradle, count=1)
if n == 0:
    print("ERRO: bloco android { não encontrado no build.gradle.kts", file=sys.stderr)
    sys.exit(1)
# buildTypes.release usa a assinatura (cria o bloco se o template não tiver)
if re.search(r"getByName\(\"release\"\)|release\s*\{", gradle):
    gradle = re.sub(r"(getByName\(\"release\"\)\s*\{|release\s*\{)",
                    r'\1\n            signingConfig = signingConfigs.getByName("galeball-release")',
                    gradle, count=1)
else:
    gradle = re.sub(r"(android\s*\{)",
                    r'\1\n    buildTypes {\n        getByName("release") {\n'
                    r'            signingConfig = signingConfigs.getByName("galeball-release")\n'
                    r'        }\n    }',
                    gradle, count=1)
open(path, "w", encoding="utf-8").write(gradle)
print("build.gradle.kts: assinatura de release estável injetada.")
PY
else
  echo "AVISO: sem keystore.properties; APK sairia debug com assinatura" >&2
  echo "       trocando a cada build (Android não atualiza por cima)." >&2
fi

echo "patch-android: OK"
