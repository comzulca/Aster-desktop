use crate::{excel_workbook::WorkbookExport, office_export::OfficeReceipt, trusted, Host};
use tauri::{AppHandle, State, WebviewWindow};

#[tauri::command]
pub(crate) async fn export_excel_workbook(
    window: WebviewWindow,
    app: AppHandle,
    host: State<'_, Host>,
    input: WorkbookExport,
) -> Result<OfficeReceipt, String> {
    trusted(&window)?;
    #[cfg(windows)]
    {
        use crate::office_export::{save, Format};
        let format = Format {
            prefix: "excel",
            extension: "xlsx",
            label: "Excel workbook",
            input_key: "workbook",
        };
        save(window, app, &host, format, move || {
            let archive = input.archive()?;
            let review =
                serde_json::to_value(input).map_err(|_| "excel_workbook_invalid".to_owned())?;
            Ok((archive, review))
        })
        .await
    }
    #[cfg(not(windows))]
    {
        let _ = (app, host, input);
        Err("excel_export_unavailable".into())
    }
}
