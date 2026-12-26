import AppKit
import Security
import LocalAuthentication

// Credential submission uses fixed destinations. Federated websites open in Chrome.
// Only public results and short-lived challenges cross the process boundary.
enum VaultError: Error { case unavailable }
struct Account: Codable {
    let token: String
    let login: String
    let until: Date?
}

enum Storage {
    static let key: [String: Any] = [
        kSecClass as String: kSecClassGenericPassword,
        kSecAttrService as String: "app.shun.vault.github.account.v1",
        kSecAttrAccount as String: "api.github.com",
        kSecAttrSynchronizable as String: false
    ]

    static func read() throws -> Account? {
        var query = key
        query[kSecReturnData as String] = true
        let context = LAContext()
        context.interactionNotAllowed = true
        query[kSecUseAuthenticationContext as String] = context
        var result: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &result)
        if status == errSecItemNotFound { return nil }
        guard status == errSecSuccess, let bytes = result as? Data else { throw VaultError.unavailable }
        return try JSONDecoder().decode(Account.self, from: bytes)
    }

    static func save(_ account: Account) throws {
        let attributes = [kSecValueData as String: try JSONEncoder().encode(account)]
        let status = SecItemUpdate(key as CFDictionary, attributes as CFDictionary)
        if status == errSecSuccess { return }
        guard status == errSecItemNotFound else { throw VaultError.unavailable }
        var item = key
        item[kSecValueData as String] = attributes[kSecValueData as String]
        // A new login keychain item trusts only the creating signed executable.
        guard SecItemAdd(item as CFDictionary, nil) == errSecSuccess else { throw VaultError.unavailable }
    }

    static func remove() throws {
        let status = SecItemDelete(key as CFDictionary)
        guard status == errSecSuccess || status == errSecItemNotFound else { throw VaultError.unavailable }
    }
}

final class NoRedirect: NSObject, URLSessionTaskDelegate {
    func urlSession(_ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse, newRequest request: URLRequest, completionHandler: @escaping (URLRequest?) -> Void) {
        completionHandler(nil)
    }
}

let chinese = Locale.preferredLanguages.first?.hasPrefix("zh") == true
func tr(_ en: String, _ zh: String) -> String { chinese ? zh : en }
let management = CommandLine.arguments.dropFirst().first == "manage"

func prompt(_ title: String, _ message: String, _ buttons: [String], _ accessory: NSView? = nil) -> Int {
    let app = NSApplication.shared
    app.setActivationPolicy(.accessory)
    let alert = NSAlert()
    alert.messageText = title
    alert.informativeText = message
    for label in buttons { alert.addButton(withTitle: label) }
    alert.accessoryView = accessory
    alert.buttons.first?.keyEquivalent = ""
    alert.buttons.last?.keyEquivalent = "\u{1b}"
    app.activate(ignoringOtherApps: true)
    return alert.runModal().rawValue - NSApplication.ModalResponse.alertFirstButtonReturn.rawValue
}

func verify(_ token: String, save: Bool, until: Date?, expected: String? = nil) throws -> Never {
    guard !token.isEmpty, token.utf8.count <= 512, token.utf8.allSatisfy({ (33...126).contains($0) }) else { throw VaultError.unavailable }
    let config = URLSessionConfiguration.ephemeral
    config.urlCredentialStorage = nil
    config.httpCookieStorage = nil
    config.urlCache = nil
    let session = URLSession(configuration: config, delegate: NoRedirect(), delegateQueue: nil)
    var request = URLRequest(url: URL(string: "https://api.github.com/user")!, timeoutInterval: 15)
    request.setValue("Bearer " + token, forHTTPHeaderField: "Authorization")
    request.setValue("Shun", forHTTPHeaderField: "User-Agent")
    session.dataTask(with: request) { data, response, _ in
        struct User: Decodable { let login: String }
        guard (response as? HTTPURLResponse)?.statusCode == 200, let data,
              let user = try? JSONDecoder().decode(User.self, from: data),
              expected == nil || user.login == expected else { exit(1) }
        if save {
            do { try Storage.save(Account(token: token, login: user.login, until: until)) }
            catch { exit(1) }
        }
        if !management { print(user.login) }
        exit(0)
    }.resume()
    RunLoop.main.run()
    exit(1)
}

func addAccount() throws {
    let field = NSSecureTextField(frame: NSRect(x: 0, y: 0, width: 300, height: 28))
    field.placeholderString = "GitHub token"
    field.focusRingType = .none
    let buttons = management ? [tr("Save", "保存"), tr("Cancel", "取消")] :
        [tr("Use once", "仅使用一次"), tr("Save and use", "保存并使用"), tr("Cancel", "取消")]
    let choice = prompt("Shun Vault · GitHub", tr("Read only the account name from api.github.com. Never enter a one-time code.", "仅从 api.github.com 读取用户名。请勿输入一次性验证码。"), buttons, field)
    guard choice >= 0 && choice < buttons.count - 1 else { return }
    try verify(field.stringValue, save: management || choice == 1, until: nil)
}

func run() throws {
    guard CommandLine.arguments.count == 2, management || ["github-account","app-store-connect","website"].contains(CommandLine.arguments[1]) else { exit(1) }
    let parent = getppid()
    let parentName = management ? "shun-desktop" : "shun"
    var peer: SecCode?
    var requirement: SecRequirement?
    var parentCode: SecStaticCode?
    var parentURL: CFURL?
    let rule = "anchor apple generic and certificate leaf[subject.OU] = \"YSXW72Z4XV\""
    guard SecCodeCopyGuestWithAttributes(nil, [kSecGuestAttributePid as String: parent] as CFDictionary, [], &peer) == errSecSuccess,
          let peer, SecRequirementCreateWithString(rule as CFString, [], &requirement) == errSecSuccess,
          SecCodeCheckValidity(peer, [], requirement) == errSecSuccess,
          SecCodeCopyStaticCode(peer, [], &parentCode) == errSecSuccess, let parentCode,
          SecCodeCopyPath(parentCode, [], &parentURL) == errSecSuccess, let parentURL else { exit(1) }
    let executable = Bundle(url: parentURL as URL)?.executableURL ?? (parentURL as URL)
    let expected = URL(fileURLWithPath: CommandLine.arguments[0]).resolvingSymlinksInPath().deletingLastPathComponent().appendingPathComponent(parentName)
    guard executable.resolvingSymlinksInPath().path == expected.path else { exit(1) }

    let cancel = tr("Cancel", "取消")
    if CommandLine.arguments[1] == "app-store-connect" {
        try AppleSession().start()
    }
    if CommandLine.arguments[1] == "website" {
        guard let line = readLine(), line.utf8.count < 1024 else { throw VaultError.unavailable }
        try WebsiteLogin.open(JSONDecoder().decode(Fields.self,from:Data(line.utf8)))
        return
    }
    if management {
        switch prompt("Shun Vault",tr("Choose a service", "选择服务"),["GitHub","App Store Connect",tr("Website sign-ins","网站登录"),cancel]) {
        case 0: break
        case 2: try WebsiteLogin.manage(); return
        case 1:
            if prompt("App Store Connect",tr("Remove saved sign-in details from this Mac?", "移除这台 Mac 保存的登录信息？"),[tr("Remove","移除"),cancel]) == 0 {
                try AppleSession.forget()
            }
            return
        default: return
        }
    }
    guard let entry = try Storage.read() else {
        if !management {
            let choice = prompt(tr("Verify GitHub account?", "确认 GitHub 账号？"), tr("Share only your username with Shun. You can also choose your account on the paired iPhone.", "仅将用户名交给 Shun。也可以在已配对的手机上选择账号。"), [tr("Enter token", "输入 Token"), cancel])
            if choice != 0 { return }
        }
        try addAccount()
        return
    }
    let active = (entry.until ?? .distantPast) > Date()
    if management {
        let expiry = active ? DateFormatter.localizedString(from: entry.until!, dateStyle: .medium, timeStyle: .short) : ""
        let choice = prompt("Shun Vault · @" + entry.login,
            active ? tr("Automatic GitHub username checks until ", "允许自动核对 GitHub 用户名至 ") + expiry : tr("Confirm each username check.", "每次核对 GitHub 用户名时询问。"),
            [active ? tr("Revoke automatic access", "撤销自动授权") : tr("Allow for 7 days", "允许自动核对 7 天"), tr("Remove account", "移除账号"), cancel])
        if choice == 0 { try Storage.save(Account(token: entry.token, login: entry.login, until: active ? nil : Date().addingTimeInterval(604800))) }
        if choice == 1 { try Storage.remove() }
        return
    }
    if !active {
        let choice = prompt(tr("Share GitHub username?", "允许核对 GitHub 用户名？"), "@" + entry.login + " · api.github.com", [tr("Allow once", "允许一次"), cancel])
        if choice != 0 { return }
    }
    try verify(entry.token, save: false, until: nil, expected: entry.login)
}


