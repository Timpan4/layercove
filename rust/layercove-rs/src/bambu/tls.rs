//! Bambu LAN certificates identify a printer by its serial number in the
//! subject CN, independently of the connection's DNS alias or IP address.
//! Verify the manufacturer chain and serial before MQTT, FTPS or camera login.
use super::*;
use openssl::{
    error::ErrorStack,
    nid::Nid,
    stack::Stack,
    x509::{
        X509, X509PurposeId, X509StoreContext,
        store::{X509Store, X509StoreBuilder},
    },
};
use std::sync::LazyLock;
use tokio_rustls::rustls::{
    self, ClientConfig, DigitallySignedStruct, SignatureScheme,
    client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
    crypto::{self, WebPkiSupportedAlgorithms},
    pki_types::{CertificateDer, ServerName, UnixTime},
};

#[derive(Debug)]
struct PrinterCertificate {
    algorithms: WebPkiSupportedAlgorithms,
    serial: String,
}

// Manufacturer trust anchors bundled by BambuStudio and OrcaSlicer in
// resources/cert/printer.cer (Git blob 6d8dbcb39bdc068c9adac668193fba6a6b85b1d5).
static ROOTS: LazyLock<Result<X509Store, ErrorStack>> = LazyLock::new(|| {
    let mut store = X509StoreBuilder::new()?;
    store.set_purpose(X509PurposeId::SSL_SERVER)?;
    for certificate in X509::stack_from_pem(include_bytes!("printer.pem"))? {
        store.add_cert(certificate)?;
    }
    #[cfg(test)]
    store.add_cert(X509::from_der(super::tests::test_ca().der())?)?;
    Ok(store.build())
});

fn matches_device(
    leaf: &[u8],
    intermediates: &[CertificateDer<'_>],
    serial: &str,
) -> Result<bool, ErrorStack> {
    let Some(roots) = ROOTS.as_ref().ok() else {
        return Ok(false);
    };
    let certificate = X509::from_der(leaf)?;
    let mut names = certificate.subject_name().entries_by_nid(Nid::COMMONNAME);
    if serial.is_empty()
        || !names
            .next()
            .is_some_and(|entry| entry.data().as_slice() == serial.as_bytes())
        || names.next().is_some()
    {
        return Ok(false);
    }
    let mut chain = Stack::new()?;
    for intermediate in intermediates {
        chain.push(X509::from_der(intermediate)?)?;
    }
    X509StoreContext::new()?.init(roots, &certificate, &chain, |context| context.verify_cert())
}

impl ServerCertVerifier for PrinterCertificate {
    fn verify_server_cert(
        &self,
        leaf: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        if !matches_device(leaf, intermediates, &self.serial).unwrap_or(false) {
            return Err(rustls::Error::InvalidCertificate(
                rustls::CertificateError::ApplicationVerificationFailure,
            ));
        }
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        sig: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        let verified = crypto::verify_tls12_signature(message, cert, sig, &self.algorithms);
        if verified.is_ok()
            || !matches!(
                sig.scheme,
                SignatureScheme::RSA_PKCS1_SHA256
                    | SignatureScheme::RSA_PKCS1_SHA384
                    | SignatureScheme::RSA_PKCS1_SHA512
            )
        {
            return verified;
        }

        // P1S firmware can present an X.509 v1 leaf. WebPKI requires v3 to
        // extract its key. verify_server_cert already checked the chain, dates,
        // purpose and serial. Verify the signed handshake with the same rustls
        // provider, taking only the RSA key from the authenticated v1 leaf.
        let Ok(leaf) = X509::from_der(cert) else {
            return verified;
        };
        if leaf.version() != 0 {
            return verified;
        }
        let Ok(key) = leaf.public_key() else {
            return verified;
        };
        if key.id() != openssl::pkey::Id::RSA {
            return verified;
        }
        let Ok(rsa) = key.rsa().and_then(|rsa| rsa.public_key_to_der_pkcs1()) else {
            return verified;
        };
        let valid = self
            .algorithms
            .mapping
            .iter()
            .filter(|(scheme, _)| *scheme == sig.scheme)
            .flat_map(|(_, algorithms)| algorithms.iter())
            .any(|algorithm| {
                algorithm
                    .verify_signature(&rsa, message, sig.signature())
                    .is_ok()
            });
        if valid {
            Ok(HandshakeSignatureValid::assertion())
        } else {
            Err(rustls::Error::InvalidCertificate(
                rustls::CertificateError::BadSignature,
            ))
        }
    }
    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        sig: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        crypto::verify_tls13_signature(message, cert, sig, &self.algorithms)
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}

pub(crate) fn config(serial: &str, tls12_only: bool) -> ApiResult<Arc<ClientConfig>> {
    let provider = crypto::aws_lc_rs::default_provider();
    let verifier = PrinterCertificate {
        algorithms: provider.signature_verification_algorithms,
        serial: serial.to_owned(),
    };
    let versions = if tls12_only {
        &[&rustls::version::TLS12][..]
    } else {
        rustls::DEFAULT_VERSIONS
    };
    let config = ClientConfig::builder_with_provider(provider.into())
        .with_protocol_versions(versions)
        .map_err(|_| ApiError::internal("Printer TLS setup failed"))?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(verifier))
        .with_no_client_auth();
    Ok(Arc::new(config))
}
