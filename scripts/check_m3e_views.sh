#!/usr/bin/env bash
# View（Java・XML）の Android の画面から「無印 Material 3」の書き方を探す。見つかれば 1 で終わる。
# Compose 版の check_m3e.sh と同じ流儀。Material Components for Android（MDC）1.14 以降の
# Expressive（Theme.Material3Expressive.* / Widget.Material3Expressive.* / motionSpring* など）を前提にする。
#
# 使い方: check_m3e_views.sh [検査するディレクトリかファイル]
#   例外は同じ行に「// m3e-allow: 理由」（XML は <!-- m3e-allow: 理由 -->、Python は # m3e-allow: 理由）
#   見ない場所はリポジトリ直下の .m3e-ignore に1行1つの正規表現（grep -E）で書く（パスに当てる）
#
# 対象: .java（android.* か com.google.android.material を import するもの）、res の .xml と
#       AndroidManifest.xml、Java を文字列で差し込む .py（.java を含むもの）、.patch/.diff の足した行
# 値の正本のファイル（…Theme/Tokens/Motion/Colors/Shapes/Type.java、res/values の colors/themes/
# styles/dimens/attrs.xml）は、色・形・動き・太字の直書きを許す（部品とテーマの検査はする）。
set -u
root="${1:-.}"
fail=0

if [ -d "$root" ]; then base=$(cd "$root" && pwd); else base=$(cd "$(dirname "$root")" && pwd); fi
top=$(git -C "$base" rev-parse --show-toplevel 2>/dev/null || echo "$base")
ignore="$top/.m3e-ignore"

exclude='/(\.git|\.trash|out|third_party|node_modules|\.gradle|build/(intermediates|generated|outputs|tmp))/'
list() {
  if [ -f "$root" ]; then echo "$root"; else
    find "$root" -type f \( -name '*.java' -o -name '*.xml' -o -name '*.py' -o -name '*.patch' -o -name '*.diff' \) 2>/dev/null
  fi | grep -vE "$exclude" \
     | { if [ -f "$ignore" ]; then grep -vEf <(grep -vE '^[[:space:]]*(#|$)' "$ignore") || true; else cat; fi; }
}
files=()
while IFS= read -r f; do
  case "$f" in
    *.java) grep -qE '^import (android\.|com\.google\.android\.material\.)' "$f" && files+=("$f") ;;
    *.xml)  case "$f" in */res/*|*AndroidManifest.xml) files+=("$f") ;; esac ;;
    *.py)   grep -q '\.java' "$f" && files+=("$f") ;;
    *.patch|*.diff) files+=("$f") ;;
  esac
done < <(list)
[ "${#files[@]}" -eq 0 ] && { echo 'm3e-views: 対象のファイルなし'; exit 0; }

# 値の正本のファイル
token_re='(/[A-Za-z]*(Theme|Themes|Tokens|Motion|Colors?|Shapes?|Type|Typography)\.java|/res/values[^/]*/(colors|themes|styles|dimens|attrs)[^/]*\.xml):'

report() { # $1=説明 $2=grep -E の式 $3=値の正本のファイルを除くか(1/0)
  local hits
  hits=$(grep -nE "$2" "${files[@]}" /dev/null 2>/dev/null \
    | grep -vE '^[^:]+\.(patch|diff):[0-9]+:([^+]|\+\+)' \
    | grep -v 'm3e-allow' \
    | grep -vE '^[^:]+:[0-9]+:[[:space:]]*(//|\*|/\*|<!--)' \
    | { if [ "$3" = 1 ]; then grep -vE "$token_re"; else cat; fi; })
  if [ -n "$hits" ]; then
    printf '\n## %s\n%s\n' "$1" "$hits"
    fail=1
  fi
}

# ---- テーマ ----
report '無印 M3／MaterialComponents のテーマ → Theme.Material3Expressive.* / ThemeOverlay.Material3Expressive.*' \
  '(Theme|ThemeOverlay)[._](Material3[._](Light|Dark|DayNight|DynamicColors|Dialog|MaterialAlertDialog|BottomSheetDialog)|MaterialComponents)' 0
report 'フレームワークのテーマ（M3 の外）→ アプリの Expressive テーマに従わせる' \
  'Theme[._]DeviceDefault|android:Theme\.Material([."]|$)|android\.R\.style\.Theme_Material' 0

