#!/usr/bin/env bash
# Package an already-built Linux x86-64 executable. No publishing or signing.
set -euo pipefail
umask 077
[[ "$(uname -sm)" == 'Linux x86_64' ]]
bin="${MELISSA_BIN:-target/release/melissa}"
out="${1:?Provide the output directory}"
mkdir -p "$out"
out="$(cd "$out" && pwd)"
archive="$out/Melissa-Studio-Yerel-Linux-x86_64.tar.gz"
[[ ! -e "$archive" ]] || { echo "Var olan paket korunuyor." >&2; exit 1; }
stage="$(mktemp -d "$out/.build-XXXXXXXX")"
trap 'rm -rf -- "$stage"' EXIT
app="$stage/Melissa-Studio"
mkdir -p "$app/docs"
install -m 0755 "$bin" "$app/melissa"
install -m 0644 LICENSE "$app/LICENSE"
for path in \
  docs/AGENT_RELIABILITY_TR.md \
  docs/CLI_CAPABILITIES_TR.md \
  docs/CLI_DESKTOP_TR.md \
  docs/CLI_TR.md \
  docs/CONTEXT_TR.md \
  docs/CONTINUITY_TR.md \
  docs/CONVERSATION_TR.md \
  docs/EXTENSIONS_TR.md \
  docs/FRONTEND_VERIFY_TR.md \
  docs/HARNESS_LAB_TR.md \
  docs/OBSERVABILITY_TR.md \
  docs/PROJECT_RUNTIME_TR.md \
  docs/QUICKSTART_WINDOWS.md \
  docs/REPOSITORY_SCALE_TR.md \
  docs/SERVICES_TR.md \
  docs/STUDIO_LOCAL_TR.md \
  docs/STUDIO_SEMANTIC_TR.md \
  docs/STUDIO_LIBRARY_TR.md \
  docs/STUDIO_AGENTS_TR.md \
  docs/STUDIO_PROGRESS_TR.md \
  docs/STUDIO_RESOURCES_TR.md \
  docs/TOOL_ADAPTERS_TR.md \
  docs/VERIFICATION_TR.md; do
  [[ -f "$path" && ! -L "$path" ]]
  install -m 0644 "$path" "$app/$path"
done
test -f "$app/docs/STUDIO_AGENTS_TR.md"
cat > "$app/BASLA.txt" <<'TEXT'
Melissa Studio · Linux x86-64 · İmzasız geliştirme paketi
Pakette model ve sanal makine imajı yok. Yerel arama internet bağlantısı gerektirmez.
Terminalde bu klasörde çalıştırın.

sha256sum -c SHA256SUMS
./melissa --version
mkdir -p "$HOME/Melissa-Deneme"
./melissa --home "$HOME/.melissa-studio-deneme" gui --workspace "$HOME/Melissa-Deneme"

Oturum adresini paylaşmayın. İlk olarak deneme klasörüne bir metin dosyası ekleyin.
Sol panelden Kişisel ajanlar > Yeni ajan ile bir arama başlatın.
Belge ve kod araması için Kaynak arşivi bölümüne ve docs/STUDIO_LIBRARY_TR.md dosyasına bakın.
İsteğe bağlı yerel anlam araması için docs/STUDIO_SEMANTIC_TR.md dosyasına bakın.
Düşük bellekli sunucu ve alıntıya soru sormak için docs/STUDIO_LOCAL_TR.md dosyasını inceleyin.
Yerel model için docs/STUDIO_AGENTS_TR.md içindeki ayarları inceleyin.
Yazma izinlerini ilk denemede yalnız deneme projesine verin.
Başlangıç ve sınırlar docs/CLI_DESKTOP_TR.md ve docs/STUDIO_PROGRESS_TR.md içinde açıklanır.
TEXT
revision="${MELISSA_SOURCE_REVISION:-$(git rev-parse HEAD 2>/dev/null || printf 'yerel')}"
printf 'Kaynak sürümü %s\n' "$revision" >> "$app/BASLA.txt"
(cd "$app" && sha256sum melissa LICENSE BASLA.txt docs/* > SHA256SUMS && sha256sum -c --quiet SHA256SUMS)
epoch="${SOURCE_DATE_EPOCH:-$(git log -1 --format=%ct 2>/dev/null || printf 0)}"
tar --sort=name --owner=0 --group=0 --numeric-owner --mtime="@$epoch" \
  -C "$stage" -cf - Melissa-Studio | gzip -n > "$stage/bundle.tar.gz"
ln "$stage/bundle.tar.gz" "$archive"
sha256sum "$archive"
