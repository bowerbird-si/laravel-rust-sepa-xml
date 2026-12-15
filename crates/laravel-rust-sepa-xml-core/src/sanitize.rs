use std::{fmt, sync::Arc};

use crate::{SepaError, limits::check_limit};

type Callback = dyn Fn(&str) -> String + Send + Sync;

/// Per-document text strategy, corresponding to the PHP character sanitiser.
///
/// When using a custom callback or pass-through, callers are responsible for
/// SEPA character-set compliance. The writer still checks XML characters and
/// byte limits and escapes text and attributes.
///
/// ```
/// use laravel_rust_sepa_xml_core::Sanitizer;
/// assert_eq!(Sanitizer::default().apply_checked("Café", "Nm", 64)?, "Cafe");
/// # Ok::<(), laravel_rust_sepa_xml_core::SepaError>(())
/// ```
#[derive(Clone)]
pub struct Sanitizer(Strategy);

#[derive(Clone)]
enum Strategy {
    Sepa,
    Disabled,
    Custom(Arc<Callback>),
}

impl Default for Sanitizer {
    fn default() -> Self {
        Self::default_sepa()
    }
}

impl fmt::Debug for Sanitizer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self.0 {
            Strategy::Sepa => "Sanitizer::default_sepa()",
            Strategy::Disabled => "Sanitizer::disabled()",
            Strategy::Custom(_) => "Sanitizer::custom(..)",
        })
    }
}

impl Sanitizer {
    /// Uses the default PHP-equivalent SEPA Basic Latin sanitiser.
    ///
    /// ```
    /// let _sanitizer = laravel_rust_sepa_xml_core::Sanitizer::default_sepa();
    /// ```
    pub const fn default_sepa() -> Self {
        Self(Strategy::Sepa)
    }

    /// Leaves text unchanged, as with disabling PHP sanitisation.
    ///
    /// ```
    /// use laravel_rust_sepa_xml_core::Sanitizer;
    /// assert_eq!(Sanitizer::disabled().apply_checked("Café", "Nm", 64)?, "Café");
    /// # Ok::<(), laravel_rust_sepa_xml_core::SepaError>(())
    /// ```
    pub const fn disabled() -> Self {
        Self(Strategy::Disabled)
    }

    /// Uses a custom PHP-style text callback. Keep the callback itself bounded and side-effect free.
    ///
    /// ```
    /// use laravel_rust_sepa_xml_core::Sanitizer;
    /// assert_eq!(Sanitizer::custom(str::to_uppercase).apply_checked("Example Corp", "Nm", 64)?, "EXAMPLE CORP");
    /// # Ok::<(), laravel_rust_sepa_xml_core::SepaError>(())
    /// ```
    pub fn custom(callback: impl Fn(&str) -> String + Send + Sync + 'static) -> Self {
        Self(Strategy::Custom(Arc::new(callback)))
    }

    /// Applies this text strategy with pre- and post-callback bounds and XML character checks.
    ///
    /// ```
    /// use laravel_rust_sepa_xml_core::Sanitizer;
    /// assert!(Sanitizer::disabled().apply_checked("\0", "Nm", 64).is_err());
    /// ```
    pub fn apply_checked(
        &self,
        input: &str,
        field: &'static str,
        max_string_bytes: usize,
    ) -> Result<String, SepaError> {
        check_limit(input.len(), "max_string_bytes", max_string_bytes)?;
        let output = match &self.0 {
            Strategy::Sepa => default_sanitize(input),
            Strategy::Disabled => input.to_owned(),
            Strategy::Custom(callback) => callback(input),
        };
        check_raw(&output, field, max_string_bytes)?;
        Ok(output)
    }
}

pub(crate) const fn basic_latin(c: char) -> bool {
    c.is_ascii_alphanumeric()
        || matches!(
            c,
            '/' | '-' | '?' | ':' | '(' | ')' | '.' | ',' | '\'' | '+' | ' '
        )
}

pub(crate) const fn xml_char(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r' | '\u{20}'..='\u{d7ff}' | '\u{e000}'..='\u{fffd}' | '\u{10000}'..='\u{10ffff}')
}

