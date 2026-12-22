use miniz_oxide::deflate::compress_to_vec;
use miniz_oxide::inflate::decompress_to_vec_with_limit;
use recto_text::{RecognizedLine, pack_lines, unpack_lines};
use sha2::{Digest, Sha256};

const SIGNATURE: &[u8; 8] = b"RECTOTXT";
const FORMAT: u8 = 1;
const CHECKSUM_LENGTH: usize = 16;
const LARGEST_CONTENT: usize = 4 * 1024 * 1024;
const COMPRESSION: u8 = 6;

pub(crate) fn seal(lines: &[RecognizedLine]) -> Vec<u8> {
    let packed = compress_to_vec(&pack_lines(lines), COMPRESSION);
    let mut bytes = Vec::with_capacity(packed.len() + 32);
    bytes.extend(SIGNATURE);
    bytes.push(FORMAT);
    bytes.extend(&Sha256::digest(&packed)[..CHECKSUM_LENGTH]);
    bytes.extend(packed);
    bytes
}

pub(crate) fn unseal(bytes: &[u8]) -> Option<Vec<RecognizedLine>> {
    let rest = bytes.strip_prefix(SIGNATURE)?;
    let (&[format], rest) = rest.split_first_chunk::<1>()?;
    let (checksum, packed) = rest.split_at_checked(CHECKSUM_LENGTH)?;
    if format != FORMAT || checksum != &Sha256::digest(packed)[..CHECKSUM_LENGTH] {
        return None;
    }
    let content = decompress_to_vec_with_limit(packed, LARGEST_CONTENT).ok()?;
    unpack_lines(&content)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_with_a_valid_checksum_but_nonsense_inside_is_refused() {
        let wrap = |content: &[u8]| {
            let packed = compress_to_vec(content, 1);
            let mut bytes = SIGNATURE.to_vec();
            bytes.push(FORMAT);
            bytes.extend(&Sha256::digest(&packed)[..CHECKSUM_LENGTH]);
            bytes.extend(packed);
            bytes
        };
        assert_eq!(unseal(&wrap(&[0xFF; 40])), None);
        assert_eq!(unseal(&wrap(&[0, 0])), None);
        assert_eq!(unseal(&wrap(&[0])), Some(Vec::new()));
        let bomb = vec![0; LARGEST_CONTENT + 1];
        assert_eq!(unseal(&wrap(&bomb)), None);
    }
}