import CryptoKit
import WebKit

private typealias Fields = [String:String]

private func sendEvent(_ event: [String:Any]) {
    guard var data = try? JSONSerialization.data(withJSONObject:event) else { exit(1) }
    data.append(10)
    FileHandle.standardOutput.write(data)
}

// Remember the user's choice, never a provider password or a site's OAuth grant.
// The same Chrome data directory survives app upgrades and normal browser exits.
private enum WebsiteLogin {
    static let providers = ["Google","Apple","Microsoft","GitHub"]
    static var key: [String:Any] {
        var item = Storage.key
        item[kSecAttrService as String] = "app.shun.vault.websites.v1"
        item[kSecAttrAccount as String] = "providers"
        return item
    }

    static func load() throws -> Fields {
        var query = key
        query[kSecReturnData as String] = true
        var raw: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary,&raw)
        if status == errSecItemNotFound { return [:] }
        guard status == errSecSuccess, let data = raw as? Data else { throw VaultError.unavailable }
        return try JSONDecoder().decode(Fields.self,from:data)
    }

    static func save(_ sites:Fields) throws {
        let attributes = [kSecValueData as String:try JSONEncoder().encode(sites)]
        let status = SecItemUpdate(key as CFDictionary,attributes as CFDictionary)
        if status == errSecSuccess { return }
        guard status == errSecItemNotFound,
              SecItemAdd(key.merging(attributes){ _,v in v } as CFDictionary,nil) == errSecSuccess else { throw VaultError.unavailable }
    }

    static func manage() throws {
        var sites = try load()
        let title = tr("Website sign-ins","网站登录")
        let names = sites.keys.sorted()
        guard !names.isEmpty else {
            _ = prompt(title,tr("No saved sign-in methods.","还没有保存的网站登录方式。"),[tr("Done","完成")])
            return
        }
        let menu = NSPopUpButton(frame:NSRect(x:0,y:0,width:320,height:28))
        menu.addItems(withTitles:names.map { $0 + " · " + sites[$0]! })
        if prompt(title,tr("Forgetting a method leaves the website signed in. Sign out in Chrome to end its session.","忘记登录方式后，网站仍可能保持登录。要退出账户，请在 Chrome 的网站中退出。"),[tr("Forget method","忘记登录方式"),tr("Done","完成")],menu) == 0,
           names.indices.contains(menu.indexOfSelectedItem) {
            sites.removeValue(forKey:names[menu.indexOfSelectedItem])
            try save(sites)
        }
    }

    static func attribute(_ element:AXUIElement,_ key:String) -> CFTypeRef? {
        var value: CFTypeRef?
        guard AXUIElementCopyAttributeValue(element,key as CFString,&value) == .success else { return nil }
        return value
    }

    // Read only the top-level origin and field types. No form values or
    // account data are needed to distinguish a login page from a callback.
    static func webArea(_ window:AXUIElement, host:String) -> AXUIElement? {
        var remaining = 100
        func search(_ node:AXUIElement) -> AXUIElement? {
            guard remaining > 0 else { return nil }
            remaining -= 1
            let role = attribute(node,"AXRole") as? String
            if role == "AXWebArea" {
                guard let url = attribute(node,"AXURL") as? URL, url.scheme == "https",
                      url.host == host, (url.port ?? 443) == 443 else { return nil }
                return node
            }
            if role == "AXToolbar" || role == "AXTabGroup" { return nil }
            for child in attribute(node,"AXChildren") as? [AXUIElement] ?? [] {
                if let found = search(child) { return found }
            }
            return nil
        }
        return search(window)
    }

    static func googleStage(_ app:AXUIElement) -> String? {
        var windows = attribute(app,"AXWindows") as? [AXUIElement] ?? []
        if let focused = attribute(app,"AXFocusedWindow"), CFGetTypeID(focused) == AXUIElementGetTypeID() {
            windows.insert(focused as! AXUIElement,at:0)
        }
        for window in windows {
            guard let page = webArea(window,host:"accounts.google.com") else { continue }
            var remaining = 180
            func field(_ node:AXUIElement) -> String? {
                guard remaining > 0 else { return nil }
                remaining -= 1
                let role = attribute(node,"AXRole") as? String
                if role == "AXWebArea" && !CFEqual(page,node) { return nil }
                if role == "AXTextField" || role == "AXSecureTextField" {
                    return role == "AXSecureTextField" || attribute(node,"AXSubrole") as? String == "AXSecureTextField" ? "google_password" : "google_input"
                }
                for child in attribute(node,"AXChildren") as? [AXUIElement] ?? [] {
                    if let found = field(child) { return found }
                }
                return nil
            }
            return field(page) ?? "google_verification"
        }
        return nil
    }

    static var cancelled: Bool {
        var channel = pollfd(fd:STDIN_FILENO,events:0,revents:0)
        return poll(&channel,1,0) > 0 && channel.revents & Int16(POLLHUP | POLLERR | POLLNVAL) != 0
    }

    static func close(_ chrome:NSRunningApplication,profile:URL) {
        let pid = chrome.processIdentifier
        guard ownsProfile(pid,profile:profile) else { return }
        // SIGTERM gives Chrome its normal profile flush path even when
        // Launch Services has not finished registering the background app.
        guard Darwin.kill(pid,SIGTERM) == 0 else { return }
        let end = Date().addingTimeInterval(15)
        while Darwin.kill(pid,0) == 0 && Date() < end {
            RunLoop.main.run(until:Date().addingTimeInterval(0.2))
        }
        if ownsProfile(pid,profile:profile) { _ = Darwin.kill(pid,SIGKILL) }
    }

    // A lock-file PID alone is insufficient to identify our instance.
    static func ownsProfile(_ pid:pid_t,profile:URL) -> Bool {
        var mib:[Int32] = [CTL_KERN,KERN_PROCARGS2,pid]
        var count = 0
        guard sysctl(&mib,3,nil,&count,nil,0) == 0,count > 4,count <= 4*1024*1024 else { return false }
        var data = [UInt8](repeating:0,count:count)
        guard sysctl(&mib,3,&data,&count,nil,0) == 0 else { return false }
        let argc = Int(data.withUnsafeBytes { $0.loadUnaligned(as:Int32.self) })
        guard argc > 1,argc < 1024 else { return false }
        let args = data.prefix(count).dropFirst(4).split(separator:0,maxSplits:argc+1).dropFirst().prefix(argc)
        return args.contains { $0.elementsEqual(("--user-data-dir="+profile.path).utf8) }
    }

    static func siteWindow(_ app:AXUIElement, site:String) -> AXUIElement? {
        let windows = attribute(app,"AXWindows") as? [AXUIElement] ?? []
        return windows.first { webArea($0,host:site) != nil }
    }

    // Inspect only the target site's visible controls. Never enter an identity
    // provider's document or read input values, cookies, or callback URLs.
    static func advance(_ pid:pid_t, site:String, provider:String) -> String {
        guard AXIsProcessTrusted() else { return "access_unavailable" }
        let app = AXUIElementCreateApplication(pid)
        AXUIElementSetMessagingTimeout(app,1)
        for name in ["AXEnhancedUserInterface","AXManualAccessibility"] {
            AXUIElementSetAttributeValue(app,name as CFString,kCFBooleanTrue)
        }
        let login = ["sign in","log in","login","登录","登入","注册或登录","登录/注册"]
        let p = provider.lowercased()
        let methods = ["continue with "+p, "continue with "+p+" account", "sign in with "+p+" account",
                       "sign in / sign up with "+p, "sign in or sign up with "+p, "sign in via "+p,
                       "continue via "+p, "sign in with "+p+" button", "sign in with "+p, "log in with "+p, "login with "+p,
                       "使用"+p+"登录", "使用 "+p+" 登录", "通过 "+p+" 登录",p+" 登录"]
        var opened = false
        var sawProvider = false
        var attempted = false
        var pendingStep = "redirect_unconfirmed"
        let deadline = Date().addingTimeInterval(35)
        repeat {
            RunLoop.main.run(until:Date().addingTimeInterval(0.6))
            if cancelled { return "cancelled" }
            if provider == "Google", let stage = googleStage(app) { return stage }
            guard let window = siteWindow(app,site:site) else {
                pendingStep = "outside_site"
                continue
            }
            var challenge = false, signedIn = false
            var googleButton: AXUIElement?
            var budget = 900
            var entry:AXUIElement?, method:AXUIElement?
            var candidates:[AXUIElement] = []
            func walk(_ node:AXUIElement,_ inside:Bool,_ depth:Int,_ parents:[AXUIElement] = []) {
                guard budget > 0, depth < 28 else { return }
                budget -= 1
                let role = attribute(node,"AXRole") as? String ?? ""
                var allowed = inside
                if role == "AXWebArea" {
                    guard let url = attribute(node,"AXURL") as? URL, url.scheme == "https", (url.port ?? 443) == 443 else { return }
                    if inside {
                        if url.host == "challenges.cloudflare.com" { challenge = true }
                        if provider == "Google", url.host == "accounts.google.com", url.path == "/gsi/button" {
                            for child in attribute(node,"AXChildren") as? [AXUIElement] ?? [] {
                                if attribute(child,"AXRole") as? String == "AXButton" { googleButton = child }
                            }
                        }
                        return
                    }
                    guard url.host == site else { return }
                    allowed = true
                }
                if allowed && ["AXButton","AXLink","AXGroup","AXStaticText","AXImage"].contains(role) {
                    let keys = role == "AXStaticText" ? ["AXTitle","AXDescription","AXValue"] : ["AXTitle","AXDescription"]
                    let labels = keys.compactMap { attribute(node,$0) as? String }
                        .map { $0.trimmingCharacters(in:.whitespacesAndNewlines).lowercased() }
                    if labels.contains(where:["sign out","log out","logout","退出登录","登出"].contains) && ["AXButton","AXLink"].contains(role) { signedIn = true }
                    if labels.contains(where:["verify you are human","verify you are human by completing the action below.","请验证您是真人"].contains) { challenge = true }
                    if labels.contains(where:{ $0.contains(p) }) { sawProvider = true }
                    if labels.contains(where:methods.contains) || (opened && labels.contains(p)) {
                        if candidates.isEmpty { candidates = [node] + parents }
                        for candidate in [node] + parents {
                            var actions:CFArray?
                            if AXUIElementCopyActionNames(candidate,&actions) == .success,
                               (actions as? [String])?.contains("AXPress") == true {
                                method = candidate
                                break
                            }
                        }
                    } else if (role == "AXButton" || role == "AXLink"), labels.contains(where:login.contains), entry == nil {
                        entry = node
                    }
                }
                if ["AXTextField","AXTextArea","AXSecureTextField","AXStaticText","AXImage","AXToolbar","AXTabGroup"].contains(role) { return }
                let children = attribute(node,"AXChildren") as? [AXUIElement] ?? []
                if allowed && opened {
                    for child in children.reversed() { walk(child,allowed,depth+1,allowed && role != "AXWebArea" ? [node] + parents.prefix(2) : []) }
                } else {
                    for child in children { walk(child,allowed,depth+1,allowed && role != "AXWebArea" ? [node] + parents.prefix(2) : []) }
                }
            }
            walk(window,false,0)
            if signedIn && entry == nil && candidates.isEmpty { return "account_controls" }
            if attempted {
                pendingStep = challenge ? "site_challenge" : (candidates.isEmpty ? "site_unverified" : "login_still_visible")
                continue
            }
            if googleButton != nil || !candidates.isEmpty {
                attempted = true
                // Chrome may acknowledge AXPress on a text leaf without
                // dispatching a click. Use its containing control instead.
                guard let target = googleButton ?? method ?? candidates.dropFirst().first,
                      AXUIElementPerformAction(target,kAXPressAction as CFString) == .success else {
                    return "press_unsupported"
                }
                continue
            }
            if challenge { pendingStep = "site_challenge" }
            if !opened, let entry, AXUIElementPerformAction(entry,kAXPressAction as CFString) == .success {
                opened = true
            }
        } while Date() < deadline
        if attempted || pendingStep == "site_challenge" { return pendingStep }
        if sawProvider { return "provider_not_actionable" }
        return opened ? "method_unavailable" : "unconfirmed"
    }

    // Chrome presents the account chooser outside the document. Never
    // search page content for buttons that imitate the browser's chooser.
    static func chooseGoogleAccount(_ app: AXUIElement, site:String, account:String) -> String {
        let relyingParty = site == "studio.tripo3d.ai" ? "tripo3d.ai" : site
        let title = "Sign in to " + relyingParty + " with google.com"
        let until = Date().addingTimeInterval(9)
        repeat {
            RunLoop.main.run(until:Date().addingTimeInterval(0.2))
            if cancelled { return "cancelled" }
            let windows = attribute(app,"AXWindows") as? [AXUIElement] ?? []
            var candidates = windows
            if let win = attribute(app,"AXFocusedWindow"), CFGetTypeID(win)==AXUIElementGetTypeID() {
                candidates.insert(win as! AXUIElement,at:0)
            }
            guard let dialog = candidates.first(where:{ attribute($0,"AXTitle") as? String == title }) else { continue }
            var buttons = [AXUIElement]()
            var chooser = false, page = false
            func walk(_ node:AXUIElement,_ depth:Int) {
                guard depth < 12 else {return}
                let role = attribute(node,"AXRole") as? String
                if role == "AXWebArea" { page = true; return }
                if role == "AXButton" || role == "AXStaticText" {
                    let labels = ["AXTitle","AXDescription","AXValue"].compactMap {attribute(node,$0) as? String}
                    if labels.contains("Choose an account to continue") { chooser = true }
                    if role == "AXButton", labels.contains(where: { $0.lowercased().split(whereSeparator: { $0.isWhitespace }).last.map(String.init) == account }) {
                        buttons.append(node)
                    }
                    return
                }
                for child in attribute(node,"AXChildren") as? [AXUIElement] ?? [] {walk(child,depth+1)}
            }
            walk(dialog,0)
            guard !page, chooser, buttons.count == 1 else {continue}
            guard !cancelled, AXUIElementPerformAction(buttons[0],kAXPressAction as CFString) == .success else {return "press_unsupported"}
            RunLoop.main.run(until:Date().addingTimeInterval(0.65))
            return "selected"
        } while Date() < until
        return "pressed"
    }

    // A personalized Google button lives in a separate origin. Only press
    // the account the user selected, inside Google's own button document.
    static func googleFrame(_ app: AXUIElement, site:String, account:String) -> String {
        guard AXIsProcessTrusted(), !account.isEmpty else { return "access_unavailable" }
        AXUIElementSetMessagingTimeout(app,1)
        for name in ["AXEnhancedUserInterface","AXManualAccessibility"] {
            AXUIElementSetAttributeValue(app,name as CFString,kCFBooleanTrue)
        }
        for _ in 0..<8 {
            RunLoop.main.run(until:Date().addingTimeInterval(0.25))
            guard !cancelled else { return "cancelled" }
            guard let win = attribute(app,"AXFocusedWindow"), CFGetTypeID(win)==AXUIElementGetTypeID(),
                  let root = webArea(win as! AXUIElement,host:site) else { continue }
            var budget = 1400
            func find(_ node:AXUIElement,_ frame:Bool,_ depth:Int) -> AXUIElement? {
                guard budget > 0, depth < 32 else { return nil }
                budget -= 1
                let role = attribute(node,"AXRole") as? String
                var google = frame
                if depth > 0 && role == "AXWebArea" {
                    guard !frame, let url = attribute(node,"AXURL") as? URL,
                          url.scheme == "https",url.host == "accounts.google.com",
                          (url.port ?? 443)==443,url.path == "/gsi/button" else { return nil }
                    google = true
                }
                if google && role == "AXButton" {
                    let labels = ["AXTitle","AXDescription"].compactMap {attribute(node,$0) as? String}
                    if labels.contains(where: { $0.lowercased().components(separatedBy: CharacterSet(charactersIn:" ,()\n")).contains(where: { $0 == account || $0 == account+"." }) }) { return node }
                }
                if ["AXImage","AXStaticText","AXTextField"].contains(role ?? "") { return nil }
                for child in (attribute(node,"AXChildren") as? [AXUIElement] ?? []).reversed() {
                    if let hit = find(child,google,depth+1) { return hit }
                }
                return nil
            }
            if let target = find(root,false,0) {
                let press = AXUIElementPerformAction(target,kAXPressAction as CFString)
                guard press == .success || press == .cannotComplete else { return "press_unsupported" }
                return chooseGoogleAccount(app,site:site,account:account)
            }
        }
        return "account_button_unconfirmed"
    }

    static func open(_ args:Fields) throws {
        guard let host = args["site"]?.lowercased(), host.utf8.count <= 253,
              host.range(of:#"^[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?(?:\.[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?)*\.[a-z]{2,63}\z"#,options:.regularExpression) != nil
        else { throw VaultError.unavailable }
        var sites = try load()
        guard let provider = args["provider"] ?? sites[host] else {
            sendEvent(["result":"choose_provider"])
            return
        }
        guard providers.contains(provider) else { throw VaultError.unavailable }
        signal(SIGPIPE,SIG_IGN)
        let changed = sites[host] != provider
        if changed {
            let title = tr("Use ","使用 ") + provider + tr(" for "," 登录 ") + host + "?"
            let app = NSApplication.shared
            app.setActivationPolicy(.accessory)
            let alert = NSAlert()
            alert.messageText = title
            alert.informativeText = tr("Shun will remember this choice for this website. Confirm here or on a paired iPhone.","Shun 会记住这个网站的登录方式。在这里或配对的 iPhone 上确认一次即可。")
            alert.addButton(withTitle:tr("Remember and continue","记住并继续")).keyEquivalent = ""
            alert.addButton(withTitle:tr("Cancel","取消")).keyEquivalent = "\u{1b}"
            var decision:Bool?
            VaultChallenge(service:host,purpose:provider,action:"sign_in_website").ask("website",options:[provider]) { answer in
                guard decision == nil else { return }
                decision = answer["approved"] == "yes"
                app.stopModal()
            }
            app.activate(ignoringOtherApps:true)
            let cancellation = Timer(timeInterval:0.25,repeats:true) { _ in
                if cancelled { app.abortModal() }
            }
            RunLoop.main.add(cancellation,forMode:.modalPanel)
            let result = alert.runModal()
            cancellation.invalidate()
            if decision == nil { decision = result == .alertFirstButtonReturn }
            alert.window.orderOut(nil)
            guard decision == true else {
                sendEvent(["result":"cancelled"])
                return
            }
        }
        if args["session"] == "current" && args["frame"] == nil {
            if changed { sites[host] = provider; try save(sites) }
            sendEvent(["result":"current","site":host,"provider":provider])
            return
        }
        let bundle = URL(fileURLWithPath:"/Applications/Google Chrome.app")
        var code: SecStaticCode?
        var requirement: SecRequirement?
        let rule = #"anchor apple generic and identifier "com.google.Chrome" and certificate leaf[subject.OU] = "EQHXZ8M8AV""#
        guard SecStaticCodeCreateWithPath(bundle as CFURL, [], &code) == 0, let code,
              SecRequirementCreateWithString(rule as CFString, [], &requirement) == 0,
              SecStaticCodeCheckValidity(code, [], requirement) == 0 else { throw VaultError.unavailable }
        if let account = args["frame"] {
            guard !changed,provider=="Google" else { throw VaultError.unavailable }
            let apps = NSRunningApplication.runningApplications(withBundleIdentifier:"com.google.Chrome").filter { $0.bundleURL?.standardizedFileURL == bundle.standardizedFileURL }
            guard apps.count == 1, let chrome = apps.first else { throw VaultError.unavailable }
            sendEvent(["result":googleFrame(AXUIElementCreateApplication(chrome.processIdentifier),site:host,account:account.lowercased())])
            return
        }
        let profile = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent("Library/Application Support/Shun/Vault/Website Browser")
        try FileManager.default.createDirectory(at:profile,withIntermediateDirectories:true,attributes:[.posixPermissions:0o700])
        let lock = profile.appendingPathComponent("SingletonLock")
        func owner() -> NSRunningApplication? {
            guard let owner = try? FileManager.default.destinationOfSymbolicLink(atPath:lock.path),
                  let suffix = owner.split(separator:"-").last, let pid = Int32(suffix),
                  let chrome = NSRunningApplication(processIdentifier:pid),
                  chrome.bundleURL?.standardizedFileURL.path == bundle.standardizedFileURL.path,
                  ownsProfile(pid,profile:profile) else { return nil }
            return chrome
        }
        guard AXIsProcessTrusted() else {
            sendEvent(["result":"unavailable"])
            return
        }
        // Only one short-lived session can own this profile, including
        // across separate local services. Never forward a URL to another owner.
        let fd = Darwin.open(profile.appendingPathComponent(".session").path,O_CREAT|O_RDWR|O_CLOEXEC,0o600)
        guard fd >= 0 else { throw VaultError.unavailable }
        defer { Darwin.close(fd) }
        guard flock(fd,LOCK_EX|LOCK_NB) == 0, owner() == nil, !cancelled else {
            sendEvent(["result":"background"])
            return
        }
        var active:NSRunningApplication?
        var cleaned = false
        defer {
            if !cleaned, let target = active ?? owner() {
                close(target,profile:profile)
            }
        }
        do {
            _ = NSApplication.shared
            let config = NSWorkspace.OpenConfiguration()
            config.createsNewApplicationInstance = true
            config.activates = false
            config.hides = true
            config.addsToRecentItems = false
            config.arguments = ["--user-data-dir="+profile.path,"--no-first-run","--no-default-browser-check","--disable-sync","--disable-background-mode","https://"+host+"/"]
            var failed = false
            NSWorkspace.shared.openApplication(at:bundle,configuration:config) { application,_ in
                DispatchQueue.main.async { failed = application == nil }
            }
            // The profile can acquire its lock before Launch Services finishes
            // the callback. Keep ownership through cancellation during startup.
            let limit = Date().addingTimeInterval(60)
            repeat {
                RunLoop.main.run(until:Date().addingTimeInterval(0.2))
                active = owner()
            } while active == nil && !failed && Date() < limit
            guard !cancelled else { return }
        }
        guard let chrome = active else { throw VaultError.unavailable }
        if changed { sites[host] = provider; try save(sites) }
        guard !cancelled else { return }
        sendEvent(["kind":"opened"])
        let step = advance(chrome.processIdentifier,site:host,provider:provider)
        close(chrome,profile:profile)
        cleaned = true
        guard !cancelled else { return }
        sendEvent(["result":"launched","site":host,"provider":provider,"step":step])
    }
}

