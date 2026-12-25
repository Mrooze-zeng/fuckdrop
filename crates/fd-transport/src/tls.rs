use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;

use fd_core::{FdError, FdResult};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{ring, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, ServerConfig, SignatureScheme};

use crate::hash::{sha256_bytes, to_hex};

/// 加载或通过系统 `openssl` 生成自签 ECDSA P-256 证书与私钥，返回 `(certs, key, sha256_fp)`。
pub fn load_or_generate_identity(
    cert_path: &Path,
    key_path: &Path,
    common_name: &str,
) -> FdResult<(Vec<CertificateDer<'static>>, PrivateKeyDer<'static>, [u8; 32])> {
    if !cert_path.exists() || !key_path.exists() {
        if let Some(parent) = cert_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let subj = format!("/CN={common_name}");
        let status = Command::new("openssl")
            .args([
                "req",
                "-x509",
                "-newkey",
                "ec",
                "-pkeyopt",
                "ec_paramgen_curve:prime256v1",
                "-nodes",
                "-days",
                "365",
                "-subj",
                &subj,
                "-keyout",
            ])
            .arg(key_path)
            .arg("-out")
            .arg(cert_path)
            .status()
            .map_err(|e| FdError::Backend(format!("调用 openssl 生成自签证书失败: {e}")))?;
        if !status.success() {
            return Err(FdError::Backend("openssl 生成自签证书返回非零状态".to_string()));
        }
    }

    let certs = CertificateDer::pem_file_iter(cert_path)
        .map_err(|e| FdError::Backend(format!("读取证书失败: {e}")))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| FdError::Backend(format!("解析证书 PEM 失败: {e}")))?;
    if certs.is_empty() {
        return Err(FdError::Backend("证书文件中无有效证书".to_string()));
    }

    let mut key_reader = BufReader::new(File::open(key_path)?);
    let key = PrivateKeyDer::from_pem_reader(&mut key_reader)
        .map_err(|e| FdError::Backend(format!("解析私钥 PEM 失败: {e}")))?;

    let fp = sha256_bytes(certs[0].as_ref());
    Ok((certs, key, fp))
}

#[allow(deprecated)]
fn default_crypto_provider() -> Arc<rustls::crypto::CryptoProvider> {
    // 当前离线缓存仅内置 ring 后端；后续接入 aws-lc-rs 可直接在此处切换
    Arc::new(ring::default_provider())
}

/// 构建 `rustls` TLS 服务端配置（使用 `ring` 密码学后端）。
pub fn build_server_config(
    certs: Vec<CertificateDer<'static>>,
    key: PrivateKeyDer<'static>,
) -> FdResult<Arc<ServerConfig>> {
    let provider = default_crypto_provider();
    let cfg = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| FdError::Backend(format!("TLS 版本配置失败: {e}")))?
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .map_err(|e| FdError::Backend(format!("TLS 服务端证书配置失败: {e}")))?;
    Ok(Arc::new(cfg))
}

/// 基于 SHA-256 指纹固定（Pinning）的服务端证书校验器。
///
/// 若 `expected_fp` 为 `Some(fp)`，则严格比对证书 DER 的 SHA-256；
/// 若为 `None`，则仅用于显式 TOFU / 局域网初次配对模式。
#[derive(Debug)]
struct FingerprintVerifier {
    expected_fp: Option<[u8; 32]>,
    provider: Arc<rustls::crypto::CryptoProvider>,
}

impl ServerCertVerifier for FingerprintVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let actual = sha256_bytes(end_entity.as_ref());
        if let Some(expected) = self.expected_fp {
            if actual != expected {
                return Err(rustls::Error::General(format!(
                    "对端证书 SHA-256 指纹不匹配: expected={}, actual={}",
                    to_hex(&expected),
                    to_hex(&actual)
                )));
            }
        }
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls12_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

/// 构建 `rustls` TLS 客户端配置，支持可选 SHA-256 指纹固定校验。
pub fn build_client_config(expected_fingerprint: Option<[u8; 32]>) -> FdResult<Arc<ClientConfig>> {
    let provider = default_crypto_provider();
    let verifier = Arc::new(FingerprintVerifier {
        expected_fp: expected_fingerprint,
        provider: Arc::clone(&provider),
    });
    let cfg = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| FdError::Backend(format!("TLS 版本配置失败: {e}")))?
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_no_client_auth();
    Ok(Arc::new(cfg))
}
