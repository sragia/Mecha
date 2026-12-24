import AppKit
import MechaKit
import UniformTypeIdentifiers
import WebKit

// The macOS home of the control window. The window itself is the page in panel/, the same as on
// Windows. This app starts the backend, carries its messages, and does what only a Mac app can:
// the Dock icon, folders dropped on it, the open panel, and bringing the game to the front.

signal(SIGPIPE, SIG_IGN) // a backend that is gone is noticed when reading
let delegate = AppDelegate()
NSApplication.shared.delegate = delegate
NSApplication.shared.setActivationPolicy(.regular)
NSApplication.shared.run()

final class AppDelegate: NSObject, NSApplicationDelegate, WKScriptMessageHandler, WKUIDelegate {
    private let isAttached = CommandLine.arguments.contains("--attached")
    private var window: NSWindow!
    private var web: PanelView!
    private var connection: Connection?
    /// The page listens from `ready` on; what arrives earlier waits here.
    private var isReady = false
    private var early: [String] = []
    private var isDone = false
    private var isQuitting = false

    func applicationDidFinishLaunching(_ notification: Notification) {
        NSWindow.allowsAutomaticWindowTabbing = false
        NSApp.mainMenu = mainMenu()
        guard let root = try? BackendFinder.root() else { return fail(BackendFinder.Failure.noBackend) }
        let settings = WKWebViewConfiguration()
        settings.setURLSchemeHandler(PanelFiles(folder: root.appending(path: "panel")), forURLScheme: "mecha")
        settings.userContentController.add(self, name: "mecha")
        web = PanelView(frame: NSRect(x: 0, y: 0, width: 960, height: 720), configuration: settings)
        web.uiDelegate = self
        web.underPageBackgroundColor = .windowBackgroundColor
        web.registerForDraggedTypes([.fileURL])
        web.onDrop = { [weak self] in self?.open($0) }
        window = NSWindow(contentRect: web.frame, styleMask: [.titled, .closable, .miniaturizable, .resizable], backing: .buffered, defer: false)
        window.title = "Mecha"
        window.contentView = web
        window.contentMinSize = NSSize(width: 380, height: 420)
        window.isReleasedWhenClosed = false
        window.center()
        window.setFrameAutosaveName("control")
        web.load(URLRequest(url: URL(string: "mecha://panel/index.html")!))
        window.makeKeyAndOrderFront(nil)
        // `mecha dev` starts the program itself, which leaves it behind the terminal.
        if isAttached { NSApp.activate() }
        Task { await connect(root: root) }
    }

    // The backend ---------------------------------------------------------------------------------

    private func connect(root: URL) async {
        do {
            let link = isAttached ? Connection.attached() : try Connection.launch(node: await BackendFinder.node(), root: root)
            connection = link
            for await line in link.lines {
                let text = String(decoding: line, as: UTF8.self)
                if text.hasPrefix(#"{"type":"bye""#) { return finish() }
                tell("mechaReceive", text)
            }
            if isQuitting { finish() } else { tell("mechaLost") }
        } catch {
            fail(error)
        }
    }

    /// Calls a function of the page. `json` is valid JSON, which is also a JavaScript expression.
    private func tell(_ function: String, _ json: String = "") {
        let call = "\(function)(\(json))"
        if isReady { web.evaluateJavaScript(call) } else { early.append(call) }
    }

    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        guard let body = message.body as? [String: Any] else { return }
        switch body["native"] as? String {
        case nil:
            guard let data = try? JSONSerialization.data(withJSONObject: body) else { return }
            try? connection?.send(data)
        case "ready":
            isReady = true
            early.forEach { web.evaluateJavaScript($0) }
            early = []
        case "copy":
            NSPasteboard.general.clearContents()
            NSPasteboard.general.setString(body["value"] as? String ?? "", forType: .string)
        case "chooseFolder": chooseFolder(then: body["value"] as? String ?? "mechaOpen")
        case "chooseImage": chooseImage()
        case "game": game = body["value"] as? Int
        case "showGame": showGame()
        default: break
        }
    }

    // Folders and the game ------------------------------------------------------------------------

    private func open(_ urls: [URL]) { give("mechaOpen", urls) }

    private func give(_ function: String, _ urls: [URL]) {
        guard !urls.isEmpty, let data = try? JSONEncoder().encode(urls.map(\.path)) else { return }
        tell(function, String(decoding: data, as: UTF8.self))
    }

    func application(_ application: NSApplication, open urls: [URL]) { open(urls) }

    private func chooseFolder(then function: String) {
        guard ["mechaOpen", "mechaAdd"].contains(function) else { return }
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.allowsMultipleSelection = true
        panel.message = "Choose an addon folder"
        panel.beginSheetModal(for: window) { if $0 == .OK { self.give(function, panel.urls) } }
    }

    private func chooseImage() {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [.png, .jpeg]
        panel.message = "Choose a background for the game window"
        panel.beginSheetModal(for: window) { if $0 == .OK { self.give("mechaBackground", panel.urls) } }
    }

    private var game: Int?

    private func showGame() {
        guard let game, let app = NSRunningApplication(processIdentifier: pid_t(game)) else { return }
        NSApp.yieldActivation(to: app)
        app.activate(from: .current, options: .activateAllWindows)
    }

