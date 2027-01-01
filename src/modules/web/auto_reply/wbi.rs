use crate::utility::crypto_utility::md5_hex;
use std::collections::BTreeMap;

const MIXIN_KEY_ENC_TAB: [usize; 64] = [
    46, 47, 18, 2, 53, 8, 23, 32, 15, 50, 10, 31, 58, 3, 45, 35, 27, 43, 5, 49, 33, 9, 42, 19, 29,
    28, 14, 39, 12, 38, 41, 13, 37, 48, 7, 16, 24, 55, 40, 61, 26, 17, 0, 1, 60, 51, 30, 4, 22, 25,
    54, 21, 56, 59, 6, 63, 57, 62, 11, 36, 20, 34, 44, 52,
];

fn encode_component(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            output.push(byte as char);
        } else {
            output.push_str(&format!("%{byte:02X}"));
        }
    }
    output
}

pub(super) fn sign(
    params: &[(&str, String)],
    imgKey: &str,
    subKey: &str,
    timestamp: u64,
) -> Vec<(String, String)> {
    let raw = format!("{imgKey}{subKey}");
    let mixin = MIXIN_KEY_ENC_TAB
        .iter()
        .take(32)
        .map(|&index| raw.as_bytes()[index] as char)
        .collect::<String>();
    let mut values = params
        .iter()
        .map(|(key, value)| {
            (
                (*key).to_owned(),
                value
                    .chars()
                    .filter(|character| !"!'()*".contains(*character))
                    .collect::<String>(),
            )
        })
        .collect::<BTreeMap<_, _>>();
    values.insert("wts".into(), timestamp.to_string());
    let query = values
        .iter()
        .map(|(key, value)| format!("{}={}", encode_component(key), encode_component(value)))
        .collect::<Vec<_>>()
        .join("&");
    let signature = md5_hex(format!("{query}{mixin}").as_bytes());
    let mut signed = values.into_iter().collect::<Vec<_>>();
    signed.push(("w_rid".into(), signature));
    signed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signature_matches_bilibili_reference_vector() {
        let params = [
            ("foo", "114".to_owned()),
            ("bar", "514".to_owned()),
            ("zab", "1919810".to_owned()),
        ];
        let signed = sign(
            &params,
            "7cd084941338484aae1ad9425b84077c",
            "4932caff0ff746eab6f01bf08b70ac45",
            1702204169,
        );
        assert_eq!(
            signed,
            [
                ("bar".into(), "514".into()),
                ("foo".into(), "114".into()),
                ("wts".into(), "1702204169".into()),
                ("zab".into(), "1919810".into()),
                ("w_rid".into(), "8f6f2b5b3d485fe1886cec6a0be8c5d4".into())
            ]
        );
    }
}
