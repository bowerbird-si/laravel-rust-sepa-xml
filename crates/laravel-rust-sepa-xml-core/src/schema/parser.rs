use std::borrow::Cow;

use crate::{SepaError, limits::check_limit, sanitize::xml_char};

const MAX_DEPTH: usize = 32;
const MAX_NODES: usize = 4_000_000;
const MAX_ATTRIBUTES: usize = 16;
const MIN_PARSER_BYTES: usize = 16 * 1024;
const MAX_PARSER_BYTES: usize = 128 * 1024 * 1024;

pub(super) struct Node<'a> {
    pub name: &'a str,
    pub attrs: Vec<(&'a str, Cow<'a, str>)>,
    pub children: Vec<Node<'a>>,
    pub text: Cow<'a, str>,
}

impl Node<'_> {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, v)| v.as_ref())
    }

    pub fn child(&self, name: &str) -> Option<&Self> {
        self.children.iter().find(|child| child.name == name)
    }
}

pub(super) fn whitespace(c: char) -> bool {
    matches!(c, ' ' | '\n' | '\r' | '\t')
}

pub(super) fn parse(xml: &str, max_xml_bytes: usize) -> Result<Node<'_>, SepaError> {
    check_limit(xml.len(), "max_xml_bytes", max_xml_bytes)?;
    if !xml.chars().all(xml_char) {
        return Err(invalid("xml_character"));
    }
    let source = xml.strip_prefix('\u{feff}').unwrap_or(xml);
    let max_parser_bytes = max_xml_bytes
        .saturating_mul(4)
        .clamp(MIN_PARSER_BYTES, MAX_PARSER_BYTES);
    let mut parser = Parser {
        input: source,
        count: 0,
        mem_bytes: 0,
        max_parser_bytes,
    };
    if let Some(after_target) = parser.input.strip_prefix("<?xml")
        && after_target.starts_with(whitespace)
    {
        parser.input = after_target;
        parser.declaration()?;
    }
    parser.misc()?;
    let root = parser.element(1)?;
    parser.misc()?;
    if !parser.input.is_empty() {
        return Err(invalid("trailing_xml"));
    }
    Ok(root)
}

fn invalid(reason: &'static str) -> SepaError {
    SepaError::InvalidSchema { reason }
}

struct Parser<'a> {
    input: &'a str,
    count: usize,
    mem_bytes: usize,
    max_parser_bytes: usize,
}

impl<'a> Parser<'a> {
    fn account(&mut self, bytes: usize) -> Result<(), SepaError> {
        self.mem_bytes = self.mem_bytes.saturating_add(bytes);
        check_limit(self.mem_bytes, "max_parser_bytes", self.max_parser_bytes)
    }
    fn spaces(&mut self) -> bool {
        let rest = self.input.trim_start_matches(whitespace);
        let spaced = self.input.len() != rest.len();
        self.input = rest;
        spaced
    }

    fn eat(&mut self, prefix: &str) -> bool {
        if let Some(rest) = self.input.strip_prefix(prefix) {
            self.input = rest;
            true
        } else {
            false
        }
    }

