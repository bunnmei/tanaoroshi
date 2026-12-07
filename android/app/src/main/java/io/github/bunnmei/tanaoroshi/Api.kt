package io.github.bunnmei.tanaoroshi

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.net.URLEncoder

class ApiException(message: String) : Exception(message)

/** PC の Tanaoroshi（core/web）の API。PC のアプリが起動しているときだけ使える */
class Api(private val base: String) {

    private suspend fun call(method: String, path: String, body: String? = null): String = withContext(Dispatchers.IO) {
        val c = try {
            (URL(base + path).openConnection() as HttpURLConnection).apply {
                requestMethod = method
                connectTimeout = 3000
                readTimeout = 8000
                setRequestProperty("Accept", "application/json")
                if (body != null) {
                    doOutput = true
                    setRequestProperty("Content-Type", "application/json")
                    outputStream.use { it.write(body.toByteArray()) }
                }
            }
        } catch (e: IOException) {
            throw ApiException(offline(e))
        }
        try {
            val code = c.responseCode
            val text = (if (code < 400) c.inputStream else c.errorStream)?.bufferedReader()?.use { it.readText() } ?: ""
            if (code >= 400) throw ApiException(Parse.error(text) ?: "PC がエラーを返しました（$code）")
            text
        } catch (e: IOException) {
            throw ApiException(offline(e))
        } finally {
            c.disconnect()
        }
    }

    private fun offline(e: IOException) =
        "PC（$base）につながりません。PC で Tanaoroshi が起動しているか、同じ Wi-Fi か確かめてください。（${e.javaClass.simpleName}）"

    suspend fun info(): List<Category> =
        Parse.info(call("GET", "/api/info")) ?: throw ApiException("$base は Tanaoroshi のサーバではないようです")

    suspend fun list(q: String): List<Part> = Parse.parts(call("GET", "/api/parts?q=" + URLEncoder.encode(q, "UTF-8")))

    suspend fun get(id: Long): Pair<Part, List<StockLog>> = Parse.detail(call("GET", "/api/parts/$id"))

    suspend fun adjust(id: Long, delta: Long, reason: String = ""): Part {
        val body = JSONObject().put("delta", delta).put("reason", reason).toString()
        return Parse.part(JSONObject(call("POST", "/api/parts/$id/adjust", body)))
    }
}
