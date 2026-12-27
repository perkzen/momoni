import ExactAppModules
import UIKit

final class GlassModule: ExactModule {
  override class var views: [String: ExactNativeFactory] {
    [CardGlass.tag: CardGlass.factory { _, events in CardGlass(events: events) }]
  }
}

private final class CardGlass: LocalGlass_CardGlass {
  private let pane = Pane()

  override var view: ExactNativeView { pane }

  override func update(_ props: Props) throws {
    pane.show(
      Look(
        picture: props.picture, light: props.light, raised: props.raised,
        round: CGFloat(props.round)))
  }
}

private struct Look: Equatable {
  var picture = ""
  var light = false
  var raised = false
  var round: CGFloat = 0
}

/// The same steps as `glass` in the Mac app's `backdrop.rs`. The pattern never
/// moves, so this needs no live blur: it shows its part of the blurred picture,
/// which makes it look the same at every size.
private final class Pane: UIView {
  // How far the edge bends what is behind it, and how wide it is.
  private static let bend: CGFloat = 16
  private static let edge: CGFloat = 9
  private static let count = 6

  private let rings = (0...count).map { _ in CALayer() }
  private let tint = CAGradientLayer()
  private let shine = CAGradientLayer()
  private var look = Look()
  private var scrolls: [NSKeyValueObservation] = []

  init() {
    super.init(frame: .zero)
    isUserInteractionEnabled = false
    for ring in rings {
      ring.masksToBounds = true
      layer.addSublayer(ring)
    }
    tint.borderWidth = 1
    layer.addSublayer(tint)
    shine.startPoint = CGPoint(x: 0, y: 0.5)
    shine.endPoint = CGPoint(x: 1, y: 0.5)
    layer.addSublayer(shine)
  }

  @available(*, unavailable)
  required init?(coder: NSCoder) { nil }

  func show(_ new: Look) {
    guard new != look else { return }
    let old = look
    look = new
    let picture = Picture.named(new.picture)
    still {
      layer.cornerRadius = new.round
      layer.backgroundColor = picture == nil ? new.plain : nil
      for part in [tint, shine] { part.isHidden = picture == nil }
      let (top, bottom, edge, light) = new.whites
      tint.colors = [white(top), white(bottom)]
      tint.borderColor = white(edge)
      tint.cornerRadius = new.round
      shine.colors = [white(0), white(light), white(0)]
      for ring in rings { ring.contents = picture }
    }
    if picture != nil, !old.picture.isEmpty, old.light == new.light {
      // Along with the pattern behind the page.
      let fade = CATransition()
      fade.duration = 0.26
      for ring in rings { ring.add(fade, forKey: "fade") }
    }
    setNeedsLayout()
  }

  override func didMoveToWindow() {
    super.didMoveToWindow()
    scrolls = []
    guard window != nil else { return }
    var above = superview
    while let view = above {
      if let scroll = view as? UIScrollView {
        scrolls.append(
          scroll.observe(\.contentOffset) { [weak self] _, _ in
            MainActor.assumeIsolated { self?.place() }
          })
        // Something above this one may have grown.
        scrolls.append(
          scroll.observe(\.contentSize) { [weak self] _, _ in
            MainActor.assumeIsolated { self?.setNeedsLayout() }
          })
      }
      above = view.superview
    }
    setNeedsLayout()
  }

  override func layoutSubviews() {
    super.layoutSubviews()
    still {
      tint.frame = bounds
      let width = max(0, bounds.width - 2 * look.round)
      shine.frame = CGRect(x: look.round, y: 0, width: width, height: 1)
      for (i, ring) in rings.enumerated() {
        let inset = Self.edge * CGFloat(i) / CGFloat(Self.count)
        let part = bounds.insetBy(dx: inset, dy: inset)
        ring.isHidden = part.isNull || part.isEmpty
        if !ring.isHidden { ring.frame = part }
        ring.cornerRadius = max(0, look.round - inset)
      }
    }
    place()
  }

  /// Show the part of the picture that is behind this.
  private func place() {
    guard let window, !bounds.isEmpty, rings[0].contents != nil else { return }
    let screen = window.bounds.size
    let at = resting(in: window)
    guard at.y < screen.height, at.y + bounds.height > 0 else { return }
    still {
      for (i, ring) in rings.enumerated() where !ring.isHidden {
        // Bent most at the rim and not at all inside.
        let rest = 1 - CGFloat(i) / CGFloat(Self.count)
        let zoom = { (length: CGFloat) in 1 + 2 * Self.bend * rest * rest / max(length, 80) }
        let (x, y) = (zoom(bounds.width), zoom(bounds.height))
        ring.contentsRect = CGRect(
          x: (at.x + bounds.midX + (ring.frame.minX - bounds.midX) / x) / screen.width,
          y: (at.y + bounds.midY + (ring.frame.minY - bounds.midY) / y) / screen.height,
          width: ring.bounds.width / x / screen.width,
          height: ring.bounds.height / y / screen.height)
      }
    }
  }

  /// Where this lies once every page stands still, so that a page brings its
  /// glass along while it slides.
  private func resting(in window: UIWindow) -> CGPoint {
    var at = CGPoint.zero
    var part: CALayer = layer
    while part !== window.layer, let above = part.superlayer {
      at.x += part.position.x - part.anchorPoint.x * part.bounds.width - above.bounds.minX
      at.y += part.position.y - part.anchorPoint.y * part.bounds.height - above.bounds.minY
      part = above
    }
    // A page may wait beside the screen.
    let width = window.bounds.width
    at.x -= (at.x / width).rounded(.down) * width
    return at
  }
}

extension Look {
  /// Until the picture is there, what the Mac shows then.
  fileprivate var plain: CGColor {
    let (light, dark) = raised ? (0xffffff, 0x202125) : (0xf6f7f9, 0x222327)
    let color = self.light ? light : dark
    let part = { (shift: Int) in CGFloat(color >> shift & 0xff) / 255 }
    return UIColor(red: part(16), green: part(8), blue: part(0), alpha: 1).cgColor
  }

  /// The tint at the top and at the bottom, the edge, and the light on it.
  fileprivate var whites: (CGFloat, CGFloat, CGFloat, CGFloat) {
    switch (light, raised) {
    case (true, false): (0.62, 0.5, 0.7, 1)
    case (true, true): (0.78, 0.68, 0.9, 1)
    case (false, false): (0.085, 0.05, 0.07, 0.26)
    case (false, true): (0.15, 0.115, 0.13, 0.36)
    }
  }
}

/// All glass shares one picture.
@MainActor private enum Picture {
  private static var last: (file: String, image: CGImage)?

  static func named(_ file: String) -> CGImage? {
    guard let name = file.split(separator: "/").last else { return nil }
    if let last, last.file == file { return last.image }
    let caches = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask)[0]
    let path = caches.appendingPathComponent("cache/patterns/\(name)").path
    guard let image = UIImage(contentsOfFile: path)?.preparingForDisplay()?.cgImage else {
      return nil
    }
    last = (file, image)
    return image
  }
}

@MainActor private func white(_ alpha: CGFloat) -> CGColor {
  UIColor(white: 1, alpha: alpha).cgColor
}

/// Without the animations that layers start by themselves.
@MainActor private func still(_ change: () -> Void) {
  CATransaction.begin()
  CATransaction.setDisableActions(true)
  change()
  CATransaction.commit()
}