    fn name(&mut self) -> Result<&'a str, SepaError> {
        let mut chars = self.input.char_indices();
        if !chars.next().is_some_and(|(_, c)| name_start(c)) {
            return Err(invalid("xml_name"));
        }
        let length = chars
            .find(|(_, c)| !name_character(*c))
            .map_or(self.input.len(), |(i, _)| i);
        let (name, rest) = self.input.split_at(length);
        self.input = rest;
        Ok(name)
    }

    fn quoted(&mut self) -> Result<&'a str, SepaError> {
        let quote = if self.eat("\"") {
            '"'
        } else if self.eat("'") {
            '\''
        } else {
            return Err(invalid("unquoted_attribute"));
        };
        let (value, rest) = self
            .input
            .split_once(quote)
            .ok_or_else(|| invalid("unclosed_attribute"))?;
        if value.contains('<') {
            return Err(invalid("attribute_markup"));
        }
        self.input = rest;
        Ok(value)
    }

    fn equals(&mut self) -> Result<(), SepaError> {
        self.spaces();
        if !self.eat("=") {
            return Err(invalid("attribute_equals"));
        }
        self.spaces();
        Ok(())
    }

    fn declaration(&mut self) -> Result<(), SepaError> {
        self.spaces();
        if self.name()? != "version" {
            return Err(invalid("xml_version"));
        }
        self.equals()?;
        if self.quoted()? != "1.0" {
            return Err(invalid("xml_version"));
        }
        let mut separated = self.spaces();
        if separated && self.eat("encoding") {
            self.equals()?;
            if !self.quoted()?.eq_ignore_ascii_case("UTF-8") {
                return Err(invalid("xml_encoding"));
            }
            separated = self.spaces();
        }
        if separated && self.eat("standalone") {
            self.equals()?;
            if !matches!(self.quoted()?, "yes" | "no") {
                return Err(invalid("xml_standalone"));
            }
            self.spaces();
        }
        if !self.eat("?>") {
            return Err(invalid("xml_declaration"));
        }
        Ok(())
    }

    fn comment(&mut self) -> Result<(), SepaError> {
        let (text, rest) = self
            .input
            .split_once("-->")
            .ok_or_else(|| invalid("unclosed_comment"))?;
        if text.contains("--") || text.ends_with('-') {
            return Err(invalid("xml_comment"));
        }
        self.input = rest;
        Ok(())
    }

    fn instruction(&mut self) -> Result<(), SepaError> {
        let target = self.name()?;
        if target.eq_ignore_ascii_case("xml") {
            return Err(invalid("misplaced_xml_declaration"));
        }
        if self.eat("?>") {
            return Ok(());
        }
        if !self.spaces() {
            return Err(invalid("processing_instruction"));
        }
        let (_, rest) = self
            .input
            .split_once("?>")
            .ok_or_else(|| invalid("unclosed_processing_instruction"))?;
        self.input = rest;
        Ok(())
    }

    fn misc(&mut self) -> Result<(), SepaError> {
        loop {
            self.spaces();
            if self.eat("<!--") {
                self.comment()?;
            } else if self.eat("<?") {
                self.instruction()?;
            } else {
                return Ok(());
            }
        }
    }

    fn element(&mut self, depth: usize) -> Result<Node<'a>, SepaError> {
        check_limit(depth, "max_xml_depth", MAX_DEPTH)?;
        self.count += 1;
        check_limit(self.count, "max_xml_nodes", MAX_NODES)?;
        self.account(std::mem::size_of::<Node<'a>>())?;
        if !self.eat("<") || self.input.starts_with('!') {
            return Err(invalid("expected_element"));
        }
        let name = self.name()?;
        if depth == 1 && name != "Document" {
            return Err(invalid("document_root"));
        }
        let mut node = Node {
            name,
            attrs: Vec::new(),
            children: Vec::new(),
            text: Cow::Borrowed(""),
        };
        loop {
            let separated = self.spaces();
            if self.eat("/>") {
                return Ok(node);
            }
            if self.eat(">") {
                break;
            }
            if !separated {
                return Err(invalid("attribute_spacing"));
            }
            check_limit(node.attrs.len() + 1, "max_xml_attributes", MAX_ATTRIBUTES)?;
            let name = self.name()?;
            if node.attr(name).is_some() {
                return Err(invalid("duplicate_attribute"));
            }
            self.equals()?;
            let value = decode(self.quoted()?, true)?;
            let owned_bytes = match &value {
                Cow::Owned(s) => s.len(),
                Cow::Borrowed(_) => 0,
            };
            self.account(std::mem::size_of::<(&'a str, Cow<'a, str>)>().saturating_add(owned_bytes))?;
            node.attrs.push((name, value));
        }
        loop {
            if self.eat("</") {
                if self.name()? != node.name {
                    return Err(invalid("mismatched_element"));
                }
                self.spaces();
                if !self.eat(">") {
                    return Err(invalid("closing_element"));
                }
                return Ok(node);
            }
            if self.eat("<!--") {
                self.comment()?;
            } else if self.eat("<?") {
                self.instruction()?;
            } else if self.eat("<![CDATA[") {
                let (text, rest) = self
                    .input
                    .split_once("]]>")
                    .ok_or_else(|| invalid("unclosed_cdata"))?;
                self.input = rest;
                let extra = append(&mut node.text, normalize(text, false));
                if extra > 0 {
                    self.account(extra)?;
                }
            } else if self.input.starts_with('<') {
                node.children.push(self.element(depth + 1)?);
            } else {
                let (text, rest) = self
                    .input
                    .split_at(self.input.find('<').ok_or_else(|| invalid("unclosed_element"))?);
                if text.contains("]]>") {
                    return Err(invalid("cdata_end_in_text"));
                }
                self.input = rest;
                let extra = append(&mut node.text, decode(text, false)?);
                if extra > 0 {
                    self.account(extra)?;
                }
            }
        }
    }
}

