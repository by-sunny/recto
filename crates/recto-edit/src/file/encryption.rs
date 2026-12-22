use aes::cipher::block_padding::{NoPadding, Pkcs7};
use aes::cipher::{BlockModeDecrypt, BlockModeEncrypt, KeyIvInit};
use aes::{Aes128, Aes256};
use md5::{Digest, Md5};
use recto_document::hayro_syntax::object::{Dict, Name, ObjectIdentifier, String as PdfString};
use sha2::{Sha256, Sha384, Sha512};
use std::ops::RangeInclusive;

const PASSWORD_PADDING: [u8; 32] = [
    0x28, 0xBF, 0x4E, 0x5E, 0x4E, 0x75, 0x8A, 0x41, 0x64, 0x00, 0x4E, 0x56, 0xFF, 0xFA, 0x01, 0x08,
    0x2E, 0x2E, 0x00, 0xB6, 0xD0, 0x68, 0x3E, 0x80, 0x2F, 0x0C, 0xA9, 0xFE, 0x64, 0x53, 0x69, 0x7A,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum EncryptionError {
    #[error("the password does not open the document")]
    WrongPassword,
    #[error("the document uses a kind of encryption that cannot be written")]
    Unsupported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Permissions {
    pub opened_as_owner: bool,
    pub change_content: bool,
    pub annotate: bool,
    pub fill_forms: bool,
    pub copy_text: bool,
    pub print: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct Encryption {
    strings: Cipher,
    streams: Cipher,
    pub permissions: Permissions,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Method {
    Identity,
    Rc4,
    Aes128,
    Aes256,
}

#[derive(Debug, Clone)]
enum Cipher {
    Identity,
    Rc4(Vec<u8>),
    Aes128(Vec<u8>),
    Aes256([u8; 32]),
}

struct FileKey {
    bytes: Vec<u8>,
    owner: bool,
}

impl Permissions {
    pub const UNRESTRICTED: Self = Self {
        opened_as_owner: true,
        change_content: true,
        annotate: true,
        fill_forms: true,
        copy_text: true,
        print: true,
    };

    fn from_flags(flags: u32, owner: bool) -> Self {
        let allowed = |bit: u32| owner || flags & (1 << (bit - 1)) != 0;
        Self {
            opened_as_owner: owner,
            change_content: allowed(4),
            annotate: allowed(6),
            fill_forms: allowed(6) || allowed(9),
            copy_text: allowed(5),
            print: allowed(3),
        }
    }
}

impl Encryption {
    pub fn unlock(
        dictionary: &Dict<'_>,
        first_file_id: &[u8],
        password: &str,
    ) -> Result<Self, EncryptionError> {
        match Self::unlock_with(dictionary, first_file_id, password) {
            Err(EncryptionError::WrongPassword) if !password.is_empty() => {
                Self::unlock_with(dictionary, first_file_id, "")
            }
            result => result,
        }
    }

    fn unlock_with(
        dictionary: &Dict<'_>,
        first_file_id: &[u8],
        password: &str,
    ) -> Result<Self, EncryptionError> {
        let unsupported = EncryptionError::Unsupported;
        if dictionary.get::<Name<'_>>("Filter").as_deref() != Some(b"Standard") {
            return Err(unsupported);
        }
        let version = dictionary.get::<u8>("V").ok_or(unsupported)?;
        let revision = dictionary.get::<u8>("R").ok_or(unsupported)?;
        let key_length =
            |default: u16| usize::from(dictionary.get::<u16>("Length").unwrap_or(default) / 8);
        let (key_length, strings, streams) = match version {
            1 => (5, Method::Rc4, Method::Rc4),
            2 => (key_length(40), Method::Rc4, Method::Rc4),
            4 => (
                key_length(128),
                default_method(dictionary, "StrF")?,
                default_method(dictionary, "StmF")?,
            ),
            5 => (
                32,
                default_method(dictionary, "StrF")?,
                default_method(dictionary, "StmF")?,
            ),
            _ => return Err(unsupported),
        };
        let bytes = |key: &str| {
            dictionary
                .get::<PdfString<'_>>(key)
                .map(|value| value.as_bytes().to_vec())
                .ok_or(unsupported)
        };
        let flags = dictionary.get::<i64>("P").ok_or(unsupported)? as u32;
        let mut key = match revision {
            2..=4 if (1..=16).contains(&key_length) => LegacyHandler {
                revision,
                key_length,
                owner_entry: bytes("O")?,
                user_entry: bytes("U")?,
                flags,
                first_file_id,
                encrypts_metadata: dictionary.get::<bool>("EncryptMetadata").unwrap_or(true),
            }
            .file_key(password)?,
            5 | 6 => modern_file_key(
                revision,
                password,
                &bytes("O")?,
                &bytes("U")?,
                &bytes("OE")?,
                &bytes("UE")?,
            )?,
            _ => return Err(unsupported),
        };
        if version == 4 && key.bytes.len() < 16 {
            key.bytes.resize(16, 0);
        }
        Ok(Self {
            permissions: Permissions::from_flags(flags, key.owner),
            strings: Cipher::new(strings, &key.bytes)?,
            streams: Cipher::new(streams, &key.bytes)?,
        })
    }

    pub fn encrypt_string(&self, owner: ObjectIdentifier, data: &[u8]) -> Vec<u8> {
        self.strings.encrypt(owner, data)
    }

    pub fn encrypt_stream(&self, owner: ObjectIdentifier, data: &[u8]) -> Vec<u8> {
        self.streams.encrypt(owner, data)
    }
}

impl Cipher {
    fn new(method: Method, key: &[u8]) -> Result<Self, EncryptionError> {
        match method {
            Method::Identity => Ok(Self::Identity),
            Method::Rc4 => Ok(Self::Rc4(key.to_vec())),
            Method::Aes128 if key.len() >= 16 => Ok(Self::Aes128(key.to_vec())),
            Method::Aes256 => key
                .try_into()
                .map(Self::Aes256)
                .map_err(|_| EncryptionError::Unsupported),
            Method::Aes128 => Err(EncryptionError::Unsupported),
        }
    }

    fn encrypt(&self, owner: ObjectIdentifier, data: &[u8]) -> Vec<u8> {
        match self {
            Self::Identity => data.to_vec(),
            Self::Rc4(key) => {
                let used = (key.len() + 5).min(16);
                rc4(&object_key(key, owner, b"")[..used], data)
            }
            Self::Aes128(key) => {
                let start = random_block(key, data);
                let key = object_key(key, owner, b"sAlT");
                let encryptor = cbc::Encryptor::<Aes128>::new(&key.into(), &start.into());
                [&start[..], &encryptor.encrypt_padded_vec::<Pkcs7>(data)].concat()
            }
            Self::Aes256(key) => {
                let start = random_block(key, data);
                let encryptor = cbc::Encryptor::<Aes256>::new(&(*key).into(), &start.into());
                [&start[..], &encryptor.encrypt_padded_vec::<Pkcs7>(data)].concat()
            }
        }
    }
}

fn object_key(key: &[u8], owner: ObjectIdentifier, suffix: &[u8]) -> [u8; 16] {
    let number = owner.obj_number.to_le_bytes();
    let generation = owner.gen_number.to_le_bytes();
    Md5::digest([key, &number[..3], &generation[..2], suffix].concat()).into()
}

fn random_block(key: &[u8], data: &[u8]) -> [u8; 16] {
    let mut block = [0; 16];
    if getrandom::fill(&mut block).is_err() {
        block = Md5::digest([key, data].concat()).into();
    }
    block
}

fn default_method(dictionary: &Dict<'_>, usage: &str) -> Result<Method, EncryptionError> {
    let Some(name) = dictionary.get::<Name<'_>>(usage) else {
        return Ok(Method::Identity);
    };
    if name.as_ref() == b"Identity" {
        return Ok(Method::Identity);
    }
    let Some(filter) = dictionary
        .get::<Dict<'_>>("CF")
        .and_then(|filters| filters.get::<Dict<'_>>(name.as_ref()))
    else {
        return Ok(Method::Identity);
    };
    match filter.get::<Name<'_>>("CFM").as_deref() {
        None | Some(b"None") => Ok(Method::Identity),
        Some(b"V2") => Ok(Method::Rc4),
        Some(b"AESV2") => Ok(Method::Aes128),
        Some(b"AESV3") => Ok(Method::Aes256),
        Some(_) => Err(EncryptionError::Unsupported),
    }
}

struct LegacyHandler<'a> {
    revision: u8,
    key_length: usize,
    owner_entry: Vec<u8>,
    user_entry: Vec<u8>,
    flags: u32,
    first_file_id: &'a [u8],
    encrypts_metadata: bool,
}

impl LegacyHandler<'_> {
    fn file_key(&self, password: &str) -> Result<FileKey, EncryptionError> {
        let password = encode_legacy_password(password).ok_or(EncryptionError::WrongPassword)?;
        let matching_key = |password: &[u8]| {
            let key = self.key_for_user_password(password);
            self.opens_with(&key).then_some(key)
        };
        if let Some(bytes) = matching_key(&self.user_password_behind(&password)) {
            return Ok(FileKey { bytes, owner: true });
        }
        matching_key(&password)
            .map(|bytes| FileKey {
                bytes,
                owner: false,
            })
            .ok_or(EncryptionError::WrongPassword)
    }

    fn key_for_user_password(&self, password: &[u8]) -> Vec<u8> {
        let mut input = pad_password(password).to_vec();
        input.extend_from_slice(&self.owner_entry);
        input.extend_from_slice(&self.flags.to_le_bytes());
        input.extend_from_slice(self.first_file_id);
        if self.revision >= 4 && !self.encrypts_metadata {
            input.extend_from_slice(&[0xFF; 4]);
        }
        let mut hash = Md5::digest(&input);
        if self.revision >= 3 {
            for _ in 0..50 {
                hash = Md5::digest(&hash[..self.key_length]);
            }
        }
        hash[..self.key_length].to_vec()
    }

    fn opens_with(&self, key: &[u8]) -> bool {
        if self.revision == 2 {
            return rc4_rounds(key, &PASSWORD_PADDING, self.rounds()) == self.user_entry;
        }
        let mut input = PASSWORD_PADDING.to_vec();
        input.extend_from_slice(self.first_file_id);
        let expected = rc4_rounds(key, &Md5::digest(&input), self.rounds());
        self.user_entry.get(..16) == Some(expected.as_slice())
    }

    fn user_password_behind(&self, owner_password: &[u8]) -> Vec<u8> {
        let mut hash = Md5::digest(pad_password(owner_password));
        if self.revision >= 3 {
            for _ in 0..50 {
                hash = Md5::digest(hash);
            }
        }
        let key_length = if self.revision == 2 {
            5
        } else {
            self.key_length
        };
        rc4_rounds(&hash[..key_length], &self.owner_entry, self.rounds().rev())
    }

    fn rounds(&self) -> RangeInclusive<u8> {
        if self.revision == 2 { 0..=0 } else { 0..=19 }
    }
}

