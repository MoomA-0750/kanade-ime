package dev.mooma.kanade

import android.content.ClipData
import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.ContentProvider
import android.content.ContentValues
import android.content.Context
import android.database.Cursor
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.ImageDecoder
import android.net.Uri
import android.os.ParcelFileDescriptor
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

/**
 * クリップボードの履歴。コピーされた文字と画像を、アプリの中（files/clipboard/）に残す。
 * ピン留めしたものは消えず、それ以外は新しい [MAX_RECENT] 件だけ残す。パスワードなど「機密」の印が付いたコピーは残さない。
 * IME（今使っている入力方法）はコピーを読めるので、コピーされるたびに [capture] する。
 * 設定で期限を決めると、ピン留めしていないもので期限を過ぎたものは消す（[expiryMillis]）。
 * IME と編集の画面（[ClipboardEditActivity] など）の両方から読み書きするので、同じ鍵で順に行う。
 * グループ（[ClipboardGroups]）は別のファイル（groups.json）に持ち、index.json の形は変えない
 */
class ClipboardHistory(private val context: Context) {
    data class Item(
        val id: String,
        /** 文字（画像なら null） */
        val text: String?,
        /** 画像のファイル名（files/clipboard/ の中。文字なら null） */
        val image: String?,
        val mime: String?,
        val pinned: Boolean,
        val time: Long,
        /** コピー元のアプリ（パッケージ名）。コピーされたときにキーボードがつながっていたアプリで、分からなければ null */
        val source: String? = null,
    )

    private val dir = File(context.filesDir, "clipboard").apply { mkdirs() }
    private val index = File(dir, "index.json")
    private val groupFile = File(dir, "groups.json")

    /** 期限（ミリ秒。0 なら消さない）。設定から読む */
    var expiryMillis: () -> Long = { 0L }

    fun all(): List<Item> = synchronized(LOCK) {
        removeExpired().sortedWith(compareByDescending<Item> { it.pinned }.thenByDescending { it.time })
    }

    fun get(id: String): Item? = synchronized(LOCK) { read().firstOrNull { it.id == id } }

    fun addText(text: String, source: String? = null) {
        if (text.isBlank()) return
        synchronized(LOCK) {
            val items = read().filter { it.text != text || it.pinned }.toMutableList()
            // ピン留めした同じ文字があれば、新しく足さない
            if (items.any { it.text == text }) return
            items += Item(newId(), text, null, null, false, System.currentTimeMillis(), source)
            write(trim(items))
        }
    }

    /** 手で書いた文字を足す（ピン留めして残す）。同じ文字の「最近」は消す */
    fun addPinnedText(text: String, groupId: String? = null): Item = synchronized(LOCK) {
        val item = Item(newId(), text, null, null, true, System.currentTimeMillis())
        write(read().filter { it.pinned || it.text != text } + item)
        if (groupId != null) assignGroup(item.id, groupId)
        item
    }

    fun groups(): List<ClipGroup> = synchronized(LOCK) {
        ClipboardGroups.reconcile(readGroups(), read().filter { it.pinned }.mapTo(HashSet()) { it.id })
    }

    fun createGroup(name: String): ClipGroup = synchronized(LOCK) {
        val group = ClipGroup(newId(), name)
        writeGroups(groups() + group)
        group
    }

    fun renameGroup(id: String, name: String) = synchronized(LOCK) { writeGroups(ClipboardGroups.rename(groups(), id, name)) }

    /** グループを消す。中の項目はピン留めのまま残る */
    fun deleteGroup(id: String) = synchronized(LOCK) { writeGroups(groups().filter { it.id != id }) }

    fun moveGroup(id: String, delta: Int) = synchronized(LOCK) { writeGroups(ClipboardGroups.move(groups(), id, delta)) }

    /** [itemId] を [groupId] に入れる（ピン留めも付ける）。null なら外す（ピン留めは残る） */
    fun assignGroup(itemId: String, groupId: String?) = synchronized(LOCK) {
        if (groupId != null) write(read().map { if (it.id == itemId) it.copy(pinned = true) else it })
        writeGroups(ClipboardGroups.assign(groups(), itemId, groupId))
    }

