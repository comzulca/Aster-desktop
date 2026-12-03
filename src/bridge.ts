import type { Bridge, StreamEvent } from './types';
import { validGenerationIntent, validGenerationReceipt } from './generation-ui';
import { validCalendarIntent } from './calendar-ui';

async function callHost<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (typeof window === 'undefined' || !('__TAURI_INTERNALS__' in window)) throw new Error('host_unavailable');
  const { invoke } = await import('@tauri-apps/api/core');
  return invoke<T>(command, args);
}
export const nativeBridge: Bridge = {
  getDriveStatus: () => callHost('get_drive_status'),
  driveAction: input => callHost('drive_action', { input }),
  getCalendarStatus: () => callHost('get_calendar_status'),
  calendarAction: input => { if (!validCalendarIntent(input)) return Promise.reject('calendar_range_invalid'); return callHost('calendar_action', { input }); },
  getGmailStatus: () => callHost('get_gmail_status'),
  gmailAction: input => callHost('gmail_action', { input }),
  getOutlookEmailStatus: () => callHost('get_outlook_email_status'),
  outlookEmailAction: input => callHost('outlook_email_action', { input }),
  choosePowerPointPicture: () => callHost('choose_powerpoint_picture'),
  exportPowerPoint: input => callHost('export_powerpoint', { input }),
  exportExcelWorkbook: input => callHost('export_excel_workbook', { input }),
  exportWordDocument: input => callHost('export_word_document', { input }),
  async subscribeSpeechPhase(callback) {
    if (typeof window === 'undefined' || !('__TAURI_INTERNALS__' in window)) throw new Error('host_unavailable');
    const { listen } = await import('@tauri-apps/api/event');
    const unlisten = await listen<{ sessionId: string; phase: 'recording' | 'transcribing' }>('aster://speech-phase', event => {
      const value = event.payload;
      if (value && Object.keys(value).sort().join('|') === 'phase|sessionId' && typeof value.sessionId === 'string'
          && (value.phase === 'recording' || value.phase === 'transcribing')) callback(value);
    }, { target: 'main' });
    return () => { void Promise.resolve(unlisten()).catch(() => {}); };
  },
  startSpeechCapture: sessionId => callHost('start_speech_capture', { sessionId }),
  finishSpeechCapture: sessionId => callHost('finish_speech_capture', { sessionId }),
  cancelSpeechCapture: sessionId => callHost('cancel_speech_capture', { sessionId }),
  shellReady: input => callHost('startup_shell_ready', { input }),
  recordRenderEvent: input => callHost('record_render_event', { input }),
  getRenderTrace: () => callHost('get_render_trace'),
  selectAttachments: input => callHost('select_attachments', { input }),
  removeAttachment: input => callHost('remove_attachment', { input }),
  viewProcessedAttachment: input => callHost('review_processed_attachment', { input }),
  windowAction: input => callHost('window_action', { input }),
  async subscribeClose(callback) {
    if (typeof window === 'undefined' || !('__TAURI_INTERNALS__' in window)) throw new Error('host_unavailable');
    const { listen } = await import('@tauri-apps/api/event');
    return listen('aster://close-request', () => callback());
  },
  getStatus: () => callHost('get_app_status'),
  getReleaseCheckStatus: () => callHost('get_release_check_status'),
  getScheduledTasks: () => callHost('get_scheduled_tasks'),
  updateScheduledTasks: input => callHost('update_scheduled_tasks', { input }),
  async subscribe(callback) {
    if (typeof window === 'undefined' || !('__TAURI_INTERNALS__' in window)) throw new Error('host_unavailable');
    const { listen } = await import('@tauri-apps/api/event');
    return listen<StreamEvent>('aster://stream', event => callback(event.payload));
  },
  configureCredential: () => callHost('configure_meta_credential'),
  removeCredential: () => callHost('remove_meta_credential'),
  verifyCredential: () => callHost('verify_meta_credential'),
  getObsidianStatus: () => callHost('get_obsidian_status'),
  selectObsidianVault: () => callHost('select_obsidian_vault'),
  clearObsidianVault: () => callHost('clear_obsidian_vault'),
  listObsidianNotes: input => callHost('list_obsidian_notes', { input }),
  readObsidianNote: input => callHost('read_obsidian_note', { input }),
  createObsidianNote: input => callHost('create_obsidian_note', { input }),
  createObsidianTopic: input => callHost('create_obsidian_topic', { input }),
  getPersonalization: () => callHost('get_personalization'),
  savePersonalization: input => callHost('save_personalization', { input }),
  clearPersonalization: input => callHost('clear_personalization', { input }),
  getCustomization: () => callHost('get_customization'),
  getCustomizationPackage: input => callHost('get_customization_package', { input }),
  saveCustomization: input => callHost('save_customization', { input }),
  setCustomizationEnabled: input => callHost('set_customization_enabled', { input }),
  importCustomization: input => callHost('import_customization', { input }),
  async generateCustomization(input) {
    if (!validGenerationIntent(input)) throw new Error('generation_intent_invalid');
    const receipt: unknown = await callHost('generate_customization', { input });
    if (!validGenerationReceipt(receipt, input.requestId)) throw new Error('generation_receipt_unavailable');
    return receipt;
  },
  renderBlenderPreview: () => callHost('render_blender_preview'),
  slackConnector: input => callHost('slack_connector', { input }),
  getGitHubStatus: () => callHost('get_github_status'),
  beginGitHubConnection: () => callHost('begin_github_connection'),
  pollGitHubConnection: () => callHost('poll_github_connection'),
  cancelGitHubConnection: () => callHost('cancel_github_connection'),
  disconnectGitHub: () => callHost('disconnect_github'),
  listGitHubRepositories: () => callHost('list_github_repositories'),
  selectGitHubRepository: input => callHost('select_github_repository', { input }),
  readGitHubFile: input => callHost('read_github_file', { input }),
  acceptContributorTerms: () => callHost('accept_contributor_terms'),
  configureBudget: input => callHost('configure_budget', { input }),
  configureMonthlyBudget: input => callHost('configure_monthly_spending', { input }),
  reconcileBudget: input => callHost('reconcile_budget', { input }),
  listProjects: () => callHost('list_projects'),
  createProject: input => callHost('create_project', { input }),
  assignConversationProject: input => callHost('assign_conversation_project', { input }),
  listConversations: () => callHost('list_conversations'),
  createConversation: () => callHost('create_conversation'),
  loadConversation: input => callHost('load_conversation', { input }),
  deleteConversation: input => callHost('delete_conversation', { input }),
  sendMessage: input => callHost('send_message', { input }),
  cancelMessage: requestId => callHost('cancel_message', { requestId }),
};
