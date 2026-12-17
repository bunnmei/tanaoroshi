package io.github.bunnmei.tanaoroshi

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ModelTest {
    @Test
    fun partIdFromLabelQr() {
        assertEquals(12L, Links.partId("HTTP://192.168.0.10:8080/P/12"))
        assertEquals(3L, Links.partId("http://192.168.0.10:8080/p/3/"))
        assertEquals(7L, Links.partId("#7"))
        assertEquals(7L, Links.partId(" 7 "))
        assertNull(Links.partId("HTTP://192.168.0.10:8080/"))
        assertNull(Links.partId("https://example.com/p/abc"))
        assertNull(Links.partId("hello"))
    }

    @Test
    fun locationNameFromLabelQr() {
        // PC の label::location_url と同じ形
        assertEquals("箱a 3", Links.locationName("HTTP://192.168.0.10:8080/L/%E7%AE%B1%61%203"))
        assertEquals("S_A-1", Links.locationName("http://192.168.0.10:8080/l/S%5FA-1/"))
        assertEquals("1+1", Links.locationName("HTTP://X:8080/L/1%2B1"))
        assertNull(Links.locationName("HTTP://192.168.0.10:8080/P/12"))
        assertNull(Links.locationName("/L/abc"))
        assertNull(Links.partId("HTTP://192.168.0.10:8080/L/12"))
    }

    @Test
    fun normalizeBase() {
        assertEquals("http://192.168.0.10:8080", Links.normalizeBase("192.168.0.10"))
        assertEquals("http://192.168.0.10:9000", Links.normalizeBase(" HTTP://192.168.0.10:9000/P/1 "))
        assertEquals("http://desk.local:8080", Links.normalizeBase("desk.local:8080/"))
        assertEquals("http://192.168.0.10:8080", Links.normalizeBase("１９２．１６８．０．１０：８０８０"))
        assertNull(Links.normalizeBase(""))
        assertNull(Links.normalizeBase("ftp://x"))
        assertNull(Links.normalizeBase("http://x:99999"))
    }

    @Test
    fun baseFromQr() {
        assertEquals("http://192.168.0.10:8080", Links.baseFromQr("HTTP://192.168.0.10:8080/P/12"))
        assertNull(Links.baseFromQr("12"))
        assertEquals("http://192.168.0.10:8080", Links.baseFromQr("HTTP://192.168.0.10:8080/L/S%5FA-1"))
    }

    @Test
    fun parseApi() {
        val (p, logs) = Parse.detail(
            """{"part":{"id":1,"name":"10k","category":"R","value":"10k","package":"0603","location":"A-1",
               "qty":2,"min_qty":5,"datasheet_url":"","notes":"","archived":false,"created_at":"","updated_at":""},
               "logs":[{"id":9,"part_id":1,"delta":-3,"qty_after":2,"reason":"","source":"phone","at":"2026-12-07 10:00:00"}]}"""
        )
        assertEquals("0603", p.pkg)
        assertTrue(p.isLow)
        assertEquals(-3L, logs.single().delta)
        assertEquals(listOf(Category("R", "抵抗")), Parse.info("""{"app":"tanaoroshi","api":1,"categories":[{"code":"R","name":"抵抗"}]}"""))
        assertNull(Parse.info("""{"app":"other"}"""))
        assertNull(Parse.info("<html>"))
        assertEquals("在庫が足りません", Parse.error("""{"error":"在庫が足りません"}"""))
    }

    @Test
    fun usbCandidates() {
        assertEquals("http://127.0.0.1:8080", Links.usbBase("http://192.168.0.10:8080"))
        assertEquals("http://127.0.0.1:9000", Links.usbBase("http://192.168.0.10:9000"))
        assertEquals(listOf("http://127.0.0.1:8080", "http://192.168.0.10:8080"), Links.candidates("http://192.168.0.10:8080"))
        assertEquals(listOf("http://127.0.0.1:8080"), Links.candidates("http://127.0.0.1:8080"))
        assertEquals(true, Links.isUsb("http://127.0.0.1:8080"))
        assertEquals(false, Links.isUsb("http://192.168.0.10:8080"))
    }

    @Test
    fun locations() {
        assertEquals(
            listOf(Location("箱A", 2), Location("棚B", 0)),
            Parse.locations("""[{"name":"箱A","count":2},{"name":"棚B","count":0}]"""),
        )
    }
}