private struct VaultChallenge {
    let service: String
    let purpose: String
    let action: String

    func ask(_ kind: String, detail: String = "", options: [String] = [], receive: @escaping (Fields) -> Void) {
        let key = Curve25519.KeyAgreement.PrivateKey()
        let encoded = key.publicKey.rawRepresentation.base64EncodedString()
        let binding = Data(("Shun Vault v1|" + service + "|" + kind + "|" + encoded).utf8)
        sendEvent(["action":action,"service":service,"kind":kind,"key":encoded,"purpose":purpose,"detail":detail,"options":options])
        DispatchQueue.global().async {
            guard let line = readLine(), line.count <= 8192 else {
                if kind == "website" { return }
                exit(1)
            }
            if line == "withdraw" { return }
            let standard = line.replacingOccurrences(of:"-",with:"+").replacingOccurrences(of:"_",with:"/")
            guard let bytes = Data(base64Encoded: standard + String(repeating:"=",count:(4-standard.count%4)%4)),
                  bytes.count >= 60 else { exit(1) }
            do {
                let peer = try Curve25519.KeyAgreement.PublicKey(rawRepresentation:bytes.prefix(32))
                let secret = try key.sharedSecretFromKeyAgreement(with:peer)
                let symmetric = secret.hkdfDerivedSymmetricKey(using:SHA256.self,salt:Data(),sharedInfo:binding,outputByteCount:32)
                let box = try AES.GCM.SealedBox(combined:bytes.dropFirst(32))
                let plain = try AES.GCM.open(box,using:symmetric,authenticating:binding)
                let answer = try JSONDecoder().decode(Fields.self,from:plain)
                DispatchQueue.main.async { receive(answer) }
            } catch { exit(1) }
        }
    }
}

