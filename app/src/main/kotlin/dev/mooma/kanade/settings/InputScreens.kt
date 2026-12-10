@file:OptIn(androidx.compose.material3.ExperimentalMaterial3ExpressiveApi::class)

package dev.mooma.kanade.settings

import androidx.compose.material3.ButtonDefaults
import androidx.compose.foundation.layout.size
import android.view.inputmethod.InputMethodManager
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import dev.mooma.kanade.LAYOUTS
import dev.mooma.kanade.KanadeSettings
import dev.mooma.kanade.R
import dev.mooma.kanade.ToggleTrigger
import java.io.File
import kasane.KasaneSpace

@Composable
fun rememberSettings(): KanadeSettings {
    val context = LocalContext.current
    return remember { KanadeSettings(context) }
}

/** 入力と変換 */
@Composable
fun ColumnScope.InputScreen() {
    val context = LocalContext.current
    val settings = rememberSettings()

    Section(stringResource(R.string.input_toggle_keys_title), stringResource(R.string.input_toggle_keys_description)) {
        var triggers by rememberPref({ settings.toggleTriggers }, { settings.toggleTriggers = it })
        for (t in ToggleTrigger.entries) {
            SwitchRow(stringResource(t.labelRes), t in triggers, { on -> triggers = if (on) triggers + t else triggers - t })
        }
        OutlinedButton(shapes = ButtonDefaults.shapes(), onClick = { context.getSystemService(InputMethodManager::class.java).showInputMethodPicker() }) {
            Text(stringResource(R.string.input_switch_input_method))
        }
    }

    Section(stringResource(R.string.input_characters_title)) {
        var fullWidth by rememberPref({ settings.fullWidthSymbols }, { settings.fullWidthSymbols = it })
        SwitchRow(stringResource(R.string.input_full_width_symbols_title), fullWidth, { fullWidth = it }, stringResource(R.string.input_full_width_symbols_summary))
        var pairBrackets by rememberPref({ settings.pairBrackets }, { settings.pairBrackets = it })
        SwitchRow(
            stringResource(R.string.input_pair_brackets_title), pairBrackets, { pairBrackets = it },
            stringResource(R.string.input_pair_brackets_summary),
        )
        var emojiShortcodes by rememberPref({ settings.emojiShortcodes }, { settings.emojiShortcodes = it })
        SwitchRow(
            stringResource(R.string.input_emoji_shortcodes_title), emojiShortcodes, { emojiShortcodes = it },
            stringResource(R.string.input_emoji_shortcodes_summary),
        )
        Reveal(emojiShortcodes) {
            SubHeading(stringResource(R.string.input_emoji_prefix_label))
            var emojiPrefix by rememberPref({ settings.emojiPrefix }, { settings.emojiPrefix = it })
            ConnectedChoices(EMOJI_PREFIXES.map { it to it }, emojiPrefix, { emojiPrefix = it })
            var emojiTwice by rememberPref({ settings.emojiPrefixTwice }, { settings.emojiPrefixTwice = it })
            SwitchRow(
                stringResource(R.string.input_emoji_twice_title, emojiPrefix), emojiTwice, { emojiTwice = it },
                stringResource(R.string.input_emoji_twice_summary, emojiPrefix),
            )
        }
        SubHeading(stringResource(R.string.input_punctuation_label))
        var punctuation by rememberPref({ settings.punctuation }, { settings.punctuation = it })
        ConnectedChoices(listOf("、。", "，．", "、．", "，。").map { it to it }, punctuation, { punctuation = it })
    }

    Section(stringResource(R.string.input_conversion_title)) {
        var live by rememberPref({ settings.liveConversion }, { settings.liveConversion = it })
        SwitchRow(stringResource(R.string.input_live_conversion_title), live, { live = it }, stringResource(R.string.input_live_conversion_summary))
        var prediction by rememberPref({ settings.prediction }, { settings.prediction = it })
        SwitchRow(stringResource(R.string.input_prediction_title), prediction, { prediction = it }, stringResource(R.string.input_prediction_summary))
        SubHeading(stringResource(R.string.input_start_mode_label))
        var startMode by rememberPref({ settings.startMode }, { settings.startMode = it })
        ConnectedChoices(listOf(
            "LAST" to stringResource(R.string.input_start_mode_last),
            "JAPANESE" to stringResource(R.string.input_start_mode_japanese),
            "ENGLISH" to stringResource(R.string.input_start_mode_english),
        ), startMode, { startMode = it })
        Note(stringResource(R.string.input_start_mode_note))
        SubHeading(stringResource(R.string.input_zenz_mode_label))
        var zenzMode by rememberPref({ settings.zenzMode }, { settings.zenzMode = it })
        ConnectedChoices(listOf(
            "CORRECT" to stringResource(R.string.input_zenz_mode_correct),
            "RERANK" to stringResource(R.string.input_zenz_mode_rerank),
        ), zenzMode, { zenzMode = it })
        Note(stringResource(if (zenzMode == "CORRECT") R.string.input_zenz_mode_correct_note else R.string.input_zenz_mode_rerank_note))
        var profile by rememberPref({ settings.zenzProfile }, { settings.zenzProfile = it })
        OutlinedTextField(
            profile, { profile = it.replace("\n", "").take(25) }, Modifier.fillMaxWidth(), singleLine = true,
            label = { Text(stringResource(R.string.input_zenz_profile_label)) },
            placeholder = { Text(stringResource(R.string.input_zenz_profile_hint)) },
            supportingText = { Text(stringResource(R.string.input_zenz_profile_summary, profile.length)) },
        )
        var learning by rememberPref({ settings.learningEnabled }, { settings.learningEnabled = it })
        SwitchRow(stringResource(R.string.input_learning_title), learning, { learning = it }, stringResource(R.string.input_learning_summary))
        var confirm by remember { mutableStateOf(false) }
        OutlinedButton(shapes = ButtonDefaults.shapes(), onClick = { confirm = true }) { Text(stringResource(R.string.input_clear_learning)) }
        if (confirm) {
            AlertDialog(
                onDismissRequest = { confirm = false },
                title = { Text(stringResource(R.string.input_clear_learning)) },
                text = { Text(stringResource(R.string.input_clear_learning_message)) },
                confirmButton = {
                    TextButton(shapes = ButtonDefaults.shapes(), onClick = {
                        File(context.filesDir, "learning.tsv").delete()
                        settings.learningResetAt = System.currentTimeMillis()
                        confirm = false
                    }) { Text(stringResource(R.string.input_clear), color = MaterialTheme.colorScheme.error) }
                },
                dismissButton = { TextButton(shapes = ButtonDefaults.shapes(), onClick = { confirm = false }) { Text(stringResource(R.string.input_cancel)) } },
            )
        }
    }

    AppStartSection()

    PreviewAppsSection()
}

