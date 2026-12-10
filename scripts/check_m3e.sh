#!/usr/bin/env bash
# Compose のコードから「無印 Material 3」の書き方を探す。見つかれば 1 で終わる。
# 使い方: check_m3e.sh [検査するディレクトリ]   例外は同じ行に「// m3e-allow: 理由」
# テーマを定義するファイル（Theme.kt・Color.kt・Shape.kt・Type.kt）は色と形の直書きを許す。
set -u
root="${1:-.}"
fail=0

# Compose を import している .kt だけを見る（build・third_party は除く）
# Wear の画面（androidx.wear.compose を import している）は決まりが違うので check_m3e_wear.sh に回す
mapfile -t files < <(grep -rlE --include='*.kt' '^import androidx\.compose\.' "$root" 2>/dev/null \
  | grep -vE '/(build|third_party)/' \
  | while read -r f; do grep -qE '^import androidx\.wear\.compose\.' "$f" || echo "$f"; done)
wear="$(dirname "$0")/check_m3e_wear.sh"
if [ "${#files[@]}" -eq 0 ]; then
  if [ -x "$wear" ]; then exec "$wear" "$root"; fi
  echo 'm3e: Compose のファイルなし'; exit 0
fi

report() { # $1=説明 $2=grep -E の式 $3=テーマファイルを除くか(1/0)
  local hits
  hits=$(grep -HnE "$2" "${files[@]}" 2>/dev/null \
    | grep -v 'm3e-allow' \
    | grep -vE '^[^:]+:[0-9]+:[[:space:]]*(//|\*|/\*)' \
    | { if [ "$3" = 1 ]; then grep -vE '/(Theme|Color|Shape|Type)\.kt:'; else cat; fi; })
  if [ -n "$hits" ]; then
    printf '\n## %s\n%s\n' "$1" "$hits"
    fail=1
  fi
}

report 'material3 のワイルドカード import（検査をすり抜ける）' \
  '^import androidx\.compose\.material3\.\*' 0
report '無印の部品 → 置き換え表を見る' \
  '^import androidx\.compose\.material3\.(CircularProgressIndicator|LinearProgressIndicator|NavigationBar|NavigationBarItem|NavigationRail|NavigationRailItem|BottomAppBar|MediumTopAppBar|LargeTopAppBar|ExtendedFloatingActionButton|SegmentedButton|SegmentedButtonDefaults|SingleChoiceSegmentedButtonRow|MultiChoiceSegmentedButtonRow)$' 0
report '無印の部品を完全名で呼んでいる → 置き換え表を見る' \
  'androidx\.compose\.material3\.(CircularProgressIndicator|LinearProgressIndicator|NavigationBar|NavigationBarItem|NavigationRail|NavigationRailItem|BottomAppBar|MediumTopAppBar|LargeTopAppBar|ExtendedFloatingActionButton|SegmentedButton|SingleChoiceSegmentedButtonRow|MultiChoiceSegmentedButtonRow)[[:space:]]*[({]' 0
report 'animate…AsState の動きを省いている（既定のばね）→ MaterialTheme.motionScheme.*Spec() を渡す' \
  'animate[A-Za-z]*AsState\([^,]*,[[:space:]]*label[[:space:]]*=' 0
report 'MaterialTheme(...) でテーマを張っている → MaterialExpressiveTheme' \
  '(^|[^.A-Za-z])MaterialTheme[[:space:]]*[({]' 0
report 'tween / 自前の spring → MaterialTheme.motionScheme.*Spec()' \
  '(^|[^A-Za-z.])(tween|spring)[[:space:]]*[(<]' 0
report '太字の直書き → MaterialTheme.typography.*Emphasized' \
  'fontWeight[[:space:]]*=[^,)]*FontWeight\.(SemiBold|Bold|ExtraBold|Black)' 1
report '色の直書き → MaterialTheme.colorScheme' \
  '(^|[^A-Za-z])Color\(0x' 1
report '角丸の直書き → MaterialTheme.shapes / MaterialShapes' \
  'RoundedCornerShape\(' 1

# 影の直書き（面は surfaceContainer の色の差で分ける。影は背景に溶けるとき・操作を促すときだけ）
# 既存コードに多い方針の規則なので、警告として出すだけで失敗にしない（意図した影は同じ行に // m3e-allow: 理由）
shadow_hits=$(grep -HnE '(^|[^A-Za-z])(Modifier\.)?shadow\(|shadowElevation[[:space:]]*=|(^|[^A-Za-z])(tonalElevation|elevation)[[:space:]]*=[[:space:]]*[0-9.]+\.dp' "${files[@]}" 2>/dev/null \
  | grep -v 'm3e-allow' | grep -vE '^[^:]+:[0-9]+:[[:space:]]*(//|\*|/\*)' | grep -vE '/(Theme|Color|Shape|Type)\.kt:')
