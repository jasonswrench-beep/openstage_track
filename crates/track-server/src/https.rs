//! The https door for lessons on other websites. WebKit, which shows courses on
//! a Mac, lets no https page reach http://127.0.0.1. Nobody can have a
//! certificate for this computer that browsers trust, so Track makes one each
//! time it starts, keeps its key in memory, and has its own web view accept it.

use std::io;
use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use axum::serve::Listener;
use axum::Router;
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio_rustls::rustls::crypto::aws_lc_rs;
use tokio_rustls::rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer};
use tokio_rustls::rustls::ServerConfig;
use tokio_rustls::server::TlsStream;
use tokio_rustls::TlsAcceptor;

/// A browser on the same computer needs far less.
const HANDSHAKE: Duration = Duration::from_secs(10);

struct Identity {
    certificate: CertificateDer<'static>,
    config: Arc<ServerConfig>,
}

static OWN: OnceLock<Identity> = OnceLock::new();

/// The certificate (DER) that the web view has to accept from 127.0.0.1, and
/// only exactly this one. `None` before the first server has started.
pub fn own_certificate() -> Option<&'static [u8]> {
    OWN.get().map(|own| own.certificate.as_ref())
}

fn identity() -> io::Result<&'static Identity> {
    if let Some(own) = OWN.get() {
        return Ok(own);
    }
    let made =
        rcgen::generate_simple_self_signed(["127.0.0.1".to_string()]).map_err(io::Error::other)?;
    let certificate = made.cert.der().clone();
    let key = PrivatePkcs8KeyDer::from(made.signing_key.serialize_der());
    let mut config = ServerConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider()))
        .with_safe_default_protocol_versions()
        .and_then(|builder| {
            builder
                .with_no_client_auth()
                .with_single_cert(vec![certificate.clone()], key.into())
        })
        .map_err(io::Error::other)?;
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    let config = Arc::new(config);
    Ok(OWN.get_or_init(|| Identity {
        certificate,
        config,
    }))
}

/// Listens on 127.0.0.1, on a free port the system picks.
pub struct Door {
    listener: TcpListener,
    acceptor: TlsAcceptor,
}

impl Door {
    pub fn open() -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        listener.set_nonblocking(true)?;
        Ok(Self {
            listener,
            acceptor: TlsAcceptor::from(Arc::clone(&identity()?.config)),
        })
    }

    pub fn address(&self) -> io::Result<SocketAddr> {
        self.listener.local_addr()
    }

    pub async fn serve(self, app: Router) -> io::Result<()> {
        let address = self.address()?;
        let mut listener = tokio::net::TcpListener::from_std(self.listener)?;
        let (sender, ready) = mpsc::channel(16);
        // Each connection is agreed on by itself, so that a slow one holds up no other.
        tokio::spawn(async move {
            loop {
                let (stream, peer) = Listener::accept(&mut listener).await;
                let agreed = self.acceptor.accept(stream);
                let sender = sender.clone();
                tokio::spawn(async move {
                    if let Ok(Ok(stream)) = tokio::time::timeout(HANDSHAKE, agreed).await {
                        let _ = sender.send((stream, peer)).await;
                    }
                });
            }
        });
        axum::serve(Agreed { ready, address }, app).await
    }
}

/// Connections that are ready to carry requests.
struct Agreed {
    ready: mpsc::Receiver<(TlsStream<TcpStream>, SocketAddr)>,
    address: SocketAddr,
}

impl Listener for Agreed {
    type Io = TlsStream<TcpStream>;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        match self.ready.recv().await {
            Some(connection) => connection,
            // The server is stopping.
            None => std::future::pending().await,
        }
    }

    fn local_addr(&self) -> io::Result<Self::Addr> {
        Ok(self.address)
    }
}
