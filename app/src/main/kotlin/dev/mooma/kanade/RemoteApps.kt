package dev.mooma.kanade

/**
 * 別の機械を操作するアプリ（ゲームのストリーミング・リモートデスクトップ・VNC）。ここでは、クリップボードを開くキー
 * （既定は Ctrl+Shift+V）を Kanade が取らずに、そのままアプリ（相手の機械）へ渡す。一覧は設定で足し引きできる
 */
object RemoteApps {
    val DEFAULT_PACKAGES = setOf(
        "com.limelight", // Moonlight
        "com.limelight.noir", // Artemis（Moonlight の派生）
        "com.valvesoftware.steamlink",
        "tv.parsec.client",
        "com.microsoft.rdc.androidx", // Windows App（Microsoft リモート デスクトップ）
        "com.google.chromeremotedesktop",
        "com.realvnc.viewer.android",
        "com.gaurav.avnc",
        "com.iiordanov.bVNC",
        "com.iiordanov.freebVNC",
        "com.iiordanov.aRDP",
        "com.iiordanov.freeaRDP",
        "com.freerdp.afreerdp",
        "com.teamviewer.teamviewer.market.mobile",
        "com.anydesk.anydeskandroid",
        "com.carriez.flutter_hbb", // RustDesk
        "com.splashtop.remote.pad.v2",
    )

    /**
     * 今キーを受けるアプリが [remote] に入っているか。[bound]（入力の接続先の UID のパッケージ）が分かればそれで決める。
     * [editor]（入力欄の情報のパッケージ）は、入力欄を持たないアプリに移ったとき前のアプリのまま残ることがあるので、
     * [bound] が分からないときだけ見る
     */
    fun contains(remote: Set<String>, bound: List<String>, editor: String?): Boolean =
        if (bound.isNotEmpty()) bound.any { it in remote } else editor != null && editor in remote
}
