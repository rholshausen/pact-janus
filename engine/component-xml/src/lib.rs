//! The built-in XML content component (component-interfaces spec §6, ADR 0039): `application/xml`,
//! `text/xml` and every `+xml` type, octets to a document and back. In-tree, but bound through the
//! same interface a third-party component uses (ADR 0012), as the JSON, text and form ones are.
//!
//! An XML body's document (ADR 0039 decision 2) is an object with one member, the root element's
//! local name, whose value is the root element. An element is an object whose members are, in order:
//!
//! - `#namespace`, the element's namespace URI, when it is in one;
//! - `@<name>`, each attribute's value, in name order, since XML gives attributes no order and the
//!   parser keeps none. A namespaced attribute is named in Clark notation, `@{<uri>}<local>`.
//!   Namespace declarations are not attributes;
//! - `#text`, its text as written: every text node joined, a CDATA section's contents and each
//!   reference's character included, nothing trimmed. Absent when that is empty, and when the
//!   element has child elements and its text is only whitespace, the indentation between them
//!   (ADR 0075);
//! - `#trimmed`, its text as today's verifier reads it: each text node trimmed, then joined, where
//!   `sxd-document` makes a CDATA section and each reference a node of its own. Absent when that is
//!   empty. The v1–v4 compiler and `janus upgrade` compare it, and a contract that does not care
//!   about whitespace around text may too;
//! - `<local name>`, an array of the child elements with that local name, in document order, one
//!   member per name in the order the name first appears.
//!
//! Comments, processing instructions, the prolog and namespace prefixes are not kept. Parsed with
//! `sxd-document`, as today's verifier parses one.

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use indexmap::IndexMap;
use pact_janus_kernel::component::{
  Compile, CompileResult, ComponentError, ContentComponent, Decode, DecodeResult, Detect, DetectResult,
  Encode, EncodeResult, SlotValue, media_type_matches,
};
use pact_janus_kernel::plan::RuntimeValue;
use serde_json::Value;
use sxd_document::dom::{ChildOfElement, Element};

/// The media type this component writes when it is asked for none in particular.
pub const MEDIA_TYPE: &str = "application/xml";

/// The member holding an element's namespace URI.
pub const NAMESPACE: &str = "#namespace";

/// The member holding an element's text, as written.
pub const TEXT: &str = "#text";

/// The member holding an element's text as today's verifier reads it: each text node trimmed.
pub const TRIMMED: &str = "#trimmed";

/// The namespace the `xml` prefix is bound to, which is never declared.
const XML_NAMESPACE: &str = "http://www.w3.org/XML/1998/namespace";

/// The namespace namespace declarations are in.
const XMLNS_NAMESPACE: &str = "http://www.w3.org/2000/xmlns/";

/// XML bodies: `application/xml`, `text/xml` and `+xml` types.
pub struct XmlContent;

impl XmlContent {
  pub fn new() -> Self {
    XmlContent
  }
}

impl Default for XmlContent {
  fn default() -> Self {
    Self::new()
  }
}

/// The component's name, which namespaces what it contributes (component-interfaces spec §2.4).
pub const NAME: &str = "xml";

/// Its handshake (component-interfaces spec §3.2, ADR 0122): the content types it is asked about, which
/// the engine reads from here and nowhere else.
pub fn hello() -> serde_json::Value {
  serde_json::json!({
    "component-protocol-version": 1,
    "component": { "name": NAME, "version": "1.0.0" },
    "interfaces": ["content"],
    "contributes": {
      "content-types": [
        { "media-type": "application/xml" },
        { "media-type": "text/xml" },
        { "media-type": "application/*+xml" },
        { "media-type": "text/*+xml" }
      ]
    },
    "capabilities": {}
  })
}

/// The XML component as an embedding registers it (`Engine::register_component`).
pub fn component() -> pact_janus_kernel::component::NativeComponent {
  pact_janus_kernel::component::NativeComponent::new(hello())
    .with_content(std::sync::Arc::new(XmlContent::new()))
}

/// Whether `content_type` is an XML type, as today's verifier counts one (`ContentType::is_xml`): an
/// `application` or `text` type whose subtype is `xml` or ends in `+xml`. Parameters and case are
/// ignored.
pub fn is_xml(content_type: &str) -> bool {
  let essence = content_type
    .split(';')
    .next()
    .unwrap_or_default()
    .trim()
    .to_ascii_lowercase();
  let Some((main_type, subtype)) = essence.split_once('/') else {
    return false;
  };
  matches!(main_type, "application" | "text") && (subtype == "xml" || subtype.ends_with("+xml"))
}

