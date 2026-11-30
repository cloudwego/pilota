use pilota::{
    Bytes,
    thrift::{TInputProtocol, TType, binary::TBinaryProtocol, compact::TCompactInputProtocol},
};

#[test]
fn binary_and_compact_read_strings() {
    fn assert_strings(mut protocol: impl TInputProtocol) {
        assert_eq!(protocol.read_string().unwrap(), "ASCII 中文");
        assert_eq!(protocol.read_faststr().unwrap(), "ASCII 中文");
    }

    let text = "ASCII 中文".as_bytes();
    let binary = [0, 0, 0, text.len() as u8];
    let compact = [text.len() as u8];
    let mut bytes = Bytes::from([binary.as_slice(), text, &binary, text].concat());
    assert_strings(TBinaryProtocol::new(&mut bytes, true));
    assert!(bytes.is_empty());
    let mut bytes = Bytes::from([compact.as_slice(), text, &compact, text].concat());
    assert_strings(TCompactInputProtocol::new(&mut bytes));
    assert!(bytes.is_empty());
}

#[test]
fn final_string_reuses_owned_input() {
    fn assert_reused(mut protocol: impl TInputProtocol<Buf = Bytes>) {
        let allocation = protocol.buf().as_ptr();
        let text = protocol.read_string().unwrap();
        assert_eq!(text, "abc");
        assert_eq!(text.as_ptr(), allocation);
        assert!(protocol.buf().is_empty());
    }

    let mut binary = Bytes::from(b"\0\0\0\x03abc".to_vec());
    assert_reused(TBinaryProtocol::new(&mut binary, true));
    let mut compact = Bytes::from(b"\x03abc".to_vec());
    assert_reused(TCompactInputProtocol::new(&mut compact));
}

#[test]
fn truncated_strings_report_size_limit() {
    use pilota::thrift::{ProtocolExceptionKind, ThriftException};

    for (compact, bytes) in [(false, b"\0\0\0\x02a".as_slice()), (true, b"\x02a")] {
        let mut input = Bytes::from_static(bytes);
        let mut fast_input = input.clone();
        let (string, faststr) = if compact {
            (
                TCompactInputProtocol::new(&mut input).read_string(),
                TCompactInputProtocol::new(&mut fast_input).read_faststr(),
            )
        } else {
            (
                TBinaryProtocol::new(&mut input, true).read_string(),
                TBinaryProtocol::new(&mut fast_input, true).read_faststr(),
            )
        };
        for error in [string.unwrap_err(), faststr.unwrap_err()] {
            assert!(
                matches!(error, ThriftException::Protocol(ref error) if error.kind() == ProtocolExceptionKind::SizeLimit),
                "{error:?}"
            );
        }
    }
}

#[test]
fn compact_skip_handles_inline_bool_varints_binary_and_nested_fields() {
    let bytes = Bytes::from_static(&[
        0x11, 0x15, 2, 0x18, 2, 0xff, 0xfe, 0x1c, 0x45, 2, 0, 0x15, 4, 0, 42,
    ]);
    let mut input = bytes.clone();
    let mut p = TCompactInputProtocol::new(&mut input);
    assert_eq!(p.skip(TType::Struct).unwrap(), bytes.len() - 1);
    assert_eq!(p.read_byte().unwrap(), 42);
}

#[test]
fn compact_nested_struct_restores_parent_field_id() {
    let mut input = Bytes::from_static(&[0x1c, 0x45, 2, 0, 0x15, 4, 0]);
    let mut p = TCompactInputProtocol::new(&mut input);
    p.read_struct_begin().unwrap();
    assert_eq!(p.read_field_begin().unwrap().id, Some(1));
    p.skip(TType::Struct).unwrap();
    assert_eq!(p.read_field_begin().unwrap().id, Some(2));
    assert_eq!(p.read_i32().unwrap(), 2);
    assert_eq!(p.read_field_begin().unwrap().field_type, TType::Stop);
    p.read_struct_end().unwrap();
}

#[test]
fn invalid_byte_lengths_are_errors() {
    for value in [&[0xff, 0xff, 0xff, 0xff][..], &[0x7f, 0xff, 0xff, 0xff][..]] {
        let mut input = Bytes::copy_from_slice(value);
        assert!(TBinaryProtocol::new(&mut input, true).read_bytes().is_err());
    }
    let mut input = Bytes::from_static(&[0xff, 0xff, 0xff, 0xff, 0x0f]);
    assert!(
        TCompactInputProtocol::new(&mut input)
            .read_bytes_vec()
            .is_err()
    );
}

#[test]
fn read_ext_preserves_strings_and_no_remaining_error() {
    use pilota::thrift::rw_ext::{IOError, ReadExt};

    let text = "ASCII 中文";
    let mut input = Bytes::from_static(text.as_bytes());
    assert_eq!(input.read_to_string(text.len()).unwrap(), text);
    let IOError::NoRemaining(_) = input.read_to_string(1).unwrap_err();
}

#[test]
fn compact_skip_respects_depth_and_truncation() {
    let mut input = Bytes::from_static(&[0x1c, 0]);
    assert!(
        TCompactInputProtocol::new(&mut input)
            .skip_till_depth(TType::Struct, 1)
            .is_err()
    );
    let mut input = Bytes::from_static(&[0x18, 2, 1]);
    assert!(
        TCompactInputProtocol::new(&mut input)
            .skip(TType::Struct)
            .is_err()
    );
}