private final class AppleSession: NSObject, WKScriptMessageHandler, WKNavigationDelegate, NSWindowDelegate {
    static let domain = "appstoreconnect.apple.com"
    static let identity = "idmsa.apple.com"
    static var item: [String:Any] {
        var query = Storage.key
        query[kSecAttrService as String] = "app.shun.vault.web.v1"
        query[kSecAttrAccount as String] = domain
        return query
    }
    static func forget() throws {
        let status = SecItemDelete(item as CFDictionary)
        guard status == errSecSuccess || status == errSecItemNotFound else { throw VaultError.unavailable }
    }
    private struct Session: Codable {
        let account: String
        let password: String
        let cookies: [Cookie]
    }
    private struct Cookie: Codable {
        let name, value, domain, path: String
        let expires: Date
        let httpOnly: Bool
        init?(_ cookie: HTTPCookie) {
            guard cookie.isSecure, !cookie.isSessionOnly, let date = cookie.expiresDate, date > Date(),
                  ["apple.com", AppleSession.identity, AppleSession.domain].contains(cookie.domain.trimmingCharacters(in:CharacterSet(charactersIn:"."))) else { return nil }
            name = cookie.name; value = cookie.value; domain = cookie.domain; path = cookie.path
            expires = date; httpOnly = cookie.isHTTPOnly
        }
        var restored: HTTPCookie? {
            guard expires > Date() else { return nil }
            var properties: [HTTPCookiePropertyKey:Any] = [.name:name,.value:value,.domain:domain,.path:path,.expires:expires,.secure:"TRUE"]
            if httpOnly { properties[HTTPCookiePropertyKey("HttpOnly")] = "TRUE" }
            guard let cookie = HTTPCookie(properties:properties), cookie.isSecure, cookie.isHTTPOnly == httpOnly else { return nil }
            return cookie
        }
    }
    private func remember(_ cookies: [HTTPCookie]) throws {
        let data = try JSONEncoder().encode(Session(account:account,password:password,cookies:cookies.compactMap(Cookie.init)))
        let attributes = [kSecValueData as String:data]
        let status = SecItemUpdate(Self.item as CFDictionary,attributes as CFDictionary)
        if status == errSecSuccess { return }
        var query = Self.item
        query[kSecValueData as String] = data
        guard status == errSecItemNotFound, SecItemAdd(query as CFDictionary,nil) == errSecSuccess else { throw VaultError.unavailable }
    }
    private var account = "", password = ""
    private var save = false, busy = false, authenticated = false
    private var web: WKWebView!
    private var window: NSWindow!
    private var channel: VaultChallenge!
    private var task: Fields = [:]
    private var submitted = false
    private var tried = Set<String>()