# ---- 部品 ----
report '無印 M3 の部品のスタイル → Widget.Material3Expressive.*（テーマが Expressive なら style を書かなければ Expressive になる）' \
  'Widget[._](Material3[._](Button|CircularProgressIndicator|LinearProgressIndicator|FloatingActionButton|ExtendedFloatingActionButton|Slider|Toolbar|SearchBar|SearchView|MaterialButtonGroup|MaterialButtonToggleGroup|BottomNavigationView|NavigationRailView|CollapsingToolbar|AppBarLayout)|MaterialComponents)' 0
report 'ProgressBar → LinearProgressIndicator / CircularProgressIndicator（Expressive のテーマでは波打つ）、進み具合のない待ちは LoadingIndicator' \
  'android\.widget\.ProgressBar|new ([[:alnum:]_.]*\.)?ProgressBar\(|<ProgressBar[[:space:]>]|progressBarStyle(Horizontal|Small|Large)?' 0
report '進み具合のない待ちを回る輪や棒で出している → LoadingIndicator（com.google.android.material.loadingindicator）' \
  '(CircularProgressIndicator|ProgressIndicator).*setIndeterminate\(true\)|setIndeterminate\(true\).*ProgressIndicator' 0
report 'フレームワークのダイアログ → MaterialAlertDialogBuilder（テーマの Expressive のダイアログになる）' \
  'android\.app\.(AlertDialog|ProgressDialog)' 0
report 'Button / ImageButton → MaterialButton（アイコンは Widget.Material3Expressive.Button.IconButton.*）、並べるなら MaterialButtonGroup' \
  'android\.widget\.(Image)?Button;|new (android\.widget\.)?(Image)?Button\(|<(Image)?Button[[:space:]>/]' 0
report 'BottomAppBar → DockedToolbarLayout / FloatingToolbarLayout' \
  'BottomAppBar' 0
report 'SeekBar → Slider（com.google.android.material.slider。テーマの sliderStyle が Expressive）' \
  'android\.widget\.SeekBar;|new SeekBar\(|<SeekBar[[:space:]>/]' 0
report 'Switch → MaterialSwitch' \
  'android\.widget\.Switch;|new Switch\(|<Switch[[:space:]>/]|SwitchCompat' 0

# ---- 動き ----
report '長さの直書き → テーマの motionDuration*（MotionUtils.resolveThemeDuration）か、動きの値の正本から取る。動きは本来ばね' \
  'setDuration\([[:space:]]*[0-9]|android:duration="[0-9]' 1
report '加減速の直書き → ばね（motionSpring*）、補間が要るならテーマの motionEasing*Interpolator（MotionUtils.resolveThemeInterpolator）' \
  'new ([[:alnum:]_.]*\.)?(PathInterpolator|AccelerateDecelerateInterpolator|AccelerateInterpolator|DecelerateInterpolator|LinearInterpolator|OvershootInterpolator|AnticipateInterpolator|AnticipateOvershootInterpolator|BounceInterpolator|FastOutSlowInInterpolator|LinearOutSlowInInterpolator|FastOutLinearInInterpolator)\(|@android:(anim|interpolator)/' 1
report '自前のばね → MotionUtils.resolveThemeSpringForce(ctx, R.attr.motionSpring{Fast,Default,Slow}{Spatial,Effects}, …)' \
  'setStiffness\(|setDampingRatio\(|SpringForce\.(STIFFNESS|DAMPING_RATIO)_' 1

# ---- 色・形・文字 ----
report '色の直書き → テーマの色（MaterialColors.getColor(ctx, R.attr.colorSurfaceContainer…, …) など）' \
  '(^|[^|&^[:alnum:]_[:space:]])[[:space:]]*0x[0-9A-Fa-f]{8}([^0-9A-Fa-f]|$)|return[[:space:]]+0x[0-9A-Fa-f]{8}|Color\.(rgb|argb|parseColor|valueOf)\(|="#[0-9A-Fa-f]{3,8}"' 1
report '角丸の直書き → テーマの形（R.attr.shapeCornerSize* / shapeAppearanceCorner*）、飾りは MaterialShapes' \
  'setCornerRadi(us|i)\(.*[0-9]|setAllCornerSizes\(.*[0-9]|android:radius="[0-9]|android:(top|bottom)(Left|Right)Radius="[0-9]|cornerSize[A-Za-z]*="[0-9]' 1
report '太字の直書き → テーマの textAppearance*Emphasized' \
  'setTypeface\([^)]*BOLD|Typeface\.DEFAULT_BOLD|textStyle="bold"' 1

if [ "$fail" = 0 ]; then echo 'm3e-views: 問題なし'; fi
exit "$fail"
