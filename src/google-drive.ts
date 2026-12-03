export type DriveStatus =
  | { state: 'disconnected' }
  | { state: 'awaitingBrowser'; expiresIn: number }
  | { state: 'connected'; account: string; expiresIn: number }
  | { state: 'signInFailed'; reason: string };

export type DriveIntent =
  | { kind: 'connect' | 'disconnect' | 'myDrive' }
  | { kind: 'search'; query: string }
  | { kind: 'openFolder' | 'preview'; listId: string; index: number }
  | { kind: 'up' | 'next' | 'previous'; listId: string };

export interface DriveFile {
  name: string;
  kind: 'folder' | 'document' | 'spreadsheet' | 'text' | 'other';
  mimeType: string;
  modifiedTime: string | null;
  sizeBytes: string | null;
  previewAvailable: boolean;
}

export interface DriveListing {
  listId: string;
  location: string;
  files: DriveFile[];
  page: number;
  canUp: boolean;
  hasPrevious: boolean;
  hasNext: boolean;
  incomplete: boolean;
}

export interface DrivePreview {
  file: DriveFile;
  text: string;
  truncated: boolean;
}

export type DriveReply =
  | { kind: 'status'; status: DriveStatus }
  | { kind: 'listing'; listing: DriveListing }
  | { kind: 'preview'; preview: DrivePreview };

const record = (value: unknown): value is Record<string, unknown> =>
  typeof value === 'object' && value !== null && !Array.isArray(value);
const integer = (value: unknown, min: number, max: number) =>
  typeof value === 'number' && Number.isSafeInteger(value) && value >= min && value <= max;
const bounded = (value: unknown, limit: number): value is string =>
  typeof value === 'string' && value.length <= limit;
const kindNames = {
  folder: 'Folder', document: 'Google Docs', spreadsheet: 'Google Sheets', text: 'Text file', other: 'File',
} as const;

const modifiedTime = new Intl.DateTimeFormat('en-GB', { dateStyle: 'medium', timeStyle: 'short' });

export function validDriveStatus(value: unknown): value is DriveStatus {
  if (!record(value)) return false;
  switch (value.state) {
    case 'disconnected': return true;
    case 'awaitingBrowser': return integer(value.expiresIn, 1, 180);
    case 'connected': return integer(value.expiresIn, 1, 3600) && bounded(value.account, 256) &&
      /^[^@\s]+@[^@\s]+$/u.test(value.account);
    case 'signInFailed': return bounded(value.reason, 80) && /^(google|drive)_[a-z_]+$/.test(value.reason);
    default: return false;
  }
}

function validFile(value: unknown): value is DriveFile {
  return record(value) && bounded(value.name, 640) && value.name.length > 0 &&
    typeof value.kind === 'string' && Object.hasOwn(kindNames, value.kind) && bounded(value.mimeType, 120) &&
    (value.modifiedTime === null || bounded(value.modifiedTime, 96)) &&
    (value.sizeBytes === null || (bounded(value.sizeBytes, 20) && /^\d+$/.test(value.sizeBytes))) &&
    typeof value.previewAvailable === 'boolean';
}

export function validDriveReply(value: unknown, intent: DriveIntent): value is DriveReply {
  if (!record(value)) return false;
  if (intent.kind === 'connect' || intent.kind === 'disconnect') {
    return value.kind === 'status' && validDriveStatus(value.status) &&
      value.status.state === (intent.kind === 'connect' ? 'awaitingBrowser' : 'disconnected');
  }
  if (intent.kind === 'preview') {
    return value.kind === 'preview' && record(value.preview) &&
      validFile(value.preview.file) && value.preview.file.previewAvailable &&
      bounded(value.preview.text, 64_000) && typeof value.preview.truncated === 'boolean';
  }
  const page = value.listing;
  return value.kind === 'listing' && record(page) && bounded(page.listId, 20) && /^[1-9]\d*$/.test(page.listId) &&
    bounded(page.location, 640) && integer(page.page, 1, 50) &&
    Array.isArray(page.files) && page.files.length <= 25 && page.files.every(validFile) &&
    ['canUp', 'hasPrevious', 'hasNext', 'incomplete'].every(key => typeof page[key] === 'boolean');
}

