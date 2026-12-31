import UIKit

/// A list with a checkmark on the current value.
final class OptionsViewController: UITableViewController {
    private let options: [(title: String, detail: String)]
    private var selected: Int
    private let chosen: (Int) -> Void

    init(title: String, options: [(title: String, detail: String)], selected: Int, chosen: @escaping (Int) -> Void) {
        self.options = options
        self.selected = selected
        self.chosen = chosen
        super.init(style: .insetGrouped)
        self.title = title
        navigationItem.largeTitleDisplayMode = .never
    }

    required init?(coder: NSCoder) { nil }

    override func tableView(_ tableView: UITableView, numberOfRowsInSection section: Int) -> Int { options.count }

    override func tableView(_ tableView: UITableView, cellForRowAt path: IndexPath) -> UITableViewCell {
        let cell = UITableViewCell(style: .subtitle, reuseIdentifier: nil)
        cell.textLabel?.text = options[path.row].title
        cell.detailTextLabel?.text = options[path.row].detail
        cell.detailTextLabel?.textColor = .secondaryLabel
        cell.accessoryType = path.row == selected ? .checkmark : .none
        return cell
    }

    override func tableView(_ tableView: UITableView, didSelectRowAt path: IndexPath) {
        selected = path.row
        chosen(path.row)
        tableView.reloadData()
        navigationController?.popViewController(animated: true)
    }
}

final class SettingsViewController: UITableViewController {
    private enum Row {
        case value(String, String, String, () -> Void)
        case toggle(String, Bool, (Bool) -> Void)
        case button(String, () -> Void)
    }

    private var sections: [(title: String, footer: String, rows: [Row])] = []

    private let languages = [
        ("", t("Как в системе", "System")), ("ru", "Русский"), ("en", "English"), ("uk", "Українська"),
        ("be", "Беларуская"), ("kk", "Қазақша"), ("de", "Deutsch"), ("es", "Español"), ("fr", "Français"),
    ]
    private let countries = ["", "RU", "BY", "KZ", "UA", "US", "GB", "DE", "FR", "ES", "TR", "JP"]
    private let filters = [
        ("all", t("Все", "All")), ("videos", t("Видео", "Videos")),
        ("channels", t("Каналы", "Channels")), ("playlists", t("Плейлисты", "Playlists")),
    ]

    init() {
        super.init(style: .insetGrouped)
    }

    required init?(coder: NSCoder) { nil }

