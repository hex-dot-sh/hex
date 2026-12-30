//! The language server loop: check an open file, then answer hover, go to
//! definition, references, outline and formatting from that check.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::str::FromStr;

use hex_syntax::format::{self, FormatError};
use hex_syntax::{Diagnostic as HexDiagnostic, Severity, SourceFile, Span};
use hex_types::loader::Mounts;
use hex_types::{
    analyze, complete, definition, document_symbols, file_symbols, hover, inlay_hints, meanings,
    references, rename_target, renames, signature_help, type_definition, Analysis, Edit, Loader,
    ModuleName, ModuleOrigin, NoFiles, PackageLoader, Place, SourceLoc, Symbol,
    SymbolKind as HexSymbolKind,
};
use lsp_server::{Connection, ErrorCode, Message, Notification, ProtocolError, Request, Response};
use lsp_types::notification::{
    DidChangeTextDocument, DidCloseTextDocument, DidOpenTextDocument, Notification as _,
    PublishDiagnostics,
};
use lsp_types::request::{
    CodeActionRequest, Completion, DocumentSymbolRequest, Formatting, GotoDefinition,
    GotoTypeDefinition, HoverRequest, InlayHintRequest, References, Rename, Request as _,
    SignatureHelpRequest, WorkspaceSymbolRequest,
};
use lsp_types::{
    Diagnostic, DiagnosticRelatedInformation, DiagnosticSeverity, DidChangeTextDocumentParams,
    DidCloseTextDocumentParams, DidOpenTextDocumentParams, DocumentFormattingParams,
    DocumentSymbol, DocumentSymbolParams, DocumentSymbolResponse, GotoDefinitionParams,
    GotoDefinitionResponse, Hover, HoverContents, HoverParams, InitializeParams, Location,
    MarkupContent, MarkupKind, OneOf, Position, PublishDiagnosticsParams, Range, ReferenceParams,
    ServerCapabilities, TextDocumentSyncCapability, TextDocumentSyncKind, TextEdit,
    TypeDefinitionProviderCapability, Uri,
};

use crate::pos::{self, Encoding};

/// Serves one editor on standard input and output until it shuts down.
pub fn stdio() -> Result<(), String> {
    let (connection, threads) = Connection::stdio();
    let ran = serve(connection).map_err(|e| e.to_string());
    threads.join().map_err(|e| e.to_string())?;
    ran
}

pub fn serve(connection: Connection) -> Result<(), ProtocolError> {
    let (id, params) = connection.initialize_start()?;
    let params: InitializeParams = serde_json::from_value(params).unwrap_or_default();
    let encoding = negotiate(&params);
    let capabilities = capabilities(encoding);
    connection.initialize_finish(
        id,
        serde_json::json!({
            "capabilities": capabilities,
            "serverInfo": { "name": "hex", "version": env!("CARGO_PKG_VERSION") }
        }),
    )?;

    let mut world = World {
        docs: HashMap::new(),
        encoding,
        roots: workspace_roots(&params),
    };
    for msg in &connection.receiver {
        match msg {
            Message::Request(req) => {
                if connection.handle_shutdown(&req)? {
                    return Ok(());
                }
                world.request(&connection, req);
            }
            Message::Notification(note) => world.notify(&connection, note),
            Message::Response(_) => {}
        }
    }
    Ok(())
}

fn negotiate(params: &InitializeParams) -> Encoding {
    let offered = params
        .capabilities
        .general
        .as_ref()
        .and_then(|general| general.position_encodings.as_ref());
    match offered {
        Some(list) if list.iter().any(|kind| kind.as_str() == "utf-8") => Encoding::Utf8,
        _ => Encoding::Utf16,
    }
}

fn capabilities(encoding: Encoding) -> ServerCapabilities {
    ServerCapabilities {
        position_encoding: Some(encoding.kind()),
        text_document_sync: Some(TextDocumentSyncCapability::Kind(TextDocumentSyncKind::FULL)),
        hover_provider: Some(lsp_types::HoverProviderCapability::Simple(true)),
        definition_provider: Some(OneOf::Left(true)),
        type_definition_provider: Some(TypeDefinitionProviderCapability::Simple(true)),
        references_provider: Some(OneOf::Left(true)),
        document_symbol_provider: Some(OneOf::Left(true)),
        document_formatting_provider: Some(OneOf::Left(true)),
        completion_provider: Some(lsp_types::CompletionOptions {
            // `@` for decorators and the attributes of derives (T411).
            trigger_characters: Some(vec![".".to_string(), ">".to_string(), "@".to_string()]),
            ..lsp_types::CompletionOptions::default()
        }),
        rename_provider: Some(OneOf::Left(true)),
        workspace_symbol_provider: Some(OneOf::Left(true)),
        code_action_provider: Some(lsp_types::CodeActionProviderCapability::Simple(true)),
        inlay_hint_provider: Some(OneOf::Left(true)),
        signature_help_provider: Some(lsp_types::SignatureHelpOptions {
            trigger_characters: Some(vec!["(".to_string(), ",".to_string()]),
            retrigger_characters: Some(vec!["~".to_string()]),
            ..lsp_types::SignatureHelpOptions::default()
        }),
        ..ServerCapabilities::default()
    }
}

struct Doc {
    uri: Uri,
    path: Option<PathBuf>,
    version: i32,
    text: String,
    analysis: Analysis,
    /// Files that received diagnostics for this check, so the next check
    /// can clear a file that no longer has any.
    published: Vec<Uri>,
}

struct World {
    docs: HashMap<String, Doc>,
    encoding: Encoding,
    /// The workspace folders, searched by rename and workspace symbols.
    roots: Vec<PathBuf>,
}

impl World {
    fn request(&mut self, connection: &Connection, req: Request) {
        let id = req.id.clone();
        let method = req.method.clone();
        let result = match method.as_str() {
            HoverRequest::METHOD => self.hover(req),
            GotoDefinition::METHOD => self.goto(req, false),
            GotoTypeDefinition::METHOD => self.goto(req, true),
            References::METHOD => self.refs(req),
            DocumentSymbolRequest::METHOD => self.symbols(req),
            Formatting::METHOD => self.format(req),
            Completion::METHOD => self.completion(req),
            SignatureHelpRequest::METHOD => self.signature(req),
            Rename::METHOD => self.rename(req),
            WorkspaceSymbolRequest::METHOD => self.workspace_symbols(req),
            CodeActionRequest::METHOD => self.code_actions(req),
            InlayHintRequest::METHOD => self.inlay(req),
            _ => {
                let _ = connection
                    .sender
                    .send(Response::new_err(id, ErrorCode::MethodNotFound as i32, method).into());
                return;
            }
        };
        match result {
            Ok(value) => {
                let _ = connection.sender.send(Response::new_ok(id, value).into());
            }
            Err(message) => {
                let _ = connection
                    .sender
                    .send(Response::new_err(id, ErrorCode::InvalidParams as i32, message).into());
            }
        }
    }

    fn notify(&mut self, connection: &Connection, note: Notification) {
        let method = note.method.clone();
        match method.as_str() {
            DidOpenTextDocument::METHOD => {
                if let Ok(params) = note.extract::<DidOpenTextDocumentParams>(&method) {
                    self.open(connection, params);
                }
            }
            DidChangeTextDocument::METHOD => {
                if let Ok(params) = note.extract::<DidChangeTextDocumentParams>(&method) {
                    self.change(connection, params);
                }
            }
            DidCloseTextDocument::METHOD => {
                if let Ok(params) = note.extract::<DidCloseTextDocumentParams>(&method) {
                    self.close(connection, params);
                }
            }
            _ => {}
        }
    }

    fn open(&mut self, connection: &Connection, params: DidOpenTextDocumentParams) {
        let item = params.text_document;
        let path = path_of(&item.uri);
        let mut open = open_texts(&self.docs);
        if let Some(path) = &path {
            open.insert(key_path(path), item.text.clone());
        }
        let analysis = check_file(path.as_deref(), &item.text, &open);
        let uri = item.uri.clone();
        self.docs.insert(
            uri.as_str().to_string(),
            Doc {
                uri: item.uri,
                path,
                version: item.version,
                text: item.text,
                analysis,
                published: Vec::new(),
            },
        );
        self.publish(connection, &uri);
    }

    fn change(&mut self, connection: &Connection, params: DidChangeTextDocumentParams) {
        let uri = params.text_document.uri.clone();
        let Some(doc) = self.docs.get_mut(uri.as_str()) else {
            return;
        };
        doc.version = params.text_document.version;
        for change in &params.content_changes {
            match change.range {
                None => doc.text = change.text.clone(),
                Some(range) => {
                    let start = pos::position_to_offset(&doc.text, range.start, self.encoding);
                    let end = pos::position_to_offset(&doc.text, range.end, self.encoding);
                    let start = (start as usize).min(doc.text.len());
                    let end = (end as usize).min(doc.text.len()).max(start);
                    doc.text.replace_range(start..end, &change.text);
                }
            }
        }
        self.recheck(connection, uri);
    }

    fn close(&mut self, connection: &Connection, params: DidCloseTextDocumentParams) {
        let Some(doc) = self.docs.remove(params.text_document.uri.as_str()) else {
            return;
        };
        for uri in doc.published {
            send_diagnostics(connection, uri, None, Vec::new());
        }
    }

    /// Checks `uri` again. Other open files are the text the editor has,
    /// and files it has not opened are read from disk.
    fn recheck(&mut self, connection: &Connection, uri: Uri) {
        let open = open_texts(&self.docs);
        let Some(doc) = self.docs.get(uri.as_str()) else {
            return;
        };
        let path = doc.path.clone();
        let text = doc.text.clone();
        let analysis = check_file(path.as_deref(), &text, &open);
        if let Some(doc) = self.docs.get_mut(uri.as_str()) {
            doc.analysis = analysis;
        }
        self.publish(connection, &uri);
    }

    fn publish(&mut self, connection: &Connection, uri: &Uri) {
        let reports = self.reports(uri);
        let previous = self
            .docs
            .get(uri.as_str())
            .map(|doc| doc.published.clone())
            .unwrap_or_default();
        let mut next = Vec::new();
        for (file_uri, diagnostics) in reports {
            let version = self.version_of(&file_uri);
            send_diagnostics(connection, file_uri.clone(), version, diagnostics);
            next.push(file_uri);
        }
        for old in previous.iter().filter(|old| !next.contains(old)) {
            send_diagnostics(connection, old.clone(), self.version_of(old), Vec::new());
        }
        if let Some(doc) = self.docs.get_mut(uri.as_str()) {
            doc.published = next;
        }
    }

    fn reports(&self, uri: &Uri) -> Vec<(Uri, Vec<Diagnostic>)> {
        let Some(doc) = self.docs.get(uri.as_str()) else {
            return Vec::new();
        };
        let mut by_file: HashMap<u32, Vec<&HexDiagnostic>> = HashMap::new();
        for diagnostic in &doc.analysis.diagnostics {
            let file = doc
                .analysis
                .file_of(diagnostic.primary.span.start)
                .unwrap_or(0);
            by_file.entry(file).or_default().push(diagnostic);
        }
        // The open file is always published, so a fixed error clears.
        by_file.entry(0).or_default();
        let mut out = Vec::new();
        for (file, diagnostics) in by_file {
            let Some(uri) = self.uri_for(doc, file) else {
                continue;
            };
            let diagnostics = diagnostics
                .iter()
                .map(|diagnostic| self.lsp_diagnostic(doc, file, diagnostic))
                .collect();
            out.push((uri, diagnostics));
        }
        out
    }

