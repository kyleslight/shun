import AppKit
import WebKit

private typealias Object = [String: Any]
private var pages = [String: PreviewPage]()
private weak var mounted: PreviewPage?

// The web content has no native message handlers or access to the plugin host.
private final class PreviewPage: NSObject, WKNavigationDelegate {
  let root: URL
  let web: WKWebView
  var origins = Set<String>()
  var last = Date()
  var failure: String?
  let console = NSScrollView()
  let output = NSTextView()
  var inspecting = false
  init(_ root: URL) {
    self.root = root
    let config = WKWebViewConfiguration()
    if #available(macOS 14.0, *) { config.preferences.inactiveSchedulingPolicy = .none }
    config.websiteDataStore = .nonPersistent()
    config.userContentController.addUserScript(
      WKUserScript(
        source: """
          (() => {
            const log = window.__shunLog = [];
            function add(level,args){ log.push({level,message:args.map(String).join(' ').slice(0,500)});if(log.length>50)log.shift() }
            for (let key of ['log','warn','error','info']) {
              const orig = console[key]; console[key]=(...args)=>{add(key,args);orig.apply(console,args)}
            }
            addEventListener('error',e=>add('error',[e.message]));
            addEventListener('unhandledrejection',e=>add('error',[e.reason]));
          })()
          """, injectionTime: .atDocumentStart, forMainFrameOnly: true))
    web = WKWebView(frame: NSRect(x: 0, y: 0, width: 1100, height: 700), configuration: config)
    super.init()
    web.navigationDelegate = self
  }
  func allows(_ url: URL?) -> Bool {
    guard let url else { return false }
    if url.isFileURL {
      return url.standardizedFileURL.resolvingSymlinksInPath().path.hasPrefix(root.path + "/")
        && ["html", "htm"].contains(url.pathExtension.lowercased())
    }
    guard let host = url.host, let port = url.port, let scheme = url.scheme else { return false }
    return origins.contains("\(scheme)://\(host):\(port)")
  }
  func webView(
    _ webView: WKWebView, decidePolicyFor action: WKNavigationAction,
    decisionHandler: @escaping (WKNavigationActionPolicy) -> Void
  ) {
    decisionHandler(
      action.targetFrame?.isMainFrame == false || allows(action.request.url) ? .allow : .cancel)
  }
  func webView(
    _ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!,
    withError error: Error
  ) {
    failure = error.localizedDescription
  }
  func load(_ url: URL) {
    failure = nil
    if url.isFileURL {
      web.loadFileURL(url.resolvingSymlinksInPath(), allowingReadAccessTo: root)
    } else {
      web.load(URLRequest(url: url))
    }
  }
  func navigate(_ action: String) {
    switch action {
    case "back": web.goBack()
    case "forward": web.goForward()
    case "refresh":
      failure = nil
      web.reload()
    default:
      if action.hasPrefix("go:"), let url = URL(string: String(action.dropFirst(3))), allows(url) {load(url)}
    }
  }
  func inspect(_ req: Object, _ reply: @escaping (Object) -> Void) {
    let args = req["args"] as? Object ?? [:]
    let action = args["action"] as? Object ?? [:]
    let kind = action["type"] as? String ?? ""
    origins = Set(req["origins"] as? [String] ?? [])
    if let size = args["viewport"] as? Object, web.superview == nil {
      web.setFrameSize(
        NSSize(width: size["width"] as? Int ?? 1100, height: size["height"] as? Int ?? 700))
    }
    if let raw = req["url"] as? String, let url = URL(string: raw), allows(url) {
      if args["reload"] as? Bool == true || url.isFileURL || url != web.url || kind == "navigate" { load(url) }
    } else if !allows(web.url) {
      reply(["error": "Open a local page with browser_debug first"])
      return
    } else {
      navigate(kind)
    }
    func snapshot(_ attempts: Int) {
      if web.isLoading && attempts > 0 {
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.05) { snapshot(attempts - 1) }
        return
      }
      guard allows(web.url), failure == nil, !web.isLoading else {
        reply(["error": failure ?? "Preview unavailable"])
        return
      }
      web.evaluateJavaScript(
        """
        (()=>{
          if(document.querySelector('input[type=password]')) throw Error('auth_required');
          // Preserve mixed simulator orientations on static image contact sheets.
          const images=Array.from(document.body.children);
          if (images.length && images.every(el=>el.tagName==='IMG') &&
              !document.body.textContent.trim() && !document.scripts.length &&
              ['flex','inline-flex','grid'].includes(getComputedStyle(document.body).display)) {
            for (const img of images) {
              if (getComputedStyle(img).objectFit==='fill') {
                img.style.alignSelf='start';
                img.style.objectFit='contain';
              }
            }
          }
          const controls=window.__shunControls=Array.from(document.querySelectorAll('button,a,input,textarea,select,canvas,[role=button]')).slice(0,60);
          const resources=performance.getEntriesByType('resource');
          let storage={};try{storage={local:Object.keys(localStorage).slice(0,50),session:Object.keys(sessionStorage).slice(0,50)}}catch{}
          const canvas=Array.from(document.querySelectorAll('canvas')).slice(0,4).map(el=>{
            try {
              const copy=document.createElement('canvas');copy.width=copy.height=96;
              const ctx=copy.getContext('2d');ctx.drawImage(el,0,0,96,96);
              const hash=ctx.getImageData(0,0,96,96).data.reduce((h,n)=>Math.imul(h^n,16777619),2166136261);
              return {width:el.width,height:el.height,fingerprint:(hash>>>0).toString(16)}
            }catch{return {unreadable:true}}
          });
          return JSON.stringify({canvas,visibility:document.visibilityState,url:location.href,title:document.title.slice(0,200),text:document.body?.innerText.slice(0,4000),
            console:window.__shunLog,viewport:[innerWidth,innerHeight],storage,performance:{duration:performance.now(),resources:resources.length},
            network:resources.slice(-50).map(e=>({url:e.name.slice(0,300),duration:e.duration,status:e.responseStatus})),
            controls:controls.map((el,i)=>({ref:'c'+(i+1),tag:el.tagName,label:(el.getAttribute('aria-label')||el.innerText||el.id||'').slice(0,100)}))});
        })()
        """
      ) { value, error in
        guard let str = value as? String,
          var out = try? JSONSerialization.jsonObject(with: Data(str.utf8)) as? Object
        else {
          reply(["error": "Page unavailable or authentication required"])
          return
        }
        guard args["screenshot"] as? Bool == true else {
          reply(out)
          return
        }
        self.web.takeSnapshot(with: nil) { img, _ in
          guard let t = img?.tiffRepresentation,
            let png = NSBitmapImageRep(data: t)?.representation(using: .png, properties: [:])
          else {
            reply(["error": "Preview snapshot failed"])
            return
          }
          out["png"] = png.base64EncodedString()
          reply(out)
        }
      }
    }
    func wait() {
      let delay = (args["wait_ms"] as? Int ?? 200) + (args["profile_ms"] as? Int ?? 0)
      DispatchQueue.main.asyncAfter(deadline: .now() + Double(delay) / 1000) { snapshot(240) }
    }
    if !["click", "fill", "select", "press", "scroll"].contains(kind) {
      wait()
      return
    }
    web.callAsyncJavaScript(
      """
      if(document.querySelector('input[type=password]')) throw Error('auth_required');
      if(a.type==='scroll'){scrollBy(a.x||0,a.y||0);return}
      if(a.type==='press'){
        let key=a.key==='Space'?' ':a.key,code=key===' '?'Space':/^[a-z]$/i.test(key)?'Key'+key.toUpperCase():key;
        for(const type of ['keydown','keyup']) (document.activeElement||document.body).dispatchEvent(new KeyboardEvent(type,{key,code,bubbles:true}));
        return
      }
      const el=a.ref?window.__shunControls?.[Number(a.ref.slice(1))-1]:a.selector?document.querySelector(a.selector):document.elementFromPoint(a.x,a.y);
      if(!el?.isConnected)throw Error('Missing control');
      el.focus();
      if(a.type==='click'){
        const r=el.getBoundingClientRect();
        for(const type of ['mousedown','mouseup','click'])el.dispatchEvent(new MouseEvent(type,{bubbles:true,clientX:a.x??r.x+r.width/2,clientY:a.y??r.y+r.height/2}));
      } else {
        el.value=a.value;for(const type of ['input','change'])el.dispatchEvent(new Event(type,{bubbles:true}));
      }
      """, arguments: ["a": action], in: nil, in: .page
    ) { result in
      if case .failure = result {
        reply(["error": "Preview action failed"])
        return
      }
      wait()
    }
  }
}

