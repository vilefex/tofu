import UIKit

final class ItemCell: UITableViewCell {
    private let thumbnail = RemoteImageView()
    private let title = UILabel()
    private let author = UILabel()
    private let details = UILabel()
    private let badge = BadgeLabel()
    private var width: NSLayoutConstraint!

    override init(style: UITableViewCell.CellStyle, reuseIdentifier: String?) {
        super.init(style: style, reuseIdentifier: reuseIdentifier)
        thumbnail.contentMode = .scaleAspectFill
        thumbnail.clipsToBounds = true
        thumbnail.layer.cornerRadius = 12
        thumbnail.layer.cornerCurve = .continuous
        thumbnail.backgroundColor = .secondarySystemBackground
        title.font = .preferredFont(forTextStyle: .subheadline)
        title.numberOfLines = 2
        for label in [author, details] {
            label.font = .preferredFont(forTextStyle: .caption1)
            label.textColor = .secondaryLabel
        }
        details.numberOfLines = 2
        let text = UIStackView(arrangedSubviews: [title, author, details])
        text.axis = .vertical
        text.spacing = 2
        let row = UIStackView(arrangedSubviews: [thumbnail, text])
        row.spacing = 10
        row.alignment = .center
        row.translatesAutoresizingMaskIntoConstraints = false
        contentView.addSubview(row)
        badge.translatesAutoresizingMaskIntoConstraints = false
        contentView.addSubview(badge)
        width = thumbnail.widthAnchor.constraint(equalToConstant: 136)
        NSLayoutConstraint.activate([
            width,
            thumbnail.heightAnchor.constraint(equalToConstant: 77),
            row.leadingAnchor.constraint(equalTo: contentView.layoutMarginsGuide.leadingAnchor),
            row.trailingAnchor.constraint(equalTo: contentView.layoutMarginsGuide.trailingAnchor),
            row.topAnchor.constraint(equalTo: contentView.topAnchor, constant: 8),
            row.bottomAnchor.constraint(lessThanOrEqualTo: contentView.bottomAnchor, constant: -8),
            badge.trailingAnchor.constraint(equalTo: thumbnail.trailingAnchor, constant: -5),
            badge.bottomAnchor.constraint(equalTo: thumbnail.bottomAnchor, constant: -5),
        ])
    }

    required init?(coder: NSCoder) { nil }

    func bind(_ item: JSON) {
        let kind = item.str("kind")
        width.constant = kind == "channel" ? 77 : 136
        thumbnail.load(item.str("thumbnail"), width: 360)
        title.text = item.str("title")
        author.text = item.str("author")
        author.isHidden = item.str("author").isEmpty
        if item.bool("is_live") {
            badge.text = "● LIVE"
        } else if kind == "playlist" {
            badge.text = t("Плейлист", "Playlist")
        } else {
            badge.text = kind == "channel" ? "" : item.str("duration")
        }
        badge.textColor = item.bool("is_live") ? .systemRed : .white
        badge.isHidden = badge.text?.isEmpty ?? true
        details.text = [kind == "channel" ? t("Канал", "Channel") : "", item.str("details")]
            .filter { !$0.isEmpty }.joined(separator: " • ")
    }
}

/// Duration over the corner of a thumbnail.
private final class BadgeLabel: UILabel {
    override init(frame: CGRect) {
        super.init(frame: frame)
        font = .systemFont(ofSize: 11, weight: .semibold)
        textAlignment = .center
        backgroundColor = UIColor.black.withAlphaComponent(0.75)
        layer.cornerRadius = 5
        clipsToBounds = true
    }

    required init?(coder: NSCoder) { nil }

    override var intrinsicContentSize: CGSize {
        let size = super.intrinsicContentSize
        return CGSize(width: size.width + 10, height: size.height + 3)
    }
}

/// Endless list of videos, channels and playlists; the next page is loaded on demand.
class ListViewController: UITableViewController {
    private var method: String
    private var args: JSON
    private var items: [JSON] = []
    private var continuation = ""
    private var loading = false
    private var generation = 0
    private let status = UILabel()
    var onFirstPage: ((JSON) -> Void)?

    init(method: String = "", args: JSON = [:], title: String = "") {
        self.method = method
        self.args = args
        super.init(style: .plain)
        self.title = title
    }

    required init?(coder: NSCoder) { nil }

    override func viewDidLoad() {
        super.viewDidLoad()
        tableView.register(ItemCell.self, forCellReuseIdentifier: "item")
        tableView.rowHeight = 93
        tableView.keyboardDismissMode = .onDrag
        status.textAlignment = .center
        status.textColor = .secondaryLabel
        status.numberOfLines = 0
        status.isUserInteractionEnabled = true
        status.addGestureRecognizer(UITapGestureRecognizer(target: self, action: #selector(retry)))
        tableView.backgroundView = status
        if !method.isEmpty { reload() }
    }

    func load(_ method: String, _ args: JSON) {
        self.method = method
        self.args = args
        reload()
    }

    private func reload() {
        generation += 1
        loading = false
        continuation = ""
        items = []
        tableView.reloadData()
        fetch()
    }

    @objc private func retry() {
        if items.isEmpty && !method.isEmpty { fetch() }
    }

    private func fetch() {
        guard !loading else { return }
        loading = true
        let first = items.isEmpty
        if first { status.text = t("Загрузка…", "Loading…") }
        var request = args
        request["continuation"] = continuation
        let current = generation
        Core.request(method, request) { [weak self] result in
            guard let self = self, current == self.generation else { return }
            self.loading = false
            switch result {
            case .success(let value):
                let page = value as? JSON ?? [:]
                let more = page.list("items")
                self.items += more
                self.continuation = more.isEmpty ? "" : page.str("continuation")
                if first { self.onFirstPage?(page) }
                self.status.text = self.items.isEmpty ? t("Ничего не найдено", "Nothing found") : ""
                self.tableView.reloadData()
            case .failure(let error):
                if first {
                    self.status.text = "\(error.localizedDescription)\n\n\(t("Нажмите, чтобы повторить", "Tap to retry"))"
                } else {
                    self.continuation = ""
                }
            }
        }
    }

    override func tableView(_ tableView: UITableView, numberOfRowsInSection section: Int) -> Int { items.count }

    override func tableView(_ tableView: UITableView, cellForRowAt indexPath: IndexPath) -> UITableViewCell {
        let cell = tableView.dequeueReusableCell(withIdentifier: "item", for: indexPath)
        (cell as? ItemCell)?.bind(items[indexPath.row])
        return cell
    }

    override func tableView(_ tableView: UITableView, willDisplay cell: UITableViewCell, forRowAt indexPath: IndexPath) {
        if indexPath.row >= items.count - 4 && !continuation.isEmpty { fetch() }
    }

    override func tableView(_ tableView: UITableView, didSelectRowAt indexPath: IndexPath) {
        tableView.deselectRow(at: indexPath, animated: true)
        let item = items[indexPath.row]
        // Search results live inside a container: navigate with whoever owns the stack.
        openItem(kind: item.str("kind"), id: item.str("id"), title: item.str("title"))
    }
}
