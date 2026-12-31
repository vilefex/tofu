package app.tofu

import android.app.AlertDialog
import android.widget.ScrollView
import java.util.Locale

class SettingsScreen(activity: MainActivity) : Screen(activity) {
    override val view = ScrollView(activity)
    override val title = t("Настройки", "Settings")

    private val languages = listOf(
        "" to t("Как в системе", "System"), "ru" to "Русский", "en" to "English", "uk" to "Українська",
        "be" to "Беларуская", "kk" to "Қазақша", "de" to "Deutsch", "es" to "Español", "fr" to "Français",
    )
    private val countries = listOf("", "RU", "BY", "KZ", "UA", "US", "GB", "DE", "FR", "ES", "TR", "JP")

    override fun onShow() = render()

    private fun countryName(code: String) =
        if (code.isEmpty()) t("Как в системе", "System") else Locale("", code).displayCountry

    private fun <T> pick(title: String, options: List<T>, current: T, name: (T) -> String, chosen: (T) -> Unit) =
        activity.choose(title, options.map { option ->
            Choice(name(option), checked = option == current) {
                chosen(option)
                render()
            }
        })

    private fun render() {
        val scroll = view.scrollY
        val body = activity.column(10)

        Group(activity, body, t("Плеер", "Player")).apply {
            val name = Players.defaultName(activity)
            row(t("Плеер по умолчанию", "Default player"), name, icon = R.drawable.ic_player) { choosePlayer() }
        }

        Group(activity, body, t("Воспроизведение", "Playback")).apply {
            row(t("Качество", "Quality"), Settings.qualityName(Settings.watchQuality), icon = R.drawable.ic_tune) {
                pick(t("Качество просмотра", "Watch quality"), Settings.watchQualities, Settings.watchQuality,
                    Settings::qualityName) { Settings.watchQuality = it }
            }
            switch(
                t("Дорожка на языке устройства", "Audio in device language"), Settings.deviceAudio,
                t("Если выключено — оригинал", "Original audio when off"),
            ) { Settings.deviceAudio = it }
        }

        Group(activity, body, t("Совместимость", "Compatibility")).apply {
            switch(
                t("Поток через приложение", "Stream through the app"), Settings.relay,
                t(
                    "Для плееров, которые не открывают видео или обрывают его. Tofu должен работать в фоне",
                    "For players that fail to open or cut off videos. Tofu must keep running",
                ),
            ) { Settings.relay = it }
        }

        Group(activity, body, t("Ограничения 18+", "Age restriction")).apply {
            switch(
                t("Пробовать открывать 18+", "Try to open 18+ videos"), Settings.ageBypass,
                t(
                    "Через встроенный плеер YouTube. Срабатывает не для всех видео",
                    "Uses YouTube's embedded player. Does not work for every video",
                ),
            ) { enabled -> if (enabled) confirmAdult() else setAgeBypass(false) }
        }

        Group(activity, body, t("Загрузки", "Downloads")).apply {
            row(t("Качество загрузки", "Download quality"), Settings.qualityName(Settings.downloadQuality),
                icon = R.drawable.ic_download) {
                pick(t("Качество загрузки", "Download quality"), Settings.downloadQualities, Settings.downloadQuality,
                    Settings::qualityName) { Settings.downloadQuality = it }
            }
            switch(
                t("Скачивать в одно касание", "One tap download"), Settings.oneTap,
                t("Без окна выбора, по этим настройкам", "Skip the options, use these settings"),
            ) { Settings.oneTap = it }
            switch(t("Объединять видео и звук", "Merge video and audio"), Settings.merge, "MP4") { Settings.merge = it }
            switch(t("Скачивать субтитры", "Download subtitles"), Settings.subtitles,
                t("На языке устройства, если есть", "In the device language, if any")) { Settings.subtitles = it }
            row(t("Формат субтитров", "Subtitle format"), if (Settings.vtt) "VTT" else "SRT") {
                pick(t("Формат субтитров", "Subtitle format"), listOf(false, true), Settings.vtt,
                    { if (it) "VTT" else "SRT" }) { Settings.vtt = it }
            }
            switch(t("Сохранять обложку", "Save cover image"), Settings.cover) { Settings.cover = it }
            switch(t("Сохранять описание", "Save description"), Settings.description) { Settings.description = it }
            switch(t("Спрашивать в мобильной сети", "Ask on mobile data"), Settings.warnMetered) {
                Settings.warnMetered = it
            }
        }

        Group(activity, body, t("Поиск", "Search")).apply {
            val filters = listOf(
                "all" to t("Все", "All"), "videos" to t("Видео", "Videos"),
                "channels" to t("Каналы", "Channels"), "playlists" to t("Плейлисты", "Playlists"),
            )
            row(t("Фильтр по умолчанию", "Default filter"), filters.toMap()[Settings.searchFilter].orEmpty(),
                icon = R.drawable.ic_search) {
                pick(t("Фильтр по умолчанию", "Default filter"), filters.map { it.first }, Settings.searchFilter,
                    { filters.toMap()[it].orEmpty() }) { Settings.searchFilter = it }
            }
            switch(t("Подсказки при вводе", "Search suggestions"), Settings.suggestions) { Settings.suggestions = it }
        }

        Group(activity, body, t("Контент YouTube", "YouTube content")).apply {
            row(t("Язык", "Language"), languages.toMap()[Settings.language].orEmpty()) {
                pick(t("Язык", "Language"), languages.map { it.first }, Settings.language,
                    { languages.toMap()[it].orEmpty() }) {
                    Settings.language = it
                    Settings.applyLocale()
                }
            }
            row(t("Страна", "Country"), countryName(Settings.country)) {
                pick(t("Страна", "Country"), countries, Settings.country, ::countryName) {
                    Settings.country = it
                    Settings.applyLocale()
                }
            }
        }

        Group(activity, body, t("О приложении", "About")).apply {
            val version = activity.packageManager.getPackageInfo(activity.packageName, 0).versionName.orEmpty()
            row("Tofu", version)
            row(t("Сбросить настройки", "Reset settings"), color = DANGER) {
                AlertDialog.Builder(activity)
                    .setMessage(t("Вернуть настройки по умолчанию?", "Restore default settings?"))
                    .setNegativeButton(t("Отмена", "Cancel"), null)
                    .setPositiveButton(t("Сбросить", "Reset")) { _, _ ->
                        Settings.reset()
                        Settings.applyLocale()
                        render()
                    }.show()
            }
        }

        view.removeAllViews()
        view.addView(body)
        view.post { view.scrollY = scroll }
    }

    private fun setAgeBypass(enabled: Boolean) {
        Settings.ageBypass = enabled
        Settings.applyLocale()
        render()
    }

    private fun confirmAdult() {
        AlertDialog.Builder(activity)
            .setMessage(t("Вам есть 18 лет?", "Are you 18 or older?"))
            .setNegativeButton(t("Нет", "No")) { _, _ -> render() }
            .setPositiveButton(t("Да", "Yes")) { _, _ -> setAgeBypass(true) }
            .setOnCancelListener { render() }
            .show()
    }

    private fun choosePlayer() {
        val ask = Choice(
            t("Спрашивать каждый раз", "Always ask"),
            checked = Settings.player.isEmpty(),
        ) {
            Settings.player = ""
            render()
        }
        val players = Players.installed(activity).map { player ->
            Choice(player.name, checked = Settings.player == player.packageName) {
                Settings.player = player.packageName
                render()
            }
        }
        val title = if (players.isEmpty()) {
            t("Плееры не найдены — установите VLC или mpv-android", "No players found — install VLC or mpv-android")
        } else {
            t("Плеер по умолчанию", "Default player")
        }
        activity.choose(title, listOf(ask) + players)
    }
}
