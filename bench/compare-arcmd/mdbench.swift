// mdbench: black-box benchmark of a macOS Markdown app (rmdv, ArcMD, ...).
//
// Treats the app as a black box so two apps built on different stacks are
// measured the same way:
//   startup   time from launch request to first on-screen window, and to the
//             last window update before 1 s of quiet ("settled", an upper bound
//             limited by capture start-up)
//   memory    physical footprint (same figure as Activity Monitor's "Memory")
//             after settling and after the scroll test
//   scroll    synthetic trackpad scroll at 120 events/s; frames that actually
//             reached the window server, counted with ScreenCaptureKit
//   typing    synthetic keystrokes; latency from posting the key to the first
//             window update after it (resolution: one display refresh)
//
// Build:  swiftc -O -parse-as-library -swift-version 5 mdbench.swift -o mdbench
// Needs Screen Recording and Accessibility permission for the terminal app.
//
// Usage:
//   mdbench run --app /Applications/rmdv.app --file doc.md --label rmdv \
//               [--env K=V]... [--scroll-secs 4] [--type 0] [--out results.jsonl]
//   mdbench check        (permission check only)

import AppKit
import ApplicationServices
import CoreMedia
import Foundation
import ScreenCaptureKit

// MARK: - time

var timebase: mach_timebase_info_data_t = {
    var tb = mach_timebase_info_data_t()
    mach_timebase_info(&tb)
    return tb
}()

func ticksToNs(_ t: UInt64) -> UInt64 { t / UInt64(timebase.denom) * UInt64(timebase.numer) + (t % UInt64(timebase.denom)) * UInt64(timebase.numer) / UInt64(timebase.denom) }
func nowNs() -> UInt64 { ticksToNs(mach_absolute_time()) }
func ms(_ ns: UInt64) -> Double { Double(ns) / 1_000_000 }
func sleepMs(_ m: Double) { usleep(useconds_t(max(0, m) * 1000)) }
func sleepUntil(_ ns: UInt64) {
    let n = nowNs()
    if ns > n { usleep(useconds_t((ns - n) / 1000)) }
}

func log(_ s: String) { FileHandle.standardError.write((s + "\n").data(using: .utf8)!) }

// MARK: - stats

func percentile(_ xs: [Double], _ p: Double) -> Double? {
    guard !xs.isEmpty else { return nil }
    let s = xs.sorted()
    let i = min(s.count - 1, max(0, Int((p / 100 * Double(s.count - 1)).rounded())))
    return s[i]
}

func r2(_ x: Double?) -> Any { x.map { ($0 * 100).rounded() / 100 } ?? NSNull() }

// MARK: - process info

struct Usage { let footprint: UInt64; let cpuNs: UInt64 }

func usage(_ pid: pid_t) -> Usage? {
    var info = rusage_info_v4()
    let rc = withUnsafeMutablePointer(to: &info) { p in
        p.withMemoryRebound(to: rusage_info_t?.self, capacity: 1) { proc_pid_rusage(pid, RUSAGE_INFO_V4, $0) }
    }
    guard rc == 0 else { return nil }
    // ri_user_time / ri_system_time are mach ticks on Apple silicon (ns on
    // Intel, where the timebase is 1/1), so converting is right on both.
    return Usage(footprint: info.ri_phys_footprint, cpuNs: ticksToNs(info.ri_user_time + info.ri_system_time))
}

func alive(_ pid: pid_t) -> Bool { kill(pid, 0) == 0 }

// MARK: - windows

struct Win { let id: CGWindowID; let bounds: CGRect }

func findWindow(pid: pid_t) -> Win? {
    guard let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] else { return nil }
    var best: Win?
    for w in list {
        guard (w[kCGWindowOwnerPID as String] as? NSNumber)?.int32Value == pid,
              (w[kCGWindowLayer as String] as? NSNumber)?.intValue == 0,
              ((w[kCGWindowAlpha as String] as? NSNumber)?.doubleValue ?? 1) > 0,
              let bd = w[kCGWindowBounds as String] as? NSDictionary,
              let r = CGRect(dictionaryRepresentation: bd),
              r.width >= 200, r.height >= 150,
              let id = (w[kCGWindowNumber as String] as? NSNumber)?.uint32Value else { continue }
        if best == nil || r.width * r.height > best!.bounds.width * best!.bounds.height {
            best = Win(id: id, bounds: r)
        }
    }
    return best
}

