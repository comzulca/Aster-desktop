//! Main WebView privacy gate for vault forms. No profile data is read or erased.
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

#[derive(Default)]
pub(crate) struct VaultFormPrivacy(Arc<AtomicBool>);

impl VaultFormPrivacy {
    pub(crate) fn attach(window: &tauri::WebviewWindow) -> Self {
        let gate = Self::default();
        #[cfg(windows)]
        {
            let verified = Arc::clone(&gate.0);
            // Tauri executes this on the controller's owning thread. A failed
            // callback dispatch or any COM error leaves the gate closed.
            let _ = window.with_webview(move |webview| {
                if disable_and_read_back(&webview.controller()) == Some(false) {
                    verified.store(true, Ordering::Release);
                }
            });
        }
        #[cfg(not(windows))]
        let _ = window;
        gate
    }

    pub(crate) fn require(&self) -> Result<(), &'static str> {
        if self.0.load(Ordering::Acquire) {
            Ok(())
        } else {
            Err("obsidian_privacy_unavailable")
        }
    }
}

#[cfg(windows)]
fn disable_and_read_back(
    controller: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller,
) -> Option<bool> {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Settings4;
    use windows::core::{Interface, BOOL};

    // COM interfaces are used only on the WebView thread and never retained.
    let core = unsafe { controller.CoreWebView2() }.ok()?;
    let settings = unsafe { core.Settings() }.ok()?;
    let autofill = settings.cast::<ICoreWebView2Settings4>().ok()?;
    unsafe { autofill.SetIsGeneralAutofillEnabled(false) }.ok()?;
    let mut enabled = BOOL(1);
    unsafe { autofill.IsGeneralAutofillEnabled(&mut enabled) }.ok()?;
    Some(enabled.as_bool())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vault_is_unavailable_until_native_readback_succeeds() {
        let gate = VaultFormPrivacy::default();
        assert_eq!(gate.require(), Err("obsidian_privacy_unavailable"));
        // Simulate a successful readback on the UI thread without creating a WebView.
        gate.0.store(true, Ordering::Release);
        assert_eq!(gate.require(), Ok(()));
    }
}
