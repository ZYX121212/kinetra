use std::{
    error::Error,
    fmt,
    io::{self, Read, Write},
};

use kinetra_core::{CorrelationId, RuntimeGenerationId, RuntimeId};
use prost::Message;

use crate::{
    FrameContext, HEADER_LEN, Header, HeaderError, MAX_BODY_LEN, MessageKind, ProtocolSequence,
};

/// Decodes one concrete body after its fixed header selected `M`.
///
/// # Errors
///
/// Returns [`FrameIoError::Decode`] for malformed Protobuf bytes.
pub fn decode_body<M: Message + Default>(bytes: &[u8]) -> Result<M, FrameIoError> {
    M::decode(bytes).map_err(FrameIoError::Decode)
}

/// A validated fixed header paired with its decoded concrete body.
#[derive(Debug, Clone, PartialEq)]
pub struct ReceivedFrame<M> {
    /// Validated routing metadata.
    pub header: Header,
    /// Decoded concrete body selected by the expected message kind.
    pub body: M,
}

/// Reusable bounded reader for one protocol direction.
pub struct FrameReader {
    context: FrameContext,
    body: Vec<u8>,
}

impl FrameReader {
    /// Creates a reader expecting sequence one.
    #[must_use]
    pub fn new(runtime_id: RuntimeId, generation_id: RuntimeGenerationId) -> Self {
        Self {
            context: FrameContext::new(runtime_id, generation_id, ProtocolSequence::FIRST),
            body: Vec::with_capacity(MAX_BODY_LEN),
        }
    }

    /// Reads and decodes exactly one expected concrete message.
    ///
    /// The fixed header is fully validated before the reusable body buffer is
    /// resized or body bytes are read.
    ///
    /// # Errors
    ///
    /// Returns a typed I/O, header, kind, sequence-exhaustion, or decode error.
    pub fn read<M: Message + Default>(
        &mut self,
        source: &mut impl Read,
        expected_kind: MessageKind,
    ) -> Result<ReceivedFrame<M>, FrameIoError> {
        self.read_with(source, |header, bytes| {
            if header.kind() != expected_kind {
                return Err(FrameIoError::UnexpectedKind {
                    expected: expected_kind,
                    actual: header.kind(),
                });
            }
            Ok(ReceivedFrame {
                header,
                body: M::decode(bytes)?,
            })
        })
    }

    /// Reads one bounded frame and dispatches its borrowed body after header validation.
    ///
    /// The callback must select the concrete schema from [`Header::kind`]. The
    /// body slice is valid only during the callback, so unbounded wire storage
    /// cannot escape the reusable reader buffer.
    ///
    /// # Errors
    ///
    /// Returns a typed stream/header error or the callback's validation error.
    pub fn read_with<T>(
        &mut self,
        source: &mut impl Read,
        decode: impl FnOnce(Header, &[u8]) -> Result<T, FrameIoError>,
    ) -> Result<T, FrameIoError> {
        let mut header_bytes = [0_u8; HEADER_LEN];
        source.read_exact(&mut header_bytes)?;
        let header = Header::decode(&header_bytes, self.context)?;
        self.body.clear();
        self.body.resize(header.body_len(), 0);
        source.read_exact(&mut self.body)?;
        let value = decode(header, &self.body)?;
        let next = header.sequence().checked_next()?;
        self.context = FrameContext::new(
            self.context.runtime_id(),
            self.context.generation_id(),
            next,
        );
        Ok(value)
    }
}

/// Reusable bounded writer for one protocol direction.
pub struct FrameWriter {
    runtime_id: RuntimeId,
    generation_id: RuntimeGenerationId,
    next_sequence: ProtocolSequence,
    body: Vec<u8>,
}

impl FrameWriter {
    /// Creates a writer beginning at sequence one.
    #[must_use]
    pub fn new(runtime_id: RuntimeId, generation_id: RuntimeGenerationId) -> Self {
        Self {
            runtime_id,
            generation_id,
            next_sequence: ProtocolSequence::FIRST,
            body: Vec::with_capacity(MAX_BODY_LEN),
        }
    }

    /// Encodes and writes exactly one concrete body and fixed header.
    ///
    /// # Errors
    ///
    /// Returns an error before writing when the body exceeds 64 KiB, and a
    /// typed error on encode, output, or sequence exhaustion.
    pub fn write<M: Message>(
        &mut self,
        target: &mut impl Write,
        kind: MessageKind,
        correlation_id: CorrelationId,
        body: &M,
    ) -> Result<Header, FrameIoError> {
        let encoded_len = body.encoded_len();
        let header = Header::new(
            kind,
            self.runtime_id,
            self.generation_id,
            correlation_id,
            self.next_sequence,
            encoded_len,
        )?;
        self.body.clear();
        body.encode(&mut self.body)?;
        target.write_all(&header.encode())?;
        target.write_all(&self.body)?;
        self.next_sequence = self.next_sequence.checked_next()?;
        Ok(header)
    }
}

/// Failure while reading, validating, decoding, or writing a frame.
#[derive(Debug)]
pub enum FrameIoError {
    /// Underlying bounded stream operation failed.
    Io(io::Error),
    /// Fixed header validation failed.
    Header(HeaderError),
    /// Body schema did not match the expected lifecycle state.
    UnexpectedKind {
        /// Concrete message kind required by the lifecycle state.
        expected: MessageKind,
        /// Concrete message kind declared in the frame header.
        actual: MessageKind,
    },
    /// Concrete Protobuf body was malformed.
    Decode(prost::DecodeError),
    /// Concrete Protobuf body could not be encoded.
    Encode(prost::EncodeError),
}

impl fmt::Display for FrameIoError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "protocol I/O failed: {error}"),
            Self::Header(error) => error.fmt(formatter),
            Self::UnexpectedKind { expected, actual } => {
                write!(formatter, "expected {expected:?} body, received {actual:?}")
            }
            Self::Decode(error) => write!(formatter, "Protobuf decode failed: {error}"),
            Self::Encode(error) => write!(formatter, "Protobuf encode failed: {error}"),
        }
    }
}

impl Error for FrameIoError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Header(error) => Some(error),
            Self::Decode(error) => Some(error),
            Self::Encode(error) => Some(error),
            Self::UnexpectedKind { .. } => None,
        }
    }
}

impl From<io::Error> for FrameIoError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<HeaderError> for FrameIoError {
    fn from(error: HeaderError) -> Self {
        Self::Header(error)
    }
}

impl From<prost::DecodeError> for FrameIoError {
    fn from(error: prost::DecodeError) -> Self {
        Self::Decode(error)
    }
}

impl From<prost::EncodeError> for FrameIoError {
    fn from(error: prost::EncodeError) -> Self {
        Self::Encode(error)
    }
}
