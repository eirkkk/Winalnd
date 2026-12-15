//! GPU buffer model (lorie `LorieBuffer` translated to Rust descriptors).
//!
//! P1 scope: types only — nothing constructs, imports, or presents yet
//! (consumers arrive in P2+). No behavior change by construction.

/// Backing kinds, mirroring lorie's three buffer types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GfxBufferType {
    /// Plain CPU allocation (lorie REGULAR).
    Regular,
    /// Shared-memory fd (memfd/ashmem), CPU-mapped (lorie FD).
    Fd,
    /// Android hardware buffer, GPU-capable (lorie AHARDWAREBUFFER).
    Ahb,
}

/// A GPU buffer descriptor. Does not own resources yet (P2 takes ownership
/// via `OwnedFd` / AHB handles); id is a local serial like lorie's.
#[derive(Debug, Clone)]
pub enum GfxBuffer {
    Regular {
        id: u64,
        width: u32,
        height: u32,
        stride: u32,
    },
    Fd {
        id: u64,
        width: u32,
        height: u32,
        stride: u32,
    },
    Ahb {
        id: u64,
        width: u32,
        height: u32,
    },
}

impl GfxBuffer {
    pub fn id(&self) -> u64 {
        match self {
            GfxBuffer::Regular { id, .. }
            | GfxBuffer::Fd { id, .. }
            | GfxBuffer::Ahb { id, .. } => *id,
        }
    }

    pub fn buffer_type(&self) -> GfxBufferType {
        match self {
            GfxBuffer::Regular { .. } => GfxBufferType::Regular,
            GfxBuffer::Fd { .. } => GfxBufferType::Fd,
            GfxBuffer::Ahb { .. } => GfxBufferType::Ahb,
        }
    }

    /// True for GPU-sampleable zero-copy paths (AHB only, like lorie:
    /// only AHARDWAREBUFFER produces an EGLImage).
    pub fn is_gpu_importable(&self) -> bool {
        matches!(self, GfxBuffer::Ahb { .. })
    }
}
