# Windows 版のフリーズ調査（2026-11-25〜）

症状（本人の報告）: 時々、文字入力もほかのキー操作も全部効かなくなり、タスクトレイの IME を右クリックしてもメニューが出ない。再現手順は不明。本人の実機のログ・ダンプはまだ無い。
対象は現行の Kotlin/JVM エンジンと、デスクトップのソケット方式（Rust 書き直しの議論とは別）。**原因は未確定**。直すのは確かになってから。

## 構成のおさらい（読んで分かったこと）

- メニューは DLL の `LangBarButton::ShowMenu`（`TrackPopupMenuEx`）が、**キー入力と同じアプリの入力スレッド**で出す。エンジン（JVM）はメニューを出さない。だから「全キーが効かない」と「トレイのメニューが出ない」が同時なら、まず疑うのは手前のアプリの入力スレッドが止まっていること（DLL の中で待っているか、アプリ自体が止まっているか）。explorer.exe や SearchHost にも DLL は読み込まれている（to-fu で確認）。
- DLL → エンジンのキー要求（`TextService::ProcessKey` → `EngineClient::Request`）は UI スレッドで同期して待つ。上限は 300ms（`kTimeoutMs`）。切れたら接続を閉じてキーを素通しにし、再接続は 1 秒に 1 回まで（`EnsureConnected`）。キーの押下・離しごとに `OnTestKey*`/`OnKey*` が呼ばれる。
- エンジンは DLL からの行をほぼ全部、1 つの `EngineHost.lock` の中で処理する（`EngineHost.onLine`）。VoiceSession・DesktopApp も同じ lock を使う。**lock の中で止まる処理があれば、全アプリの DLL が 300ms ずつ待たされる**（疑い。下）。

## 実測で外れたこと（to-fu、Windows 11）

AF_UNIX（Winsock）単体の実測。`EngineClient` の通信部分は、少なくとも次の点で無限には待たない。

| 調べたこと | 結果 |
|---|---|
| 別スレッドが `recv` 待ちのソケットを `shutdown`+`closesocket`（`Close()` と同じ手順） | `recv` が 10004 で即戻る（`reader_.join()` は固まらない） |
| listen の待ち行列が満杯（accept しない）のときの `connect` | 即 10055 で失敗（ブロックしない） |
| 相手が読まないときの `send`（`SO_SNDTIMEO` 100ms） | 64KB 送った所で 10060 になり 93ms で戻る |
| Audiosrv を止めて JavaSound のマイクを開く | 0.4 秒で例外（`No line matching…`）。ハングしない（スリープ復帰・Bluetooth・排他使用は未確認） |

イベントログ（過去 30 日）: Kanade 由来と分かるクラッシュ・ハングは無い。explorer.exe の Hang/Crash が数回あるが（Xaml 系）、Kanade との関係は不明。
エンジン（to-fu で 3 日動いている javaw、-Xmx512m）は応答が速く、hello の返事は 0ms、thread は全部待機。いまは固まっていない。

## 疑い（証拠が弱いものも含む。未確認）

1. **エンジンの lock の中の、時間の上限が無い処理。** `VoiceSession.begin` → `DesktopVoice.start`（`AudioSystem.getTargetDataLine(..).open`・`l.start()`）は、`onLine("voice"/"key")` の `synchronized(lock)` の中で呼ばれる。`stop()`/`close()` の `l.stop()`/`l.close()`/`join(500)` も同様。マイクの open/close が OS 側で止まると、エンジン全体が止まる。→ 各アプリの DLL は 1 秒に 1 回 300ms 待たされ、そのほかのキーは素通し（日本語入力が効かず、ローマ字が出る）。これだけでは「全部のキーが効かない」ほどにはならない。
2. `client.send`（blocking write）が `synchronized(lock)` の中（rerank の結果送信など）にある。読まない相手（凍結したアプリ）の送信バッファが埋まると、lock を持ったまま止まる。バッファが 64KB なので起きにくい。
3. 止まったエンジンに対し、1 秒ごとの再接続のたびにエンジン側に `client-N` スレッドが増え、lock が空いたあとで古い接続の行（`focus 1` など）を処理して状態を乱しうる。
4. DLL の UI スレッドの待ちは有限だが、`MaybeLaunchEngine` の `CreateProcess`（15 秒に 1 回）など、同期の呼び出しがいくつかある。

「全キー＋トレイが同時に死ぬ」を説明するには、手前のアプリ（または explorer）の入力スレッドが数秒〜以上止まる必要がある。上の疑いだけでは弱く、**本人の実機での採取が要る**。

## 原因調べ役（root-cause-investigator）の結果（2026-11-27）

**原因は特定できていない。** 読んだ結果と実測:

