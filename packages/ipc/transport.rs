use std::{io, path::Path};
#[cfg(unix)]
pub use tokio::net::{UnixListener as Server, UnixStream as Client};
#[cfg(unix)]
pub async fn dial(path: &Path) -> io::Result<Client> {
    Client::connect(path).await
}
#[cfg(windows)]
pub use windows::*;
#[cfg(windows)]
mod windows {
    use super::*;
    use tokio::net::windows::named_pipe::{
        ClientOptions, NamedPipeClient, NamedPipeServer, ServerOptions,
    };
    pub type Client = NamedPipeClient;
    fn name(id: uuid::Uuid) -> String {
        format!(r"\\.\pipe\shun-{id}")
    }
    pub async fn dial(path: &Path) -> io::Result<Client> {
        let id = std::fs::read_to_string(path)?
            .parse()
            .map_err(|_| io::Error::from(io::ErrorKind::InvalidData))?;
        for _ in 0..50 {
            match ClientOptions::new().open(name(id)) {
                Err(e) if e.raw_os_error() == Some(231) => {
                    tokio::time::sleep(std::time::Duration::from_millis(10)).await
                }
                result => return result,
            }
        }
        Err(io::ErrorKind::TimedOut.into())
    }
    pub struct Server {
        pipe: NamedPipeServer,
        name: String,
    }
    impl Server {
        pub fn bind(path: impl AsRef<Path>) -> io::Result<Self> {
            let id = uuid::Uuid::new_v4();
            let name = name(id);
            let pipe = ServerOptions::new()
                .reject_remote_clients(true)
                .first_pipe_instance(true)
                .create(&name)?;
            std::fs::write(path, id.to_string())?;
            Ok(Self { pipe, name })
        }
        pub async fn accept(&mut self) -> io::Result<(NamedPipeServer, ())> {
            self.pipe.connect().await?;
            let next = ServerOptions::new()
                .reject_remote_clients(true)
                .create(&self.name)?;
            Ok((std::mem::replace(&mut self.pipe, next), ()))
        }
    }
}
