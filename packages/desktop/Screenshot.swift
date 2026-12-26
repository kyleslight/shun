import AppKit
import Carbon.HIToolbox

private enum Tool: Int { case rectangle, ellipse, arrow, pen }

private struct Stroke {
  let tool: Tool
  var points: [NSPoint]
  var ink = inks[0]
  var width: CGFloat = 4
  func draw() {
    guard let a = points.first, let b = points.last else { return }
    let path = NSBezierPath()
    path.lineWidth = width
    path.lineJoinStyle = .round
    path.lineCapStyle = .round
    switch tool {
    case .rectangle:
      path.appendRect(
        NSRect(x: min(a.x, b.x), y: min(a.y, b.y), width: abs(b.x - a.x), height: abs(b.y - a.y)))
    case .ellipse:
      path.appendOval(
        in: CGRect(
          x: min(a.x, b.x), y: min(a.y, b.y), width: abs(b.x - a.x), height: abs(b.y - a.y)))
    case .arrow:
      path.move(to: a)
      path.line(to: b)
      let angle = atan2(b.y - a.y, b.x - a.x)
      let length = min(14, hypot(b.y - a.y, b.x - a.x) * 0.4)
      for theta in [angle - 0.5, angle + 0.5] {
        path.move(to: b)
        path.line(to: NSPoint(x: b.x - length * cos(theta), y: b.y - length * sin(theta)))
      }
    case .pen:
      path.move(to: a)
      for point in points.dropFirst() { path.line(to: point) }
    }
    ink.setStroke()
    path.stroke()
  }
}

private final class Canvas: NSView {
  let original: NSBitmapImageRep
  var tool = Tool.rectangle
  var strokes: [Stroke] = []
  var current: Stroke?
  var ink = inks[0]
  var width: CGFloat = 4
  var redo: [Stroke] = []
  init(_ image: NSBitmapImageRep, size: NSSize) {
    original = image
    super.init(frame: NSRect(origin: .zero, size: size))
  }
  required init?(coder: NSCoder) { nil }
  override var acceptsFirstResponder: Bool { true }
  override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
  override func resetCursorRects() { addCursorRect(bounds, cursor: .crosshair) }
  override func draw(_ dirtyRect: NSRect) {
    drawContent()
    drawSelectionBorder(bounds)
  }
  private func drawContent() {
    original.draw(in: bounds)
    for stroke in strokes { stroke.draw() }
    current?.draw()
  }
  override func mouseDown(with event: NSEvent) {
    if event.clickCount == 2 {
      (window as? MarkupPanel)?.copyImage()
      return
    }
    (window as? MarkupPanel)?.styles.isHidden = true
    current = Stroke(
      tool: tool, points: [convert(event.locationInWindow, from: nil)], ink: ink, width: width)
  }
  override func mouseDragged(with event: NSEvent) {
    current?.points.append(convert(event.locationInWindow, from: nil))
    needsDisplay = true
  }
  override func mouseUp(with event: NSEvent) {
    mouseDragged(with: event)
    if let stroke = current, let a = stroke.points.first,
      stroke.points.contains(where: { hypot($0.x - a.x, $0.y - a.y) > 1 })
    {
      strokes.append(stroke)
      redo.removeAll()
    }
    current = nil
    (window as? MarkupPanel)?.refresh()
    needsDisplay = true
  }
  func png() -> Data? {
    // Render the annotations at source pixel resolution, even for a scaled preview.
    if strokes.isEmpty { return original.representation(using: .png, properties: [:]) }
    let w = original.pixelsWide
    let h = original.pixelsHigh
    guard
      let bitmap = NSBitmapImageRep(
        bitmapDataPlanes: nil, pixelsWide: w, pixelsHigh: h, bitsPerSample: 8, samplesPerPixel: 4,
        hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0
      ),
      let context = NSGraphicsContext(bitmapImageRep: bitmap)
    else { return nil }
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = context
    context.cgContext.scaleBy(x: CGFloat(w) / bounds.width, y: CGFloat(h) / bounds.height)
    drawContent()
    NSGraphicsContext.restoreGraphicsState()
    bitmap.size = original.size
    return bitmap.representation(using: .png, properties: [:])
  }
}

private enum Palette {
  static var accent = NSColor.systemBlue
  static var light = false
  static var surface: NSColor { light ? .white : NSColor(white: 0.135, alpha: 1) }
  static var foreground: NSColor {
    light ? NSColor(white: 0.16, alpha: 1) : NSColor(white: 0.93, alpha: 1)
  }
  static var separator: NSColor { foreground.withAlphaComponent(0.16) }
  static var active: NSColor {
    accent.blended(withFraction: light ? 0.23 : 0.18, of: light ? .black : .white) ?? accent
  }
}
private let blue = NSColor(srgbRed: 0.16, green: 0.42, blue: 0.98, alpha: 1)
private let inks: [NSColor] = [
  NSColor(srgbRed: 1, green: 0.25, blue: 0.24, alpha: 1), .systemOrange, .systemYellow,
  .systemGreen, blue, .white, .black,
]

