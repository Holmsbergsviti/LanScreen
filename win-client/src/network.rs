//! Client networking — connects to server, receives video, sends input.

use std::collections::HashMap;
use std::sync::Arc;

use anyhow::{Context, Result};
use log::{error, info, warn};
use tokio::net::{TcpStream, UdpSocket};
use tokio::sync::{mpsc, watch};

use lanscreen_common::framing::{self, parse_chunk};
use lanscreen_common::{
    ClientHello, ControlMessage, InputEvent, ServerHello, CONTROL_PORT, VIDEO_PORT,
};

/// A fully reassembled video frame.
pub struct ReceivedFrame {
    pub seq: u64,
    pub timestamp_us: u64,
    pub data: Vec<u8>,
}

/// Handle to the server connection.
pub struct ServerConnection {
    /// Send input events here — they go to the server over TCP.
    pub input_tx: mpsc::Sender<InputEvent>,
    /// Receive reassembled video frames.
    pub frame_rx: mpsc::Receiver<ReceivedFrame>,
    /// Display parameters from the server.
    pub server_hello: ServerHello,
    /// Signals when disconnected.
    pub connected: watch::Receiver<bool>,
}

/// Connect to the server, handshake, then spawn TCP + UDP tasks.
pub async fn connect_to_server(server_ip: &str) -> Result<ServerConnection> {
    // TCP connect
    let addr = format!("{server_ip}:{CONTROL_PORT}");
    info!("Connecting to {addr}...");
    let mut tcp_stream = TcpStream::connect(&addr)
        .await
        .context("connect to server")?;
    info!("TCP connected to {addr}");

    // Handshake: read server hello, send client hello
    let server_hello: ServerHello = framing::recv_hello(&mut tcp_stream).await?;
    info!(
        "Server: {}x{} @ {}Hz (v{})",
        server_hello.display_width,
        server_hello.display_height,
        server_hello.refresh_rate,
        server_hello.version,
    );

    let client_hello = ClientHello {
        version: 1,
        client_name: hostname::get()
            .map(|h| h.to_string_lossy().to_string())
            .unwrap_or_else(|_| "LanScreen-Client".to_string()),
    };
    framing::send_hello(&mut tcp_stream, &client_hello).await?;
    info!("Sent ClientHello as \"{}\"", client_hello.client_name);

    // Bind UDP to receive video
    let udp_socket = Arc::new(
        UdpSocket::bind(("0.0.0.0", VIDEO_PORT))
            .await
            .context("bind UDP video port")?,
    );
    info!("UDP listening on 0.0.0.0:{VIDEO_PORT}");

    // Channels
    let (input_tx, input_rx) = mpsc::channel::<InputEvent>(256);
    let (frame_tx, frame_rx) = mpsc::channel::<ReceivedFrame>(4);
    let (connected_tx, connected_rx) = watch::channel(true);

    // Spawn workers
    tokio::spawn(tcp_send_loop(tcp_stream, input_rx, connected_tx));
    tokio::spawn(udp_recv_loop(udp_socket, frame_tx));

    Ok(ServerConnection {
        input_tx,
        frame_rx,
        server_hello,
        connected: connected_rx,
    })
}

/// Send input events and control messages to the server over TCP.
async fn tcp_send_loop(
    mut stream: TcpStream,
    mut input_rx: mpsc::Receiver<InputEvent>,
    connected_tx: watch::Sender<bool>,
) {
    while let Some(event) = input_rx.recv().await {
        let msg = ControlMessage::Input(event);
        if let Err(e) = framing::send_control(&mut stream, &msg).await {
            error!("TCP send error: {e}");
            break;
        }
    }
    let _ = connected_tx.send(false);
    info!("TCP send loop ended");
}

/// Receive UDP chunks and reassemble into complete frames.
async fn udp_recv_loop(socket: Arc<UdpSocket>, frame_tx: mpsc::Sender<ReceivedFrame>) {
    let mut buf = vec![0u8; 2048];

    // Partial frame assembly: seq → (chunks received, total expected, data buffer)
    let mut pending: HashMap<u64, PendingFrame> = HashMap::new();
    let mut last_delivered_seq: u64 = 0;

    loop {
        let (len, _addr) = match socket.recv_from(&mut buf).await {
            Ok(r) => r,
            Err(e) => {
                error!("UDP recv error: {e}");
                break;
            }
        };

        let (header, chunk_data) = match parse_chunk(&buf[..len]) {
            Ok(r) => r,
            Err(e) => {
                warn!("Bad UDP packet: {e}");
                continue;
            }
        };

        // Skip old frames
        if header.seq < last_delivered_seq {
            continue;
        }

        let entry = pending.entry(header.seq).or_insert_with(|| PendingFrame {
            timestamp_us: header.timestamp_us,
            total_chunks: header.chunk_count,
            received: 0,
            data: vec![0u8; header.data_len as usize],
        });

        // Copy chunk into the right position
        let offset = header.chunk_index as usize * lanscreen_common::framing::UDP_CHUNK_PAYLOAD;
        let end = (offset + chunk_data.len()).min(entry.data.len());
        entry.data[offset..end].copy_from_slice(&chunk_data[..end - offset]);
        entry.received += 1;

        // Check if frame is complete
        if entry.received >= entry.total_chunks {
            let frame = pending.remove(&header.seq).unwrap();
            last_delivered_seq = header.seq;

            // Clean up any older incomplete frames
            pending.retain(|&seq, _| seq > header.seq);

            let received = ReceivedFrame {
                seq: header.seq,
                timestamp_us: frame.timestamp_us,
                data: frame.data,
            };

            if frame_tx.send(received).await.is_err() {
                break; // receiver dropped
            }
        }
    }
    info!("UDP recv loop ended");
}

struct PendingFrame {
    timestamp_us: u64,
    total_chunks: u16,
    received: u16,
    data: Vec<u8>,
}
