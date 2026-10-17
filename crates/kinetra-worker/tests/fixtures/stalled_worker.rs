use std::{
    env, fs,
    io::{self, Read, Write},
    os::unix::net::UnixStream,
    path::PathBuf,
    thread,
    time::Duration,
};

const HEADER_LEN: usize = 80;

fn main() -> io::Result<()> {
    let socket = socket_argument()?;
    let mode = env!("KINETRA_FIXTURE_MODE");
    if mode == "exit_before_connect" {
        return Ok(());
    }
    let mut stream = UnixStream::connect(&socket)?;

    let (hello_header, hello_body) = read_frame(&mut stream)?;
    require_kind(&hello_header, 1)?;
    if mode == "exit_before_handshake" {
        return Ok(());
    }
    if mode == "stall_before_handshake" {
        stall();
    }
    let challenge = first_bytes_field(&hello_body, 1)?;
    let wrong_challenge = [9_u8; 32];
    let advertised_challenge = if mode == "wrong_challenge" {
        wrong_challenge.as_slice()
    } else {
        challenge
    };
    let mut accepted = Vec::with_capacity(160);
    push_bytes(&mut accepted, 1, advertised_challenge);
    let build = if matches!(mode, "handshake_cleanup_failure" | "wrong_build") {
        b"mismatched-build".as_slice()
    } else {
        env!("KINETRA_FIXTURE_BUILD").as_bytes()
    };
    push_bytes(&mut accepted, 2, build);
    let role = if mode == "wrong_role" {
        b"wrong-worker-role".as_slice()
    } else {
        b"deterministic-sim-worker".as_slice()
    };
    push_bytes(&mut accepted, 3, role);
    let session_id = if mode == "zero_session" {
        [0_u8; 16]
    } else {
        nonzero_id(3)
    };
    push_bytes(&mut accepted, 4, &session_id);
    let capability_digest = configured_capability_digest()?;
    let mut advertised_capability_digest = capability_digest;
    if mode == "wrong_capability_manifest" {
        advertised_capability_digest[0] ^= 0xff;
    }
    push_bytes(&mut accepted, 5, &advertised_capability_digest);
    push_varint(&mut accepted, 6, 1);
    push_varint(&mut accepted, 7, 64);
    push_bytes(&mut accepted, 8, &nonzero_id(4));
    push_bytes(&mut accepted, 8, &nonzero_id(5));
    if mode == "handshake_cleanup_failure" {
        let generation_directory = socket.parent().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "socket has no parent directory",
            )
        })?;
        fs::write(generation_directory.join("cleanup-blocker"), b"blocked")?;
    }
    let mut accepted_header = hello_header;
    if mode == "wrong_runtime" {
        accepted_header[16..32].copy_from_slice(&nonzero_id(99));
    }
    write_frame(&mut stream, &accepted_header, 2, 1, &accepted)?;
    if matches!(
        mode,
        "handshake_cleanup_failure"
            | "wrong_challenge"
            | "wrong_runtime"
            | "wrong_role"
            | "wrong_build"
            | "wrong_capability_manifest"
            | "zero_session"
    ) {
        return Ok(());
    }

    if mode == "stall_after_handshake" {
        stall();
    }
    let (discovery_header, _) = read_frame(&mut stream)?;
    require_kind(&discovery_header, 4)?;
    let mut discovery = Vec::with_capacity(220);
    let mut discovery_digest = capability_digest;
    if mode == "wrong_discovery_digest" {
        discovery_digest[0] ^= 0xff;
    }
    push_bytes(&mut discovery, 1, &discovery_digest);
    let capability = discovery_capability_descriptor(4, 3);
    push_bytes(&mut discovery, 2, &capability);
    let gripper_capability = discovery_capability_descriptor(13, 12);
    push_bytes(&mut discovery, 2, &gripper_capability);
    let skill = discovery_skill_descriptor(5, 4);
    push_bytes(&mut discovery, 3, &skill);
    let gripper_skill = discovery_skill_descriptor(14, 13);
    push_bytes(&mut discovery, 3, &gripper_skill);
    write_frame(&mut stream, &discovery_header, 5, 2, &discovery)?;
    if mode == "wrong_discovery_digest" {
        return Ok(());
    }

    match mode {
        "ignore_shutdown" => {
            let (shutdown_header, _) = read_frame(&mut stream)?;
            require_kind(&shutdown_header, 14)?;
            stall()
        }
        "diagnostic_flood" => {
            write_diagnostic_flood()?;
            let (shutdown_header, _) = read_frame(&mut stream)?;
            require_kind(&shutdown_header, 14)?;
            let mut draining = Vec::with_capacity(2);
            push_varint(&mut draining, 1, 1);
            write_frame(&mut stream, &shutdown_header, 15, 3, &draining)?;
            return Ok(());
        }
        "invalid_drain_reason" => {
            let (shutdown_header, _) = read_frame(&mut stream)?;
            require_kind(&shutdown_header, 14)?;
            let mut draining = Vec::with_capacity(3);
            push_varint(&mut draining, 1, 99);
            write_frame(&mut stream, &shutdown_header, 15, 3, &draining)?;
            return Ok(());
        }
        _ => {}
    }

    let (invocation_header, _) = read_frame(&mut stream)?;
    require_kind(&invocation_header, 6)?;
    if mode == "pending_shutdown" {
        let (shutdown_header, _) = read_frame(&mut stream)?;
        require_kind(&shutdown_header, 14)?;
        let mut draining = Vec::with_capacity(2);
        push_varint(&mut draining, 1, 1);
        write_frame(&mut stream, &shutdown_header, 15, 3, &draining)?;
        return Ok(());
    }
    let mut invocation_accepted = Vec::with_capacity(36);
    push_bytes(&mut invocation_accepted, 1, &nonzero_id(1));
    push_bytes(&mut invocation_accepted, 2, &nonzero_id(2));
    write_frame(&mut stream, &invocation_header, 7, 3, &invocation_accepted)?;

    let mut heartbeat = Vec::with_capacity(2);
    push_varint(&mut heartbeat, 1, 4);
    write_frame(&mut stream, &invocation_header, 13, 4, &heartbeat)?;
    let (session_header, _) = read_frame(&mut stream)?;
    require_kind(&session_header, 9)?;

    match mode {
        "stall" => stall(),
        "abort" => std::process::abort(),
        "partial_abort" => {
            let batch = partial_event_batch();
            write_frame(&mut stream, &invocation_header, 11, 5, &batch)?;
            let (ack_header, _) = read_frame(&mut stream)?;
            require_kind(&ack_header, 12)?;
            std::process::abort()
        }
        "invalid_partial" => {
            let batch = invalid_partial_event_batch();
            write_frame(&mut stream, &invocation_header, 11, 5, &batch)?;
            stall()
        }
        "panic" => panic!("injected worker panic after invocation acceptance"),
        "malformed" => {
            write_malformed_frame(&mut stream, &invocation_header)?;
            stall()
        }
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "unknown fixture mode",
        )),
    }
}