fn modern_file_key(
    revision: u8,
    password: &str,
    owner_entry: &[u8],
    user_entry: &[u8],
    owner_key: &[u8],
    user_key: &[u8],
) -> Result<FileKey, EncryptionError> {
    let unsupported = EncryptionError::Unsupported;
    let password = password.as_bytes();
    let password = &password[..password.len().min(127)];
    let owner_entry = owner_entry.get(..48).ok_or(unsupported)?;
    let user_entry = user_entry.get(..48).ok_or(unsupported)?;
    let hash = |salt: &[u8], user_entry: &[u8]| modern_hash(revision, password, salt, user_entry);

    let (salt, extra, wrapped, owner) =
        if hash(&owner_entry[32..40], user_entry)? == owner_entry[..32] {
            (&owner_entry[40..], user_entry, owner_key, true)
        } else if hash(&user_entry[32..40], &[])? == user_entry[..32] {
            (&user_entry[40..], &[][..], user_key, false)
        } else {
            return Err(EncryptionError::WrongPassword);
        };
    if wrapped.len() != 32 {
        return Err(unsupported);
    }
    let bytes = cbc::Decryptor::<Aes256>::new_from_slices(&hash(salt, extra)?, &[0; 16])
        .map_err(|_| unsupported)?
        .decrypt_padded_vec::<NoPadding>(wrapped)
        .map_err(|_| unsupported)?;
    Ok(FileKey { bytes, owner })
}

