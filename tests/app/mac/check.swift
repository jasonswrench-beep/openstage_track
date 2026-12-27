// Checks the built Mac program: its window, its keyboard, playing courses, a scenario, and what is left behind.
// A Mac web view can't be watched from outside as WebView2 can. So this uses the program as VoiceOver does, by the
// accessibility tree and the keyboard, which also shows that both work. Run it with check.sh.
import AppKit
import ApplicationServices

struct Failure: Error, CustomStringConvertible {
  let description: String
}

let arguments = CommandLine.arguments
guard arguments.count == 5 else { fatalError("Run check.sh instead.") }
let (program, simpleCourse, browserCourse, pictures) = (arguments[1], arguments[2], arguments[3], arguments[4])
// How often to play the first course, to look for a fault that comes and goes.
let times = max(1, Int(ProcessInfo.processInfo.environment["TIMES"] ?? "") ?? 1)
setvbuf(stdout, nil, _IOLBF, 0)

// MARK: The accessibility tree

func attribute(_ element: AXUIElement, _ name: String) -> CFTypeRef? {
  var value: CFTypeRef?
  return AXUIElementCopyAttributeValue(element, name as CFString, &value) == .success ? value : nil
}

func text(_ element: AXUIElement, _ name: String) -> String { attribute(element, name) as? String ?? "" }

/// The element and all below it, in reading order.
func all(_ element: AXUIElement, depth: Int = 0) -> [AXUIElement] {
  guard depth < 60 else { return [] }
  let children = attribute(element, kAXChildrenAttribute) as? [AXUIElement] ?? []
  return [element] + children.flatMap { all($0, depth: depth + 1) }
}

/// Everything that the element and those below it say.
func words(_ element: AXUIElement) -> String {
  all(element).flatMap { [text($0, kAXTitleAttribute), text($0, kAXDescriptionAttribute), text($0, kAXValueAttribute)] }
    .filter { !$0.isEmpty }.joined(separator: " ")
}

func waitFor<T>(_ what: String, seconds: Double = 20, _ look: () throws -> T?) throws -> T {
  let end = Date().addingTimeInterval(seconds)
  repeat {
    if let found = try look() { return found }
    RunLoop.current.run(until: Date().addingTimeInterval(0.2))
  } while Date() < end
  throw Failure(description: "Waited \(Int(seconds)) seconds for this: \(what)")
}

func check(_ right: Bool, _ what: String) throws {
  if !right { throw Failure(description: "This is not so: \(what)") }
  print("ok: \(what)")
}

func picture(_ name: String) {
  let capture = Process()
  capture.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
  capture.arguments = ["-x", "\(pictures)/\(name).png"]
  try? capture.run()
  capture.waitUntilExit()
}

/// Prints a small copy of a picture as text, because a log is easier to get at than the files of a run.
func printPicture(_ name: String) {
  let small = FileManager.default.temporaryDirectory.appendingPathComponent("small.jpg")
  let convert = Process()
  convert.executableURL = URL(fileURLWithPath: "/usr/bin/sips")
  convert.arguments = ["-Z", "1000", "-s", "format", "jpeg", "-s", "formatOptions", "40", "\(pictures)/\(name).png", "--out", small.path]
  convert.standardOutput = FileHandle.nullDevice
  convert.standardError = FileHandle.nullDevice
  try? convert.run()
  convert.waitUntilExit()
  if let data = try? Data(contentsOf: small) { print("The picture \(name) as base64: \(data.base64EncodedString())") }
}

/// What a screen reader finds: the kind and id of each element.
func outline(_ element: AXUIElement, depth: Int = 0) -> [String] {
  guard depth < 60 else { return [] }
  let children = attribute(element, kAXChildrenAttribute) as? [AXUIElement] ?? []
  let line = String(repeating: " ", count: depth) + text(element, kAXRoleAttribute) + " " + text(element, "AXDOMIdentifier")
  return [line] + children.flatMap { outline($0, depth: depth + 1) }
}

/// Prints what the program's main thread is busy with.
func explain(_ program: pid_t) {
  let sample = Process()
  let output = Pipe()
  sample.executableURL = URL(fileURLWithPath: "/usr/bin/sample")
  sample.arguments = ["\(program)", "1", "-mayDie"]
  sample.standardOutput = output
  sample.standardError = FileHandle.nullDevice
  try? sample.run()
  let report = String(decoding: output.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self)
  print(report.split(separator: "\n").drop { !$0.hasPrefix("Call graph") }.prefix(90).joined(separator: "\n"))
}

