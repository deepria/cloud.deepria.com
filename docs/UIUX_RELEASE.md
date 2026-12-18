# Dark workspace UI

This release applies the selected dark layouts to the existing production API.
It changes no SQL migrations, grants, storage paths, upload chunk sizes, backup
policy, installed CD/monitor code or authentication rules.

- Memos use a focus layout with a left icon/drawer and a right syntax-tool icon.
  Drawers overlay the document without changing its width. CodeMirror keeps one
  Markdown document, IME, selection and undo history; inactive inline syntax is
  decorated without rewriting stored text. Fenced code and complex blocks remain
  source text. HTML and external images are never executed by this editor.
- Syntax items support insert/add/edit/delete and are isolated by account in
  this browser's local storage. The UI explicitly identifies this storage scope;
  these items do not yet synchronize across devices. Existing memo autosave,
  conflict resolution and private draft handling remain in place.
- Tasks use quick add, group chips, inline detail/edit/movement and the existing
  versioned commands. Groups remain the existing flat data model.
- Files use two independently navigated/sorted panes and overlay folder trees.
  Checkbox selection, drag/drop and movement buttons use the same sequential,
  versioned movement path. A lost response retains its request key and must be
  reconciled before a subsequent command. Completed moves are not silently
  rolled back if a later item fails. Name collisions are checked before a batch;
  concurrent changes remain governed by the server. Existing UUID bodies are not
  copied, replaced or renamed by movement.
- Uploads retain the existing fingerprint, bounded 8 MiB chunks, resume keys and
  server verification. A detached progress window can close without aborting an
  active upload. Leaving the file page still stops browser upload; the same file
  can be reselected to resume. Downloads use the browser's native streaming
  mechanism and report request submission rather than fictitious progress or
  successful disk writes. The browser may require permission for multiple downloads.
- Core navigation lazy-loads each workspace so non-memo routes do not load the
  Markdown editor code. The theme and offline fallback default to dark.

The new nested memo/task models remain undecided in the planning document and
are not introduced here. Files retain their existing folder hierarchy. Folder
management, permanent deletion and upload cancellation continue through the
existing APIs. Uploaded file bodies remain excluded from backup.

Validation: lint, strict Vue/TypeScript, production build, npm audit (0 findings),
37 web tests including document integrity/undo, user snippet isolation, pane
selection, ambiguous batch retry and original-folder upload resume. Browser checks used only local fixture
accounts/data: memo source insertion and focus, inline task edit, overlay geometry
(800px memo width unchanged; 607.5px pane width unchanged), and a 390px responsive
viewport without horizontal overflow. This is not a production multi-user or
large-load performance result.

The test-only Vue mount helper currently requires patched transitive formatting
packages via package.json overrides. These are excluded from production bundles;
keep npm audit and the component integration tests when updating them.