fn discovery_capability_descriptor(capability_id: u128, device_id: u128) -> Vec<u8> {
    let mut descriptor = Vec::with_capacity(80);
    push_bytes(&mut descriptor, 1, &nonzero_id(capability_id));
    push_bytes(&mut descriptor, 2, &nonzero_id(device_id));
    push_varint(&mut descriptor, 3, 3);
    push_varint(&mut descriptor, 4, 3);
    push_varint(&mut descriptor, 5, 1);
    descriptor
}

fn discovery_skill_descriptor(skill_id: u128, capability_id: u128) -> Vec<u8> {
    let mut descriptor = Vec::with_capacity(80);
    push_bytes(&mut descriptor, 1, &nonzero_id(skill_id));
    push_varint(&mut descriptor, 2, 1);
    push_bytes(&mut descriptor, 3, &nonzero_id(capability_id));
    push_varint(&mut descriptor, 4, 1);
    descriptor
}

fn configured_capability_digest() -> io::Result<[u8; 32]> {
    let encoded = env!("KINETRA_FIXTURE_CAPABILITY_DIGEST").as_bytes();
    if encoded.len() != 64 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "fixture capability digest must contain 64 hexadecimal bytes",
        ));
    }
    let mut digest = [0_u8; 32];
    for (index, pair) in encoded.chunks_exact(2).enumerate() {
        let high = hex_nibble(pair[0])?;
        let low = hex_nibble(pair[1])?;
        digest[index] = high * 16 + low;
    }
    Ok(digest)
}

