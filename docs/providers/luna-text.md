# GPT-6 Luna — current Alpha text contract

Source checkpoint: 2 January 2027, merged main `78c834d3c035656a31aaffaa44015d601089a497`. See the [source and installation checkpoint](../ENGINEERING-STATUS.md#2-january-2027-source-and-installation-checkpoint), [security policy](../../Aster_security.md) and [Alpha acceptance plan](../qa/V0257-ALPHA-CANDIDATE.md). This describes source behaviour, not live provider entitlement or installed Windows acceptance.

## Build profiles and authority

| Profile | Behaviour |
| --- | --- |
| Default engineering Alpha | GPT-6 Luna · Standard is displayed; live chat and real provider key entry are disabled. New chat attachment import is disabled. |
| Separate `luna-live-acceptance` feature | Host-owned Windows text-only acceptance path; separate explicit permission and qualification required. |
| Earlier Meta profile | Historical saved conversations and processed derivatives are locally viewable, not Luna context. Earlier provider/account reservations remain associated with their original identity. |

The native host owns credentials, bounded context, exact disclosure review and spending admission (financial policy 4 / IPC protocol 6). A user-visible model label, successful authentication or an offline fixture does not establish availability, pricing, permissions, account eligibility or billing. Do not use real credentials for default-build QA. No caller-supplied endpoint, fallback, automatic retry, model tools or arbitrary shell/browser/MCP authority is granted.

## Fixed host transport and limits

The authoritative source is [luna.rs](../../src-tauri/src/luna.rs), [policy.rs](../../src-tauri/src/policy.rs), [admission.rs](../../src-tauri/src/admission.rs) and [lib.rs](../../src-tauri/src/lib.rs).

| Item | Source-pinned behaviour |
| --- | --- |
| Model / service tier | `gpt-6-luna` / `default` |
| Fixed endpoint | `https://api.openai.com/v1/responses`; model validation uses `https://api.openai.com/v1/models/gpt-6-luna`. |
| Request options | `store: false`, `stream: false`, `background: false`, `truncation: disabled`; empty tools list, tool choice none, no parallel tool calls. These are request settings, not a provider-wide retention guarantee. |
| Local text admission | At most 32 KiB per user message, 512 KiB cumulative text, at most 20 completed continuation turns; the body allows at most 41 strictly alternating messages. Admission may reject a new send before the body limit. |
| Complete body / response | 768 KiB serialised request; 2 MiB response; 256 KiB visible text; maximum 8,192 output tokens. |
| Usage validation | Input and total usage must be within 1,050,000 tokens, with bounded output and internally consistent usage. This is a receipt-validation and reserve bound, not a local tokenizer or a promise of usable context capacity. |

Full-window context compaction and new attachments are not qualified or enabled. The separate [earlier Meta media transport](transport.md) and [attachment contract](attachments.md) are historical; their larger wire limit is not applicable to Luna. The host must reject invalid or unreviewed requests rather than silently truncate them. Unknown charges remain subject to review and reconciliation; switching aliases or deleting history is not a spending reset.

## Evidence and remaining acceptance

PR #159 passed the five mandatory hosted jobs for its exact test-merge candidate. The default and separate feature-path fixtures are engineering evidence only. The current Alpha is unsigned, and this review did not launch Setup/Aster, enter a key, perform inference, change billing, or run an owner-installed acceptance exercise. Do not imply stable, signed, production, live or full-window qualification.