func resizeWindow(pid: pid_t, to size: CGSize, at origin: CGPoint) -> Bool {
    let axApp = AXUIElementCreateApplication(pid)
    var val: CFTypeRef?
    guard AXUIElementCopyAttributeValue(axApp, kAXWindowsAttribute as CFString, &val) == .success,
          let wins = val as? [AXUIElement], let win = wins.first else { return false }
    var p = origin, s = size
    let pv = AXValueCreate(.cgPoint, &p)!, sv = AXValueCreate(.cgSize, &s)!
    let a = AXUIElementSetAttributeValue(win, kAXPositionAttribute as CFString, pv)
    let b = AXUIElementSetAttributeValue(win, kAXSizeAttribute as CFString, sv)
    return a == .success && b == .success
}

// MARK: - frame recorder (ScreenCaptureKit)

final class Recorder: NSObject, SCStreamOutput {
    private let lock = NSLock()
    private var frames: [UInt64] = [] // ns, display time of each frame with new content

    func stream(_ stream: SCStream, didOutputSampleBuffer sb: CMSampleBuffer, of type: SCStreamOutputType) {
        guard type == .screen,
              let arr = CMSampleBufferGetSampleAttachmentsArray(sb, createIfNecessary: false) as? [[SCStreamFrameInfo: Any]],
              let att = arr.first,
              let raw = att[.status] as? Int, SCFrameStatus(rawValue: raw) == .complete else { return }
        let t = (att[.displayTime] as? NSNumber).map { ticksToNs($0.uint64Value) } ?? nowNs()
        lock.lock(); frames.append(t); lock.unlock()
    }

    func between(_ a: UInt64, _ b: UInt64) -> [UInt64] {
        lock.lock(); defer { lock.unlock() }
        return frames.filter { $0 > a && $0 <= b }
    }

    var last: UInt64? { lock.lock(); defer { lock.unlock() }; return frames.last }
    var count: Int { lock.lock(); defer { lock.unlock() }; return frames.count }
}

func startCapture(windowID: CGWindowID, fps: Int, recorder: Recorder) async throws -> SCStream {
    var scWin: SCWindow?
    for _ in 0..<40 {
        let content = try await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: true)
        scWin = content.windows.first { $0.windowID == windowID }
        if scWin != nil { break }
        sleepMs(25)
    }
    guard let w = scWin else { throw Err("window \(windowID) not visible to ScreenCaptureKit") }
    let filter = SCContentFilter(desktopIndependentWindow: w)
    let cfg = SCStreamConfiguration()
    // Small output: change detection is driven by window-server updates, not
    // by pixels, so a small buffer keeps capture cost low for both apps.
    cfg.width = 320
    cfg.height = 200
    cfg.minimumFrameInterval = CMTime(value: 1, timescale: CMTimeScale(fps))
    cfg.queueDepth = 8
    cfg.showsCursor = false
    let stream = SCStream(filter: filter, configuration: cfg, delegate: nil)
    try stream.addStreamOutput(recorder, type: .screen, sampleHandlerQueue: DispatchQueue(label: "mdbench.frames", qos: .userInteractive))
    try await stream.startCapture()
    return stream
}

// MARK: - synthetic input

let eventSource = CGEventSource(stateID: .hidSystemState)

func postScroll(_ dy: Int32, at p: CGPoint) {
    guard let e = CGEvent(scrollWheelEvent2Source: eventSource, units: .pixel, wheelCount: 1, wheel1: dy, wheel2: 0, wheel3: 0) else { return }
    e.setIntegerValueField(.scrollWheelEventIsContinuous, value: 1)
    e.location = p
    e.post(tap: .cghidEventTap)
}

