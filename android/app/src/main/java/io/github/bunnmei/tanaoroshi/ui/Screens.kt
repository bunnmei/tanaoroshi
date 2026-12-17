package io.github.bunnmei.tanaoroshi.ui

// 画面どうしで共有する部品。各画面は ListScreen.kt / LocationScreen.kt / DetailScreen.kt / SettingsScreen.kt

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.QrCodeScanner
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.bunnmei.tanaoroshi.MainViewModel
import io.github.bunnmei.tanaoroshi.Part
import io.github.bunnmei.tanaoroshi.Screen

/** 読み込み中・操作中は細いバー。そうでなければ同じ高さの空き */
@Composable
internal fun Loading(vm: MainViewModel) {
    if (vm.loading || vm.busy) LinearProgressIndicator(Modifier.fillMaxWidth()) else Spacer(Modifier.height(4.dp))
}

/** エラー色のカード：文とボタン1つ */
@Composable
private fun AlertCard(text: String, action: String, onClick: () -> Unit) {
    Card(
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.errorContainer),
        modifier = Modifier.fillMaxWidth().padding(12.dp),
    ) {
        Column(Modifier.padding(16.dp)) {
            Text(text, color = MaterialTheme.colorScheme.onErrorContainer)
            TextButton(onClick = onClick) { Text(action) }
        }
    }
}

@Composable
internal fun ErrorCard(text: String, onRetry: () -> Unit) = AlertCard(text, "もう一度", onRetry)

/** LAN の許可がないとき（Android 17 以降） */
@Composable
internal fun LanCard(vm: MainViewModel) =
    AlertCard("PC につなぐには「ローカル ネットワーク」の許可が必要です。", "許可する", vm.requestLan)

/** 一覧の下の大きい「ラベルを読む」 */
@Composable
internal fun ScanLabelButton(vm: MainViewModel) {
    Button(
        onClick = { vm.go(Screen.Scan) },
        modifier = Modifier.fillMaxWidth().padding(12.dp).height(56.dp),
    ) {
        Icon(Icons.Filled.QrCodeScanner, contentDescription = null)
        Spacer(Modifier.width(8.dp))
        Text("ラベルを読む", fontSize = 18.sp)
    }
}

/** 一覧が空のときの案内 */
@Composable
internal fun EmptyHint(text: String) {
    Text(
        text,
        modifier = Modifier.padding(24.dp),
        color = MaterialTheme.colorScheme.onSurfaceVariant,
    )
}

/** パーツ一覧の1行：名前・補足・在庫数 */
@Composable
internal fun PartRow(p: Part, categoryName: String?, showLocation: Boolean = true, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().clickable(onClick = onClick).padding(horizontal = 16.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(p.name, maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.titleMedium)
            Text(partSubtitle(p, categoryName, showLocation), maxLines = 1, overflow = TextOverflow.Ellipsis,
                style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        Text(
            p.qty.toString(),
            style = MaterialTheme.typography.titleLarge,
            fontWeight = FontWeight.Bold,
            color = if (p.isLow) LowColor else MaterialTheme.colorScheme.onSurface,
            modifier = Modifier.padding(start = 12.dp),
        )
    }
}

/** 「#12  R 抵抗  10k  0603  📦 A-1」のような補足 */
private fun partSubtitle(p: Part, categoryName: String?, showLocation: Boolean): String = listOf(
    "#${p.id}",
    p.category.takeIf { it.isNotEmpty() }?.let { c -> categoryName?.let { "$c $it" } ?: c },
    p.value,
    p.pkg,
    p.location.takeIf { showLocation && it.isNotEmpty() }?.let { "📦 $it" },
).filterNotNull().filter { it.isNotEmpty() }.joinToString("  ")