/// The processes that WebKit started to run pages. Each page address has its own.
func pageProcesses() -> [pid_t] {
  let list = Process()
  let output = Pipe()
  list.executableURL = URL(fileURLWithPath: "/usr/bin/pgrep")
  list.arguments = ["-f", "com.apple.WebKit.WebContent"]
  list.standardOutput = output
  try? list.run()
  return String(decoding: output.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self).split(separator: "\n").compactMap { pid_t($0) }
}

// MARK: The program

let keys: [String: CGKeyCode] = [
  "1": 18, "2": 19, "3": 20, "5": 23, "o": 31, "q": 12, "=": 24, "0": 29,
  "Enter": 36, "Tab": 48, "Escape": 53, "Down": 125, "F6": 97,
]

final class Track {
  let process = Process()
  let temporary: URL
  let root: AXUIElement

  init(_ course: String) throws {
    // Its own temporary folder, to see that the unpacked course is deleted from it.
    temporary = FileManager.default.temporaryDirectory.appendingPathComponent("track-check-\(UUID().uuidString)")
    try FileManager.default.createDirectory(at: temporary, withIntermediateDirectories: true)
    process.executableURL = URL(fileURLWithPath: "\(program)/Contents/MacOS/openstage-track")
    process.arguments = [course]
    process.environment = ProcessInfo.processInfo.environment.merging(["TMPDIR": temporary.path + "/"]) { $1 }
    try process.run()
    root = AXUIElementCreateApplication(process.processIdentifier)
    AXUIElementSetMessagingTimeout(root, 5)
  }

  /// Its windows, without the menu bar.
  func windows() -> [AXUIElement] { attribute(root, kAXWindowsAttribute) as? [AXUIElement] ?? [] }

  /// The element with this id in Track's page.
  func find(_ id: String) -> AXUIElement? { windows().flatMap { all($0) }.first { text($0, "AXDOMIdentifier") == id } }

  func get(_ id: String) throws -> AXUIElement { try waitFor("the element \(id)") { find(id) } }

  func says(_ id: String) -> String { find(id).map(words) ?? "" }

  /// The learner data without spaces, because the page lets long names break at their dots.
  func data() -> String { says("data").filter { !$0.isWhitespace } }

  func toFront() {
    NSRunningApplication(processIdentifier: process.processIdentifier)?.activate(options: [.activateAllWindows])
    RunLoop.current.run(until: Date().addingTimeInterval(0.3))
  }

  func press(_ key: String, _ flags: CGEventFlags = []) {
    for down in [true, false] {
      let event = CGEvent(keyboardEventSource: nil, virtualKey: keys[key]!, keyDown: down)!
      event.flags = flags
      event.post(tap: .cghidEventTap)
    }
    RunLoop.current.run(until: Date().addingTimeInterval(0.3))
  }

  func click(_ id: String) throws {
    let result = AXUIElementPerformAction(try get(id), kAXPressAction as CFString)
    if result != .success { throw Failure(description: "\(id) can't be pressed: \(result.rawValue)") }
  }

  /// The ids of the element that has the focus and of all around it.
  func focus() -> [String] {
    var ids: [String] = []
    var element = attribute(root, kAXFocusedUIElementAttribute).map { $0 as! AXUIElement }
    while let current = element {
      ids.append(text(current, "AXDOMIdentifier"))
      element = attribute(current, kAXParentAttribute).map { $0 as! AXUIElement }
    }
    return ids
  }

  func focusIs(in id: String, after what: String) throws {
    _ = try waitFor("\(what) moves the focus to \(id), not \(focus())", seconds: 5) { focus().contains(id) ? true : nil }
    print("ok: \(what) moves the focus to \(id)")
  }

  /// Presses a button of a message box that a course shows. It looks at no other window, because the course's page
  /// answers nothing while it waits for the box.
  func answer(_ message: String, with button: String) throws {
    let box = try waitFor("a message box that says: \(message)") {
      windows().first { window in
        text(window, kAXDescriptionAttribute) == "alert" && find(button: button, in: window) != nil && words(window).contains(message)
      }
    }
    print("ok: a message box says: \(message)")
    AXUIElementPerformAction(find(button: button, in: box)!, kAXPressAction as CFString)
  }

