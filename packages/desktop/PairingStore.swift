import CommonCrypto
import CryptoKit
// Access only Shun-owned encrypted documents.
import Foundation
import Security

enum Failure: Error { case unavailable, invalid }
func item(_ service: String, _ account: String) -> [String: Any] {
  [
    kSecClass as String: kSecClassGenericPassword,
    kSecAttrService as String: service, kSecAttrAccount as String: account,
  ]
}
func readItem(_ query: [String: Any]) throws -> Data? {
  var args = query
  args[kSecReturnData as String] = true
  var value: CFTypeRef?
  let status = SecItemCopyMatching(args as CFDictionary, &value)
  if status == errSecItemNotFound { return nil }
  guard status == errSecSuccess, let data = value as? Data else { throw Failure.unavailable }
  return data
}
func pairingKey() throws -> SymmetricKey {
  var query = item("app.shun.desktop.native", "Pairing")
  if let bytes = try readItem(query) {
    guard bytes.count == 32 else { throw Failure.invalid }
    return SymmetricKey(data: bytes)
  }
  let key = SymmetricKey(size: .bits256)
  query[kSecValueData as String] = key.withUnsafeBytes { Data($0) }
  query[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
  guard SecItemAdd(query as CFDictionary, nil) == errSecSuccess else { throw Failure.unavailable }
  return key
}
func migrate(_ key: SymmetricKey) throws {
  let fm = FileManager.default
  let profile = fm.homeDirectoryForCurrentUser.appendingPathComponent(
    "Library/Application Support/shun")
  let source = profile.appendingPathComponent("remote-links.json")
  let target = profile.appendingPathComponent("native-links.bin")
  if fm.fileExists(atPath: target.path) || !fm.fileExists(atPath: source.path) { return }
  let attrs = try fm.attributesOfItem(atPath: source.path)
  guard attrs[.type] as? FileAttributeType == .typeRegular,
    attrs[.ownerAccountID] as? UInt32 == getuid(),
    let size = attrs[.size] as? Int, size < 4_000_000,
    let encrypted = Data(
      base64Encoded: try String(contentsOf: source, encoding: .utf8).trimmingCharacters(
        in: .whitespacesAndNewlines)),
    encrypted.starts(with: Data("v10".utf8))
  else { throw Failure.invalid }
  let data = try unsealDocument(encrypted)
  guard let doc = try JSONSerialization.jsonObject(with: data) as? [String: Any],
    doc["version"] as? Int == 2, doc["links"] is [[String: Any]]
  else { throw Failure.invalid }
  let sealed = try AES.GCM.seal(data, using: key)
  guard let combined = sealed.combined else { throw Failure.invalid }
  try combined.base64EncodedData().write(to: target, options: .withoutOverwriting)
}
func unsealDocument(_ encrypted: Data) throws -> Data {
  guard let appData = try readItem(item("Shun Safe Storage", "Shun Key")) else {
    throw Failure.unavailable
  }
  var legacy = [UInt8](repeating: 0, count: 16)
  let salt = Array("saltysalt".utf8)
  let status = appData.withUnsafeBytes { raw in
    CCKeyDerivationPBKDF(
      CCPBKDFAlgorithm(kCCPBKDF2), raw.bindMemory(to: CChar.self).baseAddress, appData.count,
      salt, salt.count, CCPseudoRandomAlgorithm(kCCPRFHmacAlgSHA1), 1003, &legacy, 16)
  }
  guard status == kCCSuccess else { throw Failure.invalid }
  let input = Array(encrypted.dropFirst(3))
  var plain = [UInt8](repeating: 0, count: input.count + 16)
  var count = 0
  let iv = [UInt8](repeating: 32, count: 16)
  guard
    CCCrypt(
      CCOperation(kCCDecrypt), CCAlgorithm(kCCAlgorithmAES), CCOptions(kCCOptionPKCS7Padding),
      legacy, 16, iv, input, input.count, &plain, input.count + 16, &count) == kCCSuccess
  else { throw Failure.invalid }
  return Data(plain.prefix(count))
}
umask(0o077)
do {
  if CommandLine.arguments.last == "--subscription-models" {
    try subscriptionModels()
    exit(0)
  }
  let key = try pairingKey()
  if CommandLine.arguments.last == "--migrate" {
    try migrate(key)
  } else if CommandLine.arguments.last == "--open" {
    guard let bytes = Data(base64Encoded: FileHandle.standardInput.readDataToEndOfFile()) else {
      throw Failure.invalid
    }
    FileHandle.standardOutput.write(
      try AES.GCM.open(AES.GCM.SealedBox(combined: bytes), using: key))
  } else if CommandLine.arguments.last == "--seal" {
    let sealed = try AES.GCM.seal(FileHandle.standardInput.readDataToEndOfFile(), using: key)
    guard let bytes = sealed.combined else { throw Failure.invalid }
    FileHandle.standardOutput.write(bytes.base64EncodedData())
  } else {
    exit(2)
  }
} catch { exit(1) }

// The signed-in connection is never sent to an editable endpoint or to the UI.
private final class Request: NSObject, URLSessionTaskDelegate, @unchecked Sendable {
  var result: (Data, Int)?
  func urlSession(
    _ session: URLSession, task: URLSessionTask,
    willPerformHTTPRedirection response: HTTPURLResponse, newRequest request: URLRequest,
    completionHandler: @escaping (URLRequest?) -> Void
  ) { completionHandler(nil) }
  func perform(_ req: URLRequest) throws -> (Data, Int) {
    let session = URLSession(configuration: .ephemeral, delegate: self, delegateQueue: nil)
    defer { session.invalidateAndCancel() }
    let done = DispatchSemaphore(value: 0)
    session.dataTask(with: req) { bytes, response, _ in
      if let data = bytes, let http = response as? HTTPURLResponse {
        self.result = (data, http.statusCode)
      }
      done.signal()
    }.resume()
    guard done.wait(timeout: .now() + 18) == .success, let result else { throw Failure.unavailable }
    return result
  }
}
func subscriptionModels() throws {
  let profile = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent(
    "Library/Application Support/Shun")
  let file = profile.appendingPathComponent("model-subscriptions.json")
  let id = "chatgpt-subscription"
  let bytes = try Data(contentsOf: file)
  guard let entries = try JSONSerialization.jsonObject(with: bytes) as? [String: String],
    let entry = entries[id], let encrypted = Data(base64Encoded: entry),
    encrypted.starts(with: Data("v10".utf8))
  else { throw Failure.invalid }
  let legacy = try unsealDocument(encrypted)
  let key = try pairingKey()
  let cache = profile.appendingPathComponent("native-subscription.bin")
  let binding = Data(SHA256.hash(data: encrypted))
  let saved = try? AES.GCM.open(
    AES.GCM.SealedBox(combined: Data(contentsOf: cache)), using: key, authenticating: binding)
  guard var auth = try JSONSerialization.jsonObject(with: saved ?? legacy) as? [String: Any],
    var access = auth["access"] as? String
  else { throw Failure.invalid }
  for attempt in 0...1 {
    if attempt == 1
      || (auth["expires"] as? Double ?? 0) < Date().timeIntervalSince1970 * 1000 + 60000
    {
      guard let refresh = auth["refresh"] as? String else { throw Failure.invalid }
      var req = URLRequest(
        url: URL(string: "https://auth.openai.com/oauth/token")!, timeoutInterval: 15)
      req.httpMethod = "POST"
      req.setValue("application/x-www-form-urlencoded", forHTTPHeaderField: "Content-Type")
      var form = URLComponents()
      form.queryItems = [
        URLQueryItem(name: "grant_type", value: "refresh_token"),
        URLQueryItem(name: "client_id", value: "app_EMoamEEZ73f0CkXaXp7hrann"),
        URLQueryItem(name: "refresh_token", value: refresh),
      ]
      req.httpBody = form.percentEncodedQuery?.replacingOccurrences(of: "+", with: "%2B").data(
        using: .utf8)
      let (body, status) = try Request().perform(req)
      guard status == 200,
        let reply = try JSONSerialization.jsonObject(with: body) as? [String: Any],
        let token = reply["access_token"] as? String,
        let rotated = reply["refresh_token"] as? String,
        let lifetime = reply["expires_in"] as? Double
      else { exit(3) }
      access = token
      auth["access"] = token
      auth["refresh"] = rotated
      auth["expires"] = (Date().timeIntervalSince1970 + lifetime) * 1000
      let sealed = try AES.GCM.seal(
        JSONSerialization.data(withJSONObject: auth), using: key, authenticating: binding)
      guard let combined = sealed.combined else { throw Failure.invalid }
      try combined.write(to: cache, options: .atomic)
    }
    let segments = access.components(separatedBy: ".")
    guard segments.count == 3 else { throw Failure.invalid }
    var raw = segments[1].replacingOccurrences(of: "-", with: "+").replacingOccurrences(
      of: "_", with: "/")
    while raw.count % 4 != 0 { raw += "=" }
    guard let data = Data(base64Encoded: raw),
      let claims = try JSONSerialization.jsonObject(with: data) as? [String: Any],
      let info = claims["https://api.openai.com/auth"] as? [String: Any],
      let account = info["chatgpt_account_id"] as? String
    else { throw Failure.invalid }
    var req = URLRequest(
      url: URL(string: "https://chatgpt.com/backend-api/codex/models?client_version=0.177.1")!,
      timeoutInterval: 15)
    req.setValue("Bearer " + access, forHTTPHeaderField: "Authorization")
    req.setValue(account, forHTTPHeaderField: "ChatGPT-Account-Id")
    req.setValue("application/json", forHTTPHeaderField: "Accept")
    let (body, status) = try Request().perform(req)
    if status == 401 && attempt == 0 { continue }
    guard status == 200, let reply = try JSONSerialization.jsonObject(with: body) as? [String: Any],
      let models = reply["models"] as? [[String: Any]]
    else { exit(status == 401 ? 3 : 4) }
    let allowed = [
      "slug", "display_name", "visibility", "supported_in_api", "priority", "context_window",
      "max_output_tokens", "supported_reasoning_levels", "input_modalities",
    ]
    FileHandle.standardOutput.write(
      try JSONSerialization.data(
        withJSONObject: models.map { row in row.filter { allowed.contains($0.key) } }))
    return
  }
}