if [ -n "$shadow_hits" ]; then
  printf '\n## %s\n%s\n' '【警告・失敗にはしない】影の直書き → 面は色の差で分ける。影が要る理由（背景に溶ける・操作を促す）を // m3e-allow: 理由 に書く' "$shadow_hits"
fi
# animateContentSize / Crossfade / AnimatedContent の既定（tween 系）→ motionScheme の spec
report 'animateContentSize() を引数なしで使っている → animateContentSize(MaterialTheme.motionScheme.defaultSpatialSpec())' \
  'animateContentSize\([[:space:]]*\)' 0
report 'Crossfade の動きを省いている → animationSpec = MaterialTheme.motionScheme.defaultEffectsSpec()' \
  '(^|[^A-Za-z.])Crossfade\([^)]*\)[[:space:]]*\{' 0
# SwipeToDismissBox は currentValue でなく settledValue（material3 1.5。払っている途中で currentValue が変わる）
swipe_hits=$(for f in "${files[@]}"; do
    grep -q 'SwipeToDismissBox' "$f" 2>/dev/null && grep -HnE '[A-Za-z]+\.currentValue' "$f" | grep -v 'm3e-allow'
  done)
if [ -n "$swipe_hits" ]; then
  printf '\n## %s\n%s\n' 'SwipeToDismissBox の state を currentValue で読んでいる → settledValue（払い終える動きが reset() に上書きされる）' "$swipe_hits"
  fail=1
fi
# ButtonGroup の customItem で、ボタンを Box などで包んでいる（animateWidth が効かず押しても伸びない）
box_hits=$(awk '
  FNR == 1 { watch = 0 }
  /buttonGroupContent[[:space:]]*=[[:space:]]*\{/ { watch = 3; next }
  watch > 0 { watch--; if ($0 ~ /^[[:space:]]*(Box|Row|Column|Surface)[[:space:]]*\(/ && $0 !~ /m3e-allow/) print FILENAME ":" FNR ": " $0 }' "${files[@]}")
if [ -n "$box_hits" ]; then
  printf '\n## %s\n%s\n' 'buttonGroupContent の直下を Box/Row などで包んでいる → ボタンを ButtonGroup の直接の子に（animateWidth が効かなくなる）' "$box_hits"
  fail=1
fi
# スマホのアイコンボタン（IconButton・Filled…・IconToggleButton など）に shapes が無い → 押しても形が変わらない
# 呼び出しが複数行にまたがるので、括弧が閉じるまでを 1 つとして見る
shapes_hits=$(awk '
  FNR == 1 { inside = 0 }
  {
    line = $0
    if (!inside && line ~ /(^|[^A-Za-z.])(androidx\.compose\.material3\.)?(Filled|FilledTonal|Outlined)?Icon(Toggle)?Button[[:space:]]*\(/ \
        && line !~ /fun[[:space:]]/ && line !~ /m3e-allow/ && line !~ /^[[:space:]]*(\/\/|\*)/) {
      inside = 1; depth = 0; text = ""; start = FNR; file = FILENAME; toggle = (line ~ /IconToggleButton/)
      sub(/.*Icon(Toggle)?Button[[:space:]]*\(/, "(", line)
    }
    if (inside) {
      text = text line
      n = split(line, ch, "")
      for (i = 1; i <= n; i++) {
        if (ch[i] == "(") depth++
        else if (ch[i] == ")") { depth--; if (depth == 0) break }
      }
      if (depth <= 0 || FNR - start > 15) {
        if (text !~ /shapes[[:space:]]*=/ && text !~ /m3e-allow/) print file ":" start ": " (toggle ? "IconToggleButton… に toggleableShapes() が無い" : "IconButton… に IconButtonDefaults.shapes() が無い")
        inside = 0
      }
    }
  }' $(printf '%s\n' "${files[@]}" | grep -v '/widget/'))
if [ -n "$shapes_hits" ]; then
  printf '\n## %s\n%s\n' 'アイコンボタンに shapes が無い（押しても形が変わらない）→ shapes = IconButtonDefaults.shapes() / toggleableShapes()' "$shapes_hits"
  fail=1
fi

if [ "$fail" = 0 ]; then echo 'm3e: 問題なし'; fi
# 同じ場所に Wear 版があれば続けて走らせる（Wear のファイルが無ければ何も出さない）
if [ -x "$wear" ]; then "$wear" "$root" --quiet-if-none || fail=1; fi
exit "$fail"
