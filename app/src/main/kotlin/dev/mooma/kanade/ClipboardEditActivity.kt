package dev.mooma.kanade

import dev.mooma.kanade.settings.SubHeading
import android.content.Context
import android.content.Intent
import android.os.Bundle
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.ToggleButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import dev.mooma.kanade.settings.KanadeTheme
import kasane.KasaneSpace

/**
 * クリップボードの文字を書く画面。IME のパネルの中では文字を打てないので、ふつうの入力欄の画面として開き、
 * キーボード（Kanade）でそのまま打つ。保存すると閉じて、元のアプリに戻る。
 * [intent] は履歴の文字の書き換え、[newIntent] は新しい項目（ピン留めして残し、画像も足せる）。どちらもグループを選べる
 */
class ClipboardEditActivity : ComponentActivity() {
    @OptIn(ExperimentalMaterial3ExpressiveApi::class)
    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        val id = intent.getStringExtra(EXTRA_ID)
        val history = ClipboardHistory(this)
        val item = id?.let { history.get(it) }
        val groups = history.groups()
        val initialGroup = if (id != null) ClipboardGroups.groupOf(groups, id)?.id else intent.getStringExtra(EXTRA_GROUP)
        setContent {
            KanadeTheme {
                Surface(color = MaterialTheme.colorScheme.surface) {
                    Column(
                        Modifier.fillMaxSize().systemBarsPadding().imePadding().padding(KasaneSpace.s4),
                        verticalArrangement = Arrangement.spacedBy(KasaneSpace.s3),
                    ) {
                        Text(
                            stringResource(if (id == null) R.string.ime_clipboard_new_title else R.string.ime_clipboard_edit_title),
                            style = MaterialTheme.typography.titleLargeEmphasized,
                        )
                        if (id != null && item?.text == null) {
                            Text(stringResource(R.string.ime_clipboard_edit_missing))
                            TextButton(onClick = { finish() }, shapes = ButtonDefaults.shapes()) { Text(stringResource(R.string.ime_clipboard_cancel)) }
                            return@Column
                        }
                        val initial = item?.text.orEmpty()
                        var value by rememberSaveable(stateSaver = TextFieldValue.Saver) { mutableStateOf(TextFieldValue(initial, TextRange(initial.length))) }
                        var group by rememberSaveable { mutableStateOf(initialGroup) }
                        val focus = remember { FocusRequester() }
                        OutlinedTextField(value, { value = it }, Modifier.fillMaxWidth().weight(1f).focusRequester(focus))
                        LaunchedEffect(Unit) { focus.requestFocus() }
                        if (groups.isNotEmpty()) GroupChoice(groups, group) { group = it }
                        Row(
                            Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(KasaneSpace.s2, Alignment.End),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            // 写真を足すと画面を閉じるので、打ちかけの文字があるときは出さない
                            if (id == null && value.text.isEmpty()) AddPhoto(history) { group }
                            TextButton(onClick = { finish() }, shapes = ButtonDefaults.shapes()) { Text(stringResource(R.string.ime_clipboard_cancel)) }
                            Button(
                                onClick = {
                                    if (item == null) {
                                        history.addPinnedText(value.text, group)
                                    } else {
                                        history.editText(item.id, value.text)
                                        // 「なし」を選んだときは、グループから外すだけ（ピン留めは変えない）
                                        if (group != initialGroup) history.assignGroup(item.id, group)
                                    }
                                    finish()
                                },
                                shapes = ButtonDefaults.shapes(),
                                enabled = value.text.isNotBlank(),
                            ) { Text(stringResource(R.string.ime_clipboard_save)) }
                        }
                    }
                }
            }
        }
    }

    /** 端末の写真の選択を開き、選んだ画像を項目として足して閉じる */
    @OptIn(ExperimentalMaterial3ExpressiveApi::class)
    @Composable
    private fun AddPhoto(history: ClipboardHistory, group: () -> String?) {
        val picker = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri ->
            if (uri == null) return@rememberLauncherForActivityResult
            if (history.addImage(uri, pinned = true, groupId = group()) == null) {
                Toast.makeText(this, R.string.ime_clipboard_image_unreadable, Toast.LENGTH_LONG).show()
            } else {
                finish()
            }
        }
        TextButton(
            onClick = { picker.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) },
            shapes = ButtonDefaults.shapes(),
        ) { Text(stringResource(R.string.ime_clipboard_add_photo)) }
    }

    companion object {
        private const val EXTRA_ID = "id"
        private const val EXTRA_GROUP = "group"

        fun intent(context: Context, id: String): Intent = Intent(context, ClipboardEditActivity::class.java)
            .putExtra(EXTRA_ID, id)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TASK)

        fun newIntent(context: Context, groupId: String?): Intent = Intent(context, ClipboardEditActivity::class.java)
            .putExtra(EXTRA_GROUP, groupId)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TASK)
    }
}

/** 入れるグループを1つ選ぶ（「なし」も選べる） */
@OptIn(ExperimentalLayoutApi::class, ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun GroupChoice(groups: List<ClipGroup>, selected: String?, onSelect: (String?) -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(KasaneSpace.s1)) {
        SubHeading(stringResource(R.string.ime_clipboard_group_label))
        FlowRow(horizontalArrangement = Arrangement.spacedBy(KasaneSpace.s2)) {
            ToggleButton(checked = selected == null, onCheckedChange = { onSelect(null) }) { Text(stringResource(R.string.ime_clipboard_group_none)) }
            for (g in groups) ToggleButton(checked = selected == g.id, onCheckedChange = { onSelect(g.id) }) { Text(g.name) }
        }
    }
}
