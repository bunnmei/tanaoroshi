package io.github.bunnmei.tanaoroshi

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.net.URLEncoder

class ApiException(message: String) : Exception(message)

/**
 * PC の Tanaoroshi（core/web）の API。PC のアプリが起動しているときだけ使える。
 * bases は試す順。USB（adb reverse の 127.0.0.1）を先に、つながらなければ Wi-Fi の PC へ。
 * USB が無いと 127.0.0.1 はすぐ断られるので、Wi-Fi だけのときも遅くならない。
 */
class Api(private val bases: List<String>) {
    constructor(base: String) : this(listOf(base))

    /** 最後につながった先（画面の表示用） */
    var used: String = bases.first()
        private set

    private class Offline(e: IOException) : Exception(e)

    private suspend fun call(method: String, path: String, body: String? = null): String = withContext(Dispatchers.IO) {
        // 在庫の ± は、届いたかわからないまま別の先へ送り直すと二重になるので、つなぐ前の失敗だけ次へ
        val retryAny = method == "GET" || path.endsWith("/show")
        var last: IOException? = null
        for (base in bases) {
            try {
                return@withContext callOne(base, method, path, body, retryAny).also { used = base }
            } catch (e: Offline) {
                last = e.cause as IOException
            }
        }
        throw ApiException(offline(last))
    }

    private fun callOne(base: String, method: String, path: String, body: String?, retryAny: Boolean): String {
        val c = try {
            (URL(base + path).openConnection() as HttpURLConnection).apply {
                requestMethod = method
                // 127.0.0.1 は USB が無ければすぐ断られる。PC 側の adb reverse だけ残っているときのために短めに
                connectTimeout = if (Links.isUsb(base)) 1500 else 3000
                readTimeout = 8000
                setRequestProperty("Accept", "application/json")
                if (body != null) {
                    doOutput = true
                    setRequestProperty("Content-Type", "application/json")
                }
                connect()
            }
        } catch (e: IOException) {
            throw Offline(e)
        }
        try {
            if (body != null) c.outputStream.use { it.write(body.toByteArray()) }
            val code = c.responseCode
            val text = (if (code < 400) c.inputStream else c.errorStream)?.bufferedReader()?.use { it.readText() } ?: ""
            if (code >= 400) throw ApiException(Parse.error(text) ?: "PC がエラーを返しました（$code）")
            return text
        } catch (e: IOException) {
            if (retryAny) throw Offline(e)
            throw ApiException(offline(e))
        } finally {
            c.disconnect()
        }
    }

    private fun offline(e: IOException?): String {
        val where = bases.joinToString(" / ") { if (Links.isUsb(it)) "USB" else it }
        return "PC（$where）につながりません。PC で Tanaoroshi が起動しているか、USB でつないでいるか同じ Wi-Fi か確かめてください。" +
            (e?.let { "（${it.javaClass.simpleName}）" } ?: "")
    }

    suspend fun info(): List<Category> =
        Parse.info(call("GET", "/api/info")) ?: throw ApiException("$used は Tanaoroshi のサーバではないようです")

    suspend fun list(q: String): List<Part> = Parse.parts(call("GET", "/api/parts?q=" + URLEncoder.encode(q, "UTF-8")))

    suspend fun get(id: Long): Pair<Part, List<StockLog>> = Parse.detail(call("GET", "/api/parts/$id"))

    suspend fun adjust(id: Long, delta: Long, reason: String = ""): Part {
        val body = JSONObject().put("delta", delta).put("reason", reason).toString()
        return Parse.part(JSONObject(call("POST", "/api/parts/$id/adjust", body)))
    }

    /** 保管場所の一覧（古い PC のアプリには無い） */
    suspend fun locations(): List<Location> = Parse.locations(call("GET", "/api/locations"))

    /** 場所だけ変える。一覧にない名前は PC の一覧にも足される。空なら「場所なし」 */
    suspend fun setLocation(id: Long, location: String): Part {
        val body = JSONObject().put("location", location).toString()
        return Parse.part(JSONObject(call("POST", "/api/parts/$id/location", body)))
    }

    /** PC の画面にこのパーツの詳細を出す（古い PC のアプリには無い） */
    suspend fun show(id: Long) {
        call("POST", "/api/parts/$id/show", "{}")
    }
}
