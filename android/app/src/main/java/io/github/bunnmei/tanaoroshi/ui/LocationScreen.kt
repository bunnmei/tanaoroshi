package io.github.bunnmei.tanaoroshi.ui

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import io.github.bunnmei.tanaoroshi.MainViewModel
import io.github.bunnmei.tanaoroshi.Screen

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
                item { EmptyHint("「$name」にあるパーツはありません。") }
            }
        }
        ScanLabelButton(vm)
    }
}