pub(crate) fn check_raw(input: &str, field: &'static str, max: usize) -> Result<(), SepaError> {
    check_limit(input.len(), "max_string_bytes", max)?;
    if !input.chars().all(xml_char) {
        return Err(SepaError::InvalidXmlCharacter { field });
    }
    Ok(())
}

/// Transliterates European Latin characters and replaces non-SEPA characters with spaces,
/// corresponding to PHP default sanitisation.
///
/// ```
/// assert_eq!(laravel_rust_sepa_xml_core::default_sanitize("Café & Öl"), "Cafe   Oel");
/// ```
pub fn default_sanitize(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    for c in input.chars() {
        if basic_latin(c) {
            output.push(c);
            continue;
        }
        output.push_str(match c {
            'Ä' => "Ae",
            'ä' => "ae",
            'Ö' => "Oe",
            'ö' => "oe",
            'Ü' => "Ue",
            'ü' => "ue",
            'ẞ' => "SS",
            'ß' => "ss",
            'Æ' => "AE",
            'æ' => "ae",
            'Œ' => "OE",
            'œ' => "oe",
            'Þ' => "Th",
            'þ' => "th",
            'Ĳ' => "IJ",
            'ĳ' => "ij",
            'À' | 'Á' | 'Â' | 'Ã' | 'Å' | 'Ā' | 'Ă' | 'Ą' | 'Ǎ' => "A",
            'à' | 'á' | 'â' | 'ã' | 'å' | 'ā' | 'ă' | 'ą' | 'ǎ' => "a",
            'Ç' | 'Ć' | 'Ĉ' | 'Ċ' | 'Č' => "C",
            'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => "c",
            'Ð' | 'Ď' | 'Đ' => "D",
            'ð' | 'ď' | 'đ' => "d",
            'È' | 'É' | 'Ê' | 'Ë' | 'Ē' | 'Ĕ' | 'Ė' | 'Ę' | 'Ě' => "E",
            'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => "e",
            'Ĝ' | 'Ğ' | 'Ġ' | 'Ģ' => "G",
            'ĝ' | 'ğ' | 'ġ' | 'ģ' => "g",
            'Ĥ' | 'Ħ' => "H",
            'ĥ' | 'ħ' => "h",
            'Ì' | 'Í' | 'Î' | 'Ï' | 'Ĩ' | 'Ī' | 'Ĭ' | 'Į' | 'İ' | 'Ǐ' => "I",
            'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' | 'ǐ' => "i",
            'Ĵ' => "J",
            'ĵ' => "j",
            'Ķ' => "K",
            'ķ' | 'ĸ' => "k",
            'Ĺ' | 'Ļ' | 'Ľ' | 'Ŀ' | 'Ł' => "L",
            'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => "l",
            'Ñ' | 'Ń' | 'Ņ' | 'Ň' | 'Ŋ' => "N",
            'ñ' | 'ń' | 'ņ' | 'ň' | 'ŋ' => "n",
            'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ø' | 'Ō' | 'Ŏ' | 'Ő' | 'Ǒ' => "O",
            'ò' | 'ó' | 'ô' | 'õ' | 'ø' | 'ō' | 'ŏ' | 'ő' | 'ǒ' => "o",
            'Ŕ' | 'Ŗ' | 'Ř' => "R",
            'ŕ' | 'ŗ' | 'ř' => "r",
            'Ś' | 'Ŝ' | 'Ş' | 'Š' | 'Ș' => "S",
            'ś' | 'ŝ' | 'ş' | 'š' | 'ș' | 'ſ' => "s",
            'Ţ' | 'Ť' | 'Ŧ' | 'Ț' => "T",
            'ţ' | 'ť' | 'ŧ' | 'ț' => "t",
            'Ù' | 'Ú' | 'Û' | 'Ũ' | 'Ū' | 'Ŭ' | 'Ů' | 'Ű' | 'Ų' | 'Ǔ' => "U",
            'ù' | 'ú' | 'û' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' | 'ǔ' => "u",
            'Ŵ' => "W",
            'ŵ' => "w",
            'Ý' | 'Ŷ' | 'Ÿ' => "Y",
            'ý' | 'ŷ' | 'ÿ' => "y",
            'Ź' | 'Ż' | 'Ž' => "Z",
            'ź' | 'ż' | 'ž' => "z",
            _ => " ",
        });
    }
    output
}
