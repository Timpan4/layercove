//! Persistent shared issuer and per-listener, in-memory TLS keys.
use super::*;
use openssl::{
    asn1::Asn1Time,
    bn::{BigNum, MsbOption},
    error::ErrorStack,
    hash::MessageDigest,
    pkey::{PKey, Private},
    rsa::Rsa,
    x509::{
        X509, X509Builder, X509NameBuilder,
        extension::{BasicConstraints, ExtendedKeyUsage, KeyUsage, SubjectAlternativeName},
    },
};
use std::{
    fs,
    io::{self, Write},
    path::Path as FilePath,
    sync::Arc,
};
use tokio_rustls::{
    TlsAcceptor,
    rustls::{
        ServerConfig,
        pki_types::{CertificateDer, PrivatePkcs8KeyDer},
    },
};

type Key = PKey<Private>;

fn base(name: &str, key: &Key, days: u32) -> Result<X509Builder, ErrorStack> {
    let mut b = X509::builder()?;
    b.set_version(2)?;
    let mut serial = BigNum::new()?;
    serial.rand(159, MsbOption::ONE, false)?;
    let number = serial.to_asn1_integer()?;
    b.set_serial_number(&number)?;
    let mut subject = X509NameBuilder::new()?;
    subject.append_entry_by_text("CN", name)?;
    b.set_subject_name(&subject.build())?;
    b.set_pubkey(key)?;
    let start = Asn1Time::days_from_now(0)?;
    let end = Asn1Time::days_from_now(days)?;
    b.set_not_before(&start)?;
    b.set_not_after(&end)?;
    Ok(b)
}

fn store(dir: &FilePath, name: &str, data: &[u8]) -> io::Result<()> {
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    temp.write_all(data)?;
    temp.as_file().sync_all()?;
    temp.persist(dir.join(name))?;
    Ok(())
}

fn issuer(root: &FilePath) -> io::Result<(X509, Key)> {
    let dir = super::private_dir(root, "virtual_printer/certs")?;
    // Standalone API replicas can receive simultaneous first-use requests.
    let lock = fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join(".ca.lock"))?;
    lock.lock()?;
    let cert = dir.join("bbl_ca.crt");
    let key = dir.join("bbl_ca.key");
    if cert.try_exists()? || key.try_exists()? {
        if !cert.symlink_metadata()?.is_file() || !key.symlink_metadata()?.is_file() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let ca = X509::from_pem(&fs::read(cert)?)?;
        let key = PKey::private_key_from_pem(&fs::read(key)?)?;
        if !ca.public_key()?.public_eq(&key) || !ca.verify(&key)? {
            return Err(io::ErrorKind::InvalidData.into());
        }
        if ca.not_after() > Asn1Time::days_from_now(30)?.as_ref() {
            return Ok((ca, key));
        }
    }
    let key = PKey::from_rsa(Rsa::generate(2048)?)?;
    let mut b = base("Virtual Printer CA", &key, 7300)?;
    let mut name = X509NameBuilder::new()?;
    name.append_entry_by_text("CN", "Virtual Printer CA")?;
    b.set_issuer_name(&name.build())?;
    b.append_extension(BasicConstraints::new().critical().ca().pathlen(0).build()?)?;
    b.append_extension(
        KeyUsage::new()
            .critical()
            .key_cert_sign()
            .digital_signature()
            .crl_sign()
            .build()?,
    )?;
    b.sign(&key, MessageDigest::sha256())?;
    let ca = b.build();
    store(&dir, "bbl_ca.key", &key.private_key_to_pem_pkcs8()?)?;
    store(&dir, "bbl_ca.crt", &ca.to_pem()?)?;
    Ok((ca, key))
}

pub(super) async fn info(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> Reply {
    actor.require("settings:read")?;
    let error = || ApiError::internal("Could not generate the CA certificate");
    let result=tokio::task::spawn_blocking(move||->io::Result<Value>{
        let (ca,_)=issuer(&app.data_dir)?;
        let digest=ca.digest(MessageDigest::sha256())?;
        let fingerprint=digest.iter().map(|b|format!("{b:02X}")).collect::<Vec<_>>().join(":");
        let delta=Asn1Time::from_unix(0)?.diff(ca.not_after())?;
        let expiry=chrono::DateTime::from_timestamp(i64::from(delta.days)*86400+i64::from(delta.secs),0).ok_or(io::ErrorKind::InvalidData)?;
        let pem=String::from_utf8(ca.to_pem()?).map_err(|_|io::ErrorKind::InvalidData)?;
        Ok(json!({"pem":pem,"fingerprint_sha256":fingerprint,"not_valid_after":expiry.to_rfc3339()}))
    }).await.map_err(|_|error())?.map_err(|_|error())?;
    Ok(Json(result))
}

pub(super) fn acceptor(
    dir: &FilePath,
    serial: &str,
    ip: Ipv4Addr,
    advertised: Ipv4Addr,
) -> io::Result<TlsAcceptor> {
    let (ca, issuer) = issuer(dir)?;
    let key = PKey::from_rsa(Rsa::generate(2048)?)?;
    let mut b = base(serial, &key, 3650)?;
    b.set_issuer_name(ca.subject_name())?;
    b.append_extension(BasicConstraints::new().critical().build()?)?;
    b.append_extension(
        KeyUsage::new()
            .critical()
            .digital_signature()
            .key_encipherment()
            .build()?,
    )?;
    b.append_extension(
        ExtendedKeyUsage::new()
            .server_auth()
            .client_auth()
            .build()?,
    )?;
    let mut san = SubjectAlternativeName::new();
    san.ip(&ip.to_string()).dns(serial);
    if ip != advertised {
        san.ip(&advertised.to_string());
    }
    let extension = san.build(&b.x509v3_context(Some(&ca), None))?;
    b.append_extension(extension)?;
    b.sign(&issuer, MessageDigest::sha256())?;
    let chain = vec![
        CertificateDer::from(b.build().to_der()?),
        CertificateDer::from(ca.to_der()?),
    ];
    let key = PrivatePkcs8KeyDer::from(key.private_key_to_pkcs8()?);
    let provider = tokio_rustls::rustls::crypto::aws_lc_rs::default_provider();
    let config = ServerConfig::builder_with_provider(Arc::new(provider))
        .with_safe_default_protocol_versions()
        .map_err(io::Error::other)?
        .with_no_client_auth()
        .with_single_cert(chain, key.into())
        .map_err(io::Error::other)?;
    Ok(TlsAcceptor::from(Arc::new(config)))
}
