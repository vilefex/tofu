import UIKit

/// A segmented control above a paged list.
class SegmentedListViewController: UIViewController {
    let segments: UISegmentedControl
    let list = ListViewController()
    private let keys: [String]
    let header = UIStackView()

    var selected: String { keys[segments.selectedSegmentIndex] }

    func showSegment(_ key: String) {
        segments.selectedSegmentIndex = keys.firstIndex(of: key) ?? 0
    }

    init(_ options: [(String, String)]) {
        keys = options.map { $0.0 }
        segments = UISegmentedControl(items: options.map { $0.1 })
        segments.selectedSegmentIndex = 0
        super.init(nibName: nil, bundle: nil)
    }

    required init?(coder: NSCoder) { nil }

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .systemBackground
        segments.addTarget(self, action: #selector(changed), for: .valueChanged)
        addChild(list)
        header.axis = .vertical
        header.spacing = 8
        header.isLayoutMarginsRelativeArrangement = true
        header.directionalLayoutMargins = NSDirectionalEdgeInsets(top: 8, leading: 16, bottom: 8, trailing: 16)
        header.addArrangedSubview(segments)
        let stack = UIStackView(arrangedSubviews: [header, list.view])
        stack.axis = .vertical
        stack.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(stack)
        NSLayoutConstraint.activate([
            stack.topAnchor.constraint(equalTo: view.safeAreaLayoutGuide.topAnchor),
            stack.bottomAnchor.constraint(equalTo: view.bottomAnchor),
            stack.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            stack.trailingAnchor.constraint(equalTo: view.trailingAnchor),
        ])
        list.didMove(toParent: self)
    }

    @objc func changed() {}
}

final class SearchViewController: SegmentedListViewController, UISearchBarDelegate {
    private let search = UISearchController(searchResultsController: SuggestionsController())
    private var query = ""
    private var pending: DispatchWorkItem?

    init() {
        super.init([
            ("all", t("Все", "All")), ("videos", t("Видео", "Videos")),
            ("channels", t("Каналы", "Channels")), ("playlists", t("Плейлисты", "Playlists")),
        ])
    }

    required init?(coder: NSCoder) { nil }

    /// A changed default filter applies until something has been searched.
    override func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        if query.isEmpty { showSegment(Settings.searchFilter) }
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        search.searchBar.placeholder = t("Поиск видео и каналов", "Search videos and channels")
        search.searchBar.delegate = self
        (search.searchResultsController as? SuggestionsController)?.onPick = { [weak self] in self?.run($0) }
        navigationItem.searchController = search
        navigationItem.hidesSearchBarWhenScrolling = false
        definesPresentationContext = true
    }

    func searchBar(_ searchBar: UISearchBar, textDidChange text: String) {
        pending?.cancel()
        let work = DispatchWorkItem { [weak self] in
            Core.request("suggest", ["query": text]) { result in
                guard searchBar.text == text, let words = try? result.get() as? [String] else { return }
                (self?.search.searchResultsController as? SuggestionsController)?.words = words
            }
        }
        pending = work
        if text.count >= 2 && Settings.suggestions { DispatchQueue.main.asyncAfter(deadline: .now() + 0.25, execute: work) }
    }

    func searchBarSearchButtonClicked(_ searchBar: UISearchBar) {
        run(searchBar.text ?? "")
    }

    private func run(_ text: String) {
        let trimmed = text.trimmingCharacters(in: .whitespaces)
        guard !trimmed.isEmpty else { return }
        pending?.cancel()
        query = trimmed
        search.isActive = false
        search.searchBar.text = trimmed
        list.load("search", ["query": query, "filter": selected])
    }

    override func changed() {
        if !query.isEmpty { list.load("search", ["query": query, "filter": selected]) }
    }
}

final class SuggestionsController: UITableViewController {
    var words: [String] = [] { didSet { tableView.reloadData() } }
    var onPick: ((String) -> Void)?

    override func tableView(_ tableView: UITableView, numberOfRowsInSection section: Int) -> Int { words.count }

    override func tableView(_ tableView: UITableView, cellForRowAt indexPath: IndexPath) -> UITableViewCell {
        let cell = UITableViewCell()
        cell.textLabel?.text = words[indexPath.row]
        return cell
    }