    /** グループの中の項目（グループの順） */
    fun itemsOf(group: ClipGroup): List<Item> = synchronized(LOCK) {
        val byId = read().associateBy { it.id }
        group.items.mapNotNull { byId[it] }
    }

    /** 文字を書き換える（ピン留め・コピー元・時刻はそのまま） */
    fun editText(id: String, text: String) = synchronized(LOCK) {
        write(read().map { if (it.id == id && it.text != null) it.copy(text = text) else it })
    }

    /** 画像を足す。[pinned] は手で足したもの（件数の上限で消さない） */
    fun addImage(bitmapOrBytes: ByteArray, mime: String, source: String? = null, pinned: Boolean = false, groupId: String? = null): Item = synchronized(LOCK) {
        val id = newId()
        val ext = when (mime) {
            "image/png" -> "png"
            "image/gif" -> "gif"
            "image/webp" -> "webp"
            else -> "jpg"
        }
        val name = "$id.$ext"
        File(dir, name).writeBytes(bitmapOrBytes)
        val item = Item(id, null, name, mime, pinned || groupId != null, System.currentTimeMillis(), source)
        write(trim(read() + item))
        if (groupId != null) assignGroup(id, groupId)
        return item
    }

    /** ほかのアプリの URI（写真の選択・共有・コピー）の画像を読んで足す。読めない・大きすぎる・画像でないときは null */
    fun addImage(uri: Uri, source: String? = null, pinned: Boolean = false, groupId: String? = null): Item? {
        val (bytes, mime) = readImage(context, uri) ?: return null
        return addImage(bytes, mime, source, pinned, groupId)
    }

    /** 切り抜いた画像を、新しい項目として足す（コピー元は元の画像のものを引き継ぐ） */
    fun addBitmap(bitmap: Bitmap, source: String? = null, groupId: String? = null): Item {
        val out = java.io.ByteArrayOutputStream()
        bitmap.compress(Bitmap.CompressFormat.PNG, 100, out)
        return addImage(out.toByteArray(), "image/png", source, groupId = groupId)
    }

    fun setPinned(id: String, pinned: Boolean) = synchronized(LOCK) {
        write(read().map { if (it.id == id) it.copy(pinned = pinned) else it })
        if (!pinned) writeGroups(ClipboardGroups.assign(groups(), id, null))
    }

    fun delete(id: String) = synchronized(LOCK) {
        val items = read()
        items.firstOrNull { it.id == id }?.image?.let { File(dir, it).delete() }
        write(items.filter { it.id != id })
    }

    /** ピン留めしていないものをすべて消す */
    fun clearRecent() = synchronized(LOCK) {
        val items = read()
        items.filter { !it.pinned }.forEach { i -> i.image?.let { File(dir, it).delete() } }
        write(items.filter { it.pinned })
    }

    /** 期限を過ぎた（ピン留めしていない）ものを消し、残りを返す */
    private fun removeExpired(): List<Item> {
        val items = read()
        val expiry = expiryMillis()
        if (expiry <= 0) return items
        val limit = System.currentTimeMillis() - expiry
        val old = items.filter { !it.pinned && it.time < limit }
        if (old.isEmpty()) return items
        old.forEach { i -> i.image?.let { File(dir, it).delete() } }
        val kept = items - old.toSet()
        write(kept)
        return kept
    }

    /** パッケージ名 → アプリの名前（開くたびに引き直さない） */
    private val appLabels = HashMap<String, String?>()

    fun appLabel(packageName: String): String? = appLabels.getOrPut(packageName) {
        val pm = context.packageManager
        runCatching { pm.getApplicationLabel(pm.getApplicationInfo(packageName, 0)).toString() }.getOrNull()
    }

    fun imageFile(item: Item): File? = item.image?.let { File(dir, it) }

    /** 画像をほかのアプリに渡すための URI（[ClipboardImageProvider]） */
    fun imageUri(item: Item): Uri? = item.image?.let { Uri.parse("content://${ClipboardImageProvider.authority(context)}/$it") }

