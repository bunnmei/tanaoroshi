package io.github.bunnmei.tanaoroshi.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.QrCodeScanner
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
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
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.bunnmei.tanaoroshi.MainViewModel
import io.github.bunnmei.tanaoroshi.Part
import io.github.bunnmei.tanaoroshi.Screen
import io.github.bunnmei.tanaoroshi.StockLog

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
            StockCard(vm, p)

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

/** 在庫数と ± ボタン */
@Composable
private fun StockCard(vm: MainViewModel, p: Part) {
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
            StepButtons(vm, p)
            Spacer(Modifier.height(8.dp))
            AmountRow(vm, p)
        }
    }
}

/** −10 −1 +1 +10。±1 は目立つボタン */
@Composable
private fun StepButtons(vm: MainViewModel, p: Part) {
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
        for (d in listOf(-10L, -1L, 1L, 10L)) {
            val label = if (d > 0) "+$d" else "−${-d}"
            val m = Modifier.weight(1f).height(56.dp)
            val enabled = !vm.busy && p.qty + d >= 0
            if (d == -1L || d == 1L) {
                Button(onClick = { vm.adjust(d) }, enabled = enabled, modifier = m) {
                    Text(label, fontSize = 20.sp)
                }
            } else {
                FilledTonalButton(onClick = { vm.adjust(d) }, enabled = enabled, modifier = m) {
                    Text(label, fontSize = 18.sp)
                }
            }
        }
    }
}

/** 数を入れて「使う」「補充」 */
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

/** 場所の行：タップで変えるダイアログ（LocationDialog.kt） */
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
