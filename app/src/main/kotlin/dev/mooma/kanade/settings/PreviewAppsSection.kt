@file:OptIn(androidx.compose.material3.ExperimentalMaterial3ExpressiveApi::class)

package dev.mooma.kanade.settings

import androidx.compose.material3.ButtonDefaults
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.SegmentedListItem
import androidx.compose.runtime.produceState
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.drawable.Drawable
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.mooma.kanade.R
import dev.mooma.kanade.core.AppRule
import dev.mooma.kanade.core.AppRules
import dev.mooma.kanade.core.AppStart
import kasane.KasaneSpace

/** 端末のアプリ（ホーム画面に出るもの）の名前・パッケージ名・アイコン */
private data class AppInfo(val label: String, val packageName: String, val icon: ImageBitmap?)

private fun Drawable.toImageBitmap(sizePx: Int): ImageBitmap {
    val bitmap = Bitmap.createBitmap(sizePx, sizePx, Bitmap.Config.ARGB_8888)
    setBounds(0, 0, sizePx, sizePx)
    draw(Canvas(bitmap))
    return bitmap.asImageBitmap()
}

private fun appInfo(context: Context, packageName: String): AppInfo {
    val pm = context.packageManager
    return runCatching {
        val info = pm.getApplicationInfo(packageName, 0)
        AppInfo(pm.getApplicationLabel(info).toString(), packageName, pm.getApplicationIcon(info).toImageBitmap(96))
    }.getOrElse { AppInfo(packageName, packageName, null) }
}

private fun isInstalled(context: Context, packageName: String): Boolean =
    runCatching { context.packageManager.getApplicationInfo(packageName, 0) }.isSuccess

/** ホーム画面に出るアプリの一覧（名前の順） */
private fun launchableApps(context: Context): List<AppInfo> {
    val pm = context.packageManager
    val intent = Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER)
    return pm.queryIntentActivities(intent, 0)
        .map { it.activityInfo.packageName }
        .distinct()
        .filter { it != context.packageName }
        .map { appInfo(context, it) }
        .sortedBy { it.label.lowercase() }
}

/** 入力中の文字を帯に出すアプリ（端末アプリなど） */
@Composable
fun ColumnScope.PreviewAppsSection() {
    val settings = rememberSettings()
    AppListSection(
        R.string.input_preview_apps_title, R.string.input_preview_apps_description, R.string.input_preview_apps_remove_message,
        initial = { settings.previewInBarPackages },
        onChange = { settings.previewInBarPackages = it },
    )
}

/** クリップボードを開くキーを取らずに渡すアプリ（リモート操作のアプリ） */
@Composable
fun ColumnScope.ShortcutPassAppsSection() {
    val settings = rememberSettings()
    AppListSection(
        R.string.input_pass_apps_title, R.string.input_pass_apps_description, R.string.input_pass_apps_remove_message,
        initial = { settings.shortcutPassPackages },
        onChange = { settings.shortcutPassPackages = it },
        // 初期の一覧には入れていないアプリもたくさん入っているので、端末にあるものだけを見せる
        installedOnly = true,
    )
}

