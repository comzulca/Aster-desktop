use crate::{office_export::OfficeReceipt, trusted, word_document::WordExport, Host};
use tauri::{AppHandle, State, WebviewWindow};

#[tauri::command]
pub(crate) async fn export_word_document(
    window: WebviewWindow,
    app: AppHandle,
    host: State<'_, Host>,
    input: WordExport,
) -> Result<OfficeReceipt, String> {
    trusted(&window)?;
    #[cfg(windows)]
    {
        use crate::office_export::{save, Format};
        let format = Format {
            prefix: "word",
            extension: "docx",
            label: "Word document",
            input_key: "document",
        };
        save(window, app, &host, format, move || {
            let archive = input.archive()?;
            let review =
                serde_json::to_value(input).map_err(|_| "word_document_invalid".to_owned())?;
            Ok((archive, review))
        })
        .await
    }
    #[cfg(not(windows))]
    {
        let _ = (app, host, input);
        Err("word_export_unavailable".into())
    }
}
