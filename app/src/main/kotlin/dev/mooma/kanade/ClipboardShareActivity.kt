package dev.mooma.kanade

import androidx.compose.runtime.remember
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import dev.mooma.kanade.settings.KanadeTheme
import kasane.KasaneSpace

/**
 * ほかのアプリの「共有」で、文字や画像を Kanade のクリップボードに足す（ピン留めして残す）。
 * どのアプリからでも開けるので、中身を見せて「追加」を押したときだけ足す
 */
class ClipboardShareActivity : ComponentActivity() {
    @OptIn(ExperimentalMaterial3ExpressiveApi::class)
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val text = intent.getCharSequenceExtra(Intent.EXTRA_TEXT)?.toString()?.takeIf { it.isNotBlank() }
        val images = sharedImages()
        if (text == null && images.isEmpty()) {
            Toast.makeText(this, R.string.ime_clipboard_share_nothing, Toast.LENGTH_LONG).show()
            finish()
            return
        }
        val history = ClipboardHistory(this)
        val groups = history.groups()
        setContent {
            KanadeTheme {
                var group by rememberSaveable { mutableStateOf<String?>(null) }
                // 足している間は、二度押しと、外を触って閉じる（読む権限が切れる）のを止める
                var adding by remember { mutableStateOf(false) }
                AlertDialog(
                    onDismissRequest = { if (!adding) finish() },
                    title = { Text(stringResource(R.string.ime_clipboard_share_title)) },
                    text = {
                        Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(KasaneSpace.s3)) {
                            if (images.isNotEmpty()) Text(pluralStringResource(R.plurals.ime_clipboard_share_images, images.size, images.size))
                            else Text(text.orEmpty(), maxLines = 6, overflow = TextOverflow.Ellipsis)
                            if (groups.isNotEmpty()) GroupChoice(groups, group) { group = it }
                        }
                    },
                    confirmButton = {
                        TextButton(onClick = { adding = true; add(history, text, images, group) }, shapes = ButtonDefaults.shapes(), enabled = !adding) {
                            Text(stringResource(R.string.ime_clipboard_add))
                        }
                    },
                    dismissButton = {
                        TextButton(onClick = { finish() }, shapes = ButtonDefaults.shapes(), enabled = !adding) { Text(stringResource(R.string.ime_clipboard_cancel)) }
                    },
                )
            }
        }
    }

    /** 共有された画像の URI（画像の種類で送られたときだけ。多いときは先頭の [MAX_SHARED] 枚） */
    private fun sharedImages(): List<Uri> {
        if (intent.type?.startsWith("image/") != true) return emptyList()
        @Suppress("DEPRECATION")
        val uris = when (intent.action) {
            Intent.ACTION_SEND -> listOfNotNull(intent.getParcelableExtra<Uri>(Intent.EXTRA_STREAM))
            Intent.ACTION_SEND_MULTIPLE -> intent.getParcelableArrayListExtra<Uri>(Intent.EXTRA_STREAM).orEmpty()
            else -> emptyList()
        }
        return uris.take(MAX_SHARED)
    }

    /** 画像があれば画像を、なければ文字を足して閉じる。画像の読み込みは裏で（読む権限はこの画面を閉じるまで） */
    private fun add(history: ClipboardHistory, text: String?, images: List<Uri>, group: String?) {
        Thread {
            val added = if (images.isNotEmpty()) {
                images.count { history.addImage(it, pinned = true, groupId = group) != null }
            } else {
                history.addPinnedText(text!!, group)
                1
            }
            runOnUiThread {
                val message = if (added > 0) R.string.ime_clipboard_share_added else R.string.ime_clipboard_image_unreadable
                Toast.makeText(applicationContext, message, Toast.LENGTH_SHORT).show()
                finish()
            }
        }.start()
    }

    private companion object {
        const val MAX_SHARED = 20
    }
}