  func find(button: String, in window: AXUIElement) -> AXUIElement? {
    all(window).first { text($0, kAXRoleAttribute) == kAXButtonRole && text($0, kAXTitleAttribute) == button }
  }

  /// Opens the first lesson by keyboard.
  func playByKeyboard() throws {
    _ = try waitFor("a package to open", seconds: 60) { says("pane-tree").contains(".zip") ? true : nil }
    toFront()
    press("1", .maskCommand)
    try focusIs(in: "pane-tree", after: "Command and 1")
    press("Down")
    press("Enter")
  }

  func unpacked() throws -> [String] {
    try FileManager.default.contentsOfDirectory(atPath: temporary.path).filter { $0.hasPrefix("openstage-track-") }
  }

  func quit() throws {
    try check(try unpacked().count == 1, "the course is unpacked in one folder")
    toFront()
    press("q", .maskCommand)
    _ = try waitFor("Command and Q to end the program") { process.isRunning ? nil : true }
    try check(try unpacked().isEmpty, "the unpacked course is deleted when the program ends")
    try check(process.terminationReason == .exit && process.terminationStatus == 0, "the program ends without a crash")
  }
}

// MARK: The checks

func useKeys(_ track: Track) throws {
  try track.playByKeyboard()
  _ = try waitFor("the course to report that it is completed") {
    track.data().contains("cmi.core.lesson_statuscompleted") ? true : nil
  }
  try check(track.says("log").contains("LMSInitialize") && track.says("log").contains("LMSSetValue"), "the course plays and its calls are listed")
  picture("course")

  // The course has the focus now, so these keys arrive through its frame.
  track.press("2", .maskCommand)
  try track.focusIs(in: "pane-course", after: "Command and 2")
  track.press("3", .maskCommand)
  try track.focusIs(in: "pane-data", after: "Command and 3 inside the course")
  track.press("F6")
  try track.focusIs(in: "pane-log", after: "F6")
  track.press("5", .maskCommand)
  try track.focusIs(in: "scenario", after: "Command and 5")
  track.press("Tab")
  try track.focusIs(in: "profiles-summary", after: "Tab")

  let height = {
    var size = CGSize.zero
    if let button = track.find("open-package"), let value = attribute(button, kAXSizeAttribute) {
      AXValueGetValue(value as! AXValue, .cgSize, &size)
    }
    return size.height
  }
  let before = height()
  track.press("=", .maskCommand)
  _ = try waitFor("Command and + to make the text larger", seconds: 5) { height() > before + 1 ? true : nil }
  print("ok: Command and + makes the text larger")
  track.press("0", .maskCommand)

  track.press("o", .maskCommand)
  let panel = { all(track.root).first { text($0, kAXIdentifierAttribute) == "open-panel" || text($0, kAXRoleAttribute) == kAXSheetRole } }
  _ = try waitFor("Command and O to ask for a file") { panel() }
  print("ok: Command and O asks for a file")
  // Another process draws the question, which takes a moment before it hears any keys.
  _ = try waitFor("Escape to close the question") { () -> Bool? in
    if panel() == nil { return true }
    track.press("Escape")
    return nil
  }

}

func simple(_ track: Track) throws {
  try useKeys(track)
  // The scenario bar starts with "First launch and clean exit" and the profile that follows the standard.
  try track.click("run")
  _ = try waitFor("a scenario to pass", seconds: 60) {
    track.says("results-body").contains("Overall") && track.says("results-body").contains("Pass") ? true : nil
  }
  print("ok: a scenario plays by itself and passes")
  picture("scenario-results")

  // Once, a screen reader found an empty page in place of the results. So look more than once.
  for time in 1...(times == 1 ? 10 : 1) {
    track.press("Escape")
    _ = try waitFor("the results to close, time \(time)") { track.find("results-body") == nil && track.find("run") != nil ? true : nil }
    try track.click("show-results")
    _ = try waitFor("the results to open again, time \(time)") { track.says("results-body").contains("Overall") ? true : nil }
  }
  print("ok: the results open again and again")
  track.press("Escape")
}

