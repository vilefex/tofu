import UIKit

final class VideoViewController: UIViewController {
    private let id: String
    private let scroll = UIScrollView()
    private let stack = UIStackView()

    private var watchURL: String { "https://www.youtube.com/watch?v=\(id)" }

    init(id: String) {
        self.id = id
        super.init(nibName: nil, bundle: nil)
    }

    required init?(coder: NSCoder) { nil }

    private var loaded: JSON?
    private var rendered = ""

    /// The settings that change what this screen shows.
    private var appearance: String { "\(Settings.watchQuality) \(Settings.oneTap) \(Settings.ageBypass)" }

    override func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        if let video = loaded, rendered != appearance {
            // The age option changes which streams YouTube hands out.
            if !rendered.hasSuffix(" \(Settings.ageBypass)") {
                load(refresh: true)
            } else {
                clear()
                render(video)
            }
        }
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .systemBackground
        navigationItem.largeTitleDisplayMode = .never
        stack.axis = .vertical
        stack.spacing = 10
        stack.translatesAutoresizingMaskIntoConstraints = false
        scroll.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(scroll)
        scroll.addSubview(stack)
        NSLayoutConstraint.activate([
            scroll.topAnchor.constraint(equalTo: view.topAnchor),
            scroll.bottomAnchor.constraint(equalTo: view.bottomAnchor),
            scroll.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            scroll.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            stack.topAnchor.constraint(equalTo: scroll.contentLayoutGuide.topAnchor, constant: 12),
            stack.bottomAnchor.constraint(equalTo: scroll.contentLayoutGuide.bottomAnchor, constant: -16),
            stack.leadingAnchor.constraint(equalTo: view.readableContentGuide.leadingAnchor),
            stack.trailingAnchor.constraint(equalTo: view.readableContentGuide.trailingAnchor),
        ])
        load(refresh: false)
    }

    private func load(refresh: Bool) {
        loaded = nil
        clear()
        let spinner = UIActivityIndicatorView(style: .large)
        spinner.startAnimating()
        stack.addArrangedSubview(spinner)
        Core.request("video", ["id": id, "refresh": refresh]) { [weak self] result in
            guard let self = self else { return }
            self.clear()
            switch result {
            case .success(let value): self.render(value as? JSON ?? [:])
            case .failure(let error):
                self.label(error.localizedDescription, .body, .secondaryLabel)
                self.button(t("Повторить", "Retry"), icon: "arrow.clockwise") { [weak self] _ in self?.load(refresh: true) }
            }
        }
    }

    private func clear() {
        stack.arrangedSubviews.forEach { $0.removeFromSuperview() }
    }

    @discardableResult
    private func label(_ text: String, _ style: UIFont.TextStyle, _ color: UIColor = .label) -> UILabel {
        let label = UILabel()
        label.text = text
        label.font = .preferredFont(forTextStyle: style)
        label.textColor = color
        label.numberOfLines = 0
        stack.addArrangedSubview(label)
        return label
    }

    private func button(_ title: String, icon: String, primary: Bool = false, action: @escaping (UIView) -> Void) {
        stack.addArrangedSubview(actionButton(title, icon: icon, primary: primary, action: action))
    }

    /// Plays with the quality and audio track from the settings.
    private func watch(_ name: String, _ streams: [JSON], _ source: UIView, ask: Bool = false) {
        let audio = Settings.pickAudio(streams)?.str("key") ?? ""
        let quality = Settings.watchQuality
        if quality == Settings.audio {
            return export(name, ["mode": "adaptive", "audio_only": true, "audio_key": audio], source, ask: ask)
        }
        let video = quality == Settings.auto ? nil : Settings.pickVideo(streams, limit: quality)
        if let video = video, video.bool("has_audio") {
            export(name, ["mode": "direct", "video_key": video.str("key")], source, ask: ask)
        } else {
            export(name, ["mode": "adaptive", "video_key": video?.str("key") ?? "", "audio_key": audio], source, ask: ask)
        }
    }

    private func chooseDownload(_ streams: [JSON], _ subtitles: [JSON]) {
        let options = DownloadOptionsViewController(streams: streams, subtitles: subtitles) { [weak self] args in
            self?.startDownload(args)
        }
        present(UINavigationController(rootViewController: options), animated: true)
    }

    /// Everything comes from the settings.
    private func quickDownload(_ streams: [JSON], _ subtitles: [JSON]) {
        let subtitle = Settings.subtitles ? Settings.pickSubtitle(subtitles) : nil
        var args: JSON = [
            "audio_keys": [Settings.pickAudio(streams)?.str("key")].compactMap { $0 },
            "subtitles": [subtitle].compactMap { $0 }.map { ["lang": $0.str("lang"), "auto": $0.bool("auto")] as JSON },
            "merge": Settings.merge,
            "sub_format": Settings.vtt ? "vtt" : "srt",
            "thumbnail": Settings.cover,
            "description": Settings.description,
        ]
        if let video = Settings.pickVideo(streams, limit: Settings.downloadQuality) {
            args["video_key"] = video.str("key")
        }
        startDownload(args)
    }

    private func render(_ video: JSON) {
        loaded = video
        rendered = appearance
        let info = video.object("info") ?? [:]
        let streams = video.list("streams")
        let subtitles = video.list("subtitles")
        let name = info.str("title")

        let cover = RemoteImageView()
        cover.contentMode = .scaleAspectFill
        cover.clipsToBounds = true
        cover.layer.cornerRadius = 16
        cover.layer.cornerCurve = .continuous
        cover.backgroundColor = .secondarySystemBackground
        cover.heightAnchor.constraint(equalTo: cover.widthAnchor, multiplier: 9.0 / 16.0).isActive = true
        stack.addArrangedSubview(cover)
        cover.load(info.str("thumbnail"), width: 960)

        label(name, .title3)
        var views = info.str("views")
        if !views.isEmpty && views.allSatisfy(\.isNumber) { views += " " + t("просмотров", "views") }
        let published = info.str("published").components(separatedBy: "T").first ?? ""
        let duration = info.bool("is_live") ? "● LIVE" : formatDuration(info.int("duration_seconds"))
        label([duration, views, published].filter { !$0.isEmpty }.joined(separator: " • "), .footnote, .secondaryLabel)
        if !info.str("author").isEmpty {
            button(info.str("author"), icon: "person.crop.circle") { [weak self] _ in
                if !info.str("author_id").isEmpty {
                    self?.openItem(kind: "channel", id: info.str("author_id"), title: info.str("author"))
                }
            }
        }

        let error = video.str("error")
        if !error.isEmpty {
            label(t("Потоки недоступны: ", "Streams unavailable: ") + error, .callout, .systemRed)
            button(t("Повторить", "Retry"), icon: "arrow.clockwise") { [weak self] _ in self?.load(refresh: true) }
            button(t("Сохранить обложку и описание", "Save cover and description"), icon: "arrow.down.circle") { [weak self] _ in
                self?.startDownload(["thumbnail": true, "description": true])
            }
        } else {
            if video.bool("partial") {
                label(t("YouTube отдаёт только начало этого видео. Нажмите «Повторить» или смените сеть.",
                        "YouTube only serves the beginning of this video. Retry or switch networks."),
                      .callout, .systemRed)
                button(t("Повторить", "Retry"), icon: "arrow.clockwise") { [weak self] _ in self?.load(refresh: true) }
            }
            let watchTitle = t("Смотреть · ", "Watch · ") + Settings.qualityName(Settings.watchQuality)
            button(watchTitle, icon: "play.fill", primary: true) { [weak self] view in
                self?.watch(name, streams, view)
            }
            button(t("Другой плеер", "Other player"), icon: "play.rectangle.on.rectangle") { [weak self] view in
                self?.watch(name, streams, view, ask: true)
            }
            button(t("Выбрать качество и дорожку", "Choose quality and audio"), icon: "slider.horizontal.3") { [weak self] view in
                self?.chooseQuality(name, streams, video.bool("has_manifest"), view)
            }
            button(t("Скачать", "Download"), icon: "arrow.down.circle.fill") { [weak self] _ in
                if Settings.oneTap {
                    self?.quickDownload(streams, subtitles)
                } else {
                    self?.chooseDownload(streams, subtitles)
                }
            }
            if Settings.oneTap {
                button(t("Параметры загрузки", "Download options"), icon: "square.and.arrow.down") { [weak self] _ in
                    self?.chooseDownload(streams, subtitles)
                }
            }
            button(t("Ссылки на потоки", "Stream links"), icon: "list.bullet") { [weak self] view in
                self?.choose(t("Отдельный поток", "Single stream"), streams.map { stream in
                    (describe(stream), {
                        let key = stream.bool("has_video") ? "video_key" : "audio_key"
                        self?.export(name, ["mode": "direct", key: stream.str("key")], view)
                    })
                }, from: view)
            }
        }
        button(t("Копировать ссылку на видео", "Copy video link"), icon: "doc.on.doc") { [weak self] _ in
            UIPasteboard.general.string = self?.watchURL
        }

        let description = UITextView()
        description.text = info.str("description")
        description.font = .preferredFont(forTextStyle: .body)
        description.isEditable = false
        description.isScrollEnabled = false
        description.dataDetectorTypes = .link
        stack.addArrangedSubview(description)
    }

    /// Audio language is only asked when there is more than one.
    private func chooseAudio(_ streams: [JSON], _ source: UIView, _ chosen: @escaping (String) -> Void) {
        let tracks = streams.filter { !$0.bool("has_video") && $0.str("container") == "mp4" }
        if Set(tracks.map { $0.str("audio_id") }).count < 2 { return chosen("") }
        choose(t("Аудиодорожка", "Audio track"), tracks.map { track in
            (describe(track), { chosen(track.str("key")) })
        }, from: source)
    }

    private func chooseQuality(_ name: String, _ streams: [JSON], _ hasManifest: Bool, _ source: UIView) {
        var options: [(String, () -> Void)] = [
            (t("Авто — все качества и дорожки", "Auto — all qualities and tracks"), { [weak self] in
                self?.export(name, ["mode": "adaptive"], source)
            }),
        ]
        for stream in streams where stream.bool("has_video") && stream.str("container") == "mp4" {
            options.append((describe(stream), { [weak self] in
                if stream.bool("has_audio") {
                    self?.export(name, ["mode": "direct", "video_key": stream.str("key")], source)
                } else {
                    self?.chooseAudio(streams, source) { audio in
                        self?.export(name, ["mode": "adaptive", "video_key": stream.str("key"), "audio_key": audio], source)
                    }
                }
            }))
        }
        options.append((t("Только звук", "Audio only"), { [weak self] in
            self?.chooseAudio(streams, source) { audio in
                self?.export(name, ["mode": "adaptive", "audio_only": true, "audio_key": audio], source)
            }
        }))
        if hasManifest {
            options.append((t("HLS-манифест YouTube", "YouTube HLS manifest"), { [weak self] in
                self?.export(name, ["mode": "manifest"], source)
            }))
        }
        choose(t("Качество", "Quality"), options, from: source)
    }

    private func export(_ name: String, _ args: JSON, _ source: UIView, ask: Bool = false) {
        var request = args
        request["id"] = id
        Core.request("export", request) { [weak self] result in
            guard let self = self else { return }
            switch result {
            case .success(let value):
                let export = value as? JSON ?? [:]
                Players.present(
                    from: self, url: export.str("url"), title: name, subtitles: export.list("subtitles"), source: source,
                    ask: ask
                )
            case .failure(let error): self.alert(error.localizedDescription)
            }
        }
    }

    private func startDownload(_ args: JSON) {
        guard Settings.warnCellular && NetworkStatus.isExpensive else { return enqueue(args) }
        choose(t("Вы в сотовой или лимитной сети", "You are on a cellular or metered network"), [
            (t("Всё равно скачать", "Download anyway"), { [weak self] in self?.enqueue(args) }),
        ])
    }

    private func enqueue(_ args: JSON) {
        var request = args
        request["id"] = id
        Core.request("download", request) { [weak self] result in
            switch result {
            case .success: self?.alert(t("Добавлено в загрузки", "Added to downloads"))
            case .failure(let error): self?.alert(error.localizedDescription)
            }
        }
    }
}

func describe(_ stream: JSON) -> String {
    let kind: String
    if !stream.bool("has_video") {
        kind = [stream.str("audio_name"), stream.bool("drc") ? "DRC" : ""].filter { !$0.isEmpty }.joined(separator: " ")
    } else {
        kind = stream.bool("has_audio") ? t("со звуком", "with audio") : ""
    }
    let codec = stream.str("codecs").components(separatedBy: ".").first ?? ""
    return [stream.str("label"), stream.str("extension"), codec, kind, formatSize(stream.int("size"))]
        .filter { !$0.isEmpty }.joined(separator: " · ")
}
