package io.github.bunnmei.tanaoroshi.ui

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color

// アイコンの青と黄色
private val Blue = Color(0xFF3A63E0)
private val Navy = Color(0xFF1B2D78)
private val Amber = Color(0xFFF2A51F)

private val Light = lightColorScheme(
    primary = Blue,
    onPrimary = Color.White,
    primaryContainer = Color(0xFFDCE3FF),
    onPrimaryContainer = Navy,
    secondary = Amber,
    onSecondary = Navy,
)

private val Dark = darkColorScheme(
    primary = Color(0xFFB5C4FF),
    onPrimary = Navy,
    primaryContainer = Color(0xFF2B44A8),
    onPrimaryContainer = Color(0xFFDCE3FF),
    secondary = Color(0xFFFFC247),
    onSecondary = Navy,
)

@Composable
fun TanaoroshiTheme(content: @Composable () -> Unit) {
    MaterialTheme(colorScheme = if (isSystemInDarkTheme()) Dark else Light, content = content)
}

/** 最低数量を下回ったときの色 */
val LowColor = Color(0xFFD93025)
