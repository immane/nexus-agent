import AppKit
import ImageIO
import Security
import UniformTypeIdentifiers
import WebKit

private final class TitlebarDragView: NSView {
    override func mouseDown(with event: NSEvent) {
        window?.performDrag(with: event)
    }
}

private final class WorkspaceWebView: WKWebView {
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool {
        // Let one click activate the window and reach the WebKit control.
        if event?.type == .leftMouseDown { return true }
        return super.acceptsFirstMouse(for: event)
    }
}

private final class WorkspaceWindow: NSWindow {
    private var mouseDownForDrag: NSEvent?

    override func sendEvent(_ event: NSEvent) {
        switch event.type {
        case .leftMouseDown: mouseDownForDrag = event
        case .leftMouseUp: mouseDownForDrag = nil
        default: break
        }
        super.sendEvent(event)
    }

    func beginTitlebarDrag() {
        guard !styleMask.contains(.fullScreen), NSEvent.pressedMouseButtons & 1 != 0,
              let event = mouseDownForDrag,
              ProcessInfo.processInfo.systemUptime - event.timestamp < 0.5 else { return }
        mouseDownForDrag = nil
        performDrag(with: event)
    }
}

@MainActor
private final class TitlebarDragHandler: NSObject, WKScriptMessageHandler {
    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        guard message.frameInfo.isMainFrame,
              let window = message.webView?.window as? WorkspaceWindow else { return }
        window.beginTitlebarDrag()
    }
}

@MainActor
private final class ImageMenuHandler: NSObject, WKScriptMessageHandler, WKDownloadDelegate, NSWindowDelegate {
    static let script = """
        document.addEventListener('contextmenu', event => {
            if (!event.isTrusted || !(event.target instanceof Element)) return;
            const image = event.target.closest('img, canvas.md-image');
            if (!image) return;
            let source;
            if (image instanceof HTMLCanvasElement) {
                try { source = image.toDataURL('image/png'); } catch { return; }
            } else {
                if (!image.complete || !image.naturalWidth) return;
                source = image.currentSrc || image.src;
            }
            if (!source || source.length > 24 * 1024 * 1024) return;
            const url = new URL(source, location.href);
            if (!(url.protocol === 'https:' || url.origin === location.origin ||
                  url.href.startsWith('data:image/'))) return;
            event.preventDefault();
            window.webkit.messageHandlers.imageMenu.postMessage(source);
        }, true);
        """

    private struct ImageDownload {
        let directory: URL
        let save: Bool
        var name: String
        var progress: NSKeyValueObservation?
    }

    nonisolated private static let maxBytes = 16 * 1024 * 1024
    private let origin: URL
    private var downloads: [ObjectIdentifier: ImageDownload] = [:]
    private var previews: [ObjectIdentifier: NSWindow] = [:]

    init(origin: URL) { self.origin = origin }

    private func isLocal(_ url: URL) -> Bool {
        url.scheme == origin.scheme && url.host == origin.host && url.port == origin.port
    }

    private func isImageURL(_ url: URL) -> Bool {
        guard url.user == nil, url.password == nil else { return false }
        switch url.scheme {
        case "https": return url.host != nil
        case "http": return isLocal(url)
        case "blob": return url.absoluteString.hasPrefix("blob:\(origin.absoluteString)/")
        case "data": return url.absoluteString.hasPrefix("data:image/")
        default: return false
        }
    }

    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        guard message.frameInfo.isMainFrame, let frameURL = message.frameInfo.request.url,
              isLocal(frameURL), let view = message.webView, let window = view.window, window.isVisible,
              let source = message.body as? String, source.utf8.count <= 24 * 1024 * 1024,
              let url = URL(string: source), isImageURL(url) else { return }
        let menu = NSMenu()
        for (title, action) in [("Open Image in New Window", #selector(openImage(_:))),
                                ("Download Image…", #selector(saveImage(_:)))] {
            let item = NSMenuItem(title: title, action: action, keyEquivalent: "")
            item.target = self
            item.representedObject = (view, url)
            menu.addItem(item)
        }
        let point = view.convert(window.convertPoint(fromScreen: NSEvent.mouseLocation), from: nil)
        menu.popUp(positioning: nil, at: point, in: view)
    }

    @objc private func openImage(_ sender: NSMenuItem) { start(sender, save: false) }
    @objc private func saveImage(_ sender: NSMenuItem) { start(sender, save: true) }

    private func start(_ sender: NSMenuItem, save: Bool) {
        guard let (view, url) = sender.representedObject as? (WKWebView, URL) else { return }
        view.startDownload(using: URLRequest(url: url)) { download in
            let directory = FileManager.default.temporaryDirectory
                .appendingPathComponent("nxa-image-\(UUID().uuidString)", isDirectory: true)
            do {
                try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: false,
                                                        attributes: [.posixPermissions: 0o700])
                let id = ObjectIdentifier(download)
                let progress = download.progress.observe(\.completedUnitCount) { [weak self, weak download] progress, _ in
                    guard progress.completedUnitCount > Self.maxBytes else { return }
                    Task { @MainActor in
                        guard let self, let download, self.downloads[id] != nil else { return }
                        self.downloads[id]?.progress?.invalidate()
                        let _ = await download.cancel()
                        guard self.downloads[id] != nil else { return }
                        self.removeDownload(id)
                        self.showError(in: download.webView?.window)
                    }
                }
                self.downloads[id] = ImageDownload(directory: directory, save: save, name: "Image", progress: progress)
                download.delegate = self
            } catch {
                download.cancel(nil)
                self.showError(in: view.window)
            }
        }
    }

