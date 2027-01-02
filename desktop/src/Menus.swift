import AppKit

extension Desktop: NSMenuDelegate {
    func menus() -> NSMenu {
        let bar = NSMenu()
        func group(_ title: String) -> NSMenu {
            let menu = NSMenu(title: title)
            bar.addItem(withTitle: title, action: nil, keyEquivalent: "").submenu = menu
            return menu
        }
        let app = group("Inkplane")
        app.addItem(withTitle: "Inkplane 정보", action: #selector(NSApplication.orderFrontStandardAboutPanel(_:)), keyEquivalent: "")
        updates.add(to: app)
        app.addItem(.separator())
        app.addItem(withTitle: "Inkplane 가리기", action: #selector(NSApplication.hide(_:)), keyEquivalent: "h")
        app.addItem(withTitle: "Inkplane 종료", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
        let file = group("파일")
        func item(_ title: String, _ key: String, _ name: String) {
            let action = file.addItem(withTitle: title, action: #selector(menuCommand(_:)), keyEquivalent: key)
            action.representedObject = name
            action.target = self
        }
        item("새 문서", "n", "new")
        item("열기…", "o", "open")
        recent.delegate = self
        file.addItem(withTitle: recent.title, action: nil, keyEquivalent: "").submenu = recent
        item("로컬 복사본…", "", "recent")
        file.addItem(.separator())
        item("저장", "s", "save")
        item("다른 이름으로 저장…", "S", "saveAs")
        file.addItem(.separator())
        item("탭 닫기", "w", "closeTab")
        let edit = group("편집")
        for (title, key, action) in [("실행 취소", "z", "undo:"), ("다시 실행", "Z", "redo:"),
                                     ("오려두기", "x", "cut:"), ("복사", "c", "copy:"),
                                     ("붙여넣기", "v", "paste:"), ("모두 선택", "a", "selectAll:")] {
            edit.addItem(withTitle: title, action: NSSelectorFromString(action), keyEquivalent: key)
        }
        return bar
    }

    @objc func menuCommand(_ sender: NSMenuItem) {
        if let name = sender.representedObject as? String { performCommand(name) }
    }

    func menuNeedsUpdate(_ menu: NSMenu) {
        guard menu === recent else { return }
        menu.removeAllItems()
        let history = NSDocumentController.shared
        for url in history.recentDocumentURLs where url.isFileURL {
            let item = menu.addItem(withTitle: url.lastPathComponent, action: #selector(openAgain(_:)), keyEquivalent: "")
            item.representedObject = url
            item.target = self
        }
        if menu.items.isEmpty { menu.addItem(withTitle: "최근 문서 없음", action: nil, keyEquivalent: ""); return }
        menu.addItem(.separator())
        menu.addItem(withTitle: "목록 지우기", action: #selector(NSDocumentController.clearRecentDocuments(_:)), keyEquivalent: "").target = history
    }

    @objc func openAgain(_ item: NSMenuItem) {
        if let url = item.representedObject as? URL { enqueue([url]) }
    }
}