- DLL 側の待ちは上限がある（`EngineClient.cpp` 107〜115 行で 300ms・切れたら Close、51 行で 1 秒間は再接続しない、`TextService.cpp` 445〜447 行で素通し）。エンジンの lock が永久に止まっても、DLL は 1 秒あたり最大 300ms 引っかかるだけで、キーは素通しになる。**エンジン側の止まりだけでは「全キー＋トレイが効かない」を説明できない**（上の疑い 1・2 は主因から後退）。
- スレッド終了時のデッドロック（Deactivate → `reader_.join()`、loader lock）は to-fu で実測して否定（ThreadMgr を Activate して Kanade を有効にし、Deactivate せずにスレッドを終えても、Deactivate が msctf から呼ばれて普通に終わる）。
- イベントログ（60 日）に explorer・javaw の Hang は無い。to-fu の engine.log にも止まった跡は無い。
- エンジンの `SocketClient.send` は上限の無い blocking write で、lock の中から呼ばれている（`EngineHost.kt` 217・231・233・244・267・269・283・292・295・300・303・412・489・502・514 行）。読まない相手（UWP の一時停止中の SearchHost など。`active` は focus 0 でも替わらない）のバッファ（約 64KB）が満ちると lock を持ったまま止まる。ただし止まっても DLL は素通しにするので、主因ではないと見る。直すなら、送る列に積んで別スレッドが送る。

### 一番の候補（未確認）: `LangBarButton::ShowMenu` のモーダルループ

見えない 0x0 の窓に `SetForegroundWindow` し、`TrackPopupMenuEx(TPM_RETURNCMD)` のモーダルループに入る。メニューが見えない所・裏に出て閉じられなかった場合、そのスレッドのキー入力はメニューのループが取り、もう一度右クリックしてもメニューは 1 つしか出せない（`ERROR_POPUP_ALREADY_ACTIVE`）。2 つの症状を同時に説明できる。ただし Esc や外側のクリックで閉じるかもしれず、実際に起きるかは確かめていない（ssh からはクリックできない）。
直し案: `SetForegroundWindow` が失敗したらメニューを出さない／メニューに時間の上限を付ける・窓の外のクリックで閉じる。
別の候補: フォーカスのあるアプリのスレッドが Kanade 以外の理由で止まり、トレイの右クリックもそのスレッドの TIP に届くため出ない（トレイの右クリックがどのプロセス・スレッドに届くかは未確認）。

固まったときに確かめること: 前面のアプリ、Esc・外側のクリック・Ctrl+Alt+Del で戻るか、メニューを開いたまま別の窓へ移ったか。

## フリーズしたときの採取（本人の実機）

`windows/tools/freeze-capture.cmd`（中身は `freeze-capture.ps1`）をダブルクリックする。マウスだけで動かせる。

1. 先に一度、`freeze-capture.cmd -Arm` を実行する（コマンドプロンプトから）。DLL の記録（`%LOCALAPPDATA%\Kanade\tsf-log\<exe>-<pid>.log`）が有効になる。アプリを開き直すと効く。記録を止めるには、そのフォルダーを消す。
2. 固まったら、デスクトップのショートカットから `freeze-capture.cmd` を起動する。既定で 8 秒待つので、その間に**固まっているウィンドウをクリックして手前に出す**。
3. デスクトップに `kanade-freeze-<日時>`（と `.zip`）ができる。`report.txt` を見るか、zip を渡す。`-Dump` を付けると手前のアプリの全メモリのダンプも取る（大きい）。

`report.txt` に入るもの: 手前のウィンドウの応答（`IsHungAppWindow`・`WM_NULL` の応答時間）、タスクバー（explorer）の応答、応答しないウィンドウの一覧、エンジンの CPU・メモリ・スレッド状態、**エンジンのソケットに hello を送って返事までの時間（lock が取れるかの判定）**、エンジンのスレッドダンプ（jcmd があれば）、手前のアプリの Kanade の DLL・スレッド状態、メモリ・CPU・ディスク、直近 6 時間のスリープ復帰・画面ロック/RDP・アプリの Hang/Crash イベント、エンジンの記録と DLL の記録。

読み方:

- 手前のアプリが `NOT_RESPONDING`／`wm_null_ping_ms=-1`、explorer は応答する → 手前のアプリの入力スレッドが止まっている（DLL の中か、アプリ自体か）。`-Dump` のダンプで UI スレッドのスタックを見る。
- explorer も応答しない → explorer に読み込まれた DLL 側か、別の原因。
- 全部応答するのに `probe=… NO_REPLY` → エンジンの lock が取れない。thread dump の `waiting to lock`／`locked` で持ち主を見る。
- すべて応答する → Kanade 以外の可能性（`system` 欄のメモリ・イベントを見る）。

