// For the tests in app/src/platform/macos.rs: shows a page in an invisible window far off the screen, which never
// gets the focus. Runs each line of its input as JavaScript, and ends when the input closes or after two minutes.
import AppKit
import WebKit
NSApplication.shared.setActivationPolicy(.accessory)
let size = NSRect(x: 0, y: 0, width: 700, height: 600)
let web = WKWebView(frame: size)
let window = NSWindow(contentRect: size.offsetBy(dx: -9000, dy: -9000), styleMask: .borderless, backing: .buffered, defer: false)
window.alphaValue = 0
window.ignoresMouseEvents = true
window.contentView = web
window.orderBack(nil)
web.loadHTMLString("<!DOCTYPE html><meta charset=utf-8>" + CommandLine.arguments[1], baseURL: nil)
Thread.detachNewThread {
  while let line = readLine() { DispatchQueue.main.async { web.evaluateJavaScript(line) } }
  exit(0)
}
DispatchQueue.main.asyncAfter(deadline: .now() + 120) { exit(0) }
NSApplication.shared.run()