// Draw inside the selection so a maximized window keeps all four edges visible.
private func drawSelectionBorder(_ rect: CGRect) {
  Palette.accent.setStroke()
  let outline = NSBezierPath(rect: rect.insetBy(dx: 0.75, dy: 0.75))
  outline.lineWidth = 1.5
  outline.stroke()
}

private final class Overlay: NSView {
  let image: NSBitmapImageRep
  let targets: [CGRect]
  var selection = CGRect.zero { didSet { if selection != oldValue { needsDisplay = true } } }
  var anchor: CGPoint?
  var dragging = false
  var locked = false
  init(image: NSBitmapImageRep, size: CGSize, targets: [CGRect]) {
    self.image = image
    self.targets = targets
    super.init(frame: CGRect(origin: .zero, size: size))
    addTrackingArea(
      NSTrackingArea(
        rect: .zero, options: [.activeAlways, .inVisibleRect, .mouseMoved, .mouseEnteredAndExited],
        owner: self, userInfo: nil))
  }
  required init?(coder: NSCoder) { nil }
  override var acceptsFirstResponder: Bool { true }
  override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
  override func resetCursorRects() { if !locked { addCursorRect(bounds, cursor: .crosshair) } }
  override func draw(_ dirtyRect: NSRect) {
    image.draw(in: bounds)
    let mask = NSBezierPath(rect: bounds)
    if !selection.isEmpty { mask.appendRect(selection) }
    mask.windingRule = .evenOdd
    NSColor.black.withAlphaComponent(0.42).setFill()
    mask.fill()
    guard !selection.isEmpty else { return }
    if !locked {
      drawSelectionBorder(selection)
      let dimensions =
        "\(Int(round(selection.width*CGFloat(image.pixelsWide)/bounds.width))) × \(Int(round(selection.height*CGFloat(image.pixelsHigh)/bounds.height)))"
        as NSString
      let attributes: [NSAttributedString.Key: Any] = [
        .font: NSFont.monospacedDigitSystemFont(ofSize: 11, weight: .medium),
        .foregroundColor: NSColor.white,
      ]
      let size = dimensions.size(withAttributes: attributes)
      let x = min(selection.minX, bounds.width - size.width - 16)
      let tag = NSRect(
        x: x, y: selection.maxY + 30 < bounds.maxY ? selection.maxY + 6 : selection.maxY - 28,
        width: size.width + 14, height: 22)
      NSColor.black.withAlphaComponent(0.78).setFill()
      NSBezierPath(roundedRect: tag, xRadius: 5, yRadius: 5).fill()
      dimensions.draw(at: CGPoint(x: x + 7, y: tag.minY + 4), withAttributes: attributes)
    }
  }
  func hover(_ p: CGPoint) {
    guard !locked, anchor == nil else { return }
    selection = bounds.contains(p) ? targets.first(where: { $0.contains(p) }) ?? bounds : .zero
  }
  override func mouseMoved(with e: NSEvent) { hover(convert(e.locationInWindow, from: nil)) }
  override func mouseEntered(with e: NSEvent) { mouseMoved(with: e) }
  override func mouseExited(with e: NSEvent) { if !locked && anchor == nil { selection = .zero } }
  override func mouseDown(with e: NSEvent) {
    guard !locked else { return }
    let p = convert(e.locationInWindow, from: nil)
    hover(p)
    anchor = p
    dragging = false
  }
  override func mouseDragged(with e: NSEvent) {
    guard let a = anchor else { return }
    let b = convert(e.locationInWindow, from: nil)
    if hypot(b.x - a.x, b.y - a.y) > 3 { dragging = true }
    if dragging {
      selection = CGRect(
        x: min(a.x, b.x), y: min(a.y, b.y), width: abs(a.x - b.x), height: abs(a.y - b.y)
      ).integral.intersection(bounds)
    }
  }
  override func mouseUp(with e: NSEvent) {
    guard anchor != nil else { return }
    mouseDragged(with: e)
    anchor = nil
    guard selection.width >= 1, selection.height >= 1 else { return }
    (window as? MarkupPanel)?.select(selection)
  }
  override func rightMouseDown(with e: NSEvent) { (window as? MarkupPanel)?.dismissPanel() }
}

