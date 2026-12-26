import AppKit
import Security
import LocalAuthentication

// This process accepts no caller-supplied destinations, request bodies or headers.
// Its only stdout result is a public GitHub login, or an empty cancellation.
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
    guard CommandLine.arguments.count == 2, management || CommandLine.arguments[1] == "github-account" else { exit(1) }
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

do { try run() } catch { exit(1) }