func postKey(_ code: CGKeyCode) {
    CGEvent(keyboardEventSource: eventSource, virtualKey: code, keyDown: true)?.post(tap: .cghidEventTap)
    CGEvent(keyboardEventSource: eventSource, virtualKey: code, keyDown: false)?.post(tap: .cghidEventTap)
}

func moveMouse(_ p: CGPoint) {
    CGWarpMouseCursorPosition(p)
    CGEvent(mouseEventSource: eventSource, mouseType: .mouseMoved, mouseCursorPosition: p, mouseButton: .left)?.post(tap: .cghidEventTap)
}

// MARK: - args

struct Err: Error, CustomStringConvertible { let description: String; init(_ s: String) { description = s } }

struct Args {
    var app = "", file = "", label = "", out: String?
    var env: [String: String] = [:]
    var scrollSecs = 4.0
    var typeCount = 0
    var width = 1280.0, height = 800.0

    init(_ a: [String]) throws {
        var i = 0
        func next() throws -> String {
            i += 1
            guard i < a.count else { throw Err("missing value for \(a[i - 1])") }
            return a[i]
        }
        while i < a.count {
            switch a[i] {
            case "--app": app = try next()
            case "--file": file = try next()
            case "--label": label = try next()
            case "--out": out = try next()
            case "--env":
                let kv = try next()
                guard let eq = kv.firstIndex(of: "=") else { throw Err("--env needs K=V") }
                env[String(kv[..<eq])] = String(kv[kv.index(after: eq)...])
            case "--scroll-secs": scrollSecs = Double(try next()) ?? 4
            case "--type": typeCount = Int(try next()) ?? 0
            case "--size":
                let s = try next().split(separator: "x").compactMap { Double($0) }
                if s.count == 2 { width = s[0]; height = s[1] }
            default: throw Err("unknown argument \(a[i])")
            }
            i += 1
        }
        guard !app.isEmpty, !file.isEmpty else { throw Err("--app and --file are required") }
        if label.isEmpty { label = URL(fileURLWithPath: app).deletingPathExtension().lastPathComponent }
    }
}

// MARK: - permissions

func checkPermissions(prompt: Bool) -> Bool {
    var ok = true
    if !CGPreflightScreenCaptureAccess() {
        if prompt { CGRequestScreenCaptureAccess() }
        log("✗ Screen Recording permission missing for this terminal (System Settings › Privacy & Security › Screen & System Audio Recording). Restart the terminal after granting.")
        ok = false
    }
    let opts = [kAXTrustedCheckOptionPrompt.takeUnretainedValue() as String: prompt] as CFDictionary
    if !AXIsProcessTrustedWithOptions(opts) {
        log("✗ Accessibility permission missing for this terminal (System Settings › Privacy & Security › Accessibility).")
        ok = false
    }
    if ok { log("✓ permissions OK") }
    return ok
}

// MARK: - run

func refreshRate() -> Int {
    max(60, NSScreen.screens.map { $0.maximumFramesPerSecond }.max() ?? 60)
}