    /**
     * いまのコピーを履歴に足す（コピーされたときに呼ぶ）。機密の印のあるもの・画像を読めないものは足さない
     */
    fun capture(cm: ClipboardManager, source: String? = null) {
        capture(runCatching { cm.primaryClip }.getOrNull() ?: return, source)
    }

    fun capture(clip: ClipData, source: String? = null) {
        val desc = clip.description
        if (isSensitive(desc)) return
        if (clip.itemCount == 0) return
        val item = clip.getItemAt(0)
        val uri = item.uri
        if (uri != null) {
            val mime = runCatching { context.contentResolver.getType(uri) }.getOrNull() ?: desc.getMimeType(0)
            if (mime != null && mime.startsWith("image/")) {
                addImage(uri, source)
                return
            }
        }
        val text = item.text?.toString() ?: runCatching { item.coerceToText(context)?.toString() }.getOrNull()
        if (text != null) addText(text, source)
        synchronized(LOCK) { removeExpired() }
    }

    private fun trim(items: List<Item>): List<Item> {
        val recent = items.filter { !it.pinned }.sortedByDescending { it.time }
        val drop = recent.drop(MAX_RECENT)
        drop.forEach { i -> i.image?.let { File(dir, it).delete() } }
        val dropIds = drop.map { it.id }.toSet()
        return items.filter { it.id !in dropIds }
    }

    private fun newId() = System.currentTimeMillis().toString(36) + (0..999).random().toString(36)

    private fun read(): List<Item> {
        if (!index.exists()) return emptyList()
        return runCatching {
            val arr = JSONArray(index.readText())
            (0 until arr.length()).map { i ->
                val o = arr.getJSONObject(i)
                Item(
                    o.getString("id"), o.optString("text").takeIf { o.has("text") }, o.optString("image").takeIf { o.has("image") },
                    o.optString("mime").takeIf { o.has("mime") }, o.optBoolean("pinned"), o.optLong("time"),
                    o.optString("source").takeIf { o.has("source") },
                )
            }
        }.getOrDefault(emptyList())
    }

    private fun readGroups(): List<ClipGroup> {
        if (!groupFile.exists()) return emptyList()
        return runCatching {
            val arr = JSONObject(groupFile.readText()).getJSONArray("groups")
            (0 until arr.length()).map { i ->
                val o = arr.getJSONObject(i)
                val items = o.getJSONArray("items")
                ClipGroup(o.getString("id"), o.getString("name"), (0 until items.length()).map { items.getString(it) })
            }
        }.getOrDefault(emptyList())
    }

    private fun writeGroups(groups: List<ClipGroup>) {
        val arr = JSONArray()
        for (g in groups) arr.put(JSONObject().put("id", g.id).put("name", g.name).put("items", JSONArray(g.items)))
        val tmp = File(dir, "groups.json.tmp")
        tmp.writeText(JSONObject().put("version", 1).put("groups", arr).toString())
        tmp.renameTo(groupFile)
    }

    private fun write(items: List<Item>) {
        val arr = JSONArray()
        for (i in items) {
            arr.put(JSONObject().apply {
                put("id", i.id)
                i.text?.let { put("text", it) }
                i.image?.let { put("image", it) }
                i.mime?.let { put("mime", it) }
                put("pinned", i.pinned)
                put("time", i.time)
                i.source?.let { put("source", it) }
            })
        }
        val tmp = File(dir, "index.json.tmp")
        tmp.writeText(arr.toString())
        tmp.renameTo(index)
    }

