use super::copy::stream_data;
use miniz_oxide::deflate::compress_to_vec_zlib;
use miniz_oxide::inflate::{TINFLStatus, decompress_to_vec_zlib_with_limit};
use recto_document::hayro_syntax::object::{Name, Object, Stream};

const CONTENT_LIMIT: usize = 256 * 1024 * 1024;
const PACKED_CONTENT_LIMIT: usize = 16 * 1024 * 1024;
const COMPRESSION_LEVEL: u8 = 1;

pub(super) fn pack(content: &[u8], entries: &mut Vec<u8>) -> Vec<u8> {
    entries.extend_from_slice(b" /Filter /FlateDecode");
    compress_to_vec_zlib(content, COMPRESSION_LEVEL)
}

pub(super) fn join<'a>(streams: impl Iterator<Item = Stream<'a>>) -> Vec<u8> {
    let mut content = Vec::new();
    for stream in streams {
        let room = CONTENT_LIMIT.saturating_sub(content.len());
        if let Some(part) = unpack_within(&stream, room) {
            content.extend_from_slice(&part);
            content.push(b'\n');
        }
    }
    content
}

pub(super) fn unpack(stream: &Stream<'_>) -> Option<Vec<u8>> {
    unpack_within(stream, CONTENT_LIMIT)
}

fn unpack_within(stream: &Stream<'_>, limit: usize) -> Option<Vec<u8>> {
    let dictionary = stream.dict();
    let is_plain_flate = match dictionary.get::<Object<'_>>("Filter") {
        Some(Object::Name(name)) => name.as_ref() == b"FlateDecode",
        Some(Object::Array(names)) => {
            let mut names = names.iter::<Name<'_>>();
            names.next().as_deref() == Some(b"FlateDecode") && names.next().is_none()
        }
        _ => false,
    };
    if is_plain_flate && !dictionary.contains_key("DecodeParms") {
        match decompress_to_vec_zlib_with_limit(&stream_data(stream), limit) {
            Ok(data) => return Some(data),
            Err(failure) if failure.status == TINFLStatus::HasMoreOutput => return None,
            Err(_) => {}
        }
    }
    let packed = stream_data(stream);
    if packed.len() > PACKED_CONTENT_LIMIT {
        return None;
    }
    let data = stream.decoded_data().ok()?;
    (data.len() <= limit).then(|| data.into_owned())
}
