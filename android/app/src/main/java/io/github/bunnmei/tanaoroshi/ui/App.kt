package io.github.bunnmei.tanaoroshi.ui

import androidx.activity.compose.BackHandler
import android.content.pm.PackageManager
import android.os.Build
import androidx.activity.compose.LocalActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.content.ContextCompat
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.QrCodeScanner
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.bunnmei.tanaoroshi.MainViewModel
import io.github.bunnmei.tanaoroshi.Screen

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun App(vm: MainViewModel = viewModel()) {
    val snack = remember { SnackbarHostState() }
    val activity = LocalActivity.current

    LaunchedEffect(vm.message) {
        vm.message?.let {
            snack.currentSnackbarData?.dismiss()
            snack.showSnackbar(it)
            vm.message = null
        }
    }
    // Android 17 以降：LAN の PC につなぐ許可
    val askLan = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { ok ->
        vm.lanAllowed = ok
        if (ok) vm.onResume()
    }
    LaunchedEffect(Unit) {
        if (Build.VERSION.SDK_INT >= 37 && activity != null &&
            ContextCompat.checkSelfPermission(activity, LAN_PERMISSION) != PackageManager.PERMISSION_GRANTED
        ) {
            vm.lanAllowed = false
            askLan.launch(LAN_PERMISSION)
        }
    }
    vm.requestLan = { askLan.launch(LAN_PERMISSION) }
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) { vm.onResume() }
    BackHandler { if (!vm.back()) activity?.finish() }

    val s = vm.screen
    Scaffold(
        snackbarHost = { SnackbarHost(snack) },
        topBar = {
            TopAppBar(
                title = {
                    Text(
                        when (s) {
                            is Screen.List -> "Tanaoroshi"
                            is Screen.Detail -> "#${s.id}"
                            is Screen.Location -> "📦 ${s.name}"
                            is Screen.Scan -> "ラベルを読む"
                            is Screen.Settings -> "設定"
                        },
                    )
                },
                navigationIcon = {
                    if (s !is Screen.List && !(s is Screen.Settings && vm.base.isEmpty())) {
                        IconButton(onClick = { vm.back() }) {
                            Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "戻る")
                        }
                    }
                },
                actions = {
                    if (s is Screen.List) {
                        IconButton(onClick = { vm.go(Screen.Settings) }) {
                            Icon(Icons.Filled.Settings, contentDescription = "設定")
                        }
                    }
                    if (s !is Screen.Scan && vm.base.isNotEmpty()) {
                        IconButton(onClick = { vm.go(Screen.Scan) }) {
                            Icon(Icons.Filled.QrCodeScanner, contentDescription = "ラベルを読む")
                        }
                    }
                },
            )
        },
    ) { pad ->
        val m = Modifier.padding(pad)
        when (s) {
            is Screen.List -> ListScreen(vm, m)
            is Screen.Detail -> DetailScreen(vm, m)
            is Screen.Location -> LocationScreen(vm, s.name, m)
            is Screen.Scan -> ScanScreen(onText = vm::onScanned, modifier = m)
            is Screen.Settings -> SettingsScreen(vm, m)
        }
    }
}

const val LAN_PERMISSION = "android.permission.ACCESS_LOCAL_NETWORK"
