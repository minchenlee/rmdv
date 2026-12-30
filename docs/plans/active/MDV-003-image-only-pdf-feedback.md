# MDV-003 — Explain image-only PDF results

State: submitted
Owner / accountable lead: unassigned
Active writer: none
Created: 2026-07-18
Updated: 2026-12-30

## Outcome

When local PDF extraction succeeds but returns no text, show a clear
OCR-disabled explanation instead of an unexplained blank document.

## Non-goals

- Do not add OCR, cloud processing, document editing, or Windows PDF support.
- Do not treat an extraction error as the same state as a valid image-only PDF.

## Constraints and authority

- PDF extraction remains local and feature-gated behind `pdf`.
- Native text-layer PDFs must retain their current Markdown rendering.
- The message should be accessible and actionable without implying OCR exists.

## Owned and excluded surfaces

- Owned: `src/pdf.rs`, the PDF load path in `src/app/loading.rs`, focused fixtures/tests,
  and user-facing empty-text guidance.
- Excluded: liteparse/PDFium internals, OCR dependencies, packaging, updater,
  and non-PDF empty documents.

## Acceptance evidence

- A successful zero-text extraction produces the named OCR-disabled state.
- Extraction failures retain error semantics; text PDFs and empty Markdown
  files remain unchanged.
- Feature-on tests cover the three states, feature-off builds still compile,
  and relevant app/PDF checks pass.

## Progress

- [x] Confirm `src/pdf.rs` explicitly disables OCR and may return empty text.
- [x] Define the result/state boundary and exact user message.
- [x] Add regressions and implement the smallest change.
- [x] Verify feature-on and no-default-feature paths.

## Decision log

| Date | Decision | Evidence / reason |
| --- | --- | --- |
| 2026-07-18 | Distinguish valid empty extraction from parser failure. | These states require different user guidance and acceptance evidence. |
| 2026-12-30 | `pdf_to_markdown` returns an empty string when no page has text; the reader shows a notice for a PDF with an empty source. | The Markdown output holds an empty code block per page, so it does not tell by itself that nothing was extracted. |
| 2026-12-30 | A PDF with text on some pages keeps its rendering. | Text PDFs stay unchanged by contract. |

## Blockers and escalation

- Escalate if product direction expands from feedback into OCR or external
  processing; that would require a new task and privacy/dependency decisions.

## Final evidence

- Message: "No text in this PDF", why (scans or pictures, no OCR), and a button
  that opens the file in its default app.
- Tests: `pdf::tests` (no text, some text, not a PDF) and
  `a_pdf_without_text_says_so` (the notice, text PDFs, empty Markdown and CSV).
