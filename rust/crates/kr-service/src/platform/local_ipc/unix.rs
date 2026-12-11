use super::{CONTROL_IO, ExchangeError, RESPONSE_IO};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read, Write},
    os::unix::{
        ffi::OsStrExt,
        fs::{DirBuilderExt, FileTypeExt, MetadataExt, PermissionsExt},
        net::UnixStream as BlockingStream,
    },
    path::{Path, PathBuf},
};
use tokio::net::UnixListener;
pub(crate) use tokio::net::UnixStream as Stream;

/// Linux `sockaddr_un.sun_path` holds at most 108 bytes (including NUL).
/// When a state directory lives deep in the filesystem (e.g. portable extracts),
/// deterministically map the socket file into a private `0700` per-UID runtime
/// directory so `bind()` and `connect()` always stay well under 100 bytes.
fn resolve_socket_path(path: &Path) -> io::Result<PathBuf> {
    if path.as_os_str().as_bytes().len() <= 100 {
        return Ok(path.to_path_buf());
    }
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("operator socket missing parent directory"))?;
    let parent_meta = fs::metadata(parent)?;
    let uid = parent_meta.uid();
    let canonical = parent
        .canonicalize()
        .unwrap_or_else(|_| parent.to_path_buf())
        .join(
            path.file_name()
                .ok_or_else(|| io::Error::other("operator socket missing filename"))?,
        );
    let digest = Sha256::digest(canonical.as_os_str().as_bytes());
    let mut hex = String::with_capacity(24);
    for b in &digest[..12] {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    let base_dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|dir| {
            dir.as_os_str().as_bytes().len() <= 56
                && fs::metadata(dir).is_ok_and(|m| m.is_dir() && m.uid() == uid)
        })
        .map(|dir| dir.join("kr-ipc"))
        .unwrap_or_else(|| PathBuf::from(format!("/tmp/kr-ipc-{uid}")));
    if !base_dir.exists() {
        let mut builder = fs::DirBuilder::new();
        builder.mode(0o700);
        let _ = builder.create(&base_dir);
    }
    let meta = fs::symlink_metadata(&base_dir)?;
    if !meta.file_type().is_dir() || meta.uid() != uid {
        return Err(io::Error::other("runtime ipc socket directory untrusted"));
    }
    if (meta.permissions().mode() & 0o077) != 0 {
        fs::set_permissions(&base_dir, fs::Permissions::from_mode(0o700))?;
    }
    Ok(base_dir.join(format!("{hex}.sock")))
}

pub(crate) struct Listener {
    listener: UnixListener,
    _owner: Owner,
}
impl Listener {
    pub(crate) fn bind(path: &Path) -> io::Result<Self> {
        let resolved = resolve_socket_path(path)?;
        let (listener, owner) = Owner::bind(&resolved)?;
        Ok(Self {
            listener,
            _owner: owner,
        })
    }

    pub(crate) async fn accept(&self) -> io::Result<Stream> {
        self.listener.accept().await.map(|(stream, _)| stream)
    }

    pub(crate) async fn authenticate(&self, _stream: &mut Stream) -> io::Result<()> {
        Ok(())
    }
}

pub(crate) fn exchange(path: &Path, request: &[u8]) -> Result<Vec<u8>, ExchangeError> {
    let resolved = resolve_socket_path(path).map_err(|_| ExchangeError::Unavailable)?;
    let mut stream = BlockingStream::connect(&resolved).map_err(|_| ExchangeError::Unavailable)?;
    stream
        .set_write_timeout(Some(CONTROL_IO))
        .map_err(|_| ExchangeError::Unknown)?;
    stream
        .set_read_timeout(Some(RESPONSE_IO))
        .map_err(|_| ExchangeError::Unknown)?;
    stream
        .write_all(request)
        .map_err(|_| ExchangeError::Unknown)?;
    stream
        .shutdown(std::net::Shutdown::Write)
        .map_err(|_| ExchangeError::Unknown)?;
    let mut bytes = Vec::new();
    stream
        .take(32_769)
        .read_to_end(&mut bytes)
        .map_err(|_| ExchangeError::Unknown)?;
    Ok(bytes)
}

struct Owner {
    path: PathBuf,
    device: u64,
    inode: u64,
}
impl Owner {
    fn bind(path: &Path) -> io::Result<(UnixListener, Self)> {
        // The caller holds the instance lock. Never unlink a live listener or
        // any non-socket, even after an unclean process exit.
        match fs::symlink_metadata(path) {
            Ok(meta) if meta.file_type().is_socket() => match BlockingStream::connect(path) {
                Err(e) if e.kind() == io::ErrorKind::ConnectionRefused => fs::remove_file(path)?,
                _ => return Err(io::Error::other("operator socket path already active")),
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            _ => return Err(io::Error::other("operator socket path occupied")),
        }
        let listener = UnixListener::bind(path)?;
        let meta = fs::symlink_metadata(path)?;
        let owner = Self {
            path: path.to_owned(),
            device: meta.dev(),
            inode: meta.ino(),
        };
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
        Ok((listener, owner))
    }
}
impl Drop for Owner {
    fn drop(&mut self) {
        if let Ok(meta) = fs::symlink_metadata(&self.path)
            && meta.file_type().is_socket()
            && meta.dev() == self.device
            && meta.ino() == self.inode
        {
            let _ = fs::remove_file(&self.path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[tokio::test]
    async fn long_socket_path_binds_and_exchanges_cleanly() {
        let base = std::env::temp_dir().join(format!("kr-long-ipc-{}", std::process::id()));
        let deep = base
            .join("very-deep-directory-segment-alpha-0123456789")
            .join("very-deep-directory-segment-beta-0123456789")
            .join("friends-data");
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&deep).unwrap();
        fs::set_permissions(&deep, fs::Permissions::from_mode(0o700)).unwrap();
        let sock = deep.join("accounts.admin.sock");
        assert!(sock.as_os_str().as_bytes().len() > 108);

        let listener = Listener::bind(&sock).expect("bind deep socket");
        let server = tokio::spawn(async move {
            let mut stream = listener.accept().await.unwrap();
            let mut buf = Vec::new();
            stream.read_to_end(&mut buf).await.unwrap();
            assert_eq!(buf, b"ping");
            stream.write_all(b"pong").await.unwrap();
            stream.shutdown().await.unwrap();
        });
        let sock_clone = sock.clone();
        let reply = tokio::task::spawn_blocking(move || exchange(&sock_clone, b"ping"))
            .await
            .unwrap()
            .expect("exchange over deep socket");
        assert_eq!(reply, b"pong");
        server.await.unwrap();
        let _ = fs::remove_dir_all(&base);
    }
}