private final class ToolButton: NSButton {
  var selected = false { didSet { needsDisplay = true } }
  var hovered = false { didSet { needsDisplay = true } }
  var swatch: NSColor?
  var thickness: CGFloat?
  let symbol: String
  init(_ icon: String, _ hint: String, _ owner: AnyObject, _ action: Selector) {
    symbol = icon
    super.init(frame: NSRect(x: 0, y: 0, width: 32, height: 32))
    title = ""
    isBordered = false
    target = owner
    self.action = action
    toolTip = hint
    setAccessibilityLabel(hint)
    addTrackingArea(
      NSTrackingArea(
        rect: .zero, options: [.activeAlways, .inVisibleRect, .mouseEnteredAndExited], owner: self,
        userInfo: nil))
  }
  required init?(coder: NSCoder) { nil }
  override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
  override func mouseEntered(with e: NSEvent) { hovered = true }
  override func mouseExited(with e: NSEvent) { hovered = false }
  override func resetCursorRects() { addCursorRect(bounds, cursor: .pointingHand) }
  override func draw(_ dirtyRect: NSRect) {
    let done = symbol == "checkmark"
    if done || selected || hovered || isHighlighted {
      (done
        ? Palette.accent.withAlphaComponent(hovered ? 0.85 : 1)
        : selected
          ? Palette.accent.withAlphaComponent(0.17) : Palette.foreground.withAlphaComponent(0.09))
        .setFill()
      NSBezierPath(roundedRect: bounds.insetBy(dx: 1, dy: 1), xRadius: 8, yRadius: 8).fill()
    }
    let ink = Palette.foreground.withAlphaComponent(isEnabled ? 1 : 0.28)
    if swatch != nil || thickness != nil {
      let r = thickness ?? 8
      let dot = NSBezierPath(ovalIn: bounds.insetBy(dx: 16 - r, dy: 16 - r))
      (swatch ?? ink).setFill()
      dot.fill()
      Palette.separator.setStroke()
      dot.stroke()
      return
    }
    let color = done ? NSColor.white : selected ? Palette.active : ink
    let config = NSImage.SymbolConfiguration(pointSize: 15, weight: done ? .bold : .medium)
      .applying(.init(paletteColors: [color]))
    if let image = NSImage(systemSymbolName: symbol, accessibilityDescription: nil)?
      .withSymbolConfiguration(config)
    {
      image.draw(
        in: NSRect(
          x: round((32 - image.size.width) * 2) / 4, y: round((32 - image.size.height) * 2) / 4,
          width: image.size.width, height: image.size.height), from: .zero, operation: .sourceOver,
        fraction: 1, respectFlipped: true, hints: nil)
    }
  }
}
private final class ToolStrip: NSView {
  var x: CGFloat = 6
  init() {
    super.init(frame: NSRect(x: 0, y: 0, width: 12, height: 44))
    wantsLayer = true
    layer?.backgroundColor = Palette.surface.cgColor
    layer?.cornerRadius = 13
    layer?.cornerCurve = .continuous
    layer?.borderWidth = 0.5
    layer?.borderColor = Palette.separator.cgColor
    layer?.shadowColor = NSColor.black.cgColor
    layer?.shadowOpacity = Palette.light ? 0.22 : 0.42
    layer?.shadowRadius = 9
    layer?.shadowOffset = CGSize(width: 0, height: -3)
  }
  required init?(coder: NSCoder) { nil }
  func add(_ button: ToolButton) {
    button.setFrameOrigin(CGPoint(x: x, y: 6))
    addSubview(button)
    x += 34
    frame.size.width = x + 4
  }
  func divider() {
    let line = NSView(frame: CGRect(x: x + 4, y: 12, width: 1, height: 20))
    line.wantsLayer = true
    line.layer?.backgroundColor = Palette.separator.cgColor
    addSubview(line)
    x += 11
  }
}