/// `body` as an XML document (module docs). It must be UTF-8 and well formed, with a root element.
pub fn parse(body: &[u8]) -> Result<RuntimeValue, String> {
  let text = std::str::from_utf8(body).map_err(|err| format!("an XML body must be UTF-8: {err}"))?;
  let package = sxd_document::parser::parse(text).map_err(|err| format!("not well-formed XML: {err}"))?;
  let document = package.as_document();
  let root = document
    .root()
    .children()
    .into_iter()
    .find_map(|child| child.element())
    .ok_or_else(|| "an XML document needs a root element".to_string())?;
  Ok(RuntimeValue::Object(IndexMap::from([(
    root.name().local_part().to_string(),
    element(root),
  )])))
}

fn element(element: Element<'_>) -> RuntimeValue {
  let mut members: IndexMap<String, RuntimeValue> = IndexMap::new();
  if let Some(namespace) = element.name().namespace_uri() {
    members.insert(NAMESPACE.to_string(), RuntimeValue::String(namespace.to_string()));
  }
  let mut attributes: Vec<(String, String)> = element
    .attributes()
    .into_iter()
    .filter(|attribute| {
      let name = attribute.name();
      name.namespace_uri() != Some(XMLNS_NAMESPACE)
        && !(name.namespace_uri().is_none() && name.local_part() == "xmlns")
    })
    .map(|attribute| {
      let name = attribute.name();
      (
        format!("@{}", clark(name.namespace_uri(), name.local_part())),
        attribute.value().to_string(),
      )
    })
    .collect();
  attributes.sort();
  for (name, value) in attributes {
    members.insert(name, RuntimeValue::String(value));
  }
  let children = element.children();
  let (text, trimmed) = text_of(&children);
  if let Some(text) = text {
    members.insert(TEXT.to_string(), RuntimeValue::String(text));
  }
  if let Some(trimmed) = trimmed {
    members.insert(TRIMMED.to_string(), RuntimeValue::String(trimmed));
  }
  for child in children.into_iter().filter_map(|child| child.element()) {
    let entry = members
      .entry(child.name().local_part().to_string())
      .or_insert_with(|| RuntimeValue::Array(Vec::new()));
    if let RuntimeValue::Array(items) = entry {
      items.push(self::element(child));
    }
  }
  RuntimeValue::Object(members)
}

