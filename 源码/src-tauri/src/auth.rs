//! 账号密码的加盐哈希与校验。
//!
//! 密码只在保存设置的那一刻以明文进到内存，落盘和内存里的配置都只保留哈希。
//! 单次 SHA-256 对弱密码来说太容易被跑字典，这里做了 2 万轮迭代，
//! 单个密码校验约 5~10ms，暴力破解成本被拉高几个数量级。

use sha2::{Digest, Sha256};

use crate::settings::AccessUser;

const ROUNDS: usize = 20_000;

pub fn new_salt() -> String {
    format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    )
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

pub fn derive(password: &str, salt: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(salt.as_bytes());
    hasher.update(b":");
    hasher.update(password.as_bytes());
    let mut acc: [u8; 32] = hasher.finalize().into();
    for _ in 0..ROUNDS {
        let mut hasher = Sha256::new();
        hasher.update(acc);
        hasher.update(salt.as_bytes());
        acc = hasher.finalize().into();
    }
    hex(&acc)
}

/// 定长比较，避免按前缀命中的时间差反推密码。
fn equal(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for i in 0..a.len() {
        diff |= a[i] ^ b[i];
    }
    diff == 0
}

pub fn verify(user: &AccessUser, password: &str) -> bool {
    if user.password_hash.is_empty() || user.salt.is_empty() {
        return false;
    }
    let computed = derive(password, &user.salt);
    equal(computed.as_bytes(), user.password_hash.as_bytes())
}

/// 给用户设置新密码（生成新盐并写入哈希）。
pub fn set_password(user: &mut AccessUser, password: &str) {
    let salt = new_salt();
    user.password_hash = derive(password, &salt);
    user.salt = salt;
    user.password.clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user() -> AccessUser {
        AccessUser::default()
    }

    #[test]
    fn password_roundtrip() {
        let mut u = user();
        set_password(&mut u, "口令abc123");
        assert!(verify(&u, "口令abc123"));
        assert!(!verify(&u, "口令abc124"));
        assert!(u.password.is_empty());
    }

    #[test]
    fn different_salt_different_hash() {
        let mut a = user();
        let mut b = user();
        set_password(&mut a, "same");
        set_password(&mut b, "same");
        assert_ne!(a.password_hash, b.password_hash);
    }
}
