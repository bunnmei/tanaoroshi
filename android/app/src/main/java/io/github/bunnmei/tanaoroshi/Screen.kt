package io.github.bunnmei.tanaoroshi

/** アプリの画面（MainViewModel.screen） */
sealed interface Screen {
    data object List : Screen
    /** from は戻る先（保管場所の画面から開いたときはそこへ戻る） */
    data class Detail(val id: Long, val from: Screen = List) : Screen
    /** 保管場所のラベルから開く：その場所のパーツ */
    data class Location(val name: String) : Screen
    data object Scan : Screen
    data object Settings : Screen
}
