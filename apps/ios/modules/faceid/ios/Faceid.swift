import ExactAppModules
import LocalAuthentication
import struct ExactModules.CallContext

final class FaceidModule: ExactModule {
  func unlockWithFace(context: CallContext, args: LocalFaceid_UnlockWithFaceArgs) async throws -> Bool {
    await ask(.deviceOwnerAuthenticationWithBiometrics, args.reason)
  }

  // Face ID or the iPhone's passcode, to reset a forgotten PIN.
  func confirmOwner(context: CallContext, args: LocalFaceid_ConfirmOwnerArgs) async throws -> Bool {
    await ask(.deviceOwnerAuthentication, args.reason)
  }

  // Every way the prompt can end without a match is a plain "no".
  private func ask(_ policy: LAPolicy, _ reason: String) async -> Bool {
    let prompt = LAContext()
    defer { prompt.invalidate() }
    return (try? await prompt.evaluatePolicy(policy, localizedReason: reason)) ?? false
  }
}
