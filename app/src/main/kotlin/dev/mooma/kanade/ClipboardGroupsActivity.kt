package dev.mooma.kanade

import android.content.Context
import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.SegmentedListItem
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import dev.mooma.kanade.settings.KanadeTheme
import kasane.KasaneSpace

/**
 * クリップボードのグループを作る・名前を変える・並べ替える・削除する画面。
 * パネルの「＋グループ」から開いたときは作るだけでよく、長押しの「新しいグループ」から開いたとき（[intent] に項目の id）は、
 * 作ったグループにその項目を入れて閉じる
 */
class ClipboardGroupsActivity : ComponentActivity() {
    @OptIn(ExperimentalMaterial3ExpressiveApi::class)
    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        val itemId = intent.getStringExtra(EXTRA_ITEM)
        val history = ClipboardHistory(this)
        setContent {
            KanadeTheme {
                Surface(color = MaterialTheme.colorScheme.surface) {
                    var groups by remember { mutableStateOf(history.groups()) }
                    var name by rememberSaveable { mutableStateOf("") }
                    var renaming by remember { mutableStateOf<ClipGroup?>(null) }
                    var deleting by remember { mutableStateOf<ClipGroup?>(null) }
                    fun reload() {
                        groups = history.groups()
                    }
                    Column(
                        Modifier.fillMaxSize().systemBarsPadding().imePadding().padding(KasaneSpace.s4),
                        verticalArrangement = Arrangement.spacedBy(KasaneSpace.s3),
                    ) {
                        Text(stringResource(R.string.ime_clipboard_groups_title), style = MaterialTheme.typography.titleLargeEmphasized)
                        Column(
                            Modifier.weight(1f).verticalScroll(rememberScrollState()),
                            verticalArrangement = Arrangement.spacedBy(ListItemDefaults.SegmentedGap),
                        ) {
                            if (groups.isEmpty()) Text(stringResource(R.string.ime_clipboard_groups_empty))
                            groups.forEachIndexed { i, g ->
                                SegmentedListItem(
                                    onClick = { renaming = g },
                                    shapes = ListItemDefaults.segmentedShapes(i, groups.size),
                                    colors = ListItemDefaults.colors(containerColor = MaterialTheme.colorScheme.surfaceContainer),
                                    trailingContent = {
                                        Row {
                                            Action(R.drawable.sym_arrow_upward, R.string.ime_clipboard_group_up, i > 0) { history.moveGroup(g.id, -1); reload() }
                                            Action(R.drawable.sym_arrow_downward, R.string.ime_clipboard_group_down, i < groups.lastIndex) { history.moveGroup(g.id, 1); reload() }
                                            Action(R.drawable.sym_delete, R.string.ime_clipboard_delete, true) { deleting = g }
                                        }
                                    },
                                ) { Text(g.name) }
                            }
                        }
                        Row(horizontalArrangement = Arrangement.spacedBy(KasaneSpace.s2), verticalAlignment = Alignment.CenterVertically) {
                            OutlinedTextField(
                                name, { name = it }, Modifier.weight(1f), singleLine = true,
                                label = { Text(stringResource(R.string.ime_clipboard_group_name)) },
                            )
                            Button(
                                onClick = {
                                    val group = history.createGroup(name.trim())
                                    name = ""
                                    if (itemId != null) {
                                        history.assignGroup(itemId, group.id)
                                        finish()
                                    } else {
                                        reload()
                                    }
                                },
                                shapes = ButtonDefaults.shapes(),
                                enabled = name.isNotBlank(),
                            ) { Text(stringResource(R.string.ime_clipboard_create)) }
                        }
                        TextButton(onClick = { finish() }, shapes = ButtonDefaults.shapes(), modifier = Modifier.align(Alignment.End)) {
                            Text(stringResource(R.string.ime_clipboard_close))
                        }
                    }
                    renaming?.let { g ->
                        var newName by remember(g.id) { mutableStateOf(g.name) }
                        AlertDialog(
                            onDismissRequest = { renaming = null },
                            title = { Text(stringResource(R.string.ime_clipboard_group_rename)) },
                            text = { OutlinedTextField(newName, { newName = it }, Modifier.fillMaxWidth(), singleLine = true) },
                            confirmButton = {
                                TextButton(
                                    onClick = { history.renameGroup(g.id, newName.trim()); renaming = null; reload() },
                                    shapes = ButtonDefaults.shapes(),
                                    enabled = newName.isNotBlank(),
                                ) { Text(stringResource(R.string.ime_clipboard_save)) }
                            },
                            dismissButton = {
                                TextButton(onClick = { renaming = null }, shapes = ButtonDefaults.shapes()) { Text(stringResource(R.string.ime_clipboard_cancel)) }
                            },
                        )
                    }
                    deleting?.let { g ->
                        AlertDialog(
                            onDismissRequest = { deleting = null },
                            title = { Text(stringResource(R.string.ime_clipboard_group_delete_title, g.name)) },
                            text = { Text(stringResource(R.string.ime_clipboard_group_delete_note)) },
                            confirmButton = {
                                TextButton(onClick = { history.deleteGroup(g.id); deleting = null; reload() }, shapes = ButtonDefaults.shapes()) {
                                    Text(stringResource(R.string.ime_clipboard_delete))
                                }
                            },
                            dismissButton = {
                                TextButton(onClick = { deleting = null }, shapes = ButtonDefaults.shapes()) { Text(stringResource(R.string.ime_clipboard_cancel)) }
                            },
                        )
                    }
                }
            }
        }
    }

    @OptIn(ExperimentalMaterial3ExpressiveApi::class)
    @androidx.compose.runtime.Composable
    private fun Action(icon: Int, description: Int, enabled: Boolean, onClick: () -> Unit) {
        IconButton(onClick = onClick, shapes = IconButtonDefaults.shapes(), enabled = enabled) {
            Icon(painterResource(icon), contentDescription = stringResource(description))
        }
    }

    companion object {
        private const val EXTRA_ITEM = "item"

        fun intent(context: Context, itemId: String?): Intent = Intent(context, ClipboardGroupsActivity::class.java)
            .putExtra(EXTRA_ITEM, itemId)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TASK)
    }
}