fn modern_hash(
    revision: u8,
    password: &[u8],
    salt: &[u8],
    user_entry: &[u8],
) -> Result<Vec<u8>, EncryptionError> {
    let mut hash = Sha256::digest([password, salt, user_entry].concat()).to_vec();
    if revision == 5 {
        return Ok(hash);
    }
    for round in 1_u32.. {
        let input = [password, &hash, user_entry].concat().repeat(64);
        let encrypted = cbc::Encryptor::<Aes128>::new_from_slices(&hash[..16], &hash[16..32])
            .map_err(|_| EncryptionError::Unsupported)?
            .encrypt_padded_vec::<NoPadding>(&input);
        let selector = encrypted[..16]
            .iter()
            .map(|&byte| u32::from(byte))
            .sum::<u32>()
            % 3;
        hash = match selector {
            0 => Sha256::digest(&encrypted).to_vec(),
            1 => Sha384::digest(&encrypted).to_vec(),
            _ => Sha512::digest(&encrypted).to_vec(),
        };
        let last = encrypted.last().copied().map_or(0, u32::from);
        if round >= 64 && last <= round - 32 {
            break;
        }
    }
    hash.truncate(32);
    Ok(hash)
}

fn rc4_rounds(key: &[u8], data: &[u8], rounds: impl Iterator<Item = u8>) -> Vec<u8> {
    rounds.fold(data.to_vec(), |data, round| {
        let key: Vec<u8> = key.iter().map(|byte| byte ^ round).collect();
        rc4(&key, &data)
    })
}