/** 画面キーボード */
@Composable
fun ColumnScope.KeyboardScreen() {
    val settings = rememberSettings()

    Section(stringResource(R.string.input_show_keyboard_title), stringResource(R.string.input_show_keyboard_description)) {
        var mode by rememberPref({ settings.softKeyboard }, { settings.softKeyboard = it })
        ConnectedChoices(listOf(
            "AUTO" to stringResource(R.string.input_show_keyboard_auto),
            "ALWAYS" to stringResource(R.string.input_show_keyboard_always),
            "NEVER" to stringResource(R.string.input_show_keyboard_never),
        ), mode, { mode = it })
        Note(
            when (mode) {
                "AUTO" -> stringResource(R.string.input_show_keyboard_auto_note)
                "ALWAYS" -> stringResource(R.string.input_show_keyboard_always_note)
                else -> stringResource(R.string.input_show_keyboard_never_note)
            },
        )
    }

    Section(stringResource(R.string.input_layouts_title), stringResource(R.string.input_layouts_description)) {
        val names = mapOf(
            "GLIDE" to stringResource(R.string.input_layout_glide),
            "QWERTY" to stringResource(R.string.input_layout_qwerty),
            "FLICK" to stringResource(R.string.input_layout_flick),
        )
        var enabled by rememberPref({ settings.enabledLayouts }, { settings.enabledLayouts = it })
        var layout by rememberPref({ settings.softKeyboardLayout }, { settings.softKeyboardLayout = it })
        Note(stringResource(R.string.input_layouts_enabled_note))
        val descriptions = mapOf(
            "GLIDE" to stringResource(R.string.input_layout_glide_description),
            "QWERTY" to stringResource(R.string.input_layout_qwerty_description),
            "FLICK" to stringResource(R.string.input_layout_flick_description),
        )
        for (id in LAYOUTS) {
            SwitchRow(names.getValue(id), id in enabled, { on ->
                // 最後の1つは外せない
                val next = if (on) enabled + id else enabled - id
                if (next.isNotEmpty()) {
                    enabled = next
                    if (layout !in next) layout = LAYOUTS.first { it in next }
                }
            }, descriptions.getValue(id))
            Reveal(id in enabled) { LayoutModesRow(settings, id) }
        }
        Reveal("GLIDE" in enabled) {
            var glideZenz by rememberPref({ settings.glideZenz }, { settings.glideZenz = it })
            SwitchRow(
                stringResource(R.string.input_glide_zenz_title), glideZenz, { glideZenz = it },
                stringResource(R.string.input_glide_zenz_summary),
            )
        }
        Reveal("FLICK" in enabled) {
            var toggle by rememberPref({ settings.flickToggle }, { settings.flickToggle = it })
            SwitchRow(stringResource(R.string.input_flick_toggle_title), toggle, { toggle = it }, stringResource(R.string.input_flick_toggle_summary))
        }
    }

    Section(stringResource(R.string.input_clipboard_title), stringResource(R.string.input_clipboard_description)) {
        var on by rememberPref({ settings.clipboardHistory }, { settings.clipboardHistory = it })
        SwitchRow(stringResource(R.string.input_clipboard_history), on, { on = it })
        // 物理キーボードで開くキー
        var shortcutDialog by remember { mutableStateOf(false) }
        var shortcut by rememberPref({ settings.clipboardShortcut }, { settings.clipboardShortcut = it })
        val shortcutTitle = stringResource(R.string.input_clipboard_shortcut)
        Row(verticalAlignment = androidx.compose.ui.Alignment.CenterVertically) {
            Text(shortcutTitle, Modifier.weight(1f), style = MaterialTheme.typography.bodyLarge)
            FilledTonalButton(shapes = ButtonDefaults.shapes(), onClick = { shortcutDialog = true }) { Text(shortcut?.label() ?: stringResource(R.string.shortcut_none)) }
        }
        Note(stringResource(R.string.input_clipboard_shortcut_note))
        if (shortcutDialog) {
            val v = android.view.KeyEvent.KEYCODE_V
            ShortcutDialog(
                shortcutTitle, shortcut,
                presets = listOf(
                    dev.mooma.kanade.KeyShortcut.CLIPBOARD_DEFAULT,
                    dev.mooma.kanade.KeyShortcut(v, ctrl = true, alt = true),
                    dev.mooma.kanade.KeyShortcut(v, meta = true),
                    dev.mooma.kanade.KeyShortcut(v, alt = true),
                    dev.mooma.kanade.KeyShortcut(android.view.KeyEvent.KEYCODE_F11),
                ),
                onPick = { shortcut = it; shortcutDialog = false },
                onDismiss = { shortcutDialog = false },
            )
        }
        Reveal(on) {
            var expiry by rememberPref({ settings.clipboardExpiryHours }, { settings.clipboardExpiryHours = it })
            SubHeading(stringResource(R.string.input_clipboard_expiry))
            RadioRows(
                listOf(
                    0 to stringResource(R.string.input_clipboard_expiry_never),
                    1 to stringResource(R.string.input_clipboard_expiry_hour),
                    24 to stringResource(R.string.input_clipboard_expiry_day),
                    24 * 7 to stringResource(R.string.input_clipboard_expiry_week),
                    24 * 30 to stringResource(R.string.input_clipboard_expiry_month),
                ),
                expiry, { expiry = it },
            )
            Note(stringResource(R.string.input_clipboard_expiry_note))
        }
    }

    ShortcutPassAppsSection()

    Section(stringResource(R.string.input_size_title)) {
        var height by rememberPref({ settings.softKeyboardHeight }, { settings.softKeyboardHeight = it })
        SliderRow(stringResource(R.string.input_height), height, 60..300, 10, { height = it }) { "$it%" }
        var bottom by rememberPref({ settings.softKeyboardBottom }, { settings.softKeyboardBottom = it })
        SliderRow(stringResource(R.string.input_bottom_margin), bottom, 0..64, 4, { bottom = it }) { "${it}dp" }
        Note(stringResource(R.string.input_size_note))
        SubHeading(stringResource(R.string.input_fold_split))
        val splitChoices = listOf(
            dev.mooma.kanade.FoldSplit.ALWAYS to stringResource(R.string.input_fold_split_always),
            dev.mooma.kanade.FoldSplit.FOLDED to stringResource(R.string.input_fold_split_folded),
            dev.mooma.kanade.FoldSplit.NEVER to stringResource(R.string.input_fold_split_never),
        )
        val layoutNames = mapOf(
            "GLIDE" to stringResource(R.string.input_layout_glide),
            "QWERTY" to stringResource(R.string.input_layout_qwerty),
            "FLICK" to stringResource(R.string.input_layout_flick),
        )
        // 配列ごとに選ぶ
        for (id in LAYOUTS) androidx.compose.runtime.key(id) {
            var split by rememberPref({ settings.foldSplit(id) }, { settings.setFoldSplit(id, it) })
            Text(layoutNames.getValue(id), style = MaterialTheme.typography.bodyMedium, modifier = Modifier.padding(top = KasaneSpace.s1))
            ConnectedChoices(splitChoices, split, { split = it })
        }
        Note(stringResource(R.string.input_fold_split_note))
    }

    Section(stringResource(R.string.input_gestures_title)) {
        val defaultLabel = stringResource(R.string.input_repeat_default)
        val perSecondFormat = stringResource(R.string.input_repeat_per_second)
        var tapCorrection by rememberPref({ settings.tapCorrection }, { settings.tapCorrection = it })
        SwitchRow(stringResource(R.string.input_tap_correction), tapCorrection, { tapCorrection = it }, stringResource(R.string.input_tap_correction_note))
        var swipe by rememberPref({ settings.softKeyboardSwipe }, { settings.softKeyboardSwipe = it })
        SliderRow(stringResource(R.string.input_swipe_distance), swipe, 25..80, 5, { swipe = it }) { "$it%" }
        Note(stringResource(R.string.input_swipe_distance_note))
        var repeatDelay by rememberPref({ settings.repeatDelayMs }, { settings.repeatDelayMs = it })
        SliderRow(stringResource(R.string.input_repeat_delay), repeatDelay, dev.mooma.kanade.KeyRepeat.DELAY_RANGE, 50, { repeatDelay = it }) {
            if (it == dev.mooma.kanade.KeyRepeat.DEFAULT_DELAY_MS) "${it}ms ($defaultLabel)" else "${it}ms"
        }
        var repeatInterval by rememberPref({ settings.repeatIntervalMs }, { settings.repeatIntervalMs = it })
        SliderRow(stringResource(R.string.input_repeat_speed), repeatInterval, dev.mooma.kanade.KeyRepeat.INTERVAL_RANGE, 10, { repeatInterval = it }) {
            val perSecond = String.format(perSecondFormat, 1000 / it)
            if (it == dev.mooma.kanade.KeyRepeat.DEFAULT_INTERVAL_MS) "$perSecond ($defaultLabel)" else perSecond
        }
        Note(stringResource(R.string.input_repeat_note))
        for (line in listOf(
            R.string.input_gesture_swipe_keys,
            R.string.input_gesture_modifiers,
            R.string.input_gesture_modifier_events,
            R.string.input_gesture_meta_fn,
            R.string.input_gesture_arrows,
            R.string.input_gesture_mic,
        )) Note(stringResource(line))
    }
}

