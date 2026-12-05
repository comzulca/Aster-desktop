//! A fixed OpenAI Luna text transport and
//! bounded finance. WebView messages are intent, never authority or secrets.
mod addon_profiles;
mod admission;
mod attachment_fixture;
mod attachment_processing;
mod attachment_worker;
mod attachments;
mod blender;
mod budget;
mod calendar_api;
mod calendar_contract;
mod calendar_host;
mod calendar_session;
#[cfg(test)]
mod compaction_store_fixture; // Commit-last qualification; no runtime writer.
mod contributor;
mod contributor_policy;
#[cfg(all(test, windows))]
mod creation_process_fixture;
mod credential;
mod credential_fixture;
mod credential_validation;
mod customization;
mod customization_generation;
mod drive_api;
mod drive_host;
mod drive_session;
mod excel_host;
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
mod excel_workbook;
#[cfg(test)]
mod full_window_admission; // Content-free capacity core only; no active compaction.
mod full_window_wire; // Stateless text representation fixtures only.
mod github_api;
pub mod github_connection;
#[allow(dead_code)]
mod github_credential;
mod github_host;
#[cfg(test)]
mod github_mutation; // Private synthetic fixtures only; no runtime mutation capability.
mod gmail_api;
mod gmail_host;
mod gmail_session;
mod google_auth_host;
mod google_oauth;
mod history;
#[cfg(test)]
mod host_attachments_tests;
#[cfg(windows)]
mod journal_privacy;
mod luna;
mod native_operation_lease;
mod native_review;
mod native_visual;
#[cfg(windows)]
mod new_file; // Shared file identity types and frozen recovery, no IPC routes.
mod office_export;
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
mod office_package;
mod outlook_email;
mod outlook_host;
mod outlook_session;
mod personalization;
mod policy;
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
mod powerpoint_deck;
mod powerpoint_host;
mod private_store;
mod processed_history;
mod projects;
#[allow(dead_code)]
mod provider; // Legacy transport fixtures; no production command dispatches to Meta.
mod release_lifecycle;
mod render_trace;
mod scheduled_tasks;
#[cfg(any(windows, test))]
mod slack_api;
mod slack_host;
#[cfg(any(windows, test))]
mod slack_intent;
#[cfg(any(windows, test))]
mod slack_journal;
mod speech;
mod startup;
#[cfg(test)]
mod transcript_layout; // Synthetic fragment/quota seams only; no active store migration.
mod webview_render_observer;
mod webview_vault_privacy;
mod window_controls;
mod window_guard;
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
mod word_document;
mod word_host;
#[allow(dead_code)]
mod workspace; // Shared privacy error types/frozen recovery, no v0.2 capability.

