//! The language server loop: check an open file, then answer hover, go to
//! definition, references, outline and formatting from that check.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use hex_syntax::format::{self, FormatError};
use hex_syntax::{Diagnostic as HexDiagnostic, Severity, SourceFile, Span};
use hex_types::loader::DepRoot;
use hex_types::{
    analyze, definition, document_symbols, hover, references, type_definition, Analysis, Loader,
    NoFiles, PackageLoader, SourceLoc, Symbol, SymbolKind as HexSymbolKind,
};
use lsp_server::{Connection, ErrorCode, Message, Notification, ProtocolError, Request, Response};
use lsp_types::notification::{
    DidChangeTextDocument, DidCloseTextDocument, DidOpenTextDocument, Notification as _,
    PublishDiagnostics,
};
use lsp_types::request::{
    DocumentSymbolRequest, Formatting, GotoDefinition, GotoTypeDefinition, HoverRequest,
    References, Request as _,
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
        if let Some(doc) = &hover.doc {
            value.push_str("\n\n");
            value.push_str(doc);
        }
        value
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
            let path = doc
                .path
                .as_ref()
                .and_then(|start| stdlib_path(start, name))?;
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
    let file = SourceFile::new(name, text.to_string());
    match path {
        Some(path) => {
            let root = path
                .parent()
                .map(Path::to_path_buf)
                .filter(|root| !root.as_os_str().is_empty())
                .unwrap_or_else(|| PathBuf::from("."));
            let mut loader = OpenLoader {
                modules: PackageLoader {
                    root,
                    deps: dependencies_of(path),
                },
                open,
            };
            analyze(file, &mut loader)
        }
        None => analyze(file, &mut NoFiles),
    }
}

/// Modules the editor has open win over the copies on disk. Dependency
/// packages from `hex.toml` are mounted under their module names (T103).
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

    fn package(&mut self, path: &[String]) -> u32 {
        self.modules.package(path)
    }
}

/// Path dependencies of the package that contains `file`, when `file` is
/// under that package's `src/`. A broken manifest leaves the file on its own.
fn dependencies_of(file: &Path) -> Vec<DepRoot> {
    let mut dir = match file.parent() {
        Some(dir) => dir,
        None => return Vec::new(),
    };
    loop {
        let manifest = dir.join("hex.toml");
        if manifest.is_file() {
            let src = dir.join("src");
            if !file.starts_with(&src) {
                return Vec::new();
            }
            let Ok(text) = std::fs::read_to_string(&manifest) else {
                return Vec::new();
            };
            let source = hex_syntax::SourceFile::new(manifest.display().to_string(), text);
            let Ok(parsed) = hex_types::manifest::parse(source.text()) else {
                return Vec::new();
            };
            return hex_types::manifest::mounts(
                dir,
                &parsed.name,
                &source,
                &parsed.dependencies,
                parsed.registry.as_ref(),
                true,
            )
            .unwrap_or_default();
        }
        match dir.parent() {
            Some(parent) if parent != dir => dir = parent,
            _ => return Vec::new(),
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

/// `std/float.hex` in the compiler is `lib/std/float.hex` on disk, found by
/// walking up from the open file.
fn stdlib_path(start: &Path, file_name: &str) -> Option<PathBuf> {
    let stem = Path::new(file_name).file_name()?;
    let mut dir = start.parent()?;
    loop {
        let candidate = dir.join("lib").join("std").join(stem);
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
                .recv_timeout(Duration::from_secs(5))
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
        let text = "/// The port.\nlet port = 8080\n/// nowhere\n";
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
        assert!(!value.contains("///"), "{value}");

        client.send(Message::Request(Request::new(
            RequestId::from(3),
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
}
