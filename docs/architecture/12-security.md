# 12. Security and Privacy

| Risk | Mitigation |
|---|---|
| Malicious or huge workbook | guard limits, streaming counters, fuzzing, no macro execution, no external link following |
| ZIP bomb / traversal | ratio and size limits; entries are never extracted to paths taken from the archive |
| XML entity expansion | X-07 confirms parser does not expand custom entities |
| Formula injection in export | all text written with the string API, never the formula API. Re-saving to CSV in Excel can still re-activate such text: warn in Limitations |
| IPC abuse | strict serde types with unknown fields denied, size limits, authorisation by ticket/ids |
| Path traversal | UI never sends paths; native dialogs return tickets; canonicalize and keep inside the project |
| Overwriting a source | export refuses a destination that resolves to a registered source or its hash |
| WebView injection | strict CSP, no remote content, no `dangerouslySetInnerHTML`, no shell/http/fs plugins exposed |
| Temporary files | per-task folder, deleted and swept at start; secure erase is not claimed |
| Sensitive logs | allow-list fields; no cell values, headers or full paths |
| Data at rest | **not encrypted by the app in MVP**; recommend BitLocker. SQLCipher is a later option needing key recovery design |
| Supply chain | lockfiles, cargo-audit, cargo-deny, npm audit in CI; new dependency needs an ADR note |
| Optional AI (later) | separate process, no network, read-only redacted input, output is only a Suggestion; workbook text is data, never instructions |
