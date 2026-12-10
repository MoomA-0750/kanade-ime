@file:OptIn(androidx.compose.material3.ExperimentalMaterial3ExpressiveApi::class)

package dev.mooma.kanade.settings

import androidx.compose.material3.ButtonDefaults
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.imePadding
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.unit.IntOffset
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import android.Manifest
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.provider.Settings
import android.view.inputmethod.InputMethodManager
import androidx.activity.compose.PredictiveBackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedContent
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LargeFlexibleTopAppBar
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.SegmentedListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.VerticalDivider
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import dev.mooma.kanade.R
import androidx.compose.ui.unit.dp
import kasane.KasaneSpace

/** 左の一覧の区画（見出しは文字列リソース） */
enum class CategoryGroup(val title: Int) { INPUT(R.string.app_group_input), WORDS(R.string.app_group_words), OTHER(R.string.app_group_other) }

/** 設定のまとまり。左の一覧に区画ごとに並べ、選ぶと中身を出す。見出しと説明は文字列リソース、アイコンは Material Symbols */
enum class Category(val title: Int, val summary: Int, val icon: Int, val group: CategoryGroup) {
    INPUT(R.string.app_category_input_title, R.string.app_category_input_summary, R.drawable.sym_translate, CategoryGroup.INPUT),
    KEYBOARD(R.string.app_category_keyboard_title, R.string.app_category_keyboard_summary, R.drawable.sym_keyboard, CategoryGroup.INPUT),
    VOICE(R.string.app_category_voice_title, R.string.app_category_voice_summary, R.drawable.sym_mic, CategoryGroup.INPUT),
    DICTIONARY(R.string.app_category_dictionary_title, R.string.app_category_dictionary_summary, R.drawable.sym_dictionary, CategoryGroup.WORDS),
    SNIPPETS(R.string.app_category_snippets_title, R.string.app_category_snippets_summary, R.drawable.sym_bolt, CategoryGroup.WORDS),
    SPOKEN_SYMBOLS(R.string.app_category_spoken_symbols_title, R.string.app_category_spoken_symbols_summary, R.drawable.sym_mic, CategoryGroup.WORDS),
    BACKUP(R.string.app_category_backup_title, R.string.app_category_backup_summary, R.drawable.sym_upload_file, CategoryGroup.OTHER),
    TOOLS(R.string.app_category_tools_title, R.string.app_category_tools_summary, R.drawable.sym_science, CategoryGroup.OTHER),
    USAGE(R.string.app_category_usage_title, R.string.app_category_usage_summary, R.drawable.sym_help, CategoryGroup.OTHER),
}

/** 幅がこれ以上なら2カラム（左に一覧、右に中身）。Fold の内側の画面や DeX の広い窓 */
private val TWO_PANE_WIDTH = 600.dp
private val LIST_PANE_WIDTH = 360.dp

