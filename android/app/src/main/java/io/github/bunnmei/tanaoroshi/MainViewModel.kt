package io.github.bunnmei.tanaoroshi

import android.app.Application
import android.content.Context
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

// Screen は Screen.kt

class MainViewModel(app: Application) : AndroidViewModel(app) {
    private val prefs = app.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)

    // ---------- 状態（画面が読む） ----------

    /** PC のアドレス（例 http://192.168.0.10:8080）。空なら未設定 */
    var base by mutableStateOf(prefs.getString(KEY_BASE, "") ?: "")
        private set
    var screen by mutableStateOf<Screen>(if (base.isEmpty()) Screen.Settings else Screen.List)
        private set

    var query by mutableStateOf("")
        private set
    var parts by mutableStateOf<List<Part>>(emptyList())
        private set
    /** 読み込み中（一覧・詳細・場所の画面を開くとき） */
    var loading by mutableStateOf(false)
        private set
    /** つながらないなど、画面に出し続けるエラー */
    var error by mutableStateOf<String?>(null)
        private set

    var part by mutableStateOf<Part?>(null)
        private set
    var logs by mutableStateOf<List<StockLog>>(emptyList())
        private set
    /** 操作中（在庫 ±・場所の変更・接続）。二重に押されないように */
    var busy by mutableStateOf(false)
        private set

    /** 分類コード → 名前 */
    var categories by mutableStateOf<Map<String, String>>(emptyMap())
        private set

    /** 保管場所の一覧（場所を変えるダイアログ用） */
    var locations by mutableStateOf<List<Location>>(emptyList())
        private set

    /** 保管場所の画面のパーツ */
    var locationParts by mutableStateOf<List<Part>>(emptyList())
        private set

    /** LAN の PC につなぐ許可（Android 17 以降） */
    var lanAllowed by mutableStateOf(true)
    var requestLan: () -> Unit = {}

    /** 下に一瞬出すお知らせ */
    var message by mutableStateOf<String?>(null)

    /** 読んだパーツを PC の画面にも出す（設定で切り替え） */
    var showOnPc by mutableStateOf(prefs.getBoolean(KEY_SHOW_ON_PC, true))
        private set

    /** いまつながっている先（"USB" か PC のアドレス。まだなら空） */
    var via by mutableStateOf("")
        private set

    private var searchJob: Job? = null

    // ---------- 画面の移動 ----------

    fun go(s: Screen) {
        screen = s
        when (s) {
            is Screen.List -> refreshList()
            is Screen.Detail -> openPart(s.id)
            is Screen.Location -> openLocation(s.name)
            else -> {}
        }
    }

    /** 戻る。true なら画面の中で戻れた */
    fun back(): Boolean = when (val s = screen) {
        is Screen.List -> false
        is Screen.Settings -> if (base.isEmpty()) false else { go(Screen.List); true }
        is Screen.Detail -> { go(s.from); true }
        else -> { go(Screen.List); true }
    }

    /** 画面に戻ってきたとき（PC で変わっているかもしれない） */
    fun onResume() {
        when (val s = screen) {
            is Screen.List -> refreshList()
            is Screen.Detail -> openPart(s.id, keep = true)
            is Screen.Location -> openLocation(s.name, keep = true)
            else -> {}
        }
    }

    // ---------- 読み込み ----------

    fun updateQuery(q: String) {
        query = q
        searchJob?.cancel()
        searchJob = viewModelScope.launch {
            delay(SEARCH_DEBOUNCE_MS)
            refreshList()
        }
    }

    fun refreshList() {
        if (base.isEmpty()) return
        load {
            val a = api()
            ensureCategories(a)
            parts = a.list(query)
            noteVia(a)
        }
    }

    private fun openLocation(name: String, keep: Boolean = false) {
        if (!keep) locationParts = emptyList()
        load {
            val a = api()
            ensureCategories(a)
            // 検索は場所にも部分一致するので、名前が完全に同じものだけ残す
            locationParts = a.list(name).filter { it.location == name }
        }
    }

    private fun openPart(id: Long, keep: Boolean = false) {
        if (!keep || part?.id != id) {
            part = null
            logs = emptyList()
        }
        load {
            val a = api()
            val (p, l) = a.get(id)
            noteVia(a)
            part = p
            logs = l
        }
    }

    // ---------- 操作 ----------

    fun adjust(delta: Long, reason: String = "") {
        val p = part ?: return
        if (busy) return
        act {
            val a = api()
            part = a.adjust(p.id, delta, reason)
            logs = a.get(p.id).second
            message = "#${p.id} を ${if (delta > 0) "+" else ""}$delta → ${part?.qty}"
        }
    }

    /** 場所を変えるダイアログを開くとき：PC の一覧を読む */
    fun loadLocations() {
        viewModelScope.launch {
            try {
                locations = api().locations()
            } catch (e: ApiException) {
                message = e.message
            }
        }
    }

    /** いま開いているパーツの場所を変える */
    fun setLocation(name: String) {
        val p = part ?: return
        if (busy) return
        act {
            part = api().setLocation(p.id, name.trim())
            message = "#${p.id} の場所 → ${part?.location?.ifEmpty { "なし" }}"
        }
    }

    /** PC の画面にこのパーツの詳細を出す。quiet なら失敗しても知らせない（読んだときの自動の分） */
    fun showOnPc(id: Long, quiet: Boolean = false) {
        if (base.isEmpty()) return
        viewModelScope.launch {
            try {
                api().show(id)
                if (!quiet) message = "PC に #$id を表示しました"
            } catch (e: ApiException) {
                // 自動の分は詳細画面の読み込みのほうでエラーが出るので黙る
                if (!quiet) message = e.message
            }
        }
    }

    /** QR を読んだ。パーツか保管場所のラベルなら true */
    fun onScanned(text: String): Boolean {
        val next: Screen = Links.partId(text)?.let { Screen.Detail(it) }
            ?: Links.locationName(text)?.let { Screen.Location(it) }
            ?: run {
                message = "Tanaoroshi のラベルではありません: ${text.take(40)}"
                return false
            }
        // まだ PC が決まっていなければ、ラベルの URL の PC を使う
        if (base.isEmpty()) Links.baseFromQr(text)?.let { saveBase(it) }
        go(next)
        if (showOnPc && next is Screen.Detail) showOnPc(next.id, quiet = true)
        return true
    }

    // ---------- 設定 ----------

    fun updateShowOnPc(on: Boolean) {
        showOnPc = on
        prefs.edit().putBoolean(KEY_SHOW_ON_PC, on).apply()
    }

    /** 設定画面：USB でつなぐ（PC が adb reverse をかけている前提）。ポートは今の設定のまま */
    fun connectUsb() {
        val b = Links.usbBase(base.ifEmpty { DEFAULT_USB_BASE })
        connectTo(
            b,
            successMessage = "USB で PC につながりました",
            failMessage = "USB で PC につながりません。USB デバッグを有効にしてケーブルでつなぎ、PC のヘッダーに「USB: 機種名」が出ているか確かめてください。",
            viaUsb = true,
        )
    }

    /** 設定画面：PC のアドレスを確かめて保存する */
    fun connect(input: String) {
        val b = Links.normalizeBase(input) ?: run {
            message = "アドレスを読めません（例 192.168.0.10:8080）"
            return
        }
        connectTo(b, successMessage = "$b につながりました")
    }

    // ---------- 内部 ----------

    /** USB（adb reverse の 127.0.0.1）→ 設定した PC の順に試す */
    private fun api() = Api(Links.candidates(base))

    private fun noteVia(a: Api) {
        via = if (Links.isUsb(a.used)) "USB" else a.used
    }

    /** 分類の名前をまだ読んでいなければ読む */
    private suspend fun ensureCategories(a: Api) {
        if (categories.isEmpty()) categories = a.info().toNameMap()
    }

    private fun saveBase(b: String) {
        base = b
        prefs.edit().putString(KEY_BASE, b).apply()
        categories = emptyMap()
    }

    /** b に試しにつないで、つながったら保存して一覧へ。failMessage が null なら API のエラーをそのまま出す */
    private fun connectTo(b: String, successMessage: String, failMessage: String? = null, viaUsb: Boolean = false) {
        act(failMessage) {
            val cats = Api(b).info()
            saveBase(b)
            categories = cats.toNameMap()
            if (viaUsb) via = "USB"
            message = successMessage
            go(Screen.List)
        }
    }

    /** 画面を開くときの読み込み：loading を立て、失敗は error に出し続ける。成功したら error を消す */
    private fun load(block: suspend () -> Unit) {
        viewModelScope.launch {
            loading = true
            try {
                block()
                error = null
            } catch (e: ApiException) {
                error = e.message
            } finally {
                loading = false
            }
        }
    }

    /** ボタンの操作：busy を立て、失敗は message で一瞬知らせる（failMessage があればそれを） */
    private fun act(failMessage: String? = null, block: suspend () -> Unit) {
        viewModelScope.launch {
            busy = true
            try {
                block()
            } catch (e: ApiException) {
                message = failMessage ?: e.message
            } finally {
                busy = false
            }
        }
    }

    private fun List<Category>.toNameMap(): Map<String, String> = associate { it.code to it.name }

    private companion object {
        const val PREFS_NAME = "tanaoroshi"
        const val KEY_BASE = "base"
        const val KEY_SHOW_ON_PC = "showOnPc"
        const val DEFAULT_USB_BASE = "http://127.0.0.1:8080"
        const val SEARCH_DEBOUNCE_MS = 250L
    }
}