/// An element's `#text` and `#trimmed` (module docs), from its children.
fn text_of(children: &[ChildOfElement<'_>]) -> (Option<String>, Option<String>) {
  let nodes: Vec<&str> = children
    .iter()
    .filter_map(|child| match child {
      ChildOfElement::Text(text) => Some(text.text()),
      _ => None,
    })
    .collect();
  let text: String = nodes.concat();
  let trimmed: String = nodes.iter().map(|node| node.trim()).collect();
  let has_elements = children
    .iter()
    .any(|child| matches!(child, ChildOfElement::Element(_)));
  let indentation = has_elements && text.trim().is_empty();
  (
    Some(text).filter(|text| !text.is_empty() && !indentation),
    Some(trimmed).filter(|trimmed| !trimmed.is_empty()),
  )
}

/// A name in Clark notation: `{<uri>}<local>`, or the local name alone when it is in no namespace.
pub fn clark(namespace: Option<&str>, local: &str) -> String {
  match namespace {
    Some(namespace) => format!("{{{namespace}}}{local}"),
    None => local.to_string(),
  }
}

/// A name in Clark notation split into its namespace and its local name.
pub fn split_clark(name: &str) -> (Option<&str>, &str) {
  match name.strip_prefix('{').and_then(|rest| rest.split_once('}')) {
    Some((namespace, local)) => (Some(namespace), local),
    None => (None, name),
  }
}

/// An XML document (module docs) as a body. The root element and every element in a namespace
/// declare it as the default namespace where it changes, a namespaced attribute's namespace gets a
/// generated prefix, and an element's text comes before its children: its `#text`, or its
/// `#trimmed` when it has none, as a contract `janus upgrade` wrote has. A CDATA section was read as
/// text, and is written as escaped text, which every XML reader reads as the same characters.
pub fn write(document: &RuntimeValue) -> Result<String, String> {
  let RuntimeValue::Object(members) = document else {
    return Err("an XML document is an object with one member, its root element".to_string());
  };
  let mut roots = members.iter();
  let (Some((name, root)), None) = (roots.next(), roots.next()) else {
    return Err(format!(
      "an XML document has one root element, and this one has {}",
      members.len()
    ));
  };
  let root = match root {
    RuntimeValue::Array(items) if items.len() == 1 => &items[0],
    other => other,
  };
  let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>");
  write_element(&mut out, name, root, None)?;
  Ok(out)
}

fn write_element(
  out: &mut String,
  name: &str,
  element: &RuntimeValue,
  default_namespace: Option<&str>,
) -> Result<(), String> {
  let RuntimeValue::Object(members) = element else {
    return Err(format!("the element '{name}' must be an object"));
  };
  check_name(name)?;
  let namespace = match members.get(NAMESPACE) {
    None => None,
    Some(RuntimeValue::String(namespace)) => Some(namespace.as_str()),
    Some(_) => return Err(format!("the namespace of '{name}' must be a string")),
  };
  out.push('<');
  out.push_str(name);
  if namespace != default_namespace {
    out.push_str(&format!(" xmlns=\"{}\"", escape(namespace.unwrap_or_default())));
  }

  let mut prefixes: Vec<&str> = Vec::new();
  let mut attributes = String::new();
  let mut text = None;
  let mut trimmed = None;
  let mut children = Vec::new();
  for (key, value) in members {
    if let Some(attribute) = key.strip_prefix('@') {
      let (attribute_namespace, local) = split_clark(attribute);
      check_name(local)?;
      let qualified = match attribute_namespace {
        None => local.to_string(),
        Some(XML_NAMESPACE) => format!("xml:{local}"),
        Some(uri) => {
          let index = match prefixes.iter().position(|known| *known == uri) {
            Some(index) => index,
            None => {
              prefixes.push(uri);
              prefixes.len() - 1
            }
          };
          format!("ns{index}:{local}")
        }
      };
      let value =
        scalar_text(value).ok_or_else(|| format!("the attribute '{attribute}' of '{name}' must be text"))?;
      attributes.push_str(&format!(" {qualified}=\"{}\"", escape(&value)));
    } else if key == TEXT {
      text = Some(scalar_text(value).ok_or_else(|| format!("the text of '{name}' must be text"))?);
    } else if key == TRIMMED {
      trimmed = Some(scalar_text(value).ok_or_else(|| format!("the text of '{name}' must be text"))?);
    } else if key == NAMESPACE {
      continue;
    } else if key.starts_with('#') {
      return Err(format!("'{key}' is not a member an XML element has"));
    } else {
      children.push((key, value));
    }
  }
  for (index, uri) in prefixes.iter().enumerate() {
    out.push_str(&format!(" xmlns:ns{index}=\"{}\"", escape(uri)));
  }
  out.push_str(&attributes);

  let text = text.or(trimmed);
  if text.is_none() && children.is_empty() {
    out.push_str("/>");
    return Ok(());
  }
  out.push('>');
  if let Some(text) = text {
    out.push_str(&escape(&text));
  }
  for (child_name, value) in children {
    match value {
      RuntimeValue::Array(items) => {
        for item in items {
          write_element(out, child_name, item, namespace)?;
        }
      }
      other => write_element(out, child_name, other, namespace)?,
    }
  }
  out.push_str(&format!("</{name}>"));
  Ok(())
}

/// A name an element or attribute can have: not empty, and none of what would end it early.
fn check_name(name: &str) -> Result<(), String> {
  let invalid =
    |c: char| c.is_whitespace() || matches!(c, '<' | '>' | '&' | '"' | '\'' | '/' | '=' | '{' | '}');
  if name.is_empty()
    || name.contains(invalid)
    || name.starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '.')
  {
    Err(format!("'{name}' is not an XML name"))
  } else {
    Ok(())
  }
}

/// A scalar as the text an attribute or an element's text carries: a string as it is, a number or
/// a boolean as written, null as nothing.
fn scalar_text(value: &RuntimeValue) -> Option<String> {
  match value {
    RuntimeValue::String(text) => Some(text.clone()),
    RuntimeValue::Number(number) => Some(number.to_string()),
    RuntimeValue::Bool(value) => Some(value.to_string()),
    RuntimeValue::Null => Some(String::new()),
    _ => None,
  }
}

