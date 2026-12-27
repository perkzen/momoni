import ExactAppModules
import UIKit

final class SwitchModule: ExactModule {
  override class var views: [String: ExactNativeFactory] {
    [SystemSwitch.tag: SystemSwitch.factory { _, events in SystemSwitch(events: events) }]
  }
}

private final class SystemSwitch: LocalSwitch_SystemSwitch {
  private let toggle = UISwitch()
  /// The rest of the row, which flips the switch as well.
  private let row = UIControl()

  override init(events: ExactNativeEvents) {
    super.init(events: events)
    let flipped = UIAction { [weak self] _ in
      guard let self else { return }
      try? emitFlip(toggle.isOn)
    }
    let tapped = UIAction { [weak self] _ in
      guard let self else { return }
      toggle.setOn(!toggle.isOn, animated: true)
      try? emitFlip(toggle.isOn)
    }
    toggle.addAction(flipped, for: .valueChanged)
    row.addAction(tapped, for: .touchUpInside)
    row.addSubview(toggle)
    // Its size is up to the system, and not the same on every iOS. Constraints leave
    // out a part of its edge.
    toggle.translatesAutoresizingMaskIntoConstraints = false
    let edge = toggle.alignmentRectInsets.right
    NSLayoutConstraint.activate([
      toggle.trailingAnchor.constraint(equalTo: row.trailingAnchor, constant: -edge),
      toggle.centerYAnchor.constraint(equalTo: row.centerYAnchor),
    ])
  }

  override var view: ExactNativeView { row }

  override func update(_ props: Props) throws {
    toggle.accessibilityLabel = props.label
    if toggle.isOn != props.on { toggle.setOn(props.on, animated: toggle.window != nil) }
  }
}