    private var manual = false
    private var loginFrame: WKFrameInfo?
    private let status = NSTextField(wrappingLabelWithString:"")
    private let cover = NSView()
    private lazy var takeover = NSButton(title:tr("Continue on Mac","在 Mac 上继续"),target:self,action:#selector(useMac))
    private var phase = ""

    private func update(_ state: String, _ message: String) {
        phase = state
        status.stringValue = message
        if ["verifying","manual","stalled","creating"].contains(state) { sendEvent(["kind":state]) }
    }

    @objc private func useMac() {
        guard !manual, !authenticated else { return }
        manual = true
        busy = false
        account = ""; password = ""; save = false
        cover.isHidden = true
        takeover.isHidden = true
        update("manual",tr("Continue on Apple’s page below.","请在下方 Apple 页面继续登录。"))
        if let frame = loginFrame {
            web.evaluateJavaScript("window.stopVault?.()", in:frame, in:.defaultClient, completionHandler:nil)
        }
        window.makeFirstResponder(web)
    }

    func windowWillClose(_ notification: Notification) {
        sendEvent(["kind":"cancelled"])
        exit(0)
    }

    private func present() {
        let frame = NSRect(x:0,y:0,width:840,height:650)
        window = NSWindow(contentRect:frame,styleMask:[.titled,.closable,.miniaturizable,.resizable],backing:.buffered,defer:false)
        window.isReleasedWhenClosed = false
        window.title = "Shun Vault  ·  App Store Connect"
        window.minSize = NSSize(width:560,height:460)
        window.sharingType = .none
        window.delegate = self
        let content = window.contentView!
        takeover.bezelStyle = .rounded
        let bar = NSStackView(views:[status,takeover])
        bar.spacing = 16
        status.setContentHuggingPriority(.defaultLow, for:.horizontal)
        takeover.setContentCompressionResistancePriority(.required, for:.horizontal)
        for v in [web!,cover,bar] {
            v.translatesAutoresizingMaskIntoConstraints = false
            content.addSubview(v)
        }
        NSLayoutConstraint.activate([
            bar.leadingAnchor.constraint(equalTo:content.leadingAnchor,constant:18),
            bar.trailingAnchor.constraint(equalTo:content.trailingAnchor,constant:-18),
            bar.topAnchor.constraint(equalTo:content.topAnchor,constant:12),
            bar.heightAnchor.constraint(greaterThanOrEqualToConstant:30),
            web.topAnchor.constraint(equalTo:bar.bottomAnchor,constant:12),
            web.leadingAnchor.constraint(equalTo:content.leadingAnchor),
            web.trailingAnchor.constraint(equalTo:content.trailingAnchor),
            web.bottomAnchor.constraint(equalTo:content.bottomAnchor),
            cover.topAnchor.constraint(equalTo:web.topAnchor),
            cover.bottomAnchor.constraint(equalTo:web.bottomAnchor),
            cover.leadingAnchor.constraint(equalTo:web.leadingAnchor),
            cover.trailingAnchor.constraint(equalTo:web.trailingAnchor)
        ])
        update("opening",tr("Opening Apple sign-in…","正在打开 Apple 登录页…"))
        window.center()
        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps:true)
    }