func run(_ args: Args) async throws -> [String: Any] {
    guard checkPermissions(prompt: true) else { throw Err("permissions") }
    let appURL = URL(fileURLWithPath: args.app)
    let fileURL = URL(fileURLWithPath: args.file)
    guard let bundleID = Bundle(url: appURL)?.bundleIdentifier else { throw Err("not an app bundle: \(args.app)") }
    if !NSRunningApplication.runningApplications(withBundleIdentifier: bundleID).isEmpty {
        throw Err("\(bundleID) is already running; quit it first so every run is a fresh launch")
    }
    let fps = refreshRate()
    let period = 1_000_000_000 / UInt64(fps)
    var result: [String: Any] = [
        "label": args.label, "app": args.app, "file": fileURL.lastPathComponent,
        "file_bytes": (try? FileManager.default.attributesOfItem(atPath: args.file)[.size] as? NSNumber)?.intValue ?? 0,
        "refresh_hz": fps, "when": ISO8601DateFormatter().string(from: Date()),
    ]

    // ---- startup
    let cfg = NSWorkspace.OpenConfiguration()
    cfg.activates = true
    cfg.createsNewApplicationInstance = true
    cfg.addsToRecentItems = false
    cfg.environment = ProcessInfo.processInfo.environment.merging(args.env) { $1 }
    let t0 = nowNs()
    let running = try await NSWorkspace.shared.open([fileURL], withApplicationAt: appURL, configuration: cfg)
    let pid = running.processIdentifier
    var win: Win?
    let deadline = t0 + 30_000_000_000
    while win == nil && nowNs() < deadline {
        win = findWindow(pid: pid)
        if win == nil { usleep(1000) }
    }
    guard let firstWin = win else {
        running.forceTerminate()
        throw Err("no window within 30 s")
    }
    let tWindow = nowNs()
    result["startup_window_ms"] = r2(ms(tWindow - t0))

    let rec = Recorder()
    let stream = try await startCapture(windowID: firstWin.id, fps: fps, recorder: rec)
    let tStream = nowNs()
    result["capture_ready_ms"] = r2(ms(tStream - t0))
    // settled: last window update before 1 s with none (cap 20 s)
    while nowNs() < t0 + 20_000_000_000 {
        sleepMs(50)
        let lastChange = max(rec.last ?? tStream, tStream)
        if nowNs() > lastChange + 1_000_000_000 { break }
    }
    result["startup_settled_ms"] = r2(ms(max(rec.last ?? tStream, tStream) - t0))
    if let u = usage(pid) { result["startup_cpu_ms"] = r2(ms(u.cpuNs)) }
    sleepMs(1500)
    if let u = usage(pid) { result["mem_idle_mb"] = r2(Double(u.footprint) / 1_048_576) }

    // ---- normalise window size for the input tests
    running.activate(options: [.activateIgnoringOtherApps])
    sleepMs(300)
    result["resized"] = resizeWindow(pid: pid, to: CGSize(width: args.width, height: args.height), at: CGPoint(x: 40, y: 60))
    sleepMs(1000)
    let bounds = findWindow(pid: pid)?.bounds ?? firstWin.bounds
    result["window"] = "\(Int(bounds.width))x\(Int(bounds.height))"
    let center = CGPoint(x: bounds.midX + bounds.width * 0.1, y: bounds.midY)

    // ---- scroll
    if args.scrollSecs > 0 {
        moveMouse(center)
        sleepMs(300)
        let step: Int32 = 20 // px per event, 120 events/s = 2400 px/s
        let gap: UInt64 = 1_000_000_000 / 120
        // find the direction that moves the document from where it opened
        var dir: Int32 = -1
        let p0 = nowNs()
        for k in 0..<15 { sleepUntil(p0 + UInt64(k) * gap); postScroll(dir * step, at: center) }
        sleepMs(400)
        if rec.between(p0, nowNs()).count < 3 { dir = 1 }
        sleepMs(500)
        let before = usage(pid)
        let s0 = nowNs()
        let total = UInt64(args.scrollSecs * 120)
        for k in 0..<total {
            // 0.75 s one way, 0.75 s back, so short documents never hit the end
            let leg = (k / 90) % 2 == 0 ? dir : -dir
            sleepUntil(s0 + k * gap)
            postScroll(leg * step, at: center)
        }
        let s1 = nowNs()
        let after = usage(pid)
        let fr = rec.between(s0 + 100_000_000, s1)
        let secs = Double(s1 - s0 - 100_000_000) / 1e9
        var gaps: [Double] = []
        for i in 1..<max(1, fr.count) { gaps.append(ms(fr[i] - fr[i - 1])) }
        let pms = ms(period)
        result["scroll_fps"] = r2(Double(fr.count) / secs)
        result["scroll_frame_ms_p50"] = r2(percentile(gaps, 50))
        result["scroll_frame_ms_p95"] = r2(percentile(gaps, 95))
        result["scroll_frame_ms_p99"] = r2(percentile(gaps, 99))
        result["scroll_frame_ms_max"] = r2(gaps.max())
        // a gap of 2.5+ refreshes means at least two refreshes showed nothing new
        result["scroll_hitches"] = gaps.filter { $0 > pms * 2.5 }.count
        if let b = before, let a = after {
            result["scroll_cpu_pct"] = r2(Double(a.cpuNs - b.cpuNs) / Double(s1 - s0) * 100)
        }
        if fr.count < 10 { result["scroll_warning"] = "almost no frames: the document did not scroll" }
        sleepMs(1000)
        if let u = usage(pid) { result["mem_after_scroll_mb"] = r2(Double(u.footprint) / 1_048_576) }
    }

    // ---- typing
    if args.typeCount > 0 {
        log("\n▶ \(args.label): put the caret inside a paragraph in the middle of the document (enter edit mode if the app needs it),")
        log("  then come back here and press Enter. Don't touch the mouse or keyboard until it finishes.")
        _ = readLine()
        running.activate(options: [.activateIgnoringOtherApps])
        sleepMs(800)
        func measure(_ code: CGKeyCode) -> [Double] {
            var lat: [Double] = []
            var times: [UInt64] = []
            for _ in 0..<args.typeCount {
                sleepMs(Double.random(in: 60...140))
                times.append(nowNs())
                postKey(code)
            }
            sleepMs(300)
            let end = nowNs()
            for (i, t) in times.enumerated() {
                let limit = i + 1 < times.count ? times[i + 1] : end
                if let f = rec.between(t, limit).first { lat.append(ms(f - t)) }
            }
            return lat
        }
        let before = usage(pid)
        let typed = measure(7) // "x"
        sleepMs(500)
        let erased = measure(51) // backspace
        let after = usage(pid)
        result["type_latency_ms_p50"] = r2(percentile(typed, 50))
        result["type_latency_ms_p95"] = r2(percentile(typed, 95))
        result["type_missed"] = args.typeCount - typed.count
        result["backspace_latency_ms_p50"] = r2(percentile(erased, 50))
        result["backspace_latency_ms_p95"] = r2(percentile(erased, 95))
        result["backspace_missed"] = args.typeCount - erased.count
        if let b = before, let a = after {
            result["type_cpu_ms_per_key"] = r2(ms(a.cpuNs - b.cpuNs) / Double(2 * args.typeCount))
        }
        if let u = usage(pid) { result["mem_after_typing_mb"] = r2(Double(u.footprint) / 1_048_576) }
    }

    // ---- quit
    try? await stream.stopCapture()
    running.terminate()
    let q = nowNs()
    while alive(pid) && nowNs() < q + 5_000_000_000 { sleepMs(50) }
    if alive(pid) {
        log("  app did not quit in 5 s (unsaved-changes prompt?); force-quitting")
        running.forceTerminate()
        sleepMs(500)
    }
    return result
}

@main
struct MDBench {
    static func main() async {
        _ = NSApplication.shared
        let argv = Array(CommandLine.arguments.dropFirst())
        do {
            switch argv.first {
            case "check":
                exit(checkPermissions(prompt: true) ? 0 : 1)
            case "run":
                let args = try Args(Array(argv.dropFirst()))
                let res = try await run(args)
                let data = try JSONSerialization.data(withJSONObject: res, options: [.sortedKeys])
                let line = String(data: data, encoding: .utf8)!
                print(line)
                if let out = args.out {
                    let h = FileHandle(forWritingAtPath: out) ?? {
                        FileManager.default.createFile(atPath: out, contents: nil)
                        return FileHandle(forWritingAtPath: out)!
                    }()
                    h.seekToEndOfFile()
                    h.write((line + "\n").data(using: .utf8)!)
                    h.closeFile()
                }
            default:
                log("usage: mdbench check | mdbench run --app X.app --file doc.md [--label L] [--env K=V] [--scroll-secs 4] [--type 0] [--size 1280x800] [--out f.jsonl]")
                exit(2)
            }
        } catch {
            log("error: \(error)")
            exit(1)
        }
    }
}
