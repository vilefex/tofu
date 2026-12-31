import UIKit

final class DownloadsViewController: UITableViewController {
    private var records: [JSON] = []
    private var timer: Timer?
    private let empty = UILabel()

    override func viewDidLoad() {
        super.viewDidLoad()
        empty.text = t("Здесь появятся загрузки", "Downloads will appear here")
        empty.textAlignment = .center
        empty.textColor = .secondaryLabel
        tableView.backgroundView = empty
    }

    override func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        refresh()
        timer = Timer.scheduledTimer(withTimeInterval: 0.7, repeats: true) { [weak self] _ in
            guard let self = self, self.records.contains(where: Self.isActive) else { return }
            self.refresh()
        }
    }

    override func viewWillDisappear(_ animated: Bool) {
        super.viewWillDisappear(animated)
        timer?.invalidate()
        UIApplication.shared.isIdleTimerDisabled = false
    }

    private static func isActive(_ record: JSON) -> Bool {
        ["queued", "running"].contains(record.str("state"))
    }

    private func refresh() {
        Core.request("downloads") { [weak self] result in
            guard let self = self, let list = try? result.get() as? [JSON] else { return }
            self.records = list
            self.empty.isHidden = !list.isEmpty
            // iOS would suspend the transfer once the screen locks.
            UIApplication.shared.isIdleTimerDisabled = list.contains(where: Self.isActive)
            self.tableView.reloadData()
        }
    }

    override func tableView(_ tableView: UITableView, numberOfRowsInSection section: Int) -> Int { records.count }

    override func tableView(_ tableView: UITableView, cellForRowAt path: IndexPath) -> UITableViewCell {
        let record = records[path.row]
        let cell = UITableViewCell(style: .subtitle, reuseIdentifier: nil)
        cell.textLabel?.text = record.str("title")
        cell.textLabel?.numberOfLines = 2
        cell.detailTextLabel?.textColor = .secondaryLabel
        cell.detailTextLabel?.numberOfLines = 3
        let done = record.int("downloaded")
        let total = record.int("total")
        switch record.str("state") {
        case "queued": cell.detailTextLabel?.text = t("В очереди", "Queued")
        case "running":
            let percent = total > 0 ? " · \(done * 100 / total)%" : ""
            cell.detailTextLabel?.text = "\(formatSize(done)) / \(formatSize(total))\(percent)"
        case "done":
            let kinds = record.list("files").map { $0.str("label") }.joined(separator: ", ")
            cell.detailTextLabel?.text = "\(formatSize(done)) • \(kinds)"
        case "cancelled": cell.detailTextLabel?.text = t("Отменено", "Cancelled")
        default: cell.detailTextLabel?.text = t("Ошибка: ", "Error: ") + record.str("error")
        }
        return cell
    }

    private func url(_ record: JSON, _ file: JSON) -> URL {
        URL(fileURLWithPath: record.str("dir")).appendingPathComponent(file.str("name"))
    }

    override func tableView(_ tableView: UITableView, didSelectRowAt path: IndexPath) {
        tableView.deselectRow(at: path, animated: true)
        let record = records[path.row]
        let cell = tableView.cellForRow(at: path)
        let state = record.str("state")
        let files = record.list("files").map { url(record, $0) }
        var options: [(String, () -> Void)] = []
        if state == "done" {
            options.append((t("Открыть в плеере", "Open in player"), { [weak self] in self?.play(record, cell) }))
            options.append((t("Открыть отдельный файл…", "Open a single file…"), { [weak self] in
                guard let self = self else { return }
                self.choose(t("Файл", "File"), record.list("files").map { file in
                    (file.str("name"), { self.share([self.url(record, file)], cell) })
                }, from: cell)
            }))
            options.append((t("Сохранить в «Файлы»", "Save to Files"), { [weak self] in
                self?.present(UIDocumentPickerViewController(forExporting: files, asCopy: true), animated: true)
            }))
            options.append((t("Поделиться / в Фото", "Share / save to Photos"), { [weak self] in self?.share(files, cell) }))
        }
        if Self.isActive(record) {
            options.append((t("Отменить", "Cancel"), { [weak self] in self?.command("cancel", record) }))
        }
        if state == "failed" || state == "cancelled" {
            options.append((t("Повторить", "Retry"), { [weak self] in self?.command("retry", record) }))
        }
        options.append((t("Открыть страницу видео", "Open video page"), { [weak self] in
            self?.openItem(kind: "video", id: record.str("video_id"), title: "")
        }))
        options.append((t("Удалить", "Delete"), { [weak self] in self?.command("delete", record) }))
        choose(record.str("title"), options, from: cell)
    }

    private func command(_ method: String, _ record: JSON) {
        Core.request(method, ["download_id": record.str("id")]) { [weak self] result in
            if case .failure(let error) = result { self?.alert(error.localizedDescription) }
            self?.refresh()
        }
    }

    /// A merged file is handed over directly; separate tracks are joined by a local playlist.
    private func play(_ record: JSON, _ source: UIView?) {
        if let muxed = record.list("files").first(where: { $0.str("role") == "video" }) {
            return share([url(record, muxed)], source)
        }
        Core.request("export_download", ["download_id": record.str("id")]) { [weak self] result in
            guard let self = self else { return }
            let playlist = (try? result.get() as? JSON)?.str("playlist") ?? ""
            if playlist.isEmpty {
                self.share(record.list("files").map { self.url(record, $0) }, source)
            } else {
                Players.present(from: self, url: playlist, title: record.str("title"), source: source)
            }
        }
    }

    /// The system sheet offers "Open in VLC / Outplayer / nPlayer" for local files.
    private func share(_ files: [URL], _ source: UIView?) {
        let sheet = UIActivityViewController(activityItems: files, applicationActivities: nil)
        anchor(sheet, source)
        present(sheet, animated: true)
    }
}
