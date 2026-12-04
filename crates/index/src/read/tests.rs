use std::io;

use inkra_vault::{FileIdentity, Loaded, Stamp, VaultError};

use crate::Read;
use crate::test_support::mtime;

#[test]
fn a_load_maps_to_its_read() {
    let stamp = Stamp {
        mtime: mtime(1),
        size: 5,
    };
    let loaded = Loaded {
        text: "alpha".to_owned(),
        stamp,
        identity: FileIdentity {
            device: 1,
            inode: 1,
        },
    };
    let failed = |kind| {
        Err(VaultError::Io {
            path: "a.md".into(),
            source: io::Error::from(kind),
        })
    };

    let text = Read::Text {
        text: "alpha".into(),
        stamp,
    };
    assert_eq!(Read::from(Ok(loaded)), text);
    assert_eq!(Read::from(failed(io::ErrorKind::NotFound)), Read::Gone);
    let not_utf8 = Err(VaultError::NotUtf8 {
        path: "a.md".into(),
    });
    assert_eq!(Read::from(not_utf8), Read::NotUtf8);
    assert_eq!(
        Read::from(failed(io::ErrorKind::PermissionDenied)),
        Read::Failed
    );
}