/**
 * 設定画面の全体。スマホの幅では1カラム（一覧→中身へ移る）、広い画面では2カラム。
 * 足りない権限・設定があるときだけ、一覧の一番上にその案内を出す。[resumeTick] は画面に戻るたびに増える（権限の状態を読み直す）
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun SettingsApp(resumeTick: Int) {
    var selected by rememberSaveable { mutableStateOf<Category?>(null) }
    BoxWithConstraints(Modifier.fillMaxSize()) {
        // 実際の幅（インチ）も見る（表示を小さくした細い画面では2カラムにしない。画面キーボードと同じ決まり）
        val context = LocalContext.current
        val px = with(androidx.compose.ui.platform.LocalDensity.current) { maxWidth.roundToPx() }
        val spatial = MaterialTheme.motionScheme.defaultSpatialSpec<IntOffset>()
        val scaleSpec = MaterialTheme.motionScheme.defaultSpatialSpec<Float>()
        val effects = MaterialTheme.motionScheme.defaultEffectsSpec<Float>()
        // 出ていく画面は先に薄くする（二つの画面の文字が重なって読めなくなる時間を短くする）
        val fastEffects = MaterialTheme.motionScheme.fastEffectsSpec<Float>()
        // 一覧のスクロール位置と上の帯の開き具合は、詳細へ移っても覚える
        val listState = rememberSaveableStateHolder()
        if (maxWidth >= TWO_PANE_WIDTH && dev.mooma.kanade.ScreenWidth.isWide(context, px)) {
            val current = selected ?: Category.INPUT
            Row(Modifier.fillMaxSize()) {
                listState.SaveableStateProvider("list") {
                    ListPane(resumeTick, current, onSelect = { selected = it }, modifier = Modifier.width(LIST_PANE_WIDTH).fillMaxHeight())
                }
                VerticalDivider()
                // 同じ階層の切り替えはフェードスルー。区分ごとに別の中身にして、スクロール位置を持ち越さない
                AnimatedContent(
                    targetState = current,
                    modifier = Modifier.weight(1f).fillMaxHeight(),
                    transitionSpec = { (fadeIn(effects) + scaleIn(scaleSpec, initialScale = 0.96f)) togetherWith fadeOut(effects) },
                    label = "detail",
                ) { category ->
                    DetailPane(category, onBack = null, modifier = Modifier.fillMaxSize())
                }
            }
        } else {
            // 戻る操作の途中は、詳細が指に付いて縮む
            val backProgress = remember { Animatable(0f) }
            val scope = rememberCoroutineScope()
            LaunchedEffect(selected) { if (selected != null) backProgress.snapTo(0f) }
            PredictiveBackHandler(enabled = selected != null) { events ->
                try {
                    events.collect { backProgress.snapTo(it.progress) }
                    selected = null
                } catch (e: CancellationException) {
                    scope.launch { backProgress.animateTo(0f, scaleSpec) }
                    throw e
                }
            }
            // 一覧↔詳細は共有の軸 X（深く入るときは右から、戻るときは左から）
            AnimatedContent(
                targetState = selected,
                transitionSpec = {
                    val sign = if (targetState != null) 1 else -1
                    (slideInHorizontally(spatial) { sign * it / 6 } + fadeIn(effects)) togetherWith
                        (slideOutHorizontally(spatial) { -sign * it / 6 } + fadeOut(fastEffects))
                },
                label = "pane",
            ) { category ->
                if (category == null) {
                    listState.SaveableStateProvider("list") {
                        ListPane(resumeTick, null, onSelect = { selected = it }, modifier = Modifier.fillMaxSize())
                    }
                } else {
                    DetailPane(
                        category,
                        onBack = { selected = null },
                        modifier = Modifier.fillMaxSize().graphicsLayer {
                            val scale = 1f - 0.1f * backProgress.value
                            scaleX = scale
                            scaleY = scale
                        },
                    )
                }
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun ListPane(resumeTick: Int, selected: Category?, onSelect: (Category) -> Unit, modifier: Modifier) {
    val scroll = TopAppBarDefaults.exitUntilCollapsedScrollBehavior()
    Scaffold(
        modifier = modifier.nestedScroll(scroll.nestedScrollConnection),
        containerColor = MaterialTheme.colorScheme.surface,
        topBar = {
            LargeFlexibleTopAppBar(
                title = { Text("Kanade") },
                subtitle = { Text(stringResource(R.string.app_header_subtitle)) },
                scrollBehavior = scroll,
            )
        },
    ) { padding ->
        Column(
            Modifier
                .padding(padding)
                .verticalScroll(rememberScrollState())
                .padding(horizontal = KasaneSpace.s4, vertical = KasaneSpace.s2),
            verticalArrangement = Arrangement.spacedBy(KasaneSpace.s3),
        ) {
            SetupCards(resumeTick)
            CategoryList(selected, onSelect)
            Spacer(Modifier.height(KasaneSpace.s6))
        }
    }
}

/** まとまりの一覧。区画ごとに見出しを付け、区画の中は Expressive のつながったリスト（先頭と末尾だけ大きく丸める） */
@Composable
private fun CategoryList(selected: Category?, onSelect: (Category) -> Unit) {
    for (group in CategoryGroup.entries) {
        Text(
            stringResource(group.title),
            Modifier.padding(start = KasaneSpace.s4, top = KasaneSpace.s2, bottom = KasaneSpace.s1),
            style = MaterialTheme.typography.labelLarge,
            color = MaterialTheme.colorScheme.primary,
        )
        CategoryGroupList(Category.entries.filter { it.group == group }, selected, onSelect)
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun CategoryGroupList(items: List<Category>, selected: Category?, onSelect: (Category) -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(ListItemDefaults.SegmentedGap)) {
        items.forEachIndexed { i, c ->
            val isSelected = c == selected
            // 隙間で区切った塗りのリスト。角の丸みはテーマの shapes（kasane の角丸）から
            SegmentedListItem(
                onClick = { onSelect(c) },
                shapes = ListItemDefaults.segmentedShapes(i, items.size),
                colors = ListItemDefaults.colors(
                    containerColor = if (isSelected) MaterialTheme.colorScheme.secondaryContainer else MaterialTheme.colorScheme.surfaceContainer,
                ),
                leadingContent = {
                    Box(
                        Modifier.size(40.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(painterResource(c.icon), contentDescription = null, tint = MaterialTheme.colorScheme.primary)
                    }
                },
                supportingContent = { Text(stringResource(c.summary)) },
            ) {
                Text(stringResource(c.title), style = MaterialTheme.typography.titleMedium)
            }
        }
    }
}

/** 足りない権限・設定。そろっていれば何も出さない */
@Composable
private fun SetupCards(resumeTick: Int) {
    val context = LocalContext.current
    // 画面に戻るたびに読み直す
    val state = remember(resumeTick) { SetupState.read(context) }
    var micAsked by remember { mutableStateOf(false) }
    var micGranted by remember(resumeTick) { mutableStateOf(state.mic) }
    val micLauncher = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        micAsked = true
        micGranted = granted
    }

    Column(verticalArrangement = Arrangement.spacedBy(KasaneSpace.s3)) {
        if (!state.imeEnabled) {
            SetupCard(
                stringResource(R.string.app_setup_enable_title),
                stringResource(R.string.app_setup_enable_why),
                stringResource(R.string.app_setup_enable_action),
            ) { context.startActivity(Intent(Settings.ACTION_INPUT_METHOD_SETTINGS)) }
        } else if (!state.imeSelected) {
            SetupCard(
                stringResource(R.string.app_setup_select_title),
                stringResource(R.string.app_setup_select_why),
                stringResource(R.string.app_setup_select_action),
            ) { context.getSystemService(InputMethodManager::class.java).showInputMethodPicker() }
        }
        if (!state.overlay) {
            SetupCard(
                stringResource(R.string.app_setup_overlay_title),
                stringResource(R.string.app_setup_overlay_why),
                stringResource(R.string.app_setup_allow),
            ) { context.startActivity(Intent(Settings.ACTION_MANAGE_OVERLAY_PERMISSION, Uri.parse("package:${context.packageName}"))) }
        }
        if (!micGranted) {
            SetupCard(
                stringResource(R.string.app_setup_mic_title),
                stringResource(R.string.app_setup_mic_why),
                stringResource(if (micAsked) R.string.app_setup_mic_allow_in_settings else R.string.app_setup_allow),
            ) {
                if (micAsked) {
                    // 2回断られると、もうダイアログが出ないので、アプリの設定を開く
                    context.startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.parse("package:${context.packageName}")))
                } else {
                    micLauncher.launch(Manifest.permission.RECORD_AUDIO)
                }
            }
        }
    }
}