private final class MarkupPanel: NSPanel {
  var pasteboard = NSPasteboard.general
  let overlay: Overlay
  let zh: Bool
  let bar = ToolStrip()
  let styles = ToolStrip()
  var canvas: Canvas!
  var tools = [ToolButton]()
  var colors = [ToolButton]()
  var widths = [ToolButton]()
  var inkButton: ToolButton!
  var undoButton: ToolButton!
  var redoButton: ToolButton!
  override var canBecomeKey: Bool { true }
  init(image: NSBitmapImageRep, screen: NSScreen, zh: Bool, targets: [CGRect] = []) {
    self.zh = zh
    overlay = Overlay(image: image, size: screen.frame.size, targets: targets)
    super.init(
      contentRect: screen.frame, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered,
      defer: false)
    isReleasedWhenClosed = false
    level = .screenSaver
    hidesOnDeactivate = false
    collectionBehavior = [.fullScreenAuxiliary, .moveToActiveSpace]
    acceptsMouseMovedEvents = true
    hasShadow = false
    contentView = overlay
    makeFirstResponder(overlay)
    overlay.hover(convertPoint(fromScreen: NSEvent.mouseLocation))
  }
  func select(_ rect: CGRect) {
    guard !overlay.locked, let cg = overlay.image.cgImage else { return }
    let sx = CGFloat(cg.width) / overlay.bounds.width
    let sy = CGFloat(cg.height) / overlay.bounds.height
    let pixels = CGRect(
      x: rect.minX * sx, y: (overlay.bounds.height - rect.maxY) * sy, width: rect.width * sx,
      height: rect.height * sy
    ).integral
    guard let crop = cg.cropping(to: pixels) else { return }
    for other in Capture.shared.panels where other !== self { other.orderOut(nil) }
    if Capture.shared.panels.contains(self) { Capture.shared.panels = [self] }
    overlay.selection = rect
    overlay.locked = true
    invalidateCursorRects(for: overlay)
    let rep = NSBitmapImageRep(cgImage: crop)
    rep.size = rect.size
    canvas = Canvas(rep, size: rect.size)
    canvas.setFrameOrigin(rect.origin)
    overlay.addSubview(canvas)
    overlay.addSubview(bar)
    overlay.addSubview(styles)
    styles.isHidden = true
    for (i, symbol) in ["rectangle", "circle", "arrow.up.right", "pencil"].enumerated() {
      let b = ToolButton(
        symbol, (zh ? ["矩形", "椭圆", "箭头", "画笔"] : ["Rectangle", "Ellipse", "Arrow", "Pen"])[i], self,
        #selector(selectTool(_:)))
      b.tag = i
      tools.append(b)
      bar.add(b)
    }
    inkButton = ToolButton("", zh ? "颜色和粗细" : "Color and width", self, #selector(toggleStyles))
    bar.add(inkButton)
    bar.divider()
    undoButton = ToolButton(
      "arrow.uturn.backward", zh ? "撤销 (⌘Z)" : "Undo (⌘Z)", self, #selector(undoMark))
    redoButton = ToolButton(
      "arrow.uturn.forward", zh ? "重做 (⇧⌘Z)" : "Redo (⇧⌘Z)", self, #selector(redoMark))
    bar.add(undoButton)
    bar.add(redoButton)
    bar.divider()
    bar.add(ToolButton("xmark", zh ? "取消 (Esc)" : "Cancel (Esc)", self, #selector(dismissPanel)))
    bar.add(ToolButton("checkmark", zh ? "复制 (回车)" : "Copy (Return)", self, #selector(copyImage)))
    for (i, w) in [CGFloat(2), 4, 6].enumerated() {
      let b = ToolButton("", zh ? "线宽 \(Int(w))" : "Width \(Int(w))", self, #selector(style(_:)))
      b.tag = i
      b.thickness = w
      styles.add(b)
      widths.append(b)
    }
    styles.divider()
    for (i, c) in inks.enumerated() {
      let b = ToolButton(
        "",
        (zh
          ? ["红", "橙", "黄", "绿", "蓝", "白", "黑"]
          : ["Red", "Orange", "Yellow", "Green", "Blue", "White", "Black"])[i], self,
        #selector(style(_:)))
      b.tag = i
      b.swatch = c
      styles.add(b)
      colors.append(b)
    }
    layoutBar()
    refresh()
    makeKeyAndOrderFront(nil)
    makeFirstResponder(canvas)
  }
  func layoutBar() {
    let area = overlay.bounds.insetBy(dx: 10, dy: 10)
    let r = overlay.selection
    func x(_ strip: ToolStrip) -> CGFloat {
      min(area.maxX - strip.frame.width, max(area.minX, r.maxX - strip.frame.width))
    }
    let below = r.minY - 54
    let above = r.maxY + 10
    let y =
      below >= area.minY ? below : above + 44 <= area.maxY ? above : max(area.minY, r.minY + 10)
    bar.setFrameOrigin(CGPoint(x: x(bar), y: y))
    styles.setFrameOrigin(CGPoint(x: x(styles), y: y - 50 >= area.minY ? y - 50 : y + 50))
  }
  func refresh() {
    for b in tools { b.selected = b.tag == canvas.tool.rawValue }
    for b in widths { b.selected = b.thickness == canvas.width }
    for b in colors { b.selected = b.swatch == canvas.ink }
    inkButton.swatch = canvas.ink
    inkButton.needsDisplay = true
    undoButton.isEnabled = !canvas.strokes.isEmpty
    redoButton.isEnabled = !canvas.redo.isEmpty
    canvas.needsDisplay = true
  }
  @objc func selectTool(_ b: ToolButton) {
    canvas.tool = Tool(rawValue: b.tag) ?? .rectangle
    styles.isHidden = true
    refresh()
  }
  @objc func toggleStyles() { styles.isHidden.toggle() }
  @objc func style(_ b: ToolButton) {
    if let color = b.swatch { canvas.ink = color }
    if let width = b.thickness { canvas.width = width }
    refresh()
  }
  @objc func undoMark() {
    if let stroke = canvas.strokes.popLast() { canvas.redo.append(stroke) }
    refresh()
  }
  @objc func redoMark() {
    if let stroke = canvas.redo.popLast() { canvas.strokes.append(stroke) }
    refresh()
  }
  @objc func dismissPanel() {
    for panel in Capture.shared.panels { panel.orderOut(nil) }
    Capture.shared.panels = []
    orderOut(nil)
  }
  @objc func copyImage() {
    guard let data = canvas?.png() else { return }
    pasteboard.clearContents()
    if pasteboard.setData(data, forType: .png) { dismissPanel() } else { NSSound.beep() }
  }
  override func sendEvent(_ event: NSEvent) {
    if event.type == .keyDown {
      switch Int(event.keyCode) {
      case kVK_Escape:
        dismissPanel()
        return
      case kVK_Return, kVK_ANSI_KeypadEnter:
        copyImage()
        return
      case kVK_ANSI_Z where event.modifierFlags.contains(.command):
        if canvas != nil { event.modifierFlags.contains(.shift) ? redoMark() : undoMark() }
        return
      case kVK_ANSI_C where event.modifierFlags.contains(.command):
        copyImage()
        return
      default: break
      }
    }
    super.sendEvent(event)
  }
}
private let signature: OSType = 0x5368_756e
private final class Capture {
  static let shared = Capture()
  var panels: [MarkupPanel] = []
  var pending = false
  var hotkey: EventHotKeyRef?
  var handler: EventHandlerRef?
  var zh = false
  struct Shortcut: Codable, Equatable {
    let code: Int
    let mods: Int
    let key: String
    var label: String {
      Self.symbols(mods) + key
    }
    static func symbols(_ mods: Int) -> String {
      [(controlKey, "⌃"), (optionKey, "⌥"), (shiftKey, "⇧"), (cmdKey, "⌘")].filter {
        mods & $0.0 != 0
      }.map { $0.1 + " " }.joined()
    }
    static func modifiers(_ flags: NSEvent.ModifierFlags) -> Int {
      var mods = 0
      if flags.contains(.command) { mods |= cmdKey }
      if flags.contains(.control) { mods |= controlKey }
      if flags.contains(.option) { mods |= optionKey }
      if flags.contains(.shift) { mods |= shiftKey }
      return mods
    }
    static let functions = [
      kVK_F1, kVK_F2, kVK_F3, kVK_F4, kVK_F5, kVK_F6, kVK_F7, kVK_F8, kVK_F9, kVK_F10, kVK_F11,
      kVK_F12, kVK_F13, kVK_F14, kVK_F15, kVK_F16, kVK_F17, kVK_F18, kVK_F19, kVK_F20,
    ]
    static func read(_ event: NSEvent) -> Shortcut? {
      let code = Int(event.keyCode)
      let mods = modifiers(event.modifierFlags)
      if let i = functions.firstIndex(of: code) {
        return Shortcut(code: code, mods: mods, key: "F\(i+1)")
      }
      guard mods & (cmdKey | controlKey | optionKey) != 0 else { return nil }
      let names = [
        kVK_Space: "Space", kVK_LeftArrow: "←", kVK_RightArrow: "→", kVK_UpArrow: "↑",
        kVK_DownArrow: "↓", kVK_Return: "↩", kVK_Tab: "⇥", kVK_Delete: "⌫", kVK_ForwardDelete: "⌦",
      ]
      let key = names[code] ?? event.characters(byApplyingModifiers: [])?.uppercased() ?? ""
      guard !key.isEmpty,
        key.unicodeScalars.allSatisfy({
          !CharacterSet.controlCharacters.contains($0) && $0.value < 0xf700
        })
      else { return nil }
      return Shortcut(code: code, mods: mods, key: key)
    }
  }
  var selected: Shortcut?
  var monitor: Any?
  var status: Int32 = 0
  var held = ""
  var defaults = UserDefaults.standard
  let preference = "screenshotShortcut"
  func restore() {
    if Bundle.main.bundleIdentifier == "com.shun.harness",
      defaults.object(forKey: preference) == nil,
      let prior = defaults.persistentDomain(forName: "app.shun.desktop.native")?[preference]
    {
      defaults.set(prior, forKey: preference)
    }
    let saved = defaults.object(forKey: preference)
    let shortcut: Shortcut?
    if let data = saved as? Data {
      shortcut = try? JSONDecoder().decode(Shortcut.self, from: data)
    } else {
      switch (saved as? NSNumber)?.intValue {
      case 0: shortcut = nil
      case 2: shortcut = Shortcut(code: kVK_ANSI_A, mods: cmdKey | controlKey, key: "A")
      case 3: shortcut = Shortcut(code: kVK_ANSI_S, mods: optionKey | shiftKey, key: "S")
      default: shortcut = Shortcut(code: kVK_ANSI_2, mods: cmdKey | shiftKey, key: "2")
      }
    }
    status = register(shortcut) ? 0 : 3
  }
  func stopRecording() {
    if let monitor { NSEvent.removeMonitor(monitor) }
    monitor = nil
    held = ""
    status = 0
  }
  func save(_ shortcut: Shortcut?) {
    stopRecording()
    guard register(shortcut) else {
      status = 3
      return
    }
    if let shortcut {
      defaults.set(try? JSONEncoder().encode(shortcut), forKey: preference)
    } else {
      defaults.set(0, forKey: preference)
    }
  }
  func record() {
    stopRecording()
    status = 1
    monitor = NSEvent.addLocalMonitorForEvents(matching: [
      .keyDown, .flagsChanged, .leftMouseDown, .rightMouseDown, .otherMouseDown,
    ]) { [weak self] event in
      guard let self else { return event }
      if event.type == .flagsChanged {
        self.held = Shortcut.symbols(Shortcut.modifiers(event.modifierFlags))
        return event
      }
      if event.type != .keyDown {
        self.stopRecording()
        return event
      }
      if event.isARepeat { return nil }
      if event.keyCode == kVK_Escape {
        self.stopRecording()
        return nil
      }
      if event.keyCode == kVK_Delete && Shortcut.modifiers(event.modifierFlags) == 0 {
        self.save(nil)
        return nil
      }
      guard let shortcut = Shortcut.read(event) else {
        self.status = 2
        return nil
      }
      self.save(shortcut)
      return nil
    }
  }
  func register(_ shortcut: Shortcut?) -> Bool {
    if selected == shortcut { return true }
    if handler == nil {
      var spec = EventTypeSpec(
        eventClass: OSType(kEventClassKeyboard), eventKind: UInt32(kEventHotKeyPressed))
      let result = InstallEventHandler(
        GetApplicationEventTarget(),
        { _, event, _ in
          var id = EventHotKeyID()
          guard
            GetEventParameter(
              event, EventParamName(kEventParamDirectObject), EventParamType(typeEventHotKeyID),
              nil, MemoryLayout<EventHotKeyID>.size, nil, &id) == noErr, id.signature == signature
          else { return OSStatus(eventNotHandledErr) }
          let capture = Capture.shared
          if capture.monitor != nil {
            capture.stopRecording()
          } else {
            DispatchQueue.main.async { capture.start() }
          }
          return noErr
        }, 1, &spec, nil, &handler)
      if result != noErr { return false }
    }
    var next: EventHotKeyRef?
    if let shortcut {
      guard (0...127).contains(shortcut.code), (0...65535).contains(shortcut.mods),
        RegisterEventHotKey(
          UInt32(shortcut.code), UInt32(shortcut.mods), EventHotKeyID(signature: signature, id: 1),
          GetApplicationEventTarget(), UInt32(kEventHotKeyExclusive), &next) == noErr
      else { return false }
    }
    if let old = hotkey { UnregisterEventHotKey(old) }
    hotkey = next
    selected = shortcut
    return true
  }
  func start() {
    if let panel = panels.first {
      panel.makeKeyAndOrderFront(nil)
      return
    }
    guard !pending else { return }
    pending = true
    let screens = NSScreen.screens
    guard let main = screens.first else {
      pending = false
      return
    }
    let windows =
      (CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID)
      as? [[String: Any]] ?? []).compactMap { info -> CGRect? in
        guard info[kCGWindowLayer as String] as? Int == 0,
          let box = info[kCGWindowBounds as String] as? NSDictionary,
          let r = CGRect(dictionaryRepresentation: box), r.width >= 40, r.height >= 30,
          (info[kCGWindowAlpha as String] as? Double ?? 1) > 0
        else { return nil }
        return CGRect(x: r.minX, y: main.frame.maxY - r.maxY, width: r.width, height: r.height)
      }
    let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    let files = screens.indices.map { dir.appendingPathComponent("display-\($0).png") }
    let process = Process()
    process.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
    process.arguments = ["-x", "-d", "-t", "png"] + files.map(\.path)
    process.terminationHandler = { _ in
      let frames = files.map { try? Data(contentsOf: $0) }
      try? FileManager.default.removeItem(at: dir)
      DispatchQueue.main.async {
        self.pending = false
        guard screens.map(\.frame) == NSScreen.screens.map(\.frame) else { return }
        for (screen, bytes) in zip(screens, frames) {
          guard let bytes, let image = NSBitmapImageRep(data: bytes) else { continue }
          let targets = windows.compactMap { frame -> CGRect? in
            let clip = screen.frame.intersection(frame)
            return clip.isEmpty
              ? nil : clip.offsetBy(dx: -screen.frame.minX, dy: -screen.frame.minY)
          }
          let panel = MarkupPanel(image: image, screen: screen, zh: self.zh, targets: targets)
          self.panels.append(panel)
          panel.orderFrontRegardless()
        }
        let active =
          self.panels.first { $0.frame.contains(NSEvent.mouseLocation) } ?? self.panels.first
        active?.makeKeyAndOrderFront(nil)
        if active == nil { NSSound.beep() }
      }
    }
    do {
      try FileManager.default.createDirectory(
        at: dir, withIntermediateDirectories: false, attributes: [.posixPermissions: 0o700])
      try process.run()
    } catch {
      pending = false
      try? FileManager.default.removeItem(at: dir)
      NSSound.beep()
    }
  }

}

@_cdecl("shun_capture_key")
public func captureKey(
  _ action: Int32, _ chinese: Bool, _ accent: UInt32, _ light: Bool,
  _ buffer: UnsafeMutablePointer<UInt8>, _ capacity: Int
) -> Int32 {
  let capture = Capture.shared
  capture.zh = chinese
  Palette.light = light
  Palette.accent = NSColor(
    srgbRed: CGFloat(accent >> 16 & 255) / 255, green: CGFloat(accent >> 8 & 255) / 255,
    blue: CGFloat(accent & 255) / 255, alpha: 1)
  switch action {
  case 0: capture.restore()
  case 1: capture.record()
  case 2: capture.save(nil)
  case 3: capture.stopRecording()
  default: break
  }
  let label = capture.monitor == nil ? capture.selected?.label ?? "" : capture.held
  let bytes = Array(label.utf8.prefix(capacity - 1))
  for (i, b) in bytes.enumerated() { buffer[i] = b }
  buffer[bytes.count] = 0
  return capture.status
}

#if CAPTURE_TEST
  @main struct ScreenshotTests {
    static func main() {
      _ = NSApplication.shared
      let capture = Capture.shared
      let suite = "shun.capture.test." + UUID().uuidString
      capture.defaults = UserDefaults(suiteName: suite)!
      defer { capture.defaults.removePersistentDomain(forName: suite) }
      func press(_ code: Int, _ flags: NSEvent.ModifierFlags = []) {
        let event = NSEvent.keyEvent(
          with: .keyDown, location: .zero, modifierFlags: flags, timestamp: 0, windowNumber: 0,
          context: nil, characters: "", charactersIgnoringModifiers: "", isARepeat: false,
          keyCode: UInt16(code))!
        NSApp.sendEvent(event)
      }
      capture.record()
      press(kVK_ANSI_K, [.command, .control, .shift])
      precondition(capture.selected?.code == kVK_ANSI_K && capture.selected?.key == "K")
      capture.record()
      press(kVK_ANSI_A)
      precondition(capture.status == 2)
      press(kVK_F17, [.command, .shift])
      let first = Capture.Shortcut(code: kVK_F17, mods: cmdKey | shiftKey, key: "F17")
      precondition(capture.selected == first && capture.monitor == nil)
      capture.record()
      press(kVK_Escape)
      precondition(capture.selected == first && capture.monitor == nil)
      precondition(capture.register(nil))
      capture.restore()
      precondition(capture.selected == first)
      var conflict: EventHotKeyRef?
      let (key, mods) = (kVK_F18, cmdKey | controlKey)
      let result = RegisterEventHotKey(
        UInt32(key), UInt32(mods), EventHotKeyID(signature: 1, id: 7), GetApplicationEventTarget(),
        0, &conflict)
      capture.record()
      press(kVK_F18, [.command, .control])
      precondition(capture.status == 3 && capture.selected == first)
      if result == noErr, let conflict { UnregisterEventHotKey(conflict) }
      capture.record()
      press(kVK_Delete)
      capture.restore()
      precondition(capture.selected == nil && capture.hotkey == nil)
      let image = NSBitmapImageRep(
        bitmapDataPlanes: nil, pixelsWide: 1000, pixelsHigh: 600, bitsPerSample: 8,
        samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB,
        bytesPerRow: 0, bitsPerPixel: 0)!
      image.size = NSSize(width: 500, height: 300)
      let board = NSPasteboard.withUniqueName()
      defer { board.releaseGlobally() }
      let screen = NSScreen.main!
      let rect = CGRect(x: 80, y: 100, width: 500, height: 300)
      let full = NSBitmapImageRep(
        bitmapDataPlanes: nil, pixelsWide: Int(screen.frame.width * 2),
        pixelsHigh: Int(screen.frame.height * 2), bitsPerSample: 8, samplesPerPixel: 4,
        hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0
      )!
      let panel = MarkupPanel(
        image: full, screen: screen, zh: false,
        targets: [rect, CGRect(origin: .zero, size: screen.frame.size)])
      panel.overlay.hover(CGPoint(x: 90, y: 110))
      precondition(panel.overlay.selection == rect)
      func mouse(_ type: NSEvent.EventType, _ x: CGFloat, _ y: CGFloat) -> NSEvent {
        NSEvent.mouseEvent(
          with: type, location: CGPoint(x: x, y: y), modifierFlags: [], timestamp: 0,
          windowNumber: panel.windowNumber, context: nil, eventNumber: 1, clickCount: 1, pressure: 1
        )!
      }
      panel.overlay.mouseDown(with: mouse(.leftMouseDown, 90, 110))
      panel.overlay.mouseDragged(with: mouse(.leftMouseDragged, 250, 240))
      precondition(panel.overlay.selection == CGRect(x: 90, y: 110, width: 160, height: 130))
      panel.overlay.anchor = nil
      panel.overlay.mouseDown(with: mouse(.leftMouseDown, 100, 130))
      panel.overlay.mouseUp(with: mouse(.leftMouseUp, 100, 130))
      precondition(panel.canvas.frame == rect && panel.bar.frame.maxX == rect.maxX)
      panel.pasteboard = board
      board.setString("keep", forType: .string)
      panel.dismissPanel()
      precondition(board.string(forType: .string) == "keep")
      for tool in [Tool.rectangle, .pen, .arrow] {
        let canvas = panel.canvas!
        canvas.strokes.append(
          Stroke(tool: tool, points: [NSPoint(x: 10, y: 10), NSPoint(x: 100, y: 100)]))
        panel.copyImage()
        let result = NSBitmapImageRep(data: board.data(forType: .png)!)!
        precondition(result.pixelsWide == 1000 && result.pixelsHigh == 600)
        precondition(result.colorAt(x: 20, y: 580)!.alphaComponent > 0.5)
        precondition(result.colorAt(x: 500, y: 300)!.alphaComponent == 0)
        panel.undoMark()
        precondition(canvas.strokes.isEmpty)
        panel.redoMark()
        precondition(canvas.strokes.count == 1)
        panel.undoMark()
      }
      panel.overlay.selection = CGRect(x: 0, y: 0, width: 40, height: 40)
      panel.layoutBar()
      precondition(panel.bar.frame.minY > 40 && panel.overlay.bounds.contains(panel.bar.frame))
      print(
        "Snap, drag, toolbar placement, global shortcut, conflict, cancel, tools, undo, Retina PNG clipboard passed"
      )
    }
  }
#endif

private final class ImageActions: NSObject {
  let source: URL
  init(_ path: String) { source = URL(fileURLWithPath: path) }

  @objc func copyImage() {
    guard let image = NSImage(contentsOf: source) else { NSSound.beep(); return }
    NSPasteboard.general.clearContents()
    NSPasteboard.general.writeObjects([image])
  }

  @objc func saveImage() {
    let panel = NSSavePanel()
    let meta = source.deletingLastPathComponent().appendingPathComponent("metadata.json")
    var name = source.lastPathComponent
    if name == "content", let data = try? Data(contentsOf: meta),
       let record = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
       let original = record["name"] as? String {
      name = (original as NSString).lastPathComponent
    }
    panel.nameFieldStringValue = name
    panel.begin { result in
      guard result == .OK, let url = panel.url, url != self.source else { return }
      do { try Data(contentsOf: self.source).write(to: url, options: .atomic) }
      catch { NSApp.presentError(error) }
    }
  }
}

@_cdecl("shun_image_menu")
public func shunImageMenu(_ path: UnsafePointer<CChar>, _ chinese: Int32) {
  let actions = ImageActions(String(cString: path))
  let location = NSEvent.mouseLocation
  DispatchQueue.main.async {
    let menu = NSMenu()
    menu.addItem(withTitle: chinese != 0 ? "复制图片" : "Copy Image",
                 action: #selector(ImageActions.copyImage), keyEquivalent: "").target = actions
    menu.addItem(withTitle: chinese != 0 ? "图片另存为…" : "Save Image As…",
                 action: #selector(ImageActions.saveImage), keyEquivalent: "").target = actions
    withExtendedLifetime(actions) { _ = menu.popUp(positioning: nil, at: location, in: nil) }
  }
}

@_cdecl("shun_invalidate_view")
public func shunInvalidateView(_ raw: UnsafeMutableRawPointer) {
  let view = Unmanaged<NSView>.fromOpaque(raw).takeUnretainedValue()
  // displayIfNeeded can call back into the renderer. Leave the current update first.
  DispatchQueue.main.async { [weak view] in
    guard let view, view.window != nil else { return }
    view.needsDisplay = true
    view.layer?.setNeedsDisplay()
    view.layer?.displayIfNeeded()
  }
}