    fn lsp_diagnostic(&self, doc: &Doc, file: u32, diagnostic: &HexDiagnostic) -> Diagnostic {
        let source = doc.analysis.source(file).unwrap_or(&doc.analysis.file);
        let mut message = if diagnostic.primary.message.is_empty() {
            diagnostic.message.clone()
        } else {
            format!("{}\n{}", diagnostic.message, diagnostic.primary.message)
        };
        if let Some(help) = &diagnostic.help {
            message.push_str("\nhelp: ");
            message.push_str(help);
        }
        let related = diagnostic
            .secondary
            .iter()
            .filter_map(|label| {
                let file = doc.analysis.file_of(label.span.start)?;
                let uri = self.uri_for(doc, file)?;
                let source = doc.analysis.source(file)?;
                Some(DiagnosticRelatedInformation {
                    location: Location::new(uri, span_range(source, label.span, self.encoding)),
                    message: label.message.clone(),
                })
            })
            .collect::<Vec<_>>();
        Diagnostic {
            range: span_range(source, diagnostic.primary.span, self.encoding),
            severity: Some(match diagnostic.severity {
                Severity::Error => DiagnosticSeverity::ERROR,
                Severity::Warning => DiagnosticSeverity::WARNING,
            }),
            source: Some("hex".to_string()),
            message,
            related_information: if related.is_empty() {
                None
            } else {
                Some(related)
            },
            ..Diagnostic::default()
        }
    }

    fn hover_markdown(hover: &hex_types::Hover) -> String {
        let mut value = format!("```hex\n{}\n```", hover.text);
        // On a module name: what the name stands for in this package.
        if let Some(origin) = &hover.origin {
            value.push_str("\n\n");
            value.push_str(origin);
        }
        if let Some(doc) = &hover.doc {
            value.push_str("\n\n");
            value.push_str(doc);
        }
        value
    }

    /// Every `.hex` file to search, with its text: the open copy, or the
    /// one on disk. The workspace folders, and the package of `extra`.
    fn workspace_files(&self, extra: Option<&Path>) -> Vec<(PathBuf, String)> {
        let mut roots = self.roots.clone();
        if let Some(dir) = extra.and_then(package_dir) {
            // A package of a workspace is opened with every member of it
            // (T188): a name is found, and renamed, in all of them.
            let mut dirs = vec![dir.clone()];
            if let Ok(Some(workspace)) = hex_types::manifest::find_workspace(&dir) {
                dirs.extend(workspace.members.iter().map(|member| member.dir.clone()));
            }
            for dir in dirs {
                if !roots.iter().any(|root| dir.starts_with(root)) {
                    roots.push(dir);
                }
            }
        }
        let open = open_texts(&self.docs);
        let mut paths = Vec::new();
        for root in &roots {
            hex_files(root, &mut paths, 0);
        }
        paths.sort();
        paths.dedup();
        paths
            .into_iter()
            .filter_map(|path| {
                let key = key_path(&path);
                let text = match open.get(&key).or_else(|| open.get(&path)) {
                    Some(text) => text.clone(),
                    None => std::fs::read_to_string(&path).ok()?,
                };
                Some((path, text))
            })
            .collect()
    }

    /// Renames the definition at the cursor and all its uses, in every
    /// file of the workspace and of the packages it uses (T115). It is
    /// refused when a file would have more errors with the new name, or a
    /// name in it another meaning.
    // `WorkspaceEdit` keys its changes by `Uri`, which clippy calls mutable.
    #[allow(clippy::mutable_key_type)]
    fn rename(&self, req: Request) -> Result<serde_json::Value, String> {
        let (_, params) = extract::<lsp_types::RenameParams>(req)?;
        let at = params.text_document_position;
        let new_name = params.new_name;
        let (target, path) = self
            .with_doc(&at.text_document.uri, |doc| {
                let offset = offset_in(doc, at.position, self.encoding);
                rename_target(&doc.analysis, offset).map(|target| (target, doc.path.clone()))
            })
            .ok_or("this file is not open")??;
        valid_rename(&target.name, &new_name)?;
        let open = open_texts(&self.docs);
        let mut edits: BTreeMap<PathBuf, BTreeMap<u32, Edit>> = BTreeMap::new();
        // The files the rename reaches, with the errors they have now.
        let mut reached = Vec::new();
        for (file, text) in self.workspace_files(path.as_deref()) {
            let analysis = check_file(Some(&file), &text, &open);
            let found = renames(&analysis, &target.place, &new_name);
            if !found.is_empty() {
                let before = (error_messages(&analysis), meanings(&analysis));
                reached.push((file, text, before));
            }
            for edit in found {
                let of_file = edits.entry(key_path(Path::new(&edit.place.file)));
                of_file.or_default().insert(edit.place.span.start, edit);
            }
        }
        let mut changes: HashMap<Uri, Vec<TextEdit>> = HashMap::new();
        let mut renamed = open.clone();
        for (path, edits) in &edits {
            let mut text = match open.get(path) {
                Some(text) => text.clone(),
                None => std::fs::read_to_string(path).unwrap_or_default(),
            };
            let file = SourceFile::new(path.display().to_string(), text.clone());
            for edit in edits.values().rev() {
                let range = edit.place.span.start as usize..edit.place.span.end as usize;
                // The file may have changed on disk since it was checked.
                if text.get(range.clone()).is_some() {
                    text.replace_range(range, &edit.text);
                }
            }
            renamed.insert(path.clone(), text);
            let Some(uri) = self.uri_of_path(path).or_else(|| file_uri(path)) else {
                continue;
            };
            let text_edits = edits.values().map(|edit| TextEdit {
                range: span_range(&file, edit.place.span, self.encoding),
                new_text: edit.text.clone(),
            });
            changes.insert(uri, text_edits.collect());
        }
        let edits: HashMap<&str, &BTreeMap<u32, Edit>> = (edits.values())
            .filter_map(|edits| Some((edits.values().next()?.place.file.as_str(), edits)))
            .collect();
        for (file, text, (errors, meant)) in reached {
            let text = renamed.get(&key_path(&file)).unwrap_or(&text);
            let analysis = check_file(Some(&file), text, &renamed);
            let refused = |file: &Path, why: String| {
                let file = file.file_name().unwrap_or_default().to_string_lossy();
                let name = &target.name;
                Err(format!(
                    "`{name}` cannot become `{new_name}`: `{file}` {why}"
                ))
            };
            let after = error_messages(&analysis);
            if after.len() > errors.len() {
                let new = after.iter().find(|message| !errors.contains(message));
                let new = new.unwrap_or(&after[0]);
                return refused(&file, format!("would have the error \"{new}\""));
            }
            if let Some(place) = changed_meaning(&meant, &meanings(&analysis), &edits) {
                let why = format!("has another `{new_name}`, and one would be taken for the other");
                return refused(Path::new(&place.file), why);
            }
        }
        json(Some(lsp_types::WorkspaceEdit {
            changes: Some(changes),
            ..lsp_types::WorkspaceEdit::default()
        }))
    }

