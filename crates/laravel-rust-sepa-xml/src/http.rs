use std::fmt;

use laravel::http::{IntoResponse, Response};

use crate::{CreditTransferFile, DirectDebitFile, SepaError};

/// An error rendering a transfer file or preparing its HTTP download.
///
/// ```
/// use laravel_rust_sepa_xml::{SepaXmlResponse, SepaXmlResponseError};
/// assert!(matches!(SepaXmlResponse::download("<Document/>", ""), Err(SepaXmlResponseError::InvalidFilename)));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum SepaXmlResponseError {
    /// Invalid attachment filename.
    InvalidFilename,
    /// A transfer file could not be rendered.
    Sepa(SepaError),
}

impl From<SepaError> for SepaXmlResponseError {
    fn from(error: SepaError) -> Self {
        Self::Sepa(error)
    }
}

impl fmt::Display for SepaXmlResponseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidFilename => formatter.write_str("Invalid SEPA attachment filename"),
            Self::Sepa(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for SepaXmlResponseError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Sepa(error) => Some(error),
            Self::InvalidFilename => None,
        }
    }
}

/// A private, non-cacheable SEPA XML response for Laravel handlers.
///
/// ```
/// use laravel::http::IntoResponse;
/// use laravel_rust_sepa_xml::SepaXmlResponse;
/// let response = SepaXmlResponse::download("<Document/>", "payments.xml")?.into_response();
/// assert_eq!(response.headers()["cache-control"], "no-store");
/// # Ok::<(), laravel_rust_sepa_xml::SepaXmlResponseError>(())
/// ```
#[must_use]
pub struct SepaXmlResponse {
    body: String,
    disposition: Option<String>,
}

impl fmt::Debug for SepaXmlResponse {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SepaXmlResponse")
            .field("attachment", &self.disposition.is_some())
            .finish_non_exhaustive()
    }
}

impl SepaXmlResponse {
    /// Uses trusted, already-rendered PHP-style XML in an inline response.
    ///
    /// ```
    /// use laravel_rust_sepa_xml::SepaXmlResponse;
    /// assert_eq!(SepaXmlResponse::from_xml("<Document/>").body(), "<Document/>");
    /// ```
    pub fn from_xml(xml: impl Into<String>) -> Self {
        Self {
            body: xml.into(),
            disposition: None,
        }
    }

    /// Uses trusted, already-rendered XML in an attachment response.
    ///
    /// ```
    /// use laravel_rust_sepa_xml::SepaXmlResponse;
    /// assert!(SepaXmlResponse::download("<Document/>", "payments.xml").is_ok());
    /// ```
    pub fn download(xml: impl Into<String>, filename: impl AsRef<str>) -> Result<Self, SepaXmlResponseError> {
        let disposition = attachment(filename.as_ref())?;
        Ok(Self {
            body: xml.into(),
            disposition: Some(disposition),
        })
    }

    /// Renders the PHP-style credit transfer XML and returns an attachment response.
    ///
    /// ```
    /// use laravel_rust_sepa_xml::{CreditTransferFile, GroupHeader, SepaXmlResponse};
    /// assert!(SepaXmlResponse::credit_transfer(&CreditTransferFile::new(GroupHeader::new("MSG-001", "Example Corp")), "payments.xml").is_err());
    /// ```
    pub fn credit_transfer(
        file: &CreditTransferFile,
        filename: impl AsRef<str>,
    ) -> Result<Self, SepaXmlResponseError> {
        let disposition = attachment(filename.as_ref())?;
        Ok(Self {
            body: file.as_xml()?,
            disposition: Some(disposition),
        })
    }

    /// Renders the PHP-style direct debit XML and returns an attachment response.
    ///
    /// ```
    /// use laravel_rust_sepa_xml::{DirectDebitFile, GroupHeader, SepaXmlResponse};
    /// assert!(SepaXmlResponse::direct_debit(&DirectDebitFile::new(GroupHeader::new("MSG-001", "Example Corp")), "collections.xml").is_err());
    /// ```
    pub fn direct_debit(
        file: &DirectDebitFile,
        filename: impl AsRef<str>,
    ) -> Result<Self, SepaXmlResponseError> {
        let disposition = attachment(filename.as_ref())?;
        Ok(Self {
            body: file.as_xml()?,
            disposition: Some(disposition),
        })
    }

    /// Returns the rendered body.
    ///
    /// ```
    /// use laravel_rust_sepa_xml::SepaXmlResponse;
    /// assert_eq!(SepaXmlResponse::from_xml("<Document/>").body(), "<Document/>");
    /// ```
    pub fn body(&self) -> &str {
        &self.body
    }
}

impl IntoResponse for SepaXmlResponse {
    fn into_response(self) -> Response {
        Response::new(self.body).with_headers([
            ("content-type", "application/xml; charset=utf-8"),
            ("x-content-type-options", "nosniff"),
            ("cache-control", "no-store"),
            (
                "content-disposition",
                self.disposition.as_deref().unwrap_or("inline"),
            ),
        ])
    }
}

/// Creates a Laravel inline response from trusted XML.
///
/// ```
/// use laravel_rust_sepa_xml::sepa_xml_response;
/// assert_eq!(sepa_xml_response("<Document/>").headers()["content-type"], "application/xml; charset=utf-8");
/// ```
pub fn sepa_xml_response(xml: impl Into<String>) -> Response {
    SepaXmlResponse::from_xml(xml).into_response()
}

/// Creates a Laravel attachment response from trusted XML.
///
/// ```
/// use laravel_rust_sepa_xml::sepa_xml_download;
/// assert!(sepa_xml_download("<Document/>", "payments.xml").is_ok());
/// ```
pub fn sepa_xml_download(
    xml: impl Into<String>,
    filename: impl AsRef<str>,
) -> Result<Response, SepaXmlResponseError> {
    Ok(SepaXmlResponse::download(xml, filename)?.into_response())
}

const MAX_FILENAME_BYTES: usize = 255;

fn attachment(filename: &str) -> Result<String, SepaXmlResponseError> {
    if filename.len() > MAX_FILENAME_BYTES
        || filename.trim().is_empty()
        || filename
            .chars()
            .any(|c| c.is_control() || matches!(c, '/' | '\\' | '"' | ';'))
    {
        return Err(SepaXmlResponseError::InvalidFilename);
    }
    let fallback: String = filename
        .chars()
        .map(|c| if c.is_ascii() { c } else { '_' })
        .collect();
    let mut result = format!("attachment; filename=\"{fallback}\"");
    if !filename.is_ascii() {
        result.push_str("; filename*=UTF-8''");
        const HEX: &[u8; 16] = b"0123456789ABCDEF";
        for byte in filename.bytes() {
            if byte.is_ascii_alphanumeric() || b"!#$&+-.^_\x60|~".contains(&byte) {
                result.push(char::from(byte));
            } else {
                result.push('%');
                result.push(char::from(HEX[usize::from(byte >> 4)]));
                result.push(char::from(HEX[usize::from(byte & 0x0F)]));
            }
        }
    }
    Ok(result)
}