    private func stalled() {
        guard !manual, !authenticated, phase != "stalled" else { return }
        update("stalled",tr("Apple sign-in has not advanced. Check the page below or continue on this Mac.","Apple 登录尚未完成。请查看下方页面，或在这台 Mac 上继续。"))
    }

    func start() throws -> Never {
        guard let line = readLine(), let args = try? JSONDecoder().decode(Fields.self,from:Data(line.utf8)),
              let action = args["action"], ["sign_in","create_app"].contains(action) else { exit(1) }
        task = args
        let purpose = action == "sign_in" ? tr("Confirm sign-in on this iPhone","在这部 iPhone 上确认登录") :
            tr("New iOS app","新建 iOS App") + "\n" + ["name","bundleId","sku","language"].map { $0 + " · " + (args[$0] ?? "") }.joined(separator:"\n")
        channel = VaultChallenge(service:Self.domain,purpose:purpose,action:action)
        var query = Self.item
        query[kSecReturnData as String] = true
        let context = LAContext()
        context.interactionNotAllowed = true
        query[kSecUseAuthenticationContext as String] = context
        var cookies: [HTTPCookie] = []
        var raw: CFTypeRef?
        if SecItemCopyMatching(query as CFDictionary,&raw) == errSecSuccess,
           let bytes = raw as? Data, let stored = try? JSONDecoder().decode(Session.self,from:bytes) {
            account = stored.account
            password = stored.password
            cookies = stored.cookies.compactMap { $0.restored }
            save = true
        }
        let app = NSApplication.shared
        app.setActivationPolicy(.accessory)
        let config = WKWebViewConfiguration()
        config.websiteDataStore = .nonPersistent()
        let scripts = config.userContentController
        scripts.add(self,contentWorld:.defaultClient,name:"vault")
        scripts.addUserScript(WKUserScript(source:Self.script,injectionTime:.atDocumentEnd,forMainFrameOnly:false,in:.defaultClient))
        web = WKWebView(frame:CGRect(x:0,y:0,width:1200,height:900),configuration:config)
        web.navigationDelegate = self
        present()
        let restoring = DispatchGroup()
        for cookie in cookies {
            restoring.enter()
            config.websiteDataStore.httpCookieStore.setCookie(cookie) { restoring.leave() }
        }
        restoring.notify(queue:.main) {
            self.web.load(URLRequest(url:URL(string:"https://appstoreconnect.apple.com/apps")!))
        }
        let owner = getppid()
        Timer.scheduledTimer(withTimeInterval:2,repeats:true) { _ in if getppid() != owner { exit(1) } }
        app.run()
        exit(1)
    }

