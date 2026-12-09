package dev.mooma.kanade.core

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

class AppRulesTest {
    private val terminal = AppRule("WindowsTerminal.exe", "", AppStart.ENGLISH)
    private val claude = AppRule("", AppRules.CLAUDE_CODE, AppStart.JAPANESE)

    @Test
    fun titleRuleBeatsAppRuleInAnyOrder() {
        for (rules in listOf(listOf(terminal, claude), listOf(claude, terminal))) {
            assertEquals(claude, AppRules.match(rules, "windowsterminal.exe", "✳ kanade-ime"))
            assertEquals(terminal, AppRules.match(rules, "WindowsTerminal.exe", "PowerShell"))
        }
    }

    @Test
    fun appAndTitleBeatsTitleOnly() {
        val both = AppRule("ghostty", AppRules.CLAUDE_CODE, AppStart.ENGLISH)
        assertEquals(both, AppRules.match(listOf(claude, both), "ghostty", "✳ x"))
        assertEquals(claude, AppRules.match(listOf(claude, both), "foot", "✳ x"))
    }

    @Test
    fun claudeCodeTitles() {
        for (t in listOf("✳ Claude Code", "◐ kanade-ime", "◑ kanade-ime", "⠂ fix tests", "host: ✳ wave", "Claude Code")) {
            assertTrue(AppRules.isClaudeCodeTitle(t), t)
        }
        for (t in listOf("zsh", "vim a.txt", "general-console: 1", "a✳ b", "✳", "")) assertFalse(AppRules.isClaudeCodeTitle(t), t)
    }

    @Test
    fun containsAndNoMatch() {
        val ssh = AppRule("", "general-console", AppStart.ENGLISH)
        assertEquals(ssh, AppRules.match(listOf(ssh), "x", "General-Console: 1"))
        assertNull(AppRules.match(listOf(ssh, terminal), "notepad.exe", "memo"))
    }

    @Test
    fun formatAndParse() {
        val rules = listOf(terminal, claude, AppRule("com.example.app", "日本語 & ; = % \\ 題", AppStart.NONE))
        val text = AppRules.format(rules)
        assertTrue(text.all { it.code in 0x20..0x7e && it != '\\' }, text)
        assertEquals(rules, AppRules.parse(text))
        assertEquals(emptyList(), AppRules.parse(""))
        assertEquals(emptyList(), AppRules.parse("app=&title=&start=ENGLISH;app=a&start=WHAT;garbage"))
    }
}
