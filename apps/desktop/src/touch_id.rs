//! Ask macOS to confirm the owner. Momoni only learns yes or no.
use block2::RcBlock;
use futures_channel::oneshot;
use objc2::{rc::Retained, runtime::Bool};
use objc2_foundation::{NSError, NSString};
use objc2_local_authentication::{LAContext, LAPolicy};
use std::sync::Mutex;

/// An open system prompt. Dropping it closes the prompt.
pub struct Prompt(Retained<LAContext>);

impl Drop for Prompt {
    fn drop(&mut self) {
        unsafe { self.0.invalidate() }
    }
}

/// True when a fingerprint is enrolled and the sensor can be used now.
pub fn available() -> bool {
    unsafe {
        LAContext::new()
            .canEvaluatePolicy_error(LAPolicy::DeviceOwnerAuthenticationWithBiometrics)
            .is_ok()
    }
}

/// `reason` completes the system's sentence "Momoni is trying to …".
pub fn fingerprint(reason: &str) -> (Prompt, oneshot::Receiver<bool>) {
    ask(
        LAPolicy::DeviceOwnerAuthenticationWithBiometrics,
        reason,
        true,
    )
}

/// Touch ID or the password of this Mac account.
pub fn owner(reason: &str) -> (Prompt, oneshot::Receiver<bool>) {
    ask(LAPolicy::DeviceOwnerAuthentication, reason, true)
}

fn ask(policy: LAPolicy, reason: &str, visible: bool) -> (Prompt, oneshot::Receiver<bool>) {
    let (sender, receiver) = oneshot::channel();
    let sender = Mutex::new(Some(sender));
    // macOS replies on its own queue, once.
    let reply = RcBlock::new(move |approved: Bool, _: *mut NSError| {
        if let Some(sender) = sender.lock().ok().and_then(|mut s| s.take()) {
            let _ = sender.send(approved.as_bool());
        }
    });
    let context = unsafe {
        let context = LAContext::new();
        context.setInteractionNotAllowed(!visible);
        if policy == LAPolicy::DeviceOwnerAuthenticationWithBiometrics {
            // Hide "Use Password…". Momoni has its own PIN for that.
            context.setLocalizedFallbackTitle(Some(&NSString::from_str("")));
        }
        context.evaluatePolicy_localizedReason_reply(policy, &NSString::from_str(reason), &reply);
        context
    };
    (Prompt(context), receiver)
}

#[test]
#[ignore = "calls macOS authentication, without showing a prompt"]
fn macos_answers_no_when_it_cannot_ask() {
    for policy in [
        LAPolicy::DeviceOwnerAuthenticationWithBiometrics,
        LAPolicy::DeviceOwnerAuthentication,
    ] {
        let (prompt, mut answer) = ask(policy, "test the app lock", false);
        let start = std::time::Instant::now();
        let reply = loop {
            if let Some(reply) = answer.try_recv().expect("macOS dropped the reply") {
                break reply;
            }
            assert!(start.elapsed().as_secs() < 10, "no reply");
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        assert!(!reply);
        drop(prompt);
        // Closing the prompt first must not crash when the reply arrives.
        drop(ask(policy, "test the app lock", false));
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
}