@Composable
private fun SetupCard(title: String, why: String, action: String, onClick: () -> Unit) {
    Card(
        shape = MaterialTheme.shapes.extraLarge,
        colors = CardDefaults.cardColors(
            containerColor = MaterialTheme.colorScheme.tertiaryContainer,
            contentColor = MaterialTheme.colorScheme.onTertiaryContainer,
        ),
    ) {
        Column(Modifier.padding(horizontal = KasaneSpace.s5, vertical = KasaneSpace.s4), verticalArrangement = Arrangement.spacedBy(KasaneSpace.s2)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Icon(painterResource(R.drawable.sym_warning), contentDescription = null, modifier = Modifier.size(20.dp))
                Text(title, Modifier.padding(start = KasaneSpace.s2), style = MaterialTheme.typography.titleMedium)
            }
            Text(why, style = MaterialTheme.typography.bodyMedium)
            Button(shapes = ButtonDefaults.shapes(), onClick = onClick, modifier = Modifier.align(Alignment.End)) { Text(action) }
        }
    }
}

/** 権限・有効化の状態 */
data class SetupState(val imeEnabled: Boolean, val imeSelected: Boolean, val overlay: Boolean, val mic: Boolean) {
    companion object {
        fun read(context: Context): SetupState {
            val imm = context.getSystemService(InputMethodManager::class.java)
            val enabled = imm.enabledInputMethodList.any { it.packageName == context.packageName }
            val current = Settings.Secure.getString(context.contentResolver, Settings.Secure.DEFAULT_INPUT_METHOD).orEmpty()
            return SetupState(
                imeEnabled = enabled,
                imeSelected = current.startsWith(context.packageName + "/"),
                overlay = Settings.canDrawOverlays(context),
                mic = context.checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED,
            )
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun DetailPane(category: Category, onBack: (() -> Unit)?, modifier: Modifier) {
    val scroll = TopAppBarDefaults.pinnedScrollBehavior()
    val snackbar = remember { SnackbarHostState() }
    Scaffold(
        modifier = modifier.nestedScroll(scroll.nestedScrollConnection),
        containerColor = MaterialTheme.colorScheme.surface,
        snackbarHost = { SnackbarHost(snackbar) },
        topBar = {
            TopAppBar(
                scrollBehavior = scroll,
                title = { Text(stringResource(category.title)) },
                navigationIcon = {
                    if (onBack != null) {
                        IconButton(onClick = onBack, shapes = IconButtonDefaults.shapes()) { Icon(painterResource(R.drawable.sym_arrow_back), contentDescription = stringResource(R.string.app_back)) }
                    }
                },
            )
        },
    ) { padding ->
        // 入力欄がキーボードに隠れないように、キーボードの分も空ける
        Box(Modifier.padding(padding).consumeWindowInsets(padding).imePadding().fillMaxSize(), contentAlignment = Alignment.TopCenter) {
            Column(
                Modifier
                    .widthIn(max = 840.dp)
                    .fillMaxWidth()
                    .verticalScroll(rememberScrollState())
                    .padding(horizontal = KasaneSpace.s4, vertical = KasaneSpace.s2),
                verticalArrangement = Arrangement.spacedBy(KasaneSpace.s4),
            ) {
                CompositionLocalProvider(LocalSnackbar provides snackbar) {
                    when (category) {
                        Category.INPUT -> InputScreen()
                        Category.KEYBOARD -> KeyboardScreen()
                        Category.VOICE -> VoiceScreen()
                        Category.DICTIONARY -> PairEditorScreen(PairKind.DICTIONARY)
                        Category.SNIPPETS -> PairEditorScreen(PairKind.SNIPPETS)
                        Category.SPOKEN_SYMBOLS -> PairEditorScreen(PairKind.SPOKEN_SYMBOLS)
                        Category.BACKUP -> BackupScreen()
                        Category.TOOLS -> ToolsScreen()
                        Category.USAGE -> UsageScreen()
                    }
                }
                Spacer(Modifier.height(KasaneSpace.s6))
            }
        }
    }
}
