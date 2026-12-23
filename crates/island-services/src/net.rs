use std::sync::Arc;
use std::time::Duration;

use ureq::tls::{RootCerts, TlsConfig};

use crate::media;

const IMAGE_TIMEOUT: Duration = Duration::from_secs(5);
pub(crate) const MAX_IMAGE_BYTES: usize = 2 * 1024 * 1024;

/// 国内 CDN 证书链到旧根 只认系统证书库
pub(crate) fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .tls_config(
            TlsConfig::builder()
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .into()
}

pub(crate) fn is_web(address: &str) -> bool {
    let lower = address.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

pub(crate) fn image(url: &str) -> Option<Arc<[u8]>> {
    let mut resp = match agent(IMAGE_TIMEOUT).get(url).call() {
        Ok(r) => r,
        Err(e) => {
            eprintln!("[image] 拉取失败({url}): {e}");
            return None;
        }
    };
    // +1 区分超限
    let limit = (MAX_IMAGE_BYTES + 1) as u64;
    match resp.body_mut().with_config().limit(limit).read_to_vec() {
        Ok(bytes) if bytes.len() > MAX_IMAGE_BYTES => {
            eprintln!("[image] 拒绝（超过 2MB）: {url}");
            None
        }
        Ok(bytes) if !media::is_image(&bytes) => {
            eprintln!("[image] 拒绝（内容不是受支持的图片）: {url}");
            None
        }
        Ok(bytes) => Some(bytes.into()),
        Err(e) => {
            eprintln!("[image] 读取响应失败({url}): {e}");
            None
        }
    }
}
