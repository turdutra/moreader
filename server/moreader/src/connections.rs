//! How connections behave.
//!
//! Those that nobody uses end. axum closes none of them by itself, so a phone that changes from Wi-Fi to
//! mobile data would leave one behind each time, for as long as the server runs.
//!
//! What is written is sent at once (`TCP_NODELAY`, ADR 0037). Otherwise the system holds back every piece
//! that does not fill a packet until the client has confirmed what came before it: the end of every page
//! and every small range of a book would wait for one more trip to the phone and back.

use std::io;
use std::net::SocketAddr;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;

use axum::Router;
use axum::extract::Request;
use axum::extract::connect_info::{ConnectInfo, Connected, IntoMakeServiceWithConnectInfo};
use axum::middleware::{self, Next};
use axum::serve::{IncomingStream, Listener};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::TcpStream;
use tokio::time::{Instant, Sleep};

/// How long nothing may move in either direction. Long: a paused audiobook leaves its download half
/// read, and a request that works for a while sends nothing meanwhile.
pub const IDLE: Duration = Duration::from_secs(60 * 60);

/// A listener whose connections send at once, and end when nothing was read or written for a while.
pub struct ClosingIdle<L> {
    pub listener: L,
    pub idle: Duration,
}

impl<L: Listener<Io = TcpStream, Addr = SocketAddr>> Listener for ClosingIdle<L> {
    type Io = Idle<TcpStream>;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        let (io, address) = self.listener.accept().await;
        if let Err(error) = io.set_nodelay(true) {
            // It is only slower.
            tracing::debug!(%error, "cannot set TCP_NODELAY");
        }
        (Idle::new(io, self.idle), address)
    }

    fn local_addr(&self) -> io::Result<Self::Addr> {
        self.listener.local_addr()
    }
}

/// The other end of a connection of [`ClosingIdle`].
#[derive(Debug, Clone, Copy)]
pub struct Peer(SocketAddr);

impl<L: Listener<Io = TcpStream, Addr = SocketAddr>> Connected<IncomingStream<'_, ClosingIdle<L>>>
    for Peer
{
    fn connect_info(stream: IncomingStream<'_, ClosingIdle<L>>) -> Self {
        Self(*stream.remote_addr())
    }
}

/// `app` as [`ClosingIdle`] serves it. The handlers ask for `ConnectInfo<SocketAddr>` (the rate limits go
/// by it), which axum itself fills in only for its own listeners.
pub fn service(app: Router) -> IntoMakeServiceWithConnectInfo<Router, Peer> {
    async fn address(mut request: Request, next: Next) -> axum::response::Response {
        if let Some(ConnectInfo(Peer(address))) = request.extensions().get().copied() {
            request.extensions_mut().insert(ConnectInfo(address));
        }
        next.run(request).await
    }
    app.layer(middleware::from_fn(address))
        .into_make_service_with_connect_info::<Peer>()
}

pub struct Idle<T> {
    io: T,
    idle: Duration,
    until: Pin<Box<Sleep>>,
}

impl<T> Idle<T> {
    fn new(io: T, idle: Duration) -> Self {
        Self {
            io,
            idle,
            until: Box::pin(tokio::time::sleep(idle)),
        }
    }

    /// Pass on what the connection said. When it waits, wait for the end of the idle time too.
    fn watch<R>(
        &mut self,
        cx: &mut Context<'_>,
        polled: Poll<io::Result<R>>,
    ) -> Poll<io::Result<R>> {
        if polled.is_ready() {
            let until = Instant::now() + self.idle;
            self.until.as_mut().reset(until);
            return polled;
        }
        match self.until.as_mut().poll(cx) {
            Poll::Ready(()) => Poll::Ready(Err(io::ErrorKind::TimedOut.into())),
            Poll::Pending => Poll::Pending,
        }
    }
}

impl<T: AsyncRead + Unpin> AsyncRead for Idle<T> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let polled = Pin::new(&mut self.io).poll_read(cx, buf);
        self.watch(cx, polled)
    }
}

impl<T: AsyncWrite + Unpin> AsyncWrite for Idle<T> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let polled = Pin::new(&mut self.io).poll_write(cx, buf);
        self.watch(cx, polled)
    }

    fn poll_write_vectored(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bufs: &[io::IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        let polled = Pin::new(&mut self.io).poll_write_vectored(cx, bufs);
        self.watch(cx, polled)
    }

    fn is_write_vectored(&self) -> bool {
        self.io.is_write_vectored()
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.io).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.io).poll_shutdown(cx)
    }
}

#[cfg(test)]
mod tests {
    use axum::routing::get;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    use super::*;

    async fn server(idle: Duration) -> SocketAddr {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let who = async |ConnectInfo(from): ConnectInfo<SocketAddr>| format!("hello {}", from.ip());
        let app = Router::new().route("/", get(who));
        tokio::spawn(async move {
            axum::serve(ClosingIdle { listener, idle }, service(app))
                .await
                .unwrap();
        });
        address
    }

    async fn ask(connection: &mut TcpStream) -> String {
        connection
            .write_all(b"GET / HTTP/1.1\r\nHost: x\r\n\r\n")
            .await
            .unwrap();
        let mut buffer = [0; 1024];
        let n = connection.read(&mut buffer).await.unwrap();
        String::from_utf8_lossy(&buffer[..n]).into_owned()
    }

    #[tokio::test]
    async fn what_is_written_is_sent_at_once() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let mut listener = ClosingIdle {
            listener,
            idle: IDLE,
        };
        let (client, (served, _)) = tokio::join!(TcpStream::connect(address), listener.accept());
        client.unwrap();
        assert!(served.io.nodelay().unwrap());
    }

    #[tokio::test]
    async fn a_connection_nobody_uses_is_closed_and_one_in_use_is_not() {
        let address = server(Duration::from_millis(600)).await;
        let mut silent = TcpStream::connect(address).await.unwrap();
        let mut used = TcpStream::connect(address).await.unwrap();
        for _ in 0..6 {
            assert!(ask(&mut used).await.ends_with("hello 127.0.0.1"));
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        // Closed from the other side: the end of the stream (or a reset), not a wait.
        let mut rest = Vec::new();
        let ended = tokio::time::timeout(Duration::from_secs(5), silent.read_to_end(&mut rest));
        let _ = ended.await.expect("the silent connection is closed");
        assert!(rest.is_empty());
        assert!(ask(&mut used).await.ends_with("hello 127.0.0.1"));
    }
}