    /// The game has no Dock icon of its own, so a click on this one brings both windows forward.
    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows: Bool) -> Bool {
        showGame()
        Task {
            try? await Task.sleep(for: .milliseconds(150))
            NSApp.activate()
        }
        return true
    }

    // Closing -------------------------------------------------------------------------------------

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }

    /// Waits until the game has saved its settings: the backend says "bye", or ends.
    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        guard !isDone, let connection else { return .terminateNow }
        if !isQuitting {
            isQuitting = true
            try? connection.send(Data(#"{"id":"quit","command":"quit"}"#.utf8))
            Task {
                try? await Task.sleep(for: .seconds(30))
                finish()
            }
        }
        return .terminateLater
    }

    private func finish() {
        guard !isDone else { return }
        isDone = true
        if isQuitting { NSApp.reply(toApplicationShouldTerminate: true) } else { NSApp.terminate(nil) }
    }

    private func fail(_ error: Error) {
        let alert = NSAlert()
        alert.messageText = error.localizedDescription
        alert.informativeText = (error as? LocalizedError)?.recoverySuggestion ?? ""
        alert.addButton(withTitle: "Quit")
        if case BackendFinder.Failure.noNode = error { alert.addButton(withTitle: "Choose Node.js…") }
        if alert.runModal() == .alertSecondButtonReturn {
            let panel = NSOpenPanel()
            panel.showsHiddenFiles = true
            if panel.runModal() == .OK, let url = panel.url, let root = try? BackendFinder.root() {
                UserDefaults.standard.set(url.path, forKey: BackendFinder.nodeKey)
                Task { await connect(root: root) }
                return
            }
        }
        isDone = true
        NSApp.terminate(nil)
    }

    // The page's confirm() ------------------------------------------------------------------------

    func webView(_ webView: WKWebView, runJavaScriptConfirmPanelWithMessage message: String, initiatedByFrame frame: WKFrameInfo) async -> Bool {
        let alert = NSAlert()
        alert.messageText = message
        alert.addButton(withTitle: "Delete and Restart")
        alert.addButton(withTitle: "Cancel")
        return await alert.beginSheetModal(for: window) == .alertFirstButtonReturn
    }

    /// Shortcuts of the page itself (reload, console, tabs) are not here, so that it gets the keys.
    private func mainMenu() -> NSMenu {
        let main = NSMenu()
        func menu(_ title: String, _ items: [(String, Selector?, String)]) {
            let menu = NSMenu(title: title)
            for (name, action, key) in items {
                menu.addItem(name.isEmpty ? .separator() : NSMenuItem(title: name, action: action, keyEquivalent: key))
            }
            let item = NSMenuItem()
            item.submenu = menu
            main.addItem(item)
        }
        menu("Mecha", [("About Mecha", #selector(NSApplication.orderFrontStandardAboutPanel(_:)), ""), ("", nil, ""),
                       ("Hide Mecha", #selector(NSApplication.hide(_:)), "h"), ("", nil, ""), ("Quit Mecha", #selector(NSApplication.terminate(_:)), "q")])
        menu("Edit", [("Undo", Selector(("undo:")), "z"), ("Redo", Selector(("redo:")), "Z"), ("", nil, ""), ("Cut", #selector(NSText.cut(_:)), "x"),
                      ("Copy", #selector(NSText.copy(_:)), "c"), ("Paste", #selector(NSText.paste(_:)), "v"), ("Select All", #selector(NSText.selectAll(_:)), "a")])
        menu("Window", [("Minimize", #selector(NSWindow.performMiniaturize(_:)), "m"), ("Close", #selector(NSWindow.performClose(_:)), "w")])
        return main
    }
}

/// Folders dropped on the window arrive with their real paths, which a page cannot see.
final class PanelView: WKWebView {
    var onDrop: ([URL]) -> Void = { _ in }

    private func urls(_ info: NSDraggingInfo) -> [URL] {
        info.draggingPasteboard.readObjects(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) as? [URL] ?? []
    }
    override func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation { urls(sender).isEmpty ? super.draggingEntered(sender) : .link }
    override func draggingUpdated(_ sender: NSDraggingInfo) -> NSDragOperation { urls(sender).isEmpty ? super.draggingUpdated(sender) : .link }
    override func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
        let dropped = urls(sender)
        guard !dropped.isEmpty else { return super.performDragOperation(sender) }
        onDrop(dropped)
        return true
    }
}

/// Gives the page its files from the Mecha folder, so a change shows without building the app.
final class PanelFiles: NSObject, WKURLSchemeHandler {
    private let folder: URL
    private static let types = ["html": "text/html", "css": "text/css", "js": "text/javascript"]

    init(folder: URL) { self.folder = folder }

    func webView(_ webView: WKWebView, start task: any WKURLSchemeTask) {
        let url = task.request.url!
        let name = url.lastPathComponent
        guard let type = Self.types[url.pathExtension], let data = try? Data(contentsOf: folder.appending(path: name)) else {
            return task.didFailWithError(URLError(.fileDoesNotExist))
        }
        let headers = ["Content-Type": "\(type); charset=utf-8", "Cache-Control": "no-store"]
        task.didReceive(HTTPURLResponse(url: url, statusCode: 200, httpVersion: nil, headerFields: headers)!)
        task.didReceive(data)
        task.didFinish()
    }
    func webView(_ webView: WKWebView, stop task: any WKURLSchemeTask) {}
}
