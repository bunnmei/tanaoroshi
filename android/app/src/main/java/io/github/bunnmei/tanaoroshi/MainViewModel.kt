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

sealed interface Screen {
    data object List : Screen
    /** from は戻る先（保管場所の画面から開いたときはそこへ戻る） */
    data class Detail(val id: Long, val from: Screen = List) : Screen
    /** 保管場所のラベルから開く：その場所のパーツ */
    data class Location(val name: String) : Screen
    data object Scan : Screen
    data object Settings : Screen
}

class MainViewModel(app: Application) : AndroidViewModel(app) {
    private val prefs = app.getSharedPreferences("tanaoroshi", Context.MODE_PRIVATE)

    /** PC のアドレス（例 http://192.168.0.10:8080）。空なら未設定 */
    var base by mutableStateOf(prefs.getString("base", "") ?: "")
        private set
    var screen by mutableStateOf<Screen>(if (base.isEmpty()) Screen.Settings else Screen.List)
        private set

    var query by mutableStateOf("")
        private set
    var parts by mutableStateOf<kotlin.collections.List<Part>>(emptyList())
        private set
    var loading by mutableStateOf(false)
        private set
    /** つながらないなど、画面に出し続けるエラー */
    var error by mutableStateOf<String?>(null)
        private set

    var part by mutableStateOf<Part?>(null)
        private set
    var logs by mutableStateOf<kotlin.collections.List<StockLog>>(emptyList())
        private set
    var busy by mutableStateOf(false)
        private set

    var categories by mutableStateOf<Map<String, String>>(emptyMap())
        private set

    /** 保管場所の一覧（場所を変えるダイアログ用） */
    var locations by mutableStateOf<kotlin.collections.List<Location>>(emptyList())
        private set

    /** 保管場所の画面のパーツ */
    var locationParts by mutableStateOf<kotlin.collections.List<Part>>(emptyList())
        private set

    /** LAN の PC につなぐ許可（Android 17 以降） */
    var lanAllowed by mutableStateOf(true)
    var requestLan: () -> Unit = {}

    /** 下に一瞬出すお知らせ */
    var message by mutableStateOf<String?>(null)

    /** 読んだパーツを PC の画面にも出す（設定で切り替え） */
    var showOnPc by mutableStateOf(prefs.getBoolean("showOnPc", true))
        private set

    /** いまつながっている先（"USB" か PC のアドレス。まだなら空） */
    var via by mutableStateOf("")
        private set

    fun updateShowOnPc(on: Boolean) {
        showOnPc = on
        prefs.edit().putBoolean("showOnPc", on).apply()
    }

    /** USB（adb reverse の 127.0.0.1）→ 設定した PC の順に試す */
    private fun api() = Api(Links.candidates(base))

    private fun noteVia(a: Api) {
        via = if (Links.isUsb(a.used)) "USB" else a.used
    }
    private var searchJob: Job? = null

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

    fun updateQuery(q: String) {
        query = q
        searchJob?.cancel()
        searchJob = viewModelScope.launch {
            delay(250)
            refreshList()
        }
    }

    fun refreshList() {
        if (base.isEmpty()) return
        viewModelScope.launch {
            loading = true
            try {
                val a = api()
                if (categories.isEmpty()) categories = a.info().associate { it.code to it.name }
                parts = a.list(query)
                noteVia(a)
                error = null
            } catch (e: ApiException) {
                error = e.message
            } finally {
                loading = false
            }
        }
    }

    private fun openLocation(name: String, keep: Boolean = false) {
        if (!keep) locationParts = emptyList()
        viewModelScope.launch {
            loading = true
            try {
                if (categories.isEmpty()) categories = api().info().associate { it.code to it.name }
                // 検索は場所にも部分一致するので、名前が完全に同じものだけ残す
                locationParts = api().list(name).filter { it.location == name }
                error = null
            } catch (e: ApiException) {
                error = e.message
            } finally {
                loading = false
            }
        }
    }

    private fun openPart(id: Long, keep: Boolean = false) {
        if (!keep || part?.id != id) {
            part = null
            logs = emptyList()
        }
        viewModelScope.launch {
            loading = true
            try {
                val a = api()
                val (p, l) = a.get(id)
                noteVia(a)
                part = p
                logs = l
                error = null
            } catch (e: ApiException) {
                error = e.message
            } finally {
                loading = false
            }
        }
    }

    fun adjust(delta: Long, reason: String = "") {
        val p = part ?: return
        if (busy) return
        viewModelScope.launch {
            busy = true
            try {
                part = api().adjust(p.id, delta, reason)
                logs = api().get(p.id).second
                message = "#${p.id} を ${if (delta > 0) "+" else ""}$delta → ${part?.qty}"
            } catch (e: ApiException) {
                message = e.message
            } finally {
                busy = false
            }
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
        viewModelScope.launch {
            busy = true
            try {
                part = api().setLocation(p.id, name.trim())
                message = "#${p.id} の場所 → ${part?.location?.ifEmpty { "なし" }}"
            } catch (e: ApiException) {
                message = e.message
            } finally {
                busy = false
            }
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

    private fun saveBase(b: String) {
        base = b
        prefs.edit().putString("base", b).apply()
        categories = emptyMap()
    }

    /** 設定画面：USB でつなぐ（PC が adb reverse をかけている前提）。ポートは今の設定のまま */
    fun connectUsb() {
        val b = Links.usbBase(base.ifEmpty { "http://127.0.0.1:8080" })
        viewModelScope.launch {
            busy = true
            try {
                val cats = Api(b).info()
                saveBase(b)
                categories = cats.associate { it.code to it.name }
                via = "USB"
                message = "USB で PC につながりました"
                go(Screen.List)
            } catch (e: ApiException) {
                message = "USB で PC につながりません。USB デバッグを有効にしてケーブルでつなぎ、PC のヘッダーに「USB: 機種名」が出ているか確かめてください。"
            } finally {
                busy = false
            }
        }
    }

    /** 設定画面：PC のアドレスを確かめて保存する */
    fun connect(input: String) {
        val b = Links.normalizeBase(input) ?: run {
            message = "アドレスを読めません（例 192.168.0.10:8080）"
            return
        }
        viewModelScope.launch {
            busy = true
            try {
                val cats = Api(b).info()
                saveBase(b)
                categories = cats.associate { it.code to it.name }
                message = "$b につながりました"
                go(Screen.List)
            } catch (e: ApiException) {
                message = e.message
            } finally {
                busy = false
            }
        }
    }
}
