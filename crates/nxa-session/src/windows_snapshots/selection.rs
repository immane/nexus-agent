//! One private desktop selection per NTFS checkout. It is presentation
//! state only; neither slot grants access to a session or restores a run.

use std::ffi::OsStr;
use std::io;

use nxa_core::SessionId;
use nxa_windows::ntfs::PrivateDirectory;

const SLOTS: [&str; 2] = ["last-view-a", "last-view-b"];
const MAX_BYTES: usize = 256;

pub struct WindowsDesktopSelection {
    directory: PrivateDirectory,
}

struct Slot {
    bytes: Vec<u8>,
    generation: u64,
    session: Option<SessionId>,
}

impl WindowsDesktopSelection {
    pub(super) fn open(project_store: &PrivateDirectory) -> io::Result<Self> {
        Ok(Self {
            directory: project_store.open_child(OsStr::new("desktop-view"))?,
        })
    }

    fn read_slots(&self) -> io::Result<[Option<Slot>; 2]> {
        let load = |name| self.directory.read(OsStr::new(name), MAX_BYTES);
        let slots = [load(SLOTS[0])?, load(SLOTS[1])?];
        let [a, b] = slots.map(|bytes| bytes.map(decode).transpose());
        let (a, b) = (a?, b?);
        if matches!((&a, &b), (Some(a), Some(b)) if a.generation == b.generation) {
            return Err(invalid_slot());
        }
        Ok([a, b])
    }

    pub fn load(&self) -> io::Result<Option<SessionId>> {
        let _writer = self.directory.try_writer()?;
        Ok(self
            .read_slots()?
            .into_iter()
            .flatten()
            .max_by_key(|slot| slot.generation)
            .and_then(|slot| slot.session))
    }

    pub fn save(&self, session: Option<&SessionId>) -> io::Result<()> {
        let mut writer = self.directory.try_writer()?;
        let slots = self.read_slots()?;
        let generation = |index: usize| slots[index].as_ref().map_or(0, |slot| slot.generation);
        let current = usize::from(generation(1) > generation(0));
        if slots[current]
            .as_ref()
            .and_then(|slot| slot.session.as_ref())
            == session
        {
            return Ok(());
        }
        let next = 1 - current;
        let generation = generation(current)
            .checked_add(1)
            .ok_or_else(invalid_slot)?;
        let mut bytes = generation.to_le_bytes().to_vec();
        if let Some(session) = session {
            bytes.extend_from_slice(session.as_str().as_bytes());
        }
        if bytes.len() > MAX_BYTES {
            return Err(invalid_slot());
        }
        // Only retire the older slot. A failed publication, or an exit
        // between retirement and publication, leaves the latest one intact.
        let leaf = OsStr::new(SLOTS[next]);
        if let Some(old) = &slots[next] {
            writer.prepare_retirement(leaf, &old.bytes)?.retire()?;
        }
        writer.create_new(leaf, &bytes)
    }
}

fn decode(bytes: Vec<u8>) -> io::Result<Slot> {
    let (header, payload) = bytes.split_at_checked(8).ok_or_else(invalid_slot)?;
    let generation = u64::from_le_bytes(header.try_into().expect("eight-byte generation"));
    if generation == 0 {
        return Err(invalid_slot());
    }
    let session = if payload.is_empty() {
        None
    } else {
        let id = std::str::from_utf8(payload).map_err(|_| invalid_slot())?;
        Some(SessionId::new(id).map_err(|_| invalid_slot())?)
    };
    Ok(Slot {
        bytes,
        generation,
        session,
    })
}

fn invalid_slot() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "invalid Windows desktop selection",
    )
}