    func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction, decisionHandler: @escaping (WKNavigationActionPolicy)->Void) {
        guard let url = action.request.url, url.scheme == "https", (url.port ?? 443) == 443,
              let frame = action.targetFrame, url.host == Self.domain || (!frame.isMainFrame && url.host == Self.identity)
        else { decisionHandler(.cancel); return }
        decisionHandler(.allow)
    }

    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        let frame = message.frameInfo, origin = frame.securityOrigin
        guard origin.protocol == "https", [0,443].contains(origin.port), web.url?.host == Self.domain,
              let info = message.body as? [String:Any], let kind = info["kind"] as? String else { return }
        let login = origin.host == Self.identity && !frame.isMainFrame
        guard login || (origin.host == Self.domain && frame.isMainFrame) else { return }
        if login { loginFrame = frame }
        if kind == "stalled" && login { stalled(); return }
        if login && (manual || authenticated) { return }
        if busy && kind == "apps" && !authenticated {
            sendEvent(["kind":"manual"])
            busy = false
        }
        guard !busy else { return }
        busy = true
        func deliver(_ answer: Fields) {
            if login {
                guard !self.manual && !self.authenticated else { return }
                self.update("verifying",tr("Received. Waiting for Apple…","已收到，正在等待 Apple 确认…"))
            }
            self.busy = false
            self.web.callAsyncJavaScript("return window.applyAnswer(answer)",arguments:["answer":answer],in:frame,in:.defaultClient) { result in
                if case .failure = result { self.stalled() }

            }
        }
        if login {
            switch kind {
            case "account", "password":
                guard tried.insert(kind).inserted else { busy = false; stalled(); return }
                if !account.isEmpty && !password.isEmpty {
                    deliver(["account":account,"password":password])
                } else {
                    update("login",tr("Sign in here or on your paired iPhone.","请在这台 Mac 或已配对的 iPhone 上登录。"))
                    channel.ask("login",detail:Self.identity) { response in
                        guard !self.manual && !self.authenticated else { return }
                        guard let user = response["account"], !user.isEmpty, let pass = response["password"], !pass.isEmpty else { exit(1) }
                        self.account = user; self.password = pass; self.save = response["remember"] == "yes"
                        deliver(["account":user,"password":pass])
                    }
                }
            case "code":
                guard tried.insert(kind).inserted else { busy = false; stalled(); return }
                update("code",tr("Enter the 6-digit code here or on your paired iPhone.","请在这台 Mac 或已配对的 iPhone 上输入 6 位验证码。"))
                channel.ask("code",detail:Self.identity) { response in
                    guard let code = response["code"], code.utf8.count == 6, code.utf8.allSatisfy({ (48...57).contains($0) }) else { exit(1) }
                    deliver(["code":code])
                }
            case "page":
                update("page",tr("Choose how to proceed here or on your paired iPhone.","请在这台 Mac 或已配对的 iPhone 上选择下一步。"))
                choose(info, deliver)
            default: busy = false
            }
            return
        }
        if kind == "apps" && authenticated {
            var resume = task
            resume["submitted"] = submitted ? "yes" : "no"
            deliver(resume)
        } else if kind == "apps" {
            authenticated = true
            takeover.isHidden = true
            cover.isHidden = false
            update("ok",tr("Signed in to App Store Connect","App Store Connect 已登录"))
            web.configuration.websiteDataStore.httpCookieStore.getAllCookies { cookies in
                if self.save { do { try self.remember(cookies) } catch { exit(1) } }
                self.password = ""
                if self.task["action"] == "sign_in" { sendEvent(["kind":"signed_in"]); exit(0) }
                self.update("creating",tr("Preparing your app record…","正在准备 App 记录…"))
                deliver(self.task)
            }
        } else if authenticated && kind == "approve" && !submitted {
            channel.ask("approve",detail:info["detail"] as? String ?? "") { response in
                guard response["approved"] == "yes" else { exit(1) }
                self.submitted = true
                deliver(response)
            }
        } else if authenticated && kind == "created" && submitted, let id = info["id"] as? String,
                  web.url?.pathComponents.dropFirst().prefix(2).elementsEqual(["apps",id]) == true {
            sendEvent(["kind":"created","appId":id]); exit(0)
        } else if kind == "page" && authenticated {
            choose(info,deliver)
        } else { busy = false }
    }

    private func choose(_ info: [String:Any], _ deliver: @escaping (Fields)->Void) {
        guard let options = info["options"] as? [String], !options.isEmpty, options.count <= 100 else { exit(1) }
        channel.ask("page",detail:String((info["detail"] as? String ?? "").prefix(500)),options:options) { answer in
            guard let raw = answer["index"], let i = Int(raw), options.indices.contains(i) else { exit(1) }
            deliver(["index":raw])
        }
    }
    static let script = #"""
    (() => {
      const auth = location.origin === "https://idmsa.apple.com" && top !== self;
      if (!auth && !(location.origin === "https://appstoreconnect.apple.com" && top === self)) return;
      const visible = el => el && el.getClientRects().length && getComputedStyle(el).visibility !== "hidden";
      const all = (selector,root=document) => [...root.querySelectorAll(selector)].filter(visible);
      const label = el => (el.innerText || el.getAttribute("aria-label") || el.title || "").trim();
      const fill = (el,value) => {
        const proto = el instanceof HTMLSelectElement ? HTMLSelectElement.prototype : HTMLInputElement.prototype;
        el.focus();
        if (auth && document.activeElement === el) {
          el.select();
          if (document.execCommand("insertText",false,value)) return;
        }
        Object.getOwnPropertyDescriptor(proto,"value").set.call(el,value);
        el.dispatchEvent(new InputEvent("input",{bubbles:true,inputType:"insertText"}));
        el.dispatchEvent(new KeyboardEvent("keyup",{bubbles:true}));
        el.dispatchEvent(new Event("change",{bubbles:true}));
        el.blur();
      };
      let stopped = false, interaction = 0;
      window.stopVault = () => { stopped = true; pending = null };
      for (const event of ["pointerdown","keydown","submit"]) {
        document.addEventListener(event, () => { interaction++ }, true);
      }
      const ready = el => visible(el) && !el.matches(":disabled") &&
        !el.closest('[aria-hidden="true"],[aria-busy="true"],[aria-disabled="true"]') &&
        getComputedStyle(el).pointerEvents !== "none";
      const attempted = new Set();
      let pending, task, pauseUntil = 0, clicks = new Set(), started = Date.now(), submitted = false;
      const ask = (kind, apply, extra={}) => {
        if (pending) return;
        if (auth) {
          const step = kind === "page" ? JSON.stringify(extra.options) : kind;
          if (attempted.has(step)) {
            if (Date.now()-started > 15000 && !attempted.has("stalled"+step)) {
              attempted.add("stalled"+step);
              webkit.messageHandlers.vault.postMessage({kind:"stalled"});
            }
            return;
          }
          attempted.add(step);
        }
        pending = apply;
        webkit.messageHandlers.vault.postMessage({kind,...extra});
      };
      window.applyAnswer = answer => {
        const apply = pending;
        pending = null;
        started = Date.now();
        pauseUntil = started + 1800;
        if (apply) apply(answer);
      };
      const choose = (buttons,detail) => {
        const options = buttons.map(label);
        if (!options.length) return;
        ask("page", a => {
          const e = buttons[a.index];
          if (visible(e) && label(e) === options[a.index]) e.click();
        }, {options,detail});
      };
      function signIn() {
        const code = all('input[autocomplete="one-time-code"],input[id^="char"],input[maxlength="1"][inputmode="numeric"],input.form-security-code-input');
        if (code.length === 6 || code.length === 1 && code[0].maxLength !== 1) {
          ask("code", a => {
            code.forEach((input,i) => fill(input,code.length === 1 ? a.code : a.code[i]));
            // Apple normally advances on the last digit. Only use an explicit
            // verification control when the original form is still waiting.
            const version = interaction;
            setTimeout(() => {
              const verify = document.querySelector("#verify-code");
              if (!stopped && version === interaction && ready(verify) &&
                  code.every(ready) && code.map(e=>e.value).join("") === a.code) verify.click();
            },800);
          });
          return;
        }
        const user = document.querySelector("#account_name_text_field");
        const pass = document.querySelector("#password_text_field");
        const submit = document.querySelector("#sign-in");
        if (visible(submit) && (visible(user) || visible(pass))) {
          const password = !!visible(pass) && !pass.closest('[aria-hidden="true"]') && !pass.disabled && getComputedStyle(pass).opacity !== "0";
          ask(password ? "password" : "account", a => {
            const user = document.querySelector("#account_name_text_field");
            const pass = document.querySelector("#password_text_field");
            const field = password ? pass : user;
            if (!visible(field) || field.disabled || field.readOnly) return;
            if (password && user?.value && user.value.trim().toLowerCase() !== a.account.trim().toLowerCase()) return;
            const expected = password ? a.password : a.account;
            const version = interaction;
            if (field.value !== expected) fill(field,expected);
            field.blur();
            const until = Date.now()+5000;
            let candidate, since;
            const advance = () => {
              if (stopped || version !== interaction || !visible(field) || field.value !== expected) return;
              const button = document.querySelector("#sign-in");
              const currentPass = document.querySelector("#password_text_field");
              const atPassword = !!(visible(currentPass) && !currentPass.closest('[aria-hidden="true"]') &&
                !currentPass.disabled && getComputedStyle(currentPass).opacity !== "0");
              if (password !== atPassword) return;
              if (!ready(button)) candidate = null;
              else if (button !== candidate) { candidate = button; since = Date.now() }
              else if (Date.now()-since >= 400) { button.click(); return }
              if (Date.now()<until) setTimeout(advance,100);
            };
            setTimeout(advance,100);
          });
          return;
        }
        if (Date.now()-started > 4000) choose(all("button").filter(e=>!e.disabled && label(e)), all("h1,h2").map(label).join(" "));
      }
      function apps() {
        if (!task) {
          if (location.pathname.startsWith("/apps") && !document.querySelector('iframe[src*="idmsa.apple.com"]') &&
              (all('a[href*="/apps/"],a[href*="/access"],a[href*="/agreements"]').length ||
               all("h1,h2").some(e=>/^(My Apps|Apps|我的 App|App)$/i.test(label(e))))) {
            ask("apps", a=>{task=a;submitted=a.submitted==="yes"});
          }
          return;
        }
        const match = location.pathname.match(/^\/apps\/(\d+)(?:\/|$)/);
        if (submitted && match && document.body.innerText.includes(task.name)) {
          ask("created",()=>{},{id:match[1]}); return;
        }
        const dialog = all('[role=dialog],.modal-content,dialog').at(-1);
        if (!dialog) {
          if (submitted) return;
          const controls = all('button,[role=button],[role=menuitem],a');
          for (const [key,pattern] of [["new",/^(New App|新建 App|新建 App 项目)$/i],["add",/^(Add|Add App|Create App|添加|添加 App|\+)$/i]]) {
            const el = controls.find(e=>pattern.test(label(e)));
            if (el && !clicks.has(key)) { clicks.add(key); el.click(); return }
          }
          if (Date.now()-started > 5000) {
            const candidates = controls.filter(e=>label(e) && /\b(add|apps?|new|provider)\b|添加|新建/i.test(label(e)) && !e.href);
            choose(candidates,"App Store Connect");
          }
          return;
        }
        const fields = all("input,select",dialog);
        const field = pattern => fields.find(e=>pattern.test([e.id,e.name,e.placeholder,e.getAttribute("aria-label"),...[...e.labels||[]].map(label)].join(" ")));
        const platform = all("label",dialog).find(e=>label(e)==="iOS");
        if (platform && !clicks.has("ios") && !platform.control?.checked) { clicks.add("ios"); platform.click(); return }
        const name = field(/appName|\bname\b|名称/i), sku = field(/sku/i);
        const bundle = field(/bundle|套装|捆绑/i), language = field(/language|locale|语言/i);
        for (const [e,key] of [[name,"name"],[sku,"sku"],[bundle,"bundleId"],[language,"language"]]) {
          if (!e || clicks.has(key)) continue;
          let value = task[key];
          if (e.tagName === "SELECT") {
            const option = [...e.options].find(o=>o.value === value || o.text.trim() === value || o.text.trim().endsWith(" - "+value));
            if (!option) continue;
            value = option.value;
          } else if (e.type !== "text") continue;
          clicks.add(key);
          if (e.value !== value) { fill(e,value); return }
        }
        if (submitted) return;
        const create = all("button",dialog).find(e=>/^(Create|创建)$/i.test(label(e)));
        const valid = () => visible(create) && !create.disabled && name?.value === task.name && sku?.value === task.sku &&
          [bundle?.value,bundle?.selectedOptions?.[0]?.text.trim()].some(v=>v===task.bundleId || v?.endsWith(" - "+task.bundleId)) &&
          (language?.value===task.language || language?.selectedOptions?.[0]?.text.trim()===task.language);
        if (valid()) {
          const detail = dialog.innerText.slice(0,500);
          ask("approve",a=>{if (a.approved==="yes" && valid() && detail===dialog.innerText.slice(0,500)) { submitted=true; create.click() }},{detail});
        } else if (Date.now()-started > 6000) {
          const choices = all('button[aria-haspopup], [role=option], [role=combobox],label',dialog).filter(e=>e!==create && label(e));
          choose(choices,dialog.innerText.slice(0,500));
        }
      }
      setInterval(()=>{ if (!stopped && !pending && Date.now() >= pauseUntil) auth ? signIn() : apps() },650);
    })()
    """#
}
do { try run() } catch { exit(1) }