fn escape(text: &str) -> String {
  let mut escaped = String::with_capacity(text.len());
  for c in text.chars() {
    match c {
      '&' => escaped.push_str("&amp;"),
      '<' => escaped.push_str("&lt;"),
      '>' => escaped.push_str("&gt;"),
      '"' => escaped.push_str("&quot;"),
      '\'' => escaped.push_str("&apos;"),
      c => escaped.push(c),
    }
  }
  escaped
}

fn require_xml(content_type: &str) -> Result<(), ComponentError> {
  if is_xml(content_type) {
    Ok(())
  } else {
    Err(ComponentError::unsupported_content_type(content_type))
  }
}

/// A slot's content as a document: `base64` octets or text are parsed; a document already decoded,
/// as a contract records one, is taken as it is.
fn slot_document(content_type: &str, value: &SlotValue) -> Result<RuntimeValue, ComponentError> {
  let failed = |message: String| ComponentError::decode_failed(content_type, message);
  match (&value.content, value.encoded.as_deref()) {
    (Value::String(content), Some("base64")) => {
      let bytes = BASE64
        .decode(content)
        .map_err(|err| failed(format!("invalid base64: {err}")))?;
      parse(&bytes).map_err(failed)
    }
    (Value::String(content), None | Some("text") | Some("json")) => parse(content.as_bytes()).map_err(failed),
    (Value::Object(_), None | Some("json")) => Ok(RuntimeValue::from_json(&value.content)),
    (_, Some(other)) if !matches!(other, "base64" | "text" | "json") => {
      Err(failed(format!("unrecognised content encoding '{other}'")))
    }
    _ => Err(failed(
      "an XML slot's content must be its text or an object holding its root element".to_string(),
    )),
  }
}

/// The octets of a slot that is still octets, or text: `None` for a document, or base64 that is not.
fn octets(value: &SlotValue) -> Option<Vec<u8>> {
  let content = value.content.as_str()?;
  match value.encoded.as_deref() {
    Some("base64") => BASE64.decode(content).ok(),
    _ => Some(content.as_bytes().to_vec()),
  }
}

/// Whether octets begin with an XML declaration, after a byte order mark or white space, which a strict
/// parser refuses and a client may still send.
fn declares_xml(octets: &[u8]) -> bool {
  let octets = octets.strip_prefix(b"\xef\xbb\xbf").unwrap_or(octets);
  octets.trim_ascii_start().starts_with(b"<?xml")
}

impl ContentComponent for XmlContent {
  fn handles(&self, content_type: &str) -> bool {
    is_xml(content_type)
  }

  fn decode(&self, req: Decode) -> Result<DecodeResult, ComponentError> {
    require_xml(&req.content_type)?;
    Ok(DecodeResult {
      document: slot_document(&req.content_type, &req.value)?,
      degradations: Vec::new(),
      embedded: Vec::new(),
    })
  }

  fn encode(&self, req: Encode) -> Result<EncodeResult, ComponentError> {
    require_xml(&req.content_type)?;
    let body =
      write(&req.document).map_err(|message| ComponentError::encode_failed(&req.content_type, message))?;
    Ok(EncodeResult {
      value: SlotValue {
        content: Value::String(BASE64.encode(body.as_bytes())),
        encoded: Some("base64".to_string()),
        content_type: Some(req.content_type),
      },
      embedded: Vec::new(),
    })
  }

  /// Nothing to refuse (spec §6.3): an XML document is objects, arrays and strings, all of which
  /// any shape can describe.
  fn compile(&self, req: Compile) -> Result<CompileResult, ComponentError> {
    require_xml(&req.content_type)?;
    Ok(CompileResult::default())
  }

  /// Spec §6.5, ADR 0146: XML is what begins with an XML declaration. Asked about an XML type, it is
  /// also any well-formed document, since the declaration is optional. `application/xml` and `text/xml`
  /// are two names of one type (RFC 7303 §9.2), so the one asked about is answered; a `+xml` type is
  /// not, since which one a document is, its octets do not say here.
  fn detect(&self, req: Detect) -> Result<DetectResult, ComponentError> {
    let asked = req.hint.as_deref().filter(|hint| is_xml(hint));
    let media_type = octets(&req.value)
      .filter(|octets| declares_xml(octets) || (asked.is_some() && parse(octets).is_ok()))
      .map(|_| match asked {
        Some(hint) if media_type_matches("text/xml", hint) => "text/xml".to_string(),
        _ => MEDIA_TYPE.to_string(),
      });
    Ok(DetectResult {
      media_type,
      confidence: None,
    })
  }
}
