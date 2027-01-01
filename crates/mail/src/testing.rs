//! Reading a test server whose certificate nobody signed.
//!
//! This accepts any certificate, so it is only in tests and in debug builds
//! that ask for the `testing` feature. The program never uses it.

#[cfg(feature = "testing")]
use std::collections::HashMap;
use std::sync::Arc;

#[cfg(feature = "testing")]
use jiff::{Timestamp, civil::Date};
use rustls::pki_types::ServerName;

use crate::sync::{Tls, connect_error};
#[cfg(feature = "testing")]
use crate::sync::{sync_over, test_login_over};
use crate::{Account, MailError};
#[cfg(feature = "testing")]
use crate::{Checkpoint, FolderRead};

#[cfg(all(feature = "testing", not(debug_assertions)))]
compile_error!("the `testing` feature accepts any certificate, so a release build cannot have it");

/// [`sync`](crate::sync) for a test server.
#[cfg(feature = "testing")]
#[expect(clippy::implicit_hasher, reason = "the same as the real one")]
pub async fn sync(
    account: &Account,
    password: &str,
    checkpoints: &HashMap<String, Checkpoint>,
    companies: &[String],
    unread_since: Option<Date>,
) -> Result<Vec<FolderRead>, MailError> {
    let tls = trusting_anything(account)?;
    let now = Timestamp::now();
    sync_over(
        &tls,
        account,
        password,
        checkpoints,
        companies,
        unread_since,
        now,
    )
    .await
}

/// [`test_login`](crate::test_login) for a test server.
#[cfg(feature = "testing")]
pub async fn test_login(account: &Account, password: &str) -> Result<Vec<String>, MailError> {
    test_login_over(&trusting_anything(account)?, account, password).await
}

/// TLS connections that accept any certificate.
pub(crate) fn trusting_anything(account: &Account) -> Result<Tls<'_>, MailError> {
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|error| connect_error(account, &error))?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(AnyCertificate))
        .with_no_client_auth();
    Ok(Tls::with_config(account, config))
}

#[derive(Debug)]
struct AnyCertificate;

impl rustls::client::danger::ServerCertVerifier for AnyCertificate {
    fn verify_server_cert(
        &self,
        _: &rustls::pki_types::CertificateDer<'_>,
        _: &[rustls::pki_types::CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: rustls::pki_types::UnixTime,
    ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        Ok(rustls::client::danger::ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &rustls::pki_types::CertificateDer<'_>,
        _: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        Ok(rustls::client::danger::HandshakeSignatureValid::assertion())
    }

    fn verify_tls13_signature(
        &self,
        _: &[u8],
        _: &rustls::pki_types::CertificateDer<'_>,
        _: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        Ok(rustls::client::danger::HandshakeSignatureValid::assertion())
    }

    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        rustls::crypto::aws_lc_rs::default_provider()
            .signature_verification_algorithms
            .supported_schemes()
    }
}