fn append<'a>(target: &mut Cow<'a, str>, text: Cow<'a, str>) -> usize {
    if target.is_empty() {
        let extra = match &text {
            Cow::Owned(s) => s.len(),
            Cow::Borrowed(_) => 0,
        };
        *target = text;
        extra
    } else if !text.is_empty() {
        let was_borrowed = matches!(target, Cow::Borrowed(_));
        let prev = target.len();
        target.to_mut().push_str(&text);
        if was_borrowed {
            prev.saturating_add(text.len())
        } else {
            text.len()
        }
    } else {
        0
    }
}

fn name_start(c: char) -> bool {
    c.is_ascii_alphabetic()
        || matches!(c, ':' | '_' |
        '\u{c0}'..='\u{d6}' | '\u{d8}'..='\u{f6}' | '\u{f8}'..='\u{2ff}' |
        '\u{370}'..='\u{37d}' | '\u{37f}'..='\u{1fff}' | '\u{200c}'..='\u{200d}' |
        '\u{2070}'..='\u{218f}' | '\u{2c00}'..='\u{2fef}' | '\u{3001}'..='\u{d7ff}' |
        '\u{f900}'..='\u{fdcf}' | '\u{fdf0}'..='\u{fffd}' | '\u{10000}'..='\u{effff}')
}

fn name_character(c: char) -> bool {
    name_start(c)
        || c.is_ascii_digit()
        || matches!(c, '-' | '.' | '\u{b7}' | '\u{300}'..='\u{36f}' | '\u{203f}'..='\u{2040}')
}

fn normalize(value: &str, attribute: bool) -> Cow<'_, str> {
    let line_endings = if value.contains('\r') {
        Cow::Owned(value.replace("\r\n", "\n").replace('\r', "\n"))
    } else {
        Cow::Borrowed(value)
    };
    if attribute && line_endings.contains(['\n', '\t']) {
        Cow::Owned(line_endings.replace(['\n', '\t'], " "))
    } else {
        line_endings
    }
}

fn decode(mut value: &str, attribute: bool) -> Result<Cow<'_, str>, SepaError> {
    if !value.contains('&') {
        return Ok(normalize(value, attribute));
    }
    let mut result = String::new();
    while let Some((literal, reference)) = value.split_once('&') {
        result.push_str(&normalize(literal, attribute));
        let (entity, rest) = reference
            .split_once(';')
            .ok_or_else(|| invalid("unterminated_entity"))?;
        result.push(match entity {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            _ => numeric_reference(entity).ok_or_else(|| invalid("unsupported_entity"))?,
        });
        value = rest;
    }
    result.push_str(&normalize(value, attribute));
    Ok(Cow::Owned(result))
}

fn numeric_reference(entity: &str) -> Option<char> {
    let number = entity.strip_prefix('#')?;
    let (radix, digits) = number.strip_prefix('x').map_or((10, number), |hex| (16, hex));
    if digits.is_empty() {
        return None;
    }
    let code = digits
        .chars()
        .try_fold(0u32, |n, c| n.checked_mul(radix)?.checked_add(c.to_digit(radix)?))?;
    char::from_u32(code).filter(|c| xml_char(*c))
}