private func page(_ req: Object) -> PreviewPage? {
  guard let id = req["id"] as? String, let path = req["root"] as? String else { return nil }
  let root = URL(fileURLWithPath: path).resolvingSymlinksInPath()
  if pages[id]?.root != root { pages[id] = PreviewPage(root) }
  pages[id]?.last = Date()
  if req["args"] != nil { scheduleCleanup() }
  return pages[id]
}
private var cleanupPending = false
private func scheduleCleanup() {
  if cleanupPending { return }
  cleanupPending = true
  DispatchQueue.main.asyncAfter(deadline: .now() + 901) {
    cleanupPending = false
    pages = pages.filter { $0.value === mounted || $0.value.last.timeIntervalSinceNow > -900 }
    if !pages.isEmpty { scheduleCleanup() }
  }
}

@_cdecl("shun_preview_request")
public func request(_ fd: Int32, _ str: UnsafePointer<CChar>) {
  let data = Data(String(cString: str).utf8)
  let handle = FileHandle(fileDescriptor: fd, closeOnDealloc: true)
  DispatchQueue.main.async {
    guard let req = try? JSONSerialization.jsonObject(with: data) as? Object, let guest = page(req)
    else {
      try? handle.close()
      return
    }
    guest.inspect(req) { out in
      DispatchQueue.global().async {
        if let bytes = try? JSONSerialization.data(withJSONObject: out) {
          try? handle.write(contentsOf: bytes)
        }
        try? handle.close()
      }
    }
  }
}