/** 配列ごとに使う言語（日本語・英語・数字/記号）を選ぶチップ。1つは残す */
@Composable
private fun LayoutModesRow(settings: dev.mooma.kanade.KanadeSettings, layout: String) {
    var modes by remember(layout) { mutableStateOf(settings.layoutModes(layout)) }
    val names = mapOf(
        "JA" to stringResource(R.string.ime_mode_ja),
        "EN" to stringResource(R.string.ime_mode_en),
        "NUM" to stringResource(R.string.ime_mode_num),
    )
    androidx.compose.foundation.layout.FlowRow(
        Modifier.fillMaxWidth().padding(start = KasaneSpace.s1, bottom = KasaneSpace.s1),
        horizontalArrangement = Arrangement.spacedBy(KasaneSpace.s2),
    ) {
        for (mode in dev.mooma.kanade.KeyboardSources.choosableModes(layout)) {
            androidx.compose.material3.FilterChip(
                selected = mode in modes,
                onClick = {
                    val next = if (mode in modes) modes - mode else modes + mode
                    if (next.isNotEmpty()) {
                        modes = next
                        settings.setLayoutModes(layout, next)
                    }
                },
                label = { Text(names.getValue(mode)) },
                leadingIcon = if (mode in modes) {
                    {
                        androidx.compose.material3.Icon(
                            androidx.compose.ui.res.painterResource(R.drawable.sym_check),
                            contentDescription = null,
                            modifier = Modifier.size(androidx.compose.material3.FilterChipDefaults.IconSize),
                        )
                    }
                } else {
                    null
                },
            )
        }
    }
}

/** 絵文字の名前の入り口に選べる文字（設定ファイルではほかの記号も使える） */
private val EMOJI_PREFIXES = listOf(":", ";", "/", "@", "!")