    /// The items of every workspace file whose name contains the query.
    fn workspace_symbols(&self, req: Request) -> Result<serde_json::Value, String> {
        let (_, params) = extract::<lsp_types::WorkspaceSymbolParams>(req)?;
        let query = params.query.to_lowercase();
        let mut out = Vec::new();
        for (path, text) in self.workspace_files(None) {
            let Some(uri) = file_uri(&path) else {
                continue;
            };
            let file = SourceFile::new(path.display().to_string(), text);
            let mut stack: Vec<(Symbol, Option<String>)> =
                file_symbols(&file).into_iter().map(|s| (s, None)).collect();
            while let Some((symbol, container)) = stack.pop() {
                if symbol.name.to_lowercase().contains(&query) {
                    #[allow(deprecated)]
                    out.push(lsp_types::SymbolInformation {
                        name: symbol.name.clone(),
                        kind: lsp_kind(symbol.kind),
                        tags: None,
                        deprecated: None,
                        location: Location::new(
                            uri.clone(),
                            span_range(&file, symbol.selection, self.encoding),
                        ),
                        container_name: container.clone(),
                    });
                }
                for child in symbol.children {
                    stack.push((child, Some(symbol.name.clone())));
                }
            }
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        out.truncate(500);
        json(Some(lsp_types::WorkspaceSymbolResponse::Flat(out)))
    }

    /// The quick fixes of the diagnostics in the range: only those whose
    /// fix is certain (T115).
    #[allow(clippy::mutable_key_type)]
    fn code_actions(&self, req: Request) -> Result<serde_json::Value, String> {
        let (_, params) = extract::<lsp_types::CodeActionParams>(req)?;
        let actions = self.with_doc(&params.text_document.uri, |doc| {
            let start = offset_in(doc, params.range.start, self.encoding);
            let end = offset_in(doc, params.range.end, self.encoding);
            let mut out = Vec::new();
            for diagnostic in &doc.analysis.diagnostics {
                let span = diagnostic.primary.span;
                if !doc.analysis.file.contains(span.start) || span.end < start || span.start > end {
                    continue;
                }
                for fix in diagnostic.fixes() {
                    let mut changes: HashMap<Uri, Vec<TextEdit>> = HashMap::new();
                    for (span, text) in &fix.edits {
                        let Some(file) = doc.analysis.file_of(span.start) else {
                            continue;
                        };
                        let (Some(uri), Some(source)) =
                            (self.uri_for(doc, file), doc.analysis.source(file))
                        else {
                            continue;
                        };
                        changes.entry(uri).or_default().push(TextEdit {
                            range: span_range(source, *span, self.encoding),
                            new_text: text.clone(),
                        });
                    }
                    out.push(lsp_types::CodeActionOrCommand::CodeAction(
                        lsp_types::CodeAction {
                            title: fix.title.clone(),
                            kind: Some(lsp_types::CodeActionKind::QUICKFIX),
                            diagnostics: Some(vec![self.lsp_diagnostic(doc, 0, diagnostic)]),
                            edit: Some(lsp_types::WorkspaceEdit {
                                changes: Some(changes.into_iter().collect()),
                                ..lsp_types::WorkspaceEdit::default()
                            }),
                            is_preferred: Some(true),
                            ..lsp_types::CodeAction::default()
                        },
                    ));
                }
            }
            out
        });
        json(actions)
    }

    /// The inferred types of the names in the range (T115).
    fn inlay(&self, req: Request) -> Result<serde_json::Value, String> {
        let (_, params) = extract::<lsp_types::InlayHintParams>(req)?;
        let hints = self.with_doc(&params.text_document.uri, |doc| {
            let start = offset_in(doc, params.range.start, self.encoding);
            let end = offset_in(doc, params.range.end, self.encoding);
            inlay_hints(&doc.analysis, start, end)
                .into_iter()
                .map(|hint| lsp_types::InlayHint {
                    position: pos::offset_to_position(&doc.text, hint.offset, self.encoding),
                    label: lsp_types::InlayHintLabel::String(hint.label),
                    kind: Some(lsp_types::InlayHintKind::TYPE),
                    text_edits: None,
                    tooltip: None,
                    padding_left: None,
                    padding_right: None,
                    data: None,
                })
                .collect::<Vec<_>>()
        });
        json(hints)
    }

    /// Names at the cursor (T114), from the text as it is now.
    fn completion(&self, req: Request) -> Result<serde_json::Value, String> {
        let (_, params) = extract::<lsp_types::CompletionParams>(req)?;
        let at = params.text_document_position;
        let open = open_texts(&self.docs);
        let items = self.with_doc(&at.text_document.uri, |doc| {
            let offset = offset_in(doc, at.position, self.encoding);
            let name = doc.analysis.file.name().to_string();
            let mut loader = loader_for(doc.path.as_deref(), &open);
            let modules = module_names(&mut loader);
            complete(&doc.text, offset, &name, &mut loader, &modules)
                .into_iter()
                .map(|item| lsp_types::CompletionItem {
                    label: item.label,
                    kind: Some(completion_kind(item.kind)),
                    detail: item.detail,
                    insert_text: Some(item.insert),
                    ..lsp_types::CompletionItem::default()
                })
                .collect::<Vec<_>>()
        });
        json(items.map(lsp_types::CompletionResponse::Array))
    }

    /// The call around the cursor and its parameter (T114).
    fn signature(&self, req: Request) -> Result<serde_json::Value, String> {
        let (_, params) = extract::<lsp_types::SignatureHelpParams>(req)?;
        let at = params.text_document_position_params;
        let open = open_texts(&self.docs);
        let help = self.with_doc(&at.text_document.uri, |doc| {
            let offset = offset_in(doc, at.position, self.encoding);
            let name = doc.analysis.file.name().to_string();
            let mut loader = loader_for(doc.path.as_deref(), &open);
            signature_help(&doc.text, offset, &name, &mut loader).map(|help| {
                let parameters = help
                    .params
                    .iter()
                    .map(|(start, end)| lsp_types::ParameterInformation {
                        label: lsp_types::ParameterLabel::Simple(
                            help.label[*start as usize..*end as usize].to_string(),
                        ),
                        documentation: None,
                    })
                    .collect();
                lsp_types::SignatureHelp {
                    signatures: vec![lsp_types::SignatureInformation {
                        label: help.label.clone(),
                        documentation: None,
                        parameters: Some(parameters),
                        active_parameter: help.active.map(|i| i as u32),
                    }],
                    active_signature: Some(0),
                    active_parameter: help.active.map(|i| i as u32),
                }
            })
        });
        json(help.flatten())
    }

    fn hover(&self, req: Request) -> Result<serde_json::Value, String> {
        let (_, params) = extract::<HoverParams>(req)?;
        let value = self.with_doc(
            &params.text_document_position_params.text_document.uri,
            |doc| {
                let offset = offset_in(
                    doc,
                    params.text_document_position_params.position,
                    self.encoding,
                );
                hover(&doc.analysis, offset).map(|hover| Hover {
                    contents: HoverContents::Markup(MarkupContent {
                        kind: MarkupKind::Markdown,
                        value: Self::hover_markdown(&hover),
                    }),
                    range: Some(span_range(&doc.analysis.file, hover.span, self.encoding)),
                })
            },
        );
        json(value)
    }

    fn goto(&self, req: Request, type_def: bool) -> Result<serde_json::Value, String> {
        let (_, params) = extract::<GotoDefinitionParams>(req)?;
        let value = self.with_doc(
            &params.text_document_position_params.text_document.uri,
            |doc| {
                let offset = offset_in(
                    doc,
                    params.text_document_position_params.position,
                    self.encoding,
                );
                let loc = if type_def {
                    type_definition(&doc.analysis, offset)
                } else {
                    definition(&doc.analysis, offset)
                };
                loc.and_then(|loc| self.location(doc, loc))
                    .map(GotoDefinitionResponse::Scalar)
            },
        );
        json(value)
    }

    fn refs(&self, req: Request) -> Result<serde_json::Value, String> {
        let (_, params) = extract::<ReferenceParams>(req)?;
        let include = params.context.include_declaration;
        let value = self.with_doc(&params.text_document_position.text_document.uri, |doc| {
            let offset = offset_in(doc, params.text_document_position.position, self.encoding);
            let locs: Vec<Location> = references(&doc.analysis, offset, include)
                .iter()
                .filter_map(|loc| self.location(doc, *loc))
                .collect();
            if locs.is_empty() {
                None
            } else {
                Some(locs)
            }
        });
        json(value)
    }

    fn symbols(&self, req: Request) -> Result<serde_json::Value, String> {
        let (_, params) = extract::<DocumentSymbolParams>(req)?;
        let value = self.with_doc(&params.text_document.uri, |doc| {
            let symbols = document_symbols(&doc.analysis)
                .iter()
                .map(|symbol| lsp_symbol(&doc.analysis.file, symbol, self.encoding))
                .collect();
            DocumentSymbolResponse::Nested(symbols)
        });
        json(value)
    }

    fn format(&self, req: Request) -> Result<serde_json::Value, String> {
        let (_, params) = extract::<DocumentFormattingParams>(req)?;
        let edits = self.with_doc(&params.text_document.uri, |doc| {
            format_edits(&doc.text, self.encoding)
        });
        json(edits)
    }

    fn with_doc<T>(&self, uri: &Uri, f: impl FnOnce(&Doc) -> T) -> Option<T> {
        self.docs.get(uri.as_str()).map(f)
    }

    fn location(&self, doc: &Doc, loc: SourceLoc) -> Option<Location> {
        let source = doc.analysis.source(loc.file)?;
        let uri = self.uri_for(doc, loc.file)?;
        Some(Location::new(
            uri,
            span_range(source, loc.span, self.encoding),
        ))
    }

    fn uri_for(&self, doc: &Doc, file: u32) -> Option<Uri> {
        if file == 0 {
            return Some(doc.uri.clone());
        }
        let name = doc.analysis.file_name(file)?;
        if doc.analysis.resolution.stdlib_files.contains(&file) {
            // In the source tree the open file is in, or else in the one
            // this `hex` was built from.
            let path = (doc.path.as_ref())
                .and_then(|start| stdlib_path(start, name))
                .or_else(|| hex_types::stdlib::source_path(name))?;
            return file_uri(&path);
        }
        let path = PathBuf::from(name);
        self.uri_of_path(&path)
    }

    fn uri_of_path(&self, path: &Path) -> Option<Uri> {
        let key = key_path(path);
        for doc in self.docs.values() {
            if doc
                .path
                .as_ref()
                .is_some_and(|open| key_path(open) == key || open == path)
            {
                return Some(doc.uri.clone());
            }
        }
        if path.is_file() {
            file_uri(path)
        } else {
            None
        }
    }

    fn version_of(&self, uri: &Uri) -> Option<i32> {
        self.docs.get(uri.as_str()).map(|doc| doc.version)
    }
}

fn check_file(path: Option<&Path>, text: &str, open: &HashMap<PathBuf, String>) -> Analysis {
    let name = path
        .map(|path| path.display().to_string())
        .unwrap_or_else(|| "untitled.hex".to_string());
    // A stdlib template is checked as the module of its first type.
    let text =
        hex_types::stdlib::template_instance(&name, text).unwrap_or_else(|| text.to_string());
    let file = SourceFile::new(name, text);
    match path {
        Some(_) => analyze(file, &mut loader_for(path, open)),
        None => analyze(file, &mut NoFiles),
    }
}

/// The modules the file at `path` loads: those of its package, the
/// editor's open copies first, and what its package's `hex.toml` names.
/// A file that is in no package has the files beside it, and none of a
/// folder below, as when it is built.
fn loader_for<'a>(path: Option<&Path>, open: &'a HashMap<PathBuf, String>) -> OpenLoader<'a> {
    let (root, in_package) = (path.map(module_root)).unwrap_or_else(|| (PathBuf::from("."), false));
    let mut modules = match (path, in_package) {
        (Some(path), true) => PackageLoader::new(root, &mounts_of(path)),
        _ => PackageLoader::beside(root),
    };
    // A file the editor has open is a module before it is saved.
    let shown = key_path(&modules.root);
    for file in open.keys() {
        let name = file.strip_prefix(&shown).ok().and_then(Path::to_str);
        if let Some(name) = name.filter(|name| name.ends_with(".hex")) {
            let folders: Vec<&str> = name.split(['/', '\\']).collect();
            let hidden = (folders.iter().rev().skip(1))
                .any(|folder| folder.starts_with('.') || *folder == "target");
            let seen = in_package || folders.len() == 1;
            if seen && !hidden && !Path::new(file).is_file() {
                modules.modules().insert(&folders.join("/"));
            }
        }
    }
    OpenLoader { modules, open }
}

/// Where the modules of the file at `path` are, and whether that is a
/// package: the `src/` of its package when the file is in it, in whatever
/// folder, and the file's own folder otherwise. Only a package's `src/`
/// is read with the folders below it.
fn module_root(path: &Path) -> (PathBuf, bool) {
    if let Some(src) = hex_types::loader::package_src(path) {
        return (src, true);
    }
    let beside = (path.parent().map(Path::to_path_buf))
        .filter(|root| !root.as_os_str().is_empty())
        .unwrap_or_else(|| PathBuf::from("."));
    (beside, false)
}

/// The module names a path in a file may start with besides those in
/// scope and those that ship with the compiler, each with what it is: its
/// package's dependencies, the names its `hex.toml` gives to built-in
/// modules, and the modules of its package, in whatever folder their
/// files are.
fn module_names(loader: &mut OpenLoader<'_>) -> Vec<ModuleName> {
    let mut out: Vec<ModuleName> = Vec::new();
    for dep in &loader.modules.deps {
        for (_, name) in dep.imported.iter().filter(|(importer, _)| *importer == 0) {
            out.push(ModuleName {
                name: name.clone(),
                origin: ModuleOrigin::Dependency {
                    package: dep.key.clone(),
                    module: false,
                },
            });
        }
    }
    for alias in loader.modules.built_in.iter().filter(|a| a.package == 0) {
        out.push(ModuleName {
            name: alias.name.clone(),
            origin: ModuleOrigin::of_stdlib(&alias.module),
        });
    }
    let own: Vec<String> = (loader.modules.modules().names())
        .map(str::to_string)
        .collect();
    for name in own {
        if out.iter().any(|module| module.name == name) {
            continue;
        }
        let path = [name.clone()];
        // A file of the compiler's own `lib/` is the module that ships.
        let shipped = (loader.modules.module_path(&path))
            .is_some_and(|file| hex_types::stdlib::is_source(&file.display().to_string()));
        if shipped {
            continue;
        }
        let Some(file) = loader.modules.shown_file(&path) else {
            continue;
        };
        out.push(ModuleName {
            name,
            origin: ModuleOrigin::Own { file },
        });
    }
    out
}

/// The folders the editor opened, from `initialize`.
fn workspace_roots(params: &InitializeParams) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = (params.workspace_folders.iter())
        .flatten()
        .filter_map(|folder| path_of(&folder.uri))
        .collect();
    #[allow(deprecated)]
    if let Some(root) = params.root_uri.as_ref().and_then(path_of) {
        if !roots.contains(&root) {
            roots.push(root);
        }
    }
    roots
}

/// The directory of the package that has the file at `path`.
fn package_dir(path: &Path) -> Option<PathBuf> {
    let mut dir = path.parent()?;
    loop {
        if dir.join("hex.toml").is_file() {
            return Some(dir.to_path_buf());
        }
        dir = dir.parent()?;
    }
}

/// The `.hex` files under `dir`, without `target/` and hidden folders.
fn hex_files(dir: &Path, out: &mut Vec<PathBuf>, depth: u32) {
    if depth > 8 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') || name == "target" || name == "node_modules" {
            continue;
        }
        if path.is_dir() {
            hex_files(&path, out, depth + 1);
        } else if name.ends_with(".hex") {
            out.push(key_path(&path));
        }
    }
}

fn error_messages(analysis: &Analysis) -> Vec<String> {
    (analysis.diagnostics.iter())
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.message.clone())
        .collect()
}

/// A name whose definition is no longer the one it was, after `edits`,
/// given the [`meanings`] of the names before and after.
fn changed_meaning<'a>(
    before: &'a [(Place, Option<Place>)],
    after: &[(Place, Option<Place>)],
    edits: &HashMap<&str, &BTreeMap<u32, Edit>>,
) -> Option<&'a Place> {
    // Where what started at `place` is now: anywhere in the text of an edit.
    let moved = |place: &Place| {
        let (start, mut shift) = (place.span.start, 0);
        for edit in (edits.get(place.file.as_str()).into_iter()).flat_map(|e| e.range(..=start)) {
            let (old, new) = (edit.1.place.span, edit.1.text.len() as u32);
            if old.start == start {
                return start.wrapping_add(shift)..start.wrapping_add(shift) + new;
            }
            shift = shift.wrapping_add(new).wrapping_sub(old.end - old.start);
        }
        start.wrapping_add(shift)..start.wrapping_add(shift) + 1
    };
    let mut now: HashMap<&str, BTreeMap<u32, &Option<Place>>> = HashMap::new();
    for (name, def) in after {
        let file = now.entry(name.file.as_str()).or_default();
        file.insert(name.span.start, def);
    }
    let same = |was: &Option<Place>, is: &Option<Place>| match (was, is) {
        (Some(was), Some(is)) => was.file == is.file && moved(was).contains(&is.span.start),
        (None, None) => true,
        _ => false,
    };
    (before.iter())
        .find(|(name, def)| {
            let names = now.get(name.file.as_str()).into_iter();
            let mut names = names.flat_map(|names| names.range(moved(name)));
            !names.any(|(_, is)| same(def, is))
        })
        .map(|(name, _)| name)
}

