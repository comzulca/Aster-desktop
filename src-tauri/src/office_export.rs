//! A host-owned save path shared by the Office editors. Only the typed editor
//! commands call this module and each supplies a fixed destination format.
use serde::Serialize;

#[derive(Serialize)]
pub(crate) struct OfficeReceipt {
    saved: bool,
}

#[cfg(windows)]
pub(crate) use windows_export::{save, Format};

#[cfg(windows)]
mod windows_export {
    use super::OfficeReceipt;
    use crate::{
        operation, owner, review,
        workspace::{
            office_file::{Destination, ExportError},
            sha256_hex,
        },
        Host,
    };
    use serde_json::{json, Value};
    use std::time::{Duration, Instant};
    use tauri::{AppHandle, WebviewWindow};
    use tauri_plugin_dialog::DialogExt;

    #[derive(Clone, Copy)]
    pub(crate) struct Format {
        pub prefix: &'static str,
        pub extension: &'static str,
        pub label: &'static str,
        pub input_key: &'static str,
    }

    impl Format {
        fn unavailable(self) -> String {
            format!("{}_export_unavailable", self.prefix)
        }

        fn error(self, error: ExportError) -> String {
            let reason = match error {
                ExportError::Denied => "destination_denied",
                ExportError::Exists => "file_exists",
                ExportError::Failed => "export_failed",
                ExportError::Expired => return "native_review_expired".into(),
            };
            format!("{}_{reason}", self.prefix)
        }
    }

    pub(crate) async fn save(
        window: WebviewWindow,
        app: AppHandle,
        host: &Host,
        format: Format,
        prepare: impl FnOnce() -> Result<(Vec<u8>, Value), String> + Send + 'static,
    ) -> Result<OfficeReceipt, String> {
        if std::env::var_os("ASTER_DISABLE_LIVE").is_some() {
            return Err(format.unavailable());
        }
        let guard = host.enter_native_dialog()?;
        host.idle()?;
        owner(&window)?;
        let worker = guard.worker_lease();
        let (bytes, input) = tauri::async_runtime::spawn_blocking(move || {
            let _lease = worker;
            prepare()
        })
        .await
        .map_err(|_| format.unavailable())??;
        host.idle()?;
        let picker_window = window.clone();
        let worker = guard.worker_lease();
        let destination = tauri::async_runtime::spawn_blocking(move || {
            let _lease = worker;
            let selected = app
                .dialog()
                .file()
                .set_parent(&picker_window)
                .set_title(format!("Aster · Save a new {}", format.label))
                .set_file_name(format!("{}.{}", format.label, format.extension))
                .add_filter(format.label, &[format.extension])
                .blocking_save_file()
                .ok_or("cancelled")?;
            let path = selected
                .as_path()
                .ok_or_else(|| format.error(ExportError::Denied))?;
            Destination::selected(path, format.extension).map_err(|error| format.error(error))
        })
        .await
        .map_err(|_| format.unavailable())??;
        host.idle()?;

        let deadline = Instant::now() + Duration::from_secs(180);
        let document = operation(json!({
            "operation": format!("Export a new {}", format.label),
            "destination": destination.path(),
            "effect": format!("Create one .{} file at this location. Existing files are protected.", format.extension),
            "archiveBytes": bytes.len(),
            "archiveSha256": sha256_hex(&bytes),
            (format.input_key): input,
        }))?
        .with_source_deadline(deadline);
        if !review(&window, document, &guard).await? {
            return Err("cancelled".into());
        }
        host.idle()?;
        let worker = guard.worker_lease();
        tauri::async_runtime::spawn_blocking(move || {
            let _lease = worker;
            destination
                .publish(&bytes, deadline)
                .map_err(|error| format.error(error))
        })
        .await
        .map_err(|_| format.error(ExportError::Failed))??;
        Ok(OfficeReceipt { saved: true })
    }
}
