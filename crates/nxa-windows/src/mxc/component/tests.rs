use std::io::Write;
use std::{env, fs};

use zip::{System, ZipWriter, write::SimpleFileOptions};

use super::*;

const IMAGE: &[u8] = b"synthetic image";
const FILES: [(&str, &[u8]); 3] = [
    ("LICENSE.md", b"synthetic license"),
    ("manifest.json", b"{}"),
    ("wxc-exec.exe", IMAGE),
];

fn fixture_options() -> SimpleFileOptions {
    // The pinned release packer emits Unix ZIP metadata on every host.
    SimpleFileOptions::default()
        .system(System::Unix)
        .compression_method(CompressionMethod::Deflated)
        .unix_permissions(0o644)
}

fn fixture(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for &(name, contents) in files {
        writer.start_file(name, fixture_options()).unwrap();
        writer.write_all(contents).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

#[test]
fn returns_only_the_verified_inventory_under_fixed_names() {
    let archive = fixture(&[FILES[2], FILES[0], FILES[1]]);
    let component = verify(&archive, hash(&archive), hash(IMAGE)).unwrap();
    assert_eq!(component.files().collect::<Vec<_>>(), FILES);
}

#[test]
fn refuses_tampering_before_parsing_and_rejects_a_wrong_image() {
    let archive = fixture(&FILES);
    let expected = hash(&archive);
    let mut tampered = archive.clone();
    tampered[0] ^= 1;
    assert_eq!(
        verify(&tampered, expected, hash(IMAGE))
            .err()
            .unwrap()
            .to_string(),
        "MXC component archive digest or size mismatch"
    );
    assert_eq!(
        verify(&archive, expected, hash(b"wrong image"))
            .err()
            .unwrap()
            .to_string(),
        "MXC component executor digest mismatch"
    );
}

#[test]
fn refuses_missing_unexpected_or_oversized_entries() {
    for entries in [
        &FILES[..2],
        &[FILES[0], FILES[1], ("../wxc-exec.exe", IMAGE)],
        &[
            ("LICENSE.md", &vec![b'x'; MEMBERS[0].1 + 1]),
            FILES[1],
            FILES[2],
        ],
    ] {
        let archive = fixture(entries);
        assert!(verify(&archive, hash(&archive), hash(IMAGE)).is_err());
    }
}

#[test]
fn refuses_a_link_with_an_expected_member_name() {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = fixture_options();
    for (name, data) in &FILES[1..] {
        writer.start_file(*name, options).unwrap();
        writer.write_all(data).unwrap();
    }
    writer
        .add_symlink("LICENSE.md", "manifest.json", options)
        .unwrap();
    let archive = writer.finish().unwrap().into_inner();
    assert!(verify(&archive, hash(&archive), hash(IMAGE)).is_err());
}

#[test]
fn recognizes_complete_and_partial_installations_but_rejects_changed_members() {
    let digests = FILES.map(|(_, data)| hash(data));
    let inspect = |entries: &[(&str, &[u8])]| {
        missing_members(&digests, |name, _| {
            Ok(entries
                .iter()
                .find(|&&(entry, _)| entry == name)
                .map(|&(_, content)| content.to_vec()))
        })
    };
    assert_eq!(inspect(&FILES).unwrap(), [false; 3]);
    assert_eq!(inspect(&FILES[..2]).unwrap(), [false, false, true]);
    assert!(inspect(&[(FILES[0].0, b"wrong license")]).is_err());
}

#[test]
#[ignore = "supply the exact candidate via NXA_MXC_COMPONENT_ZIP"]
fn verifies_the_real_candidate_without_launching_it() {
    let path = env::var_os("NXA_MXC_COMPONENT_ZIP").expect("set NXA_MXC_COMPONENT_ZIP");
    let mut bytes = Vec::new();
    fs::File::open(path)
        .unwrap()
        .take(MAX_ARCHIVE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .unwrap();
    let component = verify_archive(&bytes).unwrap();
    assert_eq!(component.files().count(), 3);
    for ((_, data), digest) in component.files().zip(MEMBER_DIGESTS) {
        assert_eq!(hash(data), digest);
    }
}