/// Whether `new` can replace the name `old`: a name of the same kind,
/// lowercase for values and fields, uppercase for constructors and
/// modules, and not a keyword.
fn valid_rename(old: &str, new: &str) -> Result<(), String> {
    let plain = !new.is_empty()
        && new.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !new.starts_with(|c: char| c.is_ascii_digit());
    if !plain {
        return Err(format!(
            "`{new}` is not a name: use letters, digits and `_`"
        ));
    }
    if hex_syntax::TokenKind::keyword(new).is_some() {
        return Err(format!("`{new}` is a keyword"));
    }
    let upper = |s: &str| s.starts_with(|c: char| c.is_ascii_uppercase());
    if upper(old) != upper(new) {
        return Err(if upper(old) {
            format!("`{old}` starts with an uppercase letter, so `{new}` must too")
        } else {
            format!("`{old}` starts with a lowercase letter, so `{new}` must too")
        });
    }
    Ok(())
}

fn completion_kind(kind: HexSymbolKind) -> lsp_types::CompletionItemKind {
    use lsp_types::CompletionItemKind as K;
    match kind {
        HexSymbolKind::Function => K::FUNCTION,
        HexSymbolKind::Constant => K::CONSTANT,
        HexSymbolKind::Variable => K::VARIABLE,
        HexSymbolKind::Type | HexSymbolKind::Record | HexSymbolKind::Variant => K::STRUCT,
        HexSymbolKind::Constructor => K::ENUM_MEMBER,
        HexSymbolKind::Field => K::FIELD,
        HexSymbolKind::Module => K::MODULE,
        HexSymbolKind::Trait => K::INTERFACE,
        HexSymbolKind::Impl => K::CLASS,
    }
}

/// Modules the editor has open win over the copies on disk. Dependency
/// packages from `hex.toml` are mounted under their module names (T103),
/// and its `[modules]` names are the built-in modules they rename (D138).
struct OpenLoader<'a> {
    modules: PackageLoader,
    open: &'a HashMap<PathBuf, String>,
}

impl Loader for OpenLoader<'_> {
    fn file(&mut self, path: &[String]) -> Option<(String, String)> {
        if let Some(full) = self.modules.module_path(path) {
            let key = key_path(&full);
            if let Some(text) = self.open.get(&key).or_else(|| self.open.get(&full)) {
                return Some((full.display().to_string(), text.clone()));
            }
        }
        self.modules.file(path)
    }

    fn dir(&mut self, path: &[String]) -> bool {
        self.modules.dir(path)
    }

    fn is_native(&mut self, path: &[String]) -> bool {
        self.modules.is_native(path)
    }

    fn twice(&mut self, path: &[String]) -> Option<(String, String)> {
        self.modules.twice(path)
    }

    fn folders(&mut self, path: &[String]) -> Option<Vec<String>> {
        self.modules.folders(path)
    }

    fn similar(&mut self, path: &[String]) -> Option<String> {
        self.modules.similar(path)
    }

    fn old_test(&mut self, path: &[String]) -> Option<String> {
        self.modules.old_test(path)
    }

    fn package(&mut self, path: &[String]) -> u32 {
        self.modules.package(path)
    }

    fn dependency(&mut self, importer: u32, name: &str) -> Option<String> {
        self.modules.dependency(importer, name)
    }

    fn is_dependency(&mut self, name: &str) -> bool {
        self.modules.is_dependency(name)
    }

    fn built_in(&mut self, importer: u32, name: &str) -> Option<String> {
        self.modules.built_in(importer, name)
    }

    fn built_in_name(&mut self, importer: u32, module: &str) -> Option<String> {
        self.modules.built_in_name(importer, module)
    }

    fn package_name(&mut self, package: u32) -> Option<String> {
        self.modules.package_name(package)
    }

    fn shown_file(&mut self, path: &[String]) -> Option<String> {
        self.modules.shown_file(path)
    }

    fn below(&mut self, path: &[String]) -> Option<String> {
        self.modules.below(path)
    }
}

/// What the `hex.toml` of the package that contains `file` adds to its
/// module names, when `file` is under that package's `src/`: its
/// dependencies and the names of `[modules]`. A broken manifest leaves the
/// file on its own.
fn mounts_of(file: &Path) -> Mounts {
    let mut dir = match file.parent() {
        Some(dir) => dir,
        None => return Mounts::default(),
    };
    loop {
        let manifest = dir.join("hex.toml");
        if manifest.is_file() {
            let src = dir.join("src");
            if !file.starts_with(&src) {
                return Mounts::default();
            }
            let Ok(text) = std::fs::read_to_string(&manifest) else {
                return Mounts::default();
            };
            let source = hex_syntax::SourceFile::new(manifest.display().to_string(), text);
            let Ok(parsed) = hex_types::manifest::parse(source.text()) else {
                return Mounts::default();
            };
            return hex_types::manifest::mounts(dir, &source, &parsed, true).unwrap_or_default();
        }
        match dir.parent() {
            Some(parent) if parent != dir => dir = parent,
            _ => return Mounts::default(),
        }
    }
}

fn open_texts(docs: &HashMap<String, Doc>) -> HashMap<PathBuf, String> {
    docs.values()
        .filter_map(|doc| {
            doc.path
                .clone()
                .map(|path| (key_path(&path), doc.text.clone()))
        })
        .collect()
}

