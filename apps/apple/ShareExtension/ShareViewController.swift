import SwiftUI
#if os(iOS)
import UIKit

/// The Share extension's entry point on iPhone and iPad.
final class ShareViewController: UIViewController {
    override func viewDidLoad() {
        super.viewDidLoad()
        ShareType.register()
        let host = UIHostingController(rootView: ShareView(model: ShareModel(context: extensionContext)))
        addChild(host)
        host.view.frame = view.bounds
        host.view.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        view.addSubview(host.view)
        host.didMove(toParent: self)
    }
}
#else
import AppKit

/// The Share extension's entry point on the Mac: a sheet from the share menu.
final class ShareViewController: NSViewController {
    override func loadView() {
        ShareType.register()
        let host = NSHostingView(rootView: ShareView(model: ShareModel(context: extensionContext)))
        host.frame = NSRect(x: 0, y: 0, width: 420, height: 560)
        view = host
        preferredContentSize = NSSize(width: 420, height: 560)
    }
}
#endif
