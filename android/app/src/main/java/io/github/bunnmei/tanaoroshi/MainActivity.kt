package io.github.bunnmei.tanaoroshi

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import io.github.bunnmei.tanaoroshi.ui.App
import io.github.bunnmei.tanaoroshi.ui.TanaoroshiTheme

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent {
            TanaoroshiTheme { App() }
        }
    }
}