export function validDriveQuery(query: string) {
  return Boolean(query.trim()) && Array.from(query).length <= 160 &&
    !/[\p{Cc}\u061c\u200e\u200f\u2028-\u202e\u2066-\u2069]/u.test(query);
}

export function driveFileDetails(file: DriveFile) {
  const details: string[] = [kindNames[file.kind]];
  if (file.modifiedTime) {
    const time = new Date(file.modifiedTime);
    if (!Number.isNaN(time.valueOf())) {
      details.push(modifiedTime.format(time));
    }
  }
  if (file.sizeBytes !== null) {
    const bytes = Number(file.sizeBytes);
    const units = bytes >= 1024 * 1024 ? [1024 * 1024, 'MiB'] as const :
      bytes >= 1024 ? [1024, 'KiB'] as const : [1, 'B'] as const;
    details.push(`${(bytes / units[0]).toLocaleString('en-GB', { maximumFractionDigits: 1 })} ${units[1]}`);
  }
  return details.join(' · ');
}

const errors: Record<string, string> = {
  cancelled: 'The Windows operation was cancelled.',
  connector_preview_disabled: 'This connector is disabled in the default build.',
  drive_host_unavailable: 'Google Drive requires the Aster Windows host.',
  host_unavailable: 'Google Drive requires the Aster Windows host.',
  google_client_file_invalid: 'Select the OAuth client JSON downloaded for a Google Desktop app.',
  google_oauth_unavailable: 'Aster could not start local Google sign-in.',
  google_browser_unavailable: 'Aster could not open Google in the system browser.',
  google_sign_in_declined: 'The Google sign-in was declined.',
  google_sign_in_expired: 'The Google sign-in expired. Connect again to start a new attempt.',
  google_sign_in_rejected: 'Google rejected sign-in. Check the Desktop OAuth client and consent settings.',
  google_authorisation_invalid: 'Google returned an unexpected permission grant.',
  google_callback_limit: 'The local sign-in stopped. Connect again to retry.',
  google_cancelled: 'The Google Drive request was cancelled.',
  drive_cancelled: 'The Google Drive request was cancelled.',
  drive_already_active: 'End the current connection before signing in again.',
  drive_identity_unavailable: 'Aster could not verify the signed-in Drive account.',
  drive_status_invalid: 'The Google Drive session could not be verified.',
  drive_query_invalid: 'Enter a filename prefix of up to 160 characters.',
  drive_not_connected: 'Connect Google Drive before browsing files.',
  drive_reconnect_required: 'Google Drive access expired or was revoked. Connect again.',
  drive_permission_unavailable: 'Google denied this Drive request. Check the account and file permissions.',
  drive_file_unavailable: 'The selected file or folder is no longer available.',
  drive_rate_limited: 'Google is limiting requests. Wait before trying again.',
  google_rate_limited: 'Google is limiting requests. Wait before trying again.',
  google_response_limit: 'This response exceeds the Google Drive preview limit.',
  drive_response_limit: 'This response exceeds the Google Drive preview limit.',
  drive_selection_expired: 'This selection expired. Load the folder or search again.',
  drive_folder_limit: 'This folder is beyond the navigation depth. Search by its name to reach it.',
  drive_preview_unavailable: 'A text preview is unavailable for this file.',
  drive_text_unavailable: 'Google did not return a supported UTF-8 text preview.',
  drive_response_invalid: 'Google Drive returned an unexpected response.',
  busy: 'Wait for the current Aster request to finish.',
  native_dialog_busy: 'Finish the active Windows operation before trying again.',
};

export function driveError(error: unknown) {
  const code = typeof error === 'string' ? error : error instanceof Error ? error.message : '';
  return Object.hasOwn(errors, code) ? errors[code] : 'Google Drive could not complete the request. Try again in a moment.';
}
