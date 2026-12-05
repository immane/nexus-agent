use std::io::Cursor;

use super::*;

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> io::Result<Self> {
        let nonce = u128::from_ne_bytes(crate::random::random_128()?);
        let root = std::env::temp_dir().join(format!("nxa-mxc-install-{nonce:032x}"));
        fs::create_dir(&root)?;
        Ok(Self(root))
    }

    fn app_data(&self) -> io::Result<AppData> {
        let project = self.0.join("project");
        let app_data = self.0.join("app-data");
        fs::create_dir(&project)?;
        fs::create_dir(&app_data)?;
        AppData::open_at(&app_data, &project)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.0) {
            eprintln!("MXC private installation fixture cleanup failed: {error}");
        }
    }
}

#[test]
fn unverified_archive_or_installation_is_not_used_or_overwritten() -> io::Result<()> {
    let root = Fixture::new()?;
    let app_data = root.app_data()?;
    let area = app_data.open_area(AppDataArea::MxcRuntime)?;
    let result = InstalledComponent::open_in(&app_data, || Ok(Cursor::new(b"not a component")));
    assert_eq!(result.err().unwrap().kind(), io::ErrorKind::InvalidData);
    for (name, limit) in MEMBERS {
        assert!(area.read(OsStr::new(name), limit)?.is_none());
    }
    area.try_writer()?
        .create_new(OsStr::new(MEMBERS[2].0), b"wrong executor")?;
    let result = InstalledComponent::open_in::<Cursor<Vec<u8>>>(&app_data, || {
        panic!("an altered installation must be refused before downloading")
    });
    assert_eq!(result.err().unwrap().kind(), io::ErrorKind::InvalidData);
    assert_eq!(
        area.read(OsStr::new(MEMBERS[2].0), MEMBERS[2].1)?
            .as_deref(),
        Some(b"wrong executor".as_slice())
    );
    Ok(())
}

#[test]
#[ignore = "supply the exact candidate via NXA_MXC_COMPONENT_ZIP"]
fn resumes_a_verified_partial_install_and_reuses_it_offline() -> io::Result<()> {
    let source =
        PathBuf::from(std::env::var_os("NXA_MXC_COMPONENT_ZIP").expect("set candidate path"));
    let root = Fixture::new()?;
    let app_data = root.app_data()?;
    let mut bytes = Vec::new();
    fs::File::open(&source)?
        .take(MAX_ARCHIVE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    let archive = verify_archive(&bytes)?;
    let (name, contents) = archive.files().next().unwrap();
    app_data
        .open_area(AppDataArea::MxcRuntime)?
        .try_writer()?
        .create_new(OsStr::new(name), contents)?;
    let installed = InstalledComponent::open_in(&app_data, || fs::File::open(source))?;
    let executor = installed.executor_path()?;
    assert!(executor.is_file());
    let cached = InstalledComponent::open_in::<Cursor<Vec<u8>>>(&app_data, || {
        panic!("complete verified installation must stay offline")
    })?;
    assert_eq!(cached.executor_path()?, executor);
    fs::write(executor.with_file_name("unexpected.dll"), b"fixture")?;
    assert_eq!(
        installed.executor_path().unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    Ok(())
}
