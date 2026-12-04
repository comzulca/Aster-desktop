use crate::{
    office_export::OfficeReceipt,
    powerpoint_deck::{DeckExport, Picture},
    trusted, Host,
};
use tauri::{AppHandle, State, WebviewWindow};

#[cfg(windows)]
mod image {
    use crate::{
        attachment_processing::{process_isolated, InputKind, ProcessedContent, ProcessedPage},
        attachments::read_selected_native_bounded,
        powerpoint_deck::{Picture, INVALID_PICTURE},
    };
    use std::sync::atomic::AtomicBool;
    use tauri::{AppHandle, WebviewWindow};
    use tauri_plugin_dialog::DialogExt;

    pub(super) fn process(kind: InputKind, bytes: &[u8]) -> Result<ProcessedPage, &'static str> {
        let output =
            process_isolated(kind, bytes, &AtomicBool::new(false)).map_err(|_| INVALID_PICTURE)?;
        match output.content {
            ProcessedContent::Pages(mut pages) if pages.len() == 1 => Ok(pages.remove(0)),
            _ => Err(INVALID_PICTURE),
        }
    }

    pub(super) fn select(window: WebviewWindow, app: AppHandle) -> Result<Picture, &'static str> {
        let chosen = app
            .dialog()
            .file()
            .set_parent(&window)
            .set_title("Aster · Choose a PowerPoint picture")
            .add_filter("PNG or JPEG picture", &["png", "jpg", "jpeg"])
            .blocking_pick_file()
            .ok_or("cancelled")?;
        let path = chosen.as_path().ok_or(INVALID_PICTURE)?;
        let source =
            read_selected_native_bounded(path, 4 * 1024 * 1024).map_err(|_| INVALID_PICTURE)?;
        if !matches!(source.kind, InputKind::Png | InputKind::Jpeg) {
            return Err(INVALID_PICTURE);
        }
        let page = process(source.kind, &source.bytes)?;
        Picture::canonical(&page.png, page.width, page.height)
    }

    pub(super) fn admit(picture: &Picture, bytes: &[u8]) -> Result<(), &'static str> {
        let page = process(InputKind::Png, bytes)?;
        if page.width != picture.width || page.height != picture.height || page.png != bytes {
            return Err(INVALID_PICTURE);
        }
        Ok(())
    }
}

#[tauri::command]
pub(crate) async fn choose_powerpoint_picture(
    window: WebviewWindow,
    app: AppHandle,
    host: State<'_, Host>,
) -> Result<Picture, String> {
    trusted(&window)?;
    #[cfg(windows)]
    {
        if !crate::addon_profiles::OFFICE_PICTURES {
            return Err("powerpoint_picture_preview_disabled".into());
        }
        if std::env::var_os("ASTER_DISABLE_LIVE").is_some() {
            return Err("powerpoint_export_unavailable".into());
        }
        let guard = host.enter_native_dialog()?;
        host.idle()?;
        crate::owner(&window)?;
        let worker = guard.worker_lease();
        let picture = tauri::async_runtime::spawn_blocking(move || {
            let _lease = worker;
            image::select(window, app)
        })
        .await
        .map_err(|_| "powerpoint_picture_invalid")??;
        host.idle()?;
        Ok(picture)
    }
    #[cfg(not(windows))]
    {
        let _ = (app, host);
        Err("powerpoint_export_unavailable".into())
    }
}

#[tauri::command]
pub(crate) async fn export_powerpoint(
    window: WebviewWindow,
    app: AppHandle,
    host: State<'_, Host>,
    input: DeckExport,
) -> Result<OfficeReceipt, String> {
    trusted(&window)?;
    #[cfg(windows)]
    {
        use crate::office_export::{save, Format};
        let format = Format {
            prefix: "powerpoint",
            extension: "pptx",
            label: "PowerPoint presentation",
            input_key: "presentation",
        };
        save(window, app, &host, format, move || {
            input
                .archive(|picture, bytes| {
                    if !crate::addon_profiles::OFFICE_PICTURES {
                        return Err("powerpoint_picture_preview_disabled");
                    }
                    image::admit(picture, bytes)
                })
                .map_err(str::to_owned)
        })
        .await
    }
    #[cfg(not(windows))]
    {
        let _ = (app, host, input);
        Err("powerpoint_export_unavailable".into())
    }
}