    func download(_ download: WKDownload, decideDestinationUsing response: URLResponse,
                  suggestedFilename: String) async -> URL? {
        let id = ObjectIdentifier(download)
        guard var entry = downloads[id] else { return nil }
        guard let url = response.url, isImageURL(url), response.expectedContentLength <= Self.maxBytes,
              (response as? HTTPURLResponse).map({ (200...299).contains($0.statusCode) }) ?? true else {
            removeDownload(id)
            showError(in: download.webView?.window)
            return nil
        }
        let leaf = (suggestedFilename as NSString).lastPathComponent
        if url.scheme == "http" || url.scheme == "https" {
            entry.name = String(leaf.filter { $0.isASCII && ($0.isLetter || $0.isNumber || " ._-".contains($0)) }.prefix(160))
        }
        downloads[id] = entry
        return entry.directory.appendingPathComponent("image")
    }

    func download(_ download: WKDownload, decidedPolicyForHTTPRedirection response: HTTPURLResponse,
                  newRequest request: URLRequest) async -> WKDownload.RedirectPolicy {
        guard let from = response.url, let to = request.url else { return .cancel }
        if isImageURL(to) && (isLocal(from) ? isLocal(to)
            : to.scheme == "https" && from.host == to.host && from.port == to.port) {
            return .allow
        }
        let id = ObjectIdentifier(download)
        if downloads[id] != nil {
            removeDownload(id)
            showError(in: download.webView?.window,
                      detail: "The image redirects outside its original site or to an unsupported URL. Try opening or saving it in your browser.")
        }
        return .cancel
    }

    func downloadDidFinish(_ download: WKDownload) {
        let id = ObjectIdentifier(download)
        guard let entry = downloads[id] else { return }
        defer { removeDownload(id) }
        let file = entry.directory.appendingPathComponent("image")
        guard let size = try? file.resourceValues(forKeys: [.fileSizeKey]).fileSize, size <= Self.maxBytes,
              let source = CGImageSourceCreateWithURL(file as CFURL, nil),
              let type = CGImageSourceGetType(source), let imageType = UTType(type as String),
              imageType.conforms(to: .image) else {
            showError(in: download.webView?.window)
            return
        }
        let stem = (entry.name as NSString).deletingPathExtension
        let name = stem.isEmpty || stem == "." || stem == ".." ? "Image" : stem
        if entry.save {
            guard let data = try? Data(contentsOf: file) else {
                showError(in: download.webView?.window)
                return
            }
            let owner = download.webView?.window
            let panel = NSSavePanel()
            panel.allowedContentTypes = [imageType]
            panel.nameFieldStringValue = name + (imageType.preferredFilenameExtension.map { ".\($0)" } ?? "")
            let complete: (NSApplication.ModalResponse) -> Void = { result in
                guard result == .OK, let destination = panel.url else { return }
                do { try data.write(to: destination, options: .atomic) }
                catch { self.showError(in: owner) }
            }
            if let owner { panel.beginSheetModal(for: owner, completionHandler: complete) }
            else { panel.begin(completionHandler: complete) }
            return
        }
        let options = [kCGImageSourceCreateThumbnailFromImageAlways: true,
                       kCGImageSourceCreateThumbnailWithTransform: true,
                       kCGImageSourceThumbnailMaxPixelSize: 2400] as CFDictionary
        guard let preview = CGImageSourceCreateThumbnailAtIndex(source, 0, options) else {
            showError(in: download.webView?.window)
            return
        }
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 800, height: 600),
                              styleMask: [.titled, .closable, .miniaturizable, .resizable],
                              backing: .buffered, defer: false)
        window.title = name
        window.isReleasedWhenClosed = false
        window.delegate = self
        previews[ObjectIdentifier(window)] = window
        let image = NSImageView(image: NSImage(cgImage: preview, size: .zero))
        image.imageScaling = .scaleProportionallyUpOrDown
        window.contentView = image
        window.center()
        window.makeKeyAndOrderFront(nil)
    }

    func windowWillClose(_ notification: Notification) {
        guard let window = notification.object as? NSWindow else { return }
        previews.removeValue(forKey: ObjectIdentifier(window))
    }

    func download(_ download: WKDownload, didFailWithError error: any Error, resumeData: Data?) {
        let id = ObjectIdentifier(download)
        guard downloads[id] != nil else { return }
        removeDownload(id)
        showError(in: download.webView?.window)
    }

    private func removeDownload(_ id: ObjectIdentifier) {
        if let entry = downloads.removeValue(forKey: id) {
            try? FileManager.default.removeItem(at: entry.directory)
        }
    }

    private func showError(in window: NSWindow?,
                           detail: String = "The image may be unavailable, unsupported, or larger than 16 MB.") {
        let alert = NSAlert()
        alert.messageText = "Could not open or save this image."
        alert.informativeText = detail
        if let window { alert.beginSheetModal(for: window) }
        else { alert.runModal() }
    }
}