/** アプリごとの打ち始め（SPEC 2-6）。Android ではタイトルの条件が使えないので、アプリだけで選ぶ */
@Composable
fun ColumnScope.AppStartSection() {
    val settings = rememberSettings()
    val context = LocalContext.current
    var rules by remember { mutableStateOf(AppRules.parse(settings.appRules)) }
    var adding by remember { mutableStateOf(false) }
    // 選んでいるアプリ（足すとき・変えるとき）
    var editing by remember { mutableStateOf<AppInfo?>(null) }
    // 書き出しを読み込んだ PC 版のタイトルの規則は、ここには出さずに残す
    val shown = rules.filter { it.app.isNotEmpty() && it.title.isEmpty() }
    val apps = remember(rules) { shown.map { appInfo(context, it.app) to it.start }.sortedBy { it.first.label.lowercase() } }

    fun save(app: String, start: AppStart?) {
        rules = rules.filterNot { it.app == app && it.title.isEmpty() } + listOfNotNull(start?.let { AppRule(app, "", it) })
        settings.appRules = AppRules.format(rules)
    }

    @Composable
    fun label(start: AppStart) = stringResource(
        when (start) {
            AppStart.ENGLISH -> R.string.input_start_mode_english
            AppStart.JAPANESE -> R.string.input_start_mode_japanese
            AppStart.NONE -> R.string.input_app_start_unspecified
        },
    )

    Section(stringResource(R.string.input_app_start_title), stringResource(R.string.input_app_start_description)) {
        if (apps.isEmpty()) Note(stringResource(R.string.input_none_yet))
        Column(verticalArrangement = Arrangement.spacedBy(ListItemDefaults.SegmentedGap)) {
            apps.forEachIndexed { i, (app, start) ->
                AppRow(app, i, apps.size, onClick = { editing = app }) {
                    Text(label(start), color = MaterialTheme.colorScheme.primary)
                }
            }
        }
        AddButton { adding = true }
    }

    if (adding) {
        AddAppDialog(
            exclude = shown.map { it.app }.toSet(),
            onAdd = {
                editing = appInfo(context, it)
                adding = false
            },
            onDismiss = { adding = false },
        )
    }
    editing?.let { app ->
        val existing = shown.find { it.app == app.packageName }
        var start by remember(app.packageName) { mutableStateOf(existing?.start ?: AppStart.ENGLISH) }
        AlertDialog(
            onDismissRequest = { editing = null },
            title = { Text(app.label) },
            text = { ConnectedChoices(AppStart.entries.map { it to label(it) }, start, { start = it }) },
            confirmButton = {
                TextButton(shapes = ButtonDefaults.shapes(), onClick = {
                    save(app.packageName, start)
                    editing = null
                }) { Text(stringResource(R.string.input_save)) }
            },
            dismissButton = {
                Row {
                    if (existing != null) {
                        TextButton(shapes = ButtonDefaults.shapes(), onClick = {
                            save(app.packageName, null)
                            editing = null
                        }) { Text(stringResource(R.string.input_remove), color = MaterialTheme.colorScheme.error) }
                    }
                    TextButton(shapes = ButtonDefaults.shapes(), onClick = { editing = null }) { Text(stringResource(R.string.input_cancel)) }
                }
            },
        )
    }
}

/**
 * アプリを選んで足し引きする節。ユーザー辞書と同じく一覧で見せ、追加は端末のアプリの一覧から選ぶ（パッケージ名を直接入れることもできる）
 */
@Composable
private fun ColumnScope.AppListSection(
    title: Int,
    description: Int,
    removeMessage: Int,
    initial: () -> Set<String>,
    onChange: (Set<String>) -> Unit,
    installedOnly: Boolean = false,
) {
    val context = LocalContext.current
    var packages by remember { mutableStateOf(initial().toList()) }
    val apps = remember(packages) {
        packages.filter { !installedOnly || isInstalled(context, it) }.map { appInfo(context, it) }.sortedBy { it.label.lowercase() }
    }
    var adding by remember { mutableStateOf(false) }
    var removing by remember { mutableStateOf<AppInfo?>(null) }

    fun save(next: List<String>) {
        packages = next.distinct()
        onChange(packages.toSet())
    }

    Section(stringResource(title), stringResource(description)) {
        Row(
            Modifier
                .fillMaxWidth()
                .background(MaterialTheme.colorScheme.secondaryContainer, MaterialTheme.shapes.small)
                .padding(horizontal = KasaneSpace.s3, vertical = 6.dp),
        ) {
            Text(stringResource(R.string.input_preview_apps_header), style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSecondaryContainer)
        }
        if (apps.isEmpty()) Note(stringResource(R.string.input_none_yet))
        Column(verticalArrangement = Arrangement.spacedBy(ListItemDefaults.SegmentedGap)) {
            apps.forEachIndexed { i, app -> AppRow(app, i, apps.size, onClick = { removing = app }) }
        }
        AddButton { adding = true }
    }

    if (adding) {
        AddAppDialog(
            exclude = packages.toSet(),
            onAdd = {
                save(packages + it)
                adding = false
            },
            onDismiss = { adding = false },
        )
    }
    removing?.let { app ->
        AlertDialog(
            onDismissRequest = { removing = null },
            title = { Text(app.label) },
            text = { Text(stringResource(removeMessage)) },
            confirmButton = {
                TextButton(shapes = ButtonDefaults.shapes(), onClick = {
                    save(packages - app.packageName)
                    removing = null
                }) { Text(stringResource(R.string.input_remove), color = MaterialTheme.colorScheme.error) }
            },
            dismissButton = { TextButton(shapes = ButtonDefaults.shapes(), onClick = { removing = null }) { Text(stringResource(R.string.input_cancel)) } },
        )
    }
}