fn rc4(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut state: [u8; 256] = std::array::from_fn(|index| index as u8);
    let mut other = 0_u8;
    for index in 0..256 {
        other = other
            .wrapping_add(state[index])
            .wrapping_add(key[index % key.len()]);
        state.swap(index, usize::from(other));
    }
    let (mut index, mut other) = (0_u8, 0_u8);
    data.iter()
        .map(|byte| {
            index = index.wrapping_add(1);
            other = other.wrapping_add(state[usize::from(index)]);
            state.swap(usize::from(index), usize::from(other));
            let sum = state[usize::from(index)].wrapping_add(state[usize::from(other)]);
            byte ^ state[usize::from(sum)]
        })
        .collect()
}

fn pad_password(password: &[u8]) -> [u8; 32] {
    let mut padded = [0; 32];
    let kept = password.len().min(32);
    padded[..kept].copy_from_slice(&password[..kept]);
    padded[kept..].copy_from_slice(&PASSWORD_PADDING[..32 - kept]);
    padded
}

fn encode_legacy_password(password: &str) -> Option<Vec<u8>> {
    password
        .chars()
        .map(|character| {
            (0..=u8::MAX).find(|byte| {
                recto_document::decode_text_string(&[*byte])
                    .chars()
                    .eq([character])
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rc4_matches_the_published_vector() {
        assert_eq!(
            rc4(b"Key", b"Plaintext"),
            [0xBB, 0xF3, 0x16, 0xE8, 0xD9, 0x40, 0xAF, 0x0A, 0xD3]
        );
    }

    #[test]
    fn legacy_passwords_use_the_document_encoding() {
        assert_eq!(encode_legacy_password("aß€"), Some(vec![b'a', 0xDF, 0xA0]));
        assert_eq!(encode_legacy_password("Ж"), None);
    }
}