    override func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        rebuild()
    }

    private func countryName(_ code: String) -> String {
        code.isEmpty ? t("Как в системе", "System") : Locale.current.localizedString(forRegionCode: code) ?? code
    }

    private func pick<T: Equatable>(
        _ title: String, _ icon: String, _ values: [T], _ current: T,
        _ name: @escaping (T) -> String, _ chosen: @escaping (T) -> Void
    ) -> Row {
        .value(title, icon, name(current)) { [weak self] in
            let list = OptionsViewController(
                title: title, options: values.map { (title: name($0), detail: "") },
                selected: values.firstIndex(of: current) ?? -1
            ) { chosen(values[$0]) }
            self?.navigationController?.pushViewController(list, animated: true)
        }
    }

    private func choosePlayer() {
        let players = Players.all
        var options: [(title: String, detail: String)] = [(title: t("Спрашивать каждый раз", "Always ask"), detail: "")]
        for player in players {
            options.append((title: player.name, detail: ""))
        }
        let current = players.firstIndex { $0.name == Settings.player }.map { $0 + 1 } ?? 0
        let list = OptionsViewController(title: t("Плеер", "Player"), options: options, selected: current) {
            Settings.player = $0 == 0 ? "" : players[$0 - 1].name
        }
        navigationController?.pushViewController(list, animated: true)
    }

    private func rebuild() {
        let player = Settings.player.isEmpty ? t("Спрашивать", "Always ask") : Settings.player
        let version = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? ""
        let playerRows: [Row] = [
            .value(t("Плеер по умолчанию", "Default player"), "play.rectangle", player) { [weak self] in
                self?.choosePlayer()
            },
        ]
        let playbackRows: [Row] = [
            pick(t("Качество", "Quality"), "slider.horizontal.3", Settings.watchQualities, Settings.watchQuality,
                 Settings.qualityName) { Settings.watchQuality = $0 },
            .toggle(t("Дорожка на языке устройства", "Audio in device language"), Settings.deviceAudio) { Settings.deviceAudio = $0 },
        ]
        let downloadRows: [Row] = [
            pick(t("Качество загрузки", "Download quality"), "arrow.down.circle", Settings.downloadQualities,
                 Settings.downloadQuality, Settings.qualityName) { Settings.downloadQuality = $0 },
            .toggle(t("Скачивать в одно касание", "One tap download"), Settings.oneTap) { Settings.oneTap = $0 },
            .toggle(t("Объединять видео и звук", "Merge video and audio"), Settings.merge) { Settings.merge = $0 },
            .toggle(t("Скачивать субтитры", "Download subtitles"), Settings.subtitles) { Settings.subtitles = $0 },
            pick(t("Формат субтитров", "Subtitle format"), "captions.bubble", [false, true], Settings.vtt,
                 { $0 ? "VTT" : "SRT" }) { Settings.vtt = $0 },
            .toggle(t("Сохранять обложку", "Save cover image"), Settings.cover) { Settings.cover = $0 },
            .toggle(t("Сохранять описание", "Save description"), Settings.description) { Settings.description = $0 },
            .toggle(t("Спрашивать в сотовой сети", "Ask on cellular"), Settings.warnCellular) { Settings.warnCellular = $0 },
        ]
        let ageRows: [Row] = [
            .toggle(t("Пробовать открывать 18+", "Try to open 18+ videos"), Settings.ageBypass) { [weak self] enabled in
                if enabled { self?.confirmAdult() } else { self?.setAgeBypass(false) }
            },
        ]
        let searchRows: [Row] = [
            pick(t("Фильтр по умолчанию", "Default filter"), "magnifyingglass", filters.map { $0.0 },
                 Settings.searchFilter,
                 { [filters] key in filters.first { $0.0 == key }?.1 ?? "" }) { Settings.searchFilter = $0 },
            .toggle(t("Подсказки при вводе", "Search suggestions"), Settings.suggestions) { Settings.suggestions = $0 },
        ]
        let contentRows: [Row] = [
            pick(t("Язык", "Language"), "globe", languages.map { $0.0 }, Settings.language,
                 { [languages] code in languages.first { $0.0 == code }?.1 ?? code }) {
                Settings.language = $0
                Settings.applyLocale()
            },
            pick(t("Страна", "Country"), "map", countries, Settings.country,
                 { [weak self] in self?.countryName($0) ?? $0 }) {
                Settings.country = $0
                Settings.applyLocale()
            },
        ]
        let aboutRows: [Row] = [
            .button(t("Сбросить настройки", "Reset settings")) { [weak self] in self?.confirmReset() },
        ]
        sections = [
            (t("Плеер", "Player"), "", playerRows),
            (t("Воспроизведение", "Playback"),
             t("Если дорожка на языке устройства выключена, играет оригинал.",
               "The original audio plays unless device language is on."), playbackRows),
            (t("Загрузки", "Downloads"),
             t("«В одно касание» скачивает сразу по этим настройкам, без окна выбора.",
               "One tap download uses these settings without asking."), downloadRows),
            (t("Ограничения 18+", "Age restriction"),
             t("Через встроенный плеер YouTube. Срабатывает не для всех видео.",
               "Uses YouTube's embedded player. Does not work for every video."), ageRows),
            (t("Поиск", "Search"), "", searchRows),
            (t("Контент YouTube", "YouTube content"), "", contentRows),
            (t("О приложении", "About"), "Tofu \(version)", aboutRows),
        ]
        tableView.reloadData()
    }

    private func setAgeBypass(_ enabled: Bool) {
        Settings.ageBypass = enabled
        Settings.applyLocale()
        rebuild()
    }

    private func confirmAdult() {
        let alert = UIAlertController(
            title: t("Вам есть 18 лет?", "Are you 18 or older?"), message: nil, preferredStyle: .alert)
        alert.addAction(UIAlertAction(title: t("Нет", "No"), style: .cancel) { [weak self] _ in self?.rebuild() })
        alert.addAction(UIAlertAction(title: t("Да", "Yes"), style: .default) { [weak self] _ in
            self?.setAgeBypass(true)
        })
        present(alert, animated: true)
    }

    private func confirmReset() {
        let alert = UIAlertController(
            title: t("Вернуть настройки по умолчанию?", "Restore default settings?"), message: nil, preferredStyle: .alert)
        alert.addAction(UIAlertAction(title: t("Отмена", "Cancel"), style: .cancel))
        alert.addAction(UIAlertAction(title: t("Сбросить", "Reset"), style: .destructive) { [weak self] _ in
            Settings.reset()
            Settings.applyLocale()
            self?.rebuild()
        })
        present(alert, animated: true)
    }

    override func numberOfSections(in tableView: UITableView) -> Int { sections.count }

    override func tableView(_ tableView: UITableView, numberOfRowsInSection section: Int) -> Int {
        sections[section].rows.count
    }

    override func tableView(_ tableView: UITableView, titleForHeaderInSection section: Int) -> String? {
        sections[section].title
    }

    override func tableView(_ tableView: UITableView, titleForFooterInSection section: Int) -> String? {
        sections[section].footer.isEmpty ? nil : sections[section].footer
    }

    override func tableView(_ tableView: UITableView, cellForRowAt path: IndexPath) -> UITableViewCell {
        let cell = UITableViewCell(style: .value1, reuseIdentifier: nil)
        cell.textLabel?.numberOfLines = 0
        switch sections[path.section].rows[path.row] {
        case .value(let title, let icon, let value, _):
            cell.textLabel?.text = title
            cell.imageView?.image = UIImage(systemName: icon)
            cell.detailTextLabel?.text = value
            cell.accessoryType = .disclosureIndicator
        case .toggle(let title, let on, let changed):
            cell.textLabel?.text = title
            cell.selectionStyle = .none
            let toggle = UISwitch()
            toggle.isOn = on
            toggle.addAction(UIAction { [weak toggle] _ in changed(toggle?.isOn ?? on) }, for: .valueChanged)
            cell.accessoryView = toggle
        case .button(let title, _):
            cell.textLabel?.text = title
            cell.textLabel?.textColor = .systemRed
        }
        return cell
    }

    override func tableView(_ tableView: UITableView, didSelectRowAt path: IndexPath) {
        tableView.deselectRow(at: path, animated: true)
        switch sections[path.section].rows[path.row] {
        case .value(_, _, _, let action): action()
        case .button(_, let action): action()
        case .toggle: break
        }
    }
}
