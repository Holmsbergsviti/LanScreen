//! Length-prefixed TCP framing and UDP chunk helpers.
//!
//! TCP messages are sent as: [4-byte big-endian length][bincode payload].
//! UDP video data is split into chunks that fit in a single packet (~1200 bytes
//! of payload to stay under typical MTU after headers).

use anyhow::{Context, Result};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use crate::{ControlMessage, FrameHeader};

/// Max TCP message size (1 MB — way more than any control message needs).
const MAX_MSG_SIZE: u32 = 1_048_576;

/// Max payload per UDP chunk. 1200 bytes keeps us safely under the 1500 MTU
/// even with IP + UDP headers, avoiding fragmentation on most networks.
pub const UDP_CHUNK_PAYLOAD: usize = 1200;

// ── TCP framing ───────────────────────────────────────────────────────

/// Write a length-prefixed bincode message to a TCP stream.
pub async fn send_control(stream: &mut TcpStream, msg: &ControlMessage) -> Result<()> {
    let payload = bincode::serialize(msg).context("serialize control message")?;
    let len = payload.len() as u32;
    stream.write_all(&len.to_be_bytes()).await.context("write length")?;
    stream.write_all(&payload).await.context("write payload")?;
    stream.flush().await.context("flush")?;
    Ok(())
}

/// Read a length-prefixed bincode message from a TCP stream.
pub async fn recv_control(stream: &mut TcpStream) -> Result<ControlMessage> {
    let mut len_buf = [0u8; 4];
    stream.read_exact(&mut len_buf).await.context("read length")?;
    let len = u32::from_be_bytes(len_buf);

    if len > MAX_MSG_SIZE {
        anyhow::bail!("message too large: {len} bytes");
    }

    let mut payload = vec![0u8; len as usize];
    stream.read_exact(&mut payload).await.context("read payload")?;
    let msg: ControlMessage = bincode::deserialize(&payload).context("deserialize control message")?;
    Ok(msg)
}

/// Serialize and send a handshake message (ServerHello or ClientHello).
pub async fn send_hello<T: serde::Serialize>(stream: &mut TcpStream, msg: &T) -> Result<()> {
    let payload = bincode::serialize(msg).context("serialize hello")?;
    let len = payload.len() as u32;
    stream.write_all(&len.to_be_bytes()).await.context("write length")?;
    stream.write_all(&payload).await.context("write payload")?;
    stream.flush().await.context("flush")?;
    Ok(())
}

/// Read and deserialize a handshake message.
pub async fn recv_hello<T: serde::de::DeserializeOwned>(stream: &mut TcpStream) -> Result<T> {
    let mut len_buf = [0u8; 4];
    stream.read_exact(&mut len_buf).await.context("read length")?;
    let len = u32::from_be_bytes(len_buf);

    if len > MAX_MSG_SIZE {
        anyhow::bail!("hello message too large: {len} bytes");
    }

    let mut payload = vec![0u8; len as usize];
    stream.read_exact(&mut payload).await.context("read payload")?;
    let msg: T = bincode::deserialize(&payload).context("deserialize hello")?;
    Ok(msg)
}

// ── UDP chunking ──────────────────────────────────────────────────────

/// Split an encoded video frame into UDP-safe chunks, each with a header.
pub fn chunk_frame(seq: u64, timestamp_us: u64, data: &[u8]) -> Vec<Vec<u8>> {
    let chunk_count = (data.len() + UDP_CHUNK_PAYLOAD - 1) / UDP_CHUNK_PAYLOAD;
    let chunk_count = chunk_count.max(1) as u16;

    let mut packets = Vec::with_capacity(chunk_count as usize);

    for i in 0..chunk_count {
        let start = i as usize * UDP_CHUNK_PAYLOAD;
        let end = ((i as usize + 1) * UDP_CHUNK_PAYLOAD).min(data.len());
        let chunk_data = &data[start..end];

        let header = FrameHeader {
            seq,
            timestamp_us,
            data_len: data.len() as u32,
            chunk_count,
            chunk_index: i,
        };

        let header_bytes = bincode::serialize(&header).expect("serialize frame header");

        // Packet layout: [2-byte header len][header bytes][chunk data]
        let header_len = header_bytes.len() as u16;
        let mut packet = Vec::with_capacity(2 + header_bytes.len() + chunk_data.len());
        packet.extend_from_slice(&header_len.to_be_bytes());
        packet.extend_from_slice(&header_bytes);
        packet.extend_from_slice(chunk_data);

        packets.push(packet);
    }

    packets
}

// ── LZ4 compression ───────────────────────────────────────────────────

/// Compress raw pixel data with LZ4 for transmission.
pub fn compress_frame(raw: &[u8]) -> Vec<u8> {
    lz4_flex::compress_prepend_size(raw)
}

/// Decompress an LZ4-compressed frame back to raw pixels.
pub fn decompress_frame(compressed: &[u8]) -> Result<Vec<u8>> {
    lz4_flex::decompress_size_prepended(compressed)
        .map_err(|e| anyhow::anyhow!("LZ4 decompress failed: {e}"))
}

/// Parse a received UDP packet back into a header and chunk data.
pub fn parse_chunk(packet: &[u8]) -> Result<(FrameHeader, &[u8])> {
    if packet.len() < 2 {
        anyhow::bail!("packet too small");
    }

    let header_len = u16::from_be_bytes([packet[0], packet[1]]) as usize;
    if packet.len() < 2 + header_len {
        anyhow::bail!("packet too small for header");
    }

    let header: FrameHeader =
        bincode::deserialize(&packet[2..2 + header_len]).context("deserialize frame header")?;
    let data = &packet[2 + header_len..];

    Ok((header, data))
}
