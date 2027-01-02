import AppKit
import Sparkle

/// New versions of the app, which come by themselves and take its place when it is quit.
/// Only an app from `dmg.sh` knows where they are, so one built from the source stays what it is.
@MainActor
final class Updates: NSObject, NSMenuItemValidation {
    private let sparkle = Bundle.main.object(forInfoDictionaryKey: "SUFeedURL") == nil ? nil
        : SPUStandardUpdaterController(startingUpdater: true, updaterDelegate: nil, userDriverDelegate: nil)

    func add(to menu: NSMenu) {
        guard let sparkle else { return }
        menu.addItem(withTitle: "업데이트 확인…", action: #selector(SPUStandardUpdaterController.checkForUpdates(_:)), keyEquivalent: "").target = sparkle
        menu.addItem(withTitle: "자동으로 업데이트", action: #selector(toggle(_:)), keyEquivalent: "").target = self
    }

    private var isAutomatic: Bool {
        get { sparkle?.updater.automaticallyDownloadsUpdates == true }
        set {
            // Updates are fetched by themselves only while they are also looked for.
            sparkle?.updater.automaticallyChecksForUpdates = newValue
            sparkle?.updater.automaticallyDownloadsUpdates = newValue
        }
    }

    @objc private func toggle(_ item: NSMenuItem) { isAutomatic.toggle() }

    func validateMenuItem(_ item: NSMenuItem) -> Bool {
        item.state = isAutomatic ? .on : .off
        return true
    }
}