fn key_path(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

fn offset_in(doc: &Doc, position: Position, encoding: Encoding) -> u32 {
    pos::position_to_offset(&doc.text, position, encoding)
}

fn span_range(file: &SourceFile, span: Span, encoding: Encoding) -> Range {
    let start = span.start.saturating_sub(file.base());
    let end = span.end.saturating_sub(file.base());
    Range::new(
        pos::offset_to_position(file.text(), start, encoding),
        pos::offset_to_position(file.text(), end, encoding),
    )
}

fn format_edits(text: &str, encoding: Encoding) -> Option<Vec<TextEdit>> {
    let file = SourceFile::new("doc.hex", text.to_string());
    match format::format(&file) {
        Ok(out) if out == text => Some(Vec::new()),
        Ok(out) => Some(vec![TextEdit::new(
            Range::new(
                Position::new(0, 0),
                pos::offset_to_position(text, text.len() as u32, encoding),
            ),
            out,
        )]),
        Err(FormatError::Syntax(_) | FormatError::Internal(_)) => None,
    }
}

#[allow(deprecated)]
fn lsp_symbol(file: &SourceFile, symbol: &Symbol, encoding: Encoding) -> DocumentSymbol {
    let children: Vec<DocumentSymbol> = symbol
        .children
        .iter()
        .map(|child| lsp_symbol(file, child, encoding))
        .collect();
    DocumentSymbol {
        name: symbol.name.clone(),
        detail: None,
        kind: lsp_kind(symbol.kind),
        tags: None,
        deprecated: None,
        range: span_range(file, symbol.span, encoding),
        selection_range: span_range(file, symbol.selection, encoding),
        children: if children.is_empty() {
            None
        } else {
            Some(children)
        },
    }
}

fn lsp_kind(kind: HexSymbolKind) -> lsp_types::SymbolKind {
    match kind {
        HexSymbolKind::Function => lsp_types::SymbolKind::FUNCTION,
        HexSymbolKind::Constant => lsp_types::SymbolKind::CONSTANT,
        HexSymbolKind::Variable => lsp_types::SymbolKind::VARIABLE,
        HexSymbolKind::Type => lsp_types::SymbolKind::CLASS,
        HexSymbolKind::Record => lsp_types::SymbolKind::STRUCT,
        HexSymbolKind::Variant => lsp_types::SymbolKind::ENUM,
        HexSymbolKind::Constructor => lsp_types::SymbolKind::ENUM_MEMBER,
        HexSymbolKind::Field => lsp_types::SymbolKind::FIELD,
        HexSymbolKind::Module => lsp_types::SymbolKind::MODULE,
        HexSymbolKind::Trait | HexSymbolKind::Impl => lsp_types::SymbolKind::INTERFACE,
    }
}

fn send_diagnostics(
    connection: &Connection,
    uri: Uri,
    version: Option<i32>,
    diagnostics: Vec<Diagnostic>,
) {
    let params = PublishDiagnosticsParams::new(uri, diagnostics, version);
    let note = Notification::new(PublishDiagnostics::METHOD.to_string(), params);
    let _ = connection.sender.send(note.into());
}

fn extract<P: serde::de::DeserializeOwned>(
    req: Request,
) -> Result<(lsp_server::RequestId, P), String> {
    let method = req.method.clone();
    req.extract(&method).map_err(|err| err.to_string())
}

fn json<T: serde::Serialize>(value: Option<T>) -> Result<serde_json::Value, String> {
    serde_json::to_value(value).map_err(|err| err.to_string())
}

fn path_of(uri: &Uri) -> Option<PathBuf> {
    if uri.scheme().map(|scheme| scheme.as_str()) != Some("file") {
        return None;
    }
    let path = percent_decode(uri.path().as_str());
    if path.is_empty() {
        None
    } else {
        Some(PathBuf::from(path))
    }
}

fn file_uri(path: &Path) -> Option<Uri> {
    let text = path.to_str()?;
    let mut encoded = String::from("file://");
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(byte as char);
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    Uri::from_str(&encoded).ok()
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
            if let Ok(byte) = u8::from_str_radix(hex, 16) {
                out.push(byte);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `core/float.hex` in the compiler is `lib/core/float.hex` on disk, found by
/// walking up from the open file.
fn stdlib_path(start: &Path, file_name: &str) -> Option<PathBuf> {
    let mut dir = start.parent()?;
    loop {
        let candidate = dir.join("lib").join(file_name);
        if candidate.is_file() {
            return Some(candidate);
        }
        dir = dir.parent()?;
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use crossbeam_channel::unbounded;
    use lsp_server::{Connection, Message, Notification, Request, RequestId, Response};
    use serde_json::json;

    use super::*;

    struct Client {
        sender: crossbeam_channel::Sender<Message>,
        receiver: crossbeam_channel::Receiver<Message>,
    }

    impl Client {
        fn send(&self, message: Message) {
            self.sender.send(message).expect("server is alive");
        }

        fn recv(&self) -> Message {
            self.receiver
                // Checking `Http` takes seconds on a busy machine.
                .recv_timeout(Duration::from_secs(60))
                .expect("server reply")
        }
    }

    fn pair() -> (Client, Connection) {
        let (to_server, server_rx) = unbounded();
        let (server_tx, from_server) = unbounded();
        (
            Client {
                sender: to_server,
                receiver: from_server,
            },
            Connection {
                sender: server_tx,
                receiver: server_rx,
            },
        )
    }

    fn response(message: Message) -> Response {
        match message {
            Message::Response(response) => response,
            other => panic!("expected a response, got {other:?}"),
        }
    }

    #[test]
    fn editor_session() {
        let dir = std::env::temp_dir().join(format!("hex-lsp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("geometry.hex"), "pub let origin = 1\n").unwrap();
        let main_path = dir.join("main.hex");
        let uri = file_uri(&main_path).unwrap();
        let text = "let n = Geometry.origin\nlet bad: string = 1\n";
        let origin = text.find("origin").unwrap() as u32;

        let (client, server) = pair();
        let thread = std::thread::spawn(move || serve(server));

        client.send(Message::Request(Request::new(
            RequestId::from(1),
            "initialize".into(),
            json!({
                "capabilities": {
                    "general": { "positionEncodings": ["utf-8", "utf-16"] }
                }
            }),
        )));
        let init = response(client.recv());
        let init = init.response_result.expect("initialize succeeded");
        assert_eq!(init["capabilities"]["positionEncoding"], "utf-8");
        assert_eq!(init["capabilities"]["hoverProvider"], true);
        client.send(Message::Notification(Notification::new(
            "initialized".into(),
            json!({}),
        )));

        client.send(Message::Notification(Notification::new(
            "textDocument/didOpen".into(),
            json!({
                "textDocument": {
                    "uri": uri,
                    "languageId": "hex",
                    "version": 1,
                    "text": text,
                }
            }),
        )));
        let published = match client.recv() {
            Message::Notification(note) => note,
            other => panic!("expected diagnostics, got {other:?}"),
        };
        assert_eq!(published.method, "textDocument/publishDiagnostics");
        let published: PublishDiagnosticsParams = serde_json::from_value(published.params).unwrap();
        assert!(
            published
                .diagnostics
                .iter()
                .any(|d| d.message.contains("mismatched")),
            "{:?}",
            published.diagnostics
        );

        client.send(Message::Request(Request::new(
            RequestId::from(2),
            "textDocument/hover".into(),
            json!({
                "textDocument": { "uri": uri },
                "position": { "line": 0, "character": origin }
            }),
        )));
        let hover = response(client.recv()).response_result.unwrap();
        assert!(
            hover["contents"]["value"].as_str().unwrap().contains("int"),
            "{hover}"
        );

        client.send(Message::Request(Request::new(
            RequestId::from(3),
            "textDocument/definition".into(),
            json!({
                "textDocument": { "uri": uri },
                "position": { "line": 0, "character": origin }
            }),
        )));
        let def = response(client.recv()).response_result.unwrap();
        assert!(
            def["uri"].as_str().unwrap().ends_with("geometry.hex"),
            "{def}"
        );

        client.send(Message::Request(Request::new(
            RequestId::from(8),
            "textDocument/typeDefinition".into(),
            json!({
                "textDocument": { "uri": uri },
                "position": { "line": 0, "character": origin }
            }),
        )));
        let type_def = response(client.recv()).response_result.unwrap();
        assert!(type_def.is_null(), "{type_def}");

        client.send(Message::Request(Request::new(
            RequestId::from(4),
            "textDocument/references".into(),
            json!({
                "textDocument": { "uri": uri },
                "position": { "line": 0, "character": origin },
                "context": { "includeDeclaration": true }
            }),
        )));
        let refs = response(client.recv()).response_result.unwrap();
        assert_eq!(refs.as_array().unwrap().len(), 2, "{refs}");

        client.send(Message::Request(Request::new(
            RequestId::from(5),
            "textDocument/documentSymbol".into(),
            json!({ "textDocument": { "uri": uri } }),
        )));
        let symbols = response(client.recv()).response_result.unwrap();
        let names: Vec<&str> = symbols
            .as_array()
            .unwrap()
            .iter()
            .map(|symbol| symbol["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["n", "bad"]);

        let fmt_path = dir.join("messy.hex");
        let fmt_uri = file_uri(&fmt_path).unwrap();
        client.send(Message::Notification(Notification::new(
            "textDocument/didOpen".into(),
            json!({
                "textDocument": {
                    "uri": fmt_uri,
                    "languageId": "hex",
                    "version": 1,
                    "text": "let n=1\n",
                }
            }),
        )));
        let _ = client.recv();
        client.send(Message::Request(Request::new(
            RequestId::from(6),
            "textDocument/formatting".into(),
            json!({
                "textDocument": { "uri": fmt_uri },
                "options": { "tabSize": 2, "insertSpaces": true }
            }),
        )));
        let edits = response(client.recv()).response_result.unwrap();
        let formatted = edits[0]["newText"].as_str().unwrap();
        assert!(formatted.contains("let n = 1"), "{formatted}");

        client.send(Message::Request(Request::new(
            RequestId::from(7),
            "shutdown".into(),
            json!(null),
        )));
        let shutdown = response(client.recv());
        assert!(shutdown.response_result.is_ok());
        client.send(Message::Notification(Notification::new(
            "exit".into(),
            json!(null),
        )));
        thread.join().unwrap().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn hover_shows_a_doc_comment() {
        let dir = std::env::temp_dir().join(format!("hex-lsp-doc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("main.hex");
        let uri = file_uri(&path).unwrap();
        let text = "/** The port. */\nlet port = 8080\ntype t =\n  /** The first. */\n  | First\n\
                    let first = First\n/** nowhere */\n";
        let column = "let port".find("port").unwrap() as u32;

        let (client, server) = pair();
        let thread = std::thread::spawn(move || serve(server));
        client.send(Message::Request(Request::new(
            RequestId::from(1),
            "initialize".into(),
            json!({ "capabilities": {} }),
        )));
        assert!(response(client.recv()).response_result.is_ok());
        client.send(Message::Notification(Notification::new(
            "initialized".into(),
            json!({}),
        )));
        client.send(Message::Notification(Notification::new(
            "textDocument/didOpen".into(),
            json!({
                "textDocument": {
                    "uri": uri,
                    "languageId": "hex",
                    "version": 1,
                    "text": text,
                }
            }),
        )));
        let published = match client.recv() {
            Message::Notification(note) => note,
            other => panic!("expected diagnostics, got {other:?}"),
        };
        let published: PublishDiagnosticsParams = serde_json::from_value(published.params).unwrap();
        assert!(
            published
                .diagnostics
                .iter()
                .any(|d| d.message.contains("not followed by an item")),
            "{:?}",
            published.diagnostics
        );

        client.send(Message::Request(Request::new(
            RequestId::from(2),
            "textDocument/hover".into(),
            json!({
                "textDocument": { "uri": uri },
                "position": { "line": 1, "character": column }
            }),
        )));
        let hover = response(client.recv()).response_result.unwrap();
        let value = hover["contents"]["value"].as_str().unwrap();
        assert!(value.contains("```hex\n"), "{value}");
        assert!(value.contains("int"), "{value}");
        assert!(value.contains("\n\nThe port."), "{value}");
        assert!(!value.contains("/**"), "{value}");

        // The doc of a constructor, where it is used (FV13b).
        let column = "let first = First".rfind("First").unwrap() as u32;
        client.send(Message::Request(Request::new(
            RequestId::from(3),
            "textDocument/hover".into(),
            json!({
                "textDocument": { "uri": uri },
                "position": { "line": 5, "character": column }
            }),
        )));
        let hover = response(client.recv()).response_result.unwrap();
        let value = hover["contents"]["value"].as_str().unwrap();
        assert!(value.contains("```hex\nt\n```"), "{value}");
        assert!(value.contains("\n\nThe first."), "{value}");

        client.send(Message::Request(Request::new(
            RequestId::from(4),
            "shutdown".into(),
            json!(null),
        )));
        assert!(response(client.recv()).response_result.is_ok());
        client.send(Message::Notification(Notification::new(
            "exit".into(),
            json!(null),
        )));
        thread.join().unwrap().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn derives_written_in_hex_in_an_editor() {
        // T411 (D329): `@deriving(Check)` leads to the derive's block, an
        // attribute to its `let`, with its hover; `@` offers the
        // attributes; and an error of a field the derive's `where` does
        // not meet is published at the field.
        let dir = std::env::temp_dir().join(format!("hex-lsp-derive-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("main.hex");
        let uri = file_uri(&path).unwrap();
        let text = "pub trait Check = { let check: self => int }\n\
                    impl Check for int = { let check = n => n }\n\
                    pub derive Check for record where 'field: Check = {\n  \
                    @attribute(Field)\n  let min: 'field => 'field = x => x\n  \
                    let check = value => Fields.fold(value, 0, (n, f) => n + Check.check(f.value))\n}\n\
                    @deriving(Check)\ntype t = {@min(1) a: int, s: string}\n";
        let line_of = |needle: &str| {
            let at = text.find(needle).unwrap();
            let line = text[..at].matches('\n').count() as u32;
            let column = (at - text[..at].rfind('\n').map_or(0, |n| n + 1)) as u32;
            (line, column)
        };

        let (client, server) = pair();
        let thread = std::thread::spawn(move || serve(server));
        ask(&client, 1, "initialize", json!({ "capabilities": {} }));
        client.send(Message::Notification(Notification::new(
            "initialized".into(),
            json!({}),
        )));
        client.send(Message::Notification(Notification::new(
            "textDocument/didOpen".into(),
            json!({
                "textDocument": { "uri": uri, "languageId": "hex", "version": 1, "text": text }
            }),
        )));
        let published = match client.recv() {
            Message::Notification(note) => note,
            other => panic!("expected diagnostics, got {other:?}"),
        };
        let published: PublishDiagnosticsParams = serde_json::from_value(published.params).unwrap();
        let (line, column) = line_of("s: string");
        let field = (published.diagnostics.iter())
            .find(|d| d.message.contains("which has no `Check`"))
            .unwrap_or_else(|| panic!("{:?}", published.diagnostics));
        assert_eq!(
            (field.range.start.line, field.range.start.character),
            (line, column)
        );

        let at = |needle: &str, plus: u32| {
            let (line, column) = line_of(needle);
            json!({
                "textDocument": { "uri": uri },
                "position": { "line": line, "character": column + plus }
            })
        };
        let found = ask(&client, 2, "textDocument/definition", at("Check)\ntype", 1));
        assert_eq!(
            found["range"]["start"]["line"],
            json!(line_of("derive Check").0)
        );
        let found = ask(&client, 3, "textDocument/definition", at("min(1)", 1));
        let (line, column) = line_of("min: 'field");
        assert_eq!(
            found["range"]["start"],
            json!({ "line": line, "character": column })
        );
        let hover = ask(&client, 4, "textDocument/hover", at("min(1)", 1));
        let value = hover["contents"]["value"].as_str().unwrap();
        assert!(value.contains("let min: 'field => 'field"), "{value}");
        assert!(
            value.contains("`@Check.min` of `@deriving(Check)`"),
            "{value}"
        );
        let items = ask(&client, 5, "textDocument/completion", at("min(1)", 0));
        let labels: Vec<&str> = (items.as_array().unwrap().iter())
            .filter_map(|item| item["label"].as_str())
            .collect();
        assert!(
            labels.contains(&"min") && labels.contains(&"deriving"),
            "{labels:?}"
        );

        ask(&client, 6, "shutdown", json!(null));
        client.send(Message::Notification(Notification::new(
            "exit".into(),
            json!(null),
        )));
        thread.join().unwrap().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Sends request `id` and gives its result.
    fn ask(client: &Client, id: i32, method: &str, params: serde_json::Value) -> serde_json::Value {
        client.send(Message::Request(Request::new(
            RequestId::from(id),
            method.into(),
            params,
        )));
        loop {
            match client.recv() {
                Message::Response(response) => {
                    return response
                        .response_result
                        .unwrap_or_else(|e| panic!("{method} failed: {e:?}"))
                }
                Message::Notification(_) => continue,
                other => panic!("expected a response, got {other:?}"),
            }
        }
    }

    #[test]
    fn editing_a_package_with_a_dependency() {
        // T114, T115: completion, signature help, rename across packages,
        // workspace symbols, quick fixes and inlay hints, in a package with
        // a path dependency.
        let dir = std::env::temp_dir().join(format!("hex-lsp-deps-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (app, left) = (dir.join("app"), dir.join("left"));
        std::fs::create_dir_all(app.join("src")).unwrap();
        std::fs::create_dir_all(left.join("src")).unwrap();
        std::fs::write(
            left.join("hex.toml"),
            "[package]\nname = \"left\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n",
        )
        .unwrap();
        std::fs::write(
            left.join("src/greet.hex"),
            "pub let greet = (name: string, ~loud: bool): string => if loud { name } else { name }\n",
        )
        .unwrap();
        std::fs::write(
            app.join("hex.toml"),
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n\n\
             [dependencies]\nleft = { path = \"../left\" }\n",
        )
        .unwrap();
        let main = app.join("src/main.hex");
        let text = "let total = 1\nlet hi = Left.Greet.greet(\"a\", ~loud=true)\nlet bad = totl\n";
        std::fs::write(&main, text).unwrap();
        let uri = file_uri(&key_path(&main)).unwrap();

        let (client, server) = pair();
        let thread = std::thread::spawn(move || serve(server));
        let root = file_uri(&key_path(&dir)).unwrap();
        let init = ask(
            &client,
            1,
            "initialize",
            json!({
                "capabilities": { "general": { "positionEncodings": ["utf-8"] } },
                "workspaceFolders": [{ "uri": root, "name": "work" }]
            }),
        );
        for capability in [
            "completionProvider",
            "signatureHelpProvider",
            "renameProvider",
            "workspaceSymbolProvider",
            "codeActionProvider",
            "inlayHintProvider",
        ] {
            assert!(!init["capabilities"][capability].is_null(), "{capability}");
        }
        client.send(Message::Notification(Notification::new(
            "initialized".into(),
            json!({}),
        )));
        client.send(Message::Notification(Notification::new(
            "textDocument/didOpen".into(),
            json!({ "textDocument": { "uri": uri, "languageId": "hex", "version": 1, "text": text } }),
        )));
        let position = |needle: &str, extra: usize| {
            let at = text.find(needle).unwrap() + extra;
            let line = text[..at].matches('\n').count();
            let character = at - text[..at].rfind('\n').map_or(0, |i| i + 1);
            json!({ "line": line, "character": character })
        };
        let doc = json!({ "uri": uri });

        // A dependency's module and its members complete.
        let items = ask(
            &client,
            2,
            "textDocument/completion",
            json!({ "textDocument": doc, "position": position("Greet.greet", "Greet.".len()) }),
        );
        let labels: Vec<&str> = items
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["label"].as_str().unwrap())
            .collect();
        assert!(labels.contains(&"greet"), "{labels:?}");
        let items = ask(
            &client,
            3,
            "textDocument/completion",
            json!({ "textDocument": doc, "position": position("Left.", 2) }),
        );
        let labels: Vec<&str> = items
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["label"].as_str().unwrap())
            .collect();
        assert!(labels.contains(&"Left"), "{labels:?}");

        // The labeled argument is the active one.
        let help = ask(
            &client,
            4,
            "textDocument/signatureHelp",
            json!({ "textDocument": doc, "position": position("~loud", 3) }),
        );
        assert_eq!(help["activeParameter"], 1, "{help}");
        assert!(
            help["signatures"][0]["label"]
                .as_str()
                .unwrap()
                .contains("~loud: bool"),
            "{help}"
        );

        // Renaming `greet` from its use edits both packages.
        let edit = ask(
            &client,
            5,
            "textDocument/rename",
            json!({ "textDocument": doc, "position": position("greet(", 1), "newName": "welcome" }),
        );
        let changes = edit["changes"].as_object().unwrap();
        assert_eq!(changes.len(), 2, "{edit}");
        assert!(
            changes.keys().any(|k| k.ends_with("left/src/greet.hex")),
            "{edit}"
        );
        assert!(
            changes
                .values()
                .all(|edits| edits[0]["newText"] == "welcome"),
            "{edit}"
        );
        let refused = Request::new(
            RequestId::from(6),
            "textDocument/rename".into(),
            json!({ "textDocument": doc, "position": position("greet(", 1), "newName": "Welcome" }),
        );
        client.send(Message::Request(refused));
        let refused = response(client.recv());
        assert!(refused.response_result.is_err());

        // Workspace symbols find the dependency's items too.
        let symbols = ask(&client, 7, "workspace/symbol", json!({ "query": "gre" }));
        assert!(
            symbols
                .as_array()
                .unwrap()
                .iter()
                .any(|s| s["name"] == "greet"),
            "{symbols}"
        );

        // The misspelled name has one certain fix.
        let line = json!({ "start": position("totl", 0), "end": position("totl", 4) });
        let actions = ask(
            &client,
            8,
            "textDocument/codeAction",
            json!({ "textDocument": doc, "range": line, "context": { "diagnostics": [] } }),
        );
        let action = &actions.as_array().unwrap()[0];
        assert_eq!(action["title"], "Change to `total`", "{actions}");

        // `total` gets its inferred type.
        let hints = ask(
            &client,
            9,
            "textDocument/inlayHint",
            json!({ "textDocument": doc, "range": { "start": { "line": 0, "character": 0 }, "end": { "line": 3, "character": 0 } } }),
        );
        assert!(
            hints
                .as_array()
                .unwrap()
                .iter()
                .any(|h| h["label"] == ": int"),
            "{hints}"
        );

        ask(&client, 10, "shutdown", json!(null));
        client.send(Message::Notification(Notification::new(
            "exit".into(),
            json!(null),
        )));
        thread.join().unwrap().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_built_in_module_under_another_name() {
        // D138: `[modules]` of the package's `hex.toml` names the built-in
        // `Http` `HexHttp`, and the package's own `src/http.hex` is `Http`.
        // The editor checks the file as a build does, and completes the
        // new name and the members of the module behind it.
        let dir = std::env::temp_dir().join(format!("hex-lsp-modules-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(
            dir.join("hex.toml"),
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n\n\
             [modules]\nHexHttp = \"hex/http\"\n",
        )
        .unwrap();
        std::fs::write(dir.join("src/http.hex"), "pub let mine = 1\n").unwrap();
        let main = dir.join("src/main.hex");
        let text = "let n: int = Http.mine\n\
                    let res: HexHttp.Response.t = HexHttp.text(\"hi\")\n\
                    let bad: int = HexHttp.text(\"hi\")\n";
        std::fs::write(&main, text).unwrap();
        let uri = file_uri(&key_path(&main)).unwrap();

        let (client, server) = pair();
        let thread = std::thread::spawn(move || serve(server));
        ask(&client, 1, "initialize", json!({ "capabilities": {} }));
        client.send(Message::Notification(Notification::new(
            "initialized".into(),
            json!({}),
        )));
        client.send(Message::Notification(Notification::new(
            "textDocument/didOpen".into(),
            json!({ "textDocument": { "uri": uri, "languageId": "hex", "version": 1, "text": text } }),
        )));
        let published = match client.recv() {
            Message::Notification(note) => note,
            other => panic!("expected diagnostics, got {other:?}"),
        };
        let published: PublishDiagnosticsParams = serde_json::from_value(published.params).unwrap();
        // Only the line that is wrong: both names are known, and the type
        // of the built-in `text` is.
        let messages: Vec<&str> = (published.diagnostics.iter())
            .map(|d| d.message.as_str())
            .collect();
        assert_eq!(messages.len(), 1, "{messages:?}");
        assert!(messages[0].contains("mismatched"), "{messages:?}");
        assert_eq!(published.diagnostics[0].range.start.line, 2);

        let position = |needle: &str, extra: usize| {
            let at = text.find(needle).unwrap() + extra;
            let line = text[..at].matches('\n').count();
            let character = at - text[..at].rfind('\n').map_or(0, |i| i + 1);
            json!({ "line": line, "character": character })
        };
        let doc = json!({ "uri": uri });
        let labels = |items: &serde_json::Value| -> Vec<String> {
            (items.as_array().unwrap().iter())
                .map(|item| item["label"].as_str().unwrap().to_string())
                .collect()
        };
        // The members of the built-in module, not of `src/http.hex`.
        let items = ask(
            &client,
            2,
            "textDocument/completion",
            json!({ "textDocument": doc, "position": position("HexHttp.text", "HexHttp.".len()) }),
        );
        let members = labels(&items);
        assert!(members.contains(&"text".to_string()), "{members:?}");
        assert!(members.contains(&"serve".to_string()), "{members:?}");
        assert!(!members.contains(&"mine".to_string()), "{members:?}");
        // The package's own `Http`.
        let items = ask(
            &client,
            3,
            "textDocument/completion",
            json!({ "textDocument": doc, "position": position("Http.mine", "Http.".len()) }),
        );
        assert_eq!(labels(&items), ["mine"]);
        // The name itself.
        let items = ask(
            &client,
            4,
            "textDocument/completion",
            json!({ "textDocument": doc, "position": position("HexHttp.Response", 3) }),
        );
        let names = labels(&items);
        assert!(names.contains(&"HexHttp".to_string()), "{names:?}");

        let hover = ask(
            &client,
            5,
            "textDocument/hover",
            json!({ "textDocument": doc, "position": position("HexHttp.text", "HexHttp.te".len()) }),
        );
        assert!(
            hover["contents"]["value"]
                .as_str()
                .unwrap()
                .contains("response"),
            "{hover}"
        );

        ask(&client, 6, "shutdown", json!(null));
        client.send(Message::Notification(Notification::new(
            "exit".into(),
            json!(null),
        )));
        thread.join().unwrap().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_module_name_is_explained_and_leads_to_its_file() {
        // On a module name the editor says what the name is in this
        // package: a module of its own with its file, a dependency with
        // its package, a built-in module with its path (and its usual
        // name, when `[modules]` gives it another), or a core module;
        // then the `/*** */` at the top of the module's file. Go to
        // definition opens that file, and completion says the same of
        // each name, without the built-in `Http` that `src/web/Http.hex`
        // hides.
        let dir = std::env::temp_dir().join(format!("hex-lsp-names-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (app, left) = (dir.join("app"), dir.join("left"));
        std::fs::create_dir_all(app.join("src/web")).unwrap();
        std::fs::create_dir_all(left.join("src")).unwrap();
        std::fs::write(
            left.join("hex.toml"),
            "[package]\nname = \"left\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n",
        )
        .unwrap();
        std::fs::write(
            left.join("src/Greet.hex"),
            "/*** Greetings, loud or not. */\n\npub let greet = (name: string): string => name\n",
        )
        .unwrap();
        std::fs::write(
            app.join("hex.toml"),
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n\n\
             [dependencies]\nleft = { path = \"../left\" }\n\n\
             [modules]\nHexHttp = \"hex/http\"\n",
        )
        .unwrap();
        std::fs::write(
            app.join("src/web/Http.hex"),
            "/***\nThe pages of the shop.\n*/\n\npub let port = 8080\n\n\
             /** The cart. */\npub module Cart = {\n  pub let size = 3\n}\n",
        )
        .unwrap();
        let main = app.join("src/main.hex");
        let text = "let port = Http.port\n\
                    let size = Http.Cart.size\n\
                    let res: HexHttp.Response.t = HexHttp.text(\"hi\")\n\
                    let hi = Left.Greet.greet(\"a\")\n\
                    let n = Array.length([1])\n\
                    let home = Env.get(\"HOME\")\n\
                    let next = Ht\n";
        std::fs::write(&main, text).unwrap();
        let uri = file_uri(&key_path(&main)).unwrap();

        let (client, server) = pair();
        let thread = std::thread::spawn(move || serve(server));
        ask(
            &client,
            1,
            "initialize",
            json!({ "capabilities": { "general": { "positionEncodings": ["utf-8"] } } }),
        );
        client.send(Message::Notification(Notification::new(
            "initialized".into(),
            json!({}),
        )));
        client.send(Message::Notification(Notification::new(
            "textDocument/didOpen".into(),
            json!({ "textDocument": { "uri": uri, "languageId": "hex", "version": 1, "text": text } }),
        )));
        let position = |needle: &str, extra: usize| {
            let at = text.find(needle).unwrap() + extra;
            let line = text[..at].matches('\n').count();
            let character = at - text[..at].rfind('\n').map_or(0, |i| i + 1);
            json!({ "line": line, "character": character })
        };
        let doc = json!({ "uri": uri });
        let mut id = 1;
        let mut request = |method: &str, at: serde_json::Value| {
            id += 1;
            let params = json!({ "textDocument": doc, "position": at });
            ask(&client, id, &format!("textDocument/{method}"), params)
        };

        // Hover: the name, what it is, and the module's documentation.
        let mut hover = |needle: &str, extra: usize| -> String {
            let hover = request("hover", position(needle, extra));
            hover["contents"]["value"].as_str().unwrap().to_string()
        };
        assert_eq!(
            hover("Http.port", 1),
            "```hex\nmodule Http\n```\n\nmodule of this package, `src/web/Http.hex`\n\n\
             The pages of the shop."
        );
        assert_eq!(
            hover("Cart.size", 1),
            "```hex\nmodule Cart\n```\n\nThe cart."
        );
        let renamed = "```hex\nmodule HexHttp\n```\n\n\
                       built-in module `hex/http`, usually named `Http`";
        // The module's own doc follows (LRN13).
        let after = "\n\nThe HTTP server and client.";
        assert!(hover("HexHttp.Response", 1).starts_with(&format!("{renamed}{after}")));
        assert!(hover("HexHttp.text", 1).starts_with(&format!("{renamed}{after}")));
        assert_eq!(
            hover("Response.t", 1),
            "```hex\nmodule Response\n```\n\nReading an answer: `ok`, `text`, `json` and `bytes`."
        );
        assert_eq!(
            hover("Left.Greet", 1),
            "```hex\npackage Left\n```\n\ndependency `left`"
        );
        assert_eq!(
            hover("Greet.greet", 1),
            "```hex\nmodule Greet\n```\n\nmodule of the dependency `left`\n\n\
             Greetings, loud or not."
        );
        assert!(hover("Array.length", 1).starts_with(
            "```hex\nmodule Array\n```\n\ncore module\n\nArrays, as JavaScript's `Array`"
        ));
        assert!(hover("Env.get", 1).starts_with(
            "```hex\nmodule Env\n```\n\nbuilt-in module `hex/env`\n\nEnvironment variables"
        ));
        // A value next to a module name is still its type.
        assert_eq!(hover("port\n", 1), "```hex\nint\n```");

        // Go to definition: the file of the module, at its start, or the
        // `module X = {` of a nested one.
        let mut defined = |needle: &str| -> (String, u64) {
            let found = request("definition", position(needle, 1));
            let file = found["uri"].as_str().unwrap_or("").to_string();
            (file, found["range"]["start"]["line"].as_u64().unwrap_or(0))
        };
        let (file, line) = defined("Http.port");
        assert!(file.ends_with("/app/src/web/Http.hex"), "{file}");
        assert_eq!(line, 0);
        let (file, line) = defined("Cart.size");
        assert!(file.ends_with("/app/src/web/Http.hex"), "{file}");
        assert_eq!(line, 7);
        let (file, line) = defined("Greet.greet");
        assert!(file.ends_with("/left/src/Greet.hex"), "{file}");
        assert_eq!(line, 0);
        // The compiler's own sources, which this test runs beside.
        let (file, line) = defined("HexHttp.text");
        assert!(file.ends_with("/lib/hex/Http.hex"), "{file}");
        assert_eq!(line, 0);
        let (file, _) = defined("Env.get");
        assert!(file.ends_with("/lib/hex/Env.hex"), "{file}");
        let (file, _) = defined("Array.length");
        assert!(file.ends_with("/lib/core/Array.hex"), "{file}");
        // A dependency alone is no file.
        assert_eq!(defined("Left.Greet").0, "");

        // Completion: `Http` is the package's, once; the built-in module
        // is offered under the name `[modules]` gives it.
        let items = request("completion", position("Ht\n", 2));
        let offered: Vec<(String, String)> = (items.as_array().unwrap().iter())
            .map(|item| {
                let text = |key: &str| item[key].as_str().unwrap_or("").to_string();
                (text("label"), text("detail"))
            })
            .collect();
        let pair = |label: &str, detail: &str| (label.to_string(), detail.to_string());
        assert_eq!(
            offered,
            [
                pair("Html", "built-in module `hex/html`"),
                pair("Http", "module of this package, `src/web/Http.hex`"),
            ]
        );
        let items = request("completion", position("Left.Greet", 1));
        let offered: Vec<(String, String)> = (items.as_array().unwrap().iter())
            .map(|item| {
                let text = |key: &str| item[key].as_str().unwrap_or("").to_string();
                (text("label"), text("detail"))
            })
            .filter(|(label, _)| label == "Left" || label == "Log")
            .collect();
        assert_eq!(
            offered,
            [
                pair("Left", "dependency `left`"),
                pair("Log", "built-in module `hex/log`"),
            ]
        );

        ask(&client, 100, "shutdown", json!(null));
        client.send(Message::Notification(Notification::new(
            "exit".into(),
            json!(null),
        )));
        thread.join().unwrap().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_in_no_package_sees_only_the_files_beside_it() {
        // With no `hex.toml`, the modules of a file are the files beside
        // it, as when it is built: one in a folder below is no module,
        // for the check and for completion, and the error says why. A
        // file the editor has open and has not saved follows the same
        // rule.
        let dir = std::env::temp_dir().join(format!("hex-lsp-beside-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("web")).unwrap();
        // The name an editor has for a file that is not saved yet.
        let dir = key_path(&dir);
        std::fs::write(dir.join("Greet.hex"), "pub let hi = \"hi\"\n").unwrap();
        std::fs::write(dir.join("web/Page.hex"), "pub let title = \"Home\"\n").unwrap();
        // Not read: it is below the file.
        std::fs::write(dir.join("web/Greet.hex"), "pub let = (\n").unwrap();
        let main = dir.join("main.hex");
        let text = "let a: string = Greet.hi\n\
                    let s: int = Side.n\n\
                    let b = Page.title\n\
                    let d = Draft.n\n";
        std::fs::write(&main, text).unwrap();
        let uri = file_uri(&key_path(&main)).unwrap();
        let side = file_uri(&key_path(&dir.join("Side.hex"))).unwrap();
        let draft = file_uri(&key_path(&dir.join("web/Draft.hex"))).unwrap();

        let (client, server) = pair();
        let thread = std::thread::spawn(move || serve(server));
        ask(&client, 1, "initialize", json!({ "capabilities": {} }));
        client.send(Message::Notification(Notification::new(
            "initialized".into(),
            json!({}),
        )));
        let open = |uri: &Uri, text: &str| -> PublishDiagnosticsParams {
            client.send(Message::Notification(Notification::new(
                "textDocument/didOpen".into(),
                json!({ "textDocument": { "uri": uri, "languageId": "hex", "version": 1, "text": text } }),
            )));
            match client.recv() {
                Message::Notification(note) => serde_json::from_value(note.params).unwrap(),
                other => panic!("expected diagnostics, got {other:?}"),
            }
        };
        assert!(open(&side, "pub let n = 1\n").diagnostics.is_empty());
        assert!(open(&draft, "pub let n = 2\n").diagnostics.is_empty());
        let published = open(&uri, text);
        assert_eq!(published.uri, uri);
        let found: Vec<(u32, &str)> = (published.diagnostics.iter())
            .map(|d| (d.range.start.line, d.message.as_str()))
            .collect();
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!(found[0].0, 2, "{found:?}");
        assert!(
            found[0].1.contains("cannot find module `Page`")
                && found[0].1.contains("sees only the files beside it"),
            "{found:?}"
        );
        assert_eq!(found[1].0, 3, "{found:?}");
        assert!(
            found[1].1.contains("cannot find module `Draft`"),
            "{found:?}"
        );

        // Completion offers the names that start as the word does.
        let names = |id: i32, needle: &str| -> Vec<String> {
            let at = text.find(needle).unwrap() + 1;
            let line = text[..at].matches('\n').count();
            let character = at - text[..at].rfind('\n').map_or(0, |i| i + 1);
            let items = ask(
                &client,
                id,
                "textDocument/completion",
                json!({
                    "textDocument": { "uri": uri },
                    "position": { "line": line, "character": character }
                }),
            );
            (items.as_array().unwrap().iter())
                .map(|item| item["label"].as_str().unwrap().to_string())
                .collect()
        };
        let greet = names(2, "Greet.hi");
        assert!(greet.contains(&"Greet".to_string()), "{greet:?}");
        let side = names(4, "Side.n");
        assert!(side.contains(&"Side".to_string()), "{side:?}");
        assert!(side.contains(&"String".to_string()), "{side:?}");
        let page = names(5, "Page.title");
        assert!(!page.contains(&"Page".to_string()), "{page:?}");
        let draft = names(6, "Draft.n");
        assert!(!draft.contains(&"Draft".to_string()), "{draft:?}");
        assert!(draft.contains(&"Date".to_string()), "{draft:?}");

        ask(&client, 3, "shutdown", json!(null));
        client.send(Message::Notification(Notification::new(
            "exit".into(),
            json!(null),
        )));
        thread.join().unwrap().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_module_in_a_folder_is_found_by_its_name() {
        // A module is named by its file alone: `src/store/Shelf.hex` is
        // `Shelf` for the build and for the editor, which completes the
        // name, goes to the file, and checks a file that is in a folder
        // with the modules of the whole package.
        let dir = std::env::temp_dir().join(format!("hex-lsp-folders-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src/store/deep")).unwrap();
        std::fs::create_dir_all(dir.join("src/testdata")).unwrap();
        std::fs::write(
            dir.join("hex.toml"),
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n",
        )
        .unwrap();
        std::fs::write(dir.join("src/store/Shelf.hex"), "pub let size = 4\n").unwrap();
        let label = dir.join("src/store/deep/Label.hex");
        let label_text = "pub let width: int = Shelf.size * 2\n";
        std::fs::write(&label, label_text).unwrap();
        std::fs::write(dir.join("src/testdata/Sample.hex"), "pub let n = 1\n").unwrap();
        let main = dir.join("src/main.hex");
        let text = "let n: int = Shelf.size\n\
                    let m: int = Label.width\n\
                    let bad: int = Store.Shelf.size\n";
        std::fs::write(&main, text).unwrap();
        let uri = file_uri(&key_path(&main)).unwrap();
        let label_uri = file_uri(&key_path(&label)).unwrap();

        let (client, server) = pair();
        let thread = std::thread::spawn(move || serve(server));
        ask(&client, 1, "initialize", json!({ "capabilities": {} }));
        client.send(Message::Notification(Notification::new(
            "initialized".into(),
            json!({}),
        )));
        let open = |uri: &Uri, text: &str| -> PublishDiagnosticsParams {
            client.send(Message::Notification(Notification::new(
                "textDocument/didOpen".into(),
                json!({ "textDocument": { "uri": uri, "languageId": "hex", "version": 1, "text": text } }),
            )));
            match client.recv() {
                Message::Notification(note) => serde_json::from_value(note.params).unwrap(),
                other => panic!("expected diagnostics, got {other:?}"),
            }
        };
        // Only the path that names the folder is wrong.
        let published = open(&uri, text);
        let messages: Vec<&str> = (published.diagnostics.iter())
            .map(|d| d.message.as_str())
            .collect();
        assert_eq!(messages.len(), 1, "{messages:?}");
        assert!(
            messages[0].contains("a folder is no part of a module's name"),
            "{messages:?}"
        );
        assert_eq!(published.diagnostics[0].range.start.line, 2);

        let position = |needle: &str, extra: usize| {
            let at = text.find(needle).unwrap() + extra;
            let line = text[..at].matches('\n').count();
            let character = at - text[..at].rfind('\n').map_or(0, |i| i + 1);
            json!({ "line": line, "character": character })
        };
        let doc = json!({ "uri": uri });
        let labels = |items: &serde_json::Value| -> Vec<String> {
            (items.as_array().unwrap().iter())
                .map(|item| item["label"].as_str().unwrap().to_string())
                .collect()
        };
        // The names of the modules, whatever folder their files are in; a
        // folder is no name, and `testdata/` is not read.
        let items = ask(
            &client,
            2,
            "textDocument/completion",
            json!({ "textDocument": doc, "position": position("Shelf.size", 1) }),
        );
        let names = labels(&items);
        assert!(names.contains(&"Shelf".to_string()), "{names:?}");
        assert!(names.contains(&"String".to_string()), "{names:?}");
        assert!(!names.contains(&"Store".to_string()), "{names:?}");
        assert!(!names.contains(&"Sample".to_string()), "{names:?}");
        let items = ask(
            &client,
            6,
            "textDocument/completion",
            json!({ "textDocument": doc, "position": position("Label.width", 2) }),
        );
        assert_eq!(labels(&items), ["Label"]);
        let items = ask(
            &client,
            3,
            "textDocument/completion",
            json!({ "textDocument": doc, "position": position("Shelf.size", "Shelf.".len()) }),
        );
        assert_eq!(labels(&items), ["size"]);
        let def = ask(
            &client,
            4,
            "textDocument/definition",
            json!({ "textDocument": doc, "position": position("Label.width", "Label.wi".len()) }),
        );
        assert_eq!(def["uri"].as_str(), Some(label_uri.as_str()), "{def}");

        // A file in a folder sees the modules of the package, not only
        // the files beside it.
        let published = open(&label_uri, label_text);
        assert_eq!(published.uri, label_uri);
        assert!(
            published.diagnostics.is_empty(),
            "{:?}",
            published.diagnostics
        );

        ask(&client, 5, "shutdown", json!(null));
        client.send(Message::Notification(Notification::new(
            "exit".into(),
            json!(null),
        )));
        thread.join().unwrap().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Opening `lib/core/*.hex` or `lib/hex/*.hex` uses the stdlib's rules, so a declaration
    /// without a body and `@inout` are not errors. A real type error still
    /// is, and a program outside that directory still has to give a value.
    #[test]
    fn stdlib_sources_are_not_errors() {
        let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../lib");
        let mut files = 0;
        let entries = ["core", "hex"]
            .into_iter()
            .flat_map(|folder| std::fs::read_dir(lib.join(folder)).unwrap());
        for entry in entries {
            let path = entry.unwrap().path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("hex") {
                continue;
            }
            files += 1;
            let text = std::fs::read_to_string(&path).unwrap();
            let analysis = check_file(Some(&path), &text, &HashMap::new());
            let errors = error_messages(&analysis);
            assert!(
                errors.is_empty(),
                "{}\n{}",
                path.display(),
                errors.join("\n")
            );
        }
        assert!(files > 20, "expected the stdlib sources, found {files}");

        let console = lib.join("core/Console.hex");
        let broken = "pub let log: 'a => unit where 'a: Show\nlet bad: string = 1\n";
        let analysis = check_file(Some(&console), broken, &HashMap::new());
        let errors = error_messages(&analysis);
        assert!(
            errors.iter().any(|message| message.contains("mismatched")),
            "{errors:?}"
        );
        assert!(
            errors
                .iter()
                .all(|message| !message.contains("has no value")),
            "{errors:?}"
        );

        let program =
            std::env::temp_dir().join(format!("hex-not-stdlib-{}.hex", std::process::id()));
        let analysis = check_file(
            Some(&program),
            "let length: bytes => int\n",
            &HashMap::new(),
        );
        let errors = error_messages(&analysis);
        assert!(
            errors
                .iter()
                .any(|message| message.contains("has no value")),
            "{errors:?}"
        );
    }

    #[test]
    fn test_files_are_named_dot_test() {
        // `store.test.hex` is a test file: it names `Test`, and is no
        // module. An ordinary file does not name `Test`, and a file named
        // as test files were before is no module either.
        let dir = std::env::temp_dir().join(format!("hex-lsp-tests-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src/checks")).unwrap();
        std::fs::write(
            dir.join("hex.toml"),
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n",
        )
        .unwrap();
        std::fs::write(dir.join("src/store.hex"), "pub let size = 2\n").unwrap();
        std::fs::write(dir.join("src/old_test.hex"), "pub let n = 1\n").unwrap();
        let tests = dir.join("src/checks/Store.test.hex");
        let text = "let testSize = () => Test.equal(Store.size, 2)\n\
                    let benchSize = () => Bench.loop(() => Store.size)\n";
        std::fs::write(&tests, text).unwrap();
        let analysis = check_file(Some(&tests), text, &HashMap::new());
        assert_eq!(error_messages(&analysis), Vec::<String>::new());

        let main = dir.join("src/main.hex");
        let text = "let check = () => Test.equal(Store.size, 2)\n\
                    let a = Old_test.n\n";
        let analysis = check_file(Some(&main), text, &HashMap::new());
        assert_eq!(
            error_messages(&analysis),
            [
                "`Test` is only available in `.test.hex` files",
                "cannot find module `Old_test`",
            ]
        );
        let open = HashMap::new();
        let mut loader = loader_for(Some(&main), &open);
        let names: Vec<String> = (module_names(&mut loader).into_iter())
            .map(|module| module.name)
            .collect();
        assert_eq!(names, ["Store"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_files_see_the_items_of_their_module_unqualified() {
        // Reference §9: `Store.test.hex` writes the items of `Store` with
        // or without the module name, private ones too, and sees inside
        // its `opaque` types. The editor opens it as the main file.
        let dir = std::env::temp_dir().join(format!("hex-lsp-unq-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(
            dir.join("hex.toml"),
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("src/store.hex"),
            "pub opaque type t = {n: int}\npub let make = (): t => {n: 2}\n\
             pub let size = 2\nlet hidden = 3\n",
        )
        .unwrap();
        std::fs::write(dir.join("src/other.hex"), "pub opaque type u = {n: int}\n").unwrap();
        let tests = dir.join("src/store.test.hex");
        let text =
            "let testSize = () => Test.equal(size + Store.size + hidden + Store.hidden, 10)\n\
                    let testOpaque = () => Test.equal(make().n, 2)\n\
                    let testOther = (o: Other.u) => o.n\n";
        std::fs::write(&tests, text).unwrap();
        let analysis = check_file(Some(&tests), text, &HashMap::new());
        // Only `Other.u`, another module's `opaque` type, stays hidden.
        let errors = error_messages(&analysis);
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(
            errors[0].starts_with("the fields of `Other.u` are private to"),
            "{errors:?}"
        );
        // Hover and definition reach the item, and the module name too.
        let at = |needle: &str, nth: usize| {
            text.match_indices(needle)
                .nth(nth)
                .map(|(i, _)| i as u32)
                .unwrap()
        };
        let shown = hover(&analysis, at("size", 0))
            .expect("hover on `size`")
            .text;
        assert!(shown.contains("int"), "{shown}");
        let loc = definition(&analysis, at("hidden", 0)).expect("definition of `hidden`");
        let file = analysis.file_name(loc.file).unwrap_or_default();
        assert!(file.ends_with("store.hex"), "{file}");
        assert!(hover(&analysis, at("Store", 0)).is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_workspace_is_one_program_for_the_editor() {
        // T188 (D110): the editor opens one member, and definition and
        // rename still reach the others, through `{ workspace = true }`.
        let dir = std::env::temp_dir().join(format!("hex-lsp-ws-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let toml = |name: &str, extra: &str| {
            format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n{extra}")
        };
        let write = |path: &str, text: &str| {
            let path = dir.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write(
            "hex.toml",
            "[workspace]\nmembers = [\"api\", \"web\", \"contract\"]\n",
        );
        write("contract/hex.toml", &toml("contract", ""));
        write("contract/src/shape.hex", "pub let sides = (): int => 4\n");
        let uses = "let n = Contract.Shape.sides()\n";
        for name in ["api", "web"] {
            write(
                &format!("{name}/hex.toml"),
                &toml(name, "\n[dependencies]\ncontract = { workspace = true }\n"),
            );
            write(&format!("{name}/src/main.hex"), uses);
        }
        let api = key_path(&dir.join("api/src/main.hex"));
        let uri = file_uri(&api).unwrap();

        let (client, server) = pair();
        let thread = std::thread::spawn(move || serve(server));
        // The editor opened `api` alone.
        let folder = file_uri(&key_path(&dir.join("api"))).unwrap();
        ask(
            &client,
            1,
            "initialize",
            json!({
                "capabilities": { "general": { "positionEncodings": ["utf-8"] } },
                "workspaceFolders": [{ "uri": folder, "name": "api" }]
            }),
        );
        client.send(Message::Notification(Notification::new(
            "initialized".into(),
            json!({}),
        )));
        client.send(Message::Notification(Notification::new(
            "textDocument/didOpen".into(),
            json!({ "textDocument": { "uri": uri, "languageId": "hex", "version": 1, "text": uses } }),
        )));
        let at = uses.find("sides").unwrap() + 1;
        let position = json!({ "line": 0, "character": at });
        let doc = json!({ "uri": uri });

        let found = ask(
            &client,
            2,
            "textDocument/definition",
            json!({ "textDocument": doc, "position": position }),
        );
        assert!(
            found.to_string().contains("contract/src/shape.hex"),
            "{found}"
        );

        let edit = ask(
            &client,
            3,
            "textDocument/rename",
            json!({ "textDocument": doc, "position": position, "newName": "corners" }),
        );
        let changes = edit["changes"].as_object().unwrap();
        for file in [
            "contract/src/shape.hex",
            "api/src/main.hex",
            "web/src/main.hex",
        ] {
            assert!(changes.keys().any(|k| k.ends_with(file)), "{file}: {edit}");
        }
        assert_eq!(changes.len(), 3, "{edit}");

        client.send(Message::Request(Request::new(
            RequestId::from(4),
            "shutdown".into(),
            json!(null),
        )));
        let _ = client.recv();
        client.send(Message::Notification(Notification::new(
            "exit".into(),
            json!(null),
        )));
        thread.join().unwrap().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_rename_that_breaks_a_program_is_refused() {
        let dir = std::env::temp_dir().join(format!("hex-lsp-rename-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        let toml = "[package]\nname = \"app\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n";
        std::fs::write(dir.join("hex.toml"), toml).unwrap();
        let grow = "pub let grow = (n: int, ~by: int): int => n + by\n\
                    pub trait Named = {\n  let label: self => string\n}\n";
        std::fs::write(dir.join("src/plant.hex"), grow).unwrap();
        let text = "type user = {name: string}\n\
                    impl Plant.Named for user = {\n  let label = ({name}) => name\n}\n\
                    let by = 2\n\
                    let four = Plant.grow(2, ~by)\n\
                    let rename = Plant.grow\n\
                    let five = rename(3, ~by=2)\n\
                    let one = 1\n\
                    let two = 2\n\
                    let sum = one + one\n\
                    let add = (n: int): int => sum + n\n";
        let main = dir.join("src/main.hex");
        std::fs::write(&main, text).unwrap();
        let uri = file_uri(&key_path(&main)).unwrap();
        let plant = file_uri(&key_path(&dir.join("src/plant.hex"))).unwrap();

        let (client, server) = pair();
        let thread = std::thread::spawn(move || serve(server));
        let root = file_uri(&key_path(&dir)).unwrap();
        ask(
            &client,
            1,
            "initialize",
            json!({
                "capabilities": { "general": { "positionEncodings": ["utf-8"] } },
                "workspaceFolders": [{ "uri": root, "name": "app" }]
            }),
        );
        client.send(Message::Notification(Notification::new(
            "initialized".into(),
            json!({}),
        )));
        for (uri, text) in [(&uri, text), (&plant, grow)] {
            client.send(Message::Notification(Notification::new(
                "textDocument/didOpen".into(),
                json!({ "textDocument": { "uri": uri, "languageId": "hex", "version": 1, "text": text } }),
            )));
        }
        let rename = |id: i32, uri: &Uri, text: &str, needle: &str, new: &str| {
            let at = text.find(needle).unwrap();
            let line = text[..at].matches('\n').count();
            let character = at - text[..at].rfind('\n').map_or(0, |i| i + 1);
            client.send(Message::Request(Request::new(
                RequestId::from(id),
                "textDocument/rename".into(),
                json!({
                    "textDocument": { "uri": uri },
                    "position": { "line": line, "character": character },
                    "newName": new
                }),
            )));
            loop {
                match client.recv() {
                    Message::Response(response) => match response.response_result {
                        Ok(edit) => return edit["changes"].clone(),
                        Err(error) => return json!(error.message),
                    },
                    Message::Notification(_) => continue,
                    other => panic!("expected a response, got {other:?}"),
                }
            }
        };

        // The variable alone: the label stays.
        let edits = rename(2, &uri, text, "by = 2", "step");
        assert_eq!(edits[uri.as_str()][1]["newText"], "by=step", "{edits}");
        // An operation is renamed in its trait and in the `impl`.
        let edits = rename(3, &uri, text, "label", "title");
        assert_eq!(edits[uri.as_str()].as_array().unwrap().len(), 1, "{edits}");
        let of_trait = edits[plant.as_str()].as_array().unwrap();
        assert_eq!(of_trait.len(), 1, "{edits}");
        // A function under a second name has the label too, which only its
        // type says.
        assert_eq!(
            rename(4, &plant, grow, "by: int", "step"),
            "`by` cannot become `step`: `main.hex` would have the error \
             \"`rename` has no parameter `~by`\""
        );
        // Every type is right after these, and a name means another: the last
        // `one` there is, and the parameter.
        for (id, needle, old, new) in [(5, "two = 2", "two", "one"), (6, "sum = one", "sum", "n")] {
            assert_eq!(
                rename(id, &uri, text, needle, new),
                format!(
                    "`{old}` cannot become `{new}`: `main.hex` has another `{new}`, and one \
                     would be taken for the other"
                )
            );
        }
        // Another name that nothing reads after is no reason.
        let edits = rename(7, &uri, text, "one = 1", "four");
        assert_eq!(edits[uri.as_str()].as_array().unwrap().len(), 3, "{edits}");

        client.send(Message::Request(Request::new(
            RequestId::from(8),
            "shutdown".into(),
            json!(null),
        )));
        while !matches!(client.recv(), Message::Response(_)) {}
        client.send(Message::Notification(Notification::new(
            "exit".into(),
            json!(null),
        )));
        thread.join().unwrap().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