use attachment_processing::ProcessedContent;
#[cfg(test)]
use attachments::AttachmentKind;
use attachments::{AdmittedAttachment, AttachmentMetadata, AttachmentRegistry};
use budget::{Budget, BudgetStatus, Configuration, FiscalIntent, MonthlyIntent};
use contributor::{Contributor, ContributorStatus};
use credential::CredentialStore;
use credential_validation::{CredentialValidation, ValidationState};
use futures_util::FutureExt;
use history::{Conversation, ConversationSummary, EntryState, History};
use native_operation_lease::{NativeOperationGate, NativeOperationLease};
use native_review::ReviewDocument;
use policy::{
    FinishDisposition, Model, SessionState, TransportOutcome, DEFAULT_MODEL, POLICY_VERSION,
};
use private_store::StoreError;
use processed_history::ProcessedHistory;
use provider::{ProviderFailure, ProviderTerminal, ReasoningEffort};
use serde::{Deserialize, Serialize};
use std::{
    panic::AssertUnwindSafe,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::{Emitter, Manager, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;
use workspace::obsidian;

const MAIN_WINDOW: &str = "main";
const STREAM_EVENT: &str = "aster://stream";
#[cfg(test)]
const COMMANDS: &[&str] = &[
    "get_app_status",
    "get_release_check_status",
    "get_scheduled_tasks",
    "update_scheduled_tasks",
    "configure_meta_credential",
    "remove_meta_credential",
    "verify_meta_credential",
    "get_personalization",
    "save_personalization",
    "clear_personalization",
    "get_customization",
    "get_customization_package",
    "save_customization",
    "set_customization_enabled",
    "import_customization",
    "generate_customization",
    "get_obsidian_status",
    "select_obsidian_vault",
    "clear_obsidian_vault",
    "list_obsidian_notes",
    "read_obsidian_note",
    "create_obsidian_topic",
    "create_obsidian_note",
    "render_blender_preview",
    "export_word_document",
    "export_excel_workbook",
    "choose_powerpoint_picture",
    "export_powerpoint",
    "get_outlook_email_status",
    "outlook_email_action",
    "get_gmail_status",
    "gmail_action",
    "get_drive_status",
    "drive_action",
    "get_calendar_status",
    "calendar_action",
    "slack_connector",
    "get_github_status",
    "begin_github_connection",
    "poll_github_connection",
    "cancel_github_connection",
    "disconnect_github",
    "list_github_repositories",
    "select_github_repository",
    "read_github_file",
    "record_render_event",
    "get_render_trace",
    "accept_contributor_terms",
    "configure_budget",
    "configure_monthly_spending",
    "reconcile_budget",
    "list_projects",
    "create_project",
    "assign_conversation_project",
    "list_conversations",
    "create_conversation",
    "load_conversation",
    "delete_conversation",
    "send_message",
    "cancel_message",
    "window_action",
    "startup_shell_ready",
    "select_attachments",
    "remove_attachment",
    "review_processed_attachment",
    "start_speech_capture",
    "finish_speech_capture",
    "cancel_speech_capture",
];

struct Persistence {
    history: History,
    processed: Result<ProcessedHistory, StoreError>,
    budget: Budget,
    contributor: Contributor,
}
impl Persistence {
    fn open(base: &Path) -> Result<Self, StoreError> {
        Ok(Self {
            history: History::open(base)?,
            processed: ProcessedHistory::open(base),
            budget: Budget::open(base)?,
            contributor: Contributor::open(base)?,
        })
    }
}
struct Host {
    credentials: CredentialStore,
    release_lifecycle: release_lifecycle::Lifecycle,
    credential_validation: Mutex<Result<CredentialValidation, StoreError>>,
    personalization: Mutex<Result<personalization::Personalization, StoreError>>,
    customization: Mutex<Result<customization::Customization, StoreError>>,
    scheduled_tasks: Mutex<()>,
    projects: Mutex<Result<projects::Projects, StoreError>>,
    gmail: Mutex<gmail_session::Session>,
    drive: Mutex<drive_session::Session>,
    calendar: Mutex<calendar_session::Session>,
    outlook: Mutex<outlook_session::Session>,
    github: Mutex<github_host::GithubHost>,
    #[cfg(windows)]
    slack_session: tokio::sync::Mutex<Option<slack_host::Session>>,
    obsidian: obsidian::Vault,
    vault_form_privacy: webview_vault_privacy::VaultFormPrivacy,
    sessions: Mutex<SessionState>,
    attachments: Mutex<AttachmentRegistry>,
    persistent: Mutex<Result<Persistence, StoreError>>,
    native_dialog_open: NativeOperationGate,
    expiry_shutdown: AtomicBool,
    window_close: window_guard::CloseState,
}
impl Host {
    fn enter_native_dialog(&self) -> Result<NativeOperationLease, String> {
        self.native_dialog_open
            .acquire(|| self.window_close.is_closing())
            .map_err(str::to_owned)
    }
    fn idle(&self) -> Result<(), String> {
        if self.window_close.is_closing() {
            return Err("window_closing".into());
        }
        if self
            .sessions
            .lock()
            .map_err(|_| "state_unavailable")?
            .active_count()
            != 0
        {
            Err("busy".into())
        } else {
            Ok(())
        }
    }
}
fn now() -> Result<u64, String> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .map_err(|_| "clock_unavailable".into())
}
fn trusted(window: &WebviewWindow) -> Result<(), String> {
    if window.label() != MAIN_WINDOW {
        return Err("caller_denied".into());
    }
    let url = window.url().map_err(|_| "caller_denied".to_owned())?;
    if !window_guard::main_document_origin(
        &url,
        cfg!(windows),
        cfg!(debug_assertions) && tauri::is_dev(),
    ) {
        return Err("caller_denied".into());
    }
    Ok(())
}
fn code(error: StoreError) -> String {
    error.code().into()
}
fn persistent(value: &mut Result<Persistence, StoreError>) -> Result<&mut Persistence, String> {
    value.as_mut().map_err(|e| code(*e))
}

#[tauri::command]
async fn get_scheduled_tasks(
    window: WebviewWindow,
    app: tauri::AppHandle,
) -> Result<scheduled_tasks::Snapshot, String> {
    trusted(&window)?;
    tauri::async_runtime::spawn_blocking(move || {
        let host = app.state::<Host>();
        let _guard = host
            .scheduled_tasks
            .lock()
            .map_err(|_| "state_unavailable")?;
        open_schedule(&app)?.snapshot().map_err(code)
    })
    .await
    .map_err(|_| "state_unavailable")?
}

#[tauri::command]
async fn update_scheduled_tasks(
    window: WebviewWindow,
    app: tauri::AppHandle,
    input: scheduled_tasks::UpdateIntent,
) -> Result<scheduled_tasks::Snapshot, String> {
    trusted(&window)?;
    tauri::async_runtime::spawn_blocking(move || {
        let host = app.state::<Host>();
        let _native_guard = host.enter_native_dialog()?;
        host.idle()?;
        let _schedule_guard = host
            .scheduled_tasks
            .lock()
            .map_err(|_| "state_unavailable")?;
        open_schedule(&app)?.update(input, now()?).map_err(code)
    })
    .await
    .map_err(|_| "state_unavailable")?
}

fn open_schedule(app: &tauri::AppHandle) -> Result<scheduled_tasks::Scheduler, String> {
    let base = app
        .path()
        .local_data_dir()
        .map_err(|_| code(StoreError::Unavailable))?;
    scheduled_tasks::Scheduler::open(&base).map_err(code)
}

fn start_schedule_worker(app: tauri::AppHandle) {
    std::thread::spawn(move || {
        let Some(host) = app.try_state::<Host>() else {
            return;
        };
        while !host.expiry_shutdown.load(Ordering::Acquire) && !host.window_close.is_closing() {
            // Hold the process gate and the native writer lease for one tick,
            // not for the application lifetime. A competing writer gets no retry
            // of its intent; the next read acquires the latest durable revision.
            {
                if let (Ok(time), Ok(_guard)) = (now(), host.scheduled_tasks.lock()) {
                    if let Ok(mut scheduler) = open_schedule(&app) {
                        scheduler.tick(time);
                    }
                }
            }
            std::thread::sleep(std::time::Duration::from_secs(5));
        }
    });
}

#[tauri::command]
fn get_personalization(
    window: WebviewWindow,
    host: State<'_, Host>,
) -> Result<personalization::PersonalizationSnapshot, String> {
    trusted(&window)?;
    host.personalization
        .lock()
        .map_err(|_| "state_unavailable")?
        .as_ref()
        .map_err(|e| code(*e))?
        .snapshot()
        .map_err(code)
}

#[tauri::command]
fn save_personalization(
    window: WebviewWindow,
    host: State<'_, Host>,
    input: personalization::SavePersonalizationInput,
) -> Result<personalization::PersonalizationSnapshot, String> {
    trusted(&window)?;
    let _guard = host.enter_native_dialog()?;
    host.idle()?;
    host.personalization
        .lock()
        .map_err(|_| "state_unavailable")?
        .as_mut()
        .map_err(|e| code(*e))?
        .save(input)
        .map_err(code)
}

#[tauri::command]
fn clear_personalization(
    window: WebviewWindow,
    host: State<'_, Host>,
    input: personalization::ExpectedRevisionInput,
) -> Result<personalization::PersonalizationSnapshot, String> {
    trusted(&window)?;
    let _guard = host.enter_native_dialog()?;
    host.idle()?;
    host.personalization
        .lock()
        .map_err(|_| "state_unavailable")?
        .as_mut()
        .map_err(|e| code(*e))?
        .clear(input)
        .map_err(code)
}

#[tauri::command]
fn get_customization(
    window: WebviewWindow,
    host: State<'_, Host>,
) -> Result<customization::CatalogueSnapshot, String> {
    trusted(&window)?;
    host.customization
        .lock()
        .map_err(|_| "state_unavailable")?
        .as_ref()
        .map_err(|e| code(*e))?
        .snapshot()
        .map_err(code)
}

#[tauri::command]
fn get_customization_package(
    window: WebviewWindow,
    host: State<'_, Host>,
    input: customization::PackageIdInput,
) -> Result<customization::PackageView, String> {
    trusted(&window)?;
    host.customization
        .lock()
        .map_err(|_| "state_unavailable")?
        .as_ref()
        .map_err(|e| code(*e))?
        .package(&input.id)
        .map_err(code)
}

#[tauri::command]
fn save_customization(
    window: WebviewWindow,
    host: State<'_, Host>,
    input: customization::SavePackageInput,
) -> Result<customization::CatalogueSnapshot, String> {
    trusted(&window)?;
    let _guard = host.enter_native_dialog()?;
    host.idle()?;
    host.customization
        .lock()
        .map_err(|_| "state_unavailable")?
        .as_mut()
        .map_err(|e| code(*e))?
        .save(input)
        .map_err(code)
}

#[tauri::command]
fn set_customization_enabled(
    window: WebviewWindow,
    host: State<'_, Host>,
    input: customization::SetPackageEnabledInput,
) -> Result<customization::CatalogueSnapshot, String> {
    trusted(&window)?;
    // Cancellation must remain available while a device/read operation owns
    // the native-operation guard. Denying a stale preference revision may not
    // restore the cancelled session or grant any runtime authority.
    if input.id == customization::BUILTIN_GITHUB_ID && !input.enabled {
        host.github
            .lock()
            .map_err(|_| "github_state_unavailable")?
            .set_enabled(false)?;
        return host
            .customization
            .lock()
            .map_err(|_| "state_unavailable")?
            .as_mut()
            .map_err(|e| code(*e))?
            .set_enabled(input)
            .map_err(code);
    }
    let _guard = host.enter_native_dialog()?;
    host.idle()?;
    let enable_github = input.id == customization::BUILTIN_GITHUB_ID && input.enabled;
    let snapshot = host
        .customization
        .lock()
        .map_err(|_| "state_unavailable")?
        .as_mut()
        .map_err(|e| code(*e))?
        .set_enabled(input)
        .map_err(code)?;
    if enable_github {
        host.github
            .lock()
            .map_err(|_| "github_state_unavailable")?
            .set_enabled(true)?;
    }
    Ok(snapshot)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ImportCustomizationIntent {
    expected_revision: u64,
}

#[tauri::command]
async fn import_customization(
    window: WebviewWindow,
    app: tauri::AppHandle,
    host: State<'_, Host>,
    input: ImportCustomizationIntent,
) -> Result<customization::CatalogueSnapshot, String> {
    trusted(&window)?;
    let guard = host.enter_native_dialog()?;
    host.idle()?;
    owner(&window)?;
    let worker_lease = guard.worker_lease();
    let bytes = tauri::async_runtime::spawn_blocking(move || {
        let _worker_lease = worker_lease;
        let selected = app
            .dialog()
            .file()
            .set_parent(&window)
            .set_title("Aster: import an inert skill or plugin package")
            .add_filter("Aster inert JSON package", &["json"])
            .blocking_pick_file()
            .ok_or_else(|| "cancelled".to_owned())?;
        let path = selected.as_path().ok_or("package_denied")?;
        if path
            .extension()
            .and_then(|v| v.to_str())
            .is_none_or(|v| !v.eq_ignore_ascii_case("json"))
        {
            return Err("package_denied".to_owned());
        }
        let file = attachments::read_selected_native_bounded(path, customization::MAX_IMPORT_BYTES)
            .map_err(|_| "package_denied".to_owned())?;
        if file.bytes.len() > customization::MAX_IMPORT_BYTES {
            return Err("package_capacity".to_owned());
        }
        Ok::<_, String>(file.bytes)
    })
    .await
    .map_err(|_| "package_denied")??;
    host.idle()?;
    host.customization
        .lock()
        .map_err(|_| "state_unavailable")?
        .as_mut()
        .map_err(|e| code(*e))?
        .import_json(input.expected_revision, &bytes)
        .map_err(code)
}
#[tauri::command]
async fn render_blender_preview(
    window: WebviewWindow,
    host: State<'_, Host>,
) -> Result<blender::Preview, String> {
    trusted(&window)?;
    let guard = host.enter_native_dialog()?;
    host.idle()?;
    let path = blender::installation()?;
    let document = operation(serde_json::json!({
        "operation": "Render the factory scene locally with Blender",
        "executable": path,
        "settings": "Cycles CPU, 320 × 180, four samples, two threads, up to 90 seconds",
        "output": "Temporary synthetic PNG returned only to this window"
    }))?;
    if !review(&window, document, &guard).await? {
        return Err("cancelled".into());
    }
    host.idle()?;
    let worker = guard.worker_lease();
    tauri::async_runtime::spawn_blocking(move || {
        let _worker = worker;
        blender::render(&path).map_err(str::to_owned)
    })
    .await
    .map_err(|_| "blender_failed".to_owned())?
}

#[tauri::command]
fn get_obsidian_status(
    window: WebviewWindow,
    host: State<'_, Host>,
) -> Result<obsidian::Status, String> {
    trusted(&window)?;
    host.vault_form_privacy.require()?;
    host.obsidian.status()
}

#[tauri::command]
async fn select_obsidian_vault(
    window: WebviewWindow,
    app: tauri::AppHandle,
    host: State<'_, Host>,
) -> Result<obsidian::Status, String> {
    trusted(&window)?;
    host.vault_form_privacy.require()?;
    #[cfg(windows)]
    {
        let guard = host.enter_native_dialog()?;
        host.idle()?;
        owner(&window)?;
        let local_data = app
            .path()
            .local_data_dir()
            .map_err(|_| "obsidian_unavailable")?;
        let worker_lease = guard.worker_lease();
        let selected = tauri::async_runtime::spawn_blocking(move || {
            let _worker_lease = worker_lease;
            let selection = app
                .dialog()
                .file()
                .set_parent(&window)
                .set_title("Aster: select a local Markdown vault")
                .blocking_pick_folder()
                .ok_or("cancelled")?;
            selection
                .as_path()
                .map(Path::to_path_buf)
                .ok_or("obsidian_invalid")
        })
        .await
        .map_err(|_| "obsidian_unavailable")??;
        host.idle()?;
        host.obsidian.select(selected, local_data)
    }
    #[cfg(not(windows))]
    {
        let _ = (app, host);
        Err("obsidian_unavailable".into())
    }
}

#[tauri::command]
fn clear_obsidian_vault(
    window: WebviewWindow,
    host: State<'_, Host>,
) -> Result<obsidian::Status, String> {
    trusted(&window)?;
    let _guard = host.enter_native_dialog()?;
    host.idle()?;
    host.obsidian.clear()
}

#[tauri::command]
fn list_obsidian_notes(
    window: WebviewWindow,
    host: State<'_, Host>,
    input: obsidian::Search,
) -> Result<obsidian::SearchResults, String> {
    trusted(&window)?;
    host.vault_form_privacy.require()?;
    let _guard = host.enter_native_dialog()?;
    host.idle()?;
    host.obsidian.search(input)
}

#[tauri::command]
async fn read_obsidian_note(
    window: WebviewWindow,
    host: State<'_, Host>,
    input: obsidian::OpenNote,
) -> Result<(), String> {
    trusted(&window)?;
    host.vault_form_privacy.require()?;
    #[cfg(windows)]
    {
        let guard = host.enter_native_dialog()?;
        host.idle()?;
        let hwnd = owner(&window)?;
        let (relative_path, content) = host.obsidian.read(input)?;
        let worker_lease = guard.worker_lease();
        tauri::async_runtime::spawn_blocking(move || {
            let _worker_lease = worker_lease;
            ReviewDocument::show_local_note(&relative_path, &content, hwnd)
                .map_err(|_| "obsidian_unavailable".to_owned())
        })
        .await
        .map_err(|_| "obsidian_unavailable".to_owned())?
    }
    #[cfg(not(windows))]
    {
        let _ = host;
        let _ = input;
        Err("obsidian_unavailable".into())
    }
}

#[cfg(any(test, windows))]
fn obsidian_review_error(error: native_review::ReviewError) -> &'static str {
    use native_review::ReviewError;
    match error {
        ReviewError::Expired => "obsidian_review_expired",
        ReviewError::Cancelled => "cancelled",
        ReviewError::Unavailable
        | ReviewError::DisplayFailed
        | ReviewError::Invalid
        | ReviewError::Limit => "obsidian_unavailable",
    }
}

#[cfg(any(test, windows))]
fn obsidian_review_result(
    result: Result<Option<native_review::NativeApproval>, native_review::ReviewError>,
) -> Result<native_review::NativeApproval, String> {
    result
        .map_err(obsidian_review_error)?
        .ok_or_else(|| "cancelled".to_owned())
}

#[cfg(windows)]
async fn obsidian_confirm(
    hwnd: usize,
    document: ReviewDocument,
    guard: &NativeOperationLease,
) -> Result<crate::native_review::NativeApproval, String> {
    let worker_lease = guard.worker_lease();
    tauri::async_runtime::spawn_blocking(move || {
        let _worker_lease = worker_lease;
        obsidian_review_result(native_review::confirm_owned(&document, hwnd))
    })
    .await
    .map_err(|_| "obsidian_unavailable".to_owned())?
}

#[tauri::command]
async fn create_obsidian_topic(
    window: WebviewWindow,
    host: State<'_, Host>,
    input: obsidian::CreateTopic,
) -> Result<obsidian::RelativePath, String> {
    trusted(&window)?;
    host.vault_form_privacy.require()?;
    #[cfg(windows)]
    {
        let guard = host.enter_native_dialog()?;
        host.idle()?;
        let hwnd = owner(&window)?;
        let candidate = host.obsidian.prepare_topic(input)?;
        let document = candidate.review_document()?;
        let approval = obsidian_confirm(hwnd, document, &guard).await?;
        host.idle()?;
        host.obsidian.create_topic(candidate, approval)
    }
    #[cfg(not(windows))]
    {
        let _ = (host, input);
        Err("obsidian_unavailable".into())
    }
}

#[tauri::command]
async fn create_obsidian_note(
    window: WebviewWindow,
    app: tauri::AppHandle,
    host: State<'_, Host>,
    input: obsidian::CreateNote,
) -> Result<obsidian::RelativePath, String> {
    trusted(&window)?;
    host.vault_form_privacy.require()?;
    #[cfg(windows)]
    {
        let guard = host.enter_native_dialog()?;
        host.idle()?;
        let hwnd = owner(&window)?;
        let local_data = app
            .path()
            .local_data_dir()
            .map_err(|_| "obsidian_unavailable")?;
        // A previous cancelled waiter can never publish its pending proposal.
        host.obsidian.discard_note();
        let candidate = host.obsidian.prepare_note(&input, local_data)?;
        let document = match candidate.new_file_review_document() {
            Ok(document) => document,
            Err(err) => {
                host.obsidian.discard_note();
                return Err(obsidian_review_error(err).into());
            }
        };
        let approval = match obsidian_confirm(hwnd, document, &guard).await {
            Ok(approval) => approval,
            Err(err) => {
                host.obsidian.discard_note();
                return Err(err);
            }
        };
        if let Err(err) = host.idle() {
            host.obsidian.discard_note();
            return Err(err);
        }
        host.obsidian.create_note(candidate, approval)
    }
    #[cfg(not(windows))]
    {
        let _ = (app, host, input);
        Err("obsidian_unavailable".into())
    }
}

#[cfg(windows)]
fn owner(window: &WebviewWindow) -> Result<usize, String> {
    window
        .hwnd()
        .map(|h| h.0 as usize)
        .map_err(|_| "native_owner_unavailable".into())
}
#[cfg(not(windows))]
fn owner(_: &WebviewWindow) -> Result<usize, String> {
    Err("unsupported_platform".into())
}
async fn review(
    window: &WebviewWindow,
    document: ReviewDocument,
    guard: &NativeOperationLease,
) -> Result<bool, String> {
    let hwnd = owner(window)?;
    let worker_lease = guard.worker_lease();
    tauri::async_runtime::spawn_blocking(move || {
        let _worker_lease = worker_lease;
        match native_review::confirm_owned(&document, hwnd).map_err(|error| match error {
            native_review::ReviewError::Cancelled => "cancelled".to_owned(),
            _ => "native_review_unavailable".to_owned(),
        })? {
            Some(approval) => {
                approval
                    .consume(document.binding_sha256())
                    .map_err(|error| match error {
                        native_review::ReviewError::Cancelled => "cancelled".to_owned(),
                        _ => "native_review_expired".to_owned(),
                    })?;
                Ok(true)
            }
            None => Ok(false),
        }
    })
    .await
    .map_err(|_| "native_review_unavailable".to_owned())?
}
fn operation(value: serde_json::Value) -> Result<ReviewDocument, String> {
    ReviewDocument::proposal(&value.to_string()).map_err(|_| "native_review_unavailable".into())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Capabilities {
    attachment_import: bool,
    project_read: bool,
    proposals: bool,
    apply_new_file: bool,
    apply_existing_file: bool,
}
#[derive(Serialize)]
struct ModelDisplay {
    id: &'static str,
    label: &'static str,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AppStatus {
    protocol_version: u32,
    policy_version: u32,
    configured: bool,
    credential_available: bool,
    credential_validation: ValidationState,
    default_model: &'static str,
    models: [ModelDisplay; 1],
    active_request: bool,
    project_selected: bool,
    project_label: Option<String>,
    capabilities: Capabilities,
    availability: &'static str,
    contributor: ContributorStatus,
    history_available: bool,
    budget: BudgetStatus,
}
#[derive(Serialize)]
struct CredentialStatus {
    configured: bool,
}
#[derive(Serialize)]
struct ValidationReceipt {
    state: ValidationState,
}
#[derive(Serialize)]
struct TermsReceipt {
    accepted: bool,
}
#[derive(Serialize)]
struct BudgetReceipt {
    configured: bool,
}
#[derive(Serialize)]
struct ReconcileReceipt {
    reconciled: bool,
}
#[derive(Serialize)]
struct DeleteReceipt {
    deleted: bool,
}
#[derive(Serialize)]
struct Cancelled {
    cancelled: bool,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Accepted {
    request_id: String,
    accepted: bool,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ConversationIntent {
    conversation_id: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ReconcileIntent {
    request_id: String,
    confirmed_charge_nano_gbp: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SendIntent {
    conversation_id: String,
    request_id: String,
    model_id: String,
    message: String,
    reasoning_effort: String,
    #[serde(default)]
    attachment_ids: Vec<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct AttachmentIntent {
    conversation_id: String,
    attachment_id: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ProcessedIntent {
    conversation_id: String,
    request_id: String,
    attachment_id: String,
}
#[derive(Serialize)]
struct RemovedAttachment {
    removed: bool,
}
#[derive(Serialize)]
struct ViewedAttachment {
    viewed: bool,
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct StreamEvent<'a> {
    request_id: &'a str,
    conversation_id: &'a str,
    #[serde(rename = "type")]
    kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    status: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error_code: Option<&'a str>,
}

const APP_STATUS_PROTOCOL: u32 = 6;
const MODEL_ATTACHMENTS_QUALIFIED: bool = false;
const LUNA_LIVE_CONFIGURED: bool = cfg!(feature = "luna-live-acceptance");

fn require_luna_live_build() -> Result<(), String> {
    if LUNA_LIVE_CONFIGURED {
        Ok(())
    } else {
        Err("luna_qualification_required".into())
    }
}

#[tauri::command]
fn get_release_check_status(
    window: WebviewWindow,
    host: State<'_, Host>,
) -> Result<release_lifecycle::ReleaseCheckStatus, String> {
    trusted(&window)?;
    Ok(host.release_lifecycle.check_status())
}

// Presentation readiness only. Sending still independently revalidates every
// gate under its native review and durable reservation.
struct LunaReadiness {
    windows: bool,
    live_build: bool,
    stores_available: bool,
    active: bool,
    version_current: bool,
    limit_reached: bool,
    key_configured: bool,
    validation: ValidationState,
    terms_accepted: bool,
    requires_reconciliation: bool,
    budget_configured: bool,
}

impl LunaReadiness {
    fn availability(&self, permits_quote: impl FnOnce() -> bool) -> &'static str {
        if !self.windows {
            "unsupported"
        } else if !self.live_build {
            "qualification_required"
        } else if !self.stores_available {
            "attention_required"
        } else if self.active {
            "busy"
        } else if !self.version_current {
            "version_expired"
        } else if self.limit_reached {
            "budget_limit_reached"
        } else if !self.key_configured || self.validation != ValidationState::Valid {
            "needs_credential"
        } else if !self.terms_accepted {
            "needs_terms"
        } else if self.requires_reconciliation {
            "attention_required"
        } else if !self.budget_configured {
            "needs_budget"
        } else if !permits_quote() {
            "attention_required"
        } else {
            "ready"
        }
    }
}

#[tauri::command]
fn get_app_status(window: WebviewWindow, host: State<'_, Host>) -> Result<AppStatus, String> {
    trusted(&window)?;
    let time = now()?;
    let mut state = host.persistent.lock().map_err(|_| "state_unavailable")?;
    let p = persistent(&mut state)?;
    let budget = p.budget.status_luna(time);
    let contributor = p.contributor.status(time);
    let history_available = p.history.list().is_ok();
    let active = host
        .sessions
        .lock()
        .map_err(|_| "state_unavailable")?
        .active_count()
        != 0;
    let key = if LUNA_LIVE_CONFIGURED {
        host.credentials.read_configured()
    } else {
        Ok(None)
    };
    let credential_available = LUNA_LIVE_CONFIGURED && key.is_ok();
    let configured = matches!(key, Ok(Some(_)));
    let credential_validation = credential_state(key, |key| {
        host.credential_validation
            .lock()
            .ok()
            .and_then(|proof| proof.as_ref().ok().map(|p| p.state(Some(key))))
            .unwrap_or(ValidationState::Unavailable)
    });
    let writable = p.history.can_append_request().unwrap_or(false) && p.budget.can_append_request();
    let availability = LunaReadiness {
        windows: cfg!(windows),
        live_build: LUNA_LIVE_CONFIGURED,
        stores_available: history_available && credential_available && writable,
        active,
        version_current: host.release_lifecycle.require_current(time).is_ok(),
        limit_reached: budget.limit_reached,
        key_configured: configured,
        validation: credential_validation,
        terms_accepted: contributor.accepted,
        requires_reconciliation: budget.requires_reconciliation,
        budget_configured: budget.configured,
    }
    .availability(|| p.budget.review_luna_charge(time).is_ok());
    Ok(AppStatus {
        protocol_version: APP_STATUS_PROTOCOL,
        policy_version: POLICY_VERSION,
        configured,
        credential_available,
        credential_validation,
        default_model: DEFAULT_MODEL,
        models: [ModelDisplay {
            id: DEFAULT_MODEL,
            label: "GPT-6 Luna · Standard",
        }],
        active_request: active,
        project_selected: false,
        project_label: None,
        capabilities: Capabilities {
            attachment_import: MODEL_ATTACHMENTS_QUALIFIED
                && cfg!(windows)
                && p.processed
                    .as_ref()
                    .ok()
                    .is_some_and(|media| media.import_available().unwrap_or(false)),
            project_read: false,
            proposals: false,
            apply_new_file: false,
            apply_existing_file: false,
        },
        availability,
        contributor,
        history_available,
        budget,
    })
}

fn invalidate_identity(host: &Host) -> Result<(), String> {
    host.credential_validation
        .lock()
        .map_err(|_| "state_unavailable")?
        .as_mut()
        .map_err(|e| code(*e))?
        .revoke()
        .map_err(code)?;
    invalidate_identity_context(host)
}

fn invalidate_identity_context(host: &Host) -> Result<(), String> {
    host.attachments
        .lock()
        .map_err(|_| "state_unavailable")?
        .invalidate();
    let mut state = host.persistent.lock().map_err(|_| "state_unavailable")?;
    let p = persistent(&mut state)?;
    // Revoke first, so a failed history write cannot leave permission valid.
    p.contributor.set(false, now()?).map_err(code)?;
    p.budget.invalidate_luna_profile(now()?).map_err(code)?;
    p.history.invalidate_continuation(now()?).map_err(code)
}
#[tauri::command]
async fn configure_meta_credential(
    window: WebviewWindow,
    app: tauri::AppHandle,
    host: State<'_, Host>,
) -> Result<CredentialStatus, String> {
    trusted(&window)?;
    let guard = host.enter_native_dialog()?;
    host.idle()?;
    require_luna_live_build()?;
    require_provider_metadata_access(&host)?;
    // No key is read or sent to the WebView; saved history and finances survive.
    let hwnd = owner(&window)?;
    let worker_lease = guard.worker_lease();
    let key_changed = tauri::async_runtime::spawn_blocking(move || {
        let _worker_lease = worker_lease;
        CredentialStore
            .enter_with_native_dialog_after(hwnd, || {
                invalidate_identity(&app.state::<Host>())
                    .map_err(|_| credential::CredentialError::Rejected)
            })
            .map_err(|e| e.code().to_owned())
    })
    .await
    .map_err(|_| "credential_unavailable")??;
    // Native review explicitly covers the fixed non-inference GET.
    verify_credential_inner(&window, &host, &guard, key_changed).await?;
    Ok(CredentialStatus {
        configured: host.credentials.configured().map_err(|e| e.code())?,
    })
}

fn credential_state(
    read: Result<Option<zeroize::Zeroizing<String>>, credential::CredentialError>,
    proof: impl FnOnce(&str) -> ValidationState,
) -> ValidationState {
    match read {
        Ok(Some(key)) => proof(&key),
        Ok(None) => ValidationState::Missing,
        Err(_) => ValidationState::Unavailable,
    }
}

fn require_valid_credential(host: &Host) -> Result<(), String> {
    let key = host
        .credentials
        .read()
        .map_err(|_| "credential_validation_required")?;
    host.credential_validation
        .lock()
        .map_err(|_| "state_unavailable")?
        .as_ref()
        .map_err(|e| code(*e))?
        .require(&key)
        .map_err(str::to_owned)
}

fn require_provider_metadata_access(host: &Host) -> Result<(), String> {
    let time = now()?;
    host.release_lifecycle.require_current(time)?;
    let mut state = host.persistent.lock().map_err(|_| "state_unavailable")?;
    if !persistent(&mut state)?
        .budget
        .permits_provider_metadata(time)
        .map_err(code)?
    {
        return Err("budget_limit_reached".into());
    }
    Ok(())
}

async fn verify_credential_inner(
    window: &WebviewWindow,
    host: &Host,
    guard: &NativeOperationLease,
    identity_already_reset: bool,
) -> Result<ValidationReceipt, String> {
    require_luna_live_build()?;
    if !host.credentials.configured().map_err(|e| e.code())? {
        return Ok(ValidationReceipt {
            state: ValidationState::Missing,
        });
    }
    require_provider_metadata_access(host)?;
    if !review(window, operation(serde_json::json!({
        "operation":"Verify configured OpenAI API credential",
        "destination":luna::MODEL_ENDPOINT,
        "effect":"One fixed model metadata GET. The native key is sent only to api.openai.com. No conversation, attachment, Personalization or inference is sent. An unrecognized key requires a fresh OpenAI data-use review and starts a new continuation; saved conversations and spending records remain. This proves authentication/model access only, not quota or billing. No automatic retry."
    }))?, guard).await? {
        return Err("credential_review_cancelled".into());
    }
    let key = host.credentials.read().map_err(|e| e.code())?;
    let previous_identity_known = host
        .credential_validation
        .lock()
        .map_err(|_| "state_unavailable")?
        .as_mut()
        .map_err(|e| code(*e))?
        .begin_verification(&key)?;
    if !previous_identity_known && !identity_already_reset {
        invalidate_identity_context(host)?;
    }
    require_provider_metadata_access(host)?;
    let result = luna::verify_registered_model(key.clone()).await;
    // A concurrent external credential edit cannot validate different bytes.
    let current = host.credentials.read_configured().map_err(|e| e.code())?;
    let state = host
        .credential_validation
        .lock()
        .map_err(|_| "state_unavailable")?
        .as_mut()
        .map_err(|e| code(*e))?
        .finish_verification(&key, current.as_ref().map(|key| key.as_str()), result)?;
    Ok(ValidationReceipt { state })
}

#[tauri::command]
async fn verify_meta_credential(
    window: WebviewWindow,
    host: State<'_, Host>,
) -> Result<ValidationReceipt, String> {
    trusted(&window)?;
    let guard = host.enter_native_dialog()?;
    host.idle()?;
    verify_credential_inner(&window, &host, &guard, false).await
}
#[tauri::command]
async fn remove_meta_credential(
    window: WebviewWindow,
    host: State<'_, Host>,
) -> Result<CredentialStatus, String> {
    trusted(&window)?;
    let guard = host.enter_native_dialog()?;
    host.idle()?;
    if !review(&window,operation(serde_json::json!({"operation":"Remove OpenAI API credential","target":crate::credential::OPENAI_TARGET,"preserved":"Earlier provider credentials, protected conversation display history and financial reservations remain."}))?, &guard).await? {return Ok(CredentialStatus{configured:host.credentials.configured().map_err(|e|e.code())?});}
    // A full/unavailable proof or history store must never prevent the owner
    // deleting the native secret. Revocation still latches closed first.
    let revocation = invalidate_identity(&host);
    host.credentials.delete().map_err(|e| e.code())?;
    revocation?;
    Ok(CredentialStatus { configured: false })
}
#[tauri::command]
async fn accept_contributor_terms(
    window: WebviewWindow,
    host: State<'_, Host>,
) -> Result<TermsReceipt, String> {
    trusted(&window)?;
    // Offline QA must not append a new provider consent revision.
    require_luna_live_build()?;
    let guard = host.enter_native_dialog()?;
    host.idle()?;
    host.release_lifecycle.require_current(now()?)?;
    if !contributor_policy::current(now()?) {
        return Err("contributor_policy_expired".into());
    }
    let document = operation(
        serde_json::json!({"operation":"OpenAI Luna Standard use and disclosure review","termsRevision":contributor::OPENAI_TERMS_REVISION,
        "model":DEFAULT_MODEL,"destination":luna::ENDPOINT,"disclosure":"Only your own authorized, non-sensitive text is admitted. Do not include secrets, confidential information, protected personal data, or unauthorized third-party data. Aster sends the exact separately approved input with response storage disabled; this is not a promise of zero provider retention. No attachments, tools or connector content are sent.",
        "ownerAttestation":"I checked that my direct OpenAI API project and intended use are permitted. Aster does not verify my full account entitlements or provider retention settings.",
        "spending":"Cancel, refusal or failure after dispatch may cost money. Uncertain usage requires statement-confirmed reconciliation. The local limit excludes activity outside Aster and is not the invoice.",
        "usagePolicies":"https://openai.com/policies/usage-policies/","apiDataControls":"https://developers.openai.com/api/docs/guides/your-data",
        "modelContract":"https://developers.openai.com/api/docs/models/gpt-6-luna","versionExpiryUnix":host.release_lifecycle.deadline()}),
    )?;
    if !review(&window, document, &guard).await? {
        return Ok(TermsReceipt { accepted: false });
    }
    host.release_lifecycle.require_current(now()?)?;
    if !contributor_policy::current(now()?) {
        return Err("contributor_policy_expired".into());
    }
    let mut state = host.persistent.lock().map_err(|_| "state_unavailable")?;
    persistent(&mut state)?
        .contributor
        .set(true, now()?)
        .map_err(code)?;
    Ok(TermsReceipt { accepted: true })
}
#[tauri::command]
async fn configure_budget(
    window: WebviewWindow,
    host: State<'_, Host>,
    input: FiscalIntent,
) -> Result<BudgetReceipt, String> {
    trusted(&window)?;
    let guard = host.enter_native_dialog()?;
    host.idle()?;
    let input = Configuration::from(input);
    let time = now()?;
    host.release_lifecycle.require_current(time)?;
    if !contributor_policy::current(time) {
        return Err("contributor_policy_expired".into());
    }
    budget::validate_configuration_proposal(&input, time).map_err(str::to_owned)?;
    let (status, period_review) = {
        let mut state = host.persistent.lock().map_err(|_| "state_unavailable")?;
        let p = persistent(&mut state)?;
        (
            p.budget.status(time),
            p.budget.review_context(None).map_err(code)?,
        )
    };
    let document = operation(
        serde_json::json!({"operation":"Confirm bounded OpenAI Luna Standard billing profile","billingProfile":{"accountId": input.account_id, "gbpPerUsdPpm": input.gbp_per_usd_ppm, "marginBps": input.margin_bps, "paymentBps": input.payment_bps, "validUntilUnix":input.valid_until_unix},"currentLedger":status,"previousPeriodAndClock":period_review,
        "period":budget::period(time).map_err(code)?,"policyReviewedOn":contributor_policy::REVIEWED_ON,"statement":"I checked my OpenAI project uses Standard pricing, the London calendar month, GBP/USD bounds, positive margin, and payment charges. Local charges conservatively include the possible regional premium. These declared bounds apply only until the stated expiry. The effective VAT rate is set through the separately confirmed monthly Usage policy. This does not change the monthly limit, reset charges or clear reservations. Aster does not independently verify the conversion rate, charges or tax treatment.","noReset":true}),
    )?;
    if !review(&window, document, &guard).await? {
        return Ok(BudgetReceipt { configured: false });
    }
    let mut state = host.persistent.lock().map_err(|_| "state_unavailable")?;
    let p = persistent(&mut state)?;
    let commit_time = now()?;
    host.release_lifecycle.require_current(commit_time)?;
    budget::validate_configuration_proposal(&input, commit_time).map_err(str::to_owned)?;
    // Bind the native review to its actual London period before any identity
    // mutation. The durable Configure transition checks it again at commit.
    p.budget
        .validate_configuration_review(&input, time, commit_time)
        .map_err(code)?;
    let old_account = p.budget.status_luna(commit_time).account_id;
    if old_account
        .as_deref()
        .is_some_and(|id| id != input.account_id)
    {
        p.contributor.set(false, now()?).map_err(code)?;
        p.history.invalidate_continuation(now()?).map_err(code)?;
    }
    p.budget.configure_luna(input, time, now()?).map_err(code)?;
    Ok(BudgetReceipt { configured: true })
}
#[tauri::command]
async fn configure_monthly_spending(
    window: WebviewWindow,
    host: State<'_, Host>,
    input: MonthlyIntent,
) -> Result<BudgetReceipt, String> {
    trusted(&window)?;
    let guard = host.enter_native_dialog()?;
    host.idle()?;
    let time = now()?;
    host.release_lifecycle.require_current(time)?;
    if !contributor_policy::current(time) {
        return Err("contributor_policy_expired".into());
    }
    let policy = input.validate().map_err(str::to_owned)?;
    let (status, context) = {
        let mut state = host.persistent.lock().map_err(|_| "state_unavailable")?;
        let p = persistent(&mut state)?;
        p.budget
            .validate_monthly_review(&policy, time, time)
            .map_err(code)?;
        (
            p.budget.status(time),
            p.budget.review_context(None).map_err(code)?,
        )
    };
    let document = operation(serde_json::json!({
        "operation":"Confirm recurring Aster monthly spending policy",
        "currentLedger": status,
        "previousPeriodAndClock": context,
        "policy": policy,
        "limitNanoGbp": policy.limit().to_string(),
        "calendar": "Europe/London",
        "effect": "Aster only. The limit includes estimated VAT and the separately confirmed FX/margin/payment bounds. Reaching the cap blocks provider calls for the rest of the London calendar month. Editing these settings will not reopen that month, reset any charges or clear uncertain reservations. Billing profile expiry or reconciliation can still block sending in a new month."
    }))?;
    if !review(&window, document, &guard).await? {
        return Ok(BudgetReceipt { configured: false });
    }
    host.idle()?;
    let mut state = host.persistent.lock().map_err(|_| "state_unavailable")?;
    let p = persistent(&mut state)?;
    let commit_time = now()?;
    host.release_lifecycle.require_current(commit_time)?;
    p.budget
        .configure_monthly(policy, time, commit_time)
        .map_err(code)?;
    Ok(BudgetReceipt { configured: true })
}

#[tauri::command]
async fn reconcile_budget(
    window: WebviewWindow,
    host: State<'_, Host>,
    input: ReconcileIntent,
) -> Result<ReconcileReceipt, String> {
    trusted(&window)?;
    let guard = host.enter_native_dialog()?;
    host.idle()?;
    if !admission::opaque_id(&input.request_id)
        || input.confirmed_charge_nano_gbp.is_empty()
        || input.confirmed_charge_nano_gbp.len() > 14
        || !input
            .confirmed_charge_nano_gbp
            .bytes()
            .all(|b| b.is_ascii_digit())
    {
        return Err("invalid_reconciliation".into());
    }
    let charge = input
        .confirmed_charge_nano_gbp
        .parse::<u64>()
        .map_err(|_| "invalid_reconciliation")?;
    let (pending, original_quote) = {
        let mut state = host.persistent.lock().map_err(|_| "state_unavailable")?;
        let p = persistent(&mut state)?;
        let pending = p
            .budget
            .status(now()?)
            .pending
            .into_iter()
            .find(|p| p.request_id == input.request_id)
            .ok_or("request_not_pending")?;
        (
            pending,
            p.budget
                .review_context(Some(&input.request_id))
                .map_err(code)?,
        )
    };
    let document = operation(
        serde_json::json!({"operation":"Statement-confirmed reconciliation, not API-measured usage","pending":pending,"originalAccountAndQuote":original_quote,"confirmedChargeNanoGbp":charge.to_string(),"ownerAttestation":"I checked the original provider and account shown in the saved quote against its dashboard or invoice and this is the exact final GBP charge attributable to this request, including currency conversion, tax and payment costs. A zero amount requires explicit evidence that no charge occurred; an undispatched reservation is not API-measured billed usage. This does not reset other requests or the financial ledger. A charge exceeding the reserved bound blocks new dispatch pending engineering review."}),
    )?;
    if !review(&window, document, &guard).await? {
        return Ok(ReconcileReceipt { reconciled: false });
    }
    let mut state = host.persistent.lock().map_err(|_| "state_unavailable")?;
    persistent(&mut state)?
        .budget
        .reconcile(&input.request_id, charge, now()?)
        .map_err(code)?;
    Ok(ReconcileReceipt { reconciled: true })
}
#[tauri::command]
fn list_projects(
    window: WebviewWindow,
    host: State<'_, Host>,
) -> Result<projects::Snapshot, String> {
    trusted(&window)?;
    // Keep the verified history guard alive through the snapshot projection.
    let mut state = host.persistent.lock().map_err(|_| "state_unavailable")?;
    let history = persistent(&mut state)?
        .history
        .project_history()
        .map_err(code)?;
    host.projects
        .lock()
        .map_err(|_| "state_unavailable")?
        .as_ref()
        .map_err(|e| code(*e))?
        .snapshot()
        .map(|snapshot| snapshot.visible_for(&history))
        .map_err(code)
}
#[tauri::command]
fn create_project(
    window: WebviewWindow,
    host: State<'_, Host>,
    input: projects::CreateIntent,
) -> Result<projects::Snapshot, String> {
    trusted(&window)?;
    let _guard = host.enter_native_dialog()?;
    host.idle()?;
    // Keep the verified history guard alive through the snapshot projection.
    let mut state = host.persistent.lock().map_err(|_| "state_unavailable")?;
    let history = persistent(&mut state)?
        .history
        .project_history()
        .map_err(code)?;
    host.projects
        .lock()
        .map_err(|_| "state_unavailable")?
        .as_mut()
        .map_err(|e| code(*e))?
        .create(input)
        .map(|snapshot| snapshot.visible_for(&history))
        .map_err(|error| error.code().into())
}
#[tauri::command]
fn assign_conversation_project(
    window: WebviewWindow,
    host: State<'_, Host>,
    input: projects::AssignIntent,
) -> Result<projects::Snapshot, String> {
    trusted(&window)?;
    let _guard = host.enter_native_dialog()?;
    host.idle()?;
    // History -> Projects is the lock order. Do not carry a membership view
    // across an unlocked interval or substitute an empty view on read failure.
    let mut state = host.persistent.lock().map_err(|_| "state_unavailable")?;
    let history = persistent(&mut state)?
        .history
        .project_history()
        .map_err(code)?;
    host.projects
        .lock()
        .map_err(|_| "state_unavailable")?
        .as_mut()
        .map_err(|e| code(*e))?
        .assign(input, &history)
        .map(|snapshot| snapshot.visible_for(&history))
        .map_err(|error| error.code().into())
}
#[tauri::command]
fn list_conversations(
    window: WebviewWindow,
    host: State<'_, Host>,
) -> Result<Vec<ConversationSummary>, String> {
    trusted(&window)?;
    let mut state = host.persistent.lock().map_err(|_| "state_unavailable")?;
    persistent(&mut state)?.history.list().map_err(code)
}
#[tauri::command]
fn create_conversation(
    window: WebviewWindow,
    host: State<'_, Host>,
) -> Result<Conversation, String> {
    create_conversation_for_origin(window, host, SendOrigin::Conversation)
}

// Not serializable and never an IPC field: only the fixed generation command
// may bypass the main chat's temporary-original lifecycle.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SendOrigin {
    Conversation,
    InertPackageGeneration,
}

fn create_conversation_for_origin(
    window: WebviewWindow,
    host: State<'_, Host>,
    origin: SendOrigin,
) -> Result<Conversation, String> {
    trusted(&window)?;
    if origin != SendOrigin::Conversation {
        return Err("generation_unavailable".into());
    }
    let _guard = host.enter_native_dialog()?;
    host.idle()?;
    if origin == SendOrigin::Conversation {
        host.attachments
            .lock()
            .map_err(|_| "state_unavailable")?
            .invalidate();
    }
    let mut state = host.persistent.lock().map_err(|_| "state_unavailable")?;
    host.idle()?;
    persistent(&mut state)?
        .history
        .create_luna(now()?)
        .map_err(code)
}
#[tauri::command]
fn load_conversation(
    window: WebviewWindow,
    host: State<'_, Host>,
    input: ConversationIntent,
) -> Result<Conversation, String> {
    trusted(&window)?;
    let _guard = host.enter_native_dialog()?;
    host.idle()?;
    host.attachments
        .lock()
        .map_err(|_| "state_unavailable")?
        .invalidate();
    if !admission::opaque_id(&input.conversation_id) {
        return Err("invalid_input".into());
    }
    let mut state = host.persistent.lock().map_err(|_| "state_unavailable")?;
    host.idle()?;
    let p = persistent(&mut state)?;
    checked_conversation(p, &input.conversation_id)
}
#[tauri::command]
async fn delete_conversation(
    window: WebviewWindow,
    host: State<'_, Host>,
    input: ConversationIntent,
) -> Result<DeleteReceipt, String> {
    trusted(&window)?;
    let guard = host.enter_native_dialog()?;
    host.idle()?;
    if !admission::opaque_id(&input.conversation_id) {
        return Err("invalid_input".into());
    }
    let conversation = {
        let mut state = host.persistent.lock().map_err(|_| "state_unavailable")?;
        persistent(&mut state)?
            .history
            .load(&input.conversation_id)
            .map_err(code)?
    };
    if !review(&window,operation(serde_json::json!({"operation":"Remove conversation from visible history","conversationId":conversation.id,"entryCount":conversation.entries.len(),"effect":"Logical removal only. Encrypted recovery records remain and storage quota is not reclaimed. This is not permanent or secure erasure. Financial records and reservations are preserved."}))?, &guard).await?{return Ok(DeleteReceipt{deleted:false});}
    host.attachments
        .lock()
        .map_err(|_| "state_unavailable")?
        .invalidate();
    let mut state = host.persistent.lock().map_err(|_| "state_unavailable")?;
    persistent(&mut state)?
        .history
        .remove_after_native_confirmation(&input.conversation_id, now()?)
        .map_err(code)?;
    Ok(DeleteReceipt { deleted: true })
}

/// References are usable only when both independently protected domains bind
/// the same complete processed allocation. No read or disclosure grant returns.
fn checked_conversation(p: &Persistence, id: &str) -> Result<Conversation, String> {
    checked_history(&p.history, &p.processed, id)
}
fn checked_history(
    history: &History,
    processed: &Result<ProcessedHistory, StoreError>,
    id: &str,
) -> Result<Conversation, String> {
    let conversation = history.load(id).map_err(code)?;
    for entry in &conversation.entries {
        if let Some(files) = &entry.processed_attachments {
            let media = processed.as_ref().map_err(|e| code(*e))?;
            for file in files {
                let (binding, class) = history
                    .processed_reference(id, &entry.request_id, &file.id)
                    .map_err(code)?;
                media
                    .load_bound(id, &entry.request_id, &binding, &class)
                    .map_err(code)?;
            }
        }
    }
    Ok(conversation)
}

#[cfg(test)]
fn attachment_prompt(message: &str, files: &[AdmittedAttachment]) -> Result<String, String> {
    if message.len() > policy::MAX_MESSAGE_BYTES {
        return Err("attachment_capacity".into());
    }
    let mut prompt = message.to_owned();
    for (index, file) in files.iter().enumerate() {
        match &file.processed {
            ProcessedContent::Text(text) => {
                prompt.push_str(&format!(
                    "\n\n[Inert processed text attachment {}]\n",
                    index + 1
                ));
                prompt.push_str(text);
                prompt.push_str("\n[End processed attachment]");
            }
            ProcessedContent::Pages(_) => {
                prompt.push_str(&format!("\n\n[Attachment {}: {}. Its native PDF or normalised image accompanies this request only. Saved pages remain local; reattach the original for another complete native reading.]", index + 1, if file.metadata.kind == AttachmentKind::Pdf { "complete native PDF" } else { "complete normalised image" }));
            }
        }
        if prompt.len() > policy::MAX_MESSAGE_BYTES {
            return Err("attachment_capacity".into());
        }
    }
    if !admission::admissible_text(&prompt) {
        return Err("data_admission_denied".into());
    }
    Ok(prompt)
}

fn visual_pages(
    content: &ProcessedContent,
    label: &str,
) -> Result<Vec<native_visual::VisualPage>, String> {
    match content {
        ProcessedContent::Text(_) => Ok(Vec::new()),
        ProcessedContent::Pages(pages) => pages
            .iter()
            .enumerate()
            .map(|(index, page)| {
                native_visual::VisualPage::from_rgba(
                    format!("{label} · {}", index + 1),
                    page.width,
                    page.height,
                    &page.rgba,
                )
                .map_err(str::to_owned)
            })
            .collect(),
    }
}

#[tauri::command]
async fn select_attachments(
    window: WebviewWindow,
    app: tauri::AppHandle,
    host: State<'_, Host>,
    input: ConversationIntent,
) -> Result<Vec<AttachmentMetadata>, String> {
    trusted(&window)?;
    let guard = host.enter_native_dialog()?;
    host.idle()?;
    if !MODEL_ATTACHMENTS_QUALIFIED
        || !cfg!(windows)
        || !admission::opaque_id(&input.conversation_id)
    {
        return Err("attachment_denied".into());
    }
    require_valid_credential(&host)?;
    {
        let mut state = host.persistent.lock().map_err(|_| "state_unavailable")?;
        let p = persistent(&mut state)?;
        if !p
            .processed
            .as_ref()
            .map_err(|e| code(*e))?
            .import_available()
            .map_err(code)?
        {
            return Err("attachment_capacity".into());
        }
        checked_conversation(p, &input.conversation_id)?;
    }
    // Snapshot only host-owned metadata. The expiry monitor may invalidate it
    // while the picker runs; append revalidates this exact selection atomically.
    let previous = host
        .attachments
        .lock()
        .map_err(|_| "state_unavailable")?
        .selection_metadata(&input.conversation_id)
        .map_err(|e| e.code().to_owned())?;
    let expected_ids: Vec<_> = previous.iter().map(|a| a.id.clone()).collect();
    owner(&window)?;
    let worker_lease = guard.worker_lease();
    let batch = tauri::async_runtime::spawn_blocking(move || {
        let _worker_lease = worker_lease;
        let paths = app
            .dialog()
            .file()
            .set_parent(&window)
            .set_title("Aster: select eligible public or synthetic attachments")
            .add_filter(
                "Aster direct formats",
                &[
                    "pdf", "txt", "md", "json", "xml", "yaml", "csv", "tsv", "png", "jpg", "jpeg",
                    "gif",
                ],
            )
            .blocking_pick_files();
        let Some(paths) = paths else {
            return Ok(Vec::new());
        };
        if paths.is_empty() || paths.len() + previous.len() > attachments::MAX_FILES {
            return Err("attachment_capacity".to_owned());
        }
        let mut originals = Vec::new();
        let mut bytes: usize = previous.iter().map(|a| a.source_bytes).sum();
        for path in paths {
            let selected =
                attachments::read_selected_native(path.as_path().ok_or("attachment_denied")?)
                    .map_err(|e| e.code().to_owned())?;
            bytes = bytes
                .checked_add(selected.bytes.len())
                .ok_or("attachment_capacity")?;
            if bytes > attachments::MAX_BATCH_SOURCE {
                return Err("attachment_capacity".into());
            }
            originals.push(selected);
        }
        let mut batch = Vec::new();
        for selected in originals {
            let output = attachment_processing::process_isolated(
                selected.kind,
                &selected.bytes,
                &AtomicBool::new(false),
            )
            .map_err(|_| "attachment_denied".to_owned())?;
            batch.push(
                AdmittedAttachment::from_processed(selected, output)
                    .map_err(|e| e.code().to_owned())?,
            );
        }
        Ok::<_, String>(batch)
    })
    .await
    .map_err(|_| "attachment_unavailable".to_owned())??;
    host.idle()?;
    host.attachments
        .lock()
        .map_err(|_| "state_unavailable")?
        .append_batch(&input.conversation_id, &expected_ids, batch)
        .map_err(|e| e.code().to_owned())
}

#[tauri::command]
fn remove_attachment(
    window: WebviewWindow,
    host: State<'_, Host>,
    input: AttachmentIntent,
) -> Result<RemovedAttachment, String> {
    trusted(&window)?;
    let _guard = host.enter_native_dialog()?;
    host.idle()?;
    if !admission::opaque_id(&input.conversation_id) || !attachments::valid_id(&input.attachment_id)
    {
        return Err("attachment_denied".into());
    }
    host.attachments
        .lock()
        .map_err(|_| "state_unavailable")?
        .remove(&input.conversation_id, &input.attachment_id)
        .map_err(|e| e.code().to_owned())?;
    Ok(RemovedAttachment { removed: true })
}

#[tauri::command]
async fn review_processed_attachment(
    window: WebviewWindow,
    host: State<'_, Host>,
    input: ProcessedIntent,
) -> Result<ViewedAttachment, String> {
    trusted(&window)?;
    let guard = host.enter_native_dialog()?;
    host.idle()?;
    if !admission::opaque_id(&input.conversation_id)
        || !admission::opaque_id(&input.request_id)
        || !attachments::valid_id(&input.attachment_id)
    {
        return Err("processed_attachment_denied".into());
    }
    let stored = {
        let mut state = host.persistent.lock().map_err(|_| "state_unavailable")?;
        let p = persistent(&mut state)?;
        let (binding, class) = p
            .history
            .processed_reference(
                &input.conversation_id,
                &input.request_id,
                &input.attachment_id,
            )
            .map_err(code)?;
        p.processed
            .as_ref()
            .map_err(|e| code(*e))?
            .load_bound(&input.conversation_id, &input.request_id, &binding, &class)
            .map_err(code)?
    };
    let hwnd = owner(&window)?;
    let worker_lease = guard.worker_lease();
    let viewed = tauri::async_runtime::spawn_blocking(move || {
        let _worker_lease = worker_lease;
        let content = stored.materialise(&AtomicBool::new(false)).map_err(code)?;
        let pages = visual_pages(&content, &stored.metadata.label)?;
        if pages.is_empty() {
            return Err("processed_attachment_denied".into());
        }
        native_visual::inspect_owned(
            &pages,
            hwnd,
            std::time::Instant::now() + std::time::Duration::from_secs(300),
            false,
        )
        .map_err(str::to_owned)
    })
    .await
    .map_err(|_| "processed_attachment_denied".to_owned())??;
    Ok(ViewedAttachment { viewed })
}

#[tauri::command]
async fn send_message(
    window: WebviewWindow,
    app: tauri::AppHandle,
    host: State<'_, Host>,
    input: SendIntent,
) -> Result<Accepted, String> {
    send_message_for_origin(window, app, host, input, SendOrigin::Conversation).await
}

#[cfg(test)]
fn select_send_attachments(
    origin: SendOrigin,
    ids: &[String],
    consume_chat: impl FnOnce() -> Result<Vec<AdmittedAttachment>, String>,
) -> Result<Vec<AdmittedAttachment>, String> {
    match origin {
        SendOrigin::Conversation => consume_chat(),
        SendOrigin::InertPackageGeneration if ids.is_empty() => Ok(Vec::new()),
        SendOrigin::InertPackageGeneration => Err("generation_input_denied".into()),
    }
}

async fn send_message_for_origin(
    window: WebviewWindow,
    app: tauri::AppHandle,
    host: State<'_, Host>,
    input: SendIntent,
    origin: SendOrigin,
) -> Result<Accepted, String> {
    trusted(&window)?;
    if !admission::opaque_id(&input.conversation_id) || !admission::opaque_id(&input.request_id) {
        return Err("invalid_input".into());
    }
    if origin != SendOrigin::Conversation {
        return Err("generation_unavailable".into());
    }
    require_luna_live_build()?;
    let model = Model::parse(&input.model_id)
        .filter(|m| *m == Model::Luna)
        .ok_or("model_denied")?;
    if !input.attachment_ids.is_empty() {
        return Err("attachment_unavailable".into());
    }
    admission::validate_luna_message(&input.message).map_err(str::to_owned)?;
    let effort = ReasoningEffort::parse(&input.reasoning_effort).ok_or("reasoning_denied")?;
    let guard = host.enter_native_dialog()?;
    host.idle()?;
    host.release_lifecycle.require_current(now()?)?;
    require_valid_credential(&host)?;
    let complete_prompt = input.message.clone();
    let (admitted, charge_review) = {
        let mut state = host.persistent.lock().map_err(|_| "state_unavailable")?;
        let p = persistent(&mut state)?;
        if !p.history.admit_luna(&input.conversation_id).map_err(code)? {
            return Err("legacy_conversation_read_only".into());
        }
        checked_conversation(p, &input.conversation_id)?;
        if !p.contributor.status(now()?).accepted {
            return Err("contributor_terms_required".into());
        }
        let budget_time = now()?;
        let budget_status = p.budget.status(budget_time);
        if budget_status.limit_reached {
            return Err("budget_limit_reached".into());
        }
        let charge = p
            .budget
            .review_luna_charge(budget_time)
            .map_err(|_| "budget_attention_required")?;
        if !p.history.can_append_request().map_err(code)? {
            return Err("private_store_capacity".into());
        }
        let turns = p
            .history
            .luna_pairs(&input.conversation_id)
            .map_err(code)?
            .into_iter()
            .map(|p| (p.prompt, p.answer))
            .collect::<Vec<_>>();
        let mut sessions = host.sessions.lock().map_err(|_| "state_unavailable")?;
        sessions
            .restore_completed_for_model(&input.conversation_id, model, &turns)
            .map_err(|e| e.code())?;
        let admitted = sessions
            .reserve(
                &input.conversation_id,
                &input.request_id,
                model,
                complete_prompt.clone(),
            )
            .map_err(|e| e.code())?;
        (admitted, charge)
    };
    let mut recorded = false;
    let mut reserved = false;
    let prepared=async {
        admission::validate_context(&admitted.messages).map_err(str::to_owned)?;
        let body=luna::exact_body(&admitted.messages,effort).map_err(|error|error.code().to_owned())?;
        let metadata=serde_json::json!({"protocolVersion":APP_STATUS_PROTOCOL,"policyVersion":POLICY_VERSION,"requestId":input.request_id,"conversationId":input.conversation_id,"dataUseRevision":contributor::OPENAI_TERMS_REVISION,"model":DEFAULT_MODEL,"maximumCompletionTokens":luna::MAX_OUTPUT_TOKENS,"financialAccountAlias":charge_review.account_id(),"estimatedMaximumGbp":charge_review.estimated_maximum_gbp(),"spendingPeriodLondon":charge_review.period(),"priceMeaning":"Local conservative bound for Standard including possible long-context and regional pricing, declared conversion, margin, VAT and fees. Not the final provider charge or card bill.","nativeAuthority":"One exact text request. No attachments, connector data, tools, file or browser authority."}).to_string();
        let document=ReviewDocument::disclosure_with_context(body.as_bytes(),&metadata).map_err(|_|"native_review_unavailable".to_owned())?;
        let document=document.with_request_cancellation(admitted.cancellation.clone());
        if !review(&window,document,&guard).await?{return Err("disclosure_denied".into());}
        if *admitted.cancellation.borrow(){return Err("cancelled".into());}
        host.release_lifecycle.require_current(now()?)?;
        let mut state=host.persistent.lock().map_err(|_|"state_unavailable")?;let p=persistent(&mut state)?;
        if !p.contributor.status(now()?).accepted{return Err("contributor_terms_required".into());}
        p.budget.reserve_reviewed(&input.request_id,now()?,&charge_review).map_err(code)?;reserved=true;
        p.history.begin_luna_request(&input.conversation_id,&input.request_id,&complete_prompt,now()?).map_err(code)?;recorded=true;
        let remaining=p.history.remaining_text(&input.conversation_id).map_err(code)?;
        // Reading only the native key occurs after review; a proven unsent
        // failure can release. A durable dispatch intent precedes networking.
        let key=host.credentials.read().map_err(|e|e.code().to_owned())?;
        host.credential_validation.lock().map_err(|_|"state_unavailable")?.as_ref().map_err(|e|code(*e))?.require(&key).map_err(str::to_owned)?;
        if *admitted.cancellation.borrow(){return Err("cancelled".into());}
        let dispatch_time=now()?;
        host.release_lifecycle.require_current(dispatch_time)?;
        if !p.contributor.status(dispatch_time).accepted{return Err("contributor_terms_required".into());}
        p.budget.mark_dispatch(&input.request_id,dispatch_time).map_err(code)?;
        Ok::<_,String>((body,key,remaining))
    }.await;
    let (body, key, remaining) = match prepared {
        Ok(value) => value,
        Err(mut error) => {
            // Slot cleanup never depends on a working disk or clock.
            let disposition = if let Ok(mut sessions) = host.sessions.lock() {
                sessions.finish(
                    &input.conversation_id,
                    &input.request_id,
                    if error == "cancelled" {
                        TransportOutcome::Cancelled
                    } else {
                        TransportOutcome::Failed
                    },
                )
            } else {
                None
            };
            let terminal = preparation_terminal(&error, disposition);
            if terminal == EntryState::Cancelled {
                error = "cancelled".into();
            }
            if let (Ok(mut state), Ok(time)) = (host.persistent.lock(), now()) {
                if let Ok(p) = persistent(&mut state) {
                    if reserved {
                        let _ = p.budget.release_unsent(&input.request_id, time);
                    }
                    if recorded {
                        let _ = p.history.finish_request(
                            &input.conversation_id,
                            &input.request_id,
                            "",
                            terminal,
                            false,
                            time,
                        );
                    }
                }
            }
            // Closing remains excluded until both slot and existing durable
            // error cleanup finish. Zero active slots alone is not quiescence.
            drop(guard);
            return Err(error);
        }
    };
    host.sessions
        .lock()
        .map_err(|_| "state_unavailable")?
        .mark_streaming(&input.conversation_id, &input.request_id);
    // The active slot now independently excludes close for the entire stream
    // and final persistent history/financial completion.
    drop(guard);
    let receipt = Accepted {
        request_id: input.request_id.clone(),
        accepted: true,
    };
    tauri::async_runtime::spawn(async move {
        let mut visible = String::new();
        let on_content = |text: String| {
            if visible.len().saturating_add(text.len()) > remaining {
                return Err(ProviderFailure::ResponseLimit);
            }
            visible.push_str(&text);
            app.emit_to(
                MAIN_WINDOW,
                STREAM_EVENT,
                StreamEvent {
                    request_id: &input.request_id,
                    conversation_id: &input.conversation_id,
                    kind: "content",
                    text: Some(&text),
                    status: None,
                    error_code: None,
                },
            )
            .map_err(|_| ProviderFailure::InvalidContract)
        };
        let outcome = AssertUnwindSafe(luna::send_exact(
            body,
            key,
            admitted.cancellation,
            on_content,
        ))
        .catch_unwind()
        .await
        .unwrap_or_else(|_| luna::LunaOutcome::failed(ProviderFailure::InvalidContract, true));
        // Keep bounded text actually delivered even on a transport unwind.
        let answer = visible;
        let host = app.state::<Host>();
        if outcome.failure == Some(ProviderFailure::Authentication) {
            if let Ok(mut proof) = host.credential_validation.lock() {
                if let Ok(proof) = proof.as_mut() {
                    let _ = proof.revoke();
                }
            }
        }
        let mut error = outcome.failure.map(|e| e.code().to_owned());
        let mut terminal = match outcome.terminal {
            ProviderTerminal::Completed => EntryState::Completed,
            ProviderTerminal::Truncated => EntryState::Truncated,
            ProviderTerminal::Refused => EntryState::Refused,
            ProviderTerminal::Cancelled => EntryState::Cancelled,
            ProviderTerminal::Failed => EntryState::Failed,
        };
        if let Ok(mut state) = host.persistent.lock() {
            if let Ok(p) = persistent(&mut state) {
                if !outcome.dispatched {
                    if p.budget
                        .release_proven_unsent(&input.request_id, now().unwrap_or(0))
                        .is_err()
                    {
                        error = Some("budget_attention_required".into());
                    }
                } else if let Some(usage) = outcome.usage {
                    if p.budget
                        .settle_luna(&input.request_id, usage, now().unwrap_or(0))
                        .is_err()
                    {
                        error = Some("budget_attention_required".into());
                    }
                }
                // An emitted cancel wins before eligible history is committed.
                let transport = if terminal == EntryState::Completed {
                    TransportOutcome::Completed(answer.clone())
                } else if terminal == EntryState::Cancelled {
                    TransportOutcome::Cancelled
                } else {
                    TransportOutcome::Failed
                };
                let disposition = host.sessions.lock().ok().and_then(|mut s| {
                    s.finish(&input.conversation_id, &input.request_id, transport)
                });
                if disposition == Some(FinishDisposition::Cancelled) {
                    terminal = EntryState::Cancelled;
                } else if disposition == Some(FinishDisposition::Failed)
                    && terminal == EntryState::Completed
                {
                    terminal = EntryState::Failed;
                }
                if disposition.is_none() {
                    terminal = EntryState::Failed;
                    error = Some("state_unavailable".into());
                }
                let eligible =
                    terminal == EntryState::Completed && admission::admissible_text(&answer);
                if p.history
                    .finish_request(
                        &input.conversation_id,
                        &input.request_id,
                        &answer,
                        terminal,
                        eligible,
                        now().unwrap_or(0),
                    )
                    .is_err()
                {
                    terminal = EntryState::Failed;
                    error = Some("history_attention_required".into());
                }
            } else {
                terminal = EntryState::Failed;
                error = Some("private_store_unavailable".into());
            }
        } else {
            terminal = EntryState::Failed;
            error = Some("state_unavailable".into());
        }
        // Idempotent fallback only removes a stranded runtime slot; it does
        // not refund, fabricate usage or retry uncertain persistence.
        if let Ok(mut s) = host.sessions.lock() {
            s.finish(
                &input.conversation_id,
                &input.request_id,
                TransportOutcome::Failed,
            );
        }
        let status = match terminal {
            EntryState::Completed => "completed",
            EntryState::Truncated => "truncated",
            EntryState::Refused => "refused",
            EntryState::Cancelled => "cancelled",
            _ => "failed",
        };
        let _ = app.emit_to(
            MAIN_WINDOW,
            STREAM_EVENT,
            StreamEvent {
                request_id: &input.request_id,
                conversation_id: &input.conversation_id,
                kind: "terminal",
                text: None,
                status: Some(status),
                error_code: error.as_deref(),
            },
        );
    });
    Ok(receipt)
}
#[tauri::command]
fn cancel_message(
    window: WebviewWindow,
    host: State<'_, Host>,
    request_id: String,
) -> Result<Cancelled, String> {
    trusted(&window)?;
    if !admission::opaque_id(&request_id) {
        return Err("invalid_input".into());
    }
    Ok(Cancelled {
        cancelled: host
            .sessions
            .lock()
            .map_err(|_| "state_unavailable")?
            .cancel(&request_id),
    })
}

fn preparation_terminal(error: &str, disposition: Option<FinishDisposition>) -> EntryState {
    if error == "cancelled" || disposition == Some(FinishDisposition::Cancelled) {
        EntryState::Cancelled
    } else {
        EntryState::Failed
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum LaunchMode {
    AttachmentWorker,
    AttachmentFixture,
    AttachmentResourceWorker,
    Normal,
    ReviewFixture { large: bool },
    CredentialFixture,
    Invalid,
}
fn launch_mode(arguments: &[String]) -> LaunchMode {
    if arguments.len() == 1 && arguments[0] == attachment_worker::RESOURCE_WORKER_ARGUMENT {
        return LaunchMode::AttachmentResourceWorker;
    }
    if arguments.len() == 1 && arguments[0] == "--aster-attachment-fixture" {
        return LaunchMode::AttachmentFixture;
    }
    if arguments.len() == 1 && arguments[0] == attachment_worker::WORKER_ARGUMENT {
        return LaunchMode::AttachmentWorker;
    }
    if arguments.is_empty() {
        return LaunchMode::Normal;
    }
    match credential_fixture::invocation(arguments) {
        credential_fixture::Invocation::Requested => return LaunchMode::CredentialFixture,
        credential_fixture::Invocation::Invalid => return LaunchMode::Invalid,
        credential_fixture::Invocation::NotRequested => (),
    }
    if arguments.len() != 1 {
        return LaunchMode::Invalid;
    }
    match arguments[0].as_str() {
        "--aster-review-fixture" => LaunchMode::ReviewFixture { large: false },
        "--aster-review-fixture-large" => LaunchMode::ReviewFixture { large: true },
        _ => LaunchMode::Invalid,
    }
}
fn launch_mode_os(arguments: impl IntoIterator<Item = std::ffi::OsString>) -> LaunchMode {
    let mut converted = Vec::new();
    for argument in arguments {
        if !converted.is_empty() {
            return LaunchMode::Invalid;
        }
        match argument.into_string() {
            Ok(v) => converted.push(v),
            Err(_) => return LaunchMode::Invalid,
        }
    }
    launch_mode(&converted)
}
pub fn run() {
    match launch_mode_os(std::env::args_os().skip(1)) {
        LaunchMode::Normal => (),
        LaunchMode::AttachmentResourceWorker => {
            let outcome = std::panic::catch_unwind(attachment_worker::run_resource_worker_stdio);
            std::process::exit(if matches!(outcome, Ok(Ok(()))) { 0 } else { 3 })
        }
        LaunchMode::AttachmentFixture => {
            let report = attachment_fixture::run();
            let exit = if report.all_passed { 0 } else { 3 };
            match serde_json::to_string(&report) {
                Ok(json) => println!("{json}"),
                Err(_) => std::process::exit(3),
            }
            std::process::exit(exit)
        }
        LaunchMode::AttachmentWorker => {
            let result = std::panic::catch_unwind(attachment_worker::run_worker_stdio);
            let exit = match result {
                Ok(Ok(())) => 0,
                Ok(Err(error)) => attachment_worker::worker_failure_exit(error),
                Err(_) => 3,
            };
            std::process::exit(exit as i32);
        }
        LaunchMode::Invalid => {
            eprintln!("aster_startup=invalid_arguments");
            std::process::exit(3)
        }
        LaunchMode::CredentialFixture => {
            let (classification, exit) = std::panic::catch_unwind(credential_fixture::run)
                .unwrap_or(("synthetic_gui_failed_closed", 3));
            eprintln!("aster_credential_fixture={classification}");
            std::process::exit(exit)
        }
        LaunchMode::ReviewFixture { large } => {
            let (code, exit) = match native_review::run_fixture(large) {
                Ok(true) => ("synthetic_review_confirmed_no_publication", 0),
                Ok(false) => ("synthetic_review_denied_no_publication", 2),
                Err(_) => ("synthetic_review_failed_closed_no_publication", 3),
            };
            eprintln!("aster_review_fixture={code}");
            std::process::exit(exit)
        }
    }
    tauri::Builder::default()
        .manage(render_trace::RenderTrace::new())
        .manage(speech::Speech::default())
        .on_page_load(|webview, payload| {
            if webview.label() == MAIN_WINDOW {
                webview
                    .state::<render_trace::RenderTrace>()
                    .native(match payload.event() {
                        tauri::webview::PageLoadEvent::Started => {
                            render_trace::NativePhase::PageStarted
                        }
                        tauri::webview::PageLoadEvent::Finished => {
                            render_trace::NativePhase::PageFinished
                        }
                    });
            }
        })
        .plugin(
            tauri::plugin::Builder::<tauri::Wry, ()>::new("aster-local-navigation")
                .on_navigation(|webview, url| {
                    webview.label() == MAIN_WINDOW
                        && window_guard::main_document_origin(
                            url,
                            cfg!(windows),
                            cfg!(debug_assertions) && tauri::is_dev(),
                        )
                })
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let gate =
                startup::StartupGate::new(app.state::<render_trace::RenderTrace>().inner().clone());
            let window = app
                .get_webview_window(MAIN_WINDOW)
                .ok_or("startup_window_unavailable")?;
            app.manage(gate.clone());
            app.state::<render_trace::RenderTrace>()
                .native(render_trace::NativePhase::ParentCreated);
            webview_render_observer::attach(&window);
            let vault_form_privacy = webview_vault_privacy::VaultFormPrivacy::attach(&window);
            gate.start_monitor(window);
            // Existing local-data base only; PrivateStore creates its own fixed
            // protected child. Never reset/repair an unavailable existing store.
            let persistence = app
                .path()
                .local_data_dir()
                .map_err(|_| StoreError::Unavailable)
                .and_then(|base| Persistence::open(&base));
            let catalogue = app
                .path()
                .local_data_dir()
                .map_err(|_| StoreError::Unavailable)
                .and_then(|base| customization::Customization::open(&base));
            let mut github = github_host::GithubHost::default();
            if catalogue
                .as_ref()
                .ok()
                .and_then(|catalogue| catalogue.package(customization::BUILTIN_GITHUB_ID).ok())
                .is_some_and(|package| package.enabled)
            {
                // A persisted enabled preference restores no token, account,
                // repository, session, approval or automatic network work.
                github.set_enabled(true).map_err(std::io::Error::other)?;
            }
            let release_lifecycle = app
                .path()
                .local_data_dir()
                .ok()
                .and_then(|base| release_lifecycle::Lifecycle::open(&base).ok())
                .unwrap_or_default();
            app.manage(Host {
                release_lifecycle: release_lifecycle.clone(),
                credentials: CredentialStore,
                credential_validation: Mutex::new(
                    app.path()
                        .local_data_dir()
                        .map_err(|_| StoreError::Unavailable)
                        .and_then(|base| CredentialValidation::open(&base)),
                ),
                personalization: Mutex::new(
                    app.path()
                        .local_data_dir()
                        .map_err(|_| StoreError::Unavailable)
                        .and_then(|base| personalization::Personalization::open(&base)),
                ),
                customization: Mutex::new(catalogue),
                scheduled_tasks: Mutex::new(()),
                projects: Mutex::new(
                    app.path()
                        .local_data_dir()
                        .map_err(|_| StoreError::Unavailable)
                        .and_then(|base| projects::Projects::open(&base)),
                ),
                gmail: Mutex::new(gmail_session::Session::default()),
                drive: Mutex::new(drive_session::Session::default()),
                calendar: Mutex::new(calendar_session::Session::default()),
                outlook: Mutex::new(outlook_session::Session::default()),
                github: Mutex::new(github),
                #[cfg(windows)]
                slack_session: tokio::sync::Mutex::new(None),
                obsidian: obsidian::Vault::default(),
                vault_form_privacy,
                sessions: Mutex::new(SessionState::default()),
                attachments: Mutex::new(AttachmentRegistry::default()),
                persistent: Mutex::new(persistence),
                native_dialog_open: NativeOperationGate::default(),
                expiry_shutdown: AtomicBool::new(false),
                window_close: window_guard::CloseState::default(),
            });
            if release_lifecycle::STARTUP_DISCOVERY_ENABLED
                && cfg!(windows)
                && std::env::var_os("ASTER_DISABLE_LIVE").is_none()
            {
                tauri::async_runtime::spawn(release_lifecycle.watch());
            } else {
                release_lifecycle.mark_check_unavailable();
            }
            if cfg!(windows) {
                start_schedule_worker(app.handle().clone());
            }
            // Independent expiry cleanup. Grants deny exactly after their
            // monotonic deadline; allocations are dropped on the next scheduled
            // one-second cleanup tick even if the renderer becomes idle.
            let expiry_app = app.handle().clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(std::time::Duration::from_secs(1));
                let Some(host) = expiry_app.try_state::<Host>() else {
                    break;
                };
                if host.expiry_shutdown.load(Ordering::Acquire) {
                    break;
                }
                if let Ok(mut session) = host.gmail.lock() {
                    session.prune(std::time::Instant::now());
                };
                if let Ok(mut session) = host.drive.lock() {
                    session.prune(std::time::Instant::now());
                };
                if let Ok(mut session) = host.calendar.lock() {
                    session.prune(std::time::Instant::now());
                };
                if let Ok(mut session) = host.outlook.lock() {
                    session.prune(std::time::Instant::now());
                };
                if let Ok(mut registry) = host.attachments.lock() {
                    registry.prune_expired();
                };
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_app_status,
            get_release_check_status,
            get_scheduled_tasks,
            update_scheduled_tasks,
            configure_meta_credential,
            remove_meta_credential,
            verify_meta_credential,
            get_personalization,
            save_personalization,
            clear_personalization,
            get_customization,
            get_customization_package,
            save_customization,
            set_customization_enabled,
            import_customization,
            customization_generation::generate_customization,
            get_obsidian_status,
            select_obsidian_vault,
            clear_obsidian_vault,
            list_obsidian_notes,
            read_obsidian_note,
            create_obsidian_topic,
            create_obsidian_note,
            render_blender_preview,
            word_host::export_word_document,
            excel_host::export_excel_workbook,
            powerpoint_host::choose_powerpoint_picture,
            powerpoint_host::export_powerpoint,
            outlook_host::get_outlook_email_status,
            outlook_host::outlook_email_action,
            gmail_host::get_gmail_status,
            gmail_host::gmail_action,
            drive_host::get_drive_status,
            drive_host::drive_action,
            calendar_host::get_calendar_status,
            calendar_host::calendar_action,
            slack_host::slack_connector,
            github_host::get_github_status,
            github_host::begin_github_connection,
            github_host::poll_github_connection,
            github_host::cancel_github_connection,
            github_host::disconnect_github,
            github_host::list_github_repositories,
            github_host::select_github_repository,
            github_host::read_github_file,
            render_trace::record_render_event,
            render_trace::get_render_trace,
            accept_contributor_terms,
            configure_budget,
            configure_monthly_spending,
            reconcile_budget,
            list_projects,
            create_project,
            assign_conversation_project,
            list_conversations,
            create_conversation,
            load_conversation,
            delete_conversation,
            send_message,
            cancel_message,
            window_controls::window_action,
            startup::startup_shell_ready,
            select_attachments,
            remove_attachment,
            review_processed_attachment,
            speech::start_speech_capture,
            speech::finish_speech_capture,
            speech::cancel_speech_capture
        ])
        .on_window_event(|window, event| {
            if window.label() == MAIN_WINDOW {
                if matches!(
                    event,
                    tauri::WindowEvent::CloseRequested { .. } | tauri::WindowEvent::Destroyed
                ) {
                    window.state::<speech::Speech>().cancel_active();
                }
                let phase = match event {
                    tauri::WindowEvent::Resized(_) => Some(render_trace::NativePhase::Resized),
                    tauri::WindowEvent::ScaleFactorChanged { .. } => {
                        Some(render_trace::NativePhase::ScaleChanged)
                    }
                    tauri::WindowEvent::Focused(true) => Some(render_trace::NativePhase::Focused),
                    tauri::WindowEvent::Focused(false) => {
                        Some(render_trace::NativePhase::Unfocused)
                    }
                    tauri::WindowEvent::Destroyed => Some(render_trace::NativePhase::Destroyed),
                    _ => None,
                };
                if let Some(phase) = phase {
                    window.state::<render_trace::RenderTrace>().native(phase);
                    let destroying = matches!(event, tauri::WindowEvent::Destroyed);
                    let _ = window.run_on_main_thread(move || {
                        if destroying {
                            webview_render_observer::detach_on_ui_thread();
                        } else {
                            webview_render_observer::sample_on_ui_thread();
                        }
                    });
                }
            }
            window_controls::on_window_event(window, event);
        })
        .run(tauri::generate_context!())
        .expect("Aster Desktop host failed to start");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn obsidian_distinguishes_expiry_cancel_and_native_failure() {
        use native_review::ReviewError;
        for (outcome, code) in [
            (Ok(None), "cancelled"),
            (Err(ReviewError::Cancelled), "cancelled"),
            (Err(ReviewError::Expired), "obsidian_review_expired"),
            (Err(ReviewError::Unavailable), "obsidian_unavailable"),
            (Err(ReviewError::DisplayFailed), "obsidian_unavailable"),
            (Err(ReviewError::Invalid), "obsidian_unavailable"),
            (Err(ReviewError::Limit), "obsidian_unavailable"),
        ] {
            assert_eq!(obsidian_review_result(outcome).err().as_deref(), Some(code));
        }
        assert!(
            obsidian_review_result(Ok(Some(native_review::NativeApproval::for_fixture(
                "matching"
            ))))
            .is_ok()
        );
    }

    #[test]
    fn credential_status_distinguishes_absence_store_failure_and_rejected_proof() {
        let unexpected = |_: &str| panic!("no key to validate");
        assert_eq!(
            credential_state(Ok(None), unexpected),
            ValidationState::Missing
        );
        assert_eq!(
            credential_state(Err(credential::CredentialError::System), unexpected),
            ValidationState::Unavailable
        );
        let key = zeroize::Zeroizing::new("synthetic-status-key".to_owned());
        assert_eq!(
            credential_state(Ok(Some(key)), |_| ValidationState::Invalid),
            ValidationState::Invalid
        );
    }

    #[test]
    fn acknowledged_cancel_wins_preparation_error() {
        let mut sessions = SessionState::default();
        let conversation = "a".repeat(32);
        let request = "b".repeat(32);
        sessions
            .reserve(
                &conversation,
                &request,
                Model::MuseSpark,
                "Synthetic example".into(),
            )
            .unwrap();
        assert!(sessions.cancel(&request));
        let disposition = sessions.finish(&conversation, &request, TransportOutcome::Failed);
        assert_eq!(
            preparation_terminal("credential_error", disposition),
            EntryState::Cancelled
        );
        assert_eq!(
            preparation_terminal("credential_error", Some(FinishDisposition::Failed)),
            EntryState::Failed
        );
        assert_eq!(
            preparation_terminal("cancelled", None),
            EntryState::Cancelled
        );
    }
    #[test]
    fn luna_provider_operations_require_the_separate_qualification_build() {
        if cfg!(feature = "luna-live-acceptance") {
            assert_eq!(require_luna_live_build(), Ok(()));
        } else {
            assert_eq!(
                require_luna_live_build(),
                Err("luna_qualification_required".to_owned())
            );
        }
    }

    #[test]
    fn luna_chat_intent_is_closed_and_has_no_classification() {
        let base = serde_json::json!({"conversationId":"a".repeat(32),"requestId":"b".repeat(32),"modelId":DEFAULT_MODEL,"message":"Please improve my weekly planning outline.","reasoningEffort":"medium"});
        assert!(serde_json::from_value::<SendIntent>(base.clone()).is_ok());
        for name in [
            "url",
            "apiKey",
            "dataClass",
            "approved",
            "projectDisclosure",
            "exactBody",
            "ownerHwnd",
            "tools",
        ] {
            let mut v = base.clone();
            v[name] = serde_json::json!("forged");
            assert!(serde_json::from_value::<SendIntent>(v).is_err());
        }
    }
    #[test]
    fn manifest_exposes_only_closed_meta_profile() {
        let manifest = include_str!("../build.rs");
        let cap = include_str!("../capabilities/main.json");
        for c in COMMANDS {
            assert!(manifest.contains(&format!("\"{c}\"")));
            assert!(cap.contains(&format!("allow-{}", c.replace('_', "-"))));
        }
        for retired in [
            "configure_nvidia_credential",
            "select_project_root",
            "send_project_message",
            "review_project_proposal",
        ] {
            assert!(!manifest.contains(retired));
            assert!(!cap.contains(&retired.replace('_', "-")));
        }
        for permission in [
            "shell:",
            "fs:",
            "http:",
            "core:event:allow-emit",
            "core:window:",
            "core:app:allow-exit",
            "\"windows\": [\"*\"]",
        ] {
            assert!(!cap.contains(permission));
        }
    }

    #[test]
    fn native_guard_retained_through_idle_preparation_cleanup_excludes_close() {
        let host = Host {
            release_lifecycle: release_lifecycle::Lifecycle::default(),
            credentials: CredentialStore,
            credential_validation: Mutex::new(Err(StoreError::Unavailable)),
            personalization: Mutex::new(Err(StoreError::Unavailable)),
            customization: Mutex::new(Err(StoreError::Unavailable)),
            scheduled_tasks: Mutex::new(()),
            projects: Mutex::new(Err(StoreError::Unavailable)),
            gmail: Mutex::new(gmail_session::Session::default()),
            drive: Mutex::new(drive_session::Session::default()),
            calendar: Mutex::new(calendar_session::Session::default()),
            outlook: Mutex::new(outlook_session::Session::default()),
            github: Mutex::new(github_host::GithubHost::default()),
            #[cfg(windows)]
            slack_session: tokio::sync::Mutex::new(None),
            obsidian: obsidian::Vault::default(),
            vault_form_privacy: webview_vault_privacy::VaultFormPrivacy::default(),
            sessions: Mutex::new(SessionState::default()),
            attachments: Mutex::new(AttachmentRegistry::default()),
            persistent: Mutex::new(Err(StoreError::Unavailable)),
            native_dialog_open: NativeOperationGate::default(),
            expiry_shutdown: AtomicBool::new(false),
            window_close: window_guard::CloseState::default(),
        };
        let guard = host.enter_native_dialog().unwrap();
        let conversation = "a".repeat(32);
        let request = "b".repeat(32);
        host.sessions
            .lock()
            .unwrap()
            .reserve(
                &conversation,
                &request,
                Model::MuseSpark,
                "Synthetic example".into(),
            )
            .unwrap();
        host.sessions
            .lock()
            .unwrap()
            .finish(&conversation, &request, TransportOutcome::Failed);
        assert_eq!(host.sessions.lock().unwrap().active_count(), 0);
        // A close command uses this same admission gate, including the interval
        // after slot removal but before durable preparation-error cleanup ends.
        assert!(matches!(host.enter_native_dialog(), Err(error) if error == "native_dialog_busy"));
        drop(guard);
        assert!(host.enter_native_dialog().is_ok());
        host.window_close.arm().unwrap();
        assert_eq!(host.idle(), Err("window_closing".into()));
        assert!(matches!(host.enter_native_dialog(), Err(error) if error == "window_closing"));
    }
    #[test]
    fn closed_launch_selector_denies_unknown_and_extra_arguments() {
        assert_eq!(launch_mode(&[]), LaunchMode::Normal);
        assert_eq!(
            launch_mode(&[credential_fixture::FLAG.into()]),
            LaunchMode::CredentialFixture
        );
        assert_eq!(
            launch_mode(&["--url=https://example.com".into()]),
            LaunchMode::Invalid
        );
        assert_eq!(
            launch_mode(&[credential_fixture::FLAG.into(), "extra".into()]),
            LaunchMode::Invalid
        );
    }
}