fn hex_nibble(value: u8) -> io::Result<u8> {
    match value {
        b'0'..=b'9' => Ok(value - b'0'),
        b'a'..=b'f' => Ok(value - b'a' + 10),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "fixture capability digest is not lowercase hexadecimal",
        )),
    }
}

fn partial_event_batch() -> Vec<u8> {
    let mut invoked = Vec::with_capacity(180);
    push_bytes(&mut invoked, 1, &nonzero_id(1));
    push_bytes(&mut invoked, 2, &nonzero_id(6));
    push_bytes(&mut invoked, 3, &nonzero_id(7));
    push_varint(&mut invoked, 4, 1);
    push_bytes(&mut invoked, 5, &nonzero_id(8));
    push_bytes(&mut invoked, 6, &nonzero_id(3));
    push_bytes(&mut invoked, 7, &nonzero_id(9));
    push_bytes(&mut invoked, 8, &simulation_timestamp(10));
    push_bytes(&mut invoked, 9, &simulation_timestamp(100));

    let mut event = Vec::with_capacity(280);
    push_bytes(&mut event, 2, &nonzero_id(10));
    push_bytes(&mut event, 3, &nonzero_id(11));
    push_bytes(&mut event, 4, &nonzero_id(2));
    push_bytes(&mut event, 5, &simulation_timestamp(10));
    push_bytes(&mut event, 10, &invoked);

    let mut batch = Vec::with_capacity(300);
    push_bytes(&mut batch, 2, &event);
    batch
}

fn invalid_partial_event_batch() -> Vec<u8> {
    let mut batch = partial_event_batch();
    let mut invalid_event = Vec::with_capacity(8);
    push_varint(&mut invalid_event, 1, 2);
    push_bytes(&mut batch, 2, &invalid_event);
    batch
}

fn simulation_timestamp(nanos: u64) -> Vec<u8> {
    let mut timestamp = Vec::with_capacity(24);
    push_varint(&mut timestamp, 1, 3);
    push_bytes(&mut timestamp, 2, &nonzero_id(5));
    push_varint(&mut timestamp, 3, nanos);
    timestamp
}

fn write_diagnostic_flood() -> io::Result<()> {
    let stdout = [b'o'; 4096];
    let stderr = [b'e'; 4096];
    io::stdout().write_all(&stdout)?;
    io::stdout().flush()?;
    io::stderr().write_all(&stderr)?;
    io::stderr().flush()
}

fn stall() -> ! {
    loop {
        thread::sleep(Duration::from_secs(60));
    }
}

fn write_malformed_frame(
    stream: &mut UnixStream,
    request_header: &[u8; HEADER_LEN],
) -> io::Result<()> {
    let mut header = *request_header;
    header[12..14].copy_from_slice(&13_u16.to_be_bytes());
    header[14..16].copy_from_slice(&1_u16.to_be_bytes());
    header[64..72].copy_from_slice(&5_u64.to_be_bytes());
    header[72..76].copy_from_slice(&0_u32.to_be_bytes());
    stream.write_all(&header)?;
    stream.flush()
}

fn socket_argument() -> io::Result<PathBuf> {
    let mut arguments = env::args_os().skip(1);
    while let Some(argument) = arguments.next() {
        if argument == "--socket" {
            return arguments
                .next()
                .map(PathBuf::from)
                .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "missing socket path"));
        }
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidInput,
        "missing --socket argument",
    ))
}

