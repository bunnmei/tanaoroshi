package io.github.bunnmei.tanaoroshi

import org.json.JSONArray
import org.json.JSONObject

/** PC のアプリ（core/inventory の Part）と同じ形 */
data class Part(
    val id: Long,
    val name: String,
    val category: String,
    val value: String,
    val pkg: String,
    val location: String,
    val qty: Long,
    val minQty: Long,
    val datasheetUrl: String,
    val notes: String,
) {
    /** 最低数量を下回っている（最低数量 0 は「設定なし」） */
    val isLow: Boolean get() = minQty > 0 && qty < minQty
}

data class StockLog(
    val id: Long,
    val delta: Long,
    val qtyAfter: Long,
    val reason: String,
    val source: String,
    val at: String,
)

data class Category(val code: String, val name: String)

/** 保管場所（count はその場所のパーツの数） */
data class Location(val name: String, val count: Long)

object Parse {
    fun part(o: JSONObject) = Part(
        id = o.getLong("id"),
        name = o.optString("name"),
        category = o.optString("category"),
        value = o.optString("value"),
        pkg = o.optString("package"),
        location = o.optString("location"),
        qty = o.optLong("qty"),
        minQty = o.optLong("min_qty"),
        datasheetUrl = o.optString("datasheet_url"),
        notes = o.optString("notes"),
    )

    fun log(o: JSONObject) = StockLog(
        id = o.getLong("id"),
        delta = o.optLong("delta"),
        qtyAfter = o.optLong("qty_after"),
        reason = o.optString("reason"),
        source = o.optString("source"),
        at = o.optString("at"),
    )

    fun parts(s: String): List<Part> = JSONArray(s).let { a -> List(a.length()) { part(a.getJSONObject(it)) } }

    fun detail(s: String): Pair<Part, List<StockLog>> {
        val o = JSONObject(s)
        val logs = o.optJSONArray("logs") ?: JSONArray()
        return part(o.getJSONObject("part")) to List(logs.length()) { log(logs.getJSONObject(it)) }
    }

    /** /api/info。Tanaoroshi のサーバでなければ null */
    fun info(s: String): List<Category>? {
        val o = runCatching { JSONObject(s) }.getOrNull() ?: return null
        if (o.optString("app") != "tanaoroshi") return null
        val a = o.optJSONArray("categories") ?: JSONArray()
        return List(a.length()) { a.getJSONObject(it).let { c -> Category(c.getString("code"), c.getString("name")) } }
    }

    fun locations(s: String): List<Location> = JSONArray(s).let { a ->
        List(a.length()) { a.getJSONObject(it).let { o -> Location(o.getString("name"), o.optLong("count")) } }
    }

    /** サーバのエラー {"error": "..."} の中身 */
    fun error(s: String): String? = runCatching { JSONObject(s).optString("error") }.getOrNull()?.takeIf { it.isNotEmpty() }
}

object Links {
    private val PART_PATH = Regex("""/p/(\d+)/?$""", RegexOption.IGNORE_CASE)
    private val LOCATION_PATH = Regex("""/l/([^/?#]+)/?$""", RegexOption.IGNORE_CASE)

    /**
     * 保管場所のラベルの QR から場所の名前を取り出す。
     * QR は "HTTP://192.168.0.10:8080/L/%E7%AE%B1A-3" のように、英大文字・数字・-. 以外が %XX。
     */
    fun locationName(text: String): String? {
        val t = text.trim()
        if (!t.startsWith("http", ignoreCase = true)) return null
        val raw = LOCATION_PATH.find(t.substringBefore('?').substringBefore('#'))?.groupValues?.get(1) ?: return null
        // URLDecoder は + を空白にするが、PC は + も %2B にするので問題ない
        return runCatching { java.net.URLDecoder.decode(raw, "UTF-8") }.getOrNull()?.takeIf { it.isNotEmpty() }
    }

    /**
     * ラベルの QR からパーツの ID を取り出す。
     * QR は "HTTP://192.168.0.10:8080/P/12" のように大文字。PC の IP が変わっていても ID だけ使う。
     * 数字だけ（"12"）や "#12" も受け付ける。
     */
    fun partId(text: String): Long? {
        val t = text.trim()
        Regex("""^#?(\d+)$""").find(t)?.let { return it.groupValues[1].toLongOrNull() }
        return PART_PATH.find(t.substringBefore('?').substringBefore('#'))?.groupValues?.get(1)?.toLongOrNull()
    }

    /**
     * 入力された PC のアドレスを "http://host:port" にそろえる。
     * "192.168.0.10" → "http://192.168.0.10:8080"、パスは捨てる。読めなければ null。
     */
    fun normalizeBase(input: String): String? {
        // 日本語キーボードで入った全角（１９２．１６８…：８０８０）も読む
        var s = java.text.Normalizer.normalize(input, java.text.Normalizer.Form.NFKC).trim()
        if (s.isEmpty()) return null
        if (!Regex("^[a-zA-Z][a-zA-Z0-9+.-]*://").containsMatchIn(s)) s = "http://$s"
        val m = Regex("""^(https?)://([^/?#:]+)(?::(\d+))?""", RegexOption.IGNORE_CASE).find(s) ?: return null
        val scheme = m.groupValues[1].lowercase()
        val host = m.groupValues[2].lowercase()
        val port = m.groupValues[3].ifEmpty { "8080" }
        if (host.isEmpty() || port.toIntOrNull() !in 1..65535) return null
        return "$scheme://$host:$port"
    }

    /** USB（adb reverse）でつないだときの PC のアドレス。ポートは Wi-Fi の設定と同じ */
    fun usbBase(base: String): String {
        val port = Regex(""":(\d+)$""").find(base)?.groupValues?.get(1) ?: "8080"
        return "http://127.0.0.1:$port"
    }

    fun isUsb(base: String): Boolean = base.startsWith("http://127.0.0.1:") || base.startsWith("http://localhost:")

    /** 試す順：USB → 設定した PC（同じなら 1 つ） */
    fun candidates(base: String): List<String> = listOf(usbBase(base), base).distinct()

    /** ラベルの QR の URL から PC のアドレスを取り出す（パーツ・保管場所の URL でなければ null） */
    fun baseFromQr(text: String): String? {
        if (partId(text) == null && locationName(text) == null) return null
        if (!text.trim().startsWith("http", ignoreCase = true)) return null
        return normalizeBase(text)
    }
}