    companion object {
        const val MAX_RECENT = 30
        const val MAX_IMAGE_BYTES = 20 * 1024 * 1024
        /** IME と編集の画面で同じファイルを読み書きするための鍵（同じプロセスで動く） */
        private val LOCK = Any()

        /** そのまま保存する画像の形式（ほかは JPEG か PNG に直す） */
        private val KEPT_TYPES = setOf("image/png", "image/jpeg", "image/gif", "image/webp")

        /**
         * [uri] の画像を読む。受けるのは content: の URI だけで、自分の中のファイル（file:）や自分の入口は読まない
         * （ほかのアプリが共有でアプリの中のファイルを指すことがあるため）。[MAX_IMAGE_BYTES] より大きいものは読まない
         */
        fun readImage(context: Context, uri: Uri): Pair<ByteArray, String>? = runCatching {
            if (uri.scheme != "content" || uri.authority?.startsWith(context.packageName) == true) return null
            val bytes = context.contentResolver.openInputStream(uri)?.use { it.readUpTo(MAX_IMAGE_BYTES) } ?: return null
            val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
            val mime = bounds.outMimeType
            if (mime in KEPT_TYPES) return bytes to mime!!
            val bitmap = ImageDecoder.decodeBitmap(ImageDecoder.createSource(java.nio.ByteBuffer.wrap(bytes))) { decoder, info, _ ->
                decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
                // 直すときに大きくなりすぎないよう、長い辺は 4096 まで
                val long = maxOf(info.size.width, info.size.height)
                if (long > 4096) decoder.setTargetSize(info.size.width * 4096 / long, info.size.height * 4096 / long)
            }
            val out = java.io.ByteArrayOutputStream()
            val alpha = bitmap.hasAlpha()
            bitmap.compress(if (alpha) Bitmap.CompressFormat.PNG else Bitmap.CompressFormat.JPEG, 95, out)
            out.toByteArray() to if (alpha) "image/png" else "image/jpeg"
        }.getOrNull()

        /** 終わりまで読む。[limit] バイトに届いたら null */
        private fun java.io.InputStream.readUpTo(limit: Int): ByteArray? {
            val out = java.io.ByteArrayOutputStream()
            val buffer = ByteArray(64 * 1024)
            while (true) {
                val n = read(buffer)
                if (n < 0) return out.toByteArray()
                out.write(buffer, 0, n)
                if (out.size() >= limit) return null
            }
        }

        /**
         * 「機密」の印の名前（`ClipDescription.EXTRA_IS_SENSITIVE` の中身）。定数は Android 13 からだが、
         * それより古い端末でも、パスワード管理アプリなどはこの名前で印を付けるので、版を問わず見る
         */
        private const val EXTRA_SENSITIVE = "android.content.extra.IS_SENSITIVE"

        fun isSensitive(description: ClipDescription): Boolean = description.extras?.getBoolean(EXTRA_SENSITIVE) == true
    }
}

/**
 * クリップボードの履歴の画像を、貼り付け先のアプリに読ませるための入口（読むだけ。IME が貼り付けるときに権限を渡す）
 */
class ClipboardImageProvider : ContentProvider() {
    override fun onCreate() = true

    private fun file(uri: Uri): File? {
        val name = uri.lastPathSegment ?: return null
        if (name.contains('/') || name.startsWith(".")) return null
        return File(File(context!!.filesDir, "clipboard"), name).takeIf { it.exists() }
    }

    override fun getType(uri: Uri): String? = when (uri.lastPathSegment?.substringAfterLast('.')) {
        "png" -> "image/png"
        "gif" -> "image/gif"
        "webp" -> "image/webp"
        "jpg" -> "image/jpeg"
        else -> null
    }

    override fun openFile(uri: Uri, mode: String): ParcelFileDescriptor? {
        val f = file(uri) ?: return null
        return ParcelFileDescriptor.open(f, ParcelFileDescriptor.MODE_READ_ONLY)
    }

    override fun query(uri: Uri, projection: Array<out String>?, selection: String?, selectionArgs: Array<out String>?, sortOrder: String?): Cursor? {
        val f = file(uri) ?: return null
        return android.database.MatrixCursor(arrayOf(android.provider.OpenableColumns.DISPLAY_NAME, android.provider.OpenableColumns.SIZE)).apply {
            addRow(arrayOf<Any>(f.name, f.length()))
        }
    }

    override fun insert(uri: Uri, values: ContentValues?): Uri? = null
    override fun delete(uri: Uri, selection: String?, selectionArgs: Array<out String>?) = 0
    override fun update(uri: Uri, values: ContentValues?, selection: String?, selectionArgs: Array<out String>?) = 0

    companion object {
        fun authority(context: Context) = "${context.packageName}.clipboard"
    }
}