@_cdecl("shun_preview_exists")
public func exists(_ id: UnsafePointer<CChar>) -> Bool {
  pages[String(cString: id)] != nil
}

@_cdecl("shun_preview_mount")
public func mount(
  _ ptr: UnsafeMutableRawPointer, _ str: UnsafePointer<CChar>, _ width: Double, _ device: Double,
  _ command: UnsafePointer<CChar>
) {
  let parent = Unmanaged<NSView>.fromOpaque(ptr).takeUnretainedValue()
  guard width > 0,
    let req = try? JSONSerialization.jsonObject(with: Data(String(cString: str).utf8)) as? Object,
    let guest = page(req)
  else {
    if mounted != nil { scheduleCleanup() }
    mounted?.console.removeFromSuperview()
    mounted?.web.removeFromSuperview()
    mounted = nil
    return
  }
  if mounted !== guest {
    mounted?.console.removeFromSuperview()
    mounted?.web.removeFromSuperview()
    mounted = guest
    parent.addSubview(guest.web, positioned: .above, relativeTo: nil)

  }
  let extra: CGFloat = req["debug"] as? Bool == true ? 180 : 0
  let height = max(1, parent.bounds.height - 90 - extra)
  if extra > 0 {
    if guest.console.superview == nil {
      guest.output.isEditable = false
      guest.output.font = .monospacedSystemFont(ofSize:11,weight:.regular)
      guest.console.hasVerticalScroller = true
      guest.console.documentView = guest.output
      parent.addSubview(guest.console)
    }
    guest.console.frame = NSRect(x:parent.bounds.width - CGFloat(req["rail"] as? Double ?? 0) - width,y:parent.isFlipped ? height+90 : 0,width:width,height:extra)
    guest.output.frame.size.width = width
    if !guest.inspecting {
      guest.inspecting = true
      guest.web.evaluateJavaScript("window.__shunLog.map(e=>e.level+'  '+e.message).join('\\n')") { result,_ in
        guest.inspecting = false
        let text = result as? String ?? ""
        guest.output.string = text.isEmpty ? "Console" : text
      }
    }
  } else { guest.console.removeFromSuperview() }
  let scale = device > 0 ? min(1, width / device, height / (device == 390 ? 844 : 1024)) : 1
  let w = device > 0 ? device * scale : width
  let h = device > 0 ? (device == 390 ? 844 : 1024) * scale : height
  guest.web.frame = NSRect(
    x: parent.bounds.width - CGFloat(req["rail"] as? Double ?? 0) - width + (width - w) / 2,
    y: (parent.isFlipped ? 90 : extra) + (height - h) / 2, width: w, height: h)
  guest.web.bounds.size = NSSize(width: w / scale, height: h / scale)
  guest.navigate(String(cString: command))
}

@_cdecl("shun_preview_url")
public func currentURL(_ id: UnsafePointer<CChar>) -> UnsafeMutablePointer<CChar>? {
  strdup(pages[String(cString:id)]?.web.url?.absoluteString ?? "")
}