制限: 製品版のランタイム（`C:\Program Files\Kanade\runtime`）は jlink で作ってあり `jcmd`/`jstack` が無い。JDK（Android Studio の JBR など）が見つかれば、そちらの `jcmd` で attach して取る。見つからなければ thread dump は取れない（エンジンに自分でダンプを出す仕組みを足す案は下）。

## 次にやること

- 本人の実機で `-Arm` してから、固まったときに採取（上）。
- エンジンに、lock を一定時間（例 2 秒）持ち続けたスレッドを検知して、全スレッドのスタックを `engine.log` に書く見張りを足す案（診断だけ。入れるなら版が変わる。本人に確認）。

## 2026-11-29 20:15 本人の PC（to-fu）で固まっている最中の採取

ssh では前面ウィンドウが取れないので、ログオン中のセッションでスケジュールタスク（Interactive）から `freeze-capture.ps1 -Dump` を動かした（再起動・終了・IME 切り替えはしていない）。結果:

- 前面は explorer（`Downloads - File Explorer`、pid 27260、kanade_tsf を読み込み）。`IsHungAppWindow=False`、`WM_NULL` は 0ms で応答。タスクバー（`Shell_TrayWnd`）も 0ms で応答。
- エンジン（javaw、11/27 23:06 起動）は健全: hello の返事 0〜1ms（lock は取れる）、CPU 0、全スレッド待機、thread dump に lock の待ちなし。つまり**エンジンの lock 説は今回の固まりには当てはまらない**。
- 応答しないウィンドウは `SystemSettings`（UWP の Settings）のみ。ただし全スレッド `Wait/Suspended`・WS 4MB の一時停止で、kanade_tsf も未読み込み。正常な状態で、固まりではない。
- 結論: この時点では**どのプロセスも「応答しない」とは検出されなかった**。メッセージを回し続けているのにキーだけ効かない状態（ShowMenu のモーダルループがキーを取っている疑い）や、入力が TSF の途中で止まっている状態は、Hung 判定では見えない。explorer のダンプ（約 900MB、to-fu の `C:\Users\MoomA\kanade-freeze-it\`）の全スレッドのスタックを cdb で解析して `TrackPopupMenu`・`kanade_tsf` の有無を見る。

### 解析の結果（explorer のダンプ、cdb、81 スレッド）

- Kanade の DLL のフレームがあるのは 1 スレッドだけで、`ws2_32!recv` で待つ**読み取りのスレッド**（`EngineClient::ReadLoop`）。通常の姿。
- explorer のメインスレッドは `SHProcessMessagesUntilEventEx` で普通にメッセージを待っている。`TrackPopupMenu`・`ShowMenu` のフレームは無く、**ShowMenu のモーダルループには入っていない**。DLL の入力スレッド側のフレームも無い（ダンプ時点でキー処理の途中ではない）。
- explorer には Windhawk（`windhawk.dll`、グローバルフックの改造ツール）も注入されている。Kanade との関係は不明だが、explorer・各アプリに第三者の注入があることは記録しておく。
- エンジンの `client-N` スレッドは約 17 本が残っているが全部 `runnable`（読み待ち）で、古い接続が閉じずに残っている（DLL を読み込んだプロセスが生きている限り接続が残るので自然）。

### 結論（この時点）

固まっている最中の採取で、**Kanade の DLL・エンジンのどちらにも止まりを示す証拠は無かった**（応答しないウィンドウは正常な一時停止の Settings のみ）。固まりが採取の前に解けていたか、Hung 判定に出ない種類（アプリ側が入力を受けていない・別のアプリが前面・TSF 以前の層）の可能性がある。ShowMenu 説・エンジンの lock 説とも、この採取では支持も否定もされていない（lock 説は、いまのエンジンは健全なので否定的）。
次に必要な情報: 固まった瞬間に前面だったアプリ、Esc・外側のクリックで戻ったか、`-Arm` 後の DLL の記録（`%LOCALAPPDATA%\Kanade\tsf-log`）。

## 2026-11-30 調査終了

本人の見立てで、固まりの原因は**ワイヤレスキーボードの切断**（キーが届かなくなっていただけ）と分かったので、この調査は閉じる。上の採取で Kanade の DLL・エンジンのどちらにも止まりの証拠が無かったこととも合う。to-fu に置いたダンプ 2 つ（`C:\Users\MoomA\kanade-freeze-it\` の explorer など）は本人の指示で削除済み。採取の手順（`freeze-capture.ps1`）は、次に Kanade が原因らしい固まりが出たときのために残す。見張りを足す案は入れない。
