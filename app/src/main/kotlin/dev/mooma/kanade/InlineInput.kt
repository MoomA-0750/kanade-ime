package dev.mooma.kanade

/**
 * IME の画面の中の入力欄（絵文字の検索・グループの名前）。出している間、IME の出力はアプリではなくここへ回す。
 * アプリの入力欄のフォーカスは変えないので、EditText ではなく自前で文字を持つ
 */
interface InlineInput {
    /** IME が使わなかった文字（直接入力） */
    fun type(c: Char)

    /** IME が使わなかった Backspace（確定した文字を消す） */
    fun backspace()
    fun setComposing(text: String)
    fun commit(text: String)
    fun showCandidates(list: List<String>, selected: Int)
    fun hideCandidates()
}
