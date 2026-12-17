package io.github.bunnmei.tanaoroshi.ui

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import io.github.bunnmei.tanaoroshi.MainViewModel
import io.github.bunnmei.tanaoroshi.Screen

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
                    EmptyHint(if (vm.query.isEmpty()) "パーツがありません。PC のアプリで登録します。" else "見つかりません")
                }
            }
        }
        ScanLabelButton(vm)
    }
}