@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate, NSMenuItemValidation, NSWindowDelegate, WKNavigationDelegate, WKUIDelegate {
    private let port = 8471
    private let titlebarHeight = 52
    private let windowControlsWidth = 96
    private var statusItem: NSStatusItem!
    private var server: Process?
    private var logHandle: FileHandle?
    private var restarting = false
    private var choosingProject = false
    private var window: NSWindow?
    private var titlebarDragView: NSView?
    private var fullScreenLayout = false
    private var webView: WKWebView?
    private var serviceReady = false
    private var openingInterfaceFor: Process?
    private var serverToken: String?
    private var serverExecutable: URL {
        Bundle.main.bundleURL.appendingPathComponent("Contents/Resources/nxa-server")
    }
    private var logURL: URL {
        FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent("Library/Logs/nxa/server.log")
    }
    private var supportURL: URL {
        FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent("Library/Application Support/nxa/desktop", isDirectory: true)
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        NSApp.setActivationPolicy(.accessory)
        installMainMenu()
        statusItem = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
        statusItem.button?.image = NSImage(
            systemSymbolName: "sparkle",
            accessibilityDescription: "nxa"
        )
        rebuildMenu()
        openInterface()
    }

    func applicationWillTerminate(_ notification: Notification) {
        server?.terminate()
        serverToken = nil
        try? logHandle?.close()
    }

    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        openInterface()
        return true
    }

    func application(_ application: NSApplication, open urls: [URL]) {
        if urls.contains(where: { $0.absoluteString == "nxa://open-project" }) {
            chooseProject()
        }
    }

    private func rebuildMenu() {
        let menu = NSMenu()
        let statusTitle = serviceReady ? "Service Running" : server?.isRunning == true ? "Service Starting" : "Service Stopped"
        let status = NSMenuItem(title: statusTitle, action: nil, keyEquivalent: "")
        status.isEnabled = false
        menu.addItem(status)
        menu.addItem(.separator())
        menu.addItem(item("Open nxa", #selector(openInterface)))
        menu.addItem(item("Open in Default Browser", #selector(openInDefaultBrowser)))
        menu.addItem(item("Open Project…", #selector(chooseProject)))
        menu.addItem(item("Restart Service", #selector(restartServer)))
        menu.addItem(item("View Service Log", #selector(showLog)))
        menu.addItem(.separator())
        menu.addItem(item("About nxa", #selector(showAbout)))
        menu.addItem(item("Quit nxa", #selector(quit)))
        statusItem.menu = menu
        statusItem.button?.toolTip = server?.isRunning == true ? "nxa is running" : "nxa is stopped"
    }

    private func item(_ title: String, _ action: Selector, key: String = "") -> NSMenuItem {
        let result = NSMenuItem(title: title, action: action, keyEquivalent: key)
        result.target = self
        return result
    }

    private func installMainMenu() {
        let main = NSMenu()
        let nxa = NSMenu(title: "nxa")
        nxa.addItem(item("About nxa", #selector(showAbout)))
        nxa.addItem(.separator())
        nxa.addItem(item("Settings…", #selector(openWorkspaceSettings), key: ","))
        nxa.addItem(.separator())
        nxa.addItem(item("Quit nxa", #selector(quit), key: "q"))

        // Leave these targets unset so AppKit routes actions to WebKit or to
        // the native field editor, depending on what currently has focus.
        let edit = NSMenu(title: "Edit")
        edit.addItem(withTitle: "Undo", action: NSSelectorFromString("undo:"), keyEquivalent: "z")
        let redo = edit.addItem(withTitle: "Redo", action: NSSelectorFromString("redo:"), keyEquivalent: "z")
        redo.keyEquivalentModifierMask = [.command, .shift]
        edit.addItem(.separator())
        edit.addItem(withTitle: "Cut", action: #selector(NSText.cut(_:)), keyEquivalent: "x")
        edit.addItem(withTitle: "Copy", action: #selector(NSText.copy(_:)), keyEquivalent: "c")
        edit.addItem(withTitle: "Paste", action: #selector(NSText.paste(_:)), keyEquivalent: "v")
        edit.addItem(withTitle: "Select All", action: #selector(NSText.selectAll(_:)), keyEquivalent: "a")

        let windows = NSMenu(title: "Window")
        windows.addItem(withTitle: "Close Window", action: #selector(NSWindow.performClose(_:)), keyEquivalent: "w")
        windows.addItem(withTitle: "Minimize", action: #selector(NSWindow.performMiniaturize(_:)), keyEquivalent: "m")
        let fullScreen = windows.addItem(
            withTitle: "Toggle Full Screen", action: #selector(NSWindow.toggleFullScreen(_:)), keyEquivalent: "f"
        )
        fullScreen.keyEquivalentModifierMask = [.command, .control]
        for submenu in [nxa, edit, windows] {
            let entry = NSMenuItem(title: submenu.title, action: nil, keyEquivalent: "")
            entry.submenu = submenu
            main.addItem(entry)
        }
        NSApp.mainMenu = main
        NSApp.windowsMenu = windows
    }

    func validateMenuItem(_ menuItem: NSMenuItem) -> Bool {
        if menuItem.action == #selector(openInDefaultBrowser) {
            return serviceReady && !restarting && openingInterfaceFor !== server
        }
        if menuItem.action == #selector(openWorkspaceSettings) {
            return webView != nil && window?.isKeyWindow == true
        }
        return true
    }

    private func startServer() {
        guard server == nil else { return }
        serviceReady = false
        showStartup("Starting nxa…", detail: "If macOS asks for access to your project or external drive, allow it to continue.")
        do {
            try FileManager.default.createDirectory(at: supportURL, withIntermediateDirectories: true)
            try FileManager.default.setAttributes([.posixPermissions: 0o700], ofItemAtPath: supportURL.path)
            try FileManager.default.createDirectory(
                at: logURL.deletingLastPathComponent(),
                withIntermediateDirectories: true
            )
            if !FileManager.default.fileExists(atPath: logURL.path) {
                FileManager.default.createFile(atPath: logURL.path, contents: nil)
            }
            try FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: logURL.path)
            logHandle = try FileHandle(forWritingTo: logURL)
            try logHandle?.seekToEnd()

            // Keep existing browser logins valid across service restarts in this app run.
            let token = try serverToken ?? randomHex()
            serverToken = token
            let process = Process()
            process.executableURL = serverExecutable
            var arguments = [
                "--port", String(port),
                "--auth-token-env", "NXA_DESKTOP_SERVER_TOKEN",
                "--session-store", supportURL.appendingPathComponent("sessions").path,
                "--execution", "local",
            ]
            if let root = UserDefaults.standard.string(forKey: "projectRoot") {
                arguments += ["--tools", "real", "--tools-root", root]
            } else {
                arguments += ["--tools", "fake"]
            }
            process.arguments = arguments
            var environment = ProcessInfo.processInfo.environment
            environment["NXA_DESKTOP_SERVER_TOKEN"] = token
            environment["NXA_DESKTOP_LAUNCHER"] = "1"
            // Finder does not inherit the terminal's Homebrew PATH. Apple's
            // LibreSSL s_client lacks the hostname verification option.
            if environment["NXA_OPENSSL_EXECUTABLE"] == nil,
               let openssl = ["/opt/homebrew/opt/openssl@3/bin/openssl", "/opt/homebrew/bin/openssl"]
                   .first(where: { FileManager.default.isExecutableFile(atPath: $0) }) {
                environment["NXA_OPENSSL_EXECUTABLE"] = openssl
            }
            process.environment = environment
            process.standardOutput = logHandle
            process.standardError = logHandle
            process.terminationHandler = { [weak self] process in
                Task { @MainActor in
                    guard let self, self.server === process else { return }
                    self.server = nil
                    self.serviceReady = false
                    self.rebuildMenu()
                    if !self.restarting {
                        self.showStartup("nxa service stopped", detail: "Try again or check the service log from the menu bar.")
                    }
                }
            }
            try process.run()
            server = process
            rebuildMenu()
            Task { await waitUntilReadyAndOpen(process) }
        } catch {
            server = nil
            rebuildMenu()
            showStartup("nxa service failed to start", detail: error.localizedDescription)
        }
    }

    private func waitUntilReadyAndOpen(_ process: Process) async {
        let healthURL = URL(string: "http://127.0.0.1:\(port)/health")!
        let started = ContinuousClock.now
        var showedDelay = false
        while true {
            guard server === process, process.isRunning, !restarting else { return }
            do {
                let request = URLRequest(url: healthURL, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 2)
                let (_, response) = try await URLSession.shared.data(for: request)
                if (response as? HTTPURLResponse)?.statusCode == 200,
                   server === process, process.isRunning, !restarting {
                    serviceReady = true
                    rebuildMenu()
                    await loadWorkspace()
                    return
                }
            } catch {
                // The local listener may not be ready yet.
            }
            guard server === process, process.isRunning, !restarting else { return }
            let waiting = ContinuousClock.now - started > .seconds(5)
            if waiting && !showedDelay {
                showedDelay = true
                showStartup("Still waiting for nxa", detail: "Check for a macOS project-access prompt, choose another project, or check the service log.")
            }
            try? await Task.sleep(for: .milliseconds(waiting ? 2000 : 250))
        }
    }

    @objc private func openInterface() {
        let window = workspaceWindow()
        NSApp.setActivationPolicy(.regular)
        NSApp.activate(ignoringOtherApps: true)
        window.makeKeyAndOrderFront(nil)
        if !restarting && server == nil { startServer() }
        else if serviceReady { Task { await loadWorkspace() } }
    }

    @objc private func openWorkspaceSettings() {
        guard let webView, window?.isKeyWindow == true else { return }
        webView.evaluateJavaScript("""
            (() => {
                if (!document.querySelector('dialog[open]')) {
                    document.getElementById('open-settings')?.click();
                }
            })()
            """, completionHandler: nil)
    }

    func windowWillClose(_ notification: Notification) {
        // Closing the workspace leaves the status-bar helper and service
        // running. Restore the accessory policy once the window is hidden.
        DispatchQueue.main.async { [weak self] in
            if self?.window?.isVisible == false {
                NSApp.setActivationPolicy(.accessory)
            }
        }
    }

    @objc private func openInDefaultBrowser() {
        guard serviceReady, !restarting, let process = server,
              openingInterfaceFor !== process else { return }
        openingInterfaceFor = process
        Task {
            defer { if openingInterfaceFor === process { openingInterfaceFor = nil } }
            do {
                let code = try await issueLoginCode()
                guard server === process, serviceReady, !restarting else { return }
                if !NSWorkspace.shared.open(loginURL(code, embedded: false)) {
                    showError("Could Not Open nxa", detail: "macOS could not open the default browser.")
                }
            } catch {
                if server === process, !restarting {
                    showError("Could Not Open nxa", detail: "The local service could not prepare automatic sign-in.")
                }
            }
        }
    }

    private func loadWorkspace() async {
        guard serviceReady, !restarting, webView == nil, let process = server,
              openingInterfaceFor !== process else { return }
        openingInterfaceFor = process
        defer { if openingInterfaceFor === process { openingInterfaceFor = nil } }
        do {
            let code = try await issueLoginCode()
            guard server === process, serviceReady, !restarting else { return }
            let configuration = WKWebViewConfiguration()
            let controller = configuration.userContentController
            controller.add(TitlebarDragHandler(), contentWorld: .defaultClient, name: "dragTitlebar")
            let origin = URL(string: "http://127.0.0.1:\(port)")!
            controller.add(ImageMenuHandler(origin: origin), contentWorld: .defaultClient, name: "imageMenu")
            controller.addUserScript(WKUserScript(source: ImageMenuHandler.script, injectionTime: .atDocumentEnd,
                                                  forMainFrameOnly: true, in: .defaultClient))
            controller.addUserScript(WKUserScript(
                source: """
                    document.documentElement.classList.add('macos-app');
                    \(titlebarLayoutScript)
                    document.addEventListener('mousedown', event => {
                        if (!event.isTrusted || event.button !== 0 ||
                            !document.documentElement.classList.contains('macos-workspace')) return;
                        const target = event.target;
                        if (!(target instanceof Element)) return;
                        const header = target.closest('.topbar') &&
                            !target.closest('button, a, input, select, textarea, [role="button"], [contenteditable]');
                        const sidebar = target.id === 'sidebar' && event.clientY < \(titlebarHeight);
                        if (!header && !sidebar) return;
                        event.preventDefault();
                        window.webkit.messageHandlers.dragTitlebar.postMessage(null);
                    });
                    """,
                injectionTime: .atDocumentStart,
                forMainFrameOnly: true,
                in: .defaultClient
            ))
            let view = WorkspaceWebView(frame: .zero, configuration: configuration)
            view.navigationDelegate = self
            view.uiDelegate = self
            webView = view
            showWindowContent(view)
            view.load(URLRequest(url: loginURL(code, embedded: true)))
        } catch {
            if server === process, !restarting {
                showStartup("Could not sign in", detail: "Try again or check the service log.")
            }
        }
    }

    private func loginURL(_ code: String, embedded: Bool) -> URL {
        var components = URLComponents(string: "http://127.0.0.1:\(port)/")!
        components.queryItems = [URLQueryItem(name: "desktop", value: embedded ? "app" : "1")]
        if !embedded {
            // Always navigate to a fresh document, even when the browser reuses a tab.
            components.queryItems?.append(URLQueryItem(name: "launch", value: UUID().uuidString))
        }
        components.fragment = "nxa-login=\(code)"
        return components.url!
    }

    private func workspaceWindow() -> NSWindow {
        if let window { return window }
        let created = WorkspaceWindow(
            contentRect: NSRect(x: 0, y: 0, width: 1100, height: 760),
            styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView],
            backing: .buffered, defer: false
        )
        created.title = "nxa"
        created.titleVisibility = .hidden
        created.titlebarAppearsTransparent = true
        // The unified toolbar gives the system buttons more top and left
        // padding without overriding AppKit's button frames or actions.
        created.toolbarStyle = .unified
        created.toolbar = NSToolbar(identifier: "NxaWorkspaceToolbar")
        created.titlebarSeparatorStyle = .none
        created.collectionBehavior.insert(.fullScreenPrimary)
        created.delegate = self
        created.isReleasedWhenClosed = false
        created.center()
        created.setFrameAutosaveName("NxaWorkspace")
        window = created
        return created
    }

    private var titlebarLayoutScript: String {
        """
        document.documentElement.classList.toggle('macos-workspace', \(!fullScreenLayout));
        document.documentElement.style.setProperty('--macos-titlebar-height', '\(fullScreenLayout ? 0 : titlebarHeight)px');
        document.documentElement.style.setProperty('--macos-window-controls-width', '\(windowControlsWidth)px');
        """
    }

    private func updateWebTitlebar() {
        webView?.evaluateJavaScript(titlebarLayoutScript, in: nil, in: .defaultClient, completionHandler: nil)
    }

    private func setFullScreenLayout(_ enabled: Bool) {
        guard let window else { return }
        fullScreenLayout = enabled
        if enabled {
            // Let AppKit place the workspace below system chrome when it is
            // revealed at the top of the full-screen Space.
            window.styleMask.remove(.fullSizeContentView)
            window.titlebarAppearsTransparent = false
            window.toolbar?.isVisible = false
        } else {
            window.styleMask.insert(.fullSizeContentView)
            window.titlebarAppearsTransparent = true
            window.toolbar?.isVisible = true
        }
        titlebarDragView?.isHidden = enabled
        updateWebTitlebar()
    }

    func windowWillEnterFullScreen(_ notification: Notification) {
        setFullScreenLayout(true)
    }

    func windowDidExitFullScreen(_ notification: Notification) {
        setFullScreenLayout(false)
    }

    func windowDidFailToEnterFullScreen(_ window: NSWindow) {
        setFullScreenLayout(false)
    }

    private func showWindowContent(_ view: NSView) {
        let container = NSView()
        let dragRegion = TitlebarDragView()
        dragRegion.isHidden = fullScreenLayout
        titlebarDragView = dragRegion
        view.translatesAutoresizingMaskIntoConstraints = false
        dragRegion.translatesAutoresizingMaskIntoConstraints = false
        container.addSubview(view)
        // Keep native dragging beside the system buttons, without covering
        // the WebKit controls that share the right side of the title bar.
        container.addSubview(dragRegion)
        NSLayoutConstraint.activate([
            view.topAnchor.constraint(equalTo: container.topAnchor),
            view.leadingAnchor.constraint(equalTo: container.leadingAnchor),
            view.trailingAnchor.constraint(equalTo: container.trailingAnchor),
            view.bottomAnchor.constraint(equalTo: container.bottomAnchor),
            dragRegion.topAnchor.constraint(equalTo: container.topAnchor),
            dragRegion.leadingAnchor.constraint(equalTo: container.leadingAnchor),
            dragRegion.widthAnchor.constraint(equalToConstant: CGFloat(windowControlsWidth)),
            dragRegion.heightAnchor.constraint(equalToConstant: CGFloat(titlebarHeight)),
        ])
        workspaceWindow().contentView = container
    }

    private func showStartup(_ title: String, detail: String) {
        webView?.stopLoading()
        webView = nil
        let view = NSView()
        let heading = NSTextField(labelWithString: title)
        heading.font = .systemFont(ofSize: 22, weight: .semibold)
        let message = NSTextField(wrappingLabelWithString: detail)
        message.textColor = .secondaryLabelColor
        let actions = NSStackView(views: [
            NSButton(title: "Try Again", target: self, action: #selector(openInterface)),
            NSButton(title: "Choose Project…", target: self, action: #selector(chooseProject)),
            NSButton(title: "View Service Log", target: self, action: #selector(showLog)),
        ])
        let stack = NSStackView(views: [heading, message, actions])
        stack.orientation = .vertical
        stack.alignment = .leading
        stack.spacing = 14
        stack.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(stack)
        NSLayoutConstraint.activate([
            stack.centerXAnchor.constraint(equalTo: view.centerXAnchor),
            stack.centerYAnchor.constraint(equalTo: view.centerYAnchor),
            stack.widthAnchor.constraint(lessThanOrEqualToConstant: 420),
            stack.leadingAnchor.constraint(greaterThanOrEqualTo: view.leadingAnchor, constant: 20),
        ])
        showWindowContent(view)
    }

    private func isWorkspaceURL(_ url: URL) -> Bool {
        url.scheme == "http" && url.host == "127.0.0.1" && url.port == port
    }

    func webView(_ view: WKWebView, decidePolicyFor action: WKNavigationAction) async -> WKNavigationActionPolicy {
        guard webView === view, let url = action.request.url else { return .cancel }
        if isWorkspaceURL(url) { return .allow }
        guard action.sourceFrame.isMainFrame, action.navigationType == .linkActivated,
              let source = action.sourceFrame.request.url, isWorkspaceURL(source) else { return .cancel }
        if url.scheme == "nxa", url.host == "reveal-project", url.path.isEmpty {
            await revealProjectInFinder(url)
            return .cancel
        }
        switch url.absoluteString {
        case "nxa://open-project": chooseProject()
        case "nxa://sign-in":
            showStartup("Signing in…", detail: "nxa is opening your workspace.")
            openInterface()
        default:
            if url.scheme == "http" || url.scheme == "https" { NSWorkspace.shared.open(url) }
        }
        return .cancel
    }

    private func revealProjectInFinder(_ actionURL: URL) async {
        guard let serverToken, let window, window.isVisible,
              let query = URLComponents(url: actionURL, resolvingAgainstBaseURL: false)?.queryItems,
              query.count == 1, query[0].name == "id", let id = query[0].value,
              id == "default" || id.range(of: #"^project-[0-9]{1,20}$"#, options: .regularExpression) != nil
        else { return }
        var request = URLRequest(url: URL(string: "http://127.0.0.1:\(port)/projects")!, timeoutInterval: 4)
        request.setValue("Bearer \(serverToken)", forHTTPHeaderField: "Authorization")
        struct Project: Decodable { let id: String; let path: String }
        struct Inventory: Decodable {
            let projects: [Project]
            let `default`: Project?
        }
        do {
            let (data, response) = try await URLSession.shared.data(for: request)
            guard (response as? HTTPURLResponse)?.statusCode == 200 else { throw URLError(.badServerResponse) }
            let inventory = try JSONDecoder().decode(Inventory.self, from: data)
            let project = id == "default" ? inventory.default : inventory.projects.first { $0.id == id }
            guard let path = project?.path, path.hasPrefix("/") else { throw URLError(.fileDoesNotExist) }
            let folder = URL(fileURLWithPath: path, isDirectory: true)
            guard try folder.resourceValues(forKeys: [.isDirectoryKey]).isDirectory == true else {
                throw URLError(.fileDoesNotExist)
            }
            NSWorkspace.shared.activateFileViewerSelecting([folder])
        } catch {
            let alert = NSAlert()
            alert.messageText = "Could not reveal this project in Finder."
            alert.informativeText = "The project folder may no longer be available."
            _ = await alert.beginSheetModal(for: window)
        }
    }

    func webView(_ view: WKWebView, createWebViewWith configuration: WKWebViewConfiguration,
                 for action: WKNavigationAction, windowFeatures: WKWindowFeatures) -> WKWebView? {
        if let url = action.request.url, isWorkspaceURL(url) { view.load(action.request) }
        return nil
    }

    func webView(_ view: WKWebView, decidePolicyFor response: WKNavigationResponse) async -> WKNavigationResponsePolicy {
        guard let url = response.response.url, isWorkspaceURL(url) else { return .cancel }
        return .allow
    }

    func webView(_ view: WKWebView, didFinish navigation: WKNavigation!) {
        if view === webView { updateWebTitlebar() }
    }

    func webView(_ view: WKWebView, didFail navigation: WKNavigation!, withError error: Error) {
        webView(view, didFailProvisionalNavigation: navigation, withError: error)
    }

    func webView(_ view: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
        guard webView === view, (error as NSError).code != NSURLErrorCancelled else { return }
        showStartup("Could not open the workspace", detail: "Try again or check the service log.")
    }

    func webViewWebContentProcessDidTerminate(_ view: WKWebView) {
        if webView === view {
            showStartup("The workspace closed unexpectedly", detail: "Try again to reopen it.")
        }
    }

    func webView(_ view: WKWebView, runJavaScriptConfirmPanelWithMessage message: String,
                 initiatedByFrame frame: WKFrameInfo) async -> Bool {
        guard frame.isMainFrame, let url = frame.request.url, isWorkspaceURL(url),
              let window, window.isVisible else { return false }
        let alert = NSAlert()
        alert.messageText = message
        alert.addButton(withTitle: "Continue")
        alert.addButton(withTitle: "Cancel")
        return await alert.beginSheetModal(for: window) == .alertFirstButtonReturn
    }

    func webView(_ view: WKWebView, runOpenPanelWith parameters: WKOpenPanelParameters,
                 initiatedByFrame frame: WKFrameInfo) async -> [URL]? {
        guard frame.isMainFrame, let url = frame.request.url, isWorkspaceURL(url),
              let window, window.isVisible else { return nil }
        let panel = NSOpenPanel()
        panel.canChooseFiles = true
        panel.canChooseDirectories = parameters.allowsDirectories
        panel.allowsMultipleSelection = parameters.allowsMultipleSelection
        return await panel.beginSheetModal(for: window) == .OK ? panel.urls : nil
    }

    private func issueLoginCode() async throws -> String {
        guard let serverToken else {
            throw NSError(domain: "nxaDesktop", code: 2)
        }
        let code = try randomHex()
        var request = URLRequest(url: URL(string: "http://127.0.0.1:\(port)/desktop-login/issue")!)
        request.httpMethod = "POST"
        request.setValue("Bearer \(serverToken)", forHTTPHeaderField: "Authorization")
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        request.httpBody = try JSONSerialization.data(withJSONObject: ["code": code])
        request.timeoutInterval = 5
        let (_, response) = try await URLSession.shared.data(for: request)
        guard (response as? HTTPURLResponse)?.statusCode == 204 else {
            throw NSError(domain: "nxaDesktop", code: 1)
        }
        return code
    }

    @objc private func restartServer() {
        restartService(project: nil)
    }

    private func restartService(project: URL?) {
        guard !restarting else { return }
        restarting = true
        serviceReady = false
        rebuildMenu()
        showStartup("Restarting nxa…", detail: "The workspace will reopen when the service is ready.")
        let process = server
        if process?.isRunning == true { process?.terminate() }
        let port = self.port
        Task {
            // Let the managed child's termination handler clear it first.
            for _ in 0..<50 {
                if server == nil { break }
                try? await Task.sleep(for: .milliseconds(100))
            }
            guard server == nil else {
                restarting = false
                showError("Could Not Restart nxa", detail: "The previous service did not stop. Check the service log.")
                return
            }
            let failure = await Task.detached { Self.releasePort(port) }.value
            restarting = false
            if let failure {
                showError("Could Not Restart nxa", detail: failure)
                return
            }
            if let project {
                UserDefaults.standard.set(project.path, forKey: "projectRoot")
            }
            startServer()
        }
    }

    @objc private func chooseProject() {
        guard !choosingProject, !restarting else { return }
        choosingProject = true
        defer { choosingProject = false }
        NSApp.activate(ignoringOtherApps: true)
        let picker = NSOpenPanel()
        picker.title = "Open Project"
        picker.message = "Choose a project folder to enable local tools for it. Restarting nxa interrupts any running tasks."
        picker.prompt = "Open and Restart"
        picker.canChooseDirectories = true
        picker.canChooseFiles = false
        guard picker.runModal() == .OK, let folder = picker.url else { return }

        let validator = Process()
        validator.executableURL = serverExecutable
        validator.arguments = ["--check-project-root", folder.path]
        validator.standardError = FileHandle.nullDevice
        do {
            try validator.run()
            validator.waitUntilExit()
            guard validator.terminationStatus == 0 else {
                showError("Could Not Open Project", detail: "Choose an accessible project folder, not your home or a protected directory.")
                return
            }
            restartService(project: folder)
        } catch {
            showError("Could Not Validate Project", detail: error.localizedDescription)
        }
    }

    nonisolated private static func releasePort(_ port: Int) -> String? {
        func lsof(_ arguments: [String]) -> (Int32, String)? {
            let process = Process()
            let output = Pipe()
            process.executableURL = URL(fileURLWithPath: "/usr/sbin/lsof")
            process.arguments = arguments
            process.standardOutput = output
            process.standardError = FileHandle.nullDevice
            do { try process.run() } catch { return nil }
            let data = output.fileHandleForReading.readDataToEndOfFile()
            process.waitUntilExit()
            return (process.terminationStatus, String(decoding: data, as: UTF8.self))
        }

        func listeners() -> [String]? {
            guard let (status, output) = lsof(["-nP", "-iTCP:\(port)", "-sTCP:LISTEN", "-Fpun"])
            else { return nil }
            if status == 1, output.isEmpty { return [] }
            return status == 0 ? output.split(separator: "\n").map(String.init) : nil
        }

        guard let entries = listeners() else { return "Could not check whether TCP port \(port) is in use." }
        if entries.isEmpty { return nil }
        let pids = entries.filter { $0.hasPrefix("p") }
        let users = entries.filter { $0.hasPrefix("u") }
        let sockets = entries.filter { $0.hasPrefix("n") }
        let conflict = "TCP port \(port) is in use by another service. That process was left running."
        guard pids.count == 1, let pid = Int32(pids[0].dropFirst()), pid > 1,
              users == ["u\(getuid())"], sockets == ["n127.0.0.1:\(port)"],
              let (status, files) = lsof(["-a", "-p", String(pid), "-d", "txt", "-Fn"]),
              status == 0,
              let executable = files.split(separator: "\n").first(where: { $0.hasPrefix("n") }),
              URL(fileURLWithPath: String(executable.dropFirst())).lastPathComponent == "nxa-server",
              listeners() == entries
        else { return conflict }
        guard kill(pid, SIGTERM) == 0 || errno == ESRCH else {
            return "Could not stop the previous nxa service using TCP port \(port)."
        }
        for _ in 0..<50 {
            if listeners()?.isEmpty == true { return nil }
            Thread.sleep(forTimeInterval: 0.1)
        }
        return "TCP port \(port) was not released. A new service was not started."
    }

    @objc private func showLog() {
        NSWorkspace.shared.open(logURL)
    }

    @objc private func showAbout() {
        NSApp.activate(ignoringOtherApps: true)
        NSApp.orderFrontStandardAboutPanel(nil)
    }

    @objc private func quit() {
        NSApp.terminate(nil)
    }

    private func randomHex() throws -> String {
        var bytes = [UInt8](repeating: 0, count: 32)
        let status = SecRandomCopyBytes(kSecRandomDefault, bytes.count, &bytes)
        guard status == errSecSuccess else {
            throw NSError(domain: NSOSStatusErrorDomain, code: Int(status))
        }
        return bytes.map { String(format: "%02x", $0) }.joined()
    }

    private func showError(_ title: String, detail: String) {
        let alert = NSAlert()
        alert.messageText = title
        alert.informativeText = detail
        alert.alertStyle = .warning
        alert.addButton(withTitle: "OK")
        alert.runModal()
    }
}

@main
struct NxaApp {
    @MainActor
    static func main() {
        let application = NSApplication.shared
        let delegate = AppDelegate()
        application.delegate = delegate
        withExtendedLifetime(delegate) { application.run() }
    }
}