fn read_frame(stream: &mut UnixStream) -> io::Result<([u8; HEADER_LEN], Vec<u8>)> {
    let mut header = [0; HEADER_LEN];
    stream.read_exact(&mut header)?;
    if &header[0..4] != b"KTR4" {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid magic"));
    }
    let body_len = u32::from_be_bytes(
        header[72..76]
            .try_into()
            .expect("header body-length slice is four bytes"),
    );
    let mut body = vec![0; usize::try_from(body_len).expect("u32 fits usize")];
    stream.read_exact(&mut body)?;
    Ok((header, body))
}

fn require_kind(header: &[u8; HEADER_LEN], expected: u16) -> io::Result<()> {
    let actual = u16::from_be_bytes(
        header[12..14]
            .try_into()
            .expect("header message-kind slice is two bytes"),
    );
    if actual == expected {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "unexpected message kind",
        ))
    }
}

fn first_bytes_field(body: &[u8], field: u8) -> io::Result<&[u8]> {
    if body.first().copied() != Some((field << 3) | 2) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "missing leading bytes field",
        ));
    }
    let (length, length_bytes) = read_varint(&body[1..])?;
    let start = 1 + length_bytes;
    let length = usize::try_from(length)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "field length overflow"))?;
    let end = start
        .checked_add(length)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "field end overflow"))?;
    body.get(start..end)
        .ok_or_else(|| io::Error::new(io::ErrorKind::UnexpectedEof, "truncated bytes field"))
}

fn read_varint(bytes: &[u8]) -> io::Result<(u64, usize)> {
    let mut value = 0_u64;
    for (index, byte) in bytes.iter().copied().take(10).enumerate() {
        value |= u64::from(byte & 0x7f) << (index * 7);
        if byte & 0x80 == 0 {
            return Ok((value, index + 1));
        }
    }
    Err(io::Error::new(io::ErrorKind::InvalidData, "invalid varint"))
}

fn push_bytes(destination: &mut Vec<u8>, field: u8, value: &[u8]) {
    destination.push((field << 3) | 2);
    push_raw_varint(
        destination,
        u64::try_from(value.len()).expect("fixture field fits u64"),
    );
    destination.extend_from_slice(value);
}

fn push_varint(destination: &mut Vec<u8>, field: u8, value: u64) {
    destination.push(field << 3);
    push_raw_varint(destination, value);
}

fn push_raw_varint(destination: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        destination.push((value as u8 & 0x7f) | 0x80);
        value >>= 7;
    }
    destination.push(value as u8);
}

fn write_frame(
    stream: &mut UnixStream,
    request_header: &[u8; HEADER_LEN],
    kind: u16,
    sequence: u64,
    body: &[u8],
) -> io::Result<()> {
    let mut header = [0; HEADER_LEN];
    header[0..4].copy_from_slice(b"KTR4");
    header[4..6].copy_from_slice(&1_u16.to_be_bytes());
    header[6..8].copy_from_slice(&80_u16.to_be_bytes());
    header[8..10].copy_from_slice(&1_u16.to_be_bytes());
    // Keep the standalone fixture on the exact private protocol minor used by
    // the workspace. It intentionally emits no downgrade marker: a stale
    // fixture must fail the handshake rather than silently dropping evidence.
    let protocol_minor = env!("KINETRA_FIXTURE_PROTOCOL_MINOR")
        .parse::<u16>()
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    header[10..12].copy_from_slice(&protocol_minor.to_be_bytes());
    header[12..14].copy_from_slice(&kind.to_be_bytes());
    header[16..64].copy_from_slice(&request_header[16..64]);
    header[64..72].copy_from_slice(&sequence.to_be_bytes());
    header[72..76].copy_from_slice(
        &u32::try_from(body.len())
            .expect("fixture body fits protocol limit")
            .to_be_bytes(),
    );
    stream.write_all(&header)?;
    stream.write_all(body)?;
    stream.flush()
}

fn nonzero_id(value: u128) -> [u8; 16] {
    value.to_be_bytes()
}
