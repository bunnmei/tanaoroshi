package io.github.bunnmei.tanaoroshi.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.QrCodeScanner
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.bunnmei.tanaoroshi.MainViewModel
import io.github.bunnmei.tanaoroshi.Part
import io.github.bunnmei.tanaoroshi.Screen
import io.github.bunnmei.tanaoroshi.StockLog

@Composable
private fun Loading(vm: MainViewModel) {
    if (vm.loading || vm.busy) LinearProgressIndicator(Modifier.fillMaxWidth()) else Spacer(Modifier.height(4.dp))
}

@Composable
private fun ErrorCard(text: String, onRetry: () -> Unit) {
    Card(
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.errorContainer),
        modifier = Modifier.fillMaxWidth().padding(12.dp),
    ) {
        Column(Modifier.padding(16.dp)) {
            Text(text, color = MaterialTheme.colorScheme.onErrorContainer)
            TextButton(onClick = onRetry) { Text("もう一度") }
        }
    }
}

@Composable
private fun LanCard(vm: MainViewModel) {
    Card(
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.errorContainer),
        modifier = Modifier.fillMaxWidth().padding(12.dp),
    ) {
        Column(Modifier.padding(16.dp)) {
            Text("PC につなぐには「ローカル ネットワーク」の許可が必要です。", color = MaterialTheme.colorScheme.onErrorContainer)
            TextButton(onClick = vm.requestLan) { Text("許可する") }
        }
    }
}

// ---------- 一覧・検索 ----------