@Composable
private fun AddButton(onClick: () -> Unit) {
    FilledTonalButton(shapes = ButtonDefaults.shapes(), onClick = onClick) {
        Icon(painterResource(R.drawable.sym_add), contentDescription = null, Modifier.size(ButtonDefaults.IconSize))
        Spacer(Modifier.width(ButtonDefaults.IconSpacing))
        Text(stringResource(R.string.input_add))
    }
}

/** アプリの1行。隙間で区切った塗りのリストの [index] 番目 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun AppRow(app: AppInfo, index: Int, count: Int, onClick: () -> Unit, trailing: (@Composable () -> Unit)? = null) {
    SegmentedListItem(
        onClick = onClick,
        shapes = ListItemDefaults.segmentedShapes(index, count),
        colors = ListItemDefaults.colors(containerColor = MaterialTheme.colorScheme.surfaceContainerHighest),
        leadingContent = {
            Box(Modifier.size(36.dp)) {
                app.icon?.let { Image(it, contentDescription = null, Modifier.size(36.dp)) }
            }
        },
        trailingContent = trailing,
        supportingContent = { Text(app.packageName, maxLines = 1, overflow = TextOverflow.Ellipsis) },
    ) {
        Text(app.label, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

/** 端末のアプリの一覧から選ぶ（名前・パッケージ名で絞れる。一覧に無いものはパッケージ名をそのまま追加できる） */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun AddAppDialog(exclude: Set<String>, onAdd: (String) -> Unit, onDismiss: () -> Unit) {
    val context = LocalContext.current
    // 全アプリの名前とアイコンは裏で読む（読む間は同じ高さの場所に読み込み表示）
    val all by produceState<List<AppInfo>?>(null) { value = withContext(Dispatchers.IO) { launchableApps(context) } }
    var query by remember { mutableStateOf("") }
    val shown = all.orEmpty().filter { it.packageName !in exclude }.filter {
        query.isBlank() || it.label.contains(query, ignoreCase = true) || it.packageName.contains(query, ignoreCase = true)
    }
    // 打ったものがパッケージ名の形なら、一覧に無くてもそのまま追加できる
    val typedPackage = query.trim().takeIf { Regex("[A-Za-z][\\w]*(\\.[A-Za-z_][\\w]*)+").matches(it) && it !in exclude }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.input_add_app_title)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(KasaneSpace.s2)) {
                OutlinedTextField(query, { query = it }, Modifier.fillMaxWidth(), singleLine = true, label = { Text(stringResource(R.string.input_add_app_search)) })
                if (all == null) {
                    Box(Modifier.fillMaxWidth().height(360.dp), contentAlignment = Alignment.Center) { LoadingIndicator() }
                } else LazyColumn(Modifier.height(360.dp), verticalArrangement = Arrangement.spacedBy(ListItemDefaults.SegmentedGap)) {
                    if (typedPackage != null && shown.none { it.packageName == typedPackage }) {
                        item {
                            Text(
                                stringResource(R.string.input_add_app_package, typedPackage),
                                Modifier.fillMaxWidth().clickable { onAdd(typedPackage) }.padding(KasaneSpace.s3),
                                color = MaterialTheme.colorScheme.primary,
                            )
                        }
                    }
                    itemsIndexed(shown, key = { _, it -> it.packageName }) { i, app ->
                        AppRow(app, i, shown.size, onClick = { onAdd(app.packageName) })
                    }
                }
            }
        },
        confirmButton = {},
        dismissButton = { TextButton(shapes = ButtonDefaults.shapes(), onClick = onDismiss) { Text(stringResource(R.string.input_cancel)) } },
    )
}