func browserFeatures(_ track: Track) throws {
  try track.playByKeyboard()
  try track.answer("Close this window?", with: "OK")
  try track.answer("An alert from the course.", with: "OK")
  try track.answer("Resume where you left off?", with: "OK")
  try track.answer("Cancel this one.", with: "Cancel")
  picture("message-box")
  try track.answer("What is your name?", with: "OK")
  let data = try waitFor("the course's own findings") { () -> String? in
    let data = track.data()
    return data.contains("prompt=") ? data : nil
  }
  for feature in ["focus", "frame", "commands-refused", "stayed", "popup-api", "popup-confirm", "popup-closed", "confirm", "cancel", "prompt"] {
    try check(data.contains(";\(feature)=yes"), "in a course, \(feature) is right")
  }
}

guard AXIsProcessTrusted() else {
  print("This needs the Accessibility permission.")
  exit(1)
}

var track: Track?
// For a while only: counts how often the windows of a new program open with nothing for a screen reader to find.
if let seconds = Double(ProcessInfo.processInfo.environment["HUNT"] ?? "") {
  let end = Date().addingTimeInterval(seconds)
  let kinds = ["asked all the time", "asked now and then", "left alone at first"]
  var opened = [0, 0, 0], missed = [0, 0, 0], shortcuts = 0, broken = 0
  let within = { (seconds: Double, id: String, word: String) -> Bool in
    let limit = Date().addingTimeInterval(seconds)
    while Date() < limit { if track!.says(id).contains(word) { return true } }
    return false
  }
  var launches = 0
  while Date() < end {
    let kind = launches % 3
    launches += 1
    track = try Track(simpleCourse)
    let current = track!
    if kind == 2 { RunLoop.current.run(until: Date().addingTimeInterval(2.5)) }
    let limit = Date().addingTimeInterval(20)
    while current.find("show-results") == nil && Date() < limit {
      if kind == 1 { RunLoop.current.run(until: Date().addingTimeInterval(0.2)) }
    }
    guard (try? current.click("show-results")) != nil else {
      broken += 1
      print("BROKEN: no page")
      current.process.terminate()
      current.process.waitUntilExit()
      if broken > 10 { exit(1) }
      continue
    }
    opened[kind] += 1
    if !within(6, "results-body", "Overall") {
      missed[kind] += 1
      print("MISSED \(missed[kind]) of \(opened[kind]), \(kinds[kind]):", current.windows().flatMap { outline($0) }.count, "elements; the focus is in", current.focus())
      current.toFront()
      for time in ["again", "as a new part of the page"] {
        current.press("Escape")
        try? current.click("show-results")
        print("  Opened \(time):", within(6, "results-body", "Overall") ? "it can be read" : "MISSED too")
      }
    }
    current.toFront()
    current.press("Escape")
    try? current.click("show-shortcuts")
    if !within(6, "shortcuts", "Close") {
      shortcuts += 1
      print("SHORTCUTS MISSED \(shortcuts) of \(launches):", current.windows().flatMap { outline($0) }.count, "elements")
    }
    current.process.terminate()
    current.process.waitUntilExit()
  }
  for kind in 0...2 { print("HUNT, \(kinds[kind]): missed \(missed[kind]) of \(opened[kind])") }
  print("HUNT: \(broken) launches broken, shortcuts missed \(shortcuts)")
  exit(0)
}
var failed = false
var courses: [(String, String, (Track) throws -> Void)] = Array(repeating: ("simple", simpleCourse, simple), count: times)
courses.append(("browser-features", browserCourse, browserFeatures))
for (round, (name, course, checks)) in courses.enumerated() {
  if times > 1 { print("Round \(round + 1) of \(courses.count): \(name)") }
  var track: Track?
  do {
    track = try Track(course)
    try checks(track!)
    try track!.quit()
  } catch {
    print("FAILED: \(error)")
    picture("failed-\(name)")
    if let track {
      print(track.process.isRunning ? "The program is running." : "The program ended with \(track.process.terminationStatus).")
      if track.process.isRunning { explain(track.process.processIdentifier) }
      print("The window says:", track.windows().map(words).joined(separator: "\n").prefix(6000))
      print("A screen reader finds:", track.windows().flatMap { outline($0) }.prefix(150).joined(separator: "\n"))
      printPicture("failed-\(name)")
      for page in pageProcesses() {
        print("Process \(page) runs a page:")
        explain(page)
      }
      track.toFront()
      track.press("Escape")
      print("After Escape it finds:", track.windows().flatMap { outline($0) }.prefix(150).joined(separator: "\n"))
      if track.process.isRunning { track.process.terminate() }
    }
    failed = true
  }
}
if failed { exit(1) }
print("The Mac program opens packages, plays them, runs a scenario, keeps courses apart, and cleans up.")