    override func tableView(_ tableView: UITableView, didSelectRowAt indexPath: IndexPath) {
        onPick?(words[indexPath.row])
    }
}

final class ChannelViewController: SegmentedListViewController {
    private let id: String
    private let avatar = RemoteImageView()
    private let details = UILabel()
    private var about = ""

    init(id: String, name: String) {
        self.id = id
        super.init([
            ("videos", t("Видео", "Videos")), ("shorts", "Shorts"),
            ("streams", t("Трансляции", "Live")), ("playlists", t("Плейлисты", "Playlists")),
        ])
        title = name
    }

    required init?(coder: NSCoder) { nil }

    override func viewDidLoad() {
        super.viewDidLoad()
        avatar.layer.cornerRadius = 28
        avatar.clipsToBounds = true
        avatar.backgroundColor = .secondarySystemBackground
        avatar.widthAnchor.constraint(equalToConstant: 56).isActive = true
        avatar.heightAnchor.constraint(equalToConstant: 56).isActive = true
        details.font = .preferredFont(forTextStyle: .footnote)
        details.textColor = .secondaryLabel
        details.numberOfLines = 3
        let row = UIStackView(arrangedSubviews: [avatar, details])
        row.spacing = 12
        row.alignment = .center
        row.addGestureRecognizer(UITapGestureRecognizer(target: self, action: #selector(showAbout)))
        header.insertArrangedSubview(row, at: 0)
        list.onFirstPage = { [weak self] page in
            guard let self = self, let info = page.object("header") else { return }
            self.title = info.str("title")
            self.details.text = info.str("details")
            self.about = info.str("description")
            self.avatar.load(info.str("avatar"), width: 160)
        }
        changed()
    }

    @objc private func showAbout() {
        if !about.isEmpty { alert(about, title: title) }
    }

    override func changed() {
        list.load("channel", ["id": id, "tab": selected])
    }
}

final class LinkViewController: UIViewController, UITextFieldDelegate {
    private let field = UITextField()
    private let spinner = UIActivityIndicatorView(style: .medium)

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .systemBackground
        field.placeholder = "https://youtu.be/…"
        field.borderStyle = .roundedRect
        field.heightAnchor.constraint(equalToConstant: 48).isActive = true
        field.keyboardType = .URL
        field.autocapitalizationType = .none
        field.autocorrectionType = .no
        field.clearButtonMode = .whileEditing
        field.returnKeyType = .go
        field.delegate = self

        let hint = UILabel()
        hint.text = t("Видео, Shorts, трансляция, канал или плейлист", "Video, Short, live stream, channel or playlist")
        hint.textColor = .secondaryLabel
        hint.numberOfLines = 0

        let paste = actionButton(t("Вставить из буфера", "Paste from clipboard"), icon: "doc.on.clipboard") {
            [weak self] _ in self?.pasteLink()
        }
        let open = actionButton(t("Открыть", "Open"), icon: "play.fill", primary: true) { [weak self] _ in
            self?.openLink()
        }

        let stack = UIStackView(arrangedSubviews: [hint, field, open, paste, spinner])
        stack.axis = .vertical
        stack.spacing = 16
        stack.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(stack)
        NSLayoutConstraint.activate([
            stack.topAnchor.constraint(equalTo: view.safeAreaLayoutGuide.topAnchor, constant: 24),
            stack.leadingAnchor.constraint(equalTo: view.readableContentGuide.leadingAnchor),
            stack.trailingAnchor.constraint(equalTo: view.readableContentGuide.trailingAnchor),
        ])
    }

    private func pasteLink() {
        if let text = UIPasteboard.general.string { submit(text) }
    }

    private func openLink() {
        submit(field.text ?? "")
    }

    func textFieldShouldReturn(_ textField: UITextField) -> Bool {
        openLink()
        return true
    }

    func submit(_ text: String) {
        field.text = text
        field.resignFirstResponder()
        spinner.startAnimating()
        Core.request("resolve_link", ["text": text]) { [weak self] result in
            self?.spinner.stopAnimating()
            switch result {
            case .success(let value):
                let link = value as? JSON ?? [:]
                self?.openItem(kind: link.str("kind"), id: link.str("id"), title: "")
            case .failure(let error):
                self?.alert(error.localizedDescription)
            }
        }
    }
}
