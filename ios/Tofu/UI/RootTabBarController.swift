import UIKit

final class RootTabBarController: UITabBarController {
    private let link = LinkViewController()

    override func viewDidLoad() {
        super.viewDidLoad()
        UINavigationBar.appearance().prefersLargeTitles = true
        func tab(_ controller: UIViewController, _ title: String, _ icon: String) -> UINavigationController {
            controller.title = title
            let navigation = UINavigationController(rootViewController: controller)
            navigation.tabBarItem = UITabBarItem(title: title, image: UIImage(systemName: icon), selectedImage: nil)
            return navigation
        }
        viewControllers = [
            tab(SearchViewController(), t("Поиск", "Search"), "magnifyingglass"),
            tab(link, t("Ссылка", "Link"), "link"),
            tab(DownloadsViewController(), t("Загрузки", "Downloads"), "arrow.down.circle"),
            tab(SettingsViewController(), t("Настройки", "Settings"), "gearshape"),
        ]
    }

    func open(link text: String) {
        loadViewIfNeeded()
        selectedIndex = 1
        link.navigationController?.popToRootViewController(animated: false)
        link.loadViewIfNeeded()
        link.submit(text)
    }
}
