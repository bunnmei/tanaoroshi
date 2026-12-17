package io.github.bunnmei.tanaoroshi.ui

import androidx.compose.foundation.layout.Box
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
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import io.github.bunnmei.tanaoroshi.MainViewModel
import io.github.bunnmei.tanaoroshi.Screen

// ---------- 設定 ----------

@Composable
fun SettingsScreen(vm: MainViewModel, modifier: Modifier = Modifier) {
    Column(modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp)) {
        Loading(vm)
        if (!vm.lanAllowed) LanCard(vm)
        WifiSection(vm)
        SectionDivider()
        UsbSection(vm)
        SectionDivider()
        ShowOnPcSection(vm)
        Box(Modifier.height(24.dp))
    }
}

@Composable
private fun SectionDivider() {
    Spacer(Modifier.height(24.dp))
    HorizontalDivider()
    Spacer(Modifier.height(16.dp))
}

@Composable
private fun Description(text: String) {
    Text(text, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
}

/** PC のアドレス（Wi-Fi） */
@Composable
private fun WifiSection(vm: MainViewModel) {
    var text by remember { mutableStateOf(vm.base.removePrefix("http://")) }
    Text("PC のアドレス", style = MaterialTheme.typography.titleMedium)
    Spacer(Modifier.height(4.dp))
    Description(
        "PC の Tanaoroshi のヘッダーに出ている「スマホ:」のアドレスを入れます。PC と同じ Wi-Fi で、PC のアプリが起動しているときだけ使えます。",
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
}

/** USB（adb reverse） */
@Composable
private fun UsbSection(vm: MainViewModel) {
    Text("USB でつなぐ", style = MaterialTheme.typography.titleMedium)
    Spacer(Modifier.height(4.dp))
    Description(
        "スマホの「USB デバッグ」を有効にしてケーブルで PC につなぐと、Wi-Fi が無くても使えます。" +
            "PC のヘッダーに「USB: 機種名」が出ていれば準備完了です。" +
            "上で Wi-Fi のアドレスを決めてあれば、USB があるときは自動で USB を使います。",
    )
    Spacer(Modifier.height(12.dp))
    OutlinedButton(onClick = { vm.connectUsb() }, enabled = !vm.busy, modifier = Modifier.fillMaxWidth()) {
        Text("USB でつないで保存")
    }
    if (vm.via.isNotEmpty()) {
        Spacer(Modifier.height(8.dp))
        Text("いまの接続: ${vm.via}", style = MaterialTheme.typography.bodySmall)
    }
}

/** 読んだパーツを PC にも表示 */
@Composable
private fun ShowOnPcSection(vm: MainViewModel) {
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
}
