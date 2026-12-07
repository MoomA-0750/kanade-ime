package dev.mooma.kanade

/** クリップボードの項目をまとめるグループ。[items] は項目の id で、出す順（新しく入れたものが先頭） */
data class ClipGroup(val id: String, val name: String, val items: List<String> = emptyList())

/**
 * グループの決まり（android の部品を使わない。保存は [ClipboardHistory]）。
 * 1つの項目が入るグループは1つまで。グループに入っている項目は必ずピン留めする（件数の上限や期限で消えないように。
 * 前の版に戻しても、ピン留めとして残る）
 */
object ClipboardGroups {
    /** 無くなった項目と、ピン留めが外れた項目（前の版で外したもの）をグループから除く。2か所に入っていれば先の方だけ残す */
    fun reconcile(groups: List<ClipGroup>, pinnedIds: Set<String>): List<ClipGroup> {
        val seen = HashSet<String>()
        return groups.map { g -> g.copy(items = g.items.filter { it in pinnedIds && seen.add(it) }) }
    }

    /** [itemId] を [groupId] へ移す（[groupId] が null なら、どのグループからも外す）。すでに入っていれば順は変えない */
    fun assign(groups: List<ClipGroup>, itemId: String, groupId: String?): List<ClipGroup> = groups.map { g ->
        when {
            g.id != groupId -> if (itemId in g.items) g.copy(items = g.items - itemId) else g
            itemId in g.items -> g
            else -> g.copy(items = listOf(itemId) + g.items)
        }
    }

    fun groupOf(groups: List<ClipGroup>, itemId: String): ClipGroup? = groups.firstOrNull { itemId in it.items }

    fun rename(groups: List<ClipGroup>, id: String, name: String): List<ClipGroup> =
        groups.map { if (it.id == id) it.copy(name = name) else it }

    /** グループを1つ前（[delta] = -1）か後ろ（1）へ。端では何もしない */
    fun move(groups: List<ClipGroup>, id: String, delta: Int): List<ClipGroup> {
        val from = groups.indexOfFirst { it.id == id }
        val to = from + delta
        if (from < 0 || to !in groups.indices) return groups
        return groups.toMutableList().apply { add(to, removeAt(from)) }
    }

    /** 隣のタブ。[current] の null は「すべて」。端の次は反対の端 */
    fun nextTab(groups: List<ClipGroup>, current: String?, delta: Int): String? {
        val tabs = listOf<String?>(null) + groups.map { it.id }
        val i = tabs.indexOf(current).coerceAtLeast(0)
        return tabs[Math.floorMod(i + delta, tabs.size)]
    }
}
