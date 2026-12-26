//! Server networking — TCP control channel and UDP video streaming.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Instant;

use anyhow::{Context, Result};
use log::{error, info, warn};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::{mpsc, watch};

use lanscreen_common::framing::{self, chunk_frame};
use lanscreen_common::{
    ClientHello, ControlMessage, InputEvent, ServerHello, CONTROL_PORT, VIDEO_PORT,
};

/// Encoded frame ready to send.
pub struct FrameData {
    pub data: Vec<u8>,
    pub timestamp_us: u64,
}

/// Handle to the connected client.
pub struct ClientConnection {
    /// Send encoded video frames here — they get chunked and sent via UDP.
    pub frame_tx: mpsc::Sender<FrameData>,
    /// Receive input events from the client.
    pub input_rx: mpsc::Receiver<InputEvent>,
    /// Signals when the client disconnects.
    pub connected: watch::Receiver<bool>,
}

/// Listen for a client, handshake, then spawn TCP + UDP tasks.
pub async fn run_server(
    display_width: u32,
    display_height: u32,
    refresh_rate: u8,
) -> Result<ClientConnection> {
    // Bind TCP
    let tcp_listener = TcpListener::bind(("0.0.0.0", CONTROL_PORT))
        .await
        .context("bind TCP control port")?;
    info!("TCP listening on 0.0.0.0:{CONTROL_PORT}");

    // Bind UDP
    let udp_socket = Arc::new(
        UdpSocket::bind(("0.0.0.0", VIDEO_PORT))
            .await
            .context("bind UDP video port")?,
    );
    info!("UDP bound on 0.0.0.0:{VIDEO_PORT}");

    // Wait for a client
    info!("Waiting for client connection...");
    let (mut tcp_stream, client_addr) = tcp_listener.accept().await.context("accept TCP")?;
    info!("Client connected from {client_addr}");

    // Handshake: server sends hello first, then reads client hello
    let hello = ServerHello {
        version: 1,
        display_width,
        display_height,
        refresh_rate,
    };
    framing::send_hello(&mut tcp_stream, &hello).await?;
    info!("Sent ServerHello ({display_width}x{display_height} @ {refresh_rate}Hz)");

    let client_hello: ClientHello = framing::recv_hello(&mut tcp_stream).await?;
    info!(
        "Received ClientHello from \"{}\" (v{})",
        client_hello.client_name, client_hello.version
    );

    // Channels
    let (frame_tx, frame_rx) = mpsc::channel::<FrameData>(4);
    let (input_tx, input_rx) = mpsc::channel::<InputEvent>(256);
    let (connected_tx, connected_rx) = watch::channel(true);

    // UDP target = client IP + VIDEO_PORT
    let udp_target: SocketAddr = (client_addr.ip(), VIDEO_PORT).into();

    // Spawn workers
    tokio::spawn(tcp_control_loop(tcp_stream, input_tx, connected_tx));
    tokio::spawn(udp_send_loop(udp_socket, udp_target, frame_rx));

    Ok(ClientConnection {
        frame_tx,
        input_rx,
        connected: connected_rx,
    })
}

/// Read control messages from the client over TCP.
async fn tcp_control_loop(
    mut stream: TcpStream,
    input_tx: mpsc::Sender<InputEvent>,
    connected_tx: watch::Sender<bool>,
) {
    loop {
        match framing::recv_control(&mut stream).await {
            Ok(ControlMessage::Input(event)) => {
                if input_tx.send(event).await.is_err() {
                    break;
                }
            }
            Ok(ControlMessage::Disconnect) => {
                info!("Client sent disconnect");
                break;
            }
            Ok(ControlMessage::Ping(ts)) => {
                if let Err(e) =
                    framing::send_control(&mut stream, &ControlMessage::Pong(ts)).await
                {
                    warn!("Failed to send pong: {e}");
                    break;
                }
            }
            Ok(msg) => {
                warn!("Unexpected control message: {msg:?}");
            }
            Err(e) => {
                error!("TCP read error: {e}");
                break;
            }
        }
    }
    let _ = connected_tx.send(false);
    info!("TCP control loop ended");
}

/// Send encoded video frames as UDP chunks to the client.
async fn udp_send_loop(
    socket: Arc<UdpSocket>,
    target: SocketAddr,
    mut frame_rx: mpsc::Receiver<FrameData>,
) {
    let start = Instant::now();
    let mut seq: u64 = 0;

    while let Some(frame) = frame_rx.recv().await {
        let elapsed = start.elapsed().as_micros() as u64;
        let packets = chunk_frame(seq, elapsed, &frame.data);

        for packet in &packets {
            if let Err(e) = socket.send_to(packet, target).await {
                warn!("UDP send error: {e}");
                return;
            }
        }
        seq += 1;
    }
    info!("UDP send loop ended");
}
