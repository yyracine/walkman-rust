//! HTTPS pour le serveur : autorité locale générée une fois, certificat serveur
//! signé par elle à chaque démarrage (les SAN suivent l'adresse LAN du moment).
//!
//! Le téléphone n'accepte Chrome en HTTPS que s'il fait confiance à l'autorité :
//! il suffit d'installer `data/tls/ca.pem` comme certificat d'autorité.

use std::net::{IpAddr, Ipv4Addr};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use axum_server::tls_rustls::RustlsConfig;
use rcgen::{
    date_time_ymd, BasicConstraints, CertificateParams, DnType, ExtendedKeyUsagePurpose, IsCa,
    Issuer, KeyPair, KeyUsagePurpose, SanType,
};

pub struct TlsSetup {
    pub config: RustlsConfig,
    /// Autorité locale à installer sur le téléphone (absente si certificat fourni).
    pub ca_path: Option<PathBuf>,
}

fn ca_pem(params: &CertificateParams, key: &KeyPair) -> Result<String> {
    Ok(params.self_signed(key)?.pem())
}

/// Charge l'autorité locale (ou la crée) et prépare le certificat du serveur.
fn local_authority(dir: &Path, lan_ip: Option<IpAddr>) -> Result<(String, String, String, PathBuf)> {
    std::fs::create_dir_all(dir).with_context(|| format!("dossier TLS : {}", dir.display()))?;
    let ca_path = dir.join("ca.pem");
    let ca_key_path = dir.join("ca-key.pem");

    if !ca_path.exists() || !ca_key_path.exists() {
        let mut params = CertificateParams::new(Vec::<String>::new())?;
        params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        params
            .distinguished_name
            .push(DnType::CommonName, "Walkman II Local CA");
        params.key_usages = vec![
            KeyUsagePurpose::KeyCertSign,
            KeyUsagePurpose::CrlSign,
            KeyUsagePurpose::DigitalSignature,
        ];
        params.not_before = date_time_ymd(2024, 1, 1);
        params.not_after = date_time_ymd(2036, 1, 1);

        let key = KeyPair::generate()?;
        let cert = ca_pem(&params, &key)?;
        std::fs::write(&ca_path, &cert)?;
        std::fs::write(&ca_key_path, key.serialize_pem())?;
    }

    let authority_cert = std::fs::read_to_string(&ca_path)?;
    let authority_key = std::fs::read_to_string(&ca_key_path)?;
    let key = KeyPair::from_pem(&authority_key)?;
    let issuer = Issuer::from_ca_cert_pem(&authority_cert, key)?;

    let mut leaf = CertificateParams::new(vec!["localhost".to_string()])?;
    leaf.distinguished_name.push(DnType::CommonName, "Walkman II");
    leaf.subject_alt_names
        .push(SanType::IpAddress(IpAddr::V4(Ipv4Addr::LOCALHOST)));
    if let Some(ip) = lan_ip {
        leaf.subject_alt_names.push(SanType::IpAddress(ip));
    }
    leaf.key_usages = vec![
        KeyUsagePurpose::DigitalSignature,
        KeyUsagePurpose::KeyEncipherment,
    ];
    leaf.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
    leaf.not_before = date_time_ymd(2024, 1, 1);
    leaf.not_after = date_time_ymd(2036, 1, 1);

    let leaf_key = KeyPair::generate()?;
    let leaf_cert = leaf.signed_by(&leaf_key, &issuer)?;

    // Le serveur présente le certificat puis l'autorité, pour que la chaîne soit
    // complète sur un appareil qui connaît déjà l'autorité.
    let chain = format!("{}{}", leaf_cert.pem(), authority_cert);
    Ok((chain, leaf_key.serialize_pem(), authority_cert, ca_path))
}

pub async fn prepare(
    data_dir: &Path,
    lan_ip: Option<IpAddr>,
    cert: Option<&Path>,
    key: Option<&Path>,
) -> Result<TlsSetup> {
    if let (Some(cert), Some(key)) = (cert, key) {
        let config = RustlsConfig::from_pem_file(cert, key)
            .await
            .with_context(|| format!("certificat {} / clé {}", cert.display(), key.display()))?;
        return Ok(TlsSetup {
            config,
            ca_path: None,
        });
    }

    let (chain, leaf_key, _authority, ca_path) = local_authority(&data_dir.join("tls"), lan_ip)?;
    let config = RustlsConfig::from_pem(chain.into_bytes(), leaf_key.into_bytes()).await?;
    Ok(TlsSetup {
        config,
        ca_path: Some(ca_path),
    })
}
