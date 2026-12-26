import AppKit
import Security
import LocalAuthentication

// This process accepts no caller-supplied destinations, request bodies or headers.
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
    guard CommandLine.arguments.count == 2, management || ["github-account","app-store-connect"].contains(CommandLine.arguments[1]) else { exit(1) }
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
    if management {
        switch prompt("Shun Vault",tr("Choose a service", "选择服务"),["GitHub","App Store Connect",cancel]) {
        case 0: break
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

private struct VaultChallenge {
    let service: String
    let purpose: String

    func ask(_ kind: String, detail: String = "", options: [String] = [], receive: @escaping (Fields) -> Void) {
        let key = Curve25519.KeyAgreement.PrivateKey()
        let encoded = key.publicKey.rawRepresentation.base64EncodedString()
        let binding = Data(("Shun Vault v1|" + service + "|" + kind + "|" + encoded).utf8)
        sendEvent(["service":service,"kind":kind,"key":encoded,"purpose":purpose,"detail":detail,"options":options])
        DispatchQueue.global().async {
            guard let line = readLine(), line.count <= 8192 else { exit(1) }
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

private final class AppleSession: NSObject, WKScriptMessageHandler, WKNavigationDelegate {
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

    func start() throws -> Never {
        guard let line = readLine(), let args = try? JSONDecoder().decode(Fields.self,from:Data(line.utf8)),
              let action = args["action"], ["sign_in","create_app"].contains(action) else { exit(1) }
        task = args
        let purpose = action == "sign_in" ? tr("Sign in on your Mac","在 Mac 上登录") :
            tr("New iOS app","新建 iOS App") + "\n" + ["name","bundleId","sku","language"].map { $0 + " · " + (args[$0] ?? "") }.joined(separator:"\n")
        channel = VaultChallenge(service:Self.domain,purpose:purpose)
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
        window = NSWindow(contentRect:web.frame,styleMask:[.borderless],backing:.buffered,defer:false)
        window.contentView = web
        window.ignoresMouseEvents = true
        window.sharingType = .none
        window.alphaValue = 0
        window.orderBack(nil)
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
        guard !busy, origin.protocol == "https", [0,443].contains(origin.port), web.url?.host == Self.domain,
              let info = message.body as? [String:Any], let kind = info["kind"] as? String else { return }
        let login = origin.host == Self.identity && !frame.isMainFrame
        guard login || (origin.host == Self.domain && frame.isMainFrame) else { return }
        busy = true
        func deliver(_ answer: Fields) {
            self.busy = false
            self.web.callAsyncJavaScript("return window.applyAnswer(answer)",arguments:["answer":answer],in:frame,in:.defaultClient) { result in
                if case .failure = result { exit(1) }

            }
        }
        if login {
            switch kind {
            case "account", "password":
                if !account.isEmpty && !password.isEmpty && tried.insert(kind).inserted {
                    deliver(["account":account,"password":password])
                } else {
                    channel.ask("login",detail:Self.identity) { response in
                        guard let user = response["account"], !user.isEmpty, let pass = response["password"], !pass.isEmpty else { exit(1) }
                        self.account = user; self.password = pass; self.save = response["remember"] == "yes"
                        self.tried = [kind]
                        deliver(["account":user,"password":pass])
                    }
                }
            case "code":
                channel.ask("code",detail:Self.identity) { response in
                    guard let code = response["code"], code.utf8.count == 6, code.utf8.allSatisfy({ (48...57).contains($0) }) else { exit(1) }
                    deliver(["code":code])
                }
            case "page": choose(info, deliver)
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
            web.configuration.websiteDataStore.httpCookieStore.getAllCookies { cookies in
                if self.save { do { try self.remember(cookies) } catch { exit(1) } }
                self.password = ""
                if self.task["action"] == "sign_in" { sendEvent(["kind":"signed_in"]); exit(0) }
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
        Object.getOwnPropertyDescriptor(proto,"value").set.call(el,value);
        for (const type of ["input","change"]) el.dispatchEvent(new Event(type,{bubbles:true}));
        el.blur();
      };
      let pending, task, pauseUntil = 0, clicks = new Set(), started = Date.now(), submitted = false;
      const ask = (kind, apply, extra={}) => {
        if (pending) return;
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
            const verify = document.querySelector('#verify-code,button[type=submit]');
            if (visible(verify) && !verify.disabled) verify.click();
          });
          return;
        }
        const user = document.querySelector("#account_name_text_field");
        const pass = document.querySelector("#password_text_field");
        const submit = document.querySelector("#sign-in");
        if (visible(submit) && (visible(user) || visible(pass))) {
          const password = visible(pass) && !pass.closest('[aria-hidden="true"]') && !pass.disabled && getComputedStyle(pass).opacity !== "0";
          ask(password ? "password" : "account", a => {
            if (visible(user) && !user.readOnly && !user.disabled && user.value !== a.account) fill(user,a.account);
            if (password) fill(pass,a.password);
            setTimeout(()=>{ if (visible(submit) && !submit.disabled) submit.click() },300);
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
      setInterval(()=>{ if (!pending && Date.now() >= pauseUntil) auth ? signIn() : apps() },650);
    })()
    """#
}
do { try run() } catch { exit(1) }