@Composable
fun ListScreen(vm: MainViewModel, modifier: Modifier = Modifier) {
    Column(modifier.fillMaxSize()) {
        Loading(vm)
        if (!vm.lanAllowed) LanCard(vm)
        OutlinedTextField(
            value = vm.query,
            onValueChange = vm::updateQuery,
            leadingIcon = { Icon(Icons.Filled.Search, contentDescription = null) },
            placeholder = { Text("検索（名前・値・場所・#ID）") },
            singleLine = true,
            modifier = Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 4.dp),
        )
        vm.error?.let { ErrorCard(it, vm::refreshList) }
        LazyColumn(Modifier.weight(1f)) {
            items(vm.parts, key = { it.id }) { p ->
                PartRow(p, vm.categories[p.category]) { vm.go(Screen.Detail(p.id)) }
                HorizontalDivider()
            }
            if (vm.parts.isEmpty() && vm.error == null && !vm.loading) {
                item {
                    Text(
                        if (vm.query.isEmpty()) "パーツがありません。PC のアプリで登録します。" else "見つかりません",
                        modifier = Modifier.padding(24.dp),
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
        }
        Button(
            onClick = { vm.go(Screen.Scan) },
            modifier = Modifier.fillMaxWidth().padding(12.dp).height(56.dp),
        ) {
            Icon(Icons.Filled.QrCodeScanner, contentDescription = null)
            Spacer(Modifier.width(8.dp))
            Text("ラベルを読む", fontSize = 18.sp)
        }
    }
}

// ---------- 保管場所（場所のラベルの QR から） ----------

@Composable
fun LocationScreen(vm: MainViewModel, name: String, modifier: Modifier = Modifier) {
    Column(modifier.fillMaxSize()) {
        Loading(vm)
        if (!vm.lanAllowed) LanCard(vm)
        vm.error?.let { ErrorCard(it) { vm.go(Screen.Location(name)) } }
        Text(
            "この場所のパーツ ${vm.locationParts.size} 種類",
            modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
            style = MaterialTheme.typography.labelLarge,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        HorizontalDivider()
        LazyColumn(Modifier.weight(1f)) {
            items(vm.locationParts, key = { it.id }) { p ->
                PartRow(p, vm.categories[p.category], showLocation = false) {
                    vm.go(Screen.Detail(p.id, from = Screen.Location(name)))
                }
                HorizontalDivider()
            }
            if (vm.locationParts.isEmpty() && vm.error == null && !vm.loading) {
                item {
                    Text(
                        "「$name」にあるパーツはありません。",
                        modifier = Modifier.padding(24.dp),
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
        }
        Button(
            onClick = { vm.go(Screen.Scan) },
            modifier = Modifier.fillMaxWidth().padding(12.dp).height(56.dp),
        ) {
            Icon(Icons.Filled.QrCodeScanner, contentDescription = null)
            Spacer(Modifier.width(8.dp))
            Text("ラベルを読む", fontSize = 18.sp)
        }
    }
}

@Composable
private fun PartRow(p: Part, categoryName: String?, showLocation: Boolean = true, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().clickable(onClick = onClick).padding(horizontal = 16.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(p.name, maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.titleMedium)
            val sub = listOf(
                "#${p.id}",
                p.category.takeIf { it.isNotEmpty() }?.let { c -> categoryName?.let { "$c $it" } ?: c },
                p.value,
                p.pkg,
                p.location.takeIf { showLocation && it.isNotEmpty() }?.let { "📦 $it" },
            ).filterNotNull().filter { it.isNotEmpty() }.joinToString("  ")
            Text(sub, maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant)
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

// ---------- 詳細・在庫 ± ----------

@Composable
fun DetailScreen(vm: MainViewModel, modifier: Modifier = Modifier) {
    Column(modifier.fillMaxSize().verticalScroll(rememberScrollState())) {
        Loading(vm)
        vm.error?.let { ErrorCard(it) { (vm.screen as? Screen.Detail)?.let { s -> vm.go(s) } } }
        val p = vm.part ?: return@Column
        Column(Modifier.padding(16.dp)) {
            Text(p.name, style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.Bold)
            Spacer(Modifier.height(8.dp))
            Info("分類", p.category.let { c -> vm.categories[c]?.let { "$c（$it）" } ?: c })
            Info("値", p.value)
            Info("パッケージ", p.pkg)
            LocationRow(vm, p)
            Info("メモ", p.notes)

            Spacer(Modifier.height(16.dp))
            Card(Modifier.fillMaxWidth()) {
                Column(Modifier.padding(16.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                    Text("在庫", color = MaterialTheme.colorScheme.onSurfaceVariant)
                    Text(
                        p.qty.toString(),
                        fontSize = 56.sp,
                        fontWeight = FontWeight.Bold,
                        color = if (p.isLow) LowColor else MaterialTheme.colorScheme.onSurface,
                    )
                    if (p.minQty > 0) {
                        Text("最低 ${p.minQty}" + if (p.isLow) "（足りません）" else "",
                            color = if (p.isLow) LowColor else MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                    Spacer(Modifier.height(12.dp))
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                        for (d in listOf(-10L, -1L, 1L, 10L)) {
                            val label = if (d > 0) "+$d" else "−${-d}"
                            val m = Modifier.weight(1f).height(56.dp)
                            if (d == -1L || d == 1L) {
                                Button(onClick = { vm.adjust(d) }, enabled = !vm.busy && p.qty + d >= 0, modifier = m) {
                                    Text(label, fontSize = 20.sp)
                                }
                            } else {
                                FilledTonalButton(onClick = { vm.adjust(d) }, enabled = !vm.busy && p.qty + d >= 0, modifier = m) {
                                    Text(label, fontSize = 18.sp)
                                }
                            }
                        }
                    }
                    Spacer(Modifier.height(8.dp))
                    AmountRow(vm, p)
                }
            }

            Spacer(Modifier.height(12.dp))
            OutlinedButton(onClick = { vm.showOnPc(p.id) }, modifier = Modifier.fillMaxWidth().height(52.dp)) {
                Text("PC の画面に表示")
            }
            Spacer(Modifier.height(8.dp))
            OutlinedButton(onClick = { vm.go(Screen.Scan) }, modifier = Modifier.fillMaxWidth().height(52.dp)) {
                Icon(Icons.Filled.QrCodeScanner, contentDescription = null)
                Spacer(Modifier.width(8.dp))
                Text("次のラベルを読む")
            }

            if (vm.logs.isNotEmpty()) {
                Spacer(Modifier.height(16.dp))
                Text("記録", style = MaterialTheme.typography.titleMedium)
                vm.logs.forEach { LogRow(it) }
            }
        }
    }
}

@Composable
private fun AmountRow(vm: MainViewModel, p: Part) {
    var text by remember(p.id) { mutableStateOf("") }
    val n = text.toLongOrNull()?.takeIf { it > 0 }
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        OutlinedTextField(
            value = text,
            onValueChange = { v -> text = v.filter(Char::isDigit).take(6) },
            label = { Text("数") },
            singleLine = true,
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
            modifier = Modifier.weight(1f),
        )
        OutlinedButton(onClick = { n?.let { vm.adjust(-it, "使用"); text = "" } },
            enabled = n != null && !vm.busy && p.qty - n >= 0) { Text("使う") }
        OutlinedButton(onClick = { n?.let { vm.adjust(it, "補充"); text = "" } },
            enabled = n != null && !vm.busy) { Text("補充") }
    }
}

@Composable
private fun Info(label: String, value: String) {
    if (value.isEmpty()) return
    Row(Modifier.padding(vertical = 2.dp)) {
        Text(label, modifier = Modifier.width(88.dp), color = MaterialTheme.colorScheme.onSurfaceVariant)
        Text(value)
    }
}

/** 場所の行：タップで変えるダイアログ */
@Composable
private fun LocationRow(vm: MainViewModel, p: Part) {
    var open by remember { mutableStateOf(false) }
    Row(Modifier.padding(vertical = 2.dp), verticalAlignment = Alignment.CenterVertically) {
        Text("場所", modifier = Modifier.width(88.dp), color = MaterialTheme.colorScheme.onSurfaceVariant)
        Text(p.location.ifEmpty { "—" }, modifier = Modifier.weight(1f))
        TextButton(onClick = { vm.loadLocations(); open = true }, enabled = !vm.busy) { Text("変える") }
    }
    if (open) LocationDialog(vm, p.location, onDismiss = { open = false }) { name ->
        open = false
        if (name != p.location) vm.setLocation(name)
    }
}

@Composable
private fun LocationDialog(vm: MainViewModel, current: String, onDismiss: () -> Unit, onPick: (String) -> Unit) {
    var newName by remember { mutableStateOf("") }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("場所を変える") },
        text = {
            Column {
                OutlinedTextField(
                    value = newName,
                    onValueChange = { newName = it },
                    label = { Text("新しい場所（一覧にも追加）") },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
                Spacer(Modifier.height(8.dp))
                LazyColumn(Modifier.heightIn(max = 360.dp)) {
                    items(vm.locations, key = { it.name }) { l ->
                        Row(
                            Modifier.fillMaxWidth().clickable { onPick(l.name) }.padding(vertical = 12.dp, horizontal = 4.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Text(
                                (if (l.name == current) "✓ " else "") + l.name,
                                modifier = Modifier.weight(1f),
                                fontWeight = if (l.name == current) FontWeight.Bold else FontWeight.Normal,
                            )
                            Text("${l.count}", color = MaterialTheme.colorScheme.onSurfaceVariant)
                        }
                        HorizontalDivider()
                    }
                    item {
                        Row(Modifier.fillMaxWidth().clickable { onPick("") }.padding(vertical = 12.dp, horizontal = 4.dp)) {
                            Text("（場所なし）", color = MaterialTheme.colorScheme.onSurfaceVariant)
                        }
                    }
                }
            }
        },
        confirmButton = {
            TextButton(onClick = { onPick(newName.trim()) }, enabled = newName.isNotBlank()) { Text("追加して変える") }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text("やめる") } },
    )
}

@Composable
private fun LogRow(l: StockLog) {
    Row(Modifier.fillMaxWidth().padding(vertical = 6.dp)) {
        Text(l.at.take(16), modifier = Modifier.weight(1f), style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant)
        Text(
            (if (l.delta > 0) "+" else "") + l.delta + " → " + l.qtyAfter +
                (if (l.source == "phone") " 📱" else "") + (if (l.reason.isNotEmpty()) " ${l.reason}" else ""),
            style = MaterialTheme.typography.bodyMedium,
        )
    }
}

// ---------- 設定 ----------

@Composable
fun SettingsScreen(vm: MainViewModel, modifier: Modifier = Modifier) {
    var text by remember { mutableStateOf(vm.base.removePrefix("http://")) }
    Column(modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp)) {
        Loading(vm)
        if (!vm.lanAllowed) LanCard(vm)
        Text("PC のアドレス", style = MaterialTheme.typography.titleMedium)
        Spacer(Modifier.height(4.dp))
        Text(
            "PC の Tanaoroshi のヘッダーに出ている「スマホ:」のアドレスを入れます。PC と同じ Wi-Fi で、PC のアプリが起動しているときだけ使えます。",
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Spacer(Modifier.height(12.dp))
        OutlinedTextField(
            value = text,
            onValueChange = { text = it.trim() },
            label = { Text("例 192.168.0.10:8080") },
            singleLine = true,
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
            modifier = Modifier.fillMaxWidth(),
        )
        Spacer(Modifier.height(12.dp))
        Button(onClick = { vm.connect(text) }, enabled = !vm.busy && text.isNotEmpty(), modifier = Modifier.fillMaxWidth()) {
            Text("つないで保存")
        }
        Spacer(Modifier.height(24.dp))
        Text(
            "ラベルを読むだけでも設定できます：未設定のときは、ラベルの QR に入っている PC を使います。" +
                "別の PC に移ってもラベルは貼り替えずに使えます（QR からはパーツの番号だけ使い、問い合わせ先はここで決めた PC になります）。",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        if (vm.base.isEmpty()) {
            Spacer(Modifier.height(12.dp))
            OutlinedButton(onClick = { vm.go(Screen.Scan) }, modifier = Modifier.fillMaxWidth()) {
                Icon(Icons.Filled.QrCodeScanner, contentDescription = null)
                Spacer(Modifier.width(8.dp))
                Text("ラベルを読んで設定")
            }
        }
        Spacer(Modifier.height(24.dp))
        HorizontalDivider()
        Spacer(Modifier.height(16.dp))
        Text("USB でつなぐ", style = MaterialTheme.typography.titleMedium)
        Spacer(Modifier.height(4.dp))
        Text(
            "スマホの「USB デバッグ」を有効にしてケーブルで PC につなぐと、Wi-Fi が無くても使えます。" +
                "PC のヘッダーに「USB: 機種名」が出ていれば準備完了です。" +
                "上で Wi-Fi のアドレスを決めてあれば、USB があるときは自動で USB を使います。",
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Spacer(Modifier.height(12.dp))
        OutlinedButton(onClick = { vm.connectUsb() }, enabled = !vm.busy, modifier = Modifier.fillMaxWidth()) {
            Text("USB でつないで保存")
        }
        if (vm.via.isNotEmpty()) {
            Spacer(Modifier.height(8.dp))
            Text("いまの接続: ${vm.via}", style = MaterialTheme.typography.bodySmall)
        }

        Spacer(Modifier.height(24.dp))
        HorizontalDivider()
        Spacer(Modifier.height(16.dp))
        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text("読んだパーツを PC にも表示", style = MaterialTheme.typography.titleMedium)
                Text(
                    "ラベルを読むと、PC の Tanaoroshi でもそのパーツの詳細が右に開きます。",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            Switch(checked = vm.showOnPc, onCheckedChange = vm::updateShowOnPc)
        }
        Box(Modifier.height(24.dp))
    }
}
